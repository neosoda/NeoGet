//! Journalisation persistante : reçus de nettoyage et sauvegardes système.
//!
//! Les fichiers sont stockés dans `%LOCALAPPDATA%\NeoGet`. Chaque sauvegarde
//! porte une empreinte SHA-256 de son contenu, vérifiée avant toute
//! restauration.

use crate::cleanup::engine::CleanupReceipt;
use crate::registry::RegValue;
use crate::util;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const MAX_RECEIPTS: usize = 200;
const MAX_BACKUPS: usize = 500;

/// Élément sauvegardé, restaurable individuellement.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BackupItem {
    /// Valeur de registre : `previous` est `None` si la valeur n'existait pas.
    Registry {
        hive: String,
        key: String,
        name: String,
        previous: Option<RegValue>,
    },
    /// Présence d'une clé entière (création ou suppression).
    KeyPresence {
        hive: String,
        key: String,
        existed: bool,
    },
    /// Commande de restauration (ex. `powercfg /hibernate on`).
    Command {
        program: String,
        args: Vec<String>,
        description: String,
    },
    /// État précédent d'un service Windows.
    Service {
        name: String,
        previous_start_type: String,
    },
    /// État précédent d'une tâche planifiée.
    Task {
        task_path: String,
        task_name: String,
        previous_enabled: bool,
    },
}

/// Entrée de sauvegarde.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupEntry {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub created_at: String,
    pub restored_at: Option<String>,
    pub restorable: bool,
    pub notes: Option<String>,
    pub items: Vec<BackupItem>,
    pub checksum: String,
}

impl BackupEntry {
    pub fn new(kind: &str, label: &str, items: Vec<BackupItem>, notes: Option<String>) -> Self {
        let checksum = compute_checksum(&items);
        Self {
            id: format!("{}-{}", kind, util::now_secs()),
            kind: kind.to_string(),
            label: label.to_string(),
            created_at: util::now_iso(),
            restored_at: None,
            restorable: true,
            notes,
            items,
            checksum,
        }
    }

    /// Vérifie l'intégrité du contenu sauvegardé.
    pub fn verify(&self) -> bool {
        compute_checksum(&self.items) == self.checksum
    }
}

/// Empreinte SHA-256 des éléments d'une sauvegarde.
pub fn compute_checksum(items: &[BackupItem]) -> String {
    let payload = serde_json::to_string(items).unwrap_or_default();
    util::sha256::hash_str(&payload)
}

fn history_dir() -> Result<PathBuf, String> {
    util::data_subdir("history")
}

fn backups_dir() -> Result<PathBuf, String> {
    util::data_subdir("backups")
}

fn receipts_path() -> Result<PathBuf, String> {
    Ok(history_dir()?.join("cleanup-receipts.json"))
}

fn backups_path() -> Result<PathBuf, String> {
    Ok(backups_dir()?.join("system-backups.json"))
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &std::path::Path) -> Vec<T> {
    let Ok(contents) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&contents).unwrap_or_default()
}

fn write_json<T: Serialize>(path: &std::path::Path, value: &[T]) -> Result<(), String> {
    let payload = serde_json::to_string_pretty(value)
        .map_err(|e| format!("Sérialisation impossible : {}", e))?;
    util::write_atomic(path, payload.as_bytes())
}

/// Reçus de nettoyage, du plus récent au plus ancien.
pub fn load_receipts() -> Vec<CleanupReceipt> {
    let Ok(path) = receipts_path() else {
        return Vec::new();
    };
    let mut receipts: Vec<CleanupReceipt> = read_json(&path);
    receipts.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    receipts
}

/// Ajoute un reçu de nettoyage (les plus anciens sont supprimés au-delà du cap).
pub fn append_receipt(receipt: &CleanupReceipt) -> Result<(), String> {
    let path = receipts_path()?;
    let mut receipts: Vec<CleanupReceipt> = read_json(&path);
    receipts.push(receipt.clone());
    receipts.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    receipts.truncate(MAX_RECEIPTS);
    write_json(&path, &receipts)
}

/// Sauvegardes système, de la plus récente à la plus ancienne.
pub fn load_backups() -> Vec<BackupEntry> {
    let Ok(path) = backups_path() else {
        return Vec::new();
    };
    let mut entries: Vec<BackupEntry> = read_json(&path);
    entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    entries
}

/// Ajoute une sauvegarde.
pub fn append_backup(entry: &BackupEntry) -> Result<(), String> {
    let path = backups_path()?;
    let mut entries: Vec<BackupEntry> = read_json(&path);
    entries.push(entry.clone());
    entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    entries.truncate(MAX_BACKUPS);
    write_json(&path, &entries)
}

/// Marque une sauvegarde comme restaurée.
pub fn mark_restored(id: &str) -> Result<BackupEntry, String> {
    let path = backups_path()?;
    let mut entries: Vec<BackupEntry> = read_json(&path);
    let entry = entries
        .iter_mut()
        .find(|entry| entry.id == id)
        .ok_or_else(|| format!("Sauvegarde introuvable : {}", id))?;
    entry.restored_at = Some(util::now_iso());
    let updated = entry.clone();
    write_json(&path, &entries)?;
    Ok(updated)
}

/// Supprime une sauvegarde de l'historique.
pub fn delete_backup(id: &str) -> Result<(), String> {
    let path = backups_path()?;
    let mut entries: Vec<BackupEntry> = read_json(&path);
    let before = entries.len();
    entries.retain(|entry| entry.id != id);
    if entries.len() == before {
        return Err(format!("Sauvegarde introuvable : {}", id));
    }
    write_json(&path, &entries)
}

/// Motifs d'exclusion configurés par l'utilisateur.
pub fn load_exclusions() -> Vec<String> {
    let Ok(dir) = util::data_subdir("settings") else {
        return Vec::new();
    };
    let path = dir.join("cleanup-exclusions.json");
    read_json::<String>(&path)
}

/// Enregistre les motifs d'exclusion après validation.
pub fn save_exclusions(patterns: &[String]) -> Result<Vec<String>, String> {
    let validated = validate_exclusions(patterns)?;
    let dir = util::data_subdir("settings")?;
    let path = dir.join("cleanup-exclusions.json");
    write_json(&path, &validated)?;
    Ok(validated)
}

/// Valide des motifs d'exclusion : ils ne peuvent que réduire le périmètre.
pub fn validate_exclusions(patterns: &[String]) -> Result<Vec<String>, String> {
    if patterns.len() > 100 {
        return Err("Trop de motifs d'exclusion (maximum 100).".to_string());
    }
    let mut out = Vec::new();
    for pattern in patterns {
        let trimmed = pattern.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.len() > 260 {
            return Err("Motif d'exclusion trop long (maximum 260 caractères).".to_string());
        }
        if trimmed.contains('\0') || trimmed.contains('\n') || trimmed.contains('\r') {
            return Err("Motif d'exclusion invalide.".to_string());
        }
        if !out.iter().any(|existing: &String| existing == trimmed) {
            out.push(trimmed.to_string());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::engine::RuleResult;

    fn sample_receipt(id: &str, started_at: &str) -> CleanupReceipt {
        CleanupReceipt {
            id: id.to_string(),
            started_at: started_at.to_string(),
            finished_at: started_at.to_string(),
            duration_secs: 1,
            cancelled: false,
            timed_out: false,
            rules: vec![RuleResult {
                id: "user_temp".into(),
                name: "Temporaires".into(),
                status: "cleaned".into(),
                reason: None,
                estimated_bytes: 10,
                deleted_bytes: 10,
                deleted_files: 1,
                skipped_files: 0,
                error_count: 0,
                errors: vec![],
                estimate_measurable: true,
            }],
            total_estimated_bytes: 10,
            total_deleted_bytes: 10,
            total_deleted_files: 1,
            total_skipped_files: 0,
            total_errors: 0,
        }
    }

    #[test]
    fn backup_checksum_detects_tampering() {
        let items = vec![BackupItem::Registry {
            hive: "HKCU".into(),
            key: "Software\\Test".into(),
            name: "Value".into(),
            previous: Some(RegValue::Dword(1)),
        }];
        let mut entry = BackupEntry::new("tweak", "Test", items, None);
        assert!(entry.verify());

        entry.items.push(BackupItem::KeyPresence {
            hive: "HKCU".into(),
            key: "Software\\Other".into(),
            existed: false,
        });
        assert!(!entry.verify(), "une sauvegarde altérée doit être détectée");
    }

    #[test]
    fn backup_items_serialize_with_type_tags() {
        let item = BackupItem::Service {
            name: "Spooler".into(),
            previous_start_type: "Automatic".into(),
        };
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("\"type\":\"service\""));
        let back: BackupItem = serde_json::from_str(&json).unwrap();
        match back {
            BackupItem::Service { name, .. } => assert_eq!(name, "Spooler"),
            _ => panic!("type attendu : service"),
        }
    }

    #[test]
    fn exclusions_are_validated_and_deduplicated() {
        let input = vec![
            "  C:\\Users\\moi\\Documents\\*  ".to_string(),
            "C:\\Users\\moi\\Documents\\*".to_string(),
            "   ".to_string(),
        ];
        let result = validate_exclusions(&input).unwrap();
        assert_eq!(result, vec!["C:\\Users\\moi\\Documents\\*".to_string()]);
    }

    #[test]
    fn exclusions_reject_control_characters_and_excess() {
        assert!(validate_exclusions(&["a\nb".to_string()]).is_err());
        assert!(validate_exclusions(&["x".repeat(300)]).is_err());
        let many: Vec<String> = (0..200).map(|i| format!("p{}", i)).collect();
        assert!(validate_exclusions(&many).is_err());
    }

    #[test]
    fn receipt_round_trip_is_lossless() {
        let receipt = sample_receipt("cleanup-1", "2026-12-24T10:00:00");
        let json = serde_json::to_string(&receipt).unwrap();
        let back: CleanupReceipt = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, receipt.id);
        assert_eq!(back.total_deleted_bytes, 10);
        assert_eq!(back.rules.len(), 1);
    }
}
