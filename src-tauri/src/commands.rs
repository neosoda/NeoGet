use crate::operations::OperationManager;
use log::{error, info, warn};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    collections::HashSet,
    process::{Output, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, State};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command as TokioCommand;

// Windows flag to avoid opening a visible console for child processes.
const CREATE_NO_WINDOW: u32 = 0x08000000;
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

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Software {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub category: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct InstallationStatus {
    pub id: String,
    pub name: String,
    pub status: String,
    pub progress: f32,
    pub message: String,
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

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ProgressPayload {
    pub current_index: usize,
    pub total: usize,
    pub current_name: String,
    pub message: String,
    pub progress_percent: Option<f32>,
    pub is_finished: bool,
    pub error: Option<String>,
}

#[derive(Clone)]
struct ProgressContext {
    app: AppHandle,
    total: usize,
    current_index: usize,
    current_name: String,
    action_label: String,
}

#[derive(Clone)]
struct ProgressRuntime {
    ctx: ProgressContext,
    item_percent_tenths: Arc<AtomicU32>,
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

fn build_batch_final_payload(
    total: usize,
    success_count: usize,
    failed_names: &[String],
) -> ProgressPayload {
    let failure_count = failed_names.len();
    let (current_name, message, error) = if failure_count == 0 {
        (
            "Termine".to_string(),
            "Toutes les installations sont terminees !".to_string(),
            None,
        )
    } else {
        let listed = failed_names
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let remaining = failure_count.saturating_sub(5);
        let suffix = if remaining > 0 {
            format!(" (+{} autre(s))", remaining)
        } else {
            String::new()
        };

        (
            "Termine avec erreurs".to_string(),
            format!(
                "Installations terminees: {} succes, {} echec(s).",
                success_count, failure_count
            ),
            Some(format!("Echecs: {}{}", listed, suffix)),
        )
    };

    ProgressPayload {
        current_index: total,
        total,
        current_name,
        message,
        progress_percent: Some(100.0),
        is_finished: true,
        error,
    }
}

fn parse_last_number(input: &str) -> Option<f32> {
    let mut last = None;
    let mut token = String::new();

    for c in input.chars() {
        if c.is_ascii_digit() || c == '.' || c == ',' {
            token.push(if c == ',' { '.' } else { c });
        } else if !token.is_empty() {
            if let Ok(value) = token.parse::<f32>() {
                last = Some(value);
            }
            token.clear();
        }
    }

    if !token.is_empty() {
        if let Ok(value) = token.parse::<f32>() {
            last = Some(value);
        }
    }

    last
}

fn parse_first_number(input: &str) -> Option<f32> {
    let mut token = String::new();

    for c in input.chars() {
        if c.is_ascii_digit() || c == '.' || c == ',' {
            token.push(if c == ',' { '.' } else { c });
        } else if !token.is_empty() {
            break;
        }
    }

    if token.is_empty() {
        return None;
    }

    token.parse::<f32>().ok()
}

fn extract_explicit_percent(input: &str) -> Option<f32> {
    let percent_pos = input.rfind('%')?;
    let before_percent = &input[..percent_pos];
    let mut digits = String::new();

    for c in before_percent.chars().rev() {
        if c.is_ascii_digit() || c == '.' || c == ',' {
            digits.push(if c == ',' { '.' } else { c });
        } else if !digits.is_empty() {
            break;
        }
    }

    if digits.is_empty() {
        return None;
    }

    let value = digits
        .chars()
        .rev()
        .collect::<String>()
        .parse::<f32>()
        .ok()?;
    Some(value.clamp(0.0, 100.0))
}

fn extract_ratio_percent(input: &str) -> Option<f32> {
    for (slash_idx, _) in input.match_indices('/') {
        if let (Some(current), Some(total)) = (
            parse_last_number(&input[..slash_idx]),
            parse_first_number(&input[slash_idx + 1..]),
        ) {
            if total > 0.0 && current >= 0.0 && current <= total * 1.2 {
                return Some(((current / total) * 100.0).clamp(0.0, 100.0));
            }
        }
    }

    None
}

fn extract_percent(input: &str) -> Option<f32> {
    extract_explicit_percent(input).or_else(|| extract_ratio_percent(input))
}

fn emit_progress(ctx: &ProgressContext, item_percent: f32, message: String, error: Option<String>) {
    let total = ctx.total.max(1);
    let completed_before = ctx.current_index.saturating_sub(1) as f32;
    let overall_percent =
        ((completed_before + item_percent.clamp(0.0, 100.0) / 100.0) / total as f32) * 100.0;

    let payload = ProgressPayload {
        current_index: ctx.current_index,
        total: ctx.total,
        current_name: ctx.current_name.clone(),
        message,
        progress_percent: Some(overall_percent.clamp(0.0, 100.0)),
        is_finished: false,
        error,
    };

    let _ = ctx.app.emit("installation-progress", &payload);
}

fn publish_progress(
    runtime: &ProgressRuntime,
    item_percent: f32,
    message: String,
    error: Option<String>,
) {
    let bounded = item_percent.clamp(0.0, 100.0);
    let next = (bounded * 10.0).round() as u32;
    let mut current = runtime.item_percent_tenths.load(Ordering::Relaxed);

    loop {
        if next <= current || (current > 0 && next < 1000 && next.saturating_sub(current) < 5) {
            return;
        }

        match runtime.item_percent_tenths.compare_exchange_weak(
            current,
            next,
            Ordering::AcqRel,
            Ordering::Relaxed,
        ) {
            Ok(_) => {
                emit_progress(&runtime.ctx, next as f32 / 10.0, message, error);
                return;
            }
            Err(actual) => current = actual,
        }
    }
}

fn start_estimated_progress(runtime: ProgressRuntime) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        publish_progress(
            &runtime,
            1.0,
            format!(
                "{} de {} en cours...",
                runtime.ctx.action_label, runtime.ctx.current_name
            ),
            None,
        );

        let mut elapsed_ms = 0u64;
        loop {
            tokio::time::sleep(Duration::from_millis(850)).await;
            elapsed_ms += 850;

            let elapsed = elapsed_ms as f32 / 1000.0;
            let estimated = if elapsed < 18.0 {
                2.0 + elapsed * 2.6
            } else if elapsed < 90.0 {
                48.0 + (elapsed - 18.0) * 0.48
            } else {
                82.0 + ((elapsed - 90.0) * 0.04).min(10.0)
            };

            publish_progress(
                &runtime,
                estimated.min(92.0),
                format!(
                    "{} de {} en cours...",
                    runtime.ctx.action_label, runtime.ctx.current_name
                ),
                None,
            );
        }
    })
}

async fn read_stream_with_progress<R>(
    mut reader: R,
    progress: Option<ProgressRuntime>,
) -> Result<Vec<u8>, std::io::Error>
where
    R: AsyncRead + Unpin,
{
    let mut collected = Vec::new();
    let mut buffer = [0u8; 1024];

    loop {
        let read = reader.read(&mut buffer).await?;
        if read == 0 {
            break;
        }

        collected.extend_from_slice(&buffer[..read]);

        if let Some(ctx) = &progress {
            let chunk = decode_command_output(&buffer[..read]);
            if let Some(percent) = extract_percent(&chunk) {
                publish_progress(
                    ctx,
                    percent,
                    format!(
                        "{} de {} : {}%",
                        ctx.ctx.action_label,
                        ctx.ctx.current_name,
                        percent.round() as u32
                    ),
                    None,
                );
            }
        }
    }

    Ok(collected)
}

async fn run_command_streaming_with_timeout(
    cmd: &mut TokioCommand,
    timeout: Duration,
    operation: &str,
    progress: Option<ProgressContext>,
) -> Result<Output, String> {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    cmd.kill_on_drop(true);
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    let program = cmd.as_std().get_program().to_string_lossy().to_string();
    let mut child = cmd.spawn().map_err(|e| {
        error!("Erreur systeme pendant {}: {}", operation, e);
        command_launch_error(&program, operation, &e)
    })?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let progress_runtime = progress.map(|ctx| ProgressRuntime {
        ctx,
        item_percent_tenths: Arc::new(AtomicU32::new(0)),
    });
    let heartbeat_task = progress_runtime.clone().map(start_estimated_progress);
    let stdout_progress = progress_runtime.clone();
    let stderr_progress = progress_runtime.clone();

    let task = async move {
        let stdout_task = stdout.map(|stream| {
            tokio::spawn(async move { read_stream_with_progress(stream, stdout_progress).await })
        });
        let stderr_task = stderr.map(|stream| {
            tokio::spawn(async move { read_stream_with_progress(stream, stderr_progress).await })
        });

        let status = child.wait().await.map_err(|e| {
            error!("Erreur systeme pendant {}: {}", operation, e);
            format!("Erreur systeme pendant {}: {}", operation, e)
        })?;

        let stdout = match stdout_task {
            Some(task) => task
                .await
                .map_err(|e| format!("Erreur lecture stdout pendant {}: {}", operation, e))?
                .map_err(|e| format!("Erreur lecture stdout pendant {}: {}", operation, e))?,
            None => Vec::new(),
        };

        let stderr = match stderr_task {
            Some(task) => task
                .await
                .map_err(|e| format!("Erreur lecture stderr pendant {}: {}", operation, e))?
                .map_err(|e| format!("Erreur lecture stderr pendant {}: {}", operation, e))?,
            None => Vec::new(),
        };

        Ok(Output {
            status,
            stdout,
            stderr,
        })
    };

    let result = tokio::time::timeout(timeout, task).await;
    if let Some(task) = heartbeat_task {
        task.abort();
    }

    match result {
        Ok(result) => result,
        Err(_) => {
            error!(
                "Timeout de {} secondes atteint pendant {}",
                timeout.as_secs(),
                operation
            );
            Err(format!(
                "Timeout de {} secondes atteint pendant {}.",
                timeout.as_secs(),
                operation
            ))
        }
    }
}

async fn run_command_with_timeout(
    cmd: &mut TokioCommand,
    timeout: Duration,
    operation: &str,
) -> Result<Output, String> {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    cmd.kill_on_drop(true);

    let program = cmd.as_std().get_program().to_string_lossy().to_string();
    match tokio::time::timeout(timeout, cmd.output()).await {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(e)) => {
            error!("Erreur systeme pendant {}: {}", operation, e);
            Err(command_launch_error(&program, operation, &e))
        }
        Err(_) => {
            error!(
                "Timeout de {} secondes atteint pendant {}",
                timeout.as_secs(),
                operation
            );
            Err(format!(
                "Timeout de {} secondes atteint pendant {}.",
                timeout.as_secs(),
                operation
            ))
        }
    }
}

fn decode_command_output(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .trim_start_matches('\u{feff}')
        .to_string()
}

fn powershell_command(script: &str) -> TokioCommand {
    let mut cmd = TokioCommand::new("powershell");
    let utf8_script = format!(
        "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); \
         $OutputEncoding = [Console]::OutputEncoding; {}",
        script
    );

    cmd.args([
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &utf8_script,
    ]);
    cmd
}

fn escape_powershell_single_quoted(input: &str) -> String {
    input.replace('\'', "''")
}

async fn run_powershell_json<T>(
    script: &str,
    timeout: Duration,
    operation: &str,
) -> Result<T, String>
where
    T: DeserializeOwned,
{
    let mut cmd = powershell_command(script);
    let output = run_command_with_timeout(&mut cmd, timeout, operation).await?;
    let stdout = decode_command_output(&output.stdout);
    let stderr = decode_command_output(&output.stderr);

    if !output.status.success() {
        return Err(format!(
            "Echec de {} (Code: {}).\nSTDOUT: {}\nSTDERR: {}",
            operation,
            output.status.code().unwrap_or(-1),
            stdout,
            stderr
        ));
    }

    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err(format!("{} n'a retourne aucune donnee JSON.", operation));
    }

    serde_json::from_str(trimmed).map_err(|e| {
        format!(
            "Erreur JSON pendant {} : {}\nSortie: {}",
            operation, e, trimmed
        )
    })
}

async fn run_powershell_action(
    script: &str,
    timeout: Duration,
    operation: &str,
) -> Result<String, String> {
    let mut cmd = powershell_command(script);
    let output = run_command_with_timeout(&mut cmd, timeout, operation).await?;
    let stdout = decode_command_output(&output.stdout);
    let stderr = decode_command_output(&output.stderr);

    if output.status.success() {
        let message = stdout.trim();
        if message.is_empty() {
            Ok(format!("{} termine.", operation))
        } else {
            Ok(message.to_string())
        }
    } else {
        Err(format!(
            "Echec de {} (Code: {}).\nSTDOUT: {}\nSTDERR: {}",
            operation,
            output.status.code().unwrap_or(-1),
            stdout,
            stderr
        ))
    }
}

async fn run_winget_install(
    id: &str,
    name: &str,
    mode: Option<&str>,
    progress: Option<ProgressContext>,
) -> Result<String, String> {
    info!("Tentative d'installation de {} (ID: {})", name, id);

    let mut cmd = TokioCommand::new("winget");
    cmd.args(["install", "--id", id, "--exact"]);
    for arg in build_winget_runtime_args(mode) {
        cmd.arg(arg);
    }
    cmd.arg("--force");

    let output = run_command_streaming_with_timeout(
        &mut cmd,
        WINGET_INSTALL_TIMEOUT,
        &format!("l'installation de {}", name),
        progress,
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

#[tauri::command]
pub async fn get_software_list() -> Result<Vec<Software>, String> {
    Ok(vec![])
}

#[tauri::command]
pub async fn install_software(
    app: AppHandle,
    id: String,
    name: String,
    mode: Option<String>,
) -> Result<String, String> {
    let _guard = InstallingGuard::acquire()?;
    run_winget_install(
        &id,
        &name,
        mode.as_deref(),
        Some(ProgressContext {
            app,
            total: 1,
            current_index: 1,
            current_name: name.clone(),
            action_label: "Installation".to_string(),
        }),
    )
    .await
}

// Internal install function reused by the batch pipeline.
async fn install_software_internal(
    app: AppHandle,
    id: &str,
    name: &str,
    mode: Option<&str>,
    total: usize,
    current_index: usize,
) -> Result<String, String> {
    run_winget_install(
        id,
        name,
        mode,
        Some(ProgressContext {
            app,
            total,
            current_index,
            current_name: name.to_string(),
            action_label: "Installation".to_string(),
        }),
    )
    .await
}

#[tauri::command]
pub async fn install_software_batch(
    app: AppHandle,
    items: Vec<BatchItem>,
    mode: Option<String>,
) -> Result<String, String> {
    if items.is_empty() {
        warn!("Batch annule: aucun element fourni.");
        return Err("Aucun logiciel selectionne pour l'installation groupee.".to_string());
    }

    let guard = InstallingGuard::acquire()?;
    info!(
        "Lancement d'une installation groupee (batch) pour {} logiciels",
        items.len()
    );

    tauri::async_runtime::spawn(async move {
        let _guard = guard;
        let total = items.len();
        let mut success_count = 0usize;
        let mut failed_names: Vec<String> = Vec::new();

        // Delay so the frontend overlay is mounted and listening.
        tokio::time::sleep(Duration::from_millis(500)).await;

        for (index, item) in items.iter().enumerate() {
            let current_index = index + 1;
            info!(
                "Traitement batch {}/{} : {}",
                current_index, total, item.name
            );

            let payload = ProgressPayload {
                current_index,
                total,
                current_name: item.name.clone(),
                message: format!(
                    "Installation de {} ({}/{})",
                    item.name, current_index, total
                ),
                progress_percent: Some((index as f32 / total.max(1) as f32) * 100.0),
                is_finished: false,
                error: None,
            };

            let _ = app.emit("installation-progress", &payload);

            match install_software_internal(
                app.clone(),
                &item.id,
                &item.name,
                mode.as_deref(),
                total,
                current_index,
            )
            .await
            {
                Ok(_) => {
                    success_count += 1;
                    info!("Succes batch pour {}", item.name);
                    emit_progress(
                        &ProgressContext {
                            app: app.clone(),
                            total,
                            current_index,
                            current_name: item.name.clone(),
                            action_label: "Installation".to_string(),
                        },
                        100.0,
                        format!("{} installe ({}/{})", item.name, current_index, total),
                        None,
                    );
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                Err(e) => {
                    failed_names.push(item.name.clone());
                    error!("Erreur lors du traitement batch de {} : {}", item.name, e);

                    let error_payload = ProgressPayload {
                        current_index,
                        total,
                        current_name: item.name.clone(),
                        message: format!("Erreur lors de l'installation de {}", item.name),
                        progress_percent: Some(
                            (current_index as f32 / total.max(1) as f32) * 100.0,
                        ),
                        is_finished: false,
                        error: Some(e),
                    };

                    let _ = app.emit("installation-progress", &error_payload);
                    tokio::time::sleep(Duration::from_secs(3)).await;
                }
            }
        }

        let failure_count = failed_names.len();
        info!(
            "Fin du batch: {} succes, {} echec(s)",
            success_count, failure_count
        );

        let final_payload = build_batch_final_payload(total, success_count, &failed_names);
        let _ = app.emit("installation-progress", &final_payload);
    });

    Ok("Batch lance en arriere-plan".to_string())
}

#[tauri::command]
pub async fn upgrade_software_batch(
    app: AppHandle,
    items: Vec<BatchItem>,
    mode: Option<String>,
) -> Result<String, String> {
    if items.is_empty() {
        warn!("Batch de mise à jour annulé: aucun élément fourni.");
        return Err("Aucun logiciel sélectionné pour la mise à jour.".to_string());
    }

    let guard = InstallingGuard::acquire()?;
    info!(
        "Lancement d'une mise à jour groupée (batch) pour {} logiciel(s)",
        items.len()
    );

    tauri::async_runtime::spawn(async move {
        let _guard = guard;
        let total = items.len();
        let mut success_count = 0usize;
        let mut failed_names: Vec<String> = Vec::new();

        tokio::time::sleep(Duration::from_millis(300)).await;

        for (index, item) in items.iter().enumerate() {
            let current_index = index + 1;
            info!(
                "Traitement mise à jour batch {}/{} : {}",
                current_index, total, item.name
            );

            let payload = ProgressPayload {
                current_index,
                total,
                current_name: item.name.clone(),
                message: format!("Mise à jour de {} ({}/{})", item.name, current_index, total),
                progress_percent: Some((index as f32 / total.max(1) as f32) * 100.0),
                is_finished: false,
                error: None,
            };

            let _ = app.emit("installation-progress", &payload);

            match upgrade_software(
                app.clone(),
                item.id.clone(),
                item.name.clone(),
                mode.clone(),
                None,
            )
            .await
            {
                Ok(_) => {
                    success_count += 1;
                    info!("Succès mise à jour batch pour {}", item.name);
                    let _ = app.emit("software-upgraded", serde_json::json!({ "id": item.id }));
                    emit_progress(
                        &ProgressContext {
                            app: app.clone(),
                            total,
                            current_index,
                            current_name: item.name.clone(),
                            action_label: "Mise à jour".to_string(),
                        },
                        100.0,
                        format!("{} mis à jour ({}/{})", item.name, current_index, total),
                        None,
                    );
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                Err(e) => {
                    failed_names.push(item.name.clone());
                    error!(
                        "Erreur lors de la mise à jour batch de {} : {}",
                        item.name, e
                    );

                    let error_payload = ProgressPayload {
                        current_index,
                        total,
                        current_name: item.name.clone(),
                        message: format!("Échec mise à jour de {}", item.name),
                        progress_percent: Some(
                            (current_index as f32 / total.max(1) as f32) * 100.0,
                        ),
                        is_finished: false,
                        error: Some(e),
                    };

                    let _ = app.emit("installation-progress", &error_payload);
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
            }
        }

        let failure_count = failed_names.len();
        info!(
            "Fin du batch mise à jour: {} succès, {} échec(s)",
            success_count, failure_count
        );

        let final_payload = build_batch_final_payload(total, success_count, &failed_names);
        let _ = app.emit("installation-progress", &final_payload);
    });

    Ok("Mise à jour groupée lancée en arrière-plan".to_string())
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
    $tempFile = [System.IO.Path]::Combine([System.IO.Path]::GetTempPath(), 'winget.msixbundle')
    Invoke-WebRequest -Uri $msixUrl -OutFile $tempFile -TimeoutSec 300
    if (-not (Test-Path $tempFile) -or (Get-Item $tempFile).Length -lt 1MB) { throw "Téléchargement WinGet incomplet ou vide" }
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

#[tauri::command]
pub async fn get_installation_status(id: String) -> Result<InstallationStatus, String> {
    Ok(InstallationStatus {
        id,
        name: "Status".to_string(),
        status: "completed".to_string(),
        progress: 100.0,
        message: "Operation terminee".to_string(),
    })
}

#[tauri::command]
pub async fn is_admin() -> Result<bool, String> {
    info!("Verification des droits Administrateur...");
    let mut cmd = powershell_command(
        "([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole] 'Administrator')",
    );

    let output = run_command_with_timeout(
        &mut cmd,
        POWERSHELL_CHECK_TIMEOUT,
        "la verification des droits administrateur",
    )
    .await;

    match output {
        Ok(out) => {
            let res = decode_command_output(&out.stdout);
            let admin = res.trim() == "True";
            info!("Droits Administrateur : {}", admin);
            Ok(admin)
        }
        Err(e) => {
            error!("Erreur lors de la verification des droits Admin : {}", e);
            Ok(false)
        }
    }
}

#[tauri::command]
pub async fn relaunch_as_admin(manager: State<'_, OperationManager>) -> Result<String, String> {
    if manager.has_active() {
        return Err("Attendez la fin des opérations avant de relancer NeoGet.".into());
    }
    info!("Relancement de NeoGet avec privilèges administrateur (UAC)...");
    let exe = std::env::current_exe()
        .map_err(|e| format!("Impossible de déterminer le chemin de l'exécutable : {}", e))?;
    let script = format!(
        "Start-Process -FilePath '{}' -Verb RunAs",
        escape_powershell_single_quoted(&exe.to_string_lossy())
    );
    let mut cmd = powershell_command(&script);
    let output = run_command_with_timeout(
        &mut cmd,
        POWERSHELL_CHECK_TIMEOUT,
        "la relance administrateur",
    )
    .await?;
    if !output.status.success() {
        return Err(format!(
            "Relance administrateur annulée ou refusée : {}",
            decode_command_output(&output.stderr)
        ));
    }
    std::process::exit(0);
}

fn command_launch_error(program: &str, operation: &str, error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound && program.eq_ignore_ascii_case("winget") {
        return "WinGet est introuvable. Installez ou réparez App Installer, puis réessayez."
            .into();
    }
    format!("Erreur système pendant {} : {}", operation, error)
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

#[tauri::command]
pub async fn upgrade_software(
    app: AppHandle,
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

    let output = run_command_streaming_with_timeout(
        &mut cmd,
        WINGET_INSTALL_TIMEOUT,
        &format!("la mise à jour de {}", name),
        Some(ProgressContext {
            app,
            total: 1,
            current_index: 1,
            current_name: name.clone(),
            action_label: "Mise à jour".to_string(),
        }),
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

#[tauri::command]
pub async fn uninstall_software(
    app: AppHandle,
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

    let output = run_command_streaming_with_timeout(
        &mut cmd,
        WINGET_INSTALL_TIMEOUT,
        &format!("la désinstallation de {}", name),
        Some(ProgressContext {
            app,
            total: 1,
            current_index: 1,
            current_name: name.clone(),
            action_label: "Désinstallation".to_string(),
        }),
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
        Duration::from_secs(60),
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
        Duration::from_secs(60),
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
pub struct SystemDiagnostic {
    pub os_name: String,
    pub os_version: String,
    pub ram_total: f32,
    pub ram_used: f32,
    pub ram_free: f32,
    pub disk_total: f32,
    pub disk_used: f32,
    pub disk_free: f32,
    pub dev_mode: bool,
    pub winget_version: String,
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
pub async fn get_system_diagnostic() -> Result<SystemDiagnostic, String> {
    info!("Récupération du diagnostic système via PowerShell...");
    let script = r#"
$OS = Get-CimInstance Win32_OperatingSystem -ErrorAction SilentlyContinue
if (-not $OS) {
    $OS = [PSCustomObject]@{ Caption = "Windows 10/11"; Version = "Unknown" }
}
$TotalRAM = 16.0
$FreeRAM = 8.0
try {
    $TotalRAM = [Math]::Round(($OS.TotalVisibleMemorySize / 1024 / 1024), 2)
    $FreeRAM = [Math]::Round(($OS.FreePhysicalMemory / 1024 / 1024), 2)
} catch {}
$UsedRAM = [Math]::Round(($TotalRAM - $FreeRAM), 2)

$TotalDisk = 250.0
$FreeDisk = 100.0
$UsedDisk = 150.0
try {
    $Drive = Get-PSDrive C -ErrorAction SilentlyContinue
    $TotalDisk = [Math]::Round(($Drive.Used + $Drive.Free) / 1GB, 2)
    $FreeDisk = [Math]::Round($Drive.Free / 1GB, 2)
    $UsedDisk = [Math]::Round($Drive.Used / 1GB, 2)
} catch {}

$DevMode = $false
try {
    $DevMode = (Get-ItemProperty -Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock" -Name "AllowDevelopmentWithoutDevLicense" -ErrorAction SilentlyContinue).AllowDevelopmentWithoutDevLicense -eq 1
} catch {}

$WingetVersion = "Non installé"
try {
    $raw = & winget --version
    $WingetVersion = $raw.Trim()
} catch {}

$Diagnostic = @{
    os_name = $OS.Caption
    os_version = $OS.Version
    ram_total = $TotalRAM
    ram_used = $UsedRAM
    ram_free = $FreeRAM
    disk_total = $TotalDisk
    disk_used = $UsedDisk
    disk_free = $FreeDisk
    dev_mode = $DevMode
    winget_version = $WingetVersion
}

Write-Output (ConvertTo-Json $Diagnostic)
"#;

    let mut cmd = powershell_command(script);

    let output = run_command_with_timeout(
        &mut cmd,
        POWERSHELL_CHECK_TIMEOUT,
        "la récupération du diagnostic",
    )
    .await?;
    let stdout = decode_command_output(&output.stdout);

    let diag: SystemDiagnostic = serde_json::from_str(&stdout)
        .map_err(|e| format!("Erreur lors de l'analyse du rapport de diagnostic : {}", e))?;

    Ok(diag)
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
pub async fn winget_upgrade_all(
    app: AppHandle,
    include_unknown: bool,
    force: bool,
    mode: Option<String>,
) -> Result<String, String> {
    info!("Mise à jour globale WinGet démarrée...");

    // Fetch available upgrades first to allow sequential fallback if global command fails
    let upgrades = check_upgrades(Some(include_unknown))
        .await
        .unwrap_or_default();

    let mut cmd = TokioCommand::new("winget");
    cmd.args(["upgrade", "--all"]);
    for arg in build_winget_runtime_args(mode.as_deref()) {
        cmd.arg(arg);
    }
    if include_unknown {
        cmd.arg("--include-unknown");
    }
    if force {
        cmd.arg("--force");
    }

    let output = run_command_streaming_with_timeout(
        &mut cmd,
        WINGET_INSTALL_TIMEOUT,
        "la mise à jour globale WinGet",
        Some(ProgressContext {
            app: app.clone(),
            total: if upgrades.is_empty() {
                1
            } else {
                upgrades.len()
            },
            current_index: 1,
            current_name: "Tous les paquets".to_string(),
            action_label: "Mise à jour globale".to_string(),
        }),
    )
    .await;

    if let Ok(ref out) = output {
        if out.status.success() {
            return Ok("Mise à jour globale terminée avec succès.".to_string());
        }
    }

    // Fallback if 'winget upgrade --all' failed: Upgrade each package individually
    if upgrades.is_empty() {
        let err_msg = match output {
            Ok(out) => {
                let stdout = decode_command_output(&out.stdout);
                let stderr = decode_command_output(&out.stderr);
                format!(
                    "Échec de la mise à jour globale (Code: {}).\nSTDOUT: {}\nSTDERR: {}",
                    out.status.code().unwrap_or(-1),
                    stdout,
                    stderr
                )
            }
            Err(e) => format!("Échec de la mise à jour globale : {}", e),
        };
        return Err(err_msg);
    }

    info!(
        "[winget_upgrade_all] 'winget upgrade --all' a échoué. Bascule automatique sur la mise à jour séquentielle de {} paquet(s)...",
        upgrades.len()
    );

    let mut succeeded = Vec::new();
    let mut failed = Vec::new();

    for (idx, item) in upgrades.iter().enumerate() {
        info!(
            "[winget_upgrade_all] [{}/{}] Upgrade séquentiel : {} ({})",
            idx + 1,
            upgrades.len(),
            item.name,
            item.id
        );

        match upgrade_software(
            app.clone(),
            item.id.clone(),
            item.name.clone(),
            mode.clone(),
            None,
        )
        .await
        {
            Ok(_) => {
                succeeded.push(item.name.clone());
            }
            Err(err) => {
                let reason = if err.contains("emplacement d'installation") {
                    format!("{} (emplacement requis)", item.name)
                } else {
                    format!("{} (échec)", item.name)
                };
                failed.push(reason);
            }
        }
    }

    if !succeeded.is_empty() {
        if failed.is_empty() {
            Ok(format!(
                "Mise à jour globale terminée avec succès ({} paquet(s) mis à jour).",
                succeeded.len()
            ))
        } else {
            Ok(format!(
                "Mise à jour effectuée pour {}/{} paquet(s) ({}) . Paquet(s) ignoré(s) : {}.",
                succeeded.len(),
                upgrades.len(),
                succeeded.join(", "),
                failed.join(", ")
            ))
        }
    } else {
        Err(format!(
            "Échec de la mise à jour globale. Les paquets suivants requièrent une intervention : {}.",
            failed.join(", ")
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
    app: AppHandle,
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
        let output = run_command_streaming_with_timeout(
            &mut cmd,
            WINGET_INSTALL_TIMEOUT,
            &label,
            Some(ProgressContext {
                app: app.clone(),
                total: 1,
                current_index: 1,
                current_name: "Maintenance WinGet".to_string(),
                action_label: "Maintenance".to_string(),
            }),
        )
        .await?;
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

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WindowsTweak {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub risk: String,
    pub enabled: bool,
    pub requires_admin: bool,
    pub restart_required: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CleanupItem {
    pub id: String,
    pub name: String,
    pub description: String,
    pub size_bytes: u64,
    pub item_count: u64,
    pub requires_admin: bool,
    pub selected: bool,
}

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
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ScheduledTaskEntry {
    pub id: String,
    pub task_name: String,
    pub task_path: String,
    pub state: String,
    pub enabled: bool,
}

pub const SUPPORTED_WINDOWS_TWEAK_IDS: &[&str] = &[
    "show_file_extensions",
    "show_hidden_files",
    "compact_explorer",
    "classic_context_menu",
    "launch_to_this_pc",
    "clipboard_history",
    "taskbar_seconds",
    "hide_widgets",
    "taskbar_left_align",
    "taskbar_end_task",
    "dark_mode",
    "disable_game_dvr",
    "disable_mouse_acceleration",
    "reduce_suggestions",
    "disable_copilot",
    "disable_bing_search",
    "speed_up_menus",
    "numlock_on_boot",
    "disable_hibernation",
];

pub const SUPPORTED_CLEANUP_ITEM_IDS: &[&str] = &[
    "user_temp",
    "system_temp",
    "prefetch",
    "thumbnail_cache",
    "crash_dumps",
    "windows_update_cache",
    "recycle_bin",
];

pub fn is_supported_windows_tweak_id(id: &str) -> bool {
    SUPPORTED_WINDOWS_TWEAK_IDS.contains(&id)
}

pub fn is_supported_cleanup_item_id(id: &str) -> bool {
    SUPPORTED_CLEANUP_ITEM_IDS.contains(&id)
}

fn cleanup_item_requires_admin(id: &str) -> bool {
    matches!(id, "system_temp" | "prefetch" | "windows_update_cache")
}

#[tauri::command]
pub async fn get_windows_tweaks() -> Result<Vec<WindowsTweak>, String> {
    let script = r#"
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'

function Get-DwordValue {
    param([string]$Path, [string]$Name, [int]$Default)
    try {
        $value = (Get-ItemProperty -Path $Path -Name $Name -ErrorAction Stop).$Name
        if ($null -eq $value) { return $Default }
        return [int]$value
    } catch {
        return $Default
    }
}

function Get-StringValue {
    param([string]$Path, [string]$Name, [string]$Default)
    try {
        $value = (Get-ItemProperty -Path $Path -Name $Name -ErrorAction Stop).$Name
        if ($null -eq $value) { return $Default }
        return [string]$value
    } catch {
        return $Default
    }
}

function Test-Key {
    param([string]$Path)
    try { return (Test-Path -Path $Path) } catch { return $false }
}

$advanced = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
$taskbarDev = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarDeveloperSettings'
$personalize = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
$clipboard = 'HKCU:\Software\Microsoft\Clipboard'
$explorerPolicy = 'HKCU:\Software\Policies\Microsoft\Windows\Explorer'
$desktop = 'HKCU:\Control Panel\Desktop'
$mouse = 'HKCU:\Control Panel\Mouse'
$keyboard = 'HKCU:\Control Panel\Keyboard'
$contentDelivery = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager'
$advertising = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo'
$copilot = 'HKCU:\Software\Policies\Microsoft\Windows\WindowsCopilot'
$classicMenu = 'HKCU:\Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32'
$hibernate = Get-DwordValue 'HKLM:\SYSTEM\CurrentControlSet\Control\Power' 'HibernateEnabled' 1

$items = @(
    [pscustomobject]@{
        id = 'show_file_extensions'
        name = 'Afficher les extensions'
        description = 'Rend visibles les extensions de fichiers dans l Explorateur.'
        category = 'Explorateur'
        risk = 'Faible'
        enabled = ((Get-DwordValue $advanced 'HideFileExt' 1) -eq 0)
        requires_admin = $false
        restart_required = 'Explorateur'
    },
    [pscustomobject]@{
        id = 'show_hidden_files'
        name = 'Afficher les fichiers caches'
        description = 'Affiche les fichiers et dossiers caches pour faciliter le diagnostic.'
        category = 'Explorateur'
        risk = 'Faible'
        enabled = ((Get-DwordValue $advanced 'Hidden' 2) -eq 1)
        requires_admin = $false
        restart_required = 'Explorateur'
    },
    [pscustomobject]@{
        id = 'compact_explorer'
        name = 'Vue compacte Explorer'
        description = 'Reduit l espacement vertical dans les listes de fichiers.'
        category = 'Explorateur'
        risk = 'Faible'
        enabled = ((Get-DwordValue $advanced 'UseCompactMode' 0) -eq 1)
        requires_admin = $false
        restart_required = 'Explorateur'
    },
    [pscustomobject]@{
        id = 'classic_context_menu'
        name = 'Menu contextuel classique'
        description = 'Restaure le menu clic droit complet de Windows 10 sur Windows 11.'
        category = 'Explorateur'
        risk = 'Modere'
        enabled = (Test-Key $classicMenu)
        requires_admin = $false
        restart_required = 'Explorateur'
    },
    [pscustomobject]@{
        id = 'launch_to_this_pc'
        name = 'Ouvrir Explorer sur Ce PC'
        description = 'Ouvre l Explorateur Windows directement sur Ce PC au lieu de Accueil.'
        category = 'Explorateur'
        risk = 'Faible'
        enabled = ((Get-DwordValue $advanced 'LaunchTo' 2) -eq 1)
        requires_admin = $false
        restart_required = $null
    },
    [pscustomobject]@{
        id = 'clipboard_history'
        name = 'Historique du presse-papiers'
        description = 'Active l historique multi-elements du presse-papiers (Win + V).'
        category = 'Explorateur'
        risk = 'Faible'
        enabled = ((Get-DwordValue $clipboard 'EnableClipboardHistory' 0) -eq 1)
        requires_admin = $false
        restart_required = $null
    },
    [pscustomobject]@{
        id = 'taskbar_seconds'
        name = 'Secondes dans l horloge'
        description = 'Affiche les secondes dans l horloge de la barre des taches.'
        category = 'Interface'
        risk = 'Faible'
        enabled = ((Get-DwordValue $advanced 'ShowSecondsInSystemClock' 0) -eq 1)
        requires_admin = $false
        restart_required = 'Explorateur'
    },
    [pscustomobject]@{
        id = 'hide_widgets'
        name = 'Masquer les widgets'
        description = 'Retire le bouton Widgets de la barre des taches.'
        category = 'Interface'
        risk = 'Faible'
        enabled = ((Get-DwordValue $advanced 'TaskbarDa' 1) -eq 0)
        requires_admin = $false
        restart_required = 'Explorateur'
    },
    [pscustomobject]@{
        id = 'taskbar_left_align'
        name = 'Barre des taches a gauche'
        description = 'Aligne les icones de la barre des taches a gauche sur Windows 11.'
        category = 'Interface'
        risk = 'Faible'
        enabled = ((Get-DwordValue $advanced 'TaskbarAl' 1) -eq 0)
        requires_admin = $false
        restart_required = 'Explorateur'
    },
    [pscustomobject]@{
        id = 'taskbar_end_task'
        name = 'Bouton Fin de tache (Barre des taches)'
        description = 'Ajoute l option Fin de tache au clic droit sur une application dans la barre des taches.'
        category = 'Interface'
        risk = 'Faible'
        enabled = ((Get-DwordValue $taskbarDev 'TaskbarEndTask' 0) -eq 1)
        requires_admin = $false
        restart_required = $null
    },
    [pscustomobject]@{
        id = 'dark_mode'
        name = 'Theme sombre Windows & Apps'
        description = 'Active le mode sombre natif pour le systeme Windows et les applications.'
        category = 'Apparence'
        risk = 'Faible'
        enabled = (((Get-DwordValue $personalize 'AppsUseLightTheme' 1) -eq 0) -and ((Get-DwordValue $personalize 'SystemUsesLightTheme' 1) -eq 0))
        requires_admin = $false
        restart_required = $null
    },
    [pscustomobject]@{
        id = 'disable_game_dvr'
        name = 'Desactiver Game DVR'
        description = 'Coupe l enregistrement en arriere-plan Xbox Game Bar.'
        category = 'Gaming'
        risk = 'Faible'
        enabled = ((Get-DwordValue 'HKCU:\System\GameConfigStore' 'GameDVR_Enabled' 1) -eq 0)
        requires_admin = $false
        restart_required = $null
    },
    [pscustomobject]@{
        id = 'disable_mouse_acceleration'
        name = 'Desactiver l acceleration souris'
        description = 'Desactive l amelioration de la precision du pointeur pour un mouvement 1:1.'
        category = 'Gaming'
        risk = 'Faible'
        enabled = (((Get-StringValue $mouse 'MouseSpeed' '1') -eq '0') -and ((Get-StringValue $mouse 'MouseThreshold1' '6') -eq '0') -and ((Get-StringValue $mouse 'MouseThreshold2' '10') -eq '0'))
        requires_admin = $false
        restart_required = 'Session'
    },
    [pscustomobject]@{
        id = 'reduce_suggestions'
        name = 'Reduire les suggestions'
        description = 'Desactive plusieurs recommandations, publicites et contenus suggeres.'
        category = 'Confidentialite'
        risk = 'Faible'
        enabled = ((Get-DwordValue $advertising 'Enabled' 1) -eq 0)
        requires_admin = $false
        restart_required = $null
    },
    [pscustomobject]@{
        id = 'disable_copilot'
        name = 'Desactiver Copilot'
        description = 'Applique la strategie utilisateur qui masque Windows Copilot.'
        category = 'Confidentialite'
        risk = 'Faible'
        enabled = ((Get-DwordValue $copilot 'TurnOffWindowsCopilot' 0) -eq 1)
        requires_admin = $false
        restart_required = 'Session'
    },
    [pscustomobject]@{
        id = 'disable_bing_search'
        name = 'Desactiver Bing dans le menu Demarrer'
        description = 'Coupe les resultats web Bing et suggestions en ligne dans la recherche Windows.'
        category = 'Confidentialite'
        risk = 'Faible'
        enabled = ((Get-DwordValue $explorerPolicy 'DisableSearchBoxSuggestions' 0) -eq 1)
        requires_admin = $false
        restart_required = 'Explorateur'
    },
    [pscustomobject]@{
        id = 'speed_up_menus'
        name = 'Accelerer l affichage des menus'
        description = 'Reduit MenuShowDelay et supprime le delai de demarrage Explorer.'
        category = 'Performance'
        risk = 'Faible'
        enabled = ((Get-StringValue $desktop 'MenuShowDelay' '400') -eq '0')
        requires_admin = $false
        restart_required = 'Explorateur'
    },
    [pscustomobject]@{
        id = 'numlock_on_boot'
        name = 'Activer Verr Num au demarrage'
        description = 'Active automatiquement le pave numerique a l ouverture de session.'
        category = 'Systeme'
        risk = 'Faible'
        enabled = ((Get-StringValue $keyboard 'InitialKeyboardIndicators' '0') -eq '2')
        requires_admin = $false
        restart_required = $null
    },
    [pscustomobject]@{
        id = 'disable_hibernation'
        name = 'Desactiver l hibernation'
        description = 'Desactive hiberfil.sys et libere l espace disque associe.'
        category = 'Energie'
        risk = 'Modere'
        enabled = ($hibernate -eq 0)
        requires_admin = $true
        restart_required = $null
    }
)

ConvertTo-Json -InputObject @($items) -Depth 5 -Compress
"#;

    run_powershell_json(
        script,
        POWERSHELL_CHECK_TIMEOUT,
        "la lecture des optimisations Windows",
    )
    .await
}

#[tauri::command]
pub async fn apply_windows_tweak(
    manager: State<'_, OperationManager>,
    id: String,
    enabled: bool,
) -> Result<String, String> {
    if !is_supported_windows_tweak_id(&id) {
        return Err(format!("Optimisation inconnue : {}", id));
    }
    let _permit = manager.try_exclusive()?;
    let ps_enabled = if enabled { "$true" } else { "$false" };
    let script_template = match id.as_str() {
        "show_file_extensions" => {
            r#"
$enable = __ENABLED__
$path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
New-Item -Path $path -Force | Out-Null
New-ItemProperty -Path $path -Name HideFileExt -PropertyType DWord -Value $(if ($enable) { 0 } else { 1 }) -Force | Out-Null
Write-Output 'Extensions de fichiers mises a jour.'
"#
        }
        "show_hidden_files" => {
            r#"
$enable = __ENABLED__
$path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
New-Item -Path $path -Force | Out-Null
New-ItemProperty -Path $path -Name Hidden -PropertyType DWord -Value $(if ($enable) { 1 } else { 2 }) -Force | Out-Null
Write-Output 'Affichage des fichiers caches mis a jour.'
"#
        }
        "compact_explorer" => {
            r#"
$enable = __ENABLED__
$path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
New-Item -Path $path -Force | Out-Null
New-ItemProperty -Path $path -Name UseCompactMode -PropertyType DWord -Value $(if ($enable) { 1 } else { 0 }) -Force | Out-Null
Write-Output 'Vue compacte de l Explorateur mise a jour.'
"#
        }
        "classic_context_menu" => {
            r#"
$enable = __ENABLED__
$key = 'HKCU\Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}'
if ($enable) {
    reg.exe add "$key\InprocServer32" /ve /f | Out-Null
} else {
    reg.exe delete $key /f 2>$null | Out-Null
}
Write-Output 'Menu contextuel classique mis a jour.'
"#
        }
        "launch_to_this_pc" => {
            r#"
$enable = __ENABLED__
$path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
New-Item -Path $path -Force | Out-Null
New-ItemProperty -Path $path -Name LaunchTo -PropertyType DWord -Value $(if ($enable) { 1 } else { 2 }) -Force | Out-Null
Write-Output 'Dossier d ouverture Explorer mis a jour.'
"#
        }
        "clipboard_history" => {
            r#"
$enable = __ENABLED__
$path = 'HKCU:\Software\Microsoft\Clipboard'
New-Item -Path $path -Force | Out-Null
New-ItemProperty -Path $path -Name EnableClipboardHistory -PropertyType DWord -Value $(if ($enable) { 1 } else { 0 }) -Force | Out-Null
Write-Output 'Historique du presse-papiers mis a jour.'
"#
        }
        "taskbar_seconds" => {
            r#"
$enable = __ENABLED__
$path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
New-Item -Path $path -Force | Out-Null
New-ItemProperty -Path $path -Name ShowSecondsInSystemClock -PropertyType DWord -Value $(if ($enable) { 1 } else { 0 }) -Force | Out-Null
Write-Output 'Horloge de la barre des taches mise a jour.'
"#
        }
        "hide_widgets" => {
            r#"
$enable = __ENABLED__
$path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
New-Item -Path $path -Force | Out-Null
New-ItemProperty -Path $path -Name TaskbarDa -PropertyType DWord -Value $(if ($enable) { 0 } else { 1 }) -Force | Out-Null
Write-Output 'Bouton Widgets mis a jour.'
"#
        }
        "taskbar_left_align" => {
            r#"
$enable = __ENABLED__
$path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
New-Item -Path $path -Force | Out-Null
New-ItemProperty -Path $path -Name TaskbarAl -PropertyType DWord -Value $(if ($enable) { 0 } else { 1 }) -Force | Out-Null
Write-Output 'Alignement de la barre des taches mis a jour.'
"#
        }
        "taskbar_end_task" => {
            r#"
$enable = __ENABLED__
$path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarDeveloperSettings'
New-Item -Path $path -Force | Out-Null
New-ItemProperty -Path $path -Name TaskbarEndTask -PropertyType DWord -Value $(if ($enable) { 1 } else { 0 }) -Force | Out-Null
Write-Output 'Option Fin de tache dans la barre des taches mise a jour.'
"#
        }
        "dark_mode" => {
            r#"
$enable = __ENABLED__
$val = if ($enable) { 0 } else { 1 }
$path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
New-Item -Path $path -Force | Out-Null
New-ItemProperty -Path $path -Name AppsUseLightTheme -PropertyType DWord -Value $val -Force | Out-Null
New-ItemProperty -Path $path -Name SystemUsesLightTheme -PropertyType DWord -Value $val -Force | Out-Null
Write-Output 'Theme sombre Windows mis a jour.'
"#
        }
        "disable_game_dvr" => {
            r#"
$enable = __ENABLED__
$capture = if ($enable) { 0 } else { 1 }
New-Item -Path 'HKCU:\System\GameConfigStore' -Force | Out-Null
New-Item -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\GameDVR' -Force | Out-Null
New-ItemProperty -Path 'HKCU:\System\GameConfigStore' -Name GameDVR_Enabled -PropertyType DWord -Value $capture -Force | Out-Null
New-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\GameDVR' -Name AppCaptureEnabled -PropertyType DWord -Value $capture -Force | Out-Null
Write-Output 'Xbox Game DVR mis a jour.'
"#
        }
        "disable_mouse_acceleration" => {
            r#"
$enable = __ENABLED__
$path = 'HKCU:\Control Panel\Mouse'
New-Item -Path $path -Force | Out-Null
if ($enable) {
    New-ItemProperty -Path $path -Name MouseSpeed -PropertyType String -Value '0' -Force | Out-Null
    New-ItemProperty -Path $path -Name MouseThreshold1 -PropertyType String -Value '0' -Force | Out-Null
    New-ItemProperty -Path $path -Name MouseThreshold2 -PropertyType String -Value '0' -Force | Out-Null
} else {
    New-ItemProperty -Path $path -Name MouseSpeed -PropertyType String -Value '1' -Force | Out-Null
    New-ItemProperty -Path $path -Name MouseThreshold1 -PropertyType String -Value '6' -Force | Out-Null
    New-ItemProperty -Path $path -Name MouseThreshold2 -PropertyType String -Value '10' -Force | Out-Null
}
Write-Output 'Acceleration souris mise a jour.'
"#
        }
        "reduce_suggestions" => {
            r#"
$enable = __ENABLED__
$value = if ($enable) { 0 } else { 1 }
$paths = @(
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo',
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager'
)
foreach ($path in $paths) { New-Item -Path $path -Force | Out-Null }
New-ItemProperty -Path $paths[0] -Name Enabled -PropertyType DWord -Value $value -Force | Out-Null
$names = @(
    'ContentDeliveryAllowed',
    'OemPreInstalledAppsEnabled',
    'PreInstalledAppsEnabled',
    'SilentInstalledAppsEnabled',
    'SubscribedContent-338387Enabled',
    'SubscribedContent-338388Enabled',
    'SubscribedContent-338389Enabled',
    'SubscribedContent-353694Enabled',
    'SubscribedContent-353696Enabled',
    'SystemPaneSuggestionsEnabled'
)
foreach ($name in $names) {
    New-ItemProperty -Path $paths[1] -Name $name -PropertyType DWord -Value $value -Force | Out-Null
}
Write-Output 'Suggestions et contenus sponsorises mis a jour.'
"#
        }
        "disable_copilot" => {
            r#"
$enable = __ENABLED__
$path = 'HKCU:\Software\Policies\Microsoft\Windows\WindowsCopilot'
New-Item -Path $path -Force | Out-Null
New-ItemProperty -Path $path -Name TurnOffWindowsCopilot -PropertyType DWord -Value $(if ($enable) { 1 } else { 0 }) -Force | Out-Null
Write-Output 'Strategie Copilot mise a jour.'
"#
        }
        "disable_bing_search" => {
            r#"
$enable = __ENABLED__
$path = 'HKCU:\Software\Policies\Microsoft\Windows\Explorer'
New-Item -Path $path -Force | Out-Null
New-ItemProperty -Path $path -Name DisableSearchBoxSuggestions -PropertyType DWord -Value $(if ($enable) { 1 } else { 0 }) -Force | Out-Null
Write-Output 'Recherche web Bing dans le menu Demarrer mise a jour.'
"#
        }
        "speed_up_menus" => {
            r#"
$enable = __ENABLED__
$desktopPath = 'HKCU:\Control Panel\Desktop'
$serializePath = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize'
New-Item -Path $desktopPath -Force | Out-Null
New-Item -Path $serializePath -Force | Out-Null
New-ItemProperty -Path $desktopPath -Name MenuShowDelay -PropertyType String -Value $(if ($enable) { '0' } else { '400' }) -Force | Out-Null
New-ItemProperty -Path $serializePath -Name StartupDelayInMSec -PropertyType DWord -Value $(if ($enable) { 0 } else { 1000 }) -Force | Out-Null
Write-Output 'Delai d affichage des menus mis a jour.'
"#
        }
        "numlock_on_boot" => {
            r#"
$enable = __ENABLED__
$val = if ($enable) { '2' } else { '0' }
$path = 'HKCU:\Control Panel\Keyboard'
New-Item -Path $path -Force | Out-Null
New-ItemProperty -Path $path -Name InitialKeyboardIndicators -PropertyType String -Value $val -Force | Out-Null
try {
    New-PSDrive -Name HKU -PSProvider Registry -Root HKEY_USERS -ErrorAction SilentlyContinue | Out-Null
    if (Test-Path 'HKU:\.DEFAULT\Control Panel\Keyboard') {
        New-ItemProperty -Path 'HKU:\.DEFAULT\Control Panel\Keyboard' -Name InitialKeyboardIndicators -PropertyType String -Value $val -Force -ErrorAction SilentlyContinue | Out-Null
    }
} catch {}
Write-Output 'Etat Verr Num au demarrage mis a jour.'
"#
        }
        "disable_hibernation" => {
            r#"
$enable = __ENABLED__
if ($enable) {
    powercfg.exe /hibernate off
} else {
    powercfg.exe /hibernate on
}
if ($LASTEXITCODE -ne 0) { throw 'powercfg a retourne une erreur. Relancez NeoGet en administrateur.' }
Write-Output 'Etat de l hibernation mis a jour.'
"#
        }
        _ => return Err(format!("Optimisation inconnue : {}", id)),
    };

    let script = script_template.replace("__ENABLED__", ps_enabled);
    run_powershell_action(
        &script,
        Duration::from_secs(60),
        "l'application de l'optimisation Windows",
    )
    .await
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
pub async fn scan_cleanup_items() -> Result<Vec<CleanupItem>, String> {
    let script = r#"
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'

function Measure-CleanupPath {
    param([string[]]$Paths, [string]$Filter = '*')
    $bytes = [int64]0
    $count = [int64]0
    foreach ($path in ($Paths | Sort-Object -Unique)) {
        if (-not [string]::IsNullOrWhiteSpace($path) -and (Test-Path -LiteralPath $path)) {
            try {
                Get-ChildItem -LiteralPath $path -Filter $Filter -Force -Recurse -ErrorAction SilentlyContinue |
                    Where-Object { -not $_.PSIsContainer } |
                    ForEach-Object {
                        $bytes += [int64]$_.Length
                        $count += 1
                    }
            } catch {}
        }
    }
    [pscustomobject]@{ bytes = $bytes; count = $count }
}

$defs = @(
    [pscustomobject]@{
        id = 'user_temp'
        name = 'Temporaires utilisateur'
        description = 'Caches et fichiers temporaires du profil courant.'
        paths = @($env:TEMP, $env:TMP)
        filter = '*'
        requires_admin = $false
        selected = $true
    },
    [pscustomobject]@{
        id = 'system_temp'
        name = 'Temporaires Windows'
        description = 'Fichiers temporaires systeme dans Windows\Temp.'
        paths = @((Join-Path $env:WINDIR 'Temp'))
        filter = '*'
        requires_admin = $true
        selected = $false
    },
    [pscustomobject]@{
        id = 'prefetch'
        name = 'Prefetch'
        description = 'Cache de lancement Windows, reconstruit automatiquement.'
        paths = @((Join-Path $env:WINDIR 'Prefetch'))
        filter = '*'
        requires_admin = $true
        selected = $false
    },
    [pscustomobject]@{
        id = 'thumbnail_cache'
        name = 'Miniatures Explorer'
        description = 'Base locale des miniatures d images et videos.'
        paths = @((Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\Explorer'))
        filter = 'thumbcache*.db'
        requires_admin = $false
        selected = $true
    },
    [pscustomobject]@{
        id = 'crash_dumps'
        name = 'Rapports de plantage (CrashDumps)'
        description = 'Fichiers de vidage memoire locaux des applications plantees.'
        paths = @((Join-Path $env:LOCALAPPDATA 'CrashDumps'))
        filter = '*.dmp'
        requires_admin = $false
        selected = $true
    },
    [pscustomobject]@{
        id = 'windows_update_cache'
        name = 'Cache Windows Update'
        description = 'Paquets telecharges par Windows Update.'
        paths = @((Join-Path $env:WINDIR 'SoftwareDistribution\Download'))
        filter = '*'
        requires_admin = $true
        selected = $false
    },
    [pscustomobject]@{
        id = 'recycle_bin'
        name = 'Corbeille'
        description = 'Elements supprimes conserves sur les lecteurs locaux.'
        paths = @('C:\$Recycle.Bin')
        filter = '*'
        requires_admin = $false
        selected = $false
    }
)

$items = foreach ($def in $defs) {
    $measure = Measure-CleanupPath -Paths $def.paths -Filter $def.filter
    [pscustomobject]@{
        id = $def.id
        name = $def.name
        description = $def.description
        size_bytes = [int64]$measure.bytes
        item_count = [int64]$measure.count
        requires_admin = [bool]$def.requires_admin
        selected = [bool]$def.selected
    }
}

ConvertTo-Json -InputObject @($items) -Depth 5 -Compress
"#;

    run_powershell_json(script, Duration::from_secs(120), "le scan de nettoyage").await
}

#[tauri::command]
pub async fn clean_windows_items(
    manager: State<'_, OperationManager>,
    mut ids: Vec<String>,
) -> Result<String, String> {
    if ids.is_empty() {
        return Err("Aucun element de nettoyage selectionne.".to_string());
    }
    if let Some(unknown) = ids.iter().find(|id| !is_supported_cleanup_item_id(id)) {
        return Err(format!("Zone de nettoyage inconnue : {}", unknown));
    }
    let _permit = manager.try_exclusive()?;
    if ids.iter().any(|id| cleanup_item_requires_admin(id)) && !is_admin().await? {
        return Err("Droits administrateur requis pour les zones selectionnees.".to_string());
    }
    let mut seen = std::collections::HashSet::new();
    ids.retain(|id| seen.insert(id.clone()));

    let ids_json = serde_json::to_string(&ids)
        .map_err(|e| format!("Erreur de preparation du nettoyage : {}", e))?;
    let escaped_ids = escape_powershell_single_quoted(&ids_json);
    let script = r#"
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'
$ids = '__IDS_JSON__' | ConvertFrom-Json
$processed = 0
$script:failed = 0

function Clear-Children {
    param([string[]]$Paths, [string]$Filter = '*')
    foreach ($path in ($Paths | Sort-Object -Unique)) {
        if ([string]::IsNullOrWhiteSpace($path)) { continue }
        try {
            if (-not (Test-Path -LiteralPath $path -ErrorAction Stop)) { continue }
            Get-ChildItem -LiteralPath $path -Filter $Filter -Force -ErrorAction Stop |
                ForEach-Object {
                    try {
                        Remove-Item -LiteralPath $_.FullName -Recurse -Force -ErrorAction Stop
                    } catch { $script:failed++ }
                }
        } catch { $script:failed++ }
    }
}

foreach ($id in @($ids)) {
    switch ($id) {
        'user_temp' {
            Clear-Children -Paths @($env:TEMP, $env:TMP)
            $processed++
        }
        'system_temp' {
            Clear-Children -Paths @((Join-Path $env:WINDIR 'Temp'))
            $processed++
        }
        'prefetch' {
            Clear-Children -Paths @((Join-Path $env:WINDIR 'Prefetch'))
            $processed++
        }
        'thumbnail_cache' {
            Clear-Children -Paths @((Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\Explorer')) -Filter 'thumbcache*.db'
            $processed++
        }
        'crash_dumps' {
            Clear-Children -Paths @((Join-Path $env:LOCALAPPDATA 'CrashDumps')) -Filter '*.dmp'
            $processed++
        }
        'windows_update_cache' {
            Clear-Children -Paths @((Join-Path $env:WINDIR 'SoftwareDistribution\Download'))
            $processed++
        }
        'recycle_bin' {
            try { Clear-RecycleBin -Force -ErrorAction Stop } catch { $script:failed++ }
            $processed++
        }
    }
}

if ($script:failed -gt 0) {
    Write-Output ("Nettoyage incomplet : {0} zone(s) tentee(s), {1} erreur(s). Certains elements peuvent deja avoir ete supprimes." -f $processed, $script:failed)
    exit 1
}
Write-Output ("Nettoyage termine : {0} zone(s) traitee(s)." -f $processed)
"#
    .replace("__IDS_JSON__", &escaped_ids);

    run_powershell_action(&script, Duration::from_secs(180), "le nettoyage Windows").await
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
    } else {
        'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
    }

    try {
        $data = (Get-ItemProperty -Path "$Root\$approvedPath" -Name $ValueName -ErrorAction Stop).$ValueName
        if ($data -is [byte[]] -and $data.Length -gt 0) {
            return ($data[0] -ne 3)
        }
    } catch {}
    return $true
}

function Add-RunEntries {
    param([System.Collections.ArrayList]$Items, [string]$Root, [string]$Scope, [string]$Path, [string]$Kind)
    $fullPath = "$Root\$Path"
    try {
        $props = Get-ItemProperty -Path $fullPath -ErrorAction Stop
        foreach ($prop in $props.PSObject.Properties) {
            if ($prop.Name -like 'PS*') { continue }
            $enabled = Get-StartupApprovedEnabled -Root $Root -Kind $Kind -ValueName $prop.Name
            [void]$Items.Add([pscustomobject]@{
                id = "$Scope|$Kind|$($prop.Name)"
                name = [string]$prop.Name
                command = [string]$prop.Value
                location = $fullPath
                scope = $Scope
                kind = $Kind
                value_name = [string]$prop.Name
                enabled = [bool]$enabled
            })
        }
    } catch {}
}

function Add-StartupFolderEntries {
    param([System.Collections.ArrayList]$Items, [string]$Path, [string]$Scope)
    if (-not (Test-Path -LiteralPath $Path)) { return }
    try {
        Get-ChildItem -LiteralPath $Path -Force -ErrorAction SilentlyContinue |
            Where-Object { -not $_.PSIsContainer } |
            ForEach-Object {
                $root = if ($Scope -eq 'HKLM') { 'HKLM:' } else { 'HKCU:' }
                $enabled = Get-StartupApprovedEnabled -Root $root -Kind 'StartupFolder' -ValueName $_.Name
                [void]$Items.Add([pscustomobject]@{
                    id = "$Scope|StartupFolder|$($_.Name)"
                    name = [string]$_.BaseName
                    command = [string]$_.FullName
                    location = [string]$Path
                    scope = $Scope
                    kind = 'StartupFolder'
                    value_name = [string]$_.Name
                    enabled = [bool]$enabled
                })
            }
    } catch {}
}

$items = New-Object System.Collections.ArrayList
Add-RunEntries -Items $items -Root 'HKCU:' -Scope 'HKCU' -Path 'Software\Microsoft\Windows\CurrentVersion\Run' -Kind 'Run'
Add-RunEntries -Items $items -Root 'HKCU:' -Scope 'HKCU' -Path 'Software\Microsoft\Windows\CurrentVersion\RunOnce' -Kind 'RunOnce'
Add-RunEntries -Items $items -Root 'HKLM:' -Scope 'HKLM' -Path 'Software\Microsoft\Windows\CurrentVersion\Run' -Kind 'Run'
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
    let entry_json = serde_json::to_string(&entry)
        .map_err(|e| format!("Erreur de preparation du demarrage : {}", e))?;
    let escaped_entry = escape_powershell_single_quoted(&entry_json);
    let ps_enabled = if enabled { "$true" } else { "$false" };
    let script = r#"
$entry = '__ENTRY_JSON__' | ConvertFrom-Json
$enable = __ENABLED__
$bytes = if ($enable) {
    [byte[]](2,0,0,0,0,0,0,0,0,0,0,0)
} else {
    [byte[]](3,0,0,0,0,0,0,0,0,0,0,0)
}

$root = if ($entry.scope -eq 'HKLM') { 'HKLM:' } else { 'HKCU:' }
$approvedPath = if ($entry.kind -eq 'RunOnce') {
    'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\RunOnce'
} elseif ($entry.kind -eq 'StartupFolder') {
    'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder'
} else {
    'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
}

$fullPath = "$root\$approvedPath"
New-Item -Path $fullPath -Force | Out-Null
New-ItemProperty -Path $fullPath -Name $entry.value_name -Value $bytes -PropertyType Binary -Force | Out-Null
Write-Output ("Demarrage mis a jour : {0}" -f $entry.name)
"#
    .replace("__ENTRY_JSON__", &escaped_entry)
    .replace("__ENABLED__", ps_enabled);

    run_powershell_action(
        &script,
        Duration::from_secs(45),
        "la mise a jour du demarrage",
    )
    .await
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
            enabled = ($_.State -ne 'Disabled')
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
    fn escape_powershell_single_quoted_escapes_quotes() {
        assert_eq!(escape_powershell_single_quoted("hello"), "hello");
        assert_eq!(escape_powershell_single_quoted("it's"), "it''s");
        assert_eq!(escape_powershell_single_quoted("a'b\"c"), "a''b\"c");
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
    fn extract_percent_reads_explicit_percent_and_transfer_ratio() {
        assert_eq!(extract_percent("Downloading package 42%"), Some(42.0));
        assert_eq!(extract_percent("  25.0 MB / 100.0 MB"), Some(25.0));
        assert_eq!(extract_percent("  12,5 MB / 50 MB"), Some(25.0));
        assert_eq!(extract_percent("no progress here"), None);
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

    #[test]
    fn build_batch_final_payload_success_path() {
        let failed: Vec<String> = vec![];
        let payload = build_batch_final_payload(3, 3, &failed);
        assert_eq!(payload.current_index, 3);
        assert_eq!(payload.total, 3);
        assert!(payload.is_finished);
        assert!(payload.error.is_none());
        assert_eq!(payload.current_name, "Termine");
    }

    #[test]
    fn build_batch_final_payload_failure_path() {
        let failed = vec!["PkgA".to_string(), "PkgB".to_string()];
        let payload = build_batch_final_payload(4, 2, &failed);
        assert_eq!(payload.current_index, 4);
        assert_eq!(payload.total, 4);
        assert!(payload.is_finished);
        assert!(payload.error.is_some());
        assert_eq!(payload.current_name, "Termine avec erreurs");
        assert!(payload.message.contains("2 succes, 2 echec(s)"));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn run_command_with_timeout_reports_timeout() {
        let mut cmd = powershell_command("Start-Sleep -Seconds 2; Write-Output 'done'");

        let result = run_command_with_timeout(&mut cmd, Duration::from_millis(100), "test");
        let error = result.await.expect_err("command should timeout");
        assert!(error.contains("Timeout"));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn run_command_with_timeout_allows_fast_command() {
        let mut cmd = powershell_command("Write-Output 'ok'");

        let output = run_command_with_timeout(&mut cmd, Duration::from_secs(5), "test")
            .await
            .expect("command should complete");
        let stdout = decode_command_output(&output.stdout);
        assert!(stdout.to_lowercase().contains("ok"));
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

    #[test]
    fn supported_windows_tweaks_whitelist_is_valid() {
        assert_eq!(SUPPORTED_WINDOWS_TWEAK_IDS.len(), 19);
        assert!(is_supported_windows_tweak_id("dark_mode"));
        assert!(is_supported_windows_tweak_id("taskbar_left_align"));
        assert!(is_supported_windows_tweak_id("taskbar_end_task"));
        assert!(is_supported_windows_tweak_id("clipboard_history"));
        assert!(is_supported_windows_tweak_id("launch_to_this_pc"));
        assert!(is_supported_windows_tweak_id("disable_bing_search"));
        assert!(is_supported_windows_tweak_id("speed_up_menus"));
        assert!(is_supported_windows_tweak_id("numlock_on_boot"));
        assert!(is_supported_windows_tweak_id("disable_mouse_acceleration"));
        assert!(!is_supported_windows_tweak_id("unknown_tweak"));
    }

    #[test]
    fn cleanup_privilege_policy_matches_protected_zones() {
        for id in SUPPORTED_CLEANUP_ITEM_IDS {
            assert_eq!(
                cleanup_item_requires_admin(id),
                matches!(*id, "system_temp" | "prefetch" | "windows_update_cache")
            );
        }
    }

    #[test]
    fn supported_cleanup_items_whitelist_is_valid() {
        assert_eq!(SUPPORTED_CLEANUP_ITEM_IDS.len(), 7);
        assert!(is_supported_cleanup_item_id("user_temp"));
        assert!(is_supported_cleanup_item_id("system_temp"));
        assert!(is_supported_cleanup_item_id("prefetch"));
        assert!(is_supported_cleanup_item_id("thumbnail_cache"));
        assert!(is_supported_cleanup_item_id("crash_dumps"));
        assert!(is_supported_cleanup_item_id("windows_update_cache"));
        assert!(is_supported_cleanup_item_id("recycle_bin"));
        assert!(!is_supported_cleanup_item_id("unknown_cleanup"));
    }
}
