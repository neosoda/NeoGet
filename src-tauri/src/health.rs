//! System Doctor : contrôles de santé, sévérité et actions correctives.
//!
//! Les contrôles sont lus sans modifier le poste. Les actions correctives sont
//! explicites, natives à Windows et réservées aux cas réellement dégradés.

use crate::commands::run_powershell_json;
use crate::registry;
use crate::storage::VolumeInfo;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Gravité d'un contrôle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Ok,
    Warning,
    Error,
}

/// Contrôle de santé.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthCheck {
    pub id: String,
    pub label: String,
    pub severity: Severity,
    pub detail: String,
    pub recommendation: String,
    /// Identifiant de l'action corrective proposée, le cas échéant.
    pub action: Option<String>,
    pub action_label: Option<String>,
}

/// Faits bruts collectés par PowerShell (lecture seule).
#[derive(Debug, Clone, Deserialize, Default)]
struct RawFacts {
    #[serde(default)]
    disk_health: String,
    #[serde(default)]
    disk_count: u32,
    #[serde(default)]
    realtime_protection: Option<bool>,
    #[serde(default)]
    update_service: String,
}

const FACTS_SCRIPT: &str = r#"
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'

$diskHealth = 'inconnu'
$diskCount = 0
try {
    $disks = @(Get-PhysicalDisk -ErrorAction Stop)
    $diskCount = $disks.Count
    $states = @($disks | ForEach-Object { [string]$_.HealthStatus })
    if ($states.Count -gt 0) { $diskHealth = ($states | Select-Object -Unique) -join ',' }
} catch {}

$realtime = $null
$antivirus = $null
try {
    $mp = Get-MpComputerStatus -ErrorAction Stop
    $realtime = [bool]$mp.RealTimeProtectionEnabled
    $antivirus = [bool]$mp.AntivirusEnabled
} catch {}

$updateService = 'inconnu'
try {
    $svc = Get-Service -Name wuauserv -ErrorAction Stop
    $updateService = [string]$svc.Status
} catch {}

$pendingUpdates = 0
try {
    $pendingUpdates = @(
        Get-WindowsUpdateLog -ErrorAction Stop -LogPath "$env:TEMP\NeoGetWU.log" -ErrorAction SilentlyContinue
    ).Count
} catch {}

[pscustomobject]@{
    disk_health = $diskHealth
    disk_count = [uint32]$diskCount
    realtime_protection = $realtime
    antivirus_enabled = $antivirus
    update_service = $updateService
    pending_update_count = [uint32]$pendingUpdates
} | ConvertTo-Json -Compress
"#;

/// Détecte un redémarrage en attente via les clés de registre officielles.
fn pending_reboot() -> Option<String> {
    // Clés dont la simple présence signale un redémarrage en attente.
    for key in [
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Component Based Servicing\\RebootPending",
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WindowsUpdate\\Auto Update\\RebootRequired",
    ] {
        if registry::key_exists("HKEY_LOCAL_MACHINE", key).unwrap_or(false) {
            return Some(key.to_string());
        }
    }

    // Opérations de renommage de fichiers en attente.
    if registry::query_value(
        "HKEY_LOCAL_MACHINE",
        "SYSTEM\\CurrentControlSet\\Control\\Session Manager",
        "PendingFileRenameOperations",
    )
    .ok()
    .flatten()
    .is_some()
    {
        return Some("PendingFileRenameOperations".to_string());
    }

    None
}

/// Exécute l'ensemble des contrôles.
pub async fn run_checks(volumes: &[VolumeInfo]) -> Result<Vec<HealthCheck>, String> {
    let facts: RawFacts = run_powershell_json(
        FACTS_SCRIPT,
        Duration::from_secs(120),
        "le diagnostic de santé",
    )
    .await?;
    Ok(build_checks(&facts, volumes))
}

/// Transforme les faits bruts en contrôles exploitables.
fn build_checks(facts: &RawFacts, volumes: &[VolumeInfo]) -> Vec<HealthCheck> {
    let mut checks: Vec<HealthCheck> = Vec::new();

    // 1. Redémarrage en attente
    match pending_reboot() {
        Some(_) => checks.push(HealthCheck {
            id: "pending_reboot".into(),
            label: "Redémarrage en attente".into(),
            severity: Severity::Warning,
            detail: "Windows a des opérations en attente qui ne seront finalisées qu'après un redémarrage.".into(),
            recommendation: "Redémarrez le poste pour finaliser la mise à jour ou la maintenance.".into(),
            action: None,
            action_label: None,
        }),
        None => checks.push(HealthCheck {
            id: "pending_reboot".into(),
            label: "Redémarrage en attente".into(),
            severity: Severity::Ok,
            detail: "Aucune opération système en attente de redémarrage.".into(),
            recommendation: String::new(),
            action: None,
            action_label: None,
        }),
    }

    // 2. Santé des disques
    let disk_severity = match facts.disk_health.to_lowercase().as_str() {
        "healthy" | "ok" => Severity::Ok,
        "warning" | "degraded" => Severity::Warning,
        "unhealthy" | "critical" | "failure" => Severity::Error,
        _ => Severity::Warning,
    };
    checks.push(HealthCheck {
        id: "disk_health".into(),
        label: "Santé des disques".into(),
        severity: disk_severity,
        detail: if facts.disk_count == 0 {
            "État SMART indisponible sur ce poste.".into()
        } else {
            format!(
                "{} disque(s) détecté(s), état : {}.",
                facts.disk_count, facts.disk_health
            )
        },
        recommendation: if disk_severity == Severity::Ok {
            String::new()
        } else {
            "Lancez une analyse du disque pour obtenir le détail des secteurs défectueux.".into()
        },
        action: if disk_severity == Severity::Ok {
            None
        } else {
            Some("scan_disk".into())
        },
        action_label: if disk_severity == Severity::Ok {
            None
        } else {
            Some("Analyser le disque".into())
        },
    });

    // 3. Protection en temps réel
    match facts.realtime_protection {
        Some(true) => checks.push(HealthCheck {
            id: "realtime_protection".into(),
            label: "Protection en temps réel".into(),
            severity: Severity::Ok,
            detail: "Microsoft Defender surveille le poste.".into(),
            recommendation: String::new(),
            action: None,
            action_label: None,
        }),
        Some(false) => checks.push(HealthCheck {
            id: "realtime_protection".into(),
            label: "Protection en temps réel".into(),
            severity: Severity::Error,
            detail: "La protection en temps réel de Microsoft Defender est désactivée.".into(),
            recommendation: "Réactivez la surveillance en temps réel.".into(),
            action: Some("enable_realtime_protection".into()),
            action_label: Some("Réactiver Defender".into()),
        }),
        None => checks.push(HealthCheck {
            id: "realtime_protection".into(),
            label: "Protection en temps réel".into(),
            severity: Severity::Warning,
            detail: "État de Microsoft Defender indisponible sur ce poste.".into(),
            recommendation: String::new(),
            action: None,
            action_label: None,
        }),
    }

    // 4. Service Windows Update
    let update_ok = facts.update_service.eq_ignore_ascii_case("running");
    checks.push(HealthCheck {
        id: "windows_update".into(),
        label: "Service Windows Update".into(),
        severity: if update_ok {
            Severity::Ok
        } else {
            Severity::Warning
        },
        detail: format!("État du service wuauserv : {}.", facts.update_service),
        recommendation: if update_ok {
            String::new()
        } else {
            "Démarrez le service Windows Update si les mises à jour ne s'installent plus.".into()
        },
        action: None,
        action_label: None,
    });

    // 5. Espace disque
    if let Some(volume) = volumes
        .iter()
        .find(|volume| volume.device_id.eq_ignore_ascii_case("C:"))
    {
        let ratio = if volume.size > 0 {
            (volume.free as f64) / (volume.size as f64)
        } else {
            1.0
        };
        let severity = if ratio < 0.05 {
            Severity::Error
        } else if ratio < 0.15 {
            Severity::Warning
        } else {
            Severity::Ok
        };
        checks.push(HealthCheck {
            id: "free_space".into(),
            label: "Espace disque système".into(),
            severity,
            detail: format!(
                "{:.1} Go libres sur {:.1} Go.",
                volume.free as f64 / 1_073_741_824.0,
                volume.size as f64 / 1_073_741_824.0
            ),
            recommendation: match severity {
                Severity::Ok => String::new(),
                _ => "Lancez un nettoyage ou désinstallez les applications inutiles.".into(),
            },
            action: None,
            action_label: None,
        });
    }

    checks
}

/// Exécute une action corrective nommée.
pub async fn run_action(action: &str) -> Result<String, String> {
    match action {
        "system_repair" => {
            let script = r#"
$ErrorActionPreference = 'Continue'
$ProgressPreference = 'SilentlyContinue'
Write-Output '--- DISM /RestoreHealth ---'
& "$env:SystemRoot\System32\Dism.exe" /Online /Cleanup-Image /RestoreHealth /NoRestart
$dism = $LASTEXITCODE
Write-Output '--- SFC /scannow ---'
& "$env:SystemRoot\System32\sfc.exe" /scannow
$sfc = $LASTEXITCODE
Write-Output ("DISM=$dism SFC=$sfc")
"#;
            crate::commands::run_powershell_action(
                script,
                Duration::from_secs(90 * 60),
                "la réparation du système",
            )
            .await
        }
        "scan_disk" => {
            let script = r#"
$ErrorActionPreference = 'Continue'
& "$env:SystemRoot\System32\chkdsk.exe" C: /scan
Write-Output ("CHKDSK={0}" -f $LASTEXITCODE)
"#;
            crate::commands::run_powershell_action(
                script,
                Duration::from_secs(30 * 60),
                "l'analyse du disque",
            )
            .await
        }
        "enable_realtime_protection" => {
            let script = r#"
$ErrorActionPreference = 'Stop'
Set-MpPreference -DisableRealtimeMonitoring $false
Write-Output 'Protection en temps reel reactivee.'
"#;
            crate::commands::run_powershell_action(
                script,
                Duration::from_secs(120),
                "la réactivation de Defender",
            )
            .await
        }
        other => Err(format!("Action corrective inconnue : {}", other)),
    }
}

/// Contrôles de santé du poste (commande Tauri).
#[tauri::command]
pub async fn get_system_health() -> Result<Vec<HealthCheck>, String> {
    let volumes = crate::storage::storage_list_volumes()
        .await
        .unwrap_or_default();
    run_checks(&volumes).await
}

/// Exécute une action corrective (commande Tauri).
#[tauri::command]
pub async fn run_health_action(
    manager: tauri::State<'_, crate::operations::OperationManager>,
    action: String,
) -> Result<String, String> {
    let _permit = manager.try_exclusive()?;
    if !crate::commands::is_admin().await? {
        return Err(
            "Les actions correctives du System Doctor nécessitent des droits administrateur."
                .to_string(),
        );
    }
    run_action(&action).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> RawFacts {
        RawFacts {
            disk_health: "Healthy".into(),
            disk_count: 1,
            realtime_protection: Some(true),
            update_service: "Running".into(),
        }
    }

    #[test]
    fn healthy_facts_produce_ok_checks() {
        let checks = build_checks(&facts(), &[]);
        let disk = checks.iter().find(|c| c.id == "disk_health").unwrap();
        assert_eq!(disk.severity, Severity::Ok);
        assert!(disk.action.is_none());

        let defender = checks
            .iter()
            .find(|c| c.id == "realtime_protection")
            .unwrap();
        assert_eq!(defender.severity, Severity::Ok);

        // Le contrôle « redémarrage en attente » dépend de l'état réel de la
        // machine : on vérifie seulement sa présence dans le rapport.
        assert!(checks.iter().any(|c| c.id == "pending_reboot"));
    }

    #[test]
    fn failing_disk_and_defender_raise_severity_and_actions() {
        let mut raw = facts();
        raw.disk_health = "Unhealthy".into();
        raw.realtime_protection = Some(false);

        let checks = build_checks(&raw, &[]);
        let disk = checks.iter().find(|c| c.id == "disk_health").unwrap();
        assert_eq!(disk.severity, Severity::Error);
        assert_eq!(disk.action.as_deref(), Some("scan_disk"));

        let defender = checks
            .iter()
            .find(|c| c.id == "realtime_protection")
            .unwrap();
        assert_eq!(defender.severity, Severity::Error);
        assert_eq!(
            defender.action.as_deref(),
            Some("enable_realtime_protection")
        );
    }

    #[test]
    fn low_free_space_is_reported() {
        let volumes = vec![VolumeInfo {
            device_id: "C:".into(),
            label: "Windows".into(),
            filesystem: "NTFS".into(),
            size: 100 * 1024 * 1024 * 1024,
            free: 2 * 1024 * 1024 * 1024,
            drive_type: 3,
        }];
        let checks = build_checks(&facts(), &volumes);
        let space = checks.iter().find(|c| c.id == "free_space").unwrap();
        assert_eq!(space.severity, Severity::Error);
    }

    #[test]
    fn unknown_action_is_rejected() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let result = runtime.block_on(run_action("format_disk"));
        assert!(result.is_err());
    }
}
