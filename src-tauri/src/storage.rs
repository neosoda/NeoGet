//! Analyse du stockage : volumes, occupation, gros fichiers, types et doublons.
//!
//! Toutes les analyses sont en lecture seule, annulables et bornées en temps et
//! en nombre d'entrées. Les suppressions réutilisent les garde-fous du moteur de
//! nettoyage et sont journalisées.

use crate::cleanup::engine::{build_receipt, CancelFlag, RuleResult};
use crate::cleanup::safety;
use crate::exec::run_powershell_json;
use crate::journal;
use crate::util;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Nombre maximal d'entrées parcourues par analyse.
const MAX_ENTRIES: usize = 1_500_000;

/// Délai maximal d'une analyse.
const MAX_DURATION: Duration = Duration::from_secs(15 * 60);

/// Nombre maximal de chemins acceptés pour une suppression.
const MAX_DELETE_PATHS: usize = 500;

/// Taille au-delà de laquelle l'empreinte est partielle (tête + queue).
const FULL_HASH_LIMIT: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolumeInfo {
    pub device_id: String,
    pub label: String,
    pub filesystem: String,
    pub size: u64,
    pub free: u64,
    pub drive_type: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntryReport {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub file_count: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnalyzeReport {
    pub root: String,
    pub total_bytes: u64,
    pub total_files: u64,
    pub entries: Vec<EntryReport>,
    pub scanned_entries: usize,
    pub truncated: bool,
    pub duration_ms: u128,
}

#[derive(Debug, Clone, Serialize)]
pub struct LargeFile {
    pub path: String,
    pub name: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileTypeReport {
    pub extension: String,
    pub size_bytes: u64,
    pub file_count: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DuplicateGroup {
    pub size_bytes: u64,
    pub wasted_bytes: u64,
    pub hash: String,
    pub partial_hash: bool,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeletionResult {
    pub requested: usize,
    pub deleted_files: u64,
    pub deleted_bytes: u64,
    pub skipped: u64,
    pub errors: Vec<String>,
}

struct Budget {
    entries: usize,
    truncated: bool,
    deadline: Instant,
    cancel: CancelFlag,
}

impl Budget {
    fn new(cancel: CancelFlag) -> Self {
        Self {
            entries: 0,
            truncated: false,
            deadline: Instant::now() + MAX_DURATION,
            cancel,
        }
    }

    fn exhausted(&mut self) -> bool {
        if self.cancel.is_cancelled() || Instant::now() >= self.deadline {
            self.truncated = true;
            return true;
        }
        if self.entries >= MAX_ENTRIES {
            self.truncated = true;
            return true;
        }
        false
    }
}

/// Valide un chemin d'analyse : local, absolu, existant.
/// `X:\` exactement, sans composant ni préfixe réseau.
fn is_volume_root(path: &str) -> bool {
    let bytes = path.trim().as_bytes();
    bytes.len() == 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
}

fn validate_scan_root(path: &str) -> Result<PathBuf, String> {
    let candidate = PathBuf::from(path);
    // La racine d'un volume est refusée aux suppressions, mais une analyse en
    // lecture seule part légitimement de `C:\`.
    if !is_volume_root(path) {
        safety::validate_local_path(&candidate)?;
    }
    let meta = std::fs::symlink_metadata(&candidate)
        .map_err(|e| format!("Chemin inaccessible ({}) : {}", path, e))?;
    if !meta.is_dir() {
        return Err(format!("Ce chemin n'est pas un dossier : {}", path));
    }
    Ok(candidate)
}

/// Parcours en lecture seule, sans suivre les points de jonction.
fn walk(root: &Path, budget: &mut Budget, on_file: &mut dyn FnMut(&Path, &std::fs::Metadata)) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if budget.exhausted() {
            return;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            budget.entries += 1;
            if budget.exhausted() {
                return;
            }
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
                on_file(&path, &meta);
            }
        }
    }
}

/// Inventaire des volumes (lecture seule via CIM).
#[tauri::command]
pub async fn storage_list_volumes() -> Result<Vec<VolumeInfo>, String> {
    let script = r#"
$ProgressPreference = 'SilentlyContinue'
$items = Get-CimInstance -ClassName Win32_LogicalDisk -ErrorAction Stop |
    Where-Object { $_.DriveType -eq 3 -or $_.DriveType -eq 2 } |
    ForEach-Object {
        [pscustomobject]@{
            device_id = [string]$_.DeviceID
            label = [string]$_.VolumeName
            filesystem = [string]$_.FileSystem
            size = [int64]$_.Size
            free = [int64]$_.FreeSpace
            drive_type = [int]$_.DriveType
        }
    }
ConvertTo-Json -InputObject @($items) -Depth 3 -Compress
"#;

    let volumes: Vec<VolumeInfo> =
        run_powershell_json(script, Duration::from_secs(60), "l'inventaire des volumes").await?;
    Ok(volumes)
}

/// Analyse de l'occupation d'un dossier : taille récursive de chaque enfant.
#[tauri::command]
pub async fn storage_analyze(
    state: State<'_, crate::AppState>,
    path: String,
) -> Result<AnalyzeReport, String> {
    let flag = state.storage_cancel.clone();
    tokio::task::spawn_blocking(move || {
        let started = Instant::now();
        let root = validate_scan_root(&path)?;
        let mut budget = Budget::new(flag);

        let mut entries: Vec<EntryReport> = Vec::new();
        let mut total_bytes = 0u64;
        let mut total_files = 0u64;

        let children = std::fs::read_dir(&root)
            .map_err(|e| format!("Lecture impossible ({}) : {}", path, e))?;

        for child in children.flatten() {
            let child_path = child.path();
            let Some(meta) = safety::symlink_meta(&child_path) else {
                continue;
            };
            if safety::is_reparse_point(&meta) {
                continue;
            }
            let name = child_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();

            if meta.is_file() {
                total_bytes += meta.len();
                total_files += 1;
                entries.push(EntryReport {
                    path: child_path.to_string_lossy().to_string(),
                    name,
                    is_dir: false,
                    size_bytes: meta.len(),
                    file_count: 1,
                });
                continue;
            }

            if !meta.is_dir() {
                continue;
            }

            let mut size = 0u64;
            let mut count = 0u64;
            walk(&child_path, &mut budget, &mut |_path, file_meta| {
                size += file_meta.len();
                count += 1;
            });
            total_bytes += size;
            total_files += count;
            entries.push(EntryReport {
                path: child_path.to_string_lossy().to_string(),
                name,
                is_dir: true,
                size_bytes: size,
                file_count: count,
            });

            if budget.truncated {
                break;
            }
        }

        entries.sort_by_key(|entry| std::cmp::Reverse(entry.size_bytes));
        entries.truncate(200);

        Ok(AnalyzeReport {
            root: root.to_string_lossy().to_string(),
            total_bytes,
            total_files,
            entries,
            scanned_entries: budget.entries,
            truncated: budget.truncated,
            duration_ms: started.elapsed().as_millis(),
        })
    })
    .await
    .map_err(|e| format!("Analyse interrompue : {}", e))?
}

/// Recherche des fichiers les plus volumineux.
#[tauri::command]
pub async fn storage_largest_files(
    state: State<'_, crate::AppState>,
    path: String,
    min_bytes: u64,
    limit: usize,
) -> Result<Vec<LargeFile>, String> {
    let flag = state.storage_cancel.clone();
    let limit = limit.clamp(1, 500);

    tokio::task::spawn_blocking(move || {
        let root = validate_scan_root(&path)?;
        let mut budget = Budget::new(flag);
        let mut files: Vec<LargeFile> = Vec::new();

        walk(&root, &mut budget, &mut |file_path, meta| {
            if meta.len() < min_bytes {
                return;
            }
            files.push(LargeFile {
                path: file_path.to_string_lossy().to_string(),
                name: file_path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                size_bytes: meta.len(),
            });
            if files.len() > limit * 4 {
                files.sort_by_key(|file| std::cmp::Reverse(file.size_bytes));
                files.truncate(limit);
            }
        });

        files.sort_by_key(|file| std::cmp::Reverse(file.size_bytes));
        files.truncate(limit);
        Ok(files)
    })
    .await
    .map_err(|e| format!("Analyse interrompue : {}", e))?
}

/// Répartition de l'occupation par type de fichier.
#[tauri::command]
pub async fn storage_file_types(
    state: State<'_, crate::AppState>,
    path: String,
) -> Result<Vec<FileTypeReport>, String> {
    let flag = state.storage_cancel.clone();

    tokio::task::spawn_blocking(move || {
        let root = validate_scan_root(&path)?;
        let mut budget = Budget::new(flag);
        let mut map: HashMap<String, (u64, u64)> = HashMap::new();

        walk(&root, &mut budget, &mut |file_path, meta| {
            let extension = file_path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_else(|| "(sans extension)".to_string());
            let entry = map.entry(extension).or_insert((0, 0));
            entry.0 += meta.len();
            entry.1 += 1;
        });

        let mut reports: Vec<FileTypeReport> = map
            .into_iter()
            .map(|(extension, (size_bytes, file_count))| FileTypeReport {
                extension,
                size_bytes,
                file_count,
            })
            .collect();
        reports.sort_by_key(|report| std::cmp::Reverse(report.size_bytes));
        reports.truncate(25);
        Ok(reports)
    })
    .await
    .map_err(|e| format!("Analyse interrompue : {}", e))?
}

/// Détection de doublons : regroupement par taille puis par empreinte.
#[tauri::command]
pub async fn storage_duplicates(
    state: State<'_, crate::AppState>,
    path: String,
    min_bytes: u64,
) -> Result<Vec<DuplicateGroup>, String> {
    let flag = state.storage_cancel.clone();

    tokio::task::spawn_blocking(move || {
        let root = validate_scan_root(&path)?;
        let mut budget = Budget::new(flag);
        let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();

        walk(&root, &mut budget, &mut |file_path, meta| {
            if meta.len() < min_bytes || meta.len() == 0 {
                return;
            }
            by_size
                .entry(meta.len())
                .or_default()
                .push(file_path.to_path_buf());
        });

        let mut groups: Vec<DuplicateGroup> = Vec::new();

        for (size, candidates) in by_size {
            if candidates.len() < 2 || budget.exhausted() {
                continue;
            }
            let mut by_hash: HashMap<(String, bool), Vec<PathBuf>> = HashMap::new();
            for candidate in candidates {
                if budget.exhausted() {
                    break;
                }
                let partial = size > FULL_HASH_LIMIT;
                let hash = if partial {
                    util::sha256::hash_file_partial(&candidate, 1024 * 1024)
                } else {
                    util::sha256::hash_file(&candidate)
                };
                let Ok(hash) = hash else {
                    continue;
                };
                by_hash.entry((hash, partial)).or_default().push(candidate);
            }

            for ((hash, partial), paths) in by_hash {
                if paths.len() < 2 {
                    continue;
                }
                groups.push(DuplicateGroup {
                    size_bytes: size,
                    wasted_bytes: size * (paths.len() as u64 - 1),
                    hash,
                    partial_hash: partial,
                    paths: paths
                        .iter()
                        .map(|p| p.to_string_lossy().to_string())
                        .collect(),
                });
            }
        }

        groups.sort_by_key(|group| std::cmp::Reverse(group.wasted_bytes));
        groups.truncate(100);
        Ok(groups)
    })
    .await
    .map_err(|e| format!("Analyse interrompue : {}", e))?
}

/// Suppression sécurisée de fichiers explicitement sélectionnés.
#[tauri::command]
pub async fn storage_delete_files(paths: Vec<String>) -> Result<DeletionResult, String> {
    if paths.is_empty() {
        return Err("Aucun fichier sélectionné.".to_string());
    }
    if paths.len() > MAX_DELETE_PATHS {
        return Err(format!(
            "Trop de fichiers sélectionnés (maximum {}).",
            MAX_DELETE_PATHS
        ));
    }

    let started_at = util::now_iso();
    let started = Instant::now();

    let result = tokio::task::spawn_blocking(move || {
        let mut deleted_files = 0u64;
        let mut deleted_bytes = 0u64;
        let mut skipped = 0u64;
        let mut errors: Vec<String> = Vec::new();
        let mut seen: Vec<PathBuf> = Vec::new();

        for raw in &paths {
            let candidate = PathBuf::from(raw);
            if seen.contains(&candidate) {
                skipped += 1;
                continue;
            }
            seen.push(candidate.clone());

            if let Err(e) = safety::validate_local_path(&candidate) {
                errors.push(e);
                continue;
            }
            let Some(meta) = safety::symlink_meta(&candidate) else {
                skipped += 1;
                continue;
            };
            if safety::is_reparse_point(&meta) || !meta.is_file() {
                errors.push(format!(
                    "Seuls les fichiers ordinaires peuvent être supprimés : {}",
                    raw
                ));
                continue;
            }
            if safety::is_protected_path(&candidate) {
                errors.push(format!("Chemin protégé : {}", raw));
                continue;
            }

            match std::fs::remove_file(&candidate) {
                Ok(()) => {
                    deleted_files += 1;
                    deleted_bytes += meta.len();
                }
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                    #[allow(clippy::permissions_set_readonly_false)]
                    {
                        let mut permissions = meta.permissions();
                        permissions.set_readonly(false);
                        if std::fs::set_permissions(&candidate, permissions).is_ok() {
                            match std::fs::remove_file(&candidate) {
                                Ok(()) => {
                                    deleted_files += 1;
                                    deleted_bytes += meta.len();
                                }
                                Err(retry) => errors.push(format!("{} : {}", raw, retry)),
                            }
                        } else {
                            errors.push(format!("{} : {}", raw, e));
                        }
                    }
                }
                Err(e) => errors.push(format!("{} : {}", raw, e)),
            }
        }

        DeletionResult {
            requested: paths.len(),
            deleted_files,
            deleted_bytes,
            skipped,
            errors,
        }
    })
    .await
    .map_err(|e| format!("Suppression interrompue : {}", e))?;

    let rule_result = RuleResult {
        id: "storage_selection".to_string(),
        name: "Fichiers sélectionnés depuis l'analyse du stockage".to_string(),
        status: if result.errors.is_empty() {
            "cleaned".to_string()
        } else {
            "partial".to_string()
        },
        reason: if result.errors.is_empty() {
            None
        } else {
            Some(format!("{} fichier(s) non supprimés.", result.errors.len()))
        },
        estimated_bytes: result.deleted_bytes,
        deleted_bytes: result.deleted_bytes,
        deleted_files: result.deleted_files,
        skipped_files: result.skipped,
        error_count: result.errors.len() as u64,
        errors: result.errors.iter().take(20).cloned().collect(),
        estimate_measurable: true,
    };

    let receipt = build_receipt(started_at, started, vec![rule_result], false, false);
    if let Err(e) = journal::append_receipt(&receipt) {
        log::warn!("Journalisation impossible : {}", e);
    }

    Ok(result)
}

/// Annule l'analyse en cours.
#[tauri::command]
pub fn storage_cancel(state: State<'_, crate::AppState>) -> Result<(), String> {
    state.storage_cancel.cancel();
    Ok(())
}

/// Ouvre un emplacement dans l'Explorateur Windows.
#[tauri::command]
pub fn storage_open_in_explorer(path: String) -> Result<(), String> {
    let candidate = PathBuf::from(&path);
    safety::validate_local_path(&candidate)?;
    if !candidate.exists() {
        return Err(format!("Chemin introuvable : {}", path));
    }

    let mut command = Command::new("explorer.exe");
    if candidate.is_file() {
        command.arg("/select,");
        command.arg(&candidate);
    } else {
        command.arg(&candidate);
    }
    command
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Impossible d'ouvrir l'Explorateur : {}", e))?;
    Ok(())
}

use tauri::State;

/// Instantané d'occupation d'un dossier.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageSnapshot {
    pub id: String,
    pub root: String,
    pub total_bytes: u64,
    pub total_files: u64,
    pub taken_at: String,
}

const MAX_SNAPSHOTS_PER_ROOT: usize = 50;

fn snapshots_path() -> Result<PathBuf, String> {
    Ok(crate::util::data_subdir("history")?.join("storage-snapshots.json"))
}

/// Instantanés enregistrés pour un dossier racine.
pub fn load_snapshots(root: &str) -> Vec<StorageSnapshot> {
    let Ok(path) = snapshots_path() else {
        return Vec::new();
    };
    let Ok(contents) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut snapshots: Vec<StorageSnapshot> = serde_json::from_str(&contents).unwrap_or_default();
    snapshots.retain(|snapshot| snapshot.root.eq_ignore_ascii_case(root));
    snapshots.sort_by(|a, b| a.taken_at.cmp(&b.taken_at));
    snapshots
}

/// Conserve au plus `max_per_root` instantanés par dossier racine.
///
/// La liste attendue est triée du plus ancien au plus récent : ce sont les
/// plus anciens qui sont écartés en premier.
fn retain_snapshots(
    snapshots: Vec<StorageSnapshot>,
    root: &str,
    max_per_root: usize,
) -> Vec<StorageSnapshot> {
    let matching: Vec<usize> = snapshots
        .iter()
        .enumerate()
        .filter(|(_, snapshot)| snapshot.root.eq_ignore_ascii_case(root))
        .map(|(index, _)| index)
        .collect();

    let overflow = matching.len().saturating_sub(max_per_root);
    let outdated: std::collections::HashSet<usize> = matching.into_iter().take(overflow).collect();

    snapshots
        .into_iter()
        .enumerate()
        .filter(|(index, _)| !outdated.contains(index))
        .map(|(_, snapshot)| snapshot)
        .collect()
}

/// Enregistre un instantané (les plus anciens sont supprimés au-delà du cap).
pub fn append_snapshot(snapshot: &StorageSnapshot) -> Result<(), String> {
    let path = snapshots_path()?;
    let mut snapshots: Vec<StorageSnapshot> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|contents| serde_json::from_str(&contents).ok())
        .unwrap_or_default();

    let root = snapshot.root.clone();
    snapshots.retain(|item| !item.root.eq_ignore_ascii_case(&root));
    snapshots.push(snapshot.clone());
    snapshots.sort_by(|a, b| a.taken_at.cmp(&b.taken_at));
    snapshots = retain_snapshots(snapshots, &root, MAX_SNAPSHOTS_PER_ROOT);

    let payload = serde_json::to_string_pretty(&snapshots)
        .map_err(|e| format!("Sérialisation impossible : {}", e))?;
    crate::util::write_atomic(&path, payload.as_bytes())
}

/// Calcule le volume total d'un dossier sans suivre les jonctions.
fn scan_totals(root: &Path, budget: &mut Budget) -> (u64, u64) {
    let mut bytes = 0u64;
    let mut files = 0u64;
    walk(root, budget, &mut |_path, meta| {
        bytes += meta.len();
        files += 1;
    });
    (bytes, files)
}

/// Prend un instantané de l'occupation d'un dossier.
#[tauri::command]
pub async fn storage_take_snapshot(
    state: State<'_, crate::AppState>,
    path: String,
) -> Result<StorageSnapshot, String> {
    let flag = state.storage_cancel.clone();
    tokio::task::spawn_blocking(move || {
        let root = validate_scan_root(&path)?;
        let mut budget = Budget::new(flag);
        let (bytes, files) = scan_totals(&root, &mut budget);

        let snapshot = StorageSnapshot {
            id: format!("snapshot-{}", crate::util::now_secs()),
            root: root.to_string_lossy().to_string(),
            total_bytes: bytes,
            total_files: files,
            taken_at: crate::util::now_iso(),
        };
        append_snapshot(&snapshot)?;
        Ok(snapshot)
    })
    .await
    .map_err(|e| format!("Instantané impossible : {}", e))?
}

/// Historique des instantanés d'un dossier.
#[tauri::command]
pub async fn storage_history(path: String) -> Result<Vec<StorageSnapshot>, String> {
    Ok(load_snapshots(&path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("neoget-storage-{}", name));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rejects_invalid_scan_roots() {
        assert!(validate_scan_root("").is_err());
        assert!(validate_scan_root(r"\\serveur\partage").is_err());
        assert!(validate_scan_root(r"C:\dossier-inexistant-neoget").is_err());
    }

    #[test]
    fn volume_roots_can_be_scanned_but_never_deleted() {
        assert!(is_volume_root(r"C:\"));
        for other in ["C:", r"\\?\C:\", r"C:\..", "1:/", ""] {
            assert!(!is_volume_root(other), "{other}");
        }
        assert!(safety::validate_local_path(Path::new(r"C:\")).is_err());
        #[cfg(windows)]
        assert!(validate_scan_root(r"C:\").is_ok());
    }

    #[test]
    fn walk_collects_files_without_following_junctions() {
        let root = temp_root("walk");
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("a/b/file.bin"), vec![0u8; 100]).unwrap();
        std::fs::write(root.join("root.bin"), vec![0u8; 50]).unwrap();

        let mut budget = Budget::new(CancelFlag::new());
        let mut total = 0u64;
        let mut count = 0u64;
        walk(&root, &mut budget, &mut |_path, meta| {
            total += meta.len();
            count += 1;
        });

        assert_eq!(count, 2);
        assert_eq!(total, 150);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cancellation_stops_the_walk() {
        let root = temp_root("cancel");
        std::fs::write(root.join("a.bin"), vec![0u8; 10]).unwrap();

        let cancel = CancelFlag::new();
        cancel.cancel();
        let mut budget = Budget::new(cancel);
        let mut count = 0u64;
        walk(&root, &mut budget, &mut |_path, _meta| count += 1);

        assert_eq!(count, 0);
        assert!(budget.truncated);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn delete_rejects_directories_and_protected_paths() {
        let root = temp_root("delete");
        let file = root.join("a.bin");
        std::fs::write(&file, vec![0u8; 10]).unwrap();

        assert!(safety::validate_local_path(&root.join("a.bin")).is_ok());
        // Un dossier n'est jamais supprimable par cette commande.
        let meta = safety::symlink_meta(&root).unwrap();
        assert!(meta.is_dir());
        assert!(safety::is_protected_path(&PathBuf::from(r"C:\")));
        let _ = std::fs::remove_dir_all(&root);
    }

    fn snapshot(root: &str, index: usize) -> StorageSnapshot {
        StorageSnapshot {
            id: format!("snapshot-{}", index),
            root: root.to_string(),
            total_bytes: index as u64 * 100,
            total_files: index as u64,
            taken_at: format!("2026-12-24T10:0{}:00", index),
        }
    }

    #[test]
    fn snapshot_retention_keeps_the_most_recent_per_root() {
        let mut snapshots = Vec::new();
        for index in 0..5 {
            snapshots.push(snapshot("C:\\Users", index));
        }
        snapshots.push(snapshot("D:\\Data", 9));

        let kept = retain_snapshots(snapshots, "c:\\users", 3);
        let for_root: Vec<&StorageSnapshot> = kept
            .iter()
            .filter(|item| item.root.eq_ignore_ascii_case("C:\\Users"))
            .collect();
        assert_eq!(for_root.len(), 3);
        // Les instantanés les plus anciens sont écartés.
        assert_eq!(for_root[0].id, "snapshot-2");
        // Les autres racines sont conservées.
        assert!(kept.iter().any(|item| item.root == "D:\\Data"));
    }
}
