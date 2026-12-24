//! Session courante : privilèges, élévation et outils d'administration natifs.

use crate::exec::{
    escape_powershell_single_quoted, powershell_command, run_command_with_timeout, system32,
};
use crate::operations::OperationManager;
use log::info;
use std::time::Duration;
use tauri::State;

/// Le processus dispose-t-il d'un jeton administrateur élevé ?
#[cfg(windows)]
pub fn is_elevated() -> bool {
    #[link(name = "shell32")]
    extern "system" {
        fn IsUserAnAdmin() -> i32;
    }
    // SAFETY: fonction sans paramètre ni effet de bord.
    unsafe { IsUserAnAdmin() != 0 }
}

#[cfg(not(windows))]
pub fn is_elevated() -> bool {
    false
}

#[tauri::command]
pub async fn is_admin() -> Result<bool, String> {
    Ok(is_elevated())
}

#[tauri::command]
pub async fn relaunch_as_admin(manager: State<'_, OperationManager>) -> Result<String, String> {
    if manager.has_active() {
        return Err("Attendez la fin des opérations avant de relancer NeoGet.".into());
    }
    info!("Relance de NeoGet avec élévation (UAC)...");
    let exe = std::env::current_exe()
        .map_err(|e| format!("Impossible de déterminer le chemin de l'exécutable : {}", e))?;
    let script = format!(
        "Start-Process -FilePath '{}' -Verb RunAs -ErrorAction Stop",
        escape_powershell_single_quoted(&exe.to_string_lossy())
    );
    let mut cmd = powershell_command(&script);
    // L'invite UAC attend une réponse humaine.
    let output = run_command_with_timeout(
        &mut cmd,
        Duration::from_secs(120),
        "la relance administrateur",
    )
    .await?;
    if !output.status.success() {
        return Err("Relance administrateur annulée ou refusée.".to_string());
    }
    std::process::exit(0);
}

/// Outils d'administration natifs : identifiant, hôte, argument.
const ADMIN_TOOLS: &[(&str, &str, &str)] = &[
    ("device_manager", "mmc.exe", "devmgmt.msc"),
    ("disk_management", "mmc.exe", "diskmgmt.msc"),
    ("services", "mmc.exe", "services.msc"),
    ("event_viewer", "mmc.exe", "eventvwr.msc"),
    ("task_scheduler", "mmc.exe", "taskschd.msc"),
    ("computer_management", "mmc.exe", "compmgmt.msc"),
    ("local_users", "mmc.exe", "lusrmgr.msc"),
    ("group_policy", "mmc.exe", "gpedit.msc"),
    ("firewall", "mmc.exe", "wf.msc"),
    ("certificates", "mmc.exe", "certmgr.msc"),
    ("performance_monitor", "mmc.exe", "perfmon.msc"),
    ("resource_monitor", "resmon.exe", ""),
    ("task_manager", "taskmgr.exe", ""),
    ("system_information", "msinfo32.exe", ""),
    ("system_configuration", "msconfig.exe", ""),
    ("network_connections", "control.exe", "ncpa.cpl"),
    ("programs", "control.exe", "appwiz.cpl"),
    ("system_properties", "control.exe", "sysdm.cpl"),
    ("power_options", "control.exe", "powercfg.cpl"),
    ("reliability", "perfmon.exe", "/rel"),
    ("memory_diagnostic", "mdsched.exe", ""),
    ("windows_update", "control.exe", "update"),
];

/// Identifiants des outils réellement présents sur cette édition de Windows.
#[tauri::command]
pub fn list_admin_tools() -> Vec<&'static str> {
    ADMIN_TOOLS
        .iter()
        .filter(|(_, host, arg)| {
            system32(host).exists()
                && (!(arg.ends_with(".msc") || arg.ends_with(".cpl")) || system32(arg).exists())
        })
        .map(|(id, _, _)| *id)
        .collect()
}

/// Ouvre un outil d'administration désigné par un identifiant fixe.
#[tauri::command]
pub async fn open_admin_tool(id: String) -> Result<(), String> {
    let (_, host, arg) = ADMIN_TOOLS
        .iter()
        .find(|(tool, _, _)| *tool == id)
        .ok_or_else(|| "Outil d'administration inconnu.".to_string())?;
    // `Start-Process` déclenche l'invite UAC quand l'outil l'exige.
    let mut script = format!(
        "Start-Process -ErrorAction Stop -FilePath '{}'",
        escape_powershell_single_quoted(&system32(host).to_string_lossy())
    );
    if id == "windows_update" {
        script = "Start-Process -ErrorAction Stop 'ms-settings:windowsupdate'".to_string();
    } else if !arg.is_empty() {
        script.push_str(&format!(" -ArgumentList '{}'", arg));
    }
    crate::exec::run_powershell_action(
        &script,
        Duration::from_secs(120),
        "l'ouverture de l'outil d'administration",
    )
    .await
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_tool_identifiers_are_unique() {
        let mut ids: Vec<_> = ADMIN_TOOLS.iter().map(|(id, _, _)| id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), ADMIN_TOOLS.len());
    }

    #[tokio::test]
    async fn unknown_admin_tool_is_refused() {
        assert!(open_admin_tool("cmd.exe /c calc".into()).await.is_err());
    }
}
