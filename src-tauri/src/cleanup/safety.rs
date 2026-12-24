//! Garde-fous de sécurité du moteur de nettoyage.
//!
//! Ce module concentre toutes les décisions « ce chemin a-t-il le droit d'être
//! ciblé ». Il est volontairement sans état et fortement testé : aucune
//! suppression ne doit pouvoir contourner ces contrôles.

use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

/// Attribut Windows d'un point de jonction, lien symbolique ou autre reparse point.
pub const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

/// Indique si les métadonnées décrivent un reparse point (jonction NTFS,
/// lien symbolique, point de montage, etc.).
pub fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

/// Métadonnées sans suivi des liens, ou `None` si le chemin est inaccessible.
pub fn symlink_meta(path: &Path) -> Option<std::fs::Metadata> {
    std::fs::symlink_metadata(path).ok()
}

/// Retire le préfixe verbatim `\\?\` éventuellement ajouté par Windows.
pub fn strip_verbatim(path: &Path) -> PathBuf {
    let raw = path.as_os_str().to_string_lossy().to_string();
    if let Some(rest) = raw.strip_prefix(r"\\?\") {
        if rest.len() >= 2 && rest.as_bytes()[1] == b':' {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

/// Canonicalise un chemin existant et retire le préfixe verbatim.
pub fn canonical(path: &Path) -> Result<PathBuf, String> {
    std::fs::canonicalize(path)
        .map(|p| strip_verbatim(&p))
        .map_err(|e| format!("Chemin inaccessible ({}) : {}", path.display(), e))
}

/// Compare deux chemins déjà canonicalisés.
pub fn is_within(root: &Path, candidate: &Path) -> bool {
    candidate == root || candidate.starts_with(root)
}

fn normalize_for_compare(path: &Path) -> PathBuf {
    let raw = strip_verbatim(path)
        .to_string_lossy()
        .to_string()
        .trim_end_matches('\\')
        .to_lowercase();
    PathBuf::from(raw)
}

/// Racines sensibles : le chemin lui-même est interdit, mais ses sous-dossiers
/// de cache légitimes (`Windows\Temp`, `AppData\Local\CrashDumps`, ...) restent
/// ciblables par les règles déclaratives.
fn protected_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for key in [
        "WINDIR",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "PROGRAMDATA",
        "USERPROFILE",
        "PUBLIC",
    ] {
        if let Ok(value) = std::env::var(key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                roots.push(PathBuf::from(trimmed));
            }
        }
    }
    if let Ok(drive) = std::env::var("SystemDrive") {
        for sub in ["Users", "Windows", "Boot", "Recovery", "$Recycle.Bin"] {
            roots.push(PathBuf::from(&drive).join(sub));
        }
    }

    roots
        .into_iter()
        .map(|p| normalize_for_compare(&p))
        .filter(|p| !p.as_os_str().is_empty())
        .collect()
}

/// Sous-arbres strictement interdits, y compris en profondeur.
fn forbidden_subtrees() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(windir) = std::env::var("WINDIR") {
        for sub in ["System32", "SysWOW64", "WinSxS", "Boot", "System"] {
            roots.push(PathBuf::from(&windir).join(sub));
        }
    }
    if let Ok(drive) = std::env::var("SystemDrive") {
        for sub in ["Boot", "Recovery"] {
            roots.push(PathBuf::from(&drive).join(sub));
        }
    }
    roots
        .into_iter()
        .map(|p| normalize_for_compare(&p))
        .filter(|p| !p.as_os_str().is_empty())
        .collect()
}

/// Indique si le chemin est une racine sensible du système.
pub fn is_protected_path(path: &Path) -> bool {
    let candidate = normalize_for_compare(path);
    if candidate.as_os_str().is_empty() {
        return true;
    }

    // Une racine de volume (C:\) est toujours protégée.
    if candidate.components().count() <= 1 {
        return true;
    }

    // Racines sensibles exactes.
    if protected_roots().contains(&candidate) {
        return true;
    }

    // Sous-arbres système strictement interdits.
    if forbidden_subtrees()
        .iter()
        .any(|root| candidate.starts_with(root))
    {
        return true;
    }

    // Profils d'autres utilisateurs : interdits, seul le profil courant est ciblable.
    if let (Ok(drive), Ok(profile)) = (std::env::var("SystemDrive"), std::env::var("USERPROFILE")) {
        let users_root = normalize_for_compare(&PathBuf::from(&drive).join("Users"));
        let profile_root = normalize_for_compare(&PathBuf::from(&profile));
        if candidate.starts_with(&users_root) && !candidate.starts_with(&profile_root) {
            return true;
        }
    }

    false
}

/// Valide la forme d'un chemin local : absolu, disque local, sans traversal,
/// sans namespace périphérique, sans chemin réseau, sans flux alternatif.
pub fn validate_local_path(path: &Path) -> Result<(), String> {
    let raw = path.as_os_str().to_string_lossy().to_string();
    if raw.trim().is_empty() {
        return Err("Chemin vide.".to_string());
    }
    if raw.contains('\0') {
        return Err("Caractère nul interdit dans un chemin.".to_string());
    }

    let lower = raw.to_lowercase();
    if lower.starts_with("\\\\") || lower.starts_with("//") {
        return Err("Chemins réseau et namespaces périphériques refusés.".to_string());
    }

    // Préfixe de lecteur local strict : `X:\...`.
    let bytes = raw.as_bytes();
    if bytes.len() < 3
        || !bytes[0].is_ascii_alphabetic()
        || bytes[1] != b':'
        || (bytes[2] != b'\\' && bytes[2] != b'/')
    {
        return Err(format!(
            "Seuls les chemins locaux absolus sont acceptés : {}",
            raw
        ));
    }

    let mut depth = 0usize;
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => {}
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(format!("Traversal de répertoires refusé : {}", raw))
            }
        }
    }
    if depth == 0 {
        return Err(format!(
            "La racine d'un volume ne peut jamais être ciblée : {}",
            raw
        ));
    }

    // Flux de données alternatifs (C:\dossier\fichier.txt:flux).
    if raw[2..].contains(':') {
        return Err(format!("Flux de données alternatifs refusés : {}", raw));
    }

    Ok(())
}

/// Valide une racine de règle avant toute analyse ou suppression.
pub fn validate_rule_root(path: &Path) -> Result<PathBuf, String> {
    validate_local_path(path)?;

    let meta =
        symlink_meta(path).ok_or_else(|| format!("Chemin introuvable : {}", path.display()))?;
    if is_reparse_point(&meta) {
        return Err(format!(
            "Point de jonction ou lien symbolique refusé : {}",
            path.display()
        ));
    }
    if !meta.is_dir() {
        return Err(format!(
            "Ce chemin n'est pas un dossier : {}",
            path.display()
        ));
    }

    let canonical_path = canonical(path)?;
    if is_protected_path(&canonical_path) {
        return Err(format!(
            "Chemin protégé par le système : {}",
            canonical_path.display()
        ));
    }

    Ok(canonical_path)
}

/// Vérifie qu'un fichier reste conforme au moment de la suppression.
pub fn revalidate_file_target(path: &Path, expected_parent: &Path) -> Result<(), String> {
    let meta = symlink_meta(path).ok_or_else(|| format!("Cible disparue : {}", path.display()))?;
    if is_reparse_point(&meta) {
        return Err(format!(
            "Cible devenue un point de jonction : {}",
            path.display()
        ));
    }
    if !meta.is_file() {
        return Err(format!(
            "Cible inattendue (pas un fichier) : {}",
            path.display()
        ));
    }
    let parent = path
        .parent()
        .ok_or_else(|| format!("Parent introuvable : {}", path.display()))?;
    if parent != expected_parent {
        return Err(format!(
            "Le dossier parent a changé depuis l'analyse : {}",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(value: &str) -> PathBuf {
        PathBuf::from(value)
    }

    #[test]
    fn rejects_empty_and_relative_paths() {
        assert!(validate_local_path(&p("")).is_err());
        assert!(validate_local_path(&p("   ")).is_err());
        assert!(validate_local_path(&p("dossier")).is_err());
        assert!(validate_local_path(&p(".\\dossier")).is_err());
    }

    #[test]
    fn rejects_network_and_device_namespaces() {
        assert!(validate_local_path(&p(r"\\serveur\partage\dossier")).is_err());
        assert!(validate_local_path(&p(r"\\?\C:\Windows\Temp")).is_err());
        assert!(validate_local_path(&p(r"\\.\PhysicalDrive0")).is_err());
        assert!(validate_local_path(&p(r"\\?\GLOBALROOT\Device")).is_err());
        assert!(validate_local_path(&p("//serveur/partage")).is_err());
    }

    #[test]
    fn rejects_traversal_and_volume_roots() {
        assert!(validate_local_path(&p(r"C:\Windows\..\Users")).is_err());
        assert!(validate_local_path(&p(r"C:\")).is_err());
        assert!(validate_local_path(&p(r"D:\")).is_err());
    }

    #[test]
    fn rejects_alternate_data_streams() {
        assert!(validate_local_path(&p(r"C:\Temp\fichier.txt:flux")).is_err());
        assert!(validate_local_path(&p(r"C:\Temp\fichier.txt:$DATA")).is_err());
    }

    #[test]
    fn accepts_regular_local_paths() {
        assert!(validate_local_path(&p(r"C:\Windows\Temp")).is_ok());
        assert!(validate_local_path(&p(r"C:\Users\moi\AppData\Local\Temp")).is_ok());
        assert!(validate_local_path(&p(r"D:\cache\a")).is_ok());
    }

    #[test]
    fn protected_paths_include_volume_roots_and_system_folders() {
        assert!(is_protected_path(&p(r"C:\")));
        assert!(is_protected_path(&p(r"D:\")));
        if let Ok(windir) = std::env::var("WINDIR") {
            assert!(is_protected_path(&PathBuf::from(&windir)));
            assert!(is_protected_path(&PathBuf::from(&windir).join("System32")));
            assert!(is_protected_path(&PathBuf::from(&windir).join("SysWOW64")));
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            assert!(is_protected_path(&PathBuf::from(&profile)));
        }
    }

    #[test]
    fn cache_subfolders_are_not_protected() {
        if let Ok(windir) = std::env::var("WINDIR") {
            assert!(!is_protected_path(&PathBuf::from(&windir).join("Temp")));
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            assert!(!is_protected_path(
                &PathBuf::from(&local).join("CrashDumps")
            ));
        }
    }

    #[test]
    fn is_within_rejects_escapes() {
        let root = p(r"C:\cache");
        assert!(is_within(&root, &p(r"C:\cache")));
        assert!(is_within(&root, &p(r"C:\cache\a\b")));
        assert!(!is_within(&root, &p(r"C:\cache2\a")));
        assert!(!is_within(&root, &p(r"C:\autre")));
    }

    #[test]
    fn strip_verbatim_handles_extended_paths() {
        assert_eq!(strip_verbatim(&p(r"\\?\C:\Temp")), p(r"C:\Temp"));
        assert_eq!(strip_verbatim(&p(r"C:\Temp")), p(r"C:\Temp"));
    }

    #[test]
    fn revalidate_rejects_reparse_and_parent_change() {
        let dir = std::env::temp_dir().join("neoget-safety-test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("cible.txt");
        std::fs::write(&file, b"x").unwrap();

        assert!(revalidate_file_target(&file, &dir).is_ok());
        assert!(revalidate_file_target(&file, &dir.join("autre")).is_err());
        assert!(revalidate_file_target(&dir, &dir).is_err());

        let _ = std::fs::remove_file(&file);
    }
}
