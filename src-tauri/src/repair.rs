//! Réparations Windows : catalogue fixe, sortie réelle en direct, annulation.
//!
//! Le frontend ne transmet qu'un identifiant. Les programmes et arguments sont
//! définis ici et affichés à l'utilisateur avant l'exécution.

use crate::cleanup::engine::CancelFlag;
use crate::exec::{powershell_command, stream_process, system32};
use crate::operations::OperationManager;
use serde::Serialize;
use std::time::Duration;
use tauri::{Emitter, State};
use tokio::process::Command as TokioCommand;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    /// Lecture seule.
    None,
    Low,
    Medium,
}

enum Step {
    /// Outil de `System32` et arguments directs.
    Tool(&'static str, &'static [&'static str]),
    /// Client WinGet, résolu par l'alias d'exécution de l'utilisateur.
    Winget(&'static [&'static str]),
    /// Script constant et sa description affichée.
    Script(&'static str, &'static str),
}

pub struct Repair {
    id: &'static str,
    group: &'static str,
    title: &'static str,
    description: &'static str,
    risk: Risk,
    admin: bool,
    /// L'interruption ne laisse pas le système dans un état intermédiaire.
    cancellable: bool,
    reboot: bool,
    timeout_minutes: u64,
    steps: &'static [Step],
}

const WINDOWS_UPDATE_RESET: &str = r#"
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'
$stamp = Get-Date -Format 'yyyyMMddHHmmss'
$services = 'wuauserv', 'bits', 'cryptsvc'
$running = @($services | Where-Object { (Get-Service -Name $_).Status -eq 'Running' })
$renamed = @()
try {
    foreach ($name in $services) {
        Write-Output "Stop-Service $name"
        Stop-Service -Name $name -Force
        (Get-Service -Name $name).WaitForStatus('Stopped', [TimeSpan]::FromSeconds(60))
    }
    foreach ($path in "$env:SystemRoot\SoftwareDistribution", "$env:SystemRoot\System32\catroot2") {
        if (Test-Path -LiteralPath $path) {
            $target = "$(Split-Path $path -Leaf).neoget-$stamp"
            Write-Output "Rename-Item $path -> $target"
            Rename-Item -LiteralPath $path -NewName $target
            $renamed += , @($path, (Join-Path (Split-Path $path) $target))
        }
    }
} catch {
    # Retour à l'état initial : un cache à moitié déplacé est pire que rien.
    foreach ($pair in $renamed) {
        if (-not (Test-Path -LiteralPath $pair[0])) { Move-Item -LiteralPath $pair[1] -Destination $pair[0] }
    }
    Write-Output $_.Exception.Message
    exit 1
} finally {
    foreach ($name in $running) {
        Write-Output "Start-Service $name"
        Start-Service -Name $name -ErrorAction SilentlyContinue
    }
}
"#;

const DEFENDER_ENABLE: &str = r#"
$ErrorActionPreference = 'Stop'
try { Set-MpPreference -DisableRealtimeMonitoring $false } catch { Write-Output $_.Exception.Message; exit 1 }
if (-not (Get-MpComputerStatus).RealTimeProtectionEnabled) { exit 1 }
"#;

const REPAIRS: &[Repair] = &[
    Repair {
        id: "sfc_verify",
        group: "system",
        title: "Vérifier les fichiers système",
        description: "Contrôle l'intégrité des fichiers protégés sans rien modifier.",
        risk: Risk::None,
        admin: true,
        cancellable: true,
        reboot: false,
        timeout_minutes: 60,
        steps: &[Step::Tool("sfc.exe", &["/verifyonly"])],
    },
    Repair {
        id: "sfc_scan",
        group: "system",
        title: "Réparer les fichiers système",
        description: "Remplace les fichiers protégés endommagés par leur copie d'origine.",
        risk: Risk::Low,
        admin: true,
        cancellable: false,
        reboot: true,
        timeout_minutes: 90,
        steps: &[Step::Tool("sfc.exe", &["/scannow"])],
    },
    Repair {
        id: "dism_check",
        group: "system",
        title: "État du magasin de composants",
        description: "Indique si une corruption a déjà été enregistrée.",
        risk: Risk::None,
        admin: true,
        cancellable: true,
        reboot: false,
        timeout_minutes: 15,
        steps: &[Step::Tool(
            "Dism.exe",
            &["/English", "/Online", "/Cleanup-Image", "/CheckHealth"],
        )],
    },
    Repair {
        id: "dism_scan",
        group: "system",
        title: "Analyser le magasin de composants",
        description: "Recherche complète de corruption, sans réparation.",
        risk: Risk::None,
        admin: true,
        cancellable: true,
        reboot: false,
        timeout_minutes: 60,
        steps: &[Step::Tool(
            "Dism.exe",
            &["/English", "/Online", "/Cleanup-Image", "/ScanHealth"],
        )],
    },
    Repair {
        id: "dism_restore",
        group: "system",
        title: "Réparer le magasin de composants",
        description: "Restaure les composants depuis Windows Update ou la source définie par stratégie.",
        risk: Risk::Low,
        admin: true,
        cancellable: false,
        reboot: true,
        timeout_minutes: 120,
        steps: &[Step::Tool(
            "Dism.exe",
            &["/English", "/Online", "/Cleanup-Image", "/RestoreHealth", "/NoRestart"],
        )],
    },
    Repair {
        id: "chkdsk_scan",
        group: "system",
        title: "Vérifier le volume système",
        description: "Analyse en ligne du système de fichiers, sans démontage du volume.",
        risk: Risk::None,
        admin: true,
        cancellable: true,
        reboot: false,
        timeout_minutes: 90,
        steps: &[Step::Tool("chkdsk.exe", &["%SystemDrive%", "/scan"])],
    },
    Repair {
        id: "windows_update_reset",
        group: "updates",
        title: "Réinitialiser Windows Update",
        description: "Met de côté le cache de téléchargement et le catalogue. Les anciens dossiers sont renommés, pas supprimés ; l'historique affiché repart de zéro.",
        risk: Risk::Medium,
        admin: true,
        cancellable: false,
        reboot: true,
        timeout_minutes: 10,
        steps: &[Step::Script(
            "Stop-Service wuauserv, bits, cryptsvc ; Rename-Item SoftwareDistribution, catroot2 ; Start-Service",
            WINDOWS_UPDATE_RESET,
        )],
    },
    Repair {
        id: "winget_sources",
        group: "updates",
        title: "Réparer les sources WinGet",
        description: "Rétablit les sources par défaut puis actualise leurs index. Les sources ajoutées manuellement sont retirées.",
        risk: Risk::Medium,
        admin: true,
        cancellable: false,
        reboot: false,
        timeout_minutes: 10,
        steps: &[
            Step::Winget(&["source", "reset", "--force", "--disable-interactivity"]),
            Step::Winget(&["source", "update", "--disable-interactivity"]),
        ],
    },
    Repair {
        id: "defender_enable",
        group: "security",
        title: "Réactiver la protection en temps réel",
        description: "Rétablit la surveillance de Microsoft Defender. Une stratégie d'entreprise ou la protection contre les falsifications reste prioritaire.",
        risk: Risk::Low,
        admin: true,
        cancellable: false,
        reboot: false,
        timeout_minutes: 3,
        steps: &[Step::Script(
            "Set-MpPreference -DisableRealtimeMonitoring $false",
            DEFENDER_ENABLE,
        )],
    },
    Repair {
        id: "dns_flush",
        group: "network",
        title: "Vider le cache DNS",
        description: "Oublie les résolutions mémorisées par Windows.",
        risk: Risk::Low,
        admin: false,
        cancellable: false,
        reboot: false,
        timeout_minutes: 1,
        steps: &[Step::Tool("ipconfig.exe", &["/flushdns"])],
    },
    Repair {
        id: "dhcp_renew",
        group: "network",
        title: "Renouveler le bail DHCP",
        description: "Redemande une adresse au serveur DHCP. La connexion peut être brièvement interrompue.",
        risk: Risk::Low,
        admin: false,
        cancellable: false,
        reboot: false,
        timeout_minutes: 3,
        steps: &[Step::Tool("ipconfig.exe", &["/renew"])],
    },
    Repair {
        id: "winsock_reset",
        group: "network",
        title: "Réinitialiser Winsock",
        description: "Rétablit le catalogue réseau d'origine. Certains VPN et filtres devront être réinstallés.",
        risk: Risk::Medium,
        admin: true,
        cancellable: false,
        reboot: true,
        timeout_minutes: 3,
        steps: &[Step::Tool("netsh.exe", &["winsock", "reset"])],
    },
    Repair {
        id: "tcpip_reset",
        group: "network",
        title: "Réinitialiser TCP/IP",
        description: "Efface la configuration IP, y compris les adresses statiques. Relevez-les avant de continuer.",
        risk: Risk::Medium,
        admin: true,
        cancellable: false,
        reboot: true,
        timeout_minutes: 3,
        steps: &[Step::Tool("netsh.exe", &["int", "ip", "reset"])],
    },
];

fn expand(argument: &str) -> String {
    if argument == "%SystemDrive%" {
        std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string())
    } else {
        argument.to_string()
    }
}

impl Step {
    fn display(&self) -> String {
        match self {
            Step::Tool(tool, args) => {
                let args: Vec<String> = args.iter().map(|a| expand(a)).collect();
                format!("{} {}", tool.trim_end_matches(".exe"), args.join(" "))
            }
            Step::Winget(args) => format!("winget {}", args.join(" ")),
            Step::Script(display, _) => display.to_string(),
        }
    }

    fn command(&self) -> TokioCommand {
        match self {
            Step::Tool(tool, args) => {
                let mut cmd = TokioCommand::new(system32(tool));
                cmd.args(args.iter().map(|a| expand(a)));
                cmd
            }
            Step::Winget(args) => {
                let mut cmd = TokioCommand::new("winget");
                cmd.args(*args);
                cmd
            }
            Step::Script(_, script) => powershell_command(script),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RepairInfo {
    pub id: &'static str,
    pub group: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub risk: Risk,
    pub admin: bool,
    pub cancellable: bool,
    pub reboot: bool,
    pub commands: Vec<String>,
}

pub fn catalog() -> Vec<RepairInfo> {
    REPAIRS
        .iter()
        .map(|r| RepairInfo {
            id: r.id,
            group: r.group,
            title: r.title,
            description: r.description,
            risk: r.risk,
            admin: r.admin,
            cancellable: r.cancellable,
            reboot: r.reboot,
            commands: r.steps.iter().map(Step::display).collect(),
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RepairStatus {
    Success,
    Failed,
    Cancelled,
    TimedOut,
}

#[derive(Debug, Clone, Serialize)]
pub struct RepairResult {
    pub id: String,
    pub status: RepairStatus,
    pub exit_code: Option<i32>,
    /// Interprétation de la sortie, lorsqu'elle est certaine.
    pub verdict: Option<&'static str>,
    pub reboot: bool,
    pub output: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RepairProgress {
    pub id: String,
    pub step: usize,
    pub steps: usize,
    pub line: String,
    /// Pourcentage annoncé par l'outil lui-même ; `None` s'il n'en publie pas.
    pub percent: Option<f32>,
}

/// Extrait le pourcentage publié par SFC, DISM ou chkdsk.
fn reported_percent(line: &str) -> Option<f32> {
    // chkdsk publie l'étape puis le total : le dernier pourcentage fait foi.
    let end = line.rfind('%')?;
    let head = line[..end].trim_end();
    let start = head
        .rfind(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .map_or(0, |i| {
            i + head[i..].chars().next().map_or(1, char::len_utf8)
        });
    head[start..]
        .replace(',', ".")
        .parse::<f32>()
        .ok()
        .filter(|p| (0.0..=100.0).contains(p))
}

fn verdict(id: &str, exit_code: Option<i32>, output: &str) -> Option<&'static str> {
    if id.starts_with("sfc_") {
        // Constaté : SFC renvoie 0 en présence de violations. Seule la phrase
        // de conclusion fait foi, et uniquement quand elle est reconnue.
        let clean = output.contains("did not find any integrity violations")
            || output.contains("aucune violation d");
        return Some(if clean {
            "Aucune violation d'intégrité."
        } else {
            "SFC termine avec le code 0 même s'il trouve des violations : lisez sa conclusion ci-dessous."
        });
    }
    if id == "defender_enable" && exit_code != Some(0) {
        return Some("La protection reste désactivée, probablement imposée par une stratégie ou un autre antivirus.");
    }
    // Constaté sous Windows 11 : netsh renvoie 1 dès qu'une entrée protégée
    // refuse l'accès, alors que toutes les autres sont réinitialisées.
    if id == "tcpip_reset" && exit_code == Some(1) {
        return Some("Remise à zéro partielle : Windows protège souvent une entrée réseau, signalée « Accès refusé » par netsh. Si les autres lignes ont réussi, redémarrez pour l'appliquer.");
    }
    if id.starts_with("dism_") {
        // `/English` rend cette sortie indépendante de la langue de Windows.
        return if output.contains("No component store corruption detected") {
            Some("Aucune corruption détectée.")
        } else if output.contains("not repairable") || output.contains("cannot be repaired") {
            Some("Le magasin de composants ne peut pas être réparé en ligne.")
        } else if output.contains("is repairable") {
            Some("Corruption détectée et réparable : lancez la réparation du magasin.")
        } else if output.contains("source files could not be found") {
            Some("Windows Update n'a pas fourni les fichiers de réparation : vérifiez l'accès à Windows Update ou la source définie par stratégie.")
        } else if id == "dism_restore" && exit_code == Some(0) {
            Some("Réparation du magasin terminée.")
        } else {
            None
        };
    }
    if id == "chkdsk_scan" {
        return match exit_code {
            Some(0) => Some("Aucune erreur sur le volume."),
            Some(_) => Some("Des erreurs ont été signalées : consultez la sortie."),
            None => None,
        };
    }
    None
}

/// Exécute une réparation. Partagé par l'interface et la ligne de commande.
pub async fn run(
    id: &str,
    cancel: &CancelFlag,
    mut on_progress: impl FnMut(RepairProgress),
) -> Result<RepairResult, String> {
    let repair = REPAIRS
        .iter()
        .find(|r| r.id == id)
        .ok_or_else(|| "Réparation inconnue.".to_string())?;
    if repair.admin && !crate::system::is_elevated() {
        return Err("Cette réparation exige les droits administrateur.".to_string());
    }
    log::info!("Réparation {} démarrée", id);
    let idle = CancelFlag::new();
    let cancel = if repair.cancellable { cancel } else { &idle };
    let mut result = RepairResult {
        id: id.to_string(),
        status: RepairStatus::Success,
        exit_code: None,
        verdict: None,
        reboot: repair.reboot,
        output: String::new(),
    };

    for (index, step) in repair.steps.iter().enumerate() {
        let display = step.display();
        let mut emit = |line: &str| {
            on_progress(RepairProgress {
                id: id.to_string(),
                step: index + 1,
                steps: repair.steps.len(),
                percent: reported_percent(line),
                line: line.to_string(),
            })
        };
        emit(&format!("> {display}"));
        result.output.push_str(&format!("> {display}\n"));
        let outcome = stream_process(
            step.command(),
            Duration::from_secs(repair.timeout_minutes * 60),
            cancel,
            &display,
            |line| emit(line),
        )
        .await?;
        // Les lignes de progression n'ont pas d'intérêt dans le compte rendu.
        for line in outcome.output.lines() {
            if reported_percent(line).is_none_or(|p| p >= 100.0) {
                result.output.push_str(line);
                result.output.push('\n');
            }
        }
        result.exit_code = outcome.exit_code;
        result.status = if outcome.cancelled {
            RepairStatus::Cancelled
        } else if outcome.timed_out {
            RepairStatus::TimedOut
        } else if outcome.exit_code == Some(0)
            || (repair.id.starts_with("dism_") && outcome.exit_code == Some(3010))
        {
            RepairStatus::Success
        } else {
            RepairStatus::Failed
        };
        if result.status != RepairStatus::Success {
            break;
        }
    }
    if !matches!(
        result.status,
        RepairStatus::Cancelled | RepairStatus::TimedOut
    ) {
        result.verdict = verdict(id, result.exit_code, &result.output);
    }
    result.reboot = repair.reboot && result.status == RepairStatus::Success;
    log::info!(
        "Réparation {} : {:?} (code {:?})",
        id,
        result.status,
        result.exit_code
    );
    Ok(result)
}

#[derive(Default)]
pub struct RepairCancel(CancelFlag);

#[tauri::command]
pub fn list_repairs() -> Vec<RepairInfo> {
    catalog()
}

#[tauri::command]
pub async fn run_repair(
    app: tauri::AppHandle,
    manager: State<'_, OperationManager>,
    cancel: State<'_, RepairCancel>,
    id: String,
    confirmed: bool,
) -> Result<RepairResult, String> {
    let risk = REPAIRS.iter().find(|r| r.id == id).map(|r| r.risk);
    if risk != Some(Risk::None) && !confirmed {
        return Err("Confirmation requise avant cette réparation.".to_string());
    }
    let _permit = manager.try_exclusive()?;
    cancel.0.reset();
    run(&id, &cancel.0, |progress| {
        let _ = app.emit("repair-progress", progress);
    })
    .await
}

#[tauri::command]
pub fn cancel_repair(cancel: State<'_, RepairCancel>) {
    cancel.0.cancel();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repair_ids_are_unique_and_documented() {
        let mut ids: Vec<_> = REPAIRS.iter().map(|r| r.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), REPAIRS.len());
        for repair in catalog() {
            assert!(!repair.commands.is_empty());
            assert!(!repair.description.is_empty());
        }
    }

    #[test]
    fn modifying_repairs_cannot_be_interrupted() {
        for repair in REPAIRS {
            if repair.cancellable {
                assert_eq!(repair.risk, Risk::None, "{}", repair.id);
            }
        }
    }

    #[test]
    fn percent_is_read_from_real_tool_output() {
        assert_eq!(reported_percent("[=====      62.3%        ]"), Some(62.3));
        assert_eq!(
            reported_percent("La vérification 42 % est terminée."),
            Some(42.0)
        );
        assert_eq!(reported_percent("Verification 7% complete."), Some(7.0));
        assert_eq!(
            reported_percent("Progress: 9 of 9 done; Stage: 100%; Total: 34%; ETA: 0:01:27"),
            Some(34.0)
        );
        assert_eq!(reported_percent("Aucune progression"), None);
        assert_eq!(reported_percent("é%"), None);
    }

    #[test]
    fn a_partial_tcpip_reset_is_explained() {
        assert!(verdict("tcpip_reset", Some(1), "").is_some());
        assert_eq!(verdict("tcpip_reset", Some(0), ""), None);
    }

    #[test]
    fn dism_verdicts_do_not_overstate_health() {
        assert_eq!(
            verdict(
                "dism_check",
                Some(0),
                "No component store corruption detected."
            ),
            Some("Aucune corruption détectée.")
        );
        assert_eq!(
            verdict("dism_scan", Some(0), "The component store is repairable."),
            Some("Corruption détectée et réparable : lancez la réparation du magasin.")
        );
        assert_eq!(verdict("dism_scan", Some(0), "?"), None);
        // Observé sous Windows 11 24H2 (0x800f081f).
        let missing = verdict(
            "dism_restore",
            Some(-2146498529),
            "Error: 0x800f081f\nThe source files could not be found.",
        );
        assert!(missing.is_some_and(|text| text.contains("Windows Update")));
    }

    #[test]
    fn sfc_exit_code_alone_never_means_success() {
        let found = "Windows Resource Protection found integrity violations.";
        let clean = "Windows Resource Protection did not find any integrity violations.";
        assert_ne!(
            verdict("sfc_verify", Some(0), found),
            verdict("sfc_verify", Some(0), clean)
        );
        assert_eq!(
            verdict("sfc_scan", Some(0), clean),
            Some("Aucune violation d'intégrité.")
        );
    }

    #[tokio::test]
    async fn unknown_repair_is_refused() {
        assert!(run("cmd /c calc", &CancelFlag::new(), |_| {})
            .await
            .is_err());
    }
}
