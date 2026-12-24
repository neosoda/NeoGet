//! Applications intégrées, démarrage et tâches planifiées.

use crate::exec::{escape_powershell_single_quoted, run_powershell_action, run_powershell_json};
use crate::operations::OperationManager;
use crate::registry::RegValue;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tauri::State;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WindowsAppPackage {
    pub name: String,
    pub package_full_name: String,
    pub publisher: String,
    pub version: String,
    pub install_location: String,
    pub is_framework: bool,
    pub removable: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct StartupEntry {
    pub id: String,
    pub name: String,
    pub command: String,
    pub location: String,
    pub scope: String,
    pub kind: String,
    pub value_name: String,
    pub enabled: bool,
    /// Chemin de l'exécutable ciblé, déduit de la commande.
    pub target_path: String,
    /// L'exécutable ciblé existe-t-il encore ?
    pub target_exists: bool,
    /// Éditeur signataire du binaire, lorsqu'il est signé.
    pub publisher: String,
    /// État de la signature Authenticode.
    pub signature_status: String,
    /// Entrée invalide : cible absente ou signature invalide.
    pub invalid: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ScheduledTaskEntry {
    pub id: String,
    pub task_name: String,
    pub task_path: String,
    pub state: String,
    pub enabled: bool,
    /// Déclenchée au démarrage ou à l'ouverture de session.
    pub runs_at_startup: bool,
    pub action: String,
}

#[tauri::command]
pub async fn restart_explorer_shell(
    manager: State<'_, OperationManager>,
) -> Result<String, String> {
    let _permit = manager.try_exclusive()?;
    let script = r#"
Stop-Process -Name explorer -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 900
Start-Process explorer.exe
Write-Output 'Explorateur Windows redemarre.'
"#;

    run_powershell_action(
        script,
        Duration::from_secs(30),
        "le redemarrage de l'Explorateur",
    )
    .await
}

#[tauri::command]
pub async fn list_windows_app_packages() -> Result<Vec<WindowsAppPackage>, String> {
    let script = r#"
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'

$items = Get-AppxPackage -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -and -not $_.IsFramework } |
    Sort-Object Name |
    Select-Object -First 500 |
    ForEach-Object {
        $nonRemovable = $false
        try { $nonRemovable = [bool]$_.NonRemovable } catch {}
        [pscustomobject]@{
            name = [string]$_.Name
            package_full_name = [string]$_.PackageFullName
            publisher = [string]$_.Publisher
            version = [string]$_.Version
            install_location = [string]$_.InstallLocation
            is_framework = [bool]$_.IsFramework
            removable = (-not $nonRemovable)
        }
    }

ConvertTo-Json -InputObject @($items) -Depth 5 -Compress
"#;

    run_powershell_json(
        script,
        Duration::from_secs(90),
        "le listing des applications Windows",
    )
    .await
}

#[tauri::command]
pub async fn remove_windows_app_package(
    manager: State<'_, OperationManager>,
    package: String,
) -> Result<String, String> {
    let _permit = manager.try_exclusive()?;
    if package.trim().is_empty() {
        return Err("Package AppX manquant.".to_string());
    }

    let escaped_package = escape_powershell_single_quoted(&package);
    let script = r#"
$package = '__PACKAGE__'
Remove-AppxPackage -Package $package -ErrorAction Stop
Write-Output ("Application Windows supprimee : {0}" -f $package)
"#
    .replace("__PACKAGE__", &escaped_package);

    run_powershell_action(
        &script,
        Duration::from_secs(120),
        "la suppression de l'application Windows",
    )
    .await
}

#[tauri::command]
pub async fn list_startup_entries() -> Result<Vec<StartupEntry>, String> {
    let script = r#"
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'

function Get-StartupApprovedEnabled {
    param([string]$Root, [string]$Kind, [string]$ValueName)
    $approvedPath = if ($Kind -eq 'RunOnce') {
        'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\RunOnce'
    } elseif ($Kind -eq 'StartupFolder') {
        'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder'
    } elseif ($Kind -eq 'Run32') {
        'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32'
    } else {
        'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
    }

    try {
        $data = (Get-ItemProperty -Path "$Root\$approvedPath" -Name $ValueName -ErrorAction Stop).$ValueName
        if ($data -is [byte[]] -and $data.Length -gt 0) {
            return (($data[0] -band 1) -eq 0)
        }
    } catch {}
    return $true
}

function Get-TargetInfo {
    param([string]$Command)

    $exe = $null
    $Command = [Environment]::ExpandEnvironmentVariables($Command)
    if ($Command -match '^\s*"([^"]+)"') {
        $exe = $Matches[1]
    } elseif ($Command -match '^\s*(.+?\.(exe|cmd|bat|lnk|vbs))(\s|,|$)') {
        $exe = $Matches[1]
    } elseif ($Command -match '^\s*(\S+)') {
        $exe = $Matches[1]
    }
    if ($exe -and $exe -notmatch '[\\/]') {
        $resolved = Get-Command -Name $exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($resolved) { $exe = $resolved.Path }
    }

    $exists = $false
    if ($exe) {
        try { $exists = Test-Path -LiteralPath $exe } catch { $exists = $false }
    }

    $publisher = ''
    $signature = 'inconnu'
    if ($exe -and $exists) {
        try {
            $sig = Get-AuthenticodeSignature -FilePath $exe -ErrorAction SilentlyContinue
            if ($sig) {
                $signature = [string]$sig.Status
                if ($sig.SignerCertificate) { $publisher = [string]$sig.SignerCertificate.Subject }
            }
        } catch {}
    }

    [pscustomobject]@{
        target_path = [string]$exe
        target_exists = [bool]$exists
        publisher = $publisher
        signature_status = $signature
    }
}

function Add-RunEntries {
    param([System.Collections.ArrayList]$Items, [string]$Root, [string]$Scope, [string]$Path, [string]$Kind)
    $fullPath = "$Root\$Path"
    try {
        $props = Get-ItemProperty -Path $fullPath -ErrorAction Stop
        foreach ($prop in $props.PSObject.Properties) {
            if ($prop.Name -in 'PSPath','PSParentPath','PSChildName','PSDrive','PSProvider') { continue }
            $enabled = Get-StartupApprovedEnabled -Root $Root -Kind $Kind -ValueName $prop.Name
            $target = Get-TargetInfo -Command ([string]$prop.Value)
            $invalid = -not $target.target_exists
            [void]$Items.Add([pscustomobject]@{
                id = "$Scope|$Kind|$($prop.Name)"
                name = [string]$prop.Name
                command = [string]$prop.Value
                location = $fullPath
                scope = $Scope
                kind = $Kind
                value_name = [string]$prop.Name
                enabled = [bool]$enabled
                target_path = [string]$target.target_path
                target_exists = [bool]$target.target_exists
                publisher = [string]$target.publisher
                signature_status = [string]$target.signature_status
                invalid = [bool]$invalid
            })
        }
    } catch {}
}

function Add-StartupFolderEntries {
    param([System.Collections.ArrayList]$Items, [string]$Path, [string]$Scope)
    if (-not (Test-Path -LiteralPath $Path)) { return }
    try {
        Get-ChildItem -LiteralPath $Path -Force -ErrorAction SilentlyContinue |
            Where-Object { -not $_.PSIsContainer -and $_.Name -ne 'desktop.ini' } |
            ForEach-Object {
                $root = if ($Scope -eq 'HKLM') { 'HKLM:' } else { 'HKCU:' }
                $enabled = Get-StartupApprovedEnabled -Root $root -Kind 'StartupFolder' -ValueName $_.Name
                $launched = [string]$_.FullName
                if ($_.Extension -eq '.lnk') {
                    try {
                        $resolved = (New-Object -ComObject WScript.Shell).CreateShortcut($launched).TargetPath
                        if ($resolved) { $launched = [string]$resolved }
                    } catch {}
                }
                $target = Get-TargetInfo -Command ('"{0}"' -f $launched)
                [void]$Items.Add([pscustomobject]@{
                    id = "$Scope|StartupFolder|$($_.Name)"
                    name = [string]$_.BaseName
                    command = [string]$_.FullName
                    location = [string]$Path
                    scope = $Scope
                    kind = 'StartupFolder'
                    value_name = [string]$_.Name
                    enabled = [bool]$enabled
                    target_path = [string]$target.target_path
                    target_exists = [bool]$target.target_exists
                    publisher = [string]$target.publisher
                    signature_status = [string]$target.signature_status
                    invalid = [bool](-not $target.target_exists)
                })
            }
    } catch {}
}

$items = New-Object System.Collections.ArrayList
Add-RunEntries -Items $items -Root 'HKCU:' -Scope 'HKCU' -Path 'Software\Microsoft\Windows\CurrentVersion\Run' -Kind 'Run'
Add-RunEntries -Items $items -Root 'HKCU:' -Scope 'HKCU' -Path 'Software\Microsoft\Windows\CurrentVersion\RunOnce' -Kind 'RunOnce'
Add-RunEntries -Items $items -Root 'HKLM:' -Scope 'HKLM' -Path 'Software\Microsoft\Windows\CurrentVersion\Run' -Kind 'Run'
Add-RunEntries -Items $items -Root 'HKLM:' -Scope 'HKLM' -Path 'Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run' -Kind 'Run32'
Add-RunEntries -Items $items -Root 'HKLM:' -Scope 'HKLM' -Path 'Software\Microsoft\Windows\CurrentVersion\RunOnce' -Kind 'RunOnce'
Add-StartupFolderEntries -Items $items -Path ([Environment]::GetFolderPath('Startup')) -Scope 'HKCU'
Add-StartupFolderEntries -Items $items -Path ([Environment]::GetFolderPath('CommonStartup')) -Scope 'HKLM'

ConvertTo-Json -InputObject @($items) -Depth 5 -Compress
"#;

    run_powershell_json(script, Duration::from_secs(60), "le listing du demarrage").await
}

#[tauri::command]
pub async fn set_startup_entry_enabled(
    manager: State<'_, OperationManager>,
    entry: StartupEntry,
    enabled: bool,
) -> Result<String, String> {
    let _permit = manager.try_exclusive()?;

    // Sauvegarde de l'état précédent (valeur binaire StartupApproved) afin que
    // la modification soit réversible depuis l'espace Historique.
    let hive = if entry.scope.eq_ignore_ascii_case("HKLM") {
        "HKEY_LOCAL_MACHINE"
    } else {
        "HKEY_CURRENT_USER"
    };
    let approved_subkey = match entry.kind.as_str() {
        "Run" => "Run",
        "Run32" => "Run32",
        "RunOnce" => "RunOnce",
        "StartupFolder" => "StartupFolder",
        other => return Err(format!("Type d'entrée de démarrage inconnu : {}", other)),
    };
    if entry.value_name.trim().is_empty() || entry.value_name.contains(['\0', '\r', '\n']) {
        return Err("Nom d'entrée de démarrage invalide.".to_string());
    }
    if hive == "HKEY_LOCAL_MACHINE" && !crate::system::is_elevated() {
        return Err("Cette entrée concerne tous les utilisateurs : relancez NeoGet en tant qu'administrateur.".to_string());
    }
    let approved_key = format!(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\{}",
        approved_subkey
    );
    let previous =
        crate::registry::query_value(hive, &approved_key, &entry.value_name).unwrap_or(None);
    let backup = crate::journal::BackupEntry::new(
        "startup",
        &format!(
            "{} ({})",
            entry.name,
            if enabled { "activé" } else { "désactivé" }
        ),
        vec![crate::journal::BackupItem::Registry {
            hive: hive.to_string(),
            key: approved_key.clone(),
            name: entry.value_name.clone(),
            previous,
        }],
        Some("État de démarrage d'une entrée".to_string()),
    );
    crate::journal::append_backup(&backup)?;

    // Écriture native d'une seule valeur : les autres entrées ne sont pas touchées.
    if !crate::registry::key_exists(hive, &approved_key)? {
        crate::registry::create_key(hive, &approved_key)?;
    }
    let mut bytes = vec![0u8; 12];
    bytes[0] = if enabled { 2 } else { 3 };
    crate::registry::set_value(
        hive,
        &approved_key,
        &entry.value_name,
        &RegValue::Binary(bytes),
    )?;
    Ok(format!(
        "Démarrage mis à jour : {}. Sauvegarde {} créée.",
        entry.name, backup.id
    ))
}

#[tauri::command]
pub async fn list_scheduled_tasks() -> Result<Vec<ScheduledTaskEntry>, String> {
    let script = r#"
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'

$items = Get-ScheduledTask -ErrorAction SilentlyContinue |
    Where-Object { $_.TaskPath -notlike '\Microsoft\Windows\*' } |
    Sort-Object TaskPath, TaskName |
    Select-Object -First 300 |
    ForEach-Object {
        [pscustomobject]@{
            id = "$($_.TaskPath)|$($_.TaskName)"
            task_name = [string]$_.TaskName
            task_path = [string]$_.TaskPath
            state = [string]$_.State
            enabled = ([int]$_.State -ne 1)
            runs_at_startup = [bool]@($_.Triggers | Where-Object { $_.CimClass.CimClassName -match 'BootTrigger|LogonTrigger' }).Count
            action = [string](@($_.Actions | ForEach-Object { ("{0} {1}" -f $_.Execute, $_.Arguments).Trim() }) -join '; ')
        }
    }

ConvertTo-Json -InputObject @($items) -Depth 5 -Compress
"#;

    run_powershell_json(
        script,
        Duration::from_secs(60),
        "le listing des taches planifiees",
    )
    .await
}

#[tauri::command]
pub async fn set_scheduled_task_enabled(
    manager: State<'_, OperationManager>,
    task_name: String,
    task_path: String,
    enabled: bool,
) -> Result<String, String> {
    let _permit = manager.try_exclusive()?;
    if task_name.trim().is_empty() {
        return Err("Nom de tache manquant.".to_string());
    }

    let escaped_name = escape_powershell_single_quoted(&task_name);
    let escaped_path = escape_powershell_single_quoted(&task_path);
    let ps_enabled = if enabled { "$true" } else { "$false" };
    let script = r#"
$taskName = '__TASK_NAME__'
$taskPath = '__TASK_PATH__'
$enable = __ENABLED__
if ($enable) {
    Enable-ScheduledTask -TaskName $taskName -TaskPath $taskPath -ErrorAction Stop | Out-Null
} else {
    Disable-ScheduledTask -TaskName $taskName -TaskPath $taskPath -ErrorAction Stop | Out-Null
}
Write-Output ("Tache planifiee mise a jour : {0}{1}" -f $taskPath, $taskName)
"#
    .replace("__TASK_NAME__", &escaped_name)
    .replace("__TASK_PATH__", &escaped_path)
    .replace("__ENABLED__", ps_enabled);

    run_powershell_action(
        &script,
        Duration::from_secs(45),
        "la mise a jour de la tache planifiee",
    )
    .await
}
