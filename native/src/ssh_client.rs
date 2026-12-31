// Motor SSH real integrado en Rust (russh + ring + rsa, sin OpenSSL) para MikroTik y Ubiquiti.
// Incluye verificación TOFU de huellas (known_hosts.json), validación estricta anti-inyección,
// parsers tolerantes para RouterOS v6/v7 y airOS/UniFi, y ejecución asíncrona en hilo de fondo.

use std::collections::HashMap;
use std::fs;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use russh::keys::{Algorithm, HashAlg, PublicKey};
use russh::{client, kex, ChannelMsg, Disconnect, Preferred};
use tokio::sync::Semaphore;
use tokio::time::timeout;

use crate::backend::now_ms;
use crate::models::{
    DeviceType, ExternalCheckStatus, HostKeyMismatch, KnownHostEntry, SshCredentials,
    SshExecResult, SshInterfacesResult, SshMetricsResult, SshReply, SshTask, SshTestResult,
};

const SSH_CONNECT_TIMEOUT: Duration = Duration::from_secs(7);
const SSH_AUTH_TIMEOUT: Duration = Duration::from_secs(6);
const SSH_CMD_TIMEOUT: Duration = Duration::from_secs(12);
const MAX_CONCURRENT_SSH: usize = 4;
const MAX_OUTPUT_BYTES: usize = 128 * 1024;

// -----------------------------------------------------------------------------
// Almacén TOFU de huellas SSH (known_hosts.json junto a state.json)
// -----------------------------------------------------------------------------

pub fn known_hosts_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("LagPing").join("known_hosts.json");
        }
    }
    PathBuf::from("lagping_known_hosts.json")
}

#[derive(Debug, Default)]
pub struct KnownHostsStore {
    entries: HashMap<String, KnownHostEntry>,
    path: Option<PathBuf>,
    last_matched_save_ms: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HostKeyCheck {
    TrustedNew,
    Matched,
    Mismatch(String), // previous fingerprint
}

impl KnownHostsStore {
    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self {
            entries: HashMap::new(),
            path: None,
            last_matched_save_ms: 0,
        }
    }

    pub fn load_default() -> Self {
        let path = known_hosts_path();
        let entries = match fs::read_to_string(&path) {
            Ok(raw) => match serde_json::from_str::<HashMap<String, KnownHostEntry>>(&raw) {
                Ok(map) => map,
                Err(_) => {
                    let backup = path.with_file_name(format!(
                        "{}.corrupt",
                        path.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("known_hosts.json")
                    ));
                    let _ = fs::copy(&path, &backup);
                    HashMap::new()
                }
            },
            Err(_) => HashMap::new(),
        };
        Self {
            entries,
            path: Some(path),
            last_matched_save_ms: 0,
        }
    }

    fn key_for(host: &str, port: u16) -> String {
        let clean = host.trim().to_ascii_lowercase();
        if clean.contains(':') && !clean.starts_with('[') {
            format!("[{}]:{}", clean, port)
        } else {
            format!("{}:{}", clean, port)
        }
    }

    pub fn verify_or_pin(&mut self, host: &str, port: u16, algorithm: &str, fingerprint: &str) -> HostKeyCheck {
        let key = Self::key_for(host, port);
        let ts = now_ms();
        if let Some(existing) = self.entries.get_mut(&key) {
            if existing.fingerprint == fingerprint && existing.algorithm == algorithm {
                existing.last_seen_ts = ts;
                if ts.saturating_sub(self.last_matched_save_ms) >= 60_000 {
                    self.last_matched_save_ms = ts;
                    self.save_quiet();
                }
                HostKeyCheck::Matched
            } else {
                HostKeyCheck::Mismatch(format!("{} ({})", existing.fingerprint, existing.algorithm))
            }
        } else {
            self.entries.insert(
                key,
                KnownHostEntry {
                    algorithm: algorithm.to_string(),
                    fingerprint: fingerprint.to_string(),
                    first_seen_ts: ts,
                    last_seen_ts: ts,
                },
            );
            self.last_matched_save_ms = ts;
            self.save_quiet();
            HostKeyCheck::TrustedNew
        }
    }

    pub fn trust_new(&mut self, host: &str, port: u16, algorithm: &str, fingerprint: &str) {
        let key = Self::key_for(host, port);
        let ts = now_ms();
        self.entries.insert(
            key,
            KnownHostEntry {
                algorithm: algorithm.to_string(),
                fingerprint: fingerprint.to_string(),
                first_seen_ts: ts,
                last_seen_ts: ts,
            },
        );
        self.last_matched_save_ms = ts;
        self.save_quiet();
    }

    fn save_quiet(&self) {
        let Some(ref path) = self.path else {
            return;
        };
        if let Ok(json) = serde_json::to_string_pretty(&self.entries) {
            let _ = crate::backend::atomic_write_text(path, &json);
        }
    }
}

// -----------------------------------------------------------------------------
// Validación estricta de argumentos (evita inyección de comandos en SSH)
// -----------------------------------------------------------------------------

pub fn validate_ping_target(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Destino externo vacío.".to_string());
    }
    if trimmed.len() > 253 {
        return Err("Destino externo demasiado largo.".to_string());
    }
    if trimmed.parse::<IpAddr>().is_ok() {
        return Ok(trimmed.to_string());
    }
    if trimmed.starts_with('-') || trimmed.starts_with('.') || trimmed.ends_with('.') {
        return Err("Destino externo inválido.".to_string());
    }
    for label in trimmed.split('.') {
        if label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-') {
            return Err("Nombre de dominio inválido.".to_string());
        }
        if !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err("Destino contiene caracteres no permitidos.".to_string());
        }
    }
    Ok(trimmed.to_string())
}

pub fn validate_interface_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
        return Ok("default".to_string());
    }
    if trimmed.len() > 64 {
        return Err("Nombre de interfaz demasiado largo.".to_string());
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | '+'))
    {
        return Err("Interfaz contiene caracteres no permitidos.".to_string());
    }
    Ok(trimmed.to_string())
}

// -----------------------------------------------------------------------------
// Constructores de comandos por fabricante
// -----------------------------------------------------------------------------

pub fn build_mikrotik_ping_cmd(target: &str, outbound_interface: &str) -> Result<String, String> {
    let safe_target = validate_ping_target(target)?;
    let safe_iface = validate_interface_name(outbound_interface)?;
    if safe_iface == "default" {
        Ok(format!("/ping address={} count=3", safe_target))
    } else {
        Ok(format!(
            "/ping address={} interface={} count=3",
            safe_target, safe_iface
        ))
    }
}

pub fn build_ubnt_ping_cmd(target: &str, with_timeout_flag: bool) -> Result<String, String> {
    let safe_target = validate_ping_target(target)?;
    if with_timeout_flag {
        Ok(format!("ping -c 3 -W 2 {}", safe_target))
    } else {
        Ok(format!("ping -c 3 {}", safe_target))
    }
}

// -----------------------------------------------------------------------------
// Parsers tolerantes: MikroTik (RouterOS v6 y v7)
// -----------------------------------------------------------------------------

/// Convierte duraciones RouterOS (`31ms`, `31ms250us`, `400us`, `1s200ms`) a milisegundos.
pub fn parse_mikrotik_duration_ms(raw: &str) -> Option<f64> {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    let mut total_ms = 0.0;
    let mut matched = false;
    let mut num_buf = String::new();
    let mut unit_buf = String::new();

    let flush = |num: &mut String, unit: &mut String, total: &mut f64, ok: &mut bool| -> bool {
        if num.is_empty() {
            return true;
        }
        let Ok(val) = num.parse::<f64>() else {
            return false;
        };
        let factor = match unit.as_str() {
            "s" => 1000.0,
            "ms" | "" => 1.0,
            "us" => 0.001,
            _ => return false,
        };
        *total += val * factor;
        *ok = true;
        num.clear();
        unit.clear();
        true
    };

    for ch in s.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            if !unit_buf.is_empty() && !flush(&mut num_buf, &mut unit_buf, &mut total_ms, &mut matched) {
                return None;
            }
            num_buf.push(ch);
        } else if ch.is_ascii_alphabetic() {
            unit_buf.push(ch);
        } else {
            break;
        }
    }
    if !flush(&mut num_buf, &mut unit_buf, &mut total_ms, &mut matched) {
        return None;
    }
    if matched {
        Some((total_ms * 10.0).round() / 10.0)
    } else {
        None
    }
}

/// Extrae `(avg_ms, loss_pct)` de `/ping` de RouterOS v6 y v7.
pub fn parse_mikrotik_ping(output: &str) -> (Option<f64>, Option<f64>) {
    let mut loss_pct: Option<f64> = None;
    let mut avg_ms: Option<f64> = None;
    let mut sent: Option<f64> = None;
    let mut received: Option<f64> = None;
    let mut samples: Vec<f64> = Vec::new();

    let mut timeout_lines: usize = 0;

    for line in output.lines() {
        let lower = line.to_ascii_lowercase();
        let trimmed = lower.trim();
        if trimmed == "timeout"
            || trimmed.ends_with(" timeout")
            || trimmed.contains("status=timeout")
            || trimmed.contains("request timed out")
        {
            timeout_lines += 1;
        }
        if lower.contains("packet-loss=") || lower.contains("avg-rtt=") {
            for token in lower.split_whitespace() {
                if let Some(v) = token.strip_prefix("packet-loss=") {
                    if let Ok(p) = v.trim_end_matches('%').parse::<f64>() {
                        loss_pct = Some(p.clamp(0.0, 100.0));
                    }
                } else if let Some(v) = token.strip_prefix("avg-rtt=") {
                    if let Some(ms) = parse_mikrotik_duration_ms(v) {
                        avg_ms = Some(ms);
                    }
                } else if let Some(v) = token.strip_prefix("sent=") {
                    sent = v.parse::<f64>().ok();
                } else if let Some(v) = token.strip_prefix("received=") {
                    received = v.parse::<f64>().ok();
                }
            }
        }
        // Fallback por línea si RouterOS no imprimió la línea resumen
        if let Some(idx) = lower.find("time=") {
            let rest = &lower[idx + 5..];
            let tok = rest.split_whitespace().next().unwrap_or("");
            if let Some(ms) = parse_mikrotik_duration_ms(tok) {
                samples.push(ms);
            }
        }
        // Columnas numéricas típicas de RouterOS v7 (ej. "0  1.1.1.1  56  57  31ms250us")
        for token in lower.split_whitespace() {
            if token.ends_with("ms") || token.contains("ms") && token.ends_with("us") {
                if !token.contains('=') {
                    if let Some(ms) = parse_mikrotik_duration_ms(token) {
                        samples.push(ms);
                    }
                }
            }
        }
    }

    if loss_pct.is_none() {
        if let (Some(s), Some(r)) = (sent, received) {
            if s > 0.0 {
                loss_pct = Some((((s - r) / s) * 100.0).clamp(0.0, 100.0));
            }
        }
    }
    if avg_ms.is_none() && !samples.is_empty() {
        let mean = samples.iter().sum::<f64>() / (samples.len() as f64);
        avg_ms = Some((mean * 10.0).round() / 10.0);
        if loss_pct.is_none() {
            let total = samples.len() + timeout_lines;
            loss_pct = Some(((timeout_lines as f64 / total as f64) * 100.0).round().clamp(0.0, 100.0));
        }
    }
    if avg_ms.is_none() && loss_pct.is_none() && timeout_lines > 0 {
        loss_pct = Some(100.0);
    }

    (avg_ms, loss_pct)
}

/// Extrae nombres de interfaz reales desde `/interface print terse without-paging`.
pub fn parse_mikrotik_interfaces(output: &str) -> Vec<String> {
    let mut ifaces: Vec<String> = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Omitir interfaces deshabilitadas marcadas con bandera X
        if let Some(name_idx) = trimmed.find("name=") {
            let after = &trimmed[name_idx + 5..];
            let name = if let Some(stripped) = after.strip_prefix('"') {
                stripped.split('"').next().unwrap_or("")
            } else {
                after.split_whitespace().next().unwrap_or("")
            };
            let clean = name.trim();
            if !clean.is_empty()
                && !clean.eq_ignore_ascii_case("lo")
                && validate_interface_name(clean).is_ok()
                && !ifaces.iter().any(|x| x == clean)
            {
                ifaces.push(clean.to_string());
            }
        }
    }
    ifaces
}

/// Extrae `(cpu_pct, uptime, firmware, model)` desde `/system resource print`.
pub fn parse_mikrotik_resource(
    output: &str,
) -> (Option<i32>, Option<String>, Option<String>, Option<String>) {
    let mut cpu: Option<i32> = None;
    let mut uptime: Option<String> = None;
    let mut firmware: Option<String> = None;
    let mut model: Option<String> = None;

    for line in output.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        match key.as_str() {
            "cpu-load" => {
                if let Ok(n) = val.trim_end_matches('%').trim().parse::<i32>() {
                    cpu = Some(n.clamp(0, 100));
                }
            }
            "uptime" => uptime = Some(val.to_string()),
            "version" => firmware = Some(format!("RouterOS {}", val)),
            "board-name" => model = Some(val.to_string()),
            _ => {}
        }
    }
    (cpu, uptime, firmware, model)
}

// -----------------------------------------------------------------------------
// Parsers tolerantes: Ubiquiti (airOS / UniFi)
// -----------------------------------------------------------------------------

/// Extrae `(avg_ms, loss_pct)` de `ping` en BusyBox / Linux.
pub fn parse_ubnt_ping(output: &str) -> (Option<f64>, Option<f64>) {
    let mut loss_pct: Option<f64> = None;
    let mut avg_ms: Option<f64> = None;
    let mut samples: Vec<f64> = Vec::new();

    for line in output.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("packet loss") {
            for token in lower.split_whitespace() {
                if let Some(p_str) = token.strip_suffix('%') {
                    if let Ok(p) = p_str.trim_matches(',').parse::<f64>() {
                        loss_pct = Some(p.clamp(0.0, 100.0));
                        break;
                    }
                }
            }
        }
        if lower.contains("round-trip") || lower.contains("rtt min/avg/max") {
            if let Some((_, rhs)) = lower.split_once('=') {
                let parts: Vec<&str> = rhs.trim().split('/').collect();
                if parts.len() >= 2 {
                    let avg_tok = parts[1].split_whitespace().next().unwrap_or("");
                    if let Ok(v) = avg_tok.parse::<f64>() {
                        avg_ms = Some((v * 10.0).round() / 10.0);
                    }
                }
            }
        }
        if let Some(idx) = lower.find("time=") {
            let rest = &lower[idx + 5..];
            let num = rest
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches("ms");
            if let Ok(v) = num.parse::<f64>() {
                samples.push(v);
            }
        }
    }

    if avg_ms.is_none() && !samples.is_empty() {
        let mean = samples.iter().sum::<f64>() / (samples.len() as f64);
        avg_ms = Some((mean * 10.0).round() / 10.0);
        if loss_pct.is_none() {
            loss_pct = Some(0.0);
        }
    }

    (avg_ms, loss_pct)
}

/// Convierte los segundos de `/proc/uptime` en formato legible (`19d 4h 12m`).
pub fn parse_ubnt_uptime(output: &str) -> Option<String> {
    let first = output.split_whitespace().next()?;
    let secs = first.parse::<f64>().ok()? as u64;
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    if days > 0 {
        Some(format!("{}d {}h {}m", days, hours, mins))
    } else if hours > 0 {
        Some(format!("{}h {}m", hours, mins))
    } else {
        Some(format!("{}m", mins))
    }
}

/// Calcula uso de CPU desde dos líneas `cpu ...` de `/proc/stat`.
pub fn parse_ubnt_cpu_from_stat(line1: &str, line2: &str) -> Option<i32> {
    fn parse_fields(l: &str) -> Option<(u64, u64)> {
        let mut it = l.split_whitespace();
        if it.next()? != "cpu" {
            return None;
        }
        let vals: Vec<u64> = it.filter_map(|t| t.parse::<u64>().ok()).collect();
        if vals.len() < 4 {
            return None;
        }
        let idle = vals[3] + vals.get(4).copied().unwrap_or(0);
        let total: u64 = vals.iter().sum();
        Some((idle, total))
    }
    let (idle1, total1) = parse_fields(line1)?;
    let (idle2, total2) = parse_fields(line2)?;
    let dt = total2.saturating_sub(total1);
    if dt == 0 {
        return None;
    }
    let di = idle2.saturating_sub(idle1);
    let busy = dt.saturating_sub(di);
    let pct = ((busy as f64 / dt as f64) * 100.0).round() as i32;
    Some(pct.clamp(0, 100))
}

/// Respaldo para CPU usando `top -bn1` en BusyBox.
pub fn parse_ubnt_cpu_from_top(output: &str) -> Option<i32> {
    for line in output.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("cpu:") || lower.contains("%idle") || lower.contains("idle") {
            let tokens: Vec<&str> = lower.split_whitespace().collect();
            for (i, tok) in tokens.iter().enumerate() {
                if *tok == "idle" && i > 0 {
                    if let Ok(idle) = tokens[i - 1].trim_end_matches('%').parse::<f64>() {
                        return Some((100.0 - idle).round().clamp(0.0, 100.0) as i32);
                    }
                }
                if let Some(rest) = tok.strip_suffix("%idle") {
                    if let Ok(idle) = rest.parse::<f64>() {
                        return Some((100.0 - idle).round().clamp(0.0, 100.0) as i32);
                    }
                }
            }
        }
    }
    None
}

/// Extrae `(model, firmware, uptime_opt)` desde `mca-status`.
pub fn parse_ubnt_mca_status(output: &str) -> (Option<String>, Option<String>, Option<String>) {
    let mut model = None;
    let mut firmware = None;
    let mut uptime = None;
    for line in output.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        match key {
            "platform" | "board.name" => model = Some(val.to_string()),
            "firmwareVersion" | "firmware" => firmware = Some(val.to_string()),
            "uptime" => {
                if let Some(fmt) = parse_ubnt_uptime(val) {
                    uptime = Some(fmt);
                } else {
                    uptime = Some(val.to_string());
                }
            }
            _ => {}
        }
    }
    (model, firmware, uptime)
}

// -----------------------------------------------------------------------------
// Handler TOFU para russh
// -----------------------------------------------------------------------------

struct TofuHandler {
    host: String,
    port: u16,
    known_hosts: Arc<Mutex<KnownHostsStore>>,
    mismatch: Arc<Mutex<Option<HostKeyMismatch>>>,
}

impl client::Handler for TofuHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKey,
    ) -> Result<bool, Self::Error> {
        let algorithm = server_public_key.algorithm().to_string();
        let fingerprint = server_public_key.fingerprint(HashAlg::Sha256).to_string();
        let check = if let Ok(mut store) = self.known_hosts.lock() {
            store.verify_or_pin(&self.host, self.port, &algorithm, &fingerprint)
        } else {
            return Ok(false);
        };
        match check {
            HostKeyCheck::TrustedNew | HostKeyCheck::Matched => Ok(true),
            HostKeyCheck::Mismatch(previous) => {
                if let Ok(mut mm) = self.mismatch.lock() {
                    *mm = Some(HostKeyMismatch {
                        host: self.host.clone(),
                        port: self.port,
                        algorithm,
                        previous_fingerprint: previous,
                        new_fingerprint: fingerprint,
                    });
                }
                Ok(false)
            }
        }
    }
}

fn build_client_config(legacy_algos: bool) -> Arc<client::Config> {
    let mut preferred = Preferred::default();
    if legacy_algos {
        let kex_list = preferred.kex.to_mut();
        for alg in [kex::DH_G14_SHA1, kex::DH_G1_SHA1] {
            if !kex_list.contains(&alg) {
                kex_list.push(alg);
            }
        }
        let key_list = preferred.key.to_mut();
        let legacy_rsa = Algorithm::Rsa { hash: None };
        if !key_list.contains(&legacy_rsa) {
            key_list.push(legacy_rsa);
        }
    }
    Arc::new(client::Config {
        inactivity_timeout: Some(Duration::from_secs(15)),
        preferred,
        ..Default::default()
    })
}

enum SshConnError {
    HostKeyChanged(HostKeyMismatch),
    AuthFailed,
    Timeout,
    Other(String),
}

async fn connect_and_auth(
    host: &str,
    port: u16,
    creds: &SshCredentials,
    known_hosts: Arc<Mutex<KnownHostsStore>>,
) -> Result<client::Handle<TofuHandler>, SshConnError> {
    let mismatch = Arc::new(Mutex::new(None));
    let handler = TofuHandler {
        host: host.to_string(),
        port,
        known_hosts,
        mismatch: mismatch.clone(),
    };
    let config = build_client_config(creds.legacy_algos);
    let addr = (host, port);

    let connect_res = timeout(SSH_CONNECT_TIMEOUT, client::connect(config, addr, handler)).await;
    let mut session = match connect_res {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            if let Ok(mut mm) = mismatch.lock() {
                if let Some(m) = mm.take() {
                    return Err(SshConnError::HostKeyChanged(m));
                }
            }
            return Err(SshConnError::Other(e.to_string()));
        }
        Err(_) => return Err(SshConnError::Timeout),
    };

    let auth_res = timeout(
        SSH_AUTH_TIMEOUT,
        session.authenticate_password(&creds.username, creds.password.as_str()),
    )
    .await;
    match auth_res {
        Ok(Ok(res)) if res.success() => Ok(session),
        Ok(Ok(_)) => {
            let _ = session
                .disconnect(Disconnect::ByApplication, "", "")
                .await;
            Err(SshConnError::AuthFailed)
        }
        Ok(Err(e)) => Err(SshConnError::Other(e.to_string())),
        Err(_) => Err(SshConnError::Timeout),
    }
}

async fn exec_remote_detailed(
    session: &client::Handle<TofuHandler>,
    command: &str,
) -> Result<(String, Option<u32>), String> {
    let run = async {
        let mut channel = session
            .channel_open_session()
            .await
            .map_err(|e| friendly_ssh_message(&e.to_string(), false))?;
        channel
            .exec(true, command)
            .await
            .map_err(|e| friendly_ssh_message(&e.to_string(), false))?;

        let mut stdout_buf: Vec<u8> = Vec::new();
        let mut stderr_buf: Vec<u8> = Vec::new();
        let mut exit_code: Option<u32> = None;
        let mut truncated = false;

        while let Some(msg) = channel.wait().await {
            match msg {
                ChannelMsg::Data { data } => {
                    let rem = MAX_OUTPUT_BYTES.saturating_sub(stdout_buf.len() + stderr_buf.len());
                    if rem == 0 {
                        truncated = true;
                        let _ = channel.close().await;
                        break;
                    }
                    let take = rem.min(data.len());
                    stdout_buf.extend_from_slice(&data[..take]);
                    if take < data.len() {
                        truncated = true;
                        let _ = channel.close().await;
                        break;
                    }
                }
                ChannelMsg::ExtendedData { data, ext: 1 } => {
                    let rem = MAX_OUTPUT_BYTES.saturating_sub(stdout_buf.len() + stderr_buf.len());
                    if rem == 0 {
                        truncated = true;
                        let _ = channel.close().await;
                        break;
                    }
                    let take = rem.min(data.len());
                    stderr_buf.extend_from_slice(&data[..take]);
                    if take < data.len() {
                        truncated = true;
                        let _ = channel.close().await;
                        break;
                    }
                }
                ChannelMsg::ExitStatus { exit_status } => {
                    exit_code = Some(exit_status);
                }
                ChannelMsg::Eof | ChannelMsg::Close => break,
                _ => {}
            }
        }
        let mut combined = String::from_utf8_lossy(&stdout_buf).into_owned();
        if !stderr_buf.is_empty() {
            let err_txt = String::from_utf8_lossy(&stderr_buf);
            if !err_txt.trim().is_empty() {
                if !combined.is_empty() && !combined.ends_with('\n') {
                    combined.push('\n');
                }
                combined.push_str(err_txt.trim_end());
            }
        }
        if truncated {
            combined.push_str("\n[Salida truncada al alcanzar 128 KB]");
        }
        Ok::<(String, Option<u32>), String>((combined, exit_code))
    };

    match timeout(SSH_CMD_TIMEOUT, run).await {
        Ok(r) => r,
        Err(_) => Err("Tiempo de espera agotado al ejecutar el comando.".to_string()),
    }
}

async fn exec_remote(session: &client::Handle<TofuHandler>, command: &str) -> Result<String, String> {
    exec_remote_detailed(session, command).await.map(|(out, _)| out)
}

pub fn friendly_ssh_message(raw: &str, legacy_algos: bool) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Error desconocido al conectar por SSH.".to_string();
    }
    let lower = trimmed.to_ascii_lowercase();

    if lower.contains("wrong server signature")
        || lower.contains("wrongserversig")
        || lower.contains("invalid signature")
    {
        return if legacy_algos {
            "Firma SSH del equipo no verificada (posible clave RSA de 1024 bits o firmware muy antiguo). Regenera la clave SSH del equipo (Ed25519 / RSA 2048+) o actualiza su firmware."
                .to_string()
        } else {
            "Firma SSH del equipo no verificada (frecuente con claves RSA antiguas). Activa «Permitir algoritmos SSH antiguos» en la edición del equipo o regenera su clave SSH (Ed25519 / RSA 2048+)."
                .to_string()
        };
    }

    if lower.contains("no common")
        || lower.contains("no matching")
        || lower.contains("could not agree")
        || lower.contains("mismatch")
        || ((lower.contains("algorithm") || lower.contains("negotiation"))
            && (lower.contains("kex")
                || lower.contains("cipher")
                || lower.contains("mac")
                || lower.contains("host key")
                || lower.contains("signature")))
    {
        return if legacy_algos {
            "Sin algoritmos SSH en común ni en modo compatible. Actualiza el firmware del equipo o habilita Ed25519 / RSA-SHA2."
                .to_string()
        } else {
            "Sin algoritmos SSH en común con el equipo. Activa «Permitir algoritmos SSH antiguos» e inténtalo de nuevo."
                .to_string()
        };
    }

    if lower.contains("unknown key")
        || lower.contains("unsupported key")
        || lower.contains("unsupported algorithm")
        || lower.contains("unsupported signature")
    {
        return if legacy_algos {
            "Tipo de clave o firma SSH no compatible con este cliente. Regenera la clave SSH del equipo a Ed25519 o RSA 2048+."
                .to_string()
        } else {
            "Tipo de clave o firma SSH no compatible. Prueba activar «Permitir algoritmos SSH antiguos» o regenera la clave SSH del equipo."
                .to_string()
        };
    }

    if lower.contains("connection refused") || lower.contains("os error 10061") {
        return "Conexión rechazada en el puerto SSH. Verifica que el servicio SSH esté activo y que el puerto sea correcto."
            .to_string();
    }

    if lower.contains("timed out") || lower.contains("timeout") || lower.contains("os error 10060") {
        return "Tiempo de espera SSH agotado. Verifica que el equipo responda en la red y que el puerto SSH no esté bloqueado."
            .to_string();
    }

    if lower.contains("host unreachable")
        || lower.contains("network unreachable")
        || lower.contains("no route")
        || lower.contains("os error 10051")
        || lower.contains("os error 10065")
    {
        return "No hay ruta de red hacia el equipo o está inaccesible.".to_string();
    }

    if lower.contains("connection reset")
        || lower.contains("broken pipe")
        || lower.contains("unexpected eof")
        || lower.contains("eof")
        || lower.contains("disconnected")
        || lower.contains("os error 10054")
    {
        return "El equipo cerró la conexión SSH antes de completarla. Puede estar saturado, filtrando la IP o rechazando el saludo SSH."
            .to_string();
    }

    if lower.contains("authentication")
        || lower.contains("permission denied")
        || lower.contains("auth failed")
    {
        return "Usuario o contraseña SSH rechazados por el equipo.".to_string();
    }

    if lower.contains("failed to lookup")
        || lower.contains("no such host")
        || lower.contains("getaddrinfo")
        || lower.contains("dns")
    {
        return "No se pudo resolver la dirección o nombre del equipo.".to_string();
    }

    if lower.contains("invalid port") || lower.contains("invalid address") {
        return "Dirección IP o puerto SSH no válidos.".to_string();
    }

    if lower.contains("channel") || lower.contains("exec failed") {
        return "El equipo no permitió abrir una sesión de comandos SSH (verifica los permisos del usuario)."
            .to_string();
    }

    format!("Error SSH: {}", trimmed)
}

fn friendly_conn_error(err: &SshConnError, legacy_algos: bool) -> (ExternalCheckStatus, String) {
    match err {
        SshConnError::HostKeyChanged(_) => (
            ExternalCheckStatus::HostKeyChanged,
            "La huella SSH del equipo cambió.".to_string(),
        ),
        SshConnError::AuthFailed => (
            ExternalCheckStatus::AuthError,
            "Usuario o contraseña incorrectos.".to_string(),
        ),
        SshConnError::Timeout => (
            ExternalCheckStatus::SshTimeout,
            "Tiempo de espera SSH agotado.".to_string(),
        ),
        SshConnError::Other(msg) => {
            let lower = msg.to_ascii_lowercase();
            let status = if lower.contains("authentication")
                || lower.contains("permission denied")
                || lower.contains("auth failed")
            {
                ExternalCheckStatus::AuthError
            } else {
                ExternalCheckStatus::SshTimeout
            };
            (status, friendly_ssh_message(msg, legacy_algos))
        }
    }
}

async fn handle_poll_device(
    device_id: String,
    device_type: DeviceType,
    host: String,
    port: u16,
    creds: SshCredentials,
    internet_target: String,
    outbound_interface: String,
    run_external_ping: bool,
    ts: i64,
    known_hosts: Arc<Mutex<KnownHostsStore>>,
) -> SshMetricsResult {
    let session = match connect_and_auth(&host, port, &creds, known_hosts).await {
        Ok(s) => s,
        Err(err) => {
            let (status, detail) = friendly_conn_error(&err, creds.legacy_algos);
            let mm = match err {
                SshConnError::HostKeyChanged(m) => Some(m),
                _ => None,
            };
            return SshMetricsResult {
                device_id,
                internet_ms: None,
                external_packet_loss_pct: None,
                external_status: status,
                cpu_pct: None,
                uptime_text: None,
                model: None,
                firmware: None,
                error_detail: Some(detail),
                host_key_mismatch: mm,
                ts,
            };
        }
    };

    let mut internet_ms = None;
    let mut external_loss = None;
    let mut cpu_pct = None;
    let mut uptime_text = None;
    let mut model = None;
    let mut firmware = None;
    let mut error_detail = None;

    match device_type {
        DeviceType::Mikrotik => {
            if let Ok(out) = exec_remote(&session, "/system resource print").await {
                let (c, u, fw, m) = parse_mikrotik_resource(&out);
                cpu_pct = c;
                uptime_text = u;
                firmware = fw;
                model = m;
            }
            if run_external_ping {
                match build_mikrotik_ping_cmd(&internet_target, &outbound_interface) {
                    Ok(cmd) => match exec_remote(&session, &cmd).await {
                        Ok(out) => {
                            let (avg, loss) = parse_mikrotik_ping(&out);
                            internet_ms = avg;
                            external_loss = loss;
                        }
                        Err(e) => error_detail = Some(e),
                    },
                    Err(e) => error_detail = Some(e),
                }
            }
        }
        DeviceType::Ubnt => {
            if let Ok(out) = exec_remote(
                &session,
                "grep '^cpu ' /proc/stat; sleep 1; grep '^cpu ' /proc/stat; cat /proc/uptime",
            )
            .await
            {
                let cpu_lines: Vec<&str> = out
                    .lines()
                    .filter(|l| l.starts_with("cpu "))
                    .collect();
                if cpu_lines.len() >= 2 {
                    cpu_pct = parse_ubnt_cpu_from_stat(cpu_lines[0], cpu_lines[1]);
                }
                if let Some(last) = out.lines().rev().find(|l| !l.trim().is_empty()) {
                    if !last.starts_with("cpu ") {
                        uptime_text = parse_ubnt_uptime(last);
                    }
                }
            }
            if cpu_pct.is_none() {
                if let Ok(top_out) = exec_remote(&session, "top -bn1 | head -n 5").await {
                    cpu_pct = parse_ubnt_cpu_from_top(&top_out);
                }
            }
            if let Ok(mca) = exec_remote(&session, "mca-status 2>/dev/null || true").await {
                let (m, fw, up) = parse_ubnt_mca_status(&mca);
                model = m;
                firmware = fw;
                if uptime_text.is_none() {
                    uptime_text = up;
                }
            }
            if run_external_ping {
                match build_ubnt_ping_cmd(&internet_target, true) {
                    Ok(cmd) => match exec_remote(&session, &cmd).await {
                        Ok(out) => {
                            let (mut avg, mut loss) = parse_ubnt_ping(&out);
                            if avg.is_none() && loss.is_none() {
                                if let Ok(fb_cmd) = build_ubnt_ping_cmd(&internet_target, false) {
                                    if let Ok(fb_out) = exec_remote(&session, &fb_cmd).await {
                                        let (a2, l2) = parse_ubnt_ping(&fb_out);
                                        avg = a2;
                                        loss = l2;
                                    }
                                }
                            }
                            internet_ms = avg;
                            external_loss = loss;
                        }
                        Err(e) => error_detail = Some(e),
                    },
                    Err(e) => error_detail = Some(e),
                }
            }
        }
        _ => {}
    }

    let _ = session
        .disconnect(Disconnect::ByApplication, "", "")
        .await;

    let external_status = if !run_external_ping {
        ExternalCheckStatus::Disabled
    } else if internet_ms.is_some() && external_loss.unwrap_or(0.0) < 100.0 {
        ExternalCheckStatus::Ok
    } else if external_loss == Some(100.0) || (internet_ms.is_none() && error_detail.is_none()) {
        ExternalCheckStatus::Failed
    } else {
        ExternalCheckStatus::SshTimeout
    };

    SshMetricsResult {
        device_id,
        internet_ms,
        external_packet_loss_pct: external_loss,
        external_status,
        cpu_pct,
        uptime_text,
        model,
        firmware,
        error_detail,
        host_key_mismatch: None,
        ts,
    }
}

async fn handle_test_connection(
    request_id: u64,
    device_id: Option<String>,
    device_type: DeviceType,
    host: String,
    port: u16,
    creds: SshCredentials,
    known_hosts: Arc<Mutex<KnownHostsStore>>,
) -> SshTestResult {
    let session = match connect_and_auth(&host, port, &creds, known_hosts).await {
        Ok(s) => s,
        Err(err) => {
            let (_, msg) = friendly_conn_error(&err, creds.legacy_algos);
            let mm = match err {
                SshConnError::HostKeyChanged(m) => Some(m),
                _ => None,
            };
            return SshTestResult {
                request_id,
                device_id,
                ok: false,
                message: msg,
                model: None,
                firmware: None,
                interfaces: Vec::new(),
                host_key_mismatch: mm,
            };
        }
    };

    let mut model = None;
    let mut firmware = None;
    let mut interfaces = Vec::new();

    match device_type {
        DeviceType::Mikrotik => {
            if let Ok(res) = exec_remote(&session, "/system resource print").await {
                let (_, _, fw, m) = parse_mikrotik_resource(&res);
                firmware = fw;
                model = m;
            }
            if let Ok(ifs) = exec_remote(&session, "/interface print terse without-paging").await {
                interfaces = parse_mikrotik_interfaces(&ifs);
            }
        }
        DeviceType::Ubnt => {
            if let Ok(mca) = exec_remote(&session, "mca-status 2>/dev/null || cat /etc/version 2>/dev/null || uname -a").await {
                let (m, fw, _) = parse_ubnt_mca_status(&mca);
                model = m;
                firmware = fw;
            }
        }
        _ => {}
    }

    let _ = session
        .disconnect(Disconnect::ByApplication, "", "")
        .await;

    let label = match (&model, &firmware) {
        (Some(m), Some(f)) => format!("Conexión correcta · {} ({})", m, f),
        (Some(m), None) => format!("Conexión correcta · {}", m),
        (None, Some(f)) => format!("Conexión correcta · {}", f),
        _ => "Conexión SSH correcta.".to_string(),
    };

    SshTestResult {
        request_id,
        device_id,
        ok: true,
        message: label,
        model,
        firmware,
        interfaces,
        host_key_mismatch: None,
    }
}

async fn handle_detect_interfaces(
    request_id: u64,
    device_id: String,
    host: String,
    port: u16,
    creds: SshCredentials,
    known_hosts: Arc<Mutex<KnownHostsStore>>,
) -> SshInterfacesResult {
    let session = match connect_and_auth(&host, port, &creds, known_hosts).await {
        Ok(s) => s,
        Err(err) => {
            let (_, msg) = friendly_conn_error(&err, creds.legacy_algos);
            let mm = match err {
                SshConnError::HostKeyChanged(m) => Some(m),
                _ => None,
            };
            return SshInterfacesResult {
                request_id,
                device_id,
                interfaces: Vec::new(),
                error: Some(msg),
                host_key_mismatch: mm,
            };
        }
    };
    let out = exec_remote(&session, "/interface print terse without-paging").await;
    let _ = session
        .disconnect(Disconnect::ByApplication, "", "")
        .await;
    match out {
        Ok(raw) => {
            let interfaces = parse_mikrotik_interfaces(&raw);
            let error = if interfaces.is_empty() {
                Some("No se detectaron interfaces.".to_string())
            } else {
                None
            };
            SshInterfacesResult {
                request_id,
                device_id,
                interfaces,
                error,
                host_key_mismatch: None,
            }
        }
        Err(e) => SshInterfacesResult {
            request_id,
            device_id,
            interfaces: Vec::new(),
            error: Some(e),
            host_key_mismatch: None,
        },
    }
}

async fn handle_exec_command(
    request_id: u64,
    device_id: String,
    host: String,
    port: u16,
    creds: SshCredentials,
    command: String,
    known_hosts: Arc<Mutex<KnownHostsStore>>,
) -> SshExecResult {
    let session = match connect_and_auth(&host, port, &creds, known_hosts).await {
        Ok(s) => s,
        Err(err) => {
            let (_, msg) = friendly_conn_error(&err, creds.legacy_algos);
            let mm = match err {
                SshConnError::HostKeyChanged(m) => Some(m),
                _ => None,
            };
            return SshExecResult {
                request_id,
                device_id,
                command,
                ok: false,
                output: msg,
                host_key_mismatch: mm,
            };
        }
    };
    let res = exec_remote_detailed(&session, &command).await;
    let _ = session
        .disconnect(Disconnect::ByApplication, "", "")
        .await;
    match res {
        Ok((out, exit_code)) => SshExecResult {
            request_id,
            device_id,
            command,
            ok: exit_code.map(|c| c == 0).unwrap_or(true),
            output: out.trim_end().to_string(),
            host_key_mismatch: None,
        },
        Err(err) => SshExecResult {
            request_id,
            device_id,
            command,
            ok: false,
            output: err,
            host_key_mismatch: None,
        },
    }
}

// -----------------------------------------------------------------------------
// Trabajador en hilo dedicado (no bloquea la interfaz Slint)
// -----------------------------------------------------------------------------

pub struct SshWorker {
    tx: mpsc::Sender<SshTask>,
    rx: mpsc::Receiver<SshReply>,
}

impl SshWorker {
    #[allow(dead_code)]
    pub fn spawn() -> Self {
        Self::spawn_with_notify(None)
    }

    pub fn spawn_with_notify(notify: Option<Arc<dyn Fn() + Send + Sync>>) -> Self {
        let (task_tx, task_rx) = mpsc::channel::<SshTask>();
        let (reply_tx, reply_rx) = mpsc::channel::<SshReply>();
        let known_hosts = Arc::new(Mutex::new(KnownHostsStore::load_default()));

        let _ = thread::Builder::new()
            .name("lagping-ssh".to_string())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                else {
                    return;
                };
                // Semáforos separados para que el polling masivo no bloquee pruebas ni terminal
                let bg_sem = Arc::new(Semaphore::new(MAX_CONCURRENT_SSH.max(2)));
                let ui_sem = Arc::new(Semaphore::new(3));

                while let Ok(task) = task_rx.recv() {
                    let kh = known_hosts.clone();
                    let rtx = reply_tx.clone();
                    let notify_c = notify.clone();

                    match task {
                        SshTask::TrustHostKey {
                            host,
                            port,
                            algorithm,
                            fingerprint,
                        } => {
                            if let Ok(mut store) = kh.lock() {
                                store.trust_new(&host, port, &algorithm, &fingerprint);
                            }
                        }
                        SshTask::PollDevice {
                            device_id,
                            device_type,
                            host,
                            port,
                            creds,
                            internet_target,
                            outbound_interface,
                            run_external_ping,
                            ts,
                        } => {
                            let sem_c = bg_sem.clone();
                            rt.spawn(async move {
                                let Ok(_permit) = sem_c.acquire().await else {
                                    return;
                                };
                                let res = handle_poll_device(
                                    device_id,
                                    device_type,
                                    host,
                                    port,
                                    creds,
                                    internet_target,
                                    outbound_interface,
                                    run_external_ping,
                                    ts,
                                    kh,
                                )
                                .await;
                                let _ = rtx.send(SshReply::Metrics(res));
                                if let Some(n) = notify_c {
                                    n();
                                }
                            });
                        }
                        SshTask::TestConnection {
                            request_id,
                            device_id,
                            device_type,
                            host,
                            port,
                            creds,
                        } => {
                            let sem_c = ui_sem.clone();
                            rt.spawn(async move {
                                let Ok(_permit) = sem_c.acquire().await else {
                                    return;
                                };
                                let res = handle_test_connection(
                                    request_id,
                                    device_id,
                                    device_type,
                                    host,
                                    port,
                                    creds,
                                    kh,
                                )
                                .await;
                                let _ = rtx.send(SshReply::Test(res));
                                if let Some(n) = notify_c {
                                    n();
                                }
                            });
                        }
                        SshTask::DetectInterfaces {
                            request_id,
                            device_id,
                            host,
                            port,
                            creds,
                        } => {
                            let sem_c = ui_sem.clone();
                            rt.spawn(async move {
                                let Ok(_permit) = sem_c.acquire().await else {
                                    return;
                                };
                                let res = handle_detect_interfaces(
                                    request_id, device_id, host, port, creds, kh,
                                )
                                .await;
                                let _ = rtx.send(SshReply::Interfaces(res));
                                if let Some(n) = notify_c {
                                    n();
                                }
                            });
                        }
                        SshTask::ExecCommand {
                            request_id,
                            device_id,
                            host,
                            port,
                            creds,
                            command,
                        } => {
                            let sem_c = ui_sem.clone();
                            rt.spawn(async move {
                                let Ok(_permit) = sem_c.acquire().await else {
                                    return;
                                };
                                let res = handle_exec_command(
                                    request_id, device_id, host, port, creds, command, kh,
                                )
                                .await;
                                let _ = rtx.send(SshReply::Exec(res));
                                if let Some(n) = notify_c {
                                    n();
                                }
                            });
                        }
                    }
                }
            });

        Self {
            tx: task_tx,
            rx: reply_rx,
        }
    }

    pub fn submit(&self, task: SshTask) -> bool {
        self.tx.send(task).is_ok()
    }

    pub fn drain_replies(&self) -> Vec<SshReply> {
        let mut out = Vec::new();
        while let Ok(r) = self.rx.try_recv() {
            out.push(r);
        }
        out
    }
}

// -----------------------------------------------------------------------------
// Pruebas unitarias (validación anti-inyección, TOFU y parsers)
// -----------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validator_blocks_injection_and_accepts_safe_targets() {
        assert_eq!(validate_ping_target("1.1.1.1").unwrap(), "1.1.1.1");
        assert_eq!(validate_ping_target("one.one.one.one").unwrap(), "one.one.one.one");
        assert!(validate_ping_target("1.1.1.1; rm -rf /").is_err());
        assert!(validate_ping_target("8.8.8.8 && id").is_err());
        assert!(validate_ping_target("$(whoami)").is_err());
        assert!(validate_ping_target("-c 99").is_err());

        assert_eq!(validate_interface_name("WAN1").unwrap(), "WAN1");
        assert_eq!(validate_interface_name("ether1-WAN").unwrap(), "ether1-WAN");
        assert_eq!(validate_interface_name("pppoe-out1").unwrap(), "pppoe-out1");
        assert!(validate_interface_name("WAN1; reboot").is_err());
        assert!(validate_interface_name("WAN1 name=x").is_err());
    }

    #[test]
    fn tofu_store_pins_matches_detects_mismatch_and_updates() {
        let mut store = KnownHostsStore::in_memory();
        assert_eq!(
            store.verify_or_pin("10.30.1.1", 22, "ssh-ed25519", "SHA256:aaa"),
            HostKeyCheck::TrustedNew
        );
        assert_eq!(
            store.verify_or_pin("10.30.1.1", 22, "ssh-ed25519", "SHA256:aaa"),
            HostKeyCheck::Matched
        );
        assert_eq!(
            store.verify_or_pin("10.30.1.1", 22, "ssh-ed25519", "SHA256:bbb"),
            HostKeyCheck::Mismatch("SHA256:aaa (ssh-ed25519)".to_string())
        );
        // Cambio de algoritmo con la misma huella también debe detectarse
        assert_eq!(
            store.verify_or_pin("10.30.1.1", 22, "ssh-rsa", "SHA256:aaa"),
            HostKeyCheck::Mismatch("SHA256:aaa (ssh-ed25519)".to_string())
        );
        // Clave IPv6 entre corchetes
        assert_eq!(KnownHostsStore::key_for("::1", 22), "[::1]:22");
        store.trust_new("10.30.1.1", 22, "ssh-ed25519", "SHA256:bbb");
        assert_eq!(
            store.verify_or_pin("10.30.1.1", 22, "ssh-ed25519", "SHA256:bbb"),
            HostKeyCheck::Matched
        );
    }

    #[test]
    fn mikrotik_ping_cmd_and_v6_v7_parsers() {
        assert_eq!(
            build_mikrotik_ping_cmd("1.1.1.1", "default").unwrap(),
            "/ping address=1.1.1.1 count=3"
        );
        assert_eq!(
            build_mikrotik_ping_cmd("8.8.8.8", "WAN1").unwrap(),
            "/ping address=8.8.8.8 interface=WAN1 count=3"
        );

        let v6 = "  SEQ HOST  SIZE TTL TIME  STATUS\n    0 1.1.1.1 56 57 31ms\n    sent=3 received=3 packet-loss=0% min-rtt=30ms avg-rtt=31ms max-rtt=32ms";
        assert_eq!(parse_mikrotik_ping(v6), (Some(31.0), Some(0.0)));

        let v7 = "sent=3 received=2 packet-loss=33% min-rtt=28ms100us avg-rtt=29ms500us max-rtt=31ms";
        assert_eq!(parse_mikrotik_ping(v7), (Some(29.5), Some(33.0)));

        let partial = "0 1.1.1.1 56 57 20ms\n1 1.1.1.1 timeout";
        assert_eq!(parse_mikrotik_ping(partial), (Some(20.0), Some(50.0)));
    }

    #[test]
    fn mikrotik_interfaces_and_resource_parsers() {
        let ifs = "0 R name=ether1-WAN default-name=ether1 type=ether\n1 RS name=bridge type=bridge\n2 R name=\"WAN2 Fibra\" type=vlan";
        let list = parse_mikrotik_interfaces(ifs);
        assert_eq!(list, vec!["ether1-WAN", "bridge"]);

        let res = "uptime: 12d4h18m\nversion: 7.16.1 (stable)\ncpu-load: 14%\nboard-name: RB5009UG+S+IN";
        let (cpu, up, fw, model) = parse_mikrotik_resource(res);
        assert_eq!(cpu, Some(14));
        assert_eq!(up.as_deref(), Some("12d4h18m"));
        assert_eq!(fw.as_deref(), Some("RouterOS 7.16.1 (stable)"));
        assert_eq!(model.as_deref(), Some("RB5009UG+S+IN"));
    }

    #[test]
    fn ubnt_ping_uptime_cpu_and_mca_parsers() {
        let ping_bb = "PING 1.1.1.1 (1.1.1.1): 56 data bytes\n64 bytes from 1.1.1.1: seq=0 ttl=57 time=24.3 ms\n--- 1.1.1.1 ping statistics ---\n3 packets transmitted, 3 packets received, 0% packet loss\nround-trip min/avg/max = 22.1/24.6/27.0 ms";
        assert_eq!(parse_ubnt_ping(ping_bb), (Some(24.6), Some(0.0)));

        assert_eq!(parse_ubnt_uptime("172800.5 300000.0"), Some("2d 0h 0m".to_string()));
        assert_eq!(
            parse_ubnt_cpu_from_stat("cpu  100 0 50 850 0 0 0 0", "cpu  120 0 60 920 0 0 0 0"),
            Some(30)
        );
        assert_eq!(parse_ubnt_cpu_from_top("CPU:  12% usr   8% sys   0% nic  80% idle"), Some(20));

        let mca = "platform=LiteBeam 5AC\nfirmwareVersion=WA.v8.7.11\nuptime=90061";
        let (m, fw, up) = parse_ubnt_mca_status(mca);
        assert_eq!(m.as_deref(), Some("LiteBeam 5AC"));
        assert_eq!(fw.as_deref(), Some("WA.v8.7.11"));
        assert_eq!(up.as_deref(), Some("1d 1h 1m"));
    }

    #[test]
    fn friendly_ssh_messages_translate_common_errors() {
        let sig_modern = friendly_ssh_message("Wrong server signature", false);
        assert!(sig_modern.contains("Permitir algoritmos SSH antiguos"));

        let sig_legacy = friendly_ssh_message("Wrong server signature", true);
        assert!(sig_legacy.contains("1024 bits"));

        let refused = friendly_ssh_message("connection refused (os error 10061)", false);
        assert!(refused.contains("puerto SSH"));

        let auth = friendly_ssh_message("Permission denied", false);
        assert!(auth.contains("rechazados"));

        let (st, msg) = friendly_conn_error(&SshConnError::Other("Authentication failed".into()), false);
        assert_eq!(st, ExternalCheckStatus::AuthError);
        assert!(msg.contains("rechazados"));

        let eof = friendly_ssh_message("unexpected EOF during handshake", false);
        assert!(eof.contains("cerró la conexión"));

        let kex = friendly_ssh_message("No common kex algorithm", false);
        assert!(kex.contains("algoritmos SSH en común"));
    }
}
