//! Moteur de nettoyage : analyse non destructive puis suppression contrôlée.
//!
//! Principes appliqués :
//! - le frontend ne fournit que des identifiants de règles, jamais des chemins ;
//! - chaque cible est revalidée au moment de la suppression ;
//! - aucun point de jonction n'est suivi ni supprimé ;
//! - les erreurs ne sont jamais masquées : le bilan distingue l'estimation,
//!   les fichiers réellement supprimés, les éléments ignorés et les erreurs.

use super::rules::{CleanupRule, RuleMode};
use super::safety;
use crate::util::glob;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Nombre maximal de messages d'erreur conservés par règle.
const MAX_ERROR_MESSAGES: usize = 20;

/// Nombre maximal d'entrées parcourues par règle (garde-fou mémoire/temps).
pub const DEFAULT_MAX_ENTRIES: usize = 400_000;

/// Délai maximal d'une exécution de nettoyage.
pub const DEFAULT_CLEAN_DEADLINE: Duration = Duration::from_secs(20 * 60);

/// Jeton d'annulation partagé avec l'interface.
#[derive(Clone, Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn reset(&self) {
        self.0.store(false, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Options d'exécution du moteur.
pub struct EngineOptions {
    /// Motifs d'exclusion configurés par l'utilisateur (chemins ou noms).
    pub exclusions: Vec<String>,
    /// Délai maximal global.
    pub deadline: Instant,
    /// Nombre maximal d'entrées parcourues par règle.
    pub max_entries: usize,
}

impl EngineOptions {
    pub fn new(exclusions: Vec<String>, deadline: Duration) -> Self {
        Self {
            exclusions,
            deadline: Instant::now() + deadline,
            max_entries: DEFAULT_MAX_ENTRIES,
        }
    }
}

/// Résultat d'analyse d'une règle.
#[derive(Debug, Clone, Serialize)]
pub struct RuleReport {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub risk: String,
    pub mode: String,
    pub native_action: Option<String>,
    pub requires_admin: bool,
    pub requires_process_closed: Option<String>,
    pub process_running: bool,
    pub default_selected: bool,
    pub available: bool,
    pub unavailable_reason: Option<String>,
    pub estimated_bytes: u64,
    pub file_count: u64,
    pub target_count: usize,
    pub targets: Vec<String>,
    pub estimate_measurable: bool,
}

/// Rapport d'analyse complet.
#[derive(Debug, Clone, Serialize)]
pub struct ScanReport {
    pub catalog_version: String,
    pub generated_at: String,
    pub is_admin: bool,
    pub exclusions: Vec<String>,
    pub rules: Vec<RuleReport>,
    pub total_estimated_bytes: u64,
    pub truncated: bool,
}

/// Résultat d'exécution d'une règle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleResult {
    pub id: String,
    pub name: String,
    pub status: String,
    pub reason: Option<String>,
    pub estimated_bytes: u64,
    pub deleted_bytes: u64,
    pub deleted_files: u64,
    pub skipped_files: u64,
    pub error_count: u64,
    pub errors: Vec<String>,
    pub estimate_measurable: bool,
}

/// Reçu d'exécution complet, journalisé.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupReceipt {
    pub id: String,
    pub started_at: String,
    pub finished_at: String,
    pub duration_secs: u64,
    pub cancelled: bool,
    pub timed_out: bool,
    pub rules: Vec<RuleResult>,
    pub total_estimated_bytes: u64,
    pub total_deleted_bytes: u64,
    pub total_deleted_files: u64,
    pub total_skipped_files: u64,
    pub total_errors: u64,
}

#[derive(Default)]
struct WalkStats {
    handled_files: u64,
    handled_bytes: u64,
    seen_files: u64,
    seen_bytes: u64,
    skipped_reparse: u64,
    skipped_excluded: u64,
    skipped_young: u64,
    error_count: u64,
    errors: Vec<String>,
    entries: usize,
    truncated: bool,
    cancelled: bool,
    timed_out: bool,
}

impl WalkStats {
    fn push_error(&mut self, message: String) {
        self.error_count += 1;
        if self.errors.len() < MAX_ERROR_MESSAGES {
            self.errors.push(message);
        }
    }
}

/// Indique si un processus est en cours d'exécution (lecture seule).
pub fn is_process_running(name: &str) -> bool {
    let valid = name.ends_with(".exe")
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-');
    if !valid {
        return false;
    }

    let filter = format!("IMAGENAME eq {}", name);
    let output = Command::new("tasklist")
        .args(["/FI", &filter, "/NH", "/FO", "CSV"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let Ok(output) = output else {
        return false;
    };
    let stdout = String::from_utf8_lossy(&output.stdout).to_lowercase();
    let needle = format!("\"{}\"", name.to_lowercase());
    stdout
        .lines()
        .any(|line| line.trim_start().starts_with(&needle))
}

/// Indique si un fichier doit être ignoré par les exclusions.
fn is_excluded(rule: &CleanupRule, opts: &EngineOptions, path: &Path) -> bool {
    let full = path.to_string_lossy().to_string();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    if !rule.exclude.is_empty()
        && (glob::matches_path_any(&rule.exclude, &full) || glob::matches_any(&rule.exclude, &name))
    {
        return true;
    }
    if !opts.exclusions.is_empty()
        && (glob::matches_path_any(&opts.exclusions, &full)
            || glob::matches_any(&opts.exclusions, &name))
    {
        return true;
    }
    false
}

fn is_included(rule: &CleanupRule, path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    glob::matches_any(&rule.include, &name)
}

fn is_too_young(rule: &CleanupRule, meta: &std::fs::Metadata) -> bool {
    if rule.min_age_days == 0 {
        return false;
    }
    let Ok(modified) = meta.modified() else {
        return false;
    };
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or(Duration::from_secs(0));
    age < Duration::from_secs(rule.min_age_days as u64 * 24 * 60 * 60)
}

/// Parcourt une racine de règle sans jamais suivre de point de jonction.
///
/// `on_file` reçoit le chemin, ses métadonnées et le dossier parent attendu ;
/// il retourne le nombre d'octets traités (taille pour une analyse, taille
/// supprimée pour un nettoyage).
fn walk_rule(
    root: &Path,
    rule: &CleanupRule,
    opts: &EngineOptions,
    cancel: &CancelFlag,
    visited: &mut HashSet<PathBuf>,
    on_file: &mut dyn FnMut(&Path, &std::fs::Metadata, &Path) -> Result<u64, String>,
) -> WalkStats {
    let mut stats = WalkStats::default();
    let mut stack = vec![root.to_path_buf()];
    let mut dirs_in_order: Vec<PathBuf> = Vec::new();

    while let Some(dir) = stack.pop() {
        if cancel.is_cancelled() {
            stats.cancelled = true;
            break;
        }
        if Instant::now() >= opts.deadline {
            stats.timed_out = true;
            break;
        }
        if stats.entries >= opts.max_entries {
            stats.truncated = true;
            break;
        }

        // Contrôle entre analyse et suppression : le dossier doit toujours
        // être exactement celui attendu, sans point de jonction intercalé.
        let meta = match safety::symlink_meta(&dir) {
            Some(meta) => meta,
            None => continue,
        };
        if safety::is_reparse_point(&meta) || !meta.is_dir() {
            stats.skipped_reparse += 1;
            continue;
        }
        let current = match safety::canonical(&dir) {
            Ok(current) => current,
            Err(e) => {
                stats.push_error(e);
                continue;
            }
        };
        if current != dir || !safety::is_within(root, &current) {
            stats.skipped_reparse += 1;
            continue;
        }
        if !visited.insert(current) {
            continue;
        }

        dirs_in_order.push(dir.clone());

        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) => {
                stats.push_error(format!("{} : {}", dir.display(), e));
                continue;
            }
        };

        for entry in entries.flatten() {
            stats.entries += 1;
            if stats.entries >= opts.max_entries {
                stats.truncated = true;
                break;
            }
            let path = entry.path();
            let Some(meta) = safety::symlink_meta(&path) else {
                continue;
            };
            if safety::is_reparse_point(&meta) {
                stats.skipped_reparse += 1;
                continue;
            }

            if meta.is_dir() {
                if is_excluded(rule, opts, &path) {
                    stats.skipped_excluded += 1;
                    continue;
                }
                stack.push(path);
                continue;
            }

            if !meta.is_file() {
                continue;
            }
            if !is_included(rule, &path) {
                continue;
            }
            if is_excluded(rule, opts, &path) {
                stats.skipped_excluded += 1;
                continue;
            }
            if is_too_young(rule, &meta) {
                stats.skipped_young += 1;
                continue;
            }

            // Volume constaté au moment du passage, avant toute suppression.
            stats.seen_files += 1;
            stats.seen_bytes += meta.len();

            match on_file(&path, &meta, &dir) {
                Ok(bytes) => {
                    stats.handled_files += 1;
                    stats.handled_bytes += bytes;
                }
                Err(e) => stats.push_error(e),
            }
        }

        if stats.truncated {
            break;
        }
    }

    // Suppression des dossiers devenus vides, du plus profond vers la racine.
    if matches!(rule.mode, RuleMode::Contents) && !stats.cancelled && !stats.timed_out {
        for dir in dirs_in_order.iter().rev() {
            if dir == root {
                continue;
            }
            if safety::symlink_meta(dir).map(|m| safety::is_reparse_point(&m)) == Some(true) {
                continue;
            }
            // Une suppression qui échoue signifie simplement que le dossier
            // n'est pas vide ou est verrouillé : ce n'est pas une erreur.
            let _ = std::fs::remove_dir(dir);
        }
    }

    stats
}

/// Analyse non destructive d'une règle.
pub fn scan_rule(
    rule: &CleanupRule,
    opts: &EngineOptions,
    cancel: &CancelFlag,
    visited: &mut HashSet<PathBuf>,
) -> RuleReport {
    let process_running = rule
        .requires_process_closed
        .as_deref()
        .map(is_process_running)
        .unwrap_or(false);

    let mut report = RuleReport {
        id: rule.id.clone(),
        name: rule.name.clone(),
        description: rule.description.clone(),
        category: rule.category.clone(),
        risk: rule.risk.as_str().to_string(),
        mode: format!("{:?}", rule.mode).to_lowercase(),
        native_action: rule.native_action.clone(),
        requires_admin: rule.requires_admin,
        requires_process_closed: rule.requires_process_closed.clone(),
        process_running,
        default_selected: rule.default_selected,
        available: true,
        unavailable_reason: None,
        estimated_bytes: 0,
        file_count: 0,
        target_count: 0,
        targets: Vec::new(),
        estimate_measurable: true,
    };

    if rule.mode == RuleMode::Native {
        let (bytes, files) = match rule.native_action.as_deref() {
            Some("recycle_bin") => estimate_recycle_bin(opts, cancel),
            _ => (0, 0),
        };
        report.estimate_measurable = rule.native_action.as_deref() == Some("recycle_bin");
        report.estimated_bytes = bytes;
        report.file_count = files;
        if process_running {
            report.available = false;
            report.unavailable_reason = Some(format!(
                "{} est en cours d'exécution.",
                rule.requires_process_closed.clone().unwrap_or_default()
            ));
        }
        return report;
    }

    if process_running {
        report.available = false;
        report.unavailable_reason = Some(format!(
            "Fermez {} avant de nettoyer cette zone.",
            rule.requires_process_closed.clone().unwrap_or_default()
        ));
    }

    let roots = super::rules::expand_paths(rule);
    let mut valid_roots = Vec::new();
    for candidate in roots {
        match safety::validate_rule_root(&candidate) {
            Ok(canonical) => {
                if !valid_roots.contains(&canonical) {
                    valid_roots.push(canonical);
                }
            }
            Err(_) => continue,
        }
    }

    report.target_count = valid_roots.len();
    report.targets = valid_roots
        .iter()
        .take(12)
        .map(|p| p.to_string_lossy().to_string())
        .collect();

    if valid_roots.is_empty() {
        report.available = false;
        report.unavailable_reason = Some("Aucun dossier cible présent sur ce poste.".to_string());
        return report;
    }

    for root in &valid_roots {
        let stats = walk_rule(
            root,
            rule,
            opts,
            cancel,
            visited,
            &mut |_path, meta, _parent| Ok(meta.len()),
        );
        report.estimated_bytes += stats.handled_bytes;
        report.file_count += stats.handled_files;
        if stats.truncated {
            report.unavailable_reason =
                Some("Analyse partielle : volume de fichiers très important.".to_string());
        }
    }

    report
}

/// Estimation en lecture seule de la corbeille.
pub fn estimate_recycle_bin(opts: &EngineOptions, cancel: &CancelFlag) -> (u64, u64) {
    let mut bytes = 0u64;
    let mut files = 0u64;
    for letter in b'C'..=b'Z' {
        let root = PathBuf::from(format!("{}:\\$Recycle.Bin", letter as char));
        if !root.exists() {
            continue;
        }
        let mut stack = vec![root];
        let mut visited: HashSet<PathBuf> = HashSet::new();
        while let Some(dir) = stack.pop() {
            if cancel.is_cancelled() || Instant::now() >= opts.deadline {
                return (bytes, files);
            }
            if !visited.insert(dir.clone()) {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(meta) = safety::symlink_meta(&path) else {
                    continue;
                };
                if safety::is_reparse_point(&meta) {
                    continue;
                }
                if meta.is_dir() {
                    stack.push(path);
                } else if meta.is_file() {
                    bytes += meta.len();
                    files += 1;
                }
            }
        }
    }
    (bytes, files)
}

/// Supprime un fichier en revérifiant sa nature au dernier moment.
fn delete_file(path: &Path, meta: &std::fs::Metadata, parent: &Path) -> Result<u64, String> {
    safety::revalidate_file_target(path, parent)?;
    let size = meta.len();

    match std::fs::remove_file(path) {
        Ok(()) => Ok(size),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            // Fichier en lecture seule : on retire l'attribut puis on réessaie.
            // Volontaire : l'attribut lecture seule n'est pas une protection
            // contre la suppression dans un cache, il gêne seulement le nettoyage.
            #[allow(clippy::permissions_set_readonly_false)]
            {
                let mut permissions = meta.permissions();
                permissions.set_readonly(false);
                if std::fs::set_permissions(path, permissions).is_err() {
                    return Err(format!("{} : {}", path.display(), e));
                }
            }
            std::fs::remove_file(path)
                .map(|_| size)
                .map_err(|retry| format!("{} : {}", path.display(), retry))
        }
        Err(e) => Err(format!("{} : {}", path.display(), e)),
    }
}

/// Exécute le nettoyage d'une règle basée sur des chemins.
pub fn clean_rule(
    rule: &CleanupRule,
    opts: &EngineOptions,
    cancel: &CancelFlag,
    visited: &mut HashSet<PathBuf>,
) -> RuleResult {
    let mut result = RuleResult {
        id: rule.id.clone(),
        name: rule.name.clone(),
        status: "skipped".to_string(),
        reason: None,
        estimated_bytes: 0,
        deleted_bytes: 0,
        deleted_files: 0,
        skipped_files: 0,
        error_count: 0,
        errors: Vec::new(),
        estimate_measurable: true,
    };

    if let Some(process) = &rule.requires_process_closed {
        if is_process_running(process) {
            result.reason = Some(format!("{} est en cours d'exécution.", process));
            return result;
        }
    }

    let roots = super::rules::expand_paths(rule);
    let mut valid_roots = Vec::new();
    for candidate in roots {
        if let Ok(canonical) = safety::validate_rule_root(&candidate) {
            if !valid_roots.contains(&canonical) {
                valid_roots.push(canonical);
            }
        }
    }

    if valid_roots.is_empty() {
        result.reason = Some("Aucun dossier cible présent sur ce poste.".to_string());
        return result;
    }

    let mut seen_bytes = 0u64;
    let mut deleted_bytes = 0u64;
    let mut deleted_files = 0u64;
    let mut skipped = 0u64;
    let mut errors: Vec<String> = Vec::new();
    let mut error_count = 0u64;
    let mut cancelled = false;
    let mut timed_out = false;

    for root in &valid_roots {
        let stats = walk_rule(
            root,
            rule,
            opts,
            cancel,
            visited,
            &mut |path, meta, parent| delete_file(path, meta, parent),
        );
        seen_bytes += stats.seen_bytes;
        deleted_bytes += stats.handled_bytes;
        deleted_files += stats.handled_files;
        skipped += stats.skipped_reparse + stats.skipped_excluded + stats.skipped_young;
        error_count += stats.error_count;
        for message in stats.errors {
            if errors.len() < MAX_ERROR_MESSAGES {
                errors.push(message);
            }
        }
        cancelled = cancelled || stats.cancelled;
        timed_out = timed_out || stats.timed_out;
        if cancelled || timed_out {
            break;
        }
    }

    result.estimated_bytes = seen_bytes;
    result.deleted_bytes = deleted_bytes;
    result.deleted_files = deleted_files;
    result.skipped_files = skipped;
    result.error_count = error_count;
    result.errors = errors;

    if cancelled {
        result.status = "partial".to_string();
        result.reason = Some("Nettoyage annulé par l'utilisateur.".to_string());
    } else if timed_out {
        result.status = "partial".to_string();
        result.reason = Some("Délai maximal atteint : nettoyage partiel.".to_string());
    } else if error_count > 0 {
        result.status = "partial".to_string();
        result.reason = Some(format!(
            "{} fichier(s) n'ont pas pu être supprimés.",
            error_count
        ));
    } else {
        result.status = "cleaned".to_string();
    }

    result
}

/// Script natif associé à une action de maintenance (aucune interpolation).
pub fn native_action_script(action: &str) -> Option<(&'static str, Duration, &'static str)> {
    match action {
        "recycle_bin" => Some((
            "$ErrorActionPreference = 'Stop'\n\
             Clear-RecycleBin -Force -ErrorAction Stop\n\
             Write-Output 'Corbeille videe.'",
            Duration::from_secs(5 * 60),
            "le vidage de la corbeille",
        )),
        "delivery_optimization" => Some((
            "$ErrorActionPreference = 'Stop'\n\
             Delete-DeliveryOptimizationCache -Force -ErrorAction Stop\n\
             Write-Output 'Cache Delivery Optimization vide.'",
            Duration::from_secs(15 * 60),
            "le vidage du cache Delivery Optimization",
        )),
        "component_store" => Some((
            "$ErrorActionPreference = 'Stop'\n\
             & \"$env:SystemRoot\\System32\\Dism.exe\" /Online /Cleanup-Image /StartComponentCleanup\n\
             if ($LASTEXITCODE -ne 0) { throw \"DISM a retourne le code $LASTEXITCODE.\" }\n\
             Write-Output 'Magasin de composants nettoye.'",
            Duration::from_secs(60 * 60),
            "la maintenance du magasin de composants",
        )),
        _ => None,
    }
}

/// Construit un reçu à partir des résultats de règles.
pub fn build_receipt(
    started_at: String,
    started_instant: Instant,
    rules: Vec<RuleResult>,
    cancelled: bool,
    timed_out: bool,
) -> CleanupReceipt {
    let total_estimated_bytes = rules.iter().map(|r| r.estimated_bytes).sum();
    let total_deleted_bytes = rules.iter().map(|r| r.deleted_bytes).sum();
    let total_deleted_files = rules.iter().map(|r| r.deleted_files).sum();
    let total_skipped_files = rules.iter().map(|r| r.skipped_files).sum();
    let total_errors = rules.iter().map(|r| r.error_count).sum();

    CleanupReceipt {
        id: format!("cleanup-{}", crate::util::now_secs()),
        started_at,
        finished_at: crate::util::now_iso(),
        duration_secs: started_instant.elapsed().as_secs(),
        cancelled,
        timed_out,
        rules,
        total_estimated_bytes,
        total_deleted_bytes,
        total_deleted_files,
        total_skipped_files,
        total_errors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::rules;
    use std::fs;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("neoget-engine-{}", name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn opts() -> EngineOptions {
        EngineOptions::new(Vec::new(), Duration::from_secs(60))
    }

    #[test]
    fn process_name_validation_rejects_injection() {
        assert!(!is_process_running("msedge.exe & del"));
        assert!(!is_process_running("not-an-exe"));
    }

    #[test]
    fn scan_counts_only_matching_files() {
        let root = temp_root("scan");
        fs::write(root.join("a.dmp"), vec![0u8; 100]).unwrap();
        fs::write(root.join("b.txt"), vec![0u8; 500]).unwrap();
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("sub").join("c.dmp"), vec![0u8; 50]).unwrap();

        let rule = rules::rule_by_id("crash_dumps").unwrap();
        let mut custom = rule.clone();
        custom.paths = vec![rules::RulePath {
            base: "TEMP".to_string(),
            subpath: "neoget-engine-scan".to_string(),
        }];

        let options = opts();
        let cancel = CancelFlag::new();
        let mut visited = HashSet::new();
        let report = scan_rule(&custom, &options, &cancel, &mut visited);

        assert_eq!(report.file_count, 2);
        assert_eq!(report.estimated_bytes, 150);
        assert!(report.available);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn clean_deletes_only_matching_files_and_keeps_tree() {
        let root = temp_root("clean");
        fs::write(root.join("a.dmp"), vec![0u8; 10]).unwrap();
        fs::write(root.join("keep.txt"), vec![0u8; 10]).unwrap();
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("sub").join("b.dmp"), vec![0u8; 20]).unwrap();

        let mut custom = rules::rule_by_id("crash_dumps").unwrap().clone();
        custom.paths = vec![rules::RulePath {
            base: "TEMP".to_string(),
            subpath: "neoget-engine-clean".to_string(),
        }];

        let options = opts();
        let cancel = CancelFlag::new();
        let mut visited = HashSet::new();
        let result = clean_rule(&custom, &options, &cancel, &mut visited);

        assert_eq!(result.status, "cleaned");
        assert_eq!(result.deleted_files, 2);
        assert_eq!(result.deleted_bytes, 30);
        assert!(root.join("keep.txt").exists());
        assert!(root.join("sub").exists());
        assert!(!root.join("a.dmp").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cancelled_run_reports_partial() {
        let root = temp_root("cancel");
        fs::write(root.join("a.dmp"), vec![0u8; 10]).unwrap();

        let mut custom = rules::rule_by_id("crash_dumps").unwrap().clone();
        custom.paths = vec![rules::RulePath {
            base: "TEMP".to_string(),
            subpath: "neoget-engine-cancel".to_string(),
        }];

        let options = opts();
        let cancel = CancelFlag::new();
        cancel.cancel();
        let mut visited = HashSet::new();
        let result = clean_rule(&custom, &options, &cancel, &mut visited);

        assert_eq!(result.status, "partial");
        assert_eq!(result.deleted_files, 0);
        assert!(root.join("a.dmp").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn exclusions_are_applied() {
        let root = temp_root("exclude");
        fs::write(root.join("keep.dmp"), vec![0u8; 10]).unwrap();
        fs::write(root.join("drop.dmp"), vec![0u8; 10]).unwrap();

        let mut custom = rules::rule_by_id("crash_dumps").unwrap().clone();
        custom.paths = vec![rules::RulePath {
            base: "TEMP".to_string(),
            subpath: "neoget-engine-exclude".to_string(),
        }];

        let mut options = opts();
        options.exclusions = vec!["*keep.dmp".to_string()];
        let cancel = CancelFlag::new();
        let mut visited = HashSet::new();
        let result = clean_rule(&custom, &options, &cancel, &mut visited);

        assert_eq!(result.deleted_files, 1);
        assert!(root.join("keep.dmp").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn young_files_are_skipped_when_min_age_is_set() {
        let root = temp_root("young");
        fs::write(root.join("fresh.dmp"), vec![0u8; 10]).unwrap();

        let mut custom = rules::rule_by_id("crash_dumps").unwrap().clone();
        custom.min_age_days = 1;
        custom.paths = vec![rules::RulePath {
            base: "TEMP".to_string(),
            subpath: "neoget-engine-young".to_string(),
        }];

        let options = opts();
        let cancel = CancelFlag::new();
        let mut visited = HashSet::new();
        let result = clean_rule(&custom, &options, &cancel, &mut visited);

        assert_eq!(result.deleted_files, 0);
        assert!(result.skipped_files >= 1);
        assert!(root.join("fresh.dmp").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn readonly_file_is_deleted_after_attribute_reset() {
        let root = temp_root("readonly");
        let file = root.join("ro.dmp");
        fs::write(&file, vec![0u8; 10]).unwrap();
        let mut permissions = fs::metadata(&file).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&file, permissions).unwrap();

        let mut custom = rules::rule_by_id("crash_dumps").unwrap().clone();
        custom.paths = vec![rules::RulePath {
            base: "TEMP".to_string(),
            subpath: "neoget-engine-readonly".to_string(),
        }];

        let options = opts();
        let cancel = CancelFlag::new();
        let mut visited = HashSet::new();
        let result = clean_rule(&custom, &options, &cancel, &mut visited);

        assert_eq!(result.deleted_files, 1, "erreurs : {:?}", result.errors);
        assert!(!file.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn junction_targets_are_never_deleted() {
        let root = temp_root("junction");
        let outside = temp_root("junction-outside");
        fs::write(outside.join("secret.dmp"), vec![0u8; 42]).unwrap();

        let link = root.join("linked");
        let status = Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &link.to_string_lossy(),
                &outside.to_string_lossy(),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status();

        if status.map(|s| s.success()).unwrap_or(false) {
            let mut custom = rules::rule_by_id("crash_dumps").unwrap().clone();
            custom.paths = vec![rules::RulePath {
                base: "TEMP".to_string(),
                subpath: "neoget-engine-junction".to_string(),
            }];

            let options = opts();
            let cancel = CancelFlag::new();
            let mut visited = HashSet::new();
            let result = clean_rule(&custom, &options, &cancel, &mut visited);

            assert_eq!(result.deleted_files, 0);
            assert!(
                outside.join("secret.dmp").exists(),
                "un fichier hors périmètre a été supprimé"
            );
        }

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn contents_mode_prunes_empty_directories() {
        let root = temp_root("prune");
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/file.tmp"), vec![0u8; 5]).unwrap();

        let mut custom = rules::rule_by_id("user_temp").unwrap().clone();
        custom.min_age_days = 0;
        custom.paths = vec![rules::RulePath {
            base: "TEMP".to_string(),
            subpath: "neoget-engine-prune".to_string(),
        }];

        let options = opts();
        let cancel = CancelFlag::new();
        let mut visited = HashSet::new();
        let result = clean_rule(&custom, &options, &cancel, &mut visited);

        assert_eq!(result.deleted_files, 1);
        assert!(!root.join("a").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn native_actions_are_allowlisted() {
        assert!(native_action_script("recycle_bin").is_some());
        assert!(native_action_script("delivery_optimization").is_some());
        assert!(native_action_script("component_store").is_some());
        assert!(native_action_script("format_disk").is_none());
        let (_, _, _) = native_action_script("component_store").unwrap();
    }

    #[test]
    fn component_store_script_never_uses_resetbase() {
        let (script, _, _) = native_action_script("component_store").unwrap();
        assert!(!script.to_lowercase().contains("resetbase"));
    }

    #[test]
    fn receipt_totals_are_consistent() {
        let rules_results = vec![
            RuleResult {
                id: "a".into(),
                name: "A".into(),
                status: "cleaned".into(),
                reason: None,
                estimated_bytes: 100,
                deleted_bytes: 90,
                deleted_files: 3,
                skipped_files: 1,
                error_count: 0,
                errors: vec![],
                estimate_measurable: true,
            },
            RuleResult {
                id: "b".into(),
                name: "B".into(),
                status: "partial".into(),
                reason: None,
                estimated_bytes: 50,
                deleted_bytes: 10,
                deleted_files: 1,
                skipped_files: 2,
                error_count: 2,
                errors: vec!["x".into()],
                estimate_measurable: true,
            },
        ];
        let receipt = build_receipt(
            crate::util::now_iso(),
            Instant::now(),
            rules_results,
            false,
            false,
        );
        assert_eq!(receipt.total_estimated_bytes, 150);
        assert_eq!(receipt.total_deleted_bytes, 100);
        assert_eq!(receipt.total_deleted_files, 4);
        assert_eq!(receipt.total_skipped_files, 3);
        assert_eq!(receipt.total_errors, 2);
    }
}
