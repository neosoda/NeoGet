//! Moteur d'exécution mutualisé : processus enfants, PowerShell, délais, annulation.
//!
//! Toutes les commandes système passent par ce module. Les programmes sont
//! lancés avec des arguments directs ; les scripts PowerShell sont des
//! constantes du binaire, jamais du texte fourni par le frontend.

use crate::cleanup::engine::CancelFlag;
use log::error;
use serde::de::DeserializeOwned;
use std::path::PathBuf;
use std::process::{Output, Stdio};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::process::Command as TokioCommand;

/// Évite l'ouverture d'une console visible pour les processus enfants.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// Chemin absolu d'un outil de `System32` : aucune recherche dans le PATH.
pub fn system32(tool: &str) -> PathBuf {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    PathBuf::from(root).join("System32").join(tool)
}

fn powershell_path() -> PathBuf {
    let path = system32("WindowsPowerShell\\v1.0\\powershell.exe");
    if path.exists() {
        path
    } else {
        PathBuf::from("powershell")
    }
}

/// Arrête un processus et toute sa descendance.
fn kill_tree(pid: Option<u32>) {
    let Some(pid) = pid else { return };
    let mut cmd = std::process::Command::new(system32("taskkill.exe"));
    cmd.args(["/T", "/F", "/PID", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd.status();
}

fn prepare(cmd: &mut TokioCommand) {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
}

pub(crate) fn command_launch_error(
    program: &str,
    operation: &str,
    error: &std::io::Error,
) -> String {
    if error.kind() == std::io::ErrorKind::NotFound && program.eq_ignore_ascii_case("winget") {
        return "WinGet est introuvable. Installez ou réparez App Installer, puis réessayez."
            .into();
    }
    format!("Erreur système pendant {} : {}", operation, error)
}

/// Exécute une commande avec un délai maximal. À l'échéance, l'arbre de
/// processus complet est arrêté.
pub(crate) async fn run_command_with_timeout(
    cmd: &mut TokioCommand,
    timeout: Duration,
    operation: &str,
) -> Result<Output, String> {
    prepare(cmd);
    let program = cmd.as_std().get_program().to_string_lossy().to_string();
    let child = cmd.spawn().map_err(|e| {
        error!("Erreur système pendant {}: {}", operation, e);
        command_launch_error(&program, operation, &e)
    })?;
    let pid = child.id();

    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(e)) => {
            error!("Erreur système pendant {}: {}", operation, e);
            Err(command_launch_error(&program, operation, &e))
        }
        Err(_) => {
            kill_tree(pid);
            let message = format!(
                "Timeout de {} secondes atteint pendant {}.",
                timeout.as_secs(),
                operation
            );
            error!("{}", message);
            Err(message)
        }
    }
}

pub(crate) fn decode_command_output(bytes: &[u8]) -> String {
    decode_console_bytes(bytes)
        .trim_start_matches('\u{feff}')
        .to_string()
}

/// Décode la sortie d'un outil Windows : UTF-16 (SFC), UTF-8, sinon page OEM.
pub fn decode_console_bytes(bytes: &[u8]) -> String {
    let zeros = bytes.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
    if bytes.len() >= 4 && zeros * 4 >= bytes.len() {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => decode_oem(bytes),
    }
}

#[cfg(windows)]
fn decode_oem(bytes: &[u8]) -> String {
    #[link(name = "kernel32")]
    extern "system" {
        fn MultiByteToWideChar(
            code_page: u32,
            flags: u32,
            input: *const u8,
            input_len: i32,
            output: *mut u16,
            output_len: i32,
        ) -> i32;
    }
    const CP_OEMCP: u32 = 1;
    let Ok(len) = i32::try_from(bytes.len()) else {
        return String::from_utf8_lossy(bytes).into_owned();
    };
    // SAFETY: les tampons sont valides pour les longueurs transmises ; un
    // caractère multi-octet produit au plus autant d'unités que d'octets.
    let mut wide = vec![0u16; bytes.len()];
    let written =
        unsafe { MultiByteToWideChar(CP_OEMCP, 0, bytes.as_ptr(), len, wide.as_mut_ptr(), len) };
    if written <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    String::from_utf16_lossy(&wide[..written as usize])
}

#[cfg(not(windows))]
fn decode_oem(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub(crate) fn powershell_command(script: &str) -> TokioCommand {
    let mut cmd = TokioCommand::new(powershell_path());
    let utf8_script = format!(
        "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); \
         $OutputEncoding = [Console]::OutputEncoding; {}",
        script
    );
    // Portée processus uniquement : une stratégie d'exécution imposée par GPO
    // reste prioritaire et n'est pas contournée.
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &utf8_script,
    ]);
    cmd
}

/// Échappe un texte destiné à une chaîne PowerShell entre apostrophes.
///
/// PowerShell accepte aussi les apostrophes typographiques comme délimiteurs :
/// elles doivent être doublées au même titre que l'apostrophe droite.
pub(crate) fn escape_powershell_single_quoted(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len() + 8);
    for c in input.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            escaped.push(c);
        }
        escaped.push(c);
    }
    escaped
}

fn failure(operation: &str, output: &Output) -> String {
    let stdout = decode_command_output(&output.stdout);
    let stderr = decode_command_output(&output.stderr);
    let detail = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    format!(
        "Échec de {} (code {}) : {}",
        operation,
        output.status.code().unwrap_or(-1),
        detail.trim()
    )
}

pub(crate) async fn run_powershell_json<T>(
    script: &str,
    timeout: Duration,
    operation: &str,
) -> Result<T, String>
where
    T: DeserializeOwned,
{
    let mut cmd = powershell_command(script);
    let output = run_command_with_timeout(&mut cmd, timeout, operation).await?;
    if !output.status.success() {
        return Err(failure(operation, &output));
    }
    let stdout = decode_command_output(&output.stdout);
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err(format!("{} n'a retourné aucune donnée.", operation));
    }
    serde_json::from_str(trimmed)
        .map_err(|e| format!("Réponse illisible pendant {} : {}", operation, e))
}

pub(crate) async fn run_powershell_action(
    script: &str,
    timeout: Duration,
    operation: &str,
) -> Result<String, String> {
    let mut cmd = powershell_command(script);
    let output = run_command_with_timeout(&mut cmd, timeout, operation).await?;
    if !output.status.success() {
        return Err(failure(operation, &output));
    }
    let stdout = decode_command_output(&output.stdout);
    let message = stdout.trim();
    Ok(if message.is_empty() {
        format!("{} terminé.", operation)
    } else {
        message.to_string()
    })
}

/// Issue d'un processus suivi en direct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamOutcome {
    pub exit_code: Option<i32>,
    pub cancelled: bool,
    pub timed_out: bool,
    pub output: String,
}

/// Exécute un programme en transmettant chaque ligne de sortie réelle.
pub async fn stream_process(
    mut cmd: TokioCommand,
    timeout: Duration,
    cancel: &CancelFlag,
    operation: &str,
    mut on_line: impl FnMut(&str),
) -> Result<StreamOutcome, String> {
    prepare(&mut cmd);
    let program = cmd.as_std().get_program().to_string_lossy().to_string();
    let mut child = cmd
        .spawn()
        .map_err(|e| command_launch_error(&program, operation, &e))?;
    let pid = child.id();
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| format!("Sortie indisponible pendant {}.", operation))?;
    let stderr = child.stderr.take();
    let stderr_task = tokio::spawn(async move {
        let mut buffer = Vec::new();
        if let Some(mut stream) = stderr {
            let _ = stream.read_to_end(&mut buffer).await;
        }
        buffer
    });

    let deadline = Instant::now() + timeout;
    let mut outcome = StreamOutcome {
        exit_code: None,
        cancelled: false,
        timed_out: false,
        output: String::new(),
    };
    let mut pending: Vec<u8> = Vec::new();
    let mut buffer = [0u8; 4096];

    loop {
        if cancel.is_cancelled() {
            outcome.cancelled = true;
            break;
        }
        if Instant::now() >= deadline {
            outcome.timed_out = true;
            break;
        }
        let read = tokio::time::timeout(Duration::from_millis(250), stdout.read(&mut buffer)).await;
        match read {
            Err(_) => continue,
            Ok(Err(e)) => return Err(command_launch_error(&program, operation, &e)),
            Ok(Ok(0)) => break,
            Ok(Ok(count)) => {
                pending.extend_from_slice(&buffer[..count]);
                let complete = last_line_end(&pending);
                if complete > 0 {
                    let chunk: Vec<u8> = pending.drain(..complete).collect();
                    push_lines(&chunk, &mut outcome.output, &mut on_line);
                }
            }
        }
    }

    if outcome.cancelled || outcome.timed_out {
        tokio::task::spawn_blocking(move || kill_tree(pid))
            .await
            .ok();
        let _ = child.kill().await;
    } else {
        push_lines(&pending, &mut outcome.output, &mut on_line);
        let status = child
            .wait()
            .await
            .map_err(|e| command_launch_error(&program, operation, &e))?;
        outcome.exit_code = status.code();
    }
    if let Ok(Ok(errors)) = tokio::time::timeout(Duration::from_secs(5), stderr_task).await {
        push_lines(&errors, &mut outcome.output, &mut on_line);
    }
    Ok(outcome)
}

/// Fin de la dernière ligne complète, en restant aligné sur l'UTF-16.
fn last_line_end(bytes: &[u8]) -> usize {
    let wide = bytes.len() >= 4 && bytes[1] == 0 && bytes[3] == 0;
    if wide {
        let mut end = 0;
        for (index, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
            if *pair == [b'\n', 0] || *pair == [b'\r', 0] {
                end = (index + 1) * 2;
            }
        }
        end
    } else {
        bytes
            .iter()
            .rposition(|b| *b == b'\n' || *b == b'\r')
            .map_or(0, |index| index + 1)
    }
}

fn push_lines(bytes: &[u8], output: &mut String, on_line: &mut impl FnMut(&str)) {
    const MAX_OUTPUT: usize = 256 * 1024;
    for line in decode_console_bytes(bytes).split(['\r', '\n']) {
        let line = line.trim_matches(|c: char| c == '\0' || c == '\u{feff}' || c.is_whitespace());
        if line.is_empty() {
            continue;
        }
        if output.len() < MAX_OUTPUT {
            output.push_str(line);
            output.push('\n');
        }
        on_line(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typographic_quotes_cannot_close_a_powershell_string() {
        assert_eq!(escape_powershell_single_quoted("it's"), "it''s");
        assert_eq!(
            escape_powershell_single_quoted("x\u{2019}; calc; \u{2018}"),
            "x\u{2019}\u{2019}; calc; \u{2018}\u{2018}"
        );
    }

    #[test]
    fn utf16_and_utf8_outputs_are_decoded() {
        let wide: Vec<u8> = "Vérification 42 %"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(decode_console_bytes(&wide), "Vérification 42 %");
        assert_eq!(decode_console_bytes("été".as_bytes()), "été");
    }

    #[test]
    fn wide_lines_are_cut_on_unit_boundaries() {
        let wide: Vec<u8> = "ab\r\ncd"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(last_line_end(&wide), 8);
        assert_eq!(last_line_end(b"10%\r20"), 4);
        assert_eq!(last_line_end(b"partial"), 0);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn slow_command_reports_a_timeout() {
        let mut cmd = powershell_command("Start-Sleep -Seconds 20");
        let error = run_command_with_timeout(&mut cmd, Duration::from_millis(200), "test")
            .await
            .expect_err("command should time out");
        assert!(error.contains("Timeout"));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn streaming_reports_real_lines_and_exit_code() {
        let mut lines = Vec::new();
        let outcome = stream_process(
            powershell_command("Write-Output 'un'; Write-Output 'deux'; exit 3"),
            Duration::from_secs(60),
            &CancelFlag::new(),
            "test",
            |line| lines.push(line.to_string()),
        )
        .await
        .expect("process should run");
        assert_eq!(lines, ["un", "deux"]);
        assert_eq!(outcome.exit_code, Some(3));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn cancellation_stops_the_process() {
        let cancel = CancelFlag::new();
        cancel.cancel();
        let started = Instant::now();
        let outcome = stream_process(
            powershell_command("Start-Sleep -Seconds 30"),
            Duration::from_secs(60),
            &cancel,
            "test",
            |_| {},
        )
        .await
        .expect("process should start");
        assert!(outcome.cancelled);
        assert!(started.elapsed() < Duration::from_secs(20));
    }
}
