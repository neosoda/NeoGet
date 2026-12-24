//! Gestion des paquets WinGet : recherche, installation, mises à jour, sources.

use crate::exec::{
    decode_command_output, powershell_command, run_command_with_timeout, run_powershell_action,
};
use crate::operations::OperationManager;
use log::{error, info, warn};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    process::Output,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::State;
use tokio::process::Command as TokioCommand;
const WINGET_INSTALL_TIMEOUT: Duration = Duration::from_secs(20 * 60);
const WINGET_SEARCH_TIMEOUT: Duration = Duration::from_secs(45);
const POWERSHELL_CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const WINGET_BOOTSTRAP_TIMEOUT: Duration = Duration::from_secs(10 * 60);

static IS_INSTALLING: AtomicBool = AtomicBool::new(false);

struct InstallingGuard;

impl InstallingGuard {
    fn acquire() -> Result<Self, String> {
        let was_installing = IS_INSTALLING.swap(true, Ordering::SeqCst);
        if was_installing {
            return Err("Une installation est deja en cours. Veuillez patienter.".to_string());
        }
        Ok(Self)
    }
}

impl Drop for InstallingGuard {
    fn drop(&mut self) {
        IS_INSTALLING.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct WinGetResult {
    pub name: String,
    pub id: String,
    pub version: String,
    pub source: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BatchItem {
    pub id: String,
    pub name: String,
}

fn normalize_for_match(input: &str) -> String {
    input
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
            'ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'ì' | 'í' => 'i',
            'ô' | 'ö' | 'ò' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            _ => c,
        })
        .collect()
}

fn already_installed_output(normalized_output: &str) -> bool {
    normalized_output.contains("un package existant a deja ete installe")
        || normalized_output.contains("mise a niveau disponible introuvable")
        || normalized_output.contains("found an existing package already installed")
        || normalized_output.contains("no applicable upgrade found")
        || normalized_output.contains("no newer package versions are available")
}

fn requires_interactive_or_elevation(
    normalized_output: &str,
    exit_code: Option<i32>,
) -> Option<String> {
    // Emplacement requis
    if normalized_output.contains("emplacement d'installation")
        || normalized_output.contains("location is required")
        || normalized_output.contains("installation location")
        || normalized_output.contains("select an installation location")
    {
        return Some("Emplacement d'installation requis : le package exige une sélection manuelle d'emplacement.".to_string());
    }
    // Erreurs certificat/signature (signatures précises uniquement, éviter faux positifs)
    if normalized_output.contains("0x80072f8f")
        || normalized_output.contains("signature verification failed")
        || normalized_output.contains("trust failure")
        || normalized_output.contains("certificate not trusted")
        || normalized_output.contains("certificat non valide")
    {
        let _ = exit_code;
        return Some("Erreur de certificat/signature du package".to_string());
    }
    // Conflits MSIX/AppX deployment (signatures précises uniquement)
    if normalized_output.contains("0x80073cf6")
        || normalized_output.contains("0x80073cf")
        || normalized_output.contains("msixbundle")
        || normalized_output.contains("appx deployment")
        || normalized_output.contains("add-appxpackage")
        || normalized_output.contains("add-appxfailed")
        || normalized_output.contains("appx operation failed")
    {
        let _ = exit_code;
        return Some("Conflit MSIX/AppX détecté. Fermez les applications associées et relancez en tant qu'administrateur".to_string());
    }
    // Annulation / interaction requise - signatures précises
    if normalized_output.contains("user cancelled")
        || normalized_output.contains("cancelled by user")
        || normalized_output.contains("operation cancelled")
        || normalized_output.contains("annule par l'utilisateur")
    {
        let _ = exit_code;
        return Some(
            "Opération annulée ou interaction utilisateur requise en mode silencieux".to_string(),
        );
    }
    None
}

fn no_winget_result(normalized_output: &str) -> bool {
    normalized_output.contains("no package found matching input criteria")
        || normalized_output.contains("no installed package found")
        || normalized_output.contains("no applicable upgrade found")
        || normalized_output.contains("no upgrades available")
        || normalized_output.contains("no available upgrade found")
        || normalized_output.contains("aucun package trouve")
        || normalized_output.contains("aucun paquet trouve")
        || normalized_output.contains("aucune mise a jour disponible")
        || normalized_output.contains("aucune mise a niveau disponible")
}

fn winget_scan_error(operation: &str, output: &Output) -> Option<String> {
    if output.status.success() {
        return None;
    }
    let detail = format!(
        "{}\n{}",
        decode_command_output(&output.stdout),
        decode_command_output(&output.stderr)
    );
    if no_winget_result(&normalize_for_match(&detail)) {
        return None;
    }
    Some(format!(
        "{} a échoué (code {}). {}",
        operation,
        output.status.code().unwrap_or(-1),
        detail.trim()
    ))
}

fn ensure_empty_winget_output(operation: &str, output: &str) -> Result<(), String> {
    let normalized = normalize_for_match(output);
    if normalized.trim().is_empty() || no_winget_result(&normalized) {
        return Ok(());
    }
    let lines: Vec<&str> = normalized
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    if lines.len() == 1 && lines[0].contains("version") && lines[0].contains("id") {
        return Ok(());
    }
    Err(format!(
        "Sortie WinGet inattendue pendant {} : {}",
        operation,
        output.chars().take(500).collect::<String>()
    ))
}

fn privilege_error_output(normalized_output: &str) -> bool {
    normalized_output.contains("0x80070005")
        || normalized_output.contains("administrateur")
        || normalized_output.contains("administrator")
        || normalized_output.contains("access is denied")
}

async fn run_winget_install(id: &str, name: &str, mode: Option<&str>) -> Result<String, String> {
    info!("Tentative d'installation de {} (ID: {})", name, id);

    let mut cmd = TokioCommand::new("winget");
    cmd.args(["install", "--id", id, "--exact"]);
    for arg in build_winget_runtime_args(mode) {
        cmd.arg(arg);
    }
    cmd.arg("--force");

    let output = run_command_with_timeout(
        &mut cmd,
        WINGET_INSTALL_TIMEOUT,
        &format!("l'installation de {}", name),
    )
    .await?;

    let stdout = decode_command_output(&output.stdout);
    let stderr = decode_command_output(&output.stderr);
    let normalized_output = normalize_for_match(&format!("{}\n{}", stdout, stderr));

    if output.status.success() {
        info!("Installation reussie : {}", name);
        return Ok(format!("{} a ete installe avec succes.", name));
    }

    if already_installed_output(&normalized_output) {
        warn!("{} est deja installe et a jour.", name);
        return Ok(format!("{} est deja installe et a jour.", name));
    }

    if privilege_error_output(&normalized_output) {
        error!("Erreur de privileges lors de l'installation de {}", name);
        return Err(format!(
            "Erreur de privileges : relancez NeoGet en tant qu'administrateur pour installer {}.",
            name
        ));
    }

    if let Some(msg) = requires_interactive_or_elevation(&normalized_output, output.status.code()) {
        error!("Interaction/élévation requis pour {} : {}", name, msg);
        let code_str = match output.status.code() {
            Some(c) => format!(" (code de sortie: {})", c),
            None => String::new(),
        };
        return Err(format!("{} : {}{}", name, msg, code_str));
    }

    error!(
        "Echec de l'installation de {} (Code: {})",
        name,
        output.status.code().unwrap_or(-1)
    );
    Err(format!(
        "Echec de l'installation de {} (Code: {}).\nSTDOUT: {}\nSTDERR: {}",
        name,
        output.status.code().unwrap_or(-1),
        stdout,
        stderr
    ))
}

pub async fn install_software(
    id: String,
    name: String,
    mode: Option<String>,
) -> Result<String, String> {
    let _guard = InstallingGuard::acquire()?;
    run_winget_install(&id, &name, mode.as_deref()).await
}

#[tauri::command]
pub async fn search_winget(query: String) -> Result<Vec<WinGetResult>, String> {
    let query = query.trim().to_string();
    if query.len() < 2 {
        return Ok(vec![]);
    }

    info!("Recherche WinGet pour : '{}'", query);
    let mut cmd = TokioCommand::new("winget");
    cmd.args(["search", &query, "--accept-source-agreements"]);

    let output =
        run_command_with_timeout(&mut cmd, WINGET_SEARCH_TIMEOUT, "la recherche WinGet").await?;

    if let Some(message) = winget_scan_error("La recherche WinGet", &output) {
        return Err(message);
    }
    if !output.status.success() {
        return Ok(Vec::new());
    }

    let stdout = decode_command_output(&output.stdout);
    let clean_stdout = stdout.replace("\r\n", "\n").replace('\r', "\n");
    let mut results = Vec::new();
    let lines: Vec<&str> = clean_stdout.lines().collect();

    if lines.len() < 2 {
        ensure_empty_winget_output("la recherche", &stdout)?;
        info!("Aucun resultat trouve pour '{}'", query);
        return Ok(results);
    }

    // Dynamic column parsing to limit parsing breakage on localized environments.
    let mut header_idx = None;
    for (idx, line) in lines.iter().enumerate().take(30) {
        let l = line.to_lowercase();
        if (l.contains("id") || l.contains("identifiant")) && l.contains("version") {
            header_idx = Some(idx);
            break;
        }
    }

    let h_idx = match header_idx {
        Some(idx) => idx,
        None => {
            ensure_empty_winget_output("la recherche", &stdout)?;
            return Ok(results);
        }
    };

    let header = lines[h_idx].to_lowercase();
    let id_idx = header
        .find("id")
        .or_else(|| header.find("identifiant"))
        .unwrap_or(30);
    let version_idx = header.find("version").unwrap_or(60);
    let source_idx = header.find("source").unwrap_or(80);

    for line in lines.iter().skip(h_idx + 2) {
        if line.trim().is_empty() || line.starts_with('-') || is_winget_summary_line(line) {
            continue;
        }

        let chars: Vec<char> = line.chars().collect();
        let len = chars.len();

        let safe_slice = |start: usize, end: usize| -> String {
            if start >= len {
                return String::new();
            }
            let actual_end = std::cmp::min(end, len);
            if actual_end <= start {
                return String::new();
            }
            chars[start..actual_end]
                .iter()
                .collect::<String>()
                .trim()
                .to_string()
        };

        let name = safe_slice(0, id_idx);
        let id = safe_slice(id_idx, version_idx);
        let version = safe_slice(version_idx, source_idx);
        let source = safe_slice(source_idx, len);

        if is_valid_winget_package_id(&id) {
            results.push(WinGetResult {
                name,
                id,
                version,
                source,
            });
        }
    }

    info!("{} resultats trouves pour '{}'", results.len(), query);
    Ok(results)
}

#[tauri::command]
pub async fn check_winget() -> Result<bool, String> {
    info!("Verification de la presence de WinGet...");
    let mut cmd = powershell_command(
        "if (Get-Command winget -ErrorAction SilentlyContinue) { Write-Output 'true' } else { Write-Output 'false' }",
    );

    let output = run_command_with_timeout(
        &mut cmd,
        POWERSHELL_CHECK_TIMEOUT,
        "la verification de WinGet",
    )
    .await;

    match output {
        Ok(out) => {
            let res = decode_command_output(&out.stdout);
            let is_present = res.trim().eq_ignore_ascii_case("true");
            if is_present {
                info!("WinGet est present sur le systeme.");
            } else {
                warn!("WinGet n'a pas ete trouve.");
            }
            Ok(is_present)
        }
        Err(e) => {
            error!("Erreur lors de la verification de WinGet : {}", e);
            Ok(false)
        }
    }
}

#[tauri::command]
pub async fn install_winget(manager: State<'_, OperationManager>) -> Result<String, String> {
    let _permit = manager.try_exclusive()?;
    info!("Debut de l'installation automatique de WinGet via GitHub API...");
    let script = r#"
$ProgressPreference = 'SilentlyContinue'
try {
    $response = Invoke-RestMethod -Uri "https://api.github.com/repos/microsoft/winget-cli/releases/latest" -TimeoutSec 60
    if (-not $response -or -not $response.assets) { throw "Réponse GitHub invalide ou sans assets" }
    $msixAsset = $response.assets | Where-Object { $_.name -like "*.msixbundle" } | Select-Object -First 1
    if (-not $msixAsset -or -not $msixAsset.browser_download_url) { throw "Impossible de trouver l'URL de telechargement du MSIXBundle WinGet" }
    $msixUrl = $msixAsset.browser_download_url
    $tempFile = [System.IO.Path]::Combine([System.IO.Path]::GetTempPath(), "neoget-winget-$([guid]::NewGuid().ToString('N')).msixbundle")
    Invoke-WebRequest -Uri $msixUrl -OutFile $tempFile -TimeoutSec 300
    if (-not (Test-Path $tempFile) -or (Get-Item $tempFile).Length -lt 1MB) { throw "Téléchargement WinGet incomplet ou vide" }
    # Le paquet n'est installé que s'il porte une signature Microsoft valide.
    $signature = Get-AuthenticodeSignature -LiteralPath $tempFile
    if ([int]$signature.Status -ne 0 -or $signature.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation(,|$)') {
        Remove-Item $tempFile -Force -ErrorAction SilentlyContinue
        throw "Signature Microsoft invalide : installation refusée."
    }
    Add-AppxPackage -Path $tempFile -ForceApplicationShutdown -ErrorAction Stop
    Remove-Item $tempFile -ErrorAction SilentlyContinue
    Write-Output "SUCCESS"
} catch {
    Write-Error $_.Exception.Message
    exit 1
}
"#;

    let mut cmd = powershell_command(script);

    let output = run_command_with_timeout(
        &mut cmd,
        WINGET_BOOTSTRAP_TIMEOUT,
        "l'installation de WinGet",
    )
    .await?;

    let stdout = decode_command_output(&output.stdout);
    let stderr = decode_command_output(&output.stderr);
    if stdout.contains("SUCCESS") && output.status.success() {
        info!("Installation de WinGet reussie.");
        return Ok("WinGet a ete installe avec succes a la derniere version.".to_string());
    }

    let err_str = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    error!("Echec de l'installation de WinGet : {}", err_str);
    Err(format!(
        "Erreur d'installation de WinGet (timeout/réseau/protection) : {}",
        err_str.trim()
    ))
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UpgradeResult {
    pub name: String,
    pub id: String,
    pub version: String,
    pub available: String,
    pub source: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct InstalledResult {
    pub name: String,
    pub id: String,
    pub version: String,
    pub available: String,
    pub source: String,
}

/// Find the character position of a column header word in the WinGet header line.
/// Uses word-boundary detection to avoid matching substrings (e.g. "id" in "disponible").
fn find_col_pos(header: &str, candidates: &[&str]) -> Option<usize> {
    let chars: Vec<char> = header.chars().collect();
    let len = chars.len();
    for candidate in candidates {
        let candidate_chars: Vec<char> = candidate.chars().collect();
        let cand_len = candidate_chars.len();
        'outer: for start in 0..len.saturating_sub(cand_len - 1) {
            // Check that this position matches the candidate
            for (i, &c) in candidate_chars.iter().enumerate() {
                if start + i >= len || chars[start + i] != c {
                    continue 'outer;
                }
            }
            // Check word boundaries: char before must be space/start, char after must be space/end
            let before_ok = start == 0 || chars[start - 1] == ' ';
            let after_pos = start + cand_len;
            let after_ok = after_pos >= len || chars[after_pos] == ' ';
            if before_ok && after_ok {
                return Some(start);
            }
        }
    }
    None
}

fn is_winget_summary_line(line: &str) -> bool {
    let l = line.to_lowercase();
    l.contains("mises à niveau")
        || l.contains("mises a niveau")
        || l.contains("upgrades available")
        || l.contains("ont des épingles")
        || l.contains("ont des epingles")
        || l.contains("have pins")
        || l.contains("winget pin")
        || l.contains("include-pinned")
        || l.contains("aucun paquet")
        || l.contains("no installed package")
        || l.contains("no package found")
        || l.contains("champs masqués")
        || l.contains("champs masques")
        || l.contains("hidden fields")
        || l.contains("utilisez la commande")
        || l.contains("use the command")
        || l.contains("pour afficher")
        || l.contains("plus de résultats")
        || l.contains("plus de resultats")
}

fn is_valid_winget_package_id(id: &str) -> bool {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.len() < 2 {
        return false;
    }
    if trimmed.contains(' ')
        || trimmed.contains('\t')
        || trimmed.contains('\n')
        || trimmed.contains('\r')
        || trimmed.contains("...")
    {
        return false;
    }
    if trimmed.starts_with('(') || trimmed.starts_with(')') || trimmed.ends_with('.') {
        return false;
    }
    let l = trimmed.to_lowercase();
    if l.contains("disponible")
        || l.contains("available")
        || l.contains("épingle")
        || l.contains("epingle")
        || l.contains("pinned")
    {
        return false;
    }
    // Whole-token equality only for blacklist heuristics
    if l == "aucun" || l == "none" {
        return false;
    }
    // WinGet package IDs can include + and other chars in practice (e.g. VCRedist 2015+, Notepad++)
    // Allow ASCII alnum and common safe punctuation used by WinGet, plus non-ASCII alphanumeric
    // Argument passing/escaping elsewhere prevents shell injection
    for c in trimmed.chars() {
        if c.is_ascii_alphanumeric()
            || c == '.'
            || c == '-'
            || c == '_'
            || c == '+'
            || c == '~'
            || c == '='
            || c == '#'
            || c == ':'
        {
            continue;
        }
        if c.is_alphanumeric() {
            continue;
        }
        return false;
    }
    true
}

#[tauri::command]
pub async fn check_upgrades(include_unknown: Option<bool>) -> Result<Vec<UpgradeResult>, String> {
    info!("Recherche des mises à jour disponibles via WinGet...");
    let mut cmd = TokioCommand::new("winget");
    cmd.args([
        "upgrade",
        "--accept-source-agreements",
        "--disable-interactivity",
    ]);

    if include_unknown.unwrap_or(false) {
        cmd.arg("--include-unknown");
    }

    let output = run_command_with_timeout(
        &mut cmd,
        WINGET_SEARCH_TIMEOUT,
        "la recherche de mises à jour",
    )
    .await?;

    if let Some(message) = winget_scan_error("La recherche de mises à jour", &output) {
        return Err(message);
    }
    if !output.status.success() {
        return Ok(Vec::new());
    }

    let stdout = decode_command_output(&output.stdout);
    let clean_stdout = stdout.replace("\r\n", "\n").replace('\r', "\n");
    let mut results = Vec::new();
    let lines: Vec<&str> = clean_stdout.lines().collect();
    info!("[check_upgrades] {} lignes de sortie WinGet", lines.len());

    if lines.len() < 2 {
        ensure_empty_winget_output("la recherche de mises à jour", &stdout)?;
        info!("Aucune mise à jour disponible.");
        return Ok(results);
    }

    // Find the header line dynamically: must contain "version" AND one of our ID keywords
    let mut header_idx = None;
    for (idx, line) in lines.iter().enumerate().take(30) {
        let l = line.to_lowercase();
        if l.contains("version")
            && (l.contains(" id ")
                || l.contains("identifiant")
                || l.starts_with("nom ")
                || l.starts_with("name "))
        {
            header_idx = Some(idx);
            break;
        }
    }

    let h_idx = match header_idx {
        Some(idx) => idx,
        None => {
            ensure_empty_winget_output("la recherche de mises à jour", &stdout)?;
            return Ok(results);
        }
    };

    let header_lower = lines[h_idx].to_lowercase();
    info!(
        "[check_upgrades] Header détecté à ligne {}: '{}'",
        h_idx, lines[h_idx]
    );

    // Detect column positions using word-boundary matching
    let id_idx = find_col_pos(&header_lower, &["id", "identifiant"]).unwrap_or(40);
    let version_idx = find_col_pos(&header_lower, &["version"]).unwrap_or(id_idx + 30);
    let available_idx =
        find_col_pos(&header_lower, &["disponible", "available"]).unwrap_or(version_idx + 20);
    let source_idx = find_col_pos(&header_lower, &["source"]).unwrap_or(available_idx + 15);
    info!(
        "[check_upgrades] Colonnes: name=0, id={}, version={}, available={}, source={}",
        id_idx, version_idx, available_idx, source_idx
    );

    for line in lines.iter().skip(h_idx + 2) {
        if line.trim().is_empty()
            || line.starts_with('-')
            || line.starts_with('\u{2500}')
            || is_winget_summary_line(line)
        {
            continue;
        }

        let chars: Vec<char> = line.chars().collect();
        let len = chars.len();
        if len < id_idx {
            continue;
        }

        let safe_slice = |start: usize, end: usize| -> String {
            if start >= len {
                return String::new();
            }
            let actual_end = std::cmp::min(end, len);
            if actual_end <= start {
                return String::new();
            }
            chars[start..actual_end]
                .iter()
                .collect::<String>()
                .trim()
                .to_string()
        };

        let name = safe_slice(0, id_idx);
        let id = safe_slice(id_idx, version_idx);
        let version = safe_slice(version_idx, available_idx);
        let available = safe_slice(available_idx, source_idx);
        let source = safe_slice(source_idx, len);

        if is_valid_winget_package_id(&id) {
            results.push(UpgradeResult {
                name,
                id,
                version,
                available,
                source,
            });
        }
    }

    info!("{} mises à jour trouvées.", results.len());
    Ok(results)
}

pub async fn upgrade_software(
    id: String,
    name: String,
    mode: Option<String>,
    force: Option<bool>,
) -> Result<String, String> {
    info!("Tentative de mise à jour de {} (ID: {})", name, id);

    let mut cmd = TokioCommand::new("winget");
    cmd.args(["upgrade", "--id", &id, "--exact"]);
    for arg in build_winget_runtime_args(mode.as_deref()) {
        cmd.arg(arg);
    }
    if force.unwrap_or(false) {
        cmd.arg("--force");
    }

    let output = run_command_with_timeout(
        &mut cmd,
        WINGET_INSTALL_TIMEOUT,
        &format!("la mise à jour de {}", name),
    )
    .await?;

    let stdout = decode_command_output(&output.stdout);
    let stderr = decode_command_output(&output.stderr);
    let normalized_output = normalize_for_match(&format!("{}\n{}", stdout, stderr));

    if already_installed_output(&normalized_output) {
        info!("Mise à jour déjà appliquée : {}", name);
        return Ok(format!("{} est déjà à jour.", name));
    }

    if output.status.success() {
        info!("Mise à jour réussie : {}", name);
        return Ok(format!("{} a été mis à jour avec succès.", name));
    }

    let code = output.status.code().unwrap_or(-1);

    if code == -1978335189
        || code == (0x8A15002Bu32 as i32)
        || privilege_error_output(&normalized_output)
    {
        error!(
            "Erreur de privilèges ou application fermée requise pour {}",
            name
        );
        return Err(format!(
            "{} : fermez le logiciel s'il est ouvert et relancez NeoGet en tant qu'administrateur.",
            name
        ));
    }

    let code = output.status.code();
    if let Some(msg) = requires_interactive_or_elevation(&normalized_output, code) {
        error!(
            "Interaction/élévation requis pour la mise à jour de {} : {}",
            name, msg
        );
        let code_str = match code {
            Some(c) => format!(" (code de sortie: {})", c),
            None => String::new(),
        };
        return Err(format!("{} : {}{}", name, msg, code_str));
    }

    error!(
        "Échec de la mise à jour de {} (Code: {})",
        name,
        output.status.code().unwrap_or(-1)
    );
    Err(format!(
        "Échec de la mise à jour de {} (Code: {}).\nSTDOUT: {}\nSTDERR: {}",
        name,
        output.status.code().unwrap_or(-1),
        stdout,
        stderr
    ))
}

#[tauri::command]
pub async fn get_installed_software() -> Result<Vec<InstalledResult>, String> {
    info!("Récupération de la liste des logiciels installés via WinGet...");
    let mut cmd = TokioCommand::new("winget");
    cmd.args(["list", "--accept-source-agreements"]);

    let output = run_command_with_timeout(
        &mut cmd,
        WINGET_SEARCH_TIMEOUT,
        "la récupération de la liste des logiciels",
    )
    .await?;

    if let Some(message) = winget_scan_error("L'inventaire des logiciels", &output) {
        return Err(message);
    }
    if !output.status.success() {
        return Ok(Vec::new());
    }

    let stdout = decode_command_output(&output.stdout);
    let clean_stdout = stdout.replace("\r\n", "\n").replace('\r', "\n");
    let mut results = Vec::new();
    let lines: Vec<&str> = clean_stdout.lines().collect();
    info!("[get_installed] {} lignes de sortie WinGet", lines.len());

    if lines.len() < 2 {
        ensure_empty_winget_output("l'inventaire", &stdout)?;
        return Ok(results);
    }

    // Find the header line: must contain "version" AND " id " or "identifiant"
    let mut header_idx = None;
    for (idx, line) in lines.iter().enumerate().take(30) {
        let l = line.to_lowercase();
        if l.contains("version")
            && (l.contains(" id ")
                || l.contains("identifiant")
                || l.starts_with("nom ")
                || l.starts_with("name "))
        {
            header_idx = Some(idx);
            break;
        }
    }

    let h_idx = match header_idx {
        Some(idx) => idx,
        None => {
            ensure_empty_winget_output("l'inventaire", &stdout)?;
            return Ok(results);
        }
    };

    let header_lower = lines[h_idx].to_lowercase();
    info!(
        "[get_installed] Header détecté à ligne {}: '{}'",
        h_idx, lines[h_idx]
    );

    // Use word-boundary column detection
    let id_idx = find_col_pos(&header_lower, &["id", "identifiant"]).unwrap_or(40);
    let version_idx = find_col_pos(&header_lower, &["version"]).unwrap_or(id_idx + 30);
    let available_idx =
        find_col_pos(&header_lower, &["disponible", "available"]).unwrap_or(version_idx + 20);
    let source_idx = find_col_pos(&header_lower, &["source"]).unwrap_or(available_idx + 15);
    info!(
        "[get_installed] Colonnes: name=0, id={}, version={}, available={}, source={}",
        id_idx, version_idx, available_idx, source_idx
    );

    for line in lines.iter().skip(h_idx + 2) {
        if line.trim().is_empty()
            || line.starts_with('-')
            || line.starts_with('\u{2500}')
            || is_winget_summary_line(line)
        {
            continue;
        }

        let chars: Vec<char> = line.chars().collect();
        let len = chars.len();
        if len < id_idx {
            continue;
        }

        let safe_slice = |start: usize, end: usize| -> String {
            if start >= len {
                return String::new();
            }
            let actual_end = std::cmp::min(end, len);
            if actual_end <= start {
                return String::new();
            }
            chars[start..actual_end]
                .iter()
                .collect::<String>()
                .trim()
                .to_string()
        };

        let name = safe_slice(0, id_idx);
        let id = safe_slice(id_idx, version_idx);
        let version = safe_slice(version_idx, available_idx);
        let available = safe_slice(available_idx, source_idx);
        let source = safe_slice(source_idx, len);

        if is_valid_winget_package_id(&id) {
            results.push(InstalledResult {
                name,
                id,
                version,
                available,
                source,
            });
        }
    }

    info!("{} logiciels installés trouvés.", results.len());
    Ok(results)
}

pub async fn uninstall_software(
    id: String,
    name: String,
    mode: Option<String>,
) -> Result<String, String> {
    info!("Tentative de désinstallation de {} (ID: {})", name, id);

    let mut cmd = TokioCommand::new("winget");
    cmd.args([
        "uninstall",
        "--id",
        &id,
        "--exact",
        "--accept-source-agreements",
    ]);
    if mode.unwrap_or_else(|| "silent".to_string()) == "silent" {
        cmd.args(["--disable-interactivity", "--silent"]);
    }

    let output = run_command_with_timeout(
        &mut cmd,
        WINGET_INSTALL_TIMEOUT,
        &format!("la désinstallation de {}", name),
    )
    .await?;

    let stdout = decode_command_output(&output.stdout);
    let stderr = decode_command_output(&output.stderr);
    let normalized_output = normalize_for_match(&format!("{}\n{}", stdout, stderr));

    if no_winget_result(&normalized_output) {
        return Ok(format!("{} n'est déjà plus installé.", name));
    }

    if output.status.success() {
        info!("Désinstallation réussie : {}", name);
        return Ok(format!("{} a été désinstallé avec succès.", name));
    }

    if privilege_error_output(&normalized_output) {
        error!(
            "Erreur de privilèges lors de la désinstallation de {}",
            name
        );
        return Err(format!(
            "Erreur de privilèges : relancez NeoGet en tant qu'administrateur pour désinstaller {}.",
            name
        ));
    }

    if let Some(msg) = requires_interactive_or_elevation(&normalized_output, output.status.code()) {
        error!("Interaction/élévation requis pour {} : {}", name, msg);
        let code_str = match output.status.code() {
            Some(c) => format!(" (code de sortie: {})", c),
            None => String::new(),
        };
        return Err(format!("{} : {}{}", name, msg, code_str));
    }

    error!(
        "Échec de la désinstallation de {} (Code: {})",
        name,
        output.status.code().unwrap_or(-1)
    );
    Err(format!(
        "Échec de la désinstallation de {} (Code: {}).\nSTDOUT: {}\nSTDERR: {}",
        name,
        output.status.code().unwrap_or(-1),
        stdout,
        stderr
    ))
}

#[tauri::command]
pub async fn export_configuration(items: Vec<BatchItem>) -> Result<String, String> {
    crate::operations::validate_batch(&items)?;
    let json_content = serde_json::to_string_pretty(&items)
        .map_err(|e| format!("Erreur sérialisation : {}", e))?;

    let hex_json: String = json_content
        .as_bytes()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect();

    let script = format!(
        r#"
$ProgressPreference = 'SilentlyContinue'
Add-Type -AssemblyName System.Windows.Forms
$FileBrowser = New-Object System.Windows.Forms.SaveFileDialog
$FileBrowser.Filter = "Configuration NeoGet (*.json)|*.json"
$FileBrowser.Title = "Exporter votre configuration"
$FileBrowser.FileName = "neoget-config.json"
$Show = $FileBrowser.ShowDialog()
if ($Show -eq "OK") {{
    $hex = '{}'
    $bytes = New-Object byte[] ($hex.Length / 2)
    for ($i = 0; $i -lt $hex.Length; $i += 2) {{
        $bytes[$i / 2] = [Convert]::ToByte($hex.Substring($i, 2), 16)
    }}
    $json = [System.Text.Encoding]::UTF8.GetString($bytes)
    [System.IO.File]::WriteAllText($FileBrowser.FileName, $json, [System.Text.Encoding]::UTF8)
    Write-Output "SUCCESS:$($FileBrowser.FileName)"
}} else {{
    Write-Output "CANCELLED"
}}
"#,
        hex_json
    );

    let mut cmd = powershell_command(&script);

    let output = run_command_with_timeout(
        &mut cmd,
        Duration::from_secs(600),
        "l'export de configuration",
    )
    .await?;
    let stdout = decode_command_output(&output.stdout);

    if stdout.contains("SUCCESS:") {
        let path = stdout
            .split("SUCCESS:")
            .nth(1)
            .unwrap_or("")
            .trim()
            .to_string();
        Ok(format!(
            "Configuration exportée avec succès dans : {}",
            path
        ))
    } else {
        Err("Export annulé".to_string())
    }
}

#[tauri::command]
pub async fn import_configuration() -> Result<Vec<BatchItem>, String> {
    let script = r#"
$ProgressPreference = 'SilentlyContinue'
Add-Type -AssemblyName System.Windows.Forms
$FileBrowser = New-Object System.Windows.Forms.OpenFileDialog
$FileBrowser.Filter = "Configuration NeoGet (*.json)|*.json"
$FileBrowser.Title = "Importer une configuration"
$Show = $FileBrowser.ShowDialog()
if ($Show -eq "OK") {
    $content = [System.IO.File]::ReadAllText($FileBrowser.FileName)
    Write-Output "SUCCESS:$content"
} else {
    Write-Output "CANCELLED"
}
"#;

    let mut cmd = powershell_command(script);

    let output = run_command_with_timeout(
        &mut cmd,
        Duration::from_secs(600),
        "l'import de configuration",
    )
    .await?;
    let stdout = decode_command_output(&output.stdout);

    if stdout.contains("SUCCESS:") {
        let json_str = stdout.split("SUCCESS:").nth(1).unwrap_or("").trim();
        let items: Vec<BatchItem> = serde_json::from_str(json_str)
            .map_err(|e| format!("Erreur lors de la lecture du fichier JSON : {}", e))?;
        crate::operations::validate_batch(&items)?;
        let mut seen = HashSet::new();
        Ok(items
            .into_iter()
            .filter(|item| seen.insert(item.id.to_lowercase()))
            .collect())
    } else {
        Err("Import annulé".to_string())
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WinGetSource {
    pub name: String,
    pub argument: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WingetActionResult {
    pub command: String,
    pub message: String,
}

fn build_winget_runtime_args(mode: Option<&str>) -> Vec<&'static str> {
    let mut args = vec!["--accept-package-agreements", "--accept-source-agreements"];
    if mode.unwrap_or("silent") == "silent" {
        args.push("--disable-interactivity");
        args.push("--silent");
    }
    args
}

#[tauri::command]
pub async fn reset_winget_sources(manager: State<'_, OperationManager>) -> Result<String, String> {
    let _permit = manager.try_exclusive()?;
    info!("Réinitialisation forcée des sources WinGet...");
    let mut cmd = TokioCommand::new("winget");
    cmd.args(["source", "reset", "--force"]);

    let output = run_command_with_timeout(
        &mut cmd,
        Duration::from_secs(90),
        "la réinitialisation des sources",
    )
    .await?;
    if output.status.success() {
        Ok("Les sources WinGet ont été réinitialisées avec succès.".to_string())
    } else {
        let stderr = decode_command_output(&output.stderr);
        Err(format!("Échec de la réinitialisation : {}", stderr))
    }
}

#[tauri::command]
pub async fn update_winget_sources(manager: State<'_, OperationManager>) -> Result<String, String> {
    let _permit = manager.try_exclusive()?;
    info!("Mise à jour des sources WinGet...");
    let mut cmd = TokioCommand::new("winget");
    cmd.args(["source", "update"]);

    let output = run_command_with_timeout(
        &mut cmd,
        Duration::from_secs(90),
        "la mise à jour des sources",
    )
    .await?;
    if output.status.success() {
        Ok("Les sources WinGet ont été mises à jour.".to_string())
    } else {
        let stderr = decode_command_output(&output.stderr);
        Err(format!("Échec de la mise à jour des sources : {}", stderr))
    }
}

#[tauri::command]
pub async fn remove_winget_source(
    manager: State<'_, OperationManager>,
    name: String,
) -> Result<String, String> {
    let _permit = manager.try_exclusive()?;
    info!("Suppression de la source WinGet: {}", name);
    let mut cmd = TokioCommand::new("winget");
    cmd.args(["source", "remove", &name]);

    let output = run_command_with_timeout(
        &mut cmd,
        Duration::from_secs(90),
        "la suppression de la source WinGet",
    )
    .await?;
    if output.status.success() {
        Ok(format!("Source '{}' supprimée.", name))
    } else {
        let stderr = decode_command_output(&output.stderr);
        Err(format!(
            "Échec suppression de la source '{}': {}",
            name, stderr
        ))
    }
}

#[tauri::command]
pub async fn cleanup_winget_download_cache(
    manager: State<'_, OperationManager>,
) -> Result<String, String> {
    let _permit = manager.try_exclusive()?;
    let script = r#"
Remove-Item "$env:LOCALAPPDATA\Packages\Microsoft.DesktopAppInstaller_8wekyb3d8bbwe\LocalState\DiagOutputDir\*" -Force -ErrorAction SilentlyContinue
Write-Output "Cache winget nettoye."
"#;
    run_powershell_action(
        script,
        Duration::from_secs(45),
        "le nettoyage du cache winget",
    )
    .await
}

#[tauri::command]
pub async fn open_delivery_optimization_settings() -> Result<String, String> {
    let script = r#"
Start-Process "ms-settings:delivery-optimization-advanced"
Write-Output "Parametres Delivery Optimization ouverts."
"#;
    run_powershell_action(
        script,
        Duration::from_secs(20),
        "l'ouverture des parametres Delivery Optimization",
    )
    .await
}

#[tauri::command]
pub async fn run_winget_maintenance_profile(
    manager: State<'_, OperationManager>,
    profile: String,
) -> Result<Vec<WingetActionResult>, String> {
    let normalized = profile.trim().to_lowercase();
    let _permit = manager.try_exclusive()?;
    let mut actions: Vec<Vec<String>> = Vec::new();

    match normalized.as_str() {
        "repair-sources" => {
            actions.push(vec!["source".into(), "reset".into(), "--force".into()]);
            actions.push(vec!["source".into(), "update".into()]);
        }
        _ => {
            return Err(format!(
                "Profil '{}' inconnu. Les mises à jour doivent être lancées par la file d'opérations ; utilisez repair-sources pour les sources.",
                profile
            ));
        }
    }

    let mut results = Vec::new();
    for step in actions {
        let mut cmd = TokioCommand::new("winget");
        for arg in &step {
            cmd.arg(arg);
        }
        let label = format!("winget {}", step.join(" "));
        let output = run_command_with_timeout(&mut cmd, WINGET_INSTALL_TIMEOUT, &label).await?;
        let stderr = decode_command_output(&output.stderr);
        if !output.status.success() {
            return Err(format!(
                "Échec de '{}' (Code: {}). {}",
                label,
                output.status.code().unwrap_or(-1),
                stderr
            ));
        }
        results.push(WingetActionResult {
            command: label,
            message: "OK".to_string(),
        });
    }

    Ok(results)
}

#[tauri::command]
pub async fn list_winget_sources() -> Result<Vec<WinGetSource>, String> {
    info!("Récupération des sources WinGet...");
    let mut cmd = TokioCommand::new("winget");
    cmd.args(["source", "list"]);

    let output =
        run_command_with_timeout(&mut cmd, POWERSHELL_CHECK_TIMEOUT, "le listing des sources")
            .await?;
    let stdout = decode_command_output(&output.stdout);
    let clean_stdout = stdout.replace("\r\n", "\n").replace('\r', "\n");
    let mut results = Vec::new();

    let lines: Vec<&str> = clean_stdout.lines().collect();
    if lines.len() < 3 {
        return Ok(results);
    }

    for line in lines.iter().skip(2) {
        if line.trim().is_empty() || line.starts_with('-') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 {
            results.push(WinGetSource {
                name: parts[0].to_string(),
                argument: parts[1..].join(" "),
            });
        }
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_for_match_removes_common_accents() {
        let normalized =
            normalize_for_match("d\u{00E9}j\u{00E0} install\u{00E9}, acc\u{00E8}s refus\u{00E9}");
        assert_eq!(normalized, "deja installe, acces refuse");
    }

    #[test]
    fn already_installed_output_matches_known_signatures() {
        assert!(already_installed_output(
            "un package existant a deja ete installe"
        ));
        assert!(already_installed_output(
            "found an existing package already installed"
        ));
        assert!(!already_installed_output(
            "installation started successfully"
        ));
    }

    #[test]
    fn empty_winget_results_are_distinct_from_failures() {
        assert!(no_winget_result("no applicable upgrade found"));
        assert!(no_winget_result("aucune mise a jour disponible"));
        assert!(!no_winget_result("source unavailable due to network error"));
        assert!(ensure_empty_winget_output("test", "No upgrades available").is_ok());
        assert!(
            ensure_empty_winget_output("test", "source unavailable due to network error").is_err()
        );
    }

    #[test]
    fn privilege_error_output_matches_known_signatures() {
        assert!(privilege_error_output("0x80070005"));
        assert!(privilege_error_output("access is denied"));
        assert!(privilege_error_output("droits administrateur requis"));
        assert!(!privilege_error_output("operation completed"));
    }

    #[test]
    fn is_valid_winget_package_id_rejects_invalid_and_accepts_valid() {
        assert!(is_valid_winget_package_id("Microsoft.VisualStudioCode"));
        assert!(is_valid_winget_package_id("Mozilla.Firefox"));
        assert!(is_valid_winget_package_id("VideoLAN.VLC"));
        assert!(is_valid_winget_package_id("Publisher-Name.Product_Name"));
        assert!(is_valid_winget_package_id("Tencent.QQ")); // non-ascii not required but should be fine
        assert!(is_valid_winget_package_id("Notepad++.Notepad++"));
        assert!(is_valid_winget_package_id("Microsoft.VCRedist.2015+.x64"));
        assert!(is_valid_winget_package_id("Some.Package~1.0"));
        assert!(is_valid_winget_package_id(
            "Microsoft.WindowsTerminalPreview"
        )); // ensure no false positive
        assert!(is_valid_winget_package_id("Some.NonePackage")); // contains none but not exact token
        assert!(is_valid_winget_package_id("AucunPlus.Un")); // contains aucun but not exact
        assert!(!is_valid_winget_package_id(""));
        assert!(!is_valid_winget_package_id("   "));
        assert!(!is_valid_winget_package_id("bad id with space"));
        assert!(!is_valid_winget_package_id("(bad)"));
        assert!(!is_valid_winget_package_id("test."));
        assert!(!is_valid_winget_package_id("disponible"));
        assert!(!is_valid_winget_package_id("available"));
        assert!(!is_valid_winget_package_id("Aucun"));
        assert!(!is_valid_winget_package_id("aucun"));
        assert!(!is_valid_winget_package_id("none"));
    }

    #[test]
    fn winget_id_validation_blocks_injection_like_strings() {
        assert!(!is_valid_winget_package_id("Test;whoami"));
        assert!(!is_valid_winget_package_id("Test|cmd"));
        assert!(!is_valid_winget_package_id("Test&calc"));
        assert!(!is_valid_winget_package_id("Test`whoami"));
        assert!(!is_valid_winget_package_id("Test$(whoami)"));
    }

    #[test]
    fn requires_interactive_or_elevation_detects_signatures() {
        let n1 = normalize_for_match("Emplacement d'installation requis");
        assert!(requires_interactive_or_elevation(&n1, Some(1)).is_some());
        let n2 = normalize_for_match("Location is required");
        assert!(requires_interactive_or_elevation(&n2, Some(1)).is_some());
        let n3 = normalize_for_match("0x80073CF6 MSIX error");
        let m3 = requires_interactive_or_elevation(&n3, Some(1)).unwrap();
        assert!(m3.contains("MSIX"));
        let n4 = normalize_for_match("appx deployment failed");
        let m4 = requires_interactive_or_elevation(&n4, Some(1)).unwrap();
        assert!(m4.contains("MSIX"));
        let n5 = normalize_for_match("User cancelled");
        assert!(requires_interactive_or_elevation(&n5, Some(1)).is_some());
        let n6 = normalize_for_match("operation completed successfully");
        assert!(requires_interactive_or_elevation(&n6, Some(1)).is_none());
    }

    #[test]
    fn requires_interactive_or_elevation_certificate_vs_msix() {
        let c1 = normalize_for_match("Signature verification failed");
        let m1 = requires_interactive_or_elevation(&c1, Some(-1978335189)).unwrap();
        assert!(m1.contains("certificat"));
        assert!(!m1.contains("MSIX"));
        let c2 = normalize_for_match("Certificat non valide 0x80072f8f");
        let m2 = requires_interactive_or_elevation(&c2, Some(1)).unwrap();
        assert!(m2.contains("certificat"));
        let n1 = normalize_for_match("certificate is used in processus");
        // Do not trigger on generic word alone
        assert!(requires_interactive_or_elevation(&n1, Some(1)).is_none());
        // Simulate log with certificate word but no precise signature
        let log_only = normalize_for_match(
            "downloaded certificate file but operation completed with different error",
        );
        assert!(requires_interactive_or_elevation(&log_only, Some(1234)).is_none());
    }

    #[test]
    fn requires_interactive_or_elevation_no_false_positive_cer() {
        let t1 = normalize_for_match("processus en cours");
        assert!(requires_interactive_or_elevation(&t1, Some(1)).is_none());
        let t2 = normalize_for_match("procédure terminée");
        assert!(requires_interactive_or_elevation(&t2, Some(1)).is_none());
        let t3 = normalize_for_match("exacerber le problème");
        assert!(requires_interactive_or_elevation(&t3, Some(1)).is_none());
        let t4 = normalize_for_match("operation completed successfully");
        assert!(requires_interactive_or_elevation(&t4, Some(1)).is_none());
        let t5 = normalize_for_match("certificate is mentioned in log");
        assert!(requires_interactive_or_elevation(&t5, Some(1)).is_none());
        let t6 = normalize_for_match("installation cancelled in unrelated step");
        // cancelled alone without precise signatures
        assert!(requires_interactive_or_elevation(&t6, Some(1)).is_none());
        let t7 = normalize_for_match("hash sha256 cert abc123");
        assert!(requires_interactive_or_elevation(&t7, Some(5)).is_none());
    }

    #[test]
    fn installing_guard_blocks_parallel_and_releases() {
        IS_INSTALLING.store(false, Ordering::SeqCst);
        let first = InstallingGuard::acquire().expect("first lock should succeed");
        assert!(InstallingGuard::acquire().is_err());
        drop(first);
        assert!(InstallingGuard::acquire().is_ok());
        IS_INSTALLING.store(false, Ordering::SeqCst);
    }

    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "live winget host diagnostic; run with cargo test -- --ignored"]
    async fn test_all_winget_commands() {
        println!("=== DIAGNOSTIC: get_installed_software ===");
        match get_installed_software().await {
            Ok(apps) => {
                println!("SUCCESS: Found {} installed apps", apps.len());
                for app in apps.iter().take(5) {
                    println!("  - {} ({}) [{}]", app.name, app.id, app.version);
                }
            }
            Err(e) => println!("ERROR in get_installed_software: {}", e),
        }

        println!("=== DIAGNOSTIC: check_upgrades ===");
        match check_upgrades(None).await {
            Ok(ups) => {
                println!("SUCCESS: Found {} upgrades", ups.len());
                for up in ups.iter().take(5) {
                    println!(
                        "  - {} ({}) [{} -> {}]",
                        up.name, up.id, up.version, up.available
                    );
                }
            }
            Err(e) => println!("ERROR in check_upgrades: {}", e),
        }

        println!("=== DIAGNOSTIC: search_winget(\"git\") ===");
        match search_winget("git".to_string()).await {
            Ok(res) => {
                println!("SUCCESS: Found {} search results for 'git'", res.len());
                for item in res.iter().take(5) {
                    println!("  - {} ({}) [{}]", item.name, item.id, item.version);
                }
            }
            Err(e) => println!("ERROR in search_winget: {}", e),
        }

        println!("=== DIAGNOSTIC: list_winget_sources ===");
        match list_winget_sources().await {
            Ok(srcs) => {
                println!("SUCCESS: Found {} sources", srcs.len());
                for src in srcs.iter() {
                    println!("  - {}: {}", src.name, src.argument);
                }
            }
            Err(e) => println!("ERROR in list_winget_sources: {}", e),
        }
    }
}
