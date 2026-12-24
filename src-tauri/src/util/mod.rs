//! Utilitaires internes sans dépendance externe.

pub mod glob;
pub mod sha256;

use std::path::PathBuf;

/// Dossier de données applicatif : `%LOCALAPPDATA%\NeoGet`.
pub fn data_dir() -> PathBuf {
    match std::env::var("LOCALAPPDATA") {
        Ok(local) if !local.trim().is_empty() => PathBuf::from(local).join("NeoGet"),
        _ => {
            let mut fallback = std::env::current_exe().unwrap_or_default();
            fallback.pop();
            fallback.join("NeoGet")
        }
    }
}

/// Dossier de données + sous-dossier, créé à la demande.
pub fn data_subdir(name: &str) -> Result<PathBuf, String> {
    let dir = data_dir().join(name);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Impossible de créer {} : {}", dir.display(), e))?;
    Ok(dir)
}

/// Écriture atomique : fichier temporaire puis renommage.
pub fn write_atomic(path: &std::path::Path, contents: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Chemin de destination invalide.".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("Impossible de créer {} : {}", parent.display(), e))?;

    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, contents)
        .map_err(|e| format!("Impossible d'écrire {} : {}", tmp.display(), e))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Impossible de finaliser {} : {}", path.display(), e)
    })
}

/// Horodatage UNIX en secondes.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Horodatage lisible (ISO 8601 local) pour les journaux.
pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}
