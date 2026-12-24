//! Optimisations Windows déclaratives, appliquées nativement.
//!
//! Chaque optimisation est décrite par des entrées de registre typées. Toute
//! application capture d'abord l'état réel précédent dans une sauvegarde
//! vérifiable, puis écrit, puis relit pour confirmer. La restauration
//! réapplique l'état capturé, ce qui rend l'opération réellement réversible.

use crate::journal::{self, BackupEntry, BackupItem};
use crate::registry::{self, RegValue};
use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Entrée de registre pilotée par une optimisation.
#[derive(Debug, Clone)]
pub struct TweakEntry {
    pub hive: &'static str,
    pub key: &'static str,
    pub name: &'static str,
    pub on_value: RegValue,
    pub off_value: RegValue,
}

/// Action spécifique ne relevant pas d'une simple valeur de registre.
#[derive(Debug, Clone)]
pub enum CustomAction {
    /// Création ou suppression d'une clé (menu contextuel classique).
    KeyPresence {
        hive: &'static str,
        key: &'static str,
    },
    /// Commande système (hibernation).
    PowercfgHibernate,
}

/// Définition complète d'une optimisation.
#[derive(Debug, Clone)]
pub struct TweakDef {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub risk: &'static str,
    pub requires_admin: bool,
    pub restart_required: Option<&'static str>,
    pub entries: Vec<TweakEntry>,
    pub custom: Option<CustomAction>,
}

/// État d'une optimisation, tel que présenté à l'interface.
#[derive(Debug, Clone, Serialize)]
pub struct WindowsTweak {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub risk: String,
    pub enabled: bool,
    pub requires_admin: bool,
    pub restart_required: Option<String>,
    pub reversible: bool,
}

/// Résultat d'une application d'optimisation.
#[derive(Debug, Clone, Serialize)]
pub struct TweakApplyResult {
    pub id: String,
    pub enabled: bool,
    pub message: String,
    pub backup_id: String,
    pub reversible: bool,
}

const fn dword(value: u32) -> RegValue {
    RegValue::Dword(value)
}

fn text(value: &'static str) -> RegValue {
    RegValue::String(value.to_string())
}

macro_rules! entry {
    ($hive:expr, $key:expr, $name:expr, $on:expr, $off:expr) => {
        TweakEntry {
            hive: $hive,
            key: $key,
            name: $name,
            on_value: $on,
            off_value: $off,
        }
    };
}

const EXPLORER_ADVANCED: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced";

/// Catalogue des optimisations prises en charge.
pub fn catalog() -> Vec<TweakDef> {
    vec![
        TweakDef {
            id: "show_file_extensions",
            name: "Afficher les extensions de fichiers",
            description: "Affiche l'extension de chaque fichier dans l'Explorateur.",
            category: "Explorateur",
            risk: "low",
            requires_admin: false,
            restart_required: Some("Explorateur"),
            entries: vec![entry!( "HKCU", EXPLORER_ADVANCED, "HideFileExt", dword(0), dword(1) )],
            custom: None,
        },
        TweakDef {
            id: "show_hidden_files",
            name: "Afficher les fichiers cachés",
            description: "Rend visibles les fichiers et dossiers cachés.",
            category: "Explorateur",
            risk: "low",
            requires_admin: false,
            restart_required: Some("Explorateur"),
            entries: vec![entry!( "HKCU", EXPLORER_ADVANCED, "Hidden", dword(1), dword(2) )],
            custom: None,
        },
        TweakDef {
            id: "compact_explorer",
            name: "Vue compacte de l'Explorateur",
            description: "Réduit l'espacement des lignes dans les listes de fichiers.",
            category: "Explorateur",
            risk: "low",
            requires_admin: false,
            restart_required: Some("Explorateur"),
            entries: vec![entry!( "HKCU", EXPLORER_ADVANCED, "UseCompactMode", dword(1), dword(0) )],
            custom: None,
        },
        TweakDef {
            id: "launch_to_this_pc",
            name: "Ouvrir l'Explorateur sur Ce PC",
            description: "Remplace l'accueil « Accès rapide » par la vue des lecteurs.",
            category: "Explorateur",
            risk: "low",
            requires_admin: false,
            restart_required: Some("Explorateur"),
            entries: vec![entry!( "HKCU", EXPLORER_ADVANCED, "LaunchTo", dword(1), dword(2) )],
            custom: None,
        },
        TweakDef {
            id: "classic_context_menu",
            name: "Menu contextuel classique",
            description: "Restaure le menu contextuel Windows 10 dans l'Explorateur.",
            category: "Menus contextuels",
            risk: "low",
            requires_admin: false,
            restart_required: Some("Explorateur"),
            entries: vec![],
            custom: Some(CustomAction::KeyPresence {
                hive: "HKCU",
                key: "Software\\Classes\\CLSID\\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\\InprocServer32",
            }),
        },
        TweakDef {
            id: "clipboard_history",
            name: "Historique du presse-papiers",
            description: "Active la conservation des éléments copiés (Win+V).",
            category: "Personnalisation",
            risk: "low",
            requires_admin: false,
            restart_required: None,
            entries: vec![entry!(
                "HKCU",
                "Software\\Microsoft\\Clipboard",
                "EnableClipboardHistory",
                dword(1),
                dword(0)
            )],
            custom: None,
        },
        TweakDef {
            id: "taskbar_seconds",
            name: "Secondes dans l'horloge",
            description: "Affiche les secondes dans l'horloge de la barre des tâches.",
            category: "Barre des tâches",
            risk: "low",
            requires_admin: false,
            restart_required: Some("Explorateur"),
            entries: vec![entry!(
                "HKCU",
                EXPLORER_ADVANCED,
                "ShowSecondsInSystemClock",
                dword(1),
                dword(0)
            )],
            custom: None,
        },
        TweakDef {
            id: "hide_widgets",
            name: "Masquer le bouton Widgets",
            description: "Retire le bouton Widgets de la barre des tâches.",
            category: "Barre des tâches",
            risk: "low",
            requires_admin: false,
            restart_required: Some("Explorateur"),
            entries: vec![entry!( "HKCU", EXPLORER_ADVANCED, "TaskbarDa", dword(0), dword(1) )],
            custom: None,
        },
        TweakDef {
            id: "taskbar_left_align",
            name: "Aligner la barre des tâches à gauche",
            description: "Replace les boutons de la barre des tâches à gauche.",
            category: "Barre des tâches",
            risk: "low",
            requires_admin: false,
            restart_required: Some("Explorateur"),
            entries: vec![entry!( "HKCU", EXPLORER_ADVANCED, "TaskbarAl", dword(0), dword(1) )],
            custom: None,
        },
        TweakDef {
            id: "taskbar_end_task",
            name: "Bouton « Fin de tâche »",
            description: "Ajoute l'option de fin de tâche au menu de la barre des tâches.",
            category: "Barre des tâches",
            risk: "low",
            requires_admin: false,
            restart_required: Some("Explorateur"),
            entries: vec![entry!(
                "HKCU",
                "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\\TaskbarDeveloperSettings",
                "TaskbarEndTask",
                dword(1),
                dword(0)
            )],
            custom: None,
        },
        TweakDef {
            id: "dark_mode",
            name: "Mode sombre",
            description: "Applique le thème sombre aux applications et au système.",
            category: "Personnalisation",
            risk: "low",
            requires_admin: false,
            restart_required: None,
            entries: vec![
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                    "AppsUseLightTheme",
                    dword(0),
                    dword(1)
                ),
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                    "SystemUsesLightTheme",
                    dword(0),
                    dword(1)
                ),
            ],
            custom: None,
        },
        TweakDef {
            id: "disable_game_dvr",
            name: "Désactiver Xbox Game DVR",
            description: "Désactive l'enregistrement en arrière-plan et les captures automatiques.",
            category: "Performance",
            risk: "low",
            requires_admin: false,
            restart_required: None,
            entries: vec![
                entry!( "HKCU", "System\\GameConfigStore", "GameDVR_Enabled", dword(0), dword(1) ),
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\GameDVR",
                    "AppCaptureEnabled",
                    dword(0),
                    dword(1)
                ),
            ],
            custom: None,
        },
        TweakDef {
            id: "disable_mouse_acceleration",
            name: "Désactiver l'accélération de la souris",
            description: "Rend le déplacement du pointeur proportionnel au mouvement physique.",
            category: "Performance",
            risk: "low",
            requires_admin: false,
            restart_required: None,
            entries: vec![
                entry!( "HKCU", "Control Panel\\Mouse", "MouseSpeed", text("0"), text("1") ),
                entry!( "HKCU", "Control Panel\\Mouse", "MouseThreshold1", text("0"), text("6") ),
                entry!( "HKCU", "Control Panel\\Mouse", "MouseThreshold2", text("0"), text("10") ),
            ],
            custom: None,
        },
        TweakDef {
            id: "reduce_suggestions",
            name: "Réduire les suggestions et contenus sponsorisés",
            description: "Désactive les suggestions de contenu et l'installation silencieuse d'applications.",
            category: "Confidentialité",
            risk: "low",
            requires_admin: false,
            restart_required: None,
            entries: vec![
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo",
                    "Enabled",
                    dword(0),
                    dword(1)
                ),
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager",
                    "ContentDeliveryAllowed",
                    dword(0),
                    dword(1)
                ),
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager",
                    "OemPreInstalledAppsEnabled",
                    dword(0),
                    dword(1)
                ),
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager",
                    "PreInstalledAppsEnabled",
                    dword(0),
                    dword(1)
                ),
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager",
                    "SilentInstalledAppsEnabled",
                    dword(0),
                    dword(1)
                ),
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager",
                    "SubscribedContent-338387Enabled",
                    dword(0),
                    dword(1)
                ),
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager",
                    "SubscribedContent-338388Enabled",
                    dword(0),
                    dword(1)
                ),
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager",
                    "SubscribedContent-338389Enabled",
                    dword(0),
                    dword(1)
                ),
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager",
                    "SubscribedContent-353694Enabled",
                    dword(0),
                    dword(1)
                ),
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager",
                    "SubscribedContent-353696Enabled",
                    dword(0),
                    dword(1)
                ),
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager",
                    "SystemPaneSuggestionsEnabled",
                    dword(0),
                    dword(1)
                ),
            ],
            custom: None,
        },
        TweakDef {
            id: "disable_copilot",
            name: "Désactiver Copilot",
            description: "Désactive l'assistant Copilot par stratégie utilisateur.",
            category: "Confidentialité",
            risk: "medium",
            requires_admin: false,
            restart_required: Some("Session"),
            entries: vec![entry!(
                "HKCU",
                "Software\\Policies\\Microsoft\\Windows\\WindowsCopilot",
                "TurnOffWindowsCopilot",
                dword(1),
                dword(0)
            )],
            custom: None,
        },
        TweakDef {
            id: "disable_bing_search",
            name: "Désactiver la recherche web Bing",
            description: "Limite la recherche du menu Démarrer aux fichiers locaux.",
            category: "Confidentialité",
            risk: "medium",
            requires_admin: false,
            restart_required: Some("Explorateur"),
            entries: vec![entry!(
                "HKCU",
                "Software\\Policies\\Microsoft\\Windows\\Explorer",
                "DisableSearchBoxSuggestions",
                dword(1),
                dword(0)
            )],
            custom: None,
        },
        TweakDef {
            id: "speed_up_menus",
            name: "Accélérer l'affichage des menus",
            description: "Supprime le délai d'affichage des menus et le délai de démarrage.",
            category: "Performance",
            risk: "low",
            requires_admin: false,
            restart_required: Some("Session"),
            entries: vec![
                entry!( "HKCU", "Control Panel\\Desktop", "MenuShowDelay", text("0"), text("400") ),
                entry!(
                    "HKCU",
                    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Serialize",
                    "StartupDelayInMSec",
                    dword(0),
                    dword(1000)
                ),
            ],
            custom: None,
        },
        TweakDef {
            id: "numlock_on_boot",
            name: "Activer Verr Num au démarrage",
            description: "Active le pavé numérique pour la session courante au démarrage.",
            category: "Personnalisation",
            risk: "low",
            requires_admin: false,
            restart_required: Some("Session"),
            entries: vec![entry!(
                "HKCU",
                "Control Panel\\Keyboard",
                "InitialKeyboardIndicators",
                text("2"),
                text("0")
            )],
            custom: None,
        },
        TweakDef {
            id: "disable_hibernation",
            name: "Désactiver l'hibernation",
            description: "Supprime le fichier hiberfil.sys et le démarrage rapide. Libère plusieurs gigaoctets.",
            category: "Alimentation",
            risk: "medium",
            requires_admin: true,
            restart_required: None,
            entries: vec![],
            custom: Some(CustomAction::PowercfgHibernate),
        },
    ]
}

/// Indique si un identifiant d'optimisation est pris en charge.
pub fn is_supported_tweak_id(id: &str) -> bool {
    catalog().iter().any(|tweak| tweak.id == id)
}

fn find_tweak(id: &str) -> Result<TweakDef, String> {
    catalog()
        .into_iter()
        .find(|tweak| tweak.id == id)
        .ok_or_else(|| format!("Optimisation inconnue : {}", id))
}

fn run_program(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Impossible d'exécuter {} : {}", program, e))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(format!(
            "{} a retourné une erreur : {}",
            program,
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// Lit l'état réel d'une optimisation.
pub fn read_state(tweak: &TweakDef) -> bool {
    match &tweak.custom {
        Some(CustomAction::KeyPresence { hive, key }) => {
            registry::key_exists(hive, key).unwrap_or(false)
        }
        Some(CustomAction::PowercfgHibernate) => !hibernation_file_present(),
        None => tweak.entries.iter().all(|entry| {
            registry::query_value(entry.hive, entry.key, entry.name)
                .ok()
                .flatten()
                .map(|value| value == entry.on_value)
                .unwrap_or(false)
        }),
    }
}

fn hibernation_file_present() -> bool {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
    std::path::PathBuf::from(format!("{}\\hiberfil.sys", drive)).exists()
}

/// État de toutes les optimisations.
pub fn list_tweaks() -> Vec<WindowsTweak> {
    catalog()
        .iter()
        .map(|tweak| WindowsTweak {
            id: tweak.id.to_string(),
            name: tweak.name.to_string(),
            description: tweak.description.to_string(),
            category: tweak.category.to_string(),
            risk: tweak.risk.to_string(),
            enabled: read_state(tweak),
            requires_admin: tweak.requires_admin,
            restart_required: tweak.restart_required.map(|value| value.to_string()),
            reversible: true,
        })
        .collect()
}

/// Applique une optimisation en sauvegardant l'état précédent.
pub fn apply_tweak(id: &str, enabled: bool) -> Result<TweakApplyResult, String> {
    let tweak = find_tweak(id)?;

    // 1. Capture de l'état réel avant toute écriture.
    let mut items: Vec<BackupItem> = Vec::new();
    for entry in &tweak.entries {
        let previous = registry::query_value(entry.hive, entry.key, entry.name)?;
        items.push(BackupItem::Registry {
            hive: entry.hive.to_string(),
            key: entry.key.to_string(),
            name: entry.name.to_string(),
            previous,
        });
    }
    match &tweak.custom {
        Some(CustomAction::KeyPresence { hive, key }) => {
            let existed = registry::key_exists(hive, key)?;
            items.push(BackupItem::KeyPresence {
                hive: hive.to_string(),
                key: key.to_string(),
                existed,
            });
        }
        Some(CustomAction::PowercfgHibernate) => {
            items.push(BackupItem::Command {
                program: "powercfg.exe".to_string(),
                args: vec!["/hibernate".to_string(), "on".to_string()],
                description: "Réactivation de l'hibernation".to_string(),
            });
        }
        None => {}
    }

    let label = format!(
        "{} ({})",
        tweak.name,
        if enabled { "activé" } else { "désactivé" }
    );
    let backup = BackupEntry::new("tweak", &label, items, None);
    journal::append_backup(&backup)?;

    // 2. Écriture.
    let mut failures: Vec<String> = Vec::new();
    for entry in &tweak.entries {
        let value = if enabled {
            &entry.on_value
        } else {
            &entry.off_value
        };
        if let Err(e) = registry::set_value(entry.hive, entry.key, entry.name, value) {
            failures.push(e);
        }
    }
    match &tweak.custom {
        Some(CustomAction::KeyPresence { hive, key }) => {
            let result = if enabled {
                registry::create_key(hive, key)
            } else {
                registry::delete_key(hive, key)
            };
            if let Err(e) = result {
                failures.push(e);
            }
        }
        Some(CustomAction::PowercfgHibernate) => {
            let arg = if enabled { "off" } else { "on" };
            if let Err(e) = run_program("powercfg.exe", &["/hibernate", arg]) {
                failures.push(e);
            }
        }
        None => {}
    }

    if !failures.is_empty() {
        return Err(format!(
            "Application partielle de « {} ». Sauvegarde {} disponible pour restauration. {}",
            tweak.name,
            backup.id,
            failures.join(" | ")
        ));
    }

    // 3. Relecture de confirmation.
    let applied = read_state(&tweak);
    if applied != enabled {
        return Err(format!(
            "L'état de « {} » n'a pas pu être confirmé après écriture. Sauvegarde {} disponible.",
            tweak.name, backup.id
        ));
    }

    Ok(TweakApplyResult {
        id: tweak.id.to_string(),
        enabled,
        message: format!(
            "{} : {}.",
            tweak.name,
            if enabled { "activé" } else { "désactivé" }
        ),
        backup_id: backup.id,
        reversible: true,
    })
}

/// Restaure une sauvegarde (registre, clés, commandes, services, tâches).
pub fn restore_backup(id: &str) -> Result<String, String> {
    let entries = journal::load_backups();
    let entry = entries
        .iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| format!("Sauvegarde introuvable : {}", id))?;

    if !entry.verify() {
        return Err(
            "Sauvegarde altérée : l'empreinte d'intégrité ne correspond plus. Restauration refusée."
                .to_string(),
        );
    }
    if entry.restored_at.is_some() {
        return Err("Cette sauvegarde a déjà été restaurée.".to_string());
    }

    let mut failures: Vec<String> = Vec::new();
    for item in &entry.items {
        if let Err(e) = restore_item(item) {
            failures.push(e);
        }
    }

    if !failures.is_empty() {
        return Err(format!(
            "Restauration partielle de « {} » : {}",
            entry.label,
            failures.join(" | ")
        ));
    }

    journal::mark_restored(id)?;
    Ok(format!(
        "« {} » restauré à son état précédent.",
        entry.label
    ))
}

fn restore_item(item: &BackupItem) -> Result<(), String> {
    match item {
        BackupItem::Registry {
            hive,
            key,
            name,
            previous,
        } => match previous {
            Some(value) => registry::set_value(hive, key, name, value),
            None => registry::delete_value(hive, key, name),
        },
        BackupItem::KeyPresence { hive, key, existed } => {
            if *existed {
                registry::create_key(hive, key)
            } else {
                registry::delete_key(hive, key)
            }
        }
        BackupItem::Command { program, args, .. } => {
            let borrowed: Vec<&str> = args.iter().map(|a| a.as_str()).collect();
            run_program(program, &borrowed).map(|_| ())
        }
        BackupItem::Service {
            name,
            previous_start_type,
        } => run_program("sc.exe", &["config", name, "start=", previous_start_type]).map(|_| ()),
        BackupItem::Task {
            task_path,
            task_name,
            previous_enabled,
        } => {
            let flag = if *previous_enabled {
                "/ENABLE"
            } else {
                "/DISABLE"
            };
            run_program(
                "schtasks.exe",
                &[
                    "/Change",
                    "/TN",
                    &format!("{}{}", task_path, task_name),
                    flag,
                ],
            )
            .map(|_| ())
        }
    }
}

/// Restaure plusieurs sauvegardes en une seule opération.
pub fn restore_backups(ids: &[String]) -> Result<Vec<String>, String> {
    if ids.is_empty() {
        return Err("Aucune sauvegarde sélectionnée.".to_string());
    }
    let mut messages = Vec::new();
    let mut failures = Vec::new();
    for id in ids {
        match restore_backup(id) {
            Ok(message) => messages.push(message),
            Err(e) => failures.push(format!("{} : {}", id, e)),
        }
    }
    if !failures.is_empty() {
        return Err(format!(
            "Certaines restaurations ont échoué : {}",
            failures.join(" | ")
        ));
    }
    Ok(messages)
}

/// Commandes Tauri : état des optimisations.
#[tauri::command]
pub async fn get_windows_tweaks() -> Result<Vec<WindowsTweak>, String> {
    tokio::task::spawn_blocking(list_tweaks)
        .await
        .map_err(|e| format!("Lecture des optimisations interrompue : {}", e))
}

/// Commandes Tauri : application d'une optimisation avec sauvegarde préalable.
#[tauri::command]
pub async fn apply_windows_tweak(
    manager: tauri::State<'_, crate::operations::OperationManager>,
    id: String,
    enabled: bool,
) -> Result<TweakApplyResult, String> {
    if !is_supported_tweak_id(&id) {
        return Err(format!("Optimisation inconnue : {}", id));
    }
    let _permit = manager.try_exclusive()?;

    tokio::task::spawn_blocking(move || apply_tweak(&id, enabled))
        .await
        .map_err(|e| format!("Application interrompue : {}", e))?
}

/// Sauvegardes système disponibles.
#[tauri::command]
pub fn backup_list() -> Vec<BackupEntry> {
    journal::load_backups()
}

/// Restauration d'une sauvegarde individuelle.
#[tauri::command]
pub async fn backup_restore(id: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || restore_backup(&id))
        .await
        .map_err(|e| format!("Restauration interrompue : {}", e))?
}

/// Restauration groupée.
#[tauri::command]
pub async fn backup_restore_many(ids: Vec<String>) -> Result<Vec<String>, String> {
    tokio::task::spawn_blocking(move || restore_backups(&ids))
        .await
        .map_err(|e| format!("Restauration interrompue : {}", e))?
}

/// Suppression d'une entrée de sauvegarde de l'historique.
#[tauri::command]
pub fn backup_delete(id: String) -> Result<(), String> {
    journal::delete_backup(&id)
}

/// Création facultative d'un point de restauration Windows.
#[tauri::command]
pub async fn create_restore_point(description: String) -> Result<String, String> {
    let label: String = description
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .take(60)
        .collect();
    let label = if label.trim().is_empty() {
        "NeoGet".to_string()
    } else {
        label
    };

    let script = format!(
        "$ErrorActionPreference = 'Stop'\n\
         Checkpoint-Computer -Description '{}' -RestorePointType MODIFY_SETTINGS\n\
         Write-Output 'Point de restauration cree.'",
        label.replace('\'', "''")
    );

    crate::commands::run_powershell_action(
        &script,
        std::time::Duration::from_secs(5 * 60),
        "la création du point de restauration",
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_consistent() {
        let catalog = catalog();
        assert!(catalog.len() >= 15);
        let mut ids = std::collections::HashSet::new();
        for tweak in &catalog {
            assert!(ids.insert(tweak.id), "doublon : {}", tweak.id);
            assert!(!tweak.name.trim().is_empty());
            assert!(!tweak.description.trim().is_empty());
            assert!(matches!(tweak.risk, "low" | "medium" | "high"));
            assert!(
                !tweak.entries.is_empty() || tweak.custom.is_some(),
                "{} : ni entrées ni action personnalisée",
                tweak.id
            );
        }
    }

    #[test]
    fn registry_entries_are_well_formed() {
        for tweak in catalog() {
            for entry in &tweak.entries {
                assert!(registry::normalize_hive(entry.hive).is_ok());
                assert!(!entry.key.trim().is_empty());
                assert!(!entry.name.trim().is_empty());
                assert_ne!(
                    entry.on_value, entry.off_value,
                    "{} : valeurs identiques",
                    tweak.id
                );
            }
        }
    }

    #[test]
    fn unknown_tweak_is_rejected() {
        assert!(!is_supported_tweak_id("unknown_tweak"));
        assert!(find_tweak("unknown_tweak").is_err());
        assert!(is_supported_tweak_id("dark_mode"));
    }

    #[test]
    fn no_tweak_touches_security_critical_keys() {
        const FORBIDDEN: &[&str] = &[
            "Windows Defender",
            "WindowsUpdate",
            "Firewall",
            "Security Center",
            "Windows Defender Security Center",
        ];
        for tweak in catalog() {
            for entry in &tweak.entries {
                for forbidden in FORBIDDEN {
                    assert!(
                        !entry.key.contains(forbidden),
                        "{} touche une zone critique : {}",
                        tweak.id,
                        entry.key
                    );
                }
            }
        }
    }

    #[test]
    fn restore_rejects_tampered_backup() {
        let mut entry = BackupEntry::new(
            "tweak",
            "Test",
            vec![BackupItem::Registry {
                hive: "HKCU".into(),
                key: "Software\\Test".into(),
                name: "Value".into(),
                previous: Some(RegValue::Dword(1)),
            }],
            None,
        );
        entry.items.clear();
        assert!(!entry.verify());
    }
}
