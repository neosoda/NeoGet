//! Gestionnaire de services Windows.
//!
//! Les services critiques sont explicitement protégés : ils ne peuvent pas être
//! désactivés ni arrêtés depuis l'interface. Chaque modification de type de
//! démarrage est précédée d'une sauvegarde vérifiable, donc réversible.

use crate::journal::{self, BackupEntry, BackupItem};
use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Services dont le démarrage ou l'arrêt ne doit jamais être modifié depuis
/// l'interface : la stabilité du poste en dépend.
const PROTECTED_SERVICES: &[&str] = &[
    "RpcSs",
    "DcomLaunch",
    "Winmgmt",
    "SamSs",
    "LsaSs",
    "SecurityHealthService",
    "Power",
    "PlugPlay",
    "ProfSvc",
    "Themes",
    "AudioEndpointBuilder",
    "CryptSvc",
    "EventLog",
    "Schedule",
    "BITS",
    "wuauserv",
    "UsoSvc",
    "WaaSMedicSvc",
    "TrustedInstaller",
    "WinDefend",
    "WdFilter",
    "Sense",
    "MpsSvc",
    "seclogon",
    "nsi",
    "Dhcp",
    "Dnscache",
    "LanmanServer",
    "LanmanWorkstation",
    "NlaSvc",
    "netprofm",
    "Ncrypt",
    "KeyIso",
    "TPMBaseServices",
    "InstallService",
    "msiserver",
    "DoSvc",
    "Dnscache",
    "Wcmsvc",
    "gpsvc",
    "DPS",
    "StateRepository",
];

/// Type de démarrage gérable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartMode {
    Auto,
    Manual,
    Disabled,
}

impl StartMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            StartMode::Auto => "auto",
            StartMode::Manual => "manual",
            StartMode::Disabled => "disabled",
        }
    }

    /// Valeur acceptée par `sc.exe config`.
    pub fn sc_value(&self) -> &'static str {
        match self {
            StartMode::Auto => "auto",
            StartMode::Manual => "demand",
            StartMode::Disabled => "disabled",
        }
    }

    /// Interprète les libellés Win32_Service (Auto / Manual / Disabled).
    pub fn from_cim(label: &str) -> StartMode {
        match label.trim().to_lowercase().as_str() {
            "auto" | "automatic" | "automatic (delayed start)" | "auto (delayed start)" => {
                StartMode::Auto
            }
            "disabled" => StartMode::Disabled,
            _ => StartMode::Manual,
        }
    }
}

/// Service Windows tel que présenté à l'interface.
#[derive(Debug, Clone, Serialize)]
pub struct WindowsService {
    pub name: String,
    pub display_name: String,
    pub state: String,
    pub start_mode: String,
    pub start_name: String,
    pub path_name: String,
    pub description: String,
    pub critical: bool,
    pub managed: bool,
}

/// Valide un nom de service Windows.
fn validate_service_name(name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Nom de service manquant.".to_string());
    }
    if trimmed.len() > 200 {
        return Err("Nom de service trop long.".to_string());
    }
    let valid = trimmed.chars().all(|c| {
        c.is_ascii_alphanumeric()
            || matches!(c, '.' | '_' | '-' | '\\' | '$' | ' ' | '(' | ')' | '@')
    });
    if !valid {
        return Err(format!("Nom de service invalide : {}", trimmed));
    }
    Ok(())
}

/// Indique si un service est protégé.
pub fn is_protected_service(name: &str) -> bool {
    let lowered = name.trim().to_lowercase();
    PROTECTED_SERVICES
        .iter()
        .any(|protected| protected.eq_ignore_ascii_case(&lowered))
}

fn run_sc(args: &[&str]) -> Result<String, String> {
    let output = Command::new("sc.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Impossible d'exécuter sc.exe : {}", e))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Err(
            format!("sc.exe a retourné une erreur : {} {}", stderr, stdout)
                .trim()
                .to_string(),
        )
    }
}

/// Lit le type de démarrage réel d'un service (`sc qc`).
pub fn query_start_mode(name: &str) -> Result<StartMode, String> {
    validate_service_name(name)?;
    let output = run_sc(&["qc", name])?;
    for line in output.lines() {
        let lowered = line.to_lowercase();
        if lowered.contains("start type") {
            if lowered.contains("auto start") {
                return Ok(StartMode::Auto);
            }
            if lowered.contains("disabled") {
                return Ok(StartMode::Disabled);
            }
            if lowered.contains("demand start") {
                return Ok(StartMode::Manual);
            }
        }
    }
    Ok(StartMode::Manual)
}

/// Change le type de démarrage d'un service, avec sauvegarde préalable.
pub fn set_start_mode(name: &str, mode: StartMode) -> Result<String, String> {
    validate_service_name(name)?;
    if is_protected_service(name) {
        return Err(format!(
            "Le service « {} » est critique pour le système : sa modification est refusée.",
            name
        ));
    }
    if mode == StartMode::Disabled {
        return Err(
            "La désactivation complète d'un service n'est pas autorisée depuis NeoGet : utilisez le mode Manuel."
                .to_string(),
        );
    }

    let previous = query_start_mode(name)?;
    if previous == mode {
        return Ok(format!(
            "Le service « {} » est déjà en démarrage {}.",
            name,
            mode.as_str()
        ));
    }

    let backup = BackupEntry::new(
        "service",
        &format!("{} ({} -> {})", name, previous.as_str(), mode.as_str()),
        vec![BackupItem::Service {
            name: name.to_string(),
            previous_start_type: previous.as_str().to_string(),
        }],
        Some("Type de démarrage d'un service Windows".to_string()),
    );
    journal::append_backup(&backup)?;

    run_sc(&["config", name, &format!("start={}", mode.sc_value())])?;

    let applied = query_start_mode(name)?;
    if applied != mode {
        return Err(format!(
            "Le type de démarrage de « {} » n'a pas pu être confirmé. Sauvegarde {} disponible.",
            name, backup.id
        ));
    }

    Ok(format!(
        "Service « {} » : démarrage {} (sauvegarde {}).",
        name,
        mode.as_str(),
        backup.id
    ))
}

/// Démarre un service non critique.
pub fn start_service(name: &str) -> Result<String, String> {
    validate_service_name(name)?;
    if is_protected_service(name) {
        return Err(format!(
            "Le service « {} » est critique : son démarrage manuel est refusé.",
            name
        ));
    }
    run_sc(&["start", name])?;
    Ok(format!("Service « {} » démarré.", name))
}

/// Arrête un service non critique.
pub fn stop_service(name: &str) -> Result<String, String> {
    validate_service_name(name)?;
    if is_protected_service(name) {
        return Err(format!(
            "Le service « {} » est critique : son arrêt est refusé.",
            name
        ));
    }
    run_sc(&["stop", name])?;
    Ok(format!("Service « {} » arrêté.", name))
}

/// Liste les services Windows (lecture seule).
#[tauri::command]
pub async fn list_windows_services() -> Result<Vec<WindowsService>, String> {
    let script = r#"
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'

$items = Get-CimInstance -ClassName Win32_Service -ErrorAction Stop |
    Sort-Object DisplayName |
    ForEach-Object {
        [pscustomobject]@{
            name = [string]$_.Name
            display_name = [string]$_.DisplayName
            state = [string]$_.State
            start_mode = [string]$_.StartMode
            start_name = [string]$_.StartName
            path_name = [string]$_.PathName
            description = [string]$_.Description
        }
    }

ConvertTo-Json -InputObject @($items) -Depth 4 -Compress
"#;

    let raw: Vec<CimService> = crate::commands::run_powershell_json(
        script,
        std::time::Duration::from_secs(90),
        "le listing des services",
    )
    .await?;

    Ok(raw
        .into_iter()
        .map(|service| {
            let critical = is_protected_service(&service.name);
            WindowsService {
                critical,
                managed: !critical,
                name: service.name,
                display_name: service.display_name,
                state: service.state,
                start_mode: StartMode::from_cim(&service.start_mode)
                    .as_str()
                    .to_string(),
                start_name: service.start_name,
                path_name: service.path_name,
                description: service.description,
            }
        })
        .collect())
}

/// Service brut renvoyé par CIM.
#[derive(Debug, Clone, serde::Deserialize)]
struct CimService {
    #[serde(default)]
    name: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    start_mode: String,
    #[serde(default)]
    start_name: String,
    #[serde(default)]
    path_name: String,
    #[serde(default)]
    description: String,
}

/// Change le type de démarrage d'un service (commande Tauri).
#[tauri::command]
pub async fn set_service_start_type(
    manager: tauri::State<'_, crate::operations::OperationManager>,
    name: String,
    start_mode: String,
) -> Result<String, String> {
    let _permit = manager.try_exclusive()?;
    let mode = match start_mode.trim().to_lowercase().as_str() {
        "auto" | "automatic" => StartMode::Auto,
        "manual" | "demand" => StartMode::Manual,
        other => {
            return Err(format!(
                "Type de démarrage non supporté : {}. Utilisez auto ou manual.",
                other
            ))
        }
    };

    tokio::task::spawn_blocking(move || set_start_mode(&name, mode))
        .await
        .map_err(|e| format!("Modification interrompue : {}", e))?
}

/// Démarre un service non critique (commande Tauri).
#[tauri::command]
pub async fn start_windows_service(
    manager: tauri::State<'_, crate::operations::OperationManager>,
    name: String,
) -> Result<String, String> {
    let _permit = manager.try_exclusive()?;
    tokio::task::spawn_blocking(move || start_service(&name))
        .await
        .map_err(|e| format!("Démarrage interrompu : {}", e))?
}

/// Arrête un service non critique (commande Tauri).
#[tauri::command]
pub async fn stop_windows_service(
    manager: tauri::State<'_, crate::operations::OperationManager>,
    name: String,
) -> Result<String, String> {
    let _permit = manager.try_exclusive()?;
    tokio::task::spawn_blocking(move || stop_service(&name))
        .await
        .map_err(|e| format!("Arrêt interrompu : {}", e))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critical_services_are_protected() {
        assert!(is_protected_service("WinDefend"));
        assert!(is_protected_service("windefend"));
        assert!(is_protected_service("RpcSs"));
        assert!(!is_protected_service("DiagTrack"));
        assert!(!is_protected_service("Everything"));
    }

    #[test]
    fn service_names_are_validated() {
        assert!(validate_service_name("DiagTrack").is_ok());
        assert!(validate_service_name("Dhcp\\Dhcp").is_ok());
        assert!(validate_service_name("").is_err());
        assert!(validate_service_name("Bad;Service").is_err());
        assert!(validate_service_name("Bad\nService").is_err());
    }

    #[test]
    fn start_mode_parsing_covers_cim_labels() {
        assert_eq!(StartMode::from_cim("Auto"), StartMode::Auto);
        assert_eq!(
            StartMode::from_cim("Automatic (Delayed Start)"),
            StartMode::Auto
        );
        assert_eq!(StartMode::from_cim("Manual"), StartMode::Manual);
        assert_eq!(StartMode::from_cim("Disabled"), StartMode::Disabled);
    }

    #[test]
    fn sc_values_are_correct() {
        assert_eq!(StartMode::Auto.sc_value(), "auto");
        assert_eq!(StartMode::Manual.sc_value(), "demand");
        assert_eq!(StartMode::Disabled.sc_value(), "disabled");
    }
}
