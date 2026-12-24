//! Diagnostics réseau à la demande : ping, traceroute, DNS, port TCP.

use crate::exec::{escape_powershell_single_quoted, run_powershell_json};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

/// Nom d'hôte ou adresse IP ; tout autre texte est refusé.
fn validate_host(host: &str) -> Result<String, String> {
    let host = host.trim().trim_end_matches('.');
    if host.parse::<IpAddr>().is_ok() {
        return Ok(host.to_string());
    }
    let valid = !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        });
    if valid {
        Ok(host.to_string())
    } else {
        Err("Nom d'hôte ou adresse IP invalide.".to_string())
    }
}

fn script(template: &str, host: &str) -> String {
    template.replace("__HOST__", &escape_powershell_single_quoted(host))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingReply {
    pub sequence: u32,
    /// Statut .NET, identique dans toutes les langues (`Success`, `TimedOut`…).
    pub status: String,
    pub address: Option<String>,
    pub latency_ms: Option<u32>,
}

#[tauri::command]
pub async fn net_ping(host: String) -> Result<Vec<PingReply>, String> {
    const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$ping = New-Object System.Net.NetworkInformation.Ping
$rows = foreach ($i in 1..4) {
    try {
        $r = $ping.Send('__HOST__', 2000)
        $ok = $r.Status -eq 'Success'
        [pscustomobject]@{ sequence = $i; status = [string]$r.Status; address = $(if ($r.Address) { [string]$r.Address } else { $null }); latency_ms = $(if ($ok) { [int]$r.RoundtripTime } else { $null }) }
    } catch {
        [pscustomobject]@{ sequence = $i; status = 'HostNotFound'; address = $null; latency_ms = $null }
    }
    if ($i -lt 4) { Start-Sleep -Milliseconds 400 }
}
ConvertTo-Json -InputObject @($rows) -Compress
"#;
    let host = validate_host(&host)?;
    run_powershell_json(&script(SCRIPT, &host), Duration::from_secs(40), "le ping").await
}

#[tauri::command]
pub async fn net_traceroute(host: String) -> Result<Vec<PingReply>, String> {
    const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$ping = New-Object System.Net.NetworkInformation.Ping
$data = New-Object byte[] 32
$target = [System.Net.Dns]::GetHostAddresses('__HOST__')[0]
$rows = foreach ($ttl in 1..30) {
    $r = $ping.Send($target, 1500, $data, (New-Object System.Net.NetworkInformation.PingOptions $ttl, $true))
    $latency = $null
    if ($r.Address -and $r.Status -in 'Success', 'TtlExpired') {
        # Le délai n'est pas renseigné pour un saut intermédiaire : mesure directe.
        $direct = $ping.Send($r.Address, 1500)
        if ($direct.Status -eq 'Success') { $latency = [int]$direct.RoundtripTime }
    }
    [pscustomobject]@{ sequence = $ttl; status = [string]$r.Status; address = $(if ($r.Address -and $r.Status -ne 'TimedOut') { [string]$r.Address } else { $null }); latency_ms = $latency }
    if ($r.Status -eq 'Success') { break }
}
ConvertTo-Json -InputObject @($rows) -Compress
"#;
    let host = validate_host(&host)?;
    run_powershell_json(
        &script(SCRIPT, &host),
        Duration::from_secs(120),
        "le traceroute",
    )
    .await
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum RecordType {
    A,
    Aaaa,
    Cname,
    Mx,
    Ns,
    Ptr,
    Soa,
    Srv,
    Txt,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsRecord {
    pub name: String,
    pub record_type: String,
    pub ttl_secs: Option<u32>,
    pub value: String,
}

#[tauri::command]
pub async fn net_resolve(
    host: String,
    record_type: RecordType,
    server: Option<String>,
) -> Result<Vec<DnsRecord>, String> {
    const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$query = @{ Name = '__HOST__'; Type = '__TYPE__'; DnsOnly = $true }
if ('__SERVER__') { $query.Server = '__SERVER__' }
try { $answers = @(Resolve-DnsName @query) } catch {
    if ($_.FullyQualifiedErrorId -match 'DNS_ERROR_RCODE_NAME_ERROR|DNS_INFO_NO_RECORDS') { $answers = @() } else { throw }
}
$rows = foreach ($a in $answers) {
    $value = if ($a.IPAddress) { $a.IPAddress }
        elseif ($a.NameExchange) { "$($a.Preference) $($a.NameExchange)" }
        elseif ($a.Strings) { $a.Strings -join ' ' }
        elseif ($a.NameTarget) { "$($a.Priority) $($a.Weight) $($a.Port) $($a.NameTarget)" }
        elseif ($a.PrimaryServer) { "$($a.PrimaryServer) $($a.SerialNumber)" }
        else { [string]$a.NameHost }
    [pscustomobject]@{ name = [string]$a.Name; record_type = [string]$a.Type; ttl_secs = $a.TTL; value = ([string]$value).Trim() }
}
ConvertTo-Json -InputObject @($rows | Where-Object { $_ }) -Compress
"#;
    let host = validate_host(&host)?;
    let server = match server.filter(|s| !s.trim().is_empty()) {
        Some(server) => validate_host(&server)?,
        None => String::new(),
    };
    let kind = serde_json::to_value(record_type)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "A".to_string());
    let script = script(SCRIPT, &host)
        .replace("__TYPE__", &kind)
        .replace("__SERVER__", &escape_powershell_single_quoted(&server));
    run_powershell_json(&script, Duration::from_secs(30), "la résolution DNS").await
}

#[derive(Debug, Clone, Serialize)]
pub struct PortTest {
    pub address: String,
    pub port: u16,
    pub open: bool,
    /// `open`, `refused`, `timeout` ou `unreachable`.
    pub status: &'static str,
    pub latency_ms: Option<u32>,
}

/// Teste un port TCP depuis le processus, sur chaque adresse résolue.
#[tauri::command]
pub async fn net_test_port(host: String, port: u16) -> Result<Vec<PortTest>, String> {
    let host = validate_host(&host)?;
    if port == 0 {
        return Err("Port invalide.".to_string());
    }
    tokio::task::spawn_blocking(move || {
        let addresses: Vec<_> = (host.as_str(), port)
            .to_socket_addrs()
            .map_err(|_| "Nom d'hôte introuvable.".to_string())?
            .take(4)
            .collect();
        Ok(addresses
            .into_iter()
            .map(|address| {
                let started = Instant::now();
                let result = TcpStream::connect_timeout(&address, Duration::from_secs(3));
                let status = match &result {
                    Ok(_) => "open",
                    Err(e) => match e.kind() {
                        std::io::ErrorKind::ConnectionRefused => "refused",
                        std::io::ErrorKind::TimedOut => "timeout",
                        _ => "unreachable",
                    },
                };
                PortTest {
                    address: address.ip().to_string(),
                    port,
                    open: result.is_ok(),
                    status,
                    latency_ms: result.is_ok().then(|| started.elapsed().as_millis() as u32),
                }
            })
            .collect())
    })
    .await
    .map_err(|e| format!("Test de port interrompu : {}", e))?
}

/// Active un mode de gestion de l'alimentation existant.
#[tauri::command]
pub async fn set_power_plan(
    manager: tauri::State<'_, crate::operations::OperationManager>,
    plan_id: String,
) -> Result<(), String> {
    let valid = plan_id.len() == 36
        && plan_id.chars().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        });
    if !valid {
        return Err("Identifiant de mode d'alimentation invalide.".to_string());
    }
    let _permit = manager.try_exclusive()?;
    let mut cmd = tokio::process::Command::new(crate::exec::system32("powercfg.exe"));
    cmd.args(["/setactive", &plan_id]);
    let output = crate::exec::run_command_with_timeout(
        &mut cmd,
        Duration::from_secs(20),
        "le changement de mode d'alimentation",
    )
    .await?;
    if output.status.success() {
        Ok(())
    } else {
        Err(
            "Windows a refusé ce mode d'alimentation, probablement imposé par une stratégie."
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_strictly_validated() {
        for ok in [
            "example.com",
            "srv-01",
            "192.168.1.1",
            "::1",
            "fe80::1",
            "école.fr",
            "_ldap.lan",
        ] {
            assert!(validate_host(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            " ",
            "a b",
            "a;calc",
            "$(calc)",
            "-n",
            "x'y",
            "a\u{2019}b",
            "a\"b",
            "a`b",
            "..",
        ] {
            assert!(validate_host(bad).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn port_test_reports_open_and_closed_ports() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let open = net_test_port("127.0.0.1".into(), port).await.expect("test");
        assert!(open[0].open);
        drop(listener);
        let closed = net_test_port("127.0.0.1".into(), port).await.expect("test");
        assert!(!closed[0].open);
        assert!(closed[0].latency_ms.is_none());
    }
}
