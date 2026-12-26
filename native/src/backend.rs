use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::models::{
    AccentPresetId, AppSettings, AppState, CardColumnsOption, CardSizeOption, CredentialMode,
    CredentialProfile, DashboardSummary, DashboardViewMode, DeviceFilter, DeviceFormInput,
    DeviceGroup, DeviceMetrics, DeviceStatus, DeviceType, EffectiveCredential, EventSeverity,
    FaultMode, LatencySample, NetworkDevice, NetworkEvent, ProbeMethod, ProbeResult, ProtocolType,
    ResolvedAccent, SidebarMode, TerminalLine, TerminalLineKind, TextSizeOption, ThemeMode,
    TopologyEdgeLayout, TopologyLayout, TopologyNodeLayout, WindowMaterial,
};

pub const APP_BRAND_NAME: &str = "LagPing";
pub const SCHEMA_VERSION: u32 = 2;
pub const INTERNET_TARGET_OPTIONS: &[&str] = &["1.1.1.1", "8.8.8.8", "9.9.9.9", "208.67.222.222"];
#[allow(dead_code)]
pub const POLL_INTERVAL_OPTIONS: &[u32] = &[2, 5, 10, 15, 30];
const MAX_HISTORY_SAMPLES: usize = 36;
const MAX_EVENTS: usize = 160;

// -----------------------------------------------------------------------------
// Almacén volátil en memoria de sesión para contraseñas SSH / API.
// Nunca se serializa ni escribe en disco.
// -----------------------------------------------------------------------------

#[derive(Default)]
pub struct SessionSecrets {
    profiles: HashMap<String, String>,
    devices: HashMap<String, String>,
}

impl SessionSecrets {
    pub fn set_profile_secret(&mut self, profile_id: &str, secret: Option<&str>) {
        if let Some(s) = secret {
            if !s.is_empty() {
                self.profiles.insert(profile_id.to_string(), s.to_string());
            }
        }
    }

    pub fn has_profile_secret(&self, profile_id: &str) -> bool {
        self.profiles.contains_key(profile_id)
    }

    pub fn remove_profile_secret(&mut self, profile_id: &str) {
        self.profiles.remove(profile_id);
    }

    pub fn set_device_secret(&mut self, device_id: &str, secret: Option<&str>) {
        if let Some(s) = secret {
            if !s.is_empty() {
                self.devices.insert(device_id.to_string(), s.to_string());
            }
        }
    }

    pub fn has_device_secret(&self, device_id: &str) -> bool {
        self.devices.contains_key(device_id)
    }

    pub fn remove_device_secret(&mut self, device_id: &str) {
        self.devices.remove(device_id);
    }
}

// -----------------------------------------------------------------------------
// Generador pseudoaleatorio liviano (sin crate externo `rand`)
// -----------------------------------------------------------------------------

pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        let s = if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed };
        Self { state: s }
    }

    pub fn next_f64(&mut self) -> f64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        (x as f64) / (u64::MAX as f64)
    }

    pub fn range(&mut self, min: f64, max: f64) -> f64 {
        min + self.next_f64() * (max - min)
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

pub fn format_ms(v: Option<f64>) -> String {
    match v {
        Some(ms) => {
            if ms < 10.0 {
                format!("{:.1} ms", ms)
            } else {
                format!("{:.0} ms", ms)
            }
        }
        None => "—".to_string(),
    }
}

pub fn format_clock_time(ts_ms: i64) -> String {
    let total_sec = (ts_ms / 1000).rem_euclid(86_400);
    let h = total_sec / 3600;
    let m = (total_sec % 3600) / 60;
    let s = total_sec % 60;
    format!("{:02}:{:02}:{:02}", h, m, s)
}

/// Fecha/hora compacta UTC (DD/MM HH:MM) sin dependencias externas de calendario.
pub fn format_date_time(ts_ms: i64) -> String {
    let days = (ts_ms / 1000).div_euclid(86_400);
    // Algoritmo civil_from_days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let total_sec = (ts_ms / 1000).rem_euclid(86_400);
    let hh = total_sec / 3600;
    let mm = (total_sec % 3600) / 60;
    format!("{:02}/{:02} {:02}:{:02}", d, m, hh, mm)
}

pub fn format_relative_time(ts: i64, ref_now: i64) -> String {
    let diff_sec = ((ref_now - ts).max(0)) / 1000;
    if diff_sec < 60 {
        format!("hace {} s", diff_sec)
    } else if diff_sec < 3600 {
        format!("hace {} min", diff_sec / 60)
    } else {
        format!("hace {} h", diff_sec / 3600)
    }
}

pub fn prune_expired_toasts(toasts: &mut Vec<crate::models::ToastMessage>, now: i64) -> bool {
    let before = toasts.len();
    toasts.retain(|t| t.expires_at_ms > now);
    toasts.len() != before
}

// -----------------------------------------------------------------------------
// Etiquetas en español
// -----------------------------------------------------------------------------

pub fn device_type_label(t: DeviceType) -> &'static str {
    match t {
        DeviceType::Wan => "Salida WAN",
        DeviceType::Mikrotik => "MikroTik",
        DeviceType::Ubnt => "Ubiquiti (UBNT)",
        DeviceType::Switch => "Switch",
        DeviceType::ApWifi => "AP Wi-Fi",
        DeviceType::Pc => "Estación / PC",
    }
}

pub fn protocol_label(p: ProtocolType) -> &'static str {
    match p {
        ProtocolType::Icmp => "ICMP (Ping)",
        ProtocolType::Ssh => "SSH",
        ProtocolType::ApiMikrotik => "API RouterOS",
        ProtocolType::ApiUbnt => "API UBNT",
    }
}

pub fn default_port(p: ProtocolType) -> u16 {
    match p {
        ProtocolType::Icmp => 0,
        ProtocolType::Ssh => 22,
        ProtocolType::ApiMikrotik => 8728,
        ProtocolType::ApiUbnt => 443,
    }
}

pub fn status_label(s: DeviceStatus) -> &'static str {
    match s {
        DeviceStatus::Online => "En línea",
        DeviceStatus::Degraded => "Latencia alta",
        DeviceStatus::Offline => "Sin respuesta",
        DeviceStatus::Paused => "En pausa",
    }
}

#[allow(dead_code)]
pub fn fault_mode_label(f: FaultMode) -> &'static str {
    match f {
        FaultMode::None => "Operación normal",
        FaultMode::HighLatency => "Simular latencia alta",
        FaultMode::PacketLoss => "Simular pérdida de paquetes",
        FaultMode::Offline => "Simular caída total",
    }
}

pub fn severity_label(s: EventSeverity) -> &'static str {
    match s {
        EventSeverity::Critical => "Crítico",
        EventSeverity::Warning => "Advertencia",
        EventSeverity::Recovery => "Recuperado",
        EventSeverity::Info => "Sistema",
    }
}

pub fn window_material_label(m: WindowMaterial) -> &'static str {
    match m {
        WindowMaterial::Solid => "Sólido",
        WindowMaterial::MicaSoft => "Translúcido suave",
        WindowMaterial::Acrylic => "Cristal esmerilado",
        WindowMaterial::TranslucentStrong => "Translúcido intenso",
    }
}

#[allow(dead_code)]
pub fn sidebar_mode_label(m: SidebarMode) -> &'static str {
    match m {
        SidebarMode::Expanded => "Expandida",
        SidebarMode::Collapsed => "Solo iconos",
        SidebarMode::Hidden => "Oculta",
    }
}

#[allow(dead_code)]
pub fn text_size_label(s: TextSizeOption) -> &'static str {
    match s {
        TextSizeOption::Small => "Pequeño",
        TextSizeOption::Normal => "Normal",
        TextSizeOption::Large => "Grande",
    }
}

pub fn text_scale_factor(s: TextSizeOption) -> f32 {
    match s {
        TextSizeOption::Small => 0.90,
        TextSizeOption::Normal => 1.0,
        TextSizeOption::Large => 1.14,
    }
}

#[allow(dead_code)]
pub fn card_size_label(s: CardSizeOption) -> &'static str {
    match s {
        CardSizeOption::Compact => "Compacta",
        CardSizeOption::Standard => "Estándar",
        CardSizeOption::Large => "Amplia",
    }
}

pub fn effective_card_columns(opt: CardColumnsOption, area_width_px: f32) -> usize {
    match opt {
        CardColumnsOption::Cols2 => 2,
        CardColumnsOption::Cols3 => 3,
        CardColumnsOption::Cols4 => 4,
        CardColumnsOption::Cols5 => 5,
        CardColumnsOption::Auto => {
            if area_width_px >= 1320.0 {
                4
            } else if area_width_px >= 860.0 {
                3
            } else if area_width_px >= 560.0 {
                2
            } else {
                1
            }
        }
    }
}

fn rgb_to_hex(r: u8, g: u8, b: u8) -> String {
    format!("#{:02x}{:02x}{:02x}", r, g, b)
}

fn mix_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| -> u8 { ((x as f32) * (1.0 - t) + (y as f32) * t).round().clamp(0.0, 255.0) as u8 };
    (ch(a.0, b.0), ch(a.1, b.1), ch(a.2, b.2))
}

fn relative_luminance(rgb: (u8, u8, u8)) -> f32 {
    let lin = |c: u8| -> f32 {
        let s = c as f32 / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(rgb.0) + 0.7152 * lin(rgb.1) + 0.0722 * lin(rgb.2)
}

fn contrast_hex_for(rgb: (u8, u8, u8)) -> String {
    if relative_luminance(rgb) > 0.42 {
        "#11161d".to_string()
    } else {
        "#ffffff".to_string()
    }
}

pub fn resolve_accent_with_system(
    preset: AccentPresetId,
    theme: ThemeMode,
    system_rgb: Option<(u8, u8, u8)>,
) -> ResolvedAccent {
    let dark = theme == ThemeMode::Dark;
    if preset == AccentPresetId::Auto {
        if let Some(sys) = system_rgb {
            // Ajusta ligeramente el tono de Windows para conservar contraste legible en claro y oscuro
            let main = if dark {
                if relative_luminance(sys) < 0.25 {
                    mix_rgb(sys, (255, 255, 255), 0.34)
                } else {
                    sys
                }
            } else if relative_luminance(sys) > 0.50 {
                mix_rgb(sys, (15, 23, 42), 0.38)
            } else {
                sys
            };
            let soft = if dark {
                mix_rgb((27, 34, 45), main, 0.28)
            } else {
                mix_rgb((255, 255, 255), main, 0.14)
            };
            return ResolvedAccent {
                hex: rgb_to_hex(main.0, main.1, main.2),
                soft_hex: rgb_to_hex(soft.0, soft.1, soft.2),
                contrast_hex: contrast_hex_for(main),
                label: "Automático (Windows)".to_string(),
            };
        }
    }

    match preset {
        AccentPresetId::Auto | AccentPresetId::WindowsBlue => ResolvedAccent {
            hex: if dark { "#60cdff" } else { "#0067c0" }.to_string(),
            soft_hex: if dark { "#1b3547" } else { "#e6f1fb" }.to_string(),
            contrast_hex: if dark { "#11161d" } else { "#ffffff" }.to_string(),
            label: if preset == AccentPresetId::Auto {
                "Automático (Azul Windows)"
            } else {
                "Azul Windows"
            }
            .to_string(),
        },
        AccentPresetId::Copper => ResolvedAccent {
            hex: if dark { "#f08a42" } else { "#c05a17" }.to_string(),
            soft_hex: if dark { "#3f281a" } else { "#fbeee5" }.to_string(),
            contrast_hex: if dark { "#11161d" } else { "#ffffff" }.to_string(),
            label: "Cobre".to_string(),
        },
        AccentPresetId::Emerald => ResolvedAccent {
            hex: if dark { "#52d198" } else { "#0f7b4f" }.to_string(),
            soft_hex: if dark { "#18362a" } else { "#e6f5ee" }.to_string(),
            contrast_hex: if dark { "#11161d" } else { "#ffffff" }.to_string(),
            label: "Esmeralda".to_string(),
        },
        AccentPresetId::Violet => ResolvedAccent {
            hex: if dark { "#b49df7" } else { "#6b4cb5" }.to_string(),
            soft_hex: if dark { "#2e2547" } else { "#f0ecfa" }.to_string(),
            contrast_hex: if dark { "#11161d" } else { "#ffffff" }.to_string(),
            label: "Violeta".to_string(),
        },
        AccentPresetId::Teal => ResolvedAccent {
            hex: if dark { "#4cd3e0" } else { "#007a87" }.to_string(),
            soft_hex: if dark { "#17373c" } else { "#e4f5f7" }.to_string(),
            contrast_hex: if dark { "#11161d" } else { "#ffffff" }.to_string(),
            label: "Turquesa".to_string(),
        },
        AccentPresetId::Coral => ResolvedAccent {
            hex: if dark { "#ff8e9b" } else { "#b83b4a" }.to_string(),
            soft_hex: if dark { "#422026" } else { "#fcebec" }.to_string(),
            contrast_hex: if dark { "#11161d" } else { "#ffffff" }.to_string(),
            label: "Coral".to_string(),
        },
    }
}

#[allow(dead_code)]
pub fn resolve_accent(preset: AccentPresetId, theme: ThemeMode) -> ResolvedAccent {
    resolve_accent_with_system(preset, theme, None)
}

pub fn get_diagnosis_label(device: &NetworkDevice) -> Option<String> {
    get_diagnosis_label_for_mode(device, true)
}

pub fn get_diagnosis_label_for_mode(
    device: &NetworkDevice,
    simulation_mode: bool,
) -> Option<String> {
    if device.paused {
        return None;
    }
    if device.status == DeviceStatus::Offline {
        return Some("Fallo LAN / enlace".to_string());
    }
    if simulation_mode
        && device.metrics.local_ms.is_some()
        && device.supports_internet_ping
        && device.metrics.internet_ms.is_none()
    {
        return Some("Fallo WAN / ISP".to_string());
    }
    if device.metrics.packet_loss_pct >= 12.0 {
        return Some(format!("Pérdida {:.0}%", device.metrics.packet_loss_pct));
    }
    let local_high = device
        .metrics
        .local_ms
        .map(|v| v > device.warn_local_ms)
        .unwrap_or(false);
    let wan_high = device.supports_internet_ping
        && device
            .metrics
            .internet_ms
            .map(|v| v > device.warn_internet_ms)
            .unwrap_or(false);
    if local_high && wan_high {
        Some("LAN y WAN lentas".to_string())
    } else if wan_high {
        Some("Latencia WAN alta".to_string())
    } else if local_high {
        Some("Latencia LAN alta".to_string())
    } else {
        None
    }
}

// -----------------------------------------------------------------------------
// Credenciales efectivas
// -----------------------------------------------------------------------------

pub fn get_effective_credential(
    device: &NetworkDevice,
    profiles: &[CredentialProfile],
    secrets: &SessionSecrets,
) -> EffectiveCredential {
    match device.credential_mode {
        CredentialMode::None => EffectiveCredential {
            mode: CredentialMode::None,
            profile_name: None,
            username: String::new(),
            has_password_in_session: false,
        },
        CredentialMode::Shared => {
            if let Some(pid) = &device.credential_profile_id {
                if let Some(profile) = profiles.iter().find(|p| &p.id == pid) {
                    return EffectiveCredential {
                        mode: CredentialMode::Shared,
                        profile_name: Some(profile.name.clone()),
                        username: profile.username.clone(),
                        has_password_in_session: secrets.has_profile_secret(&profile.id),
                    };
                }
            }
            EffectiveCredential {
                mode: CredentialMode::None,
                profile_name: None,
                username: String::new(),
                has_password_in_session: false,
            }
        }
        CredentialMode::Custom => EffectiveCredential {
            mode: CredentialMode::Custom,
            profile_name: None,
            username: device.username.clone(),
            has_password_in_session: secrets.has_device_secret(&device.id),
        },
    }
}

// -----------------------------------------------------------------------------
// Simulación realista de muestras y evaluación de estado
// -----------------------------------------------------------------------------

fn baseline_for_type(t: DeviceType) -> (f64, f64) {
    match t {
        DeviceType::Wan => (28.0, 0.0),
        DeviceType::Mikrotik => (1.3, 31.5),
        DeviceType::Switch => (0.9, 32.2),
        DeviceType::Ubnt => (9.5, 42.0),
        DeviceType::ApWifi => (3.8, 35.4),
        DeviceType::Pc => (1.9, 34.0),
    }
}

fn generate_sample(
    device_type: DeviceType,
    supports_internet_ping: bool,
    fault_mode: FaultMode,
    ts: i64,
    rng: &mut Rng,
) -> LatencySample {
    if fault_mode == FaultMode::Offline {
        return LatencySample {
            ts,
            local_ms: None,
            internet_ms: None,
            packet_loss_pct: 100.0,
        };
    }

    let (base_local, base_wan) = baseline_for_type(device_type);
    let local_noise = rng.range(-0.35, 1.4).max(-base_local * 0.35);
    let wan_noise = rng.range(-2.5, 6.5);

    let (local_ms, internet_ms, loss) = match fault_mode {
        FaultMode::HighLatency => {
            let l = round1((base_local * 3.1 + rng.range(18.0, 36.0)).max(1.0));
            let w = if supports_internet_ping {
                Some(round1(base_wan + rng.range(95.0, 145.0)))
            } else {
                None
            };
            (Some(l), w, round1(rng.range(1.0, 5.0)))
        }
        FaultMode::PacketLoss => {
            let drop_local = rng.next_f64() < 0.25;
            let l = if drop_local {
                None
            } else {
                Some(round1((base_local + rng.range(6.0, 22.0)).max(0.5)))
            };
            let w = if !supports_internet_ping || drop_local {
                None
            } else {
                Some(round1(base_wan + rng.range(28.0, 74.0)))
            };
            (l, w, round1(rng.range(18.0, 42.0)))
        }
        FaultMode::None | FaultMode::Offline => {
            let l = round1((base_local + local_noise).max(0.4));
            let w = if supports_internet_ping {
                Some(round1((base_wan + wan_noise).max(8.0)))
            } else {
                None
            };
            (Some(l), w, 0.0)
        }
    };

    LatencySample {
        ts,
        local_ms,
        internet_ms,
        packet_loss_pct: loss,
    }
}

fn compute_metrics_from_history(
    history: &[LatencySample],
    device_type: DeviceType,
    prev_uptime: &str,
    now_ts: i64,
    fault_mode: FaultMode,
    rng: &mut Rng,
) -> DeviceMetrics {
    let last = history.last();
    let locals: Vec<f64> = history.iter().filter_map(|s| s.local_ms).collect();
    let wans: Vec<f64> = history.iter().filter_map(|s| s.internet_ms).collect();

    let stats = |vals: &[f64]| -> (Option<f64>, Option<f64>, Option<f64>) {
        if vals.is_empty() {
            return (None, None, None);
        }
        let mut min = vals[0];
        let mut max = vals[0];
        let mut sum = 0.0;
        for &v in vals {
            if v < min {
                min = v;
            }
            if v > max {
                max = v;
            }
            sum += v;
        }
        (
            Some(round1(sum / vals.len() as f64)),
            Some(round1(min)),
            Some(round1(max)),
        )
    };

    let (avg_l, min_l, max_l) = stats(&locals);
    let (avg_w, min_w, max_w) = stats(&wans);

    let jitter_ms = if locals.len() >= 2 {
        let mut sum_diff = 0.0;
        let window = &locals[locals.len().saturating_sub(8)..];
        for pair in window.windows(2) {
            sum_diff += (pair[1] - pair[0]).abs();
        }
        round1(sum_diff / (window.len() - 1) as f64)
    } else {
        0.0
    };

    let cpu_pct = if fault_mode == FaultMode::Offline || device_type == DeviceType::Wan {
        None
    } else {
        let base = match device_type {
            DeviceType::Mikrotik => 14,
            DeviceType::Switch => 9,
            DeviceType::Ubnt => 28,
            DeviceType::ApWifi => 22,
            DeviceType::Pc => 19,
            DeviceType::Wan => 0,
        };
        let extra = if fault_mode == FaultMode::HighLatency {
            16
        } else {
            0
        };
        Some((base + extra + (rng.range(-4.0, 9.0) as i32)).clamp(2, 98))
    };

    DeviceMetrics {
        local_ms: last.and_then(|s| s.local_ms),
        internet_ms: last.and_then(|s| s.internet_ms),
        jitter_ms,
        packet_loss_pct: last.map(|s| s.packet_loss_pct).unwrap_or(0.0),
        cpu_pct,
        uptime_text: if fault_mode == FaultMode::Offline {
            "0m".to_string()
        } else {
            prev_uptime.to_string()
        },
        avg_local_ms: avg_l,
        min_local_ms: min_l,
        max_local_ms: max_l,
        avg_internet_ms: avg_w,
        min_internet_ms: min_w,
        max_internet_ms: max_w,
        last_checked_ts: now_ts,
    }
}

pub fn evaluate_status(device: &NetworkDevice, sample: &LatencySample) -> DeviceStatus {
    if device.paused {
        return DeviceStatus::Paused;
    }
    if sample.local_ms.is_none() && sample.packet_loss_pct >= 99.0 {
        return DeviceStatus::Offline;
    }
    if sample.packet_loss_pct >= 12.0 {
        return DeviceStatus::Degraded;
    }
    let local_bad = sample
        .local_ms
        .map(|v| v > device.warn_local_ms)
        .unwrap_or(true);
    let wan_bad = device.supports_internet_ping
        && sample
            .internet_ms
            .map(|v| v > device.warn_internet_ms)
            .unwrap_or(false);
    if local_bad || wan_bad {
        DeviceStatus::Degraded
    } else {
        DeviceStatus::Online
    }
}

// -----------------------------------------------------------------------------
// Datos iniciales realistas (mismos 9 equipos, 4 grupos y 2 perfiles que la web)
// -----------------------------------------------------------------------------

pub fn default_settings() -> AppSettings {
    AppSettings {
        theme: ThemeMode::Dark,
        accent_preset: AccentPresetId::Auto,
        window_material: WindowMaterial::MicaSoft,
        surface_tint_pct: 55,
        overlay_opacity_pct: 90,
        sidebar_mode: SidebarMode::Expanded,
        dashboard_view_mode: DashboardViewMode::Cards,
        card_columns: CardColumnsOption::Auto,
        card_size: CardSizeOption::Standard,
        text_size: TextSizeOption::Normal,
        high_contrast: false,
        poll_interval_sec: 5,
        default_internet_target: "1.1.1.1".to_string(),
        global_warn_local_ms: 40.0,
        global_warn_internet_ms: 95.0,
        monitoring_active: true,
        simulation_mode: false,
    }
}

#[allow(clippy::too_many_arguments)]
fn seed_device(
    id: &str,
    name: &str,
    host: &str,
    device_type: DeviceType,
    group_id: &str,
    parent_id: Option<&str>,
    protocol: ProtocolType,
    port: u16,
    username: &str,
    credential_mode: CredentialMode,
    credential_profile_id: Option<&str>,
    internet_target: &str,
    supports_internet_ping: bool,
    warn_local_ms: f64,
    warn_internet_ms: f64,
    model: &str,
    firmware: &str,
    notes: &str,
    fault_mode: FaultMode,
    uptime_text: &str,
    now_ts: i64,
    interval_sec: u32,
    rng: &mut Rng,
) -> NetworkDevice {
    let mut history = Vec::with_capacity(MAX_HISTORY_SAMPLES);
    for i in (0..MAX_HISTORY_SAMPLES).rev() {
        let ts = now_ts - (i as i64) * (interval_sec as i64) * 1000;
        history.push(generate_sample(
            device_type,
            supports_internet_ping,
            fault_mode,
            ts,
            rng,
        ));
    }
    let metrics = compute_metrics_from_history(&history, device_type, uptime_text, now_ts, fault_mode, rng);
    let mut dev = NetworkDevice {
        id: id.to_string(),
        name: name.to_string(),
        host: host.to_string(),
        device_type,
        group_id: group_id.to_string(),
        parent_id: parent_id.map(|s| s.to_string()),
        protocol,
        port,
        username: username.to_string(),
        credential_mode,
        credential_profile_id: credential_profile_id.map(|s| s.to_string()),
        internet_target: internet_target.to_string(),
        supports_internet_ping,
        warn_local_ms,
        warn_internet_ms,
        model: model.to_string(),
        firmware: firmware.to_string(),
        notes: notes.to_string(),
        status: DeviceStatus::Online,
        fault_mode,
        paused: false,
        metrics,
        history,
    };
    if let Some(last) = dev.history.last().cloned() {
        dev.status = evaluate_status(&dev, &last);
    }
    dev
}

pub fn create_initial_state() -> AppState {
    let now = now_ms();
    let settings = default_settings();
    let mut rng = Rng::new(0x4C41_4750_494E_4731);

    let groups = vec![
        DeviceGroup { id: "grp-core".into(), name: "Núcleo y Enrutamiento".into(), order: 1 },
        DeviceGroup { id: "grp-wisp".into(), name: "Enlaces UBNT".into(), order: 2 },
        DeviceGroup { id: "grp-wifi".into(), name: "Acceso Wi-Fi".into(), order: 3 },
        DeviceGroup { id: "grp-hosts".into(), name: "Estaciones y Servidores".into(), order: 4 },
    ];

    let credential_profiles = vec![
        CredentialProfile {
            id: "cred-mikrotik".into(),
            name: "RouterOS Monitoreo".into(),
            username: "lagping_ro".into(),
            notes: "Perfil de solo lectura compartido para routers y switches MikroTik.".into(),
        },
        CredentialProfile {
            id: "cred-ubnt".into(),
            name: "Ubiquiti airOS / UniFi".into(),
            username: "ubnt_ro".into(),
            notes: "Perfil compartido para antenas punto a punto y AP Ubiquiti.".into(),
        },
    ];

    let iv = settings.poll_interval_sec;
    let devices = vec![
        seed_device("dev-wan-1", "Cloudflare DNS (Salida WAN)", "1.1.1.1", DeviceType::Wan, "grp-core", None, ProtocolType::Icmp, 0, "", CredentialMode::None, None, "1.1.1.1", false, 85.0, 120.0, "Referencia pública", "Anycast", "Destino principal usado para verificar salida externa desde MikroTik y UBNT.", FaultMode::None, "—", now, iv, &mut rng),
        seed_device("dev-mk-core", "MikroTik Core CCR", "192.168.88.1", DeviceType::Mikrotik, "grp-core", Some("dev-wan-1"), ProtocolType::Ssh, 22, "lagping_ro", CredentialMode::Shared, Some("cred-mikrotik"), "1.1.1.1", true, 15.0, 85.0, "CCR2004-16G-2S+", "RouterOS 7.16.1", "Router de borde principal. Ejecuta ping remoto hacia 1.1.1.1 por SSH.", FaultMode::None, "42d 11h 18m", now, iv, &mut rng),
        seed_device("dev-sw-main", "Switch Principal Rack A", "192.168.88.2", DeviceType::Switch, "grp-core", Some("dev-mk-core"), ProtocolType::ApiMikrotik, 8728, "lagping_ro", CredentialMode::Shared, Some("cred-mikrotik"), "8.8.8.8", true, 12.0, 90.0, "CRS326-24G-2S+RM", "RouterOS 7.15.3", "Distribuye troncales hacia enlaces exteriores, AP Wi-Fi y estaciones.", FaultMode::None, "64d 03h 52m", now, iv, &mut rng),
        seed_device("dev-ubnt-torre", "UBNT PtP Torre Norte", "10.10.20.11", DeviceType::Ubnt, "grp-wisp", Some("dev-mk-core"), ProtocolType::ApiUbnt, 443, "ubnt_ro", CredentialMode::Shared, Some("cred-ubnt"), "1.1.1.1", true, 25.0, 95.0, "LiteBeam 5AC Gen2", "airOS WA.v8.7.11", "Enlace troncal punto a punto hacia edificio anexo (señal -58 dBm).", FaultMode::None, "19d 21h 04m", now, iv, &mut rng),
        seed_device("dev-ubnt-sur", "UBNT Enlace Almacén Sur", "10.10.20.14", DeviceType::Ubnt, "grp-wisp", Some("dev-ubnt-torre"), ProtocolType::Ssh, 22, "ubnt_ro", CredentialMode::Shared, Some("cred-ubnt"), "8.8.8.8", true, 28.0, 95.0, "NanoStation 5AC Loco", "airOS WA.v8.7.11", "Estación receptora con interferencia moderada en horas pico.", FaultMode::HighLatency, "7d 09h 31m", now, iv, &mut rng),
        seed_device("dev-ap-oficina", "AP Wi-Fi Oficina Central", "192.168.88.21", DeviceType::ApWifi, "grp-wifi", Some("dev-sw-main"), ProtocolType::ApiUbnt, 443, "ubnt_ro", CredentialMode::Shared, Some("cred-ubnt"), "1.1.1.1", true, 20.0, 90.0, "UniFi U6 Pro", "6.6.73", "Cobertura principal 2.4/5 GHz en planta baja.", FaultMode::None, "31d 14h 22m", now, iv, &mut rng),
        seed_device("dev-ap-patio", "AP Wi-Fi Terraza / Patio", "192.168.88.22", DeviceType::ApWifi, "grp-wifi", Some("dev-sw-main"), ProtocolType::Ssh, 22, "lagping_ro", CredentialMode::Shared, Some("cred-mikrotik"), "1.1.1.1", true, 20.0, 90.0, "MikroTik cAP ax", "RouterOS 7.16.1", "Revisión pendiente de conector PoE exterior.", FaultMode::Offline, "0m", now, iv, &mut rng),
        seed_device("dev-pc-admin", "PC Administración", "192.168.88.105", DeviceType::Pc, "grp-hosts", Some("dev-sw-main"), ProtocolType::Icmp, 0, "", CredentialMode::None, None, "1.1.1.1", false, 25.0, 95.0, "Windows 11 Pro", "24H2", "Equipo principal de escritorio desde donde se supervisa la red.", FaultMode::None, "3d 06h 15m", now, iv, &mut rng),
        seed_device("dev-srv-backup", "Servidor Local Respaldo", "192.168.88.50", DeviceType::Pc, "grp-hosts", Some("dev-sw-main"), ProtocolType::Ssh, 22, "ops", CredentialMode::Custom, None, "1.1.1.1", true, 18.0, 90.0, "Debian 12 LTS", "Kernel 6.1", "Almacena copias de configuración exportadas de RouterOS.", FaultMode::None, "118d 02h 47m", now, iv, &mut rng),
    ];

    let events = vec![
        NetworkEvent {
            id: "evt-1".into(),
            device_id: Some("dev-ap-patio".into()),
            device_name: "AP Wi-Fi Terraza / Patio".into(),
            severity: EventSeverity::Critical,
            title: "Sin respuesta del equipo".into(),
            detail: "No responde por SSH ni ICMP en 192.168.88.22 (100% pérdida de paquetes).".into(),
            local_ms: None,
            internet_ms: None,
            ts: now - 48_000,
            read: false,
        },
        NetworkEvent {
            id: "evt-2".into(),
            device_id: Some("dev-ubnt-sur".into()),
            device_name: "UBNT Enlace Almacén Sur".into(),
            severity: EventSeverity::Warning,
            title: "Latencia elevada hacia internet".into(),
            detail: "Ping remoto desde 10.10.20.14 a 8.8.8.8 superó el umbral de 95 ms.".into(),
            local_ms: Some(36.4),
            internet_ms: Some(142.8),
            ts: now - 140_000,
            read: false,
        },
        NetworkEvent {
            id: "evt-3".into(),
            device_id: Some("dev-mk-core".into()),
            device_name: "MikroTik Core CCR".into(),
            severity: EventSeverity::Recovery,
            title: "Salida WAN estabilizada".into(),
            detail: "La latencia hacia 1.1.1.1 descendió a rango normal (31.2 ms).".into(),
            local_ms: Some(1.2),
            internet_ms: Some(31.2),
            ts: now - 640_000,
            read: true,
        },
        NetworkEvent {
            id: "evt-4".into(),
            device_id: None,
            device_name: "Sistema".into(),
            severity: EventSeverity::Info,
            title: "Monitoreo local iniciado".into(),
            detail: "Se cargaron 9 equipos y 2 perfiles compartidos de credenciales.".into(),
            local_ms: None,
            internet_ms: None,
            ts: now - 900_000,
            read: true,
        },
    ];

    AppState {
        schema_version: SCHEMA_VERSION,
        devices,
        groups,
        credential_profiles,
        events,
        settings,
    }
}

// -----------------------------------------------------------------------------
// Motor de sondeo, KPIs, filtros y acciones CRUD
// -----------------------------------------------------------------------------

pub fn run_poll_cycle(
    state: &mut AppState,
    target_device_id: Option<&str>,
    rng: &mut Rng,
) -> Vec<NetworkEvent> {
    let now = now_ms();
    let mut new_events = Vec::new();

    for device in &mut state.devices {
        if let Some(target_id) = target_device_id {
            if device.id != target_id {
                continue;
            }
        }
        if device.paused {
            device.status = DeviceStatus::Paused;
            continue;
        }
        let prev_status = device.status;
        let sample = generate_sample(
            device.device_type,
            device.supports_internet_ping,
            device.fault_mode,
            now,
            rng,
        );
        device.history.push(sample.clone());
        if device.history.len() > MAX_HISTORY_SAMPLES {
            let overflow = device.history.len() - MAX_HISTORY_SAMPLES;
            device.history.drain(0..overflow);
        }
        device.metrics = compute_metrics_from_history(
            &device.history,
            device.device_type,
            &device.metrics.uptime_text,
            now,
            device.fault_mode,
            rng,
        );
        let next_status = evaluate_status(device, &sample);
        device.status = next_status;

        if next_status != prev_status {
            let (severity, title, detail) = match next_status {
                DeviceStatus::Offline => (
                    EventSeverity::Critical,
                    "Sin respuesta del equipo".to_string(),
                    format!("{} no responde (100% pérdida de paquetes).", device.host),
                ),
                DeviceStatus::Degraded => (
                    EventSeverity::Warning,
                    get_diagnosis_label(device).unwrap_or_else(|| "Latencia elevada".to_string()),
                    format!(
                        "Local: {} · WAN: {}",
                        format_ms(sample.local_ms),
                        format_ms(sample.internet_ms)
                    ),
                ),
                DeviceStatus::Online => (
                    EventSeverity::Recovery,
                    "Equipo recuperado".to_string(),
                    format!(
                        "Volvió a rango normal (local {}).",
                        format_ms(sample.local_ms)
                    ),
                ),
                DeviceStatus::Paused => continue,
            };
            new_events.push(NetworkEvent {
                id: format!("evt-{}-{}", now, device.id),
                device_id: Some(device.id.clone()),
                device_name: device.name.clone(),
                severity,
                title,
                detail,
                local_ms: sample.local_ms,
                internet_ms: sample.internet_ms,
                ts: now,
                read: false,
            });
        }
    }

    if !new_events.is_empty() {
        let mut combined = new_events.clone();
        combined.append(&mut state.events);
        combined.truncate(MAX_EVENTS);
        state.events = combined;
    }
    new_events
}

/// Limpia muestras e indicadores simulados al entrar en modo real para no mezclar datos falsos.
pub fn clear_metrics_for_real_mode(state: &mut AppState) {
    let now = now_ms();
    for device in &mut state.devices {
        device.history.clear();
        device.metrics = DeviceMetrics {
            local_ms: None,
            internet_ms: None,
            jitter_ms: 0.0,
            packet_loss_pct: 0.0,
            cpu_pct: None,
            uptime_text: "—".to_string(),
            avg_local_ms: None,
            min_local_ms: None,
            max_local_ms: None,
            avg_internet_ms: None,
            min_internet_ms: None,
            max_internet_ms: None,
            last_checked_ts: now,
        };
        if device.paused {
            device.status = DeviceStatus::Paused;
        } else {
            device.status = DeviceStatus::Online;
        }
    }
}

/// Aplica resultados reales (ICMP/TCP) al estado del app.
/// Mantiene `internet_ms`, `cpu_pct` y `uptime` sin dato hasta integrar SSH real.
pub fn apply_probe_results(state: &mut AppState, results: &[ProbeResult]) -> Vec<NetworkEvent> {
    let mut new_events = Vec::new();

    for res in results {
        let Some(device) = state.devices.iter_mut().find(|d| d.id == res.device_id) else {
            continue;
        };
        if device.paused {
            device.status = DeviceStatus::Paused;
            continue;
        }

        let prev_status = device.status;
        let prev_local = device.metrics.local_ms;
        let had_real_history = !device.history.is_empty();

        let sample = LatencySample {
            ts: res.ts,
            local_ms: res.local_ms,
            internet_ms: None,
            packet_loss_pct: res.packet_loss_pct,
        };

        device.history.push(sample.clone());
        if device.history.len() > MAX_HISTORY_SAMPLES {
            let overflow = device.history.len() - MAX_HISTORY_SAMPLES;
            device.history.drain(0..overflow);
        }

        let locals: Vec<f64> = device.history.iter().filter_map(|s| s.local_ms).collect();
        let (avg_l, min_l, max_l) = if locals.is_empty() {
            (None, None, None)
        } else {
            let mut min = locals[0];
            let mut max = locals[0];
            let mut sum = 0.0;
            for &v in &locals {
                if v < min {
                    min = v;
                }
                if v > max {
                    max = v;
                }
                sum += v;
            }
            (
                Some(round1(sum / locals.len() as f64)),
                Some(round1(min)),
                Some(round1(max)),
            )
        };

        // Si en este ciclo hubo >= 2 respuestas usamos su jitter real; si solo hubo 1, delta respecto a la previa
        let jitter_ms = if res.jitter_ms > 0.0 {
            res.jitter_ms
        } else if let (Some(prev), Some(curr)) = (prev_local, res.local_ms) {
            round1((curr - prev).abs())
        } else {
            0.0
        };

        device.metrics = DeviceMetrics {
            local_ms: res.local_ms,
            internet_ms: None,
            jitter_ms,
            packet_loss_pct: res.packet_loss_pct,
            cpu_pct: None,
            uptime_text: "—".to_string(),
            avg_local_ms: avg_l,
            min_local_ms: min_l,
            max_local_ms: max_l,
            avg_internet_ms: None,
            min_internet_ms: None,
            max_internet_ms: None,
            last_checked_ts: res.ts,
        };

        let next_status = evaluate_status(device, &sample);
        device.status = next_status;

        let method_tag = match res.method {
            ProbeMethod::Icmp => "ICMP",
            ProbeMethod::Tcp => "TCP (respaldo)",
            ProbeMethod::None => "ICMP/TCP",
        };

        if (had_real_history && next_status != prev_status)
            || (!had_real_history && next_status != DeviceStatus::Online)
        {
            let (severity, title, detail) = match next_status {
                DeviceStatus::Offline => (
                    EventSeverity::Critical,
                    "Sin respuesta del equipo".to_string(),
                    format!("{} no responde por {} (100% pérdida).", device.host, method_tag),
                ),
                DeviceStatus::Degraded => (
                    EventSeverity::Warning,
                    get_diagnosis_label_for_mode(device, false)
                        .unwrap_or_else(|| "Latencia o pérdida elevada".to_string()),
                    format!(
                        "Local ({}): {} · Pérd. {:.0}% · WAN: sin SSH",
                        method_tag,
                        format_ms(sample.local_ms),
                        sample.packet_loss_pct
                    ),
                ),
                DeviceStatus::Online => (
                    EventSeverity::Recovery,
                    "Equipo recuperado".to_string(),
                    format!(
                        "Volvió a rango normal por {} (local {}).",
                        method_tag,
                        format_ms(sample.local_ms)
                    ),
                ),
                DeviceStatus::Paused => continue,
            };
            new_events.push(NetworkEvent {
                id: format!("evt-{}-{}", res.ts, device.id),
                device_id: Some(device.id.clone()),
                device_name: device.name.clone(),
                severity,
                title,
                detail,
                local_ms: sample.local_ms,
                internet_ms: None,
                ts: res.ts,
                read: false,
            });
        }
    }

    if !new_events.is_empty() {
        let mut combined = new_events.clone();
        combined.append(&mut state.events);
        combined.truncate(MAX_EVENTS);
        state.events = combined;
    }
    new_events
}

pub fn compute_dashboard_summary(state: &AppState) -> DashboardSummary {
    let mut s = DashboardSummary {
        total: state.devices.len(),
        unread_events: state.events.iter().filter(|e| !e.read).count(),
        ..Default::default()
    };
    let mut local_sum = 0.0;
    let mut local_cnt = 0usize;
    let mut wan_sum = 0.0;
    let mut wan_cnt = 0usize;

    for d in &state.devices {
        match d.status {
            DeviceStatus::Online => s.online += 1,
            DeviceStatus::Degraded => s.degraded += 1,
            DeviceStatus::Offline => s.offline += 1,
            DeviceStatus::Paused => s.paused += 1,
        }
        if !d.paused {
            if let Some(l) = d.metrics.local_ms {
                local_sum += l;
                local_cnt += 1;
            }
            if d.supports_internet_ping {
                if let Some(w) = d.metrics.internet_ms {
                    wan_sum += w;
                    wan_cnt += 1;
                }
            }
        }
    }

    s.avg_local_ms = if local_cnt > 0 {
        Some(round1(local_sum / local_cnt as f64))
    } else {
        None
    };
    s.avg_internet_ms = if wan_cnt > 0 {
        Some(round1(wan_sum / wan_cnt as f64))
    } else {
        None
    };
    s
}

pub fn filter_devices<'a>(
    devices: &'a [NetworkDevice],
    groups: &[DeviceGroup],
    filter: &DeviceFilter,
) -> Vec<&'a NetworkDevice> {
    let q = filter.search.trim().to_lowercase();
    let group_names: HashMap<&str, String> = groups
        .iter()
        .map(|g| (g.id.as_str(), g.name.to_lowercase()))
        .collect();

    devices
        .iter()
        .filter(|d| {
            if filter.group_id != "all" && d.group_id != filter.group_id {
                return false;
            }
            if filter.status != "all" {
                let st = match d.status {
                    DeviceStatus::Online => "online",
                    DeviceStatus::Degraded => "degraded",
                    DeviceStatus::Offline => "offline",
                    DeviceStatus::Paused => "paused",
                };
                if st != filter.status {
                    return false;
                }
            }
            if filter.device_type != "all" {
                let dt = match d.device_type {
                    DeviceType::Wan => "wan",
                    DeviceType::Mikrotik => "mikrotik",
                    DeviceType::Ubnt => "ubnt",
                    DeviceType::Switch => "switch",
                    DeviceType::ApWifi => "ap_wifi",
                    DeviceType::Pc => "pc",
                };
                if dt != filter.device_type {
                    return false;
                }
            }
            if !q.is_empty() {
                let gname = group_names
                    .get(d.group_id.as_str())
                    .map(|s| s.as_str())
                    .unwrap_or("");
                let hay = format!(
                    "{} {} {} {} {}",
                    d.name.to_lowercase(),
                    d.host.to_lowercase(),
                    d.model.to_lowercase(),
                    device_type_label(d.device_type).to_lowercase(),
                    gname
                );
                if !hay.contains(&q) {
                    return false;
                }
            }
            true
        })
        .collect()
}

pub fn add_device(
    state: &mut AppState,
    secrets: &mut SessionSecrets,
    input: DeviceFormInput,
    rng: &mut Rng,
) -> Result<String, String> {
    if input.name.trim().is_empty() {
        return Err("El nombre del equipo es obligatorio.".to_string());
    }
    if input.host.trim().is_empty() {
        return Err("La dirección IP o host es obligatoria.".to_string());
    }
    let now = now_ms();
    let id = format!("dev-{}", now);
    let dev = seed_device(
        &id,
        input.name.trim(),
        input.host.trim(),
        input.device_type,
        &input.group_id,
        input.parent_id.as_deref(),
        input.protocol,
        if input.port == 0 {
            default_port(input.protocol)
        } else {
            input.port
        },
        input.username.trim(),
        input.credential_mode,
        input.credential_profile_id.as_deref(),
        input.internet_target.trim(),
        input.supports_internet_ping,
        input.warn_local_ms.max(5.0),
        input.warn_internet_ms.max(10.0),
        input.model.trim(),
        "—",
        input.notes.trim(),
        FaultMode::None,
        "0d 00h 01m",
        now,
        state.settings.poll_interval_sec,
        rng,
    );
    if input.credential_mode == CredentialMode::Custom {
        secrets.set_device_secret(&id, input.session_password.as_deref());
    }
    state.devices.push(dev);
    Ok(id)
}

pub fn update_device(
    state: &mut AppState,
    secrets: &mut SessionSecrets,
    device_id: &str,
    input: DeviceFormInput,
) -> Result<(), String> {
    if input.name.trim().is_empty() {
        return Err("El nombre del equipo es obligatorio.".to_string());
    }
    if input.host.trim().is_empty() {
        return Err("La dirección IP o host es obligatoria.".to_string());
    }
    let dev = state
        .devices
        .iter_mut()
        .find(|d| d.id == device_id)
        .ok_or_else(|| "Equipo no encontrado.".to_string())?;

    dev.name = input.name.trim().to_string();
    dev.host = input.host.trim().to_string();
    dev.device_type = input.device_type;
    dev.group_id = input.group_id;
    dev.parent_id = input.parent_id;
    dev.protocol = input.protocol;
    dev.port = if input.port == 0 {
        default_port(input.protocol)
    } else {
        input.port
    };
    dev.username = input.username.trim().to_string();
    dev.credential_mode = input.credential_mode;
    dev.credential_profile_id = if input.credential_mode == CredentialMode::Shared {
        input.credential_profile_id
    } else {
        None
    };
    dev.internet_target = input.internet_target.trim().to_string();
    dev.supports_internet_ping = input.supports_internet_ping;
    dev.warn_local_ms = input.warn_local_ms.max(5.0);
    dev.warn_internet_ms = input.warn_internet_ms.max(10.0);
    dev.model = input.model.trim().to_string();
    dev.notes = input.notes.trim().to_string();

    if input.credential_mode == CredentialMode::Custom {
        secrets.set_device_secret(device_id, input.session_password.as_deref());
    } else {
        secrets.remove_device_secret(device_id);
    }
    Ok(())
}

pub fn delete_device(state: &mut AppState, secrets: &mut SessionSecrets, device_id: &str) {
    state.devices.retain(|d| d.id != device_id);
    for d in &mut state.devices {
        if d.parent_id.as_deref() == Some(device_id) {
            d.parent_id = None;
        }
    }
    secrets.remove_device_secret(device_id);
}

pub fn toggle_device_paused(state: &mut AppState, device_id: &str) {
    if let Some(d) = state.devices.iter_mut().find(|d| d.id == device_id) {
        d.paused = !d.paused;
        if d.paused {
            d.status = DeviceStatus::Paused;
        } else if let Some(last) = d.history.last().cloned() {
            d.status = evaluate_status(d, &last);
        }
    }
}

pub fn set_device_fault_mode(
    state: &mut AppState,
    device_id: &str,
    mode: FaultMode,
    rng: &mut Rng,
) -> Vec<NetworkEvent> {
    if let Some(d) = state.devices.iter_mut().find(|d| d.id == device_id) {
        d.fault_mode = mode;
        d.paused = false;
    }
    run_poll_cycle(state, Some(device_id), rng)
}

pub fn add_group(state: &mut AppState, name: &str) -> Result<String, String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Escribe un nombre para el grupo.".to_string());
    }
    let id = format!("grp-{}", now_ms());
    let next_order = state.groups.iter().map(|g| g.order).max().unwrap_or(0) + 1;
    state.groups.push(DeviceGroup {
        id: id.clone(),
        name: clean.to_string(),
        order: next_order,
    });
    Ok(id)
}

pub fn rename_group(state: &mut AppState, group_id: &str, name: &str) -> Result<(), String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Escribe un nombre válido para el grupo.".to_string());
    }
    let grp = state
        .groups
        .iter_mut()
        .find(|g| g.id == group_id)
        .ok_or_else(|| "Grupo no encontrado.".to_string())?;
    grp.name = clean.to_string();
    Ok(())
}

pub fn delete_group(state: &mut AppState, group_id: &str) -> Result<(), String> {
    if state.groups.len() <= 1 {
        return Err("Debe existir al menos un grupo.".to_string());
    }
    let fallback_id = state
        .groups
        .iter()
        .find(|g| g.id != group_id)
        .map(|g| g.id.clone())
        .ok_or_else(|| "No hay grupo alternativo.".to_string())?;
    state.groups.retain(|g| g.id != group_id);
    for d in &mut state.devices {
        if d.group_id == group_id {
            d.group_id = fallback_id.clone();
        }
    }
    Ok(())
}

#[allow(dead_code)]
pub fn poll_group(state: &mut AppState, group_id: &str, rng: &mut Rng) -> (usize, Vec<NetworkEvent>) {
    let ids: Vec<String> = state
        .devices
        .iter()
        .filter(|d| d.group_id == group_id)
        .map(|d| d.id.clone())
        .collect();
    let mut all_events = Vec::new();
    for id in &ids {
        all_events.extend(run_poll_cycle(state, Some(id), rng));
    }
    (ids.len(), all_events)
}

#[allow(dead_code)]
pub fn set_group_paused(state: &mut AppState, group_id: &str, paused: bool) {
    for d in &mut state.devices {
        if d.group_id == group_id {
            d.paused = paused;
            if paused {
                d.status = DeviceStatus::Paused;
            } else if let Some(last) = d.history.last().cloned() {
                d.status = evaluate_status(d, &last);
            }
        }
    }
}

#[allow(dead_code)]
pub fn assign_profile_to_group(
    state: &mut AppState,
    group_id: &str,
    profile_id: &str,
) -> Result<usize, String> {
    if !state.credential_profiles.iter().any(|p| p.id == profile_id) {
        return Err("El perfil seleccionado no existe.".to_string());
    }
    let mut count = 0usize;
    for d in &mut state.devices {
        if d.group_id == group_id {
            d.credential_mode = CredentialMode::Shared;
            d.credential_profile_id = Some(profile_id.to_string());
            count += 1;
        }
    }
    Ok(count)
}

pub fn add_credential_profile(
    state: &mut AppState,
    secrets: &mut SessionSecrets,
    name: &str,
    username: &str,
    notes: &str,
    session_password: Option<&str>,
) -> Result<String, String> {
    if name.trim().is_empty() || username.trim().is_empty() {
        return Err("Nombre y usuario son obligatorios.".to_string());
    }
    let id = format!("cred-{}", now_ms());
    state.credential_profiles.push(CredentialProfile {
        id: id.clone(),
        name: name.trim().to_string(),
        username: username.trim().to_string(),
        notes: notes.trim().to_string(),
    });
    secrets.set_profile_secret(&id, session_password);
    Ok(id)
}

pub fn update_credential_profile(
    state: &mut AppState,
    secrets: &mut SessionSecrets,
    profile_id: &str,
    name: &str,
    username: &str,
    notes: &str,
    session_password: Option<&str>,
) -> Result<(), String> {
    if name.trim().is_empty() || username.trim().is_empty() {
        return Err("Nombre y usuario son obligatorios.".to_string());
    }
    let profile = state
        .credential_profiles
        .iter_mut()
        .find(|p| p.id == profile_id)
        .ok_or_else(|| "Perfil no encontrado.".to_string())?;
    profile.name = name.trim().to_string();
    profile.username = username.trim().to_string();
    profile.notes = notes.trim().to_string();
    // Si la contraseña viene vacía, conserva el secreto actual en sesión.
    if let Some(pwd) = session_password {
        if !pwd.is_empty() {
            secrets.set_profile_secret(profile_id, Some(pwd));
        }
    }
    Ok(())
}

pub fn delete_credential_profile(
    state: &mut AppState,
    secrets: &mut SessionSecrets,
    profile_id: &str,
) {
    state.credential_profiles.retain(|p| p.id != profile_id);
    for d in &mut state.devices {
        if d.credential_mode == CredentialMode::Shared
            && d.credential_profile_id.as_deref() == Some(profile_id)
        {
            d.credential_mode = CredentialMode::None;
            d.credential_profile_id = None;
        }
    }
    secrets.remove_profile_secret(profile_id);
}

pub fn mark_all_events_read(state: &mut AppState) {
    for e in &mut state.events {
        e.read = true;
    }
}

pub fn clear_events(state: &mut AppState) {
    state.events.clear();
}

// -----------------------------------------------------------------------------
// Generación de rutas vectoriales (Path SVG) para Slint
// -----------------------------------------------------------------------------

pub fn build_line_path_commands(
    samples: &[LatencySample],
    use_internet: bool,
    width: f32,
    height: f32,
    max_ms: f64,
) -> String {
    if samples.is_empty() {
        return String::new();
    }
    let n = samples.len().max(2) as f32;
    let pad = 2.0_f32;
    let usable_h = (height - pad * 2.0).max(4.0);
    let ceil = max_ms.max(10.0) as f32;
    let mut cmds = String::new();
    let mut pen_down = false;

    for (i, s) in samples.iter().enumerate() {
        let val = if use_internet { s.internet_ms } else { s.local_ms };
        match val {
            Some(ms) => {
                let x = (i as f32 / (n - 1.0)) * width;
                let norm = (ms as f32 / ceil).clamp(0.0, 1.0);
                let y = pad + usable_h * (1.0 - norm);
                if !pen_down {
                    cmds.push_str(&format!("M {:.1} {:.1} ", x, y));
                    pen_down = true;
                } else {
                    cmds.push_str(&format!("L {:.1} {:.1} ", x, y));
                }
            }
            None => {
                pen_down = false;
            }
        }
    }
    cmds.trim().to_string()
}

pub fn build_dashed_line_path_commands(
    samples: &[LatencySample],
    use_internet: bool,
    width: f32,
    height: f32,
    max_ms: f64,
    dash_px: f32,
    gap_px: f32,
) -> String {
    if samples.len() < 2 {
        return String::new();
    }
    let n = samples.len() as f32;
    let pad = 2.0_f32;
    let usable_h = (height - pad * 2.0).max(4.0);
    let ceil = max_ms.max(10.0) as f32;
    let mut cmds = String::new();

    let mut prev_pt: Option<(f32, f32)> = None;
    let mut carry = 0.0_f32;
    let cycle = (dash_px + gap_px).max(2.0);

    for (i, s) in samples.iter().enumerate() {
        let val = if use_internet { s.internet_ms } else { s.local_ms };
        match val {
            Some(ms) => {
                let x = (i as f32 / (n - 1.0)) * width;
                let norm = (ms as f32 / ceil).clamp(0.0, 1.0);
                let y = pad + usable_h * (1.0 - norm);
                if let Some((px, py)) = prev_pt {
                    let dx = x - px;
                    let dy = y - py;
                    let seg_len = (dx * dx + dy * dy).sqrt();
                    if seg_len > 0.001 {
                        let mut dist = 0.0_f32;
                        while dist < seg_len {
                            let phase = (carry + dist) % cycle;
                            let draw = phase < dash_px;
                            let step = if draw {
                                (dash_px - phase).min(seg_len - dist)
                            } else {
                                (cycle - phase).min(seg_len - dist)
                            };
                            if draw && step > 0.1 {
                                let t0 = dist / seg_len;
                                let t1 = (dist + step) / seg_len;
                                cmds.push_str(&format!(
                                    "M {:.1} {:.1} L {:.1} {:.1} ",
                                    px + dx * t0,
                                    py + dy * t0,
                                    px + dx * t1,
                                    py + dy * t1
                                ));
                            }
                            dist += step.max(0.25);
                        }
                        carry = (carry + seg_len) % cycle;
                    }
                }
                prev_pt = Some((x, y));
            }
            None => {
                prev_pt = None;
                carry = 0.0;
            }
        }
    }
    cmds.trim().to_string()
}

/// Genera rectángulos verticales para barras de pérdida de paquetes en el gráfico.
pub fn build_loss_bars_path(
    samples: &[LatencySample],
    width: f32,
    height: f32,
    bar_max_h: f32,
) -> String {
    if samples.is_empty() {
        return String::new();
    }
    let n = samples.len().max(2) as f32;
    let bar_w = (width / n * 0.52).clamp(1.6, 5.0);
    let mut cmds = String::new();
    for (i, s) in samples.iter().enumerate() {
        if s.packet_loss_pct > 0.0 {
            let x_center = (i as f32 / (n - 1.0)) * width;
            let x0 = (x_center - bar_w * 0.5).max(0.0);
            let x1 = (x_center + bar_w * 0.5).min(width);
            let frac = (s.packet_loss_pct as f32 / 100.0).clamp(0.18, 1.0);
            let bh = (frac * bar_max_h).max(2.5);
            let y0 = (height - bh).max(0.0);
            cmds.push_str(&format!(
                "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1} Z ",
                x0, height, x0, y0, x1, y0, x1, height
            ));
        }
    }
    cmds.trim().to_string()
}

/// Genera una curva Bézier cúbica en segmentos discontinuos para enlaces caídos en topología.
pub fn build_dashed_bezier_commands(x1: f32, y1: f32, x2: f32, y2: f32) -> String {
    let my = (y1 + y2) * 0.5;
    let steps = 18usize;
    let mut cmds = String::new();
    for i in 0..steps {
        if i % 2 == 1 {
            continue;
        }
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let sample = |t: f32| -> (f32, f32) {
            let u = 1.0 - t;
            let x = u * u * u * x1 + 3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t * x2;
            let y = u * u * u * y1 + 3.0 * u * u * t * my + 3.0 * u * t * t * my + t * t * t * y2;
            (x, y)
        };
        let (ax, ay) = sample(t0);
        let (bx, by) = sample(t1);
        cmds.push_str(&format!("M {:.1} {:.1} L {:.1} {:.1} ", ax, ay, bx, by));
    }
    cmds.trim().to_string()
}

pub fn build_detailed_chart_meta(
    samples: &[LatencySample],
    show_wan: bool,
    warn_local: f64,
    warn_wan: f64,
) -> (f64, String, String, String, String, String, String) {
    let mut max = if show_wan { warn_wan.max(30.0) } else { warn_local.max(30.0) };
    for s in samples {
        if let Some(l) = s.local_ms {
            if l > max {
                max = l;
            }
        }
        if show_wan {
            if let Some(w) = s.internet_ms {
                if w > max {
                    max = w;
                }
            }
        }
    }
    let ceil = (max * 1.15).ceil().max(20.0);
    let mid_label = format!("{:.0} ms", (ceil * 0.5).round());
    let max_label = format!("{:.0} ms", ceil);
    let first_t = samples.first().map(|s| format_clock_time(s.ts)).unwrap_or_default();
    let mid_t = if samples.len() >= 2 {
        format_clock_time(samples[samples.len() / 2].ts)
    } else {
        String::new()
    };
    let last_t = samples.last().map(|s| format_clock_time(s.ts)).unwrap_or_default();
    let count_text = format!("{} muestras", samples.len());
    (ceil, mid_label, max_label, first_t, mid_t, last_t, count_text)
}

pub fn history_max_ms(samples: &[LatencySample]) -> f64 {
    let mut max = 30.0_f64;
    for s in samples {
        if let Some(l) = s.local_ms {
            if l > max {
                max = l;
            }
        }
        if let Some(w) = s.internet_ms {
            if w > max {
                max = w;
            }
        }
    }
    (max * 1.15).ceil()
}

// -----------------------------------------------------------------------------
// Layout jerárquico de topología
// -----------------------------------------------------------------------------

pub fn compute_topology_layout(devices: &[NetworkDevice]) -> TopologyLayout {
    if devices.is_empty() {
        return TopologyLayout {
            width: 900.0,
            height: 460.0,
            nodes: Vec::new(),
            edges: Vec::new(),
        };
    }

    let id_set: HashSet<&str> = devices.iter().map(|d| d.id.as_str()).collect();
    let mut depth_map: HashMap<String, usize> = HashMap::new();

    for d in devices {
        let mut depth = 0usize;
        let mut cur = d.parent_id.as_deref();
        let mut visited = HashSet::new();
        visited.insert(d.id.as_str());
        while let Some(pid) = cur {
            if !id_set.contains(pid) || visited.contains(pid) {
                break;
            }
            visited.insert(pid);
            depth += 1;
            cur = devices
                .iter()
                .find(|x| x.id == pid)
                .and_then(|x| x.parent_id.as_deref());
        }
        depth_map.insert(d.id.clone(), depth);
    }

    let max_level = *depth_map.values().max().unwrap_or(&0);
    let mut levels: Vec<Vec<&NetworkDevice>> = vec![Vec::new(); max_level + 1];
    for d in devices {
        let lvl = *depth_map.get(&d.id).unwrap_or(&0);
        levels[lvl].push(d);
    }

    let width = 960.0_f32;
    let level_gap = 122.0_f32;
    let top_pad = 60.0_f32;
    let height = (top_pad * 2.0 + (max_level as f32) * level_gap).max(460.0);

    let mut nodes = Vec::new();
    let mut pos_map: HashMap<String, (f32, f32)> = HashMap::new();

    for (lvl, items) in levels.iter().enumerate() {
        let count = items.len();
        let y = top_pad + (lvl as f32) * level_gap;
        for (idx, d) in items.iter().enumerate() {
            let x = if count == 1 {
                width * 0.5
            } else {
                let usable = (width - 24.0).max(1.0);
                let slot = usable / (count as f32);
                12.0 + slot * (idx as f32 + 0.5)
            };
            pos_map.insert(d.id.clone(), (x, y));
            nodes.push(TopologyNodeLayout {
                device_id: d.id.clone(),
                name: d.name.clone(),
                host: d.host.clone(),
                device_type: d.device_type,
                status: d.status,
                local_ms_label: format_ms(d.metrics.local_ms),
                internet_ms_label: if d.supports_internet_ping {
                    format_ms(d.metrics.internet_ms)
                } else {
                    "—".to_string()
                },
                x,
                y,
                level: lvl,
            });
        }
    }

    let mut edges = Vec::new();
    for d in devices {
        if let Some(pid) = &d.parent_id {
            if let (Some(&(x1, y1)), Some(&(x2, y2))) = (pos_map.get(pid), pos_map.get(&d.id)) {
                edges.push(TopologyEdgeLayout {
                    x1,
                    y1: y1 + 26.0,
                    x2,
                    y2: y2 - 26.0,
                    status: d.status,
                    latency_label: format_ms(d.metrics.local_ms),
                });
            }
        }
    }

    TopologyLayout {
        width,
        height,
        nodes,
        edges,
    }
}

// -----------------------------------------------------------------------------
// Intérprete SSH simulado
// -----------------------------------------------------------------------------

pub fn get_quick_commands(device: &NetworkDevice) -> Vec<String> {
    match device.device_type {
        DeviceType::Mikrotik | DeviceType::Switch => vec![
            format!("/ping {} count=4", device.internet_target),
            "/system resource print".to_string(),
            "/interface print".to_string(),
            "help".to_string(),
        ],
        DeviceType::Ubnt | DeviceType::ApWifi => vec![
            format!("ping -c 4 {}", device.internet_target),
            "mca-status".to_string(),
            "uptime".to_string(),
            "help".to_string(),
        ],
        DeviceType::Wan | DeviceType::Pc => vec![
            format!("ping -c 4 {}", device.internet_target),
            format!("traceroute {}", device.internet_target),
            "uptime".to_string(),
            "help".to_string(),
        ],
    }
}

pub fn get_terminal_prompt(device: &NetworkDevice, cred: &EffectiveCredential) -> String {
    let user = if cred.username.is_empty() {
        "demo"
    } else {
        cred.username.as_str()
    };
    match device.device_type {
        DeviceType::Mikrotik | DeviceType::Switch => format!("[{}@{}] >", user, device.name),
        _ => format!("{}@{}:~$", user, device.host),
    }
}

pub fn execute_terminal_command(device: &NetworkDevice, raw_cmd: &str) -> Vec<TerminalLine> {
    let cmd = raw_cmd.trim();
    let lower = cmd.to_lowercase();
    let ts = now_ms();
    let mut lines = Vec::new();

    if lower == "help" {
        lines.push(TerminalLine {
            id: format!("term-{}-h", ts),
            kind: TerminalLineKind::Info,
            text: "Comandos simulados: ping, /ping, /system resource print, /interface print, mca-status, traceroute, uptime, clear".into(),
            ts,
        });
        return lines;
    }

    if lower.starts_with("ping") || lower.starts_with("/ping") {
        let target = if device.internet_target.is_empty() {
            "1.1.1.1"
        } else {
            device.internet_target.as_str()
        };
        if device.fault_mode == FaultMode::Offline {
            lines.push(TerminalLine {
                id: format!("term-{}-e", ts),
                kind: TerminalLineKind::Error,
                text: format!("Sin respuesta desde {} ({}): tiempo agotado (100% pérdida).", device.host, target),
                ts,
            });
        } else {
            let ms = device.metrics.internet_ms.or(device.metrics.local_ms).unwrap_or(31.4);
            lines.push(TerminalLine {
                id: format!("term-{}-p", ts),
                kind: TerminalLineKind::Success,
                text: format!(
                    "PING {} desde {}\nseq=0 size=56 ttl=57 time={:.1} ms\nseq=1 size=56 ttl=57 time={:.1} ms\nseq=2 size=56 ttl=57 time={:.1} ms\nseq=3 size=56 ttl=57 time={:.1} ms\n4 enviados, {} pérdida.",
                    target,
                    device.host,
                    ms,
                    ms + 0.4,
                    (ms - 0.3).max(0.5),
                    ms + 0.9,
                    format!("{:.0}%", device.metrics.packet_loss_pct)
                ),
                ts,
            });
        }
        return lines;
    }

    if lower.contains("system resource") {
        lines.push(TerminalLine {
            id: format!("term-{}-r", ts),
            kind: TerminalLineKind::Output,
            text: format!(
                "uptime: {}\nversion: {}\ncpu-load: {}%\nboard-name: {}",
                device.metrics.uptime_text,
                device.firmware,
                device.metrics.cpu_pct.unwrap_or(14),
                device.model
            ),
            ts,
        });
        return lines;
    }

    if lower.contains("interface print") {
        lines.push(TerminalLine {
            id: format!("term-{}-i", ts),
            kind: TerminalLineKind::Output,
            text: "0 R  ether1-WAN     mtu=1500  1Gbps-full\n1 RS ether2-LAN     mtu=1500  1Gbps-full\n2 RS sfp-sfpplus1   mtu=1500  10Gbps-full".into(),
            ts,
        });
        return lines;
    }

    if lower == "mca-status" {
        lines.push(TerminalLine {
            id: format!("term-{}-m", ts),
            kind: TerminalLineKind::Output,
            text: format!(
                "deviceName={}\ndeviceIp={}\nplatform={}\nfirmware={}\nsignal={}\nccq={}\nuptime={}",
                device.name,
                device.host,
                device.model,
                device.firmware,
                if device.fault_mode == FaultMode::HighLatency { -76 } else { -58 },
                if device.fault_mode == FaultMode::HighLatency { 78 } else { 98 },
                device.metrics.uptime_text
            ),
            ts,
        });
        return lines;
    }

    if lower.starts_with("traceroute") {
        let target = if device.internet_target.is_empty() { "1.1.1.1" } else { &device.internet_target };
        let h1 = device.metrics.local_ms.unwrap_or(1.4);
        let h3 = device.metrics.internet_ms.unwrap_or(32.5);
        lines.push(TerminalLine {
            id: format!("term-{}-t", ts),
            kind: TerminalLineKind::Output,
            text: format!(
                "traceroute to {}, 30 hops max\n 1  192.168.88.1 (Gateway)   {:.1} ms\n 2  10.240.0.1 (ISP-BRAS)    {:.1} ms\n 3  172.16.254.18 (Core-IX)  {:.1} ms\n 4  {}                        {:.1} ms",
                target,
                h1,
                h3 * 0.45,
                h3 * 0.82,
                target,
                h3
            ),
            ts,
        });
        return lines;
    }

    if lower == "uptime" {
        lines.push(TerminalLine {
            id: format!("term-{}-u", ts),
            kind: TerminalLineKind::Output,
            text: format!("up {},  load average: 0.14, 0.19, 0.16", device.metrics.uptime_text),
            ts,
        });
        return lines;
    }

    lines.push(TerminalLine {
        id: format!("term-{}-unk", ts),
        kind: TerminalLineKind::Error,
        text: format!("Comando no reconocido en modo simulación: \"{}\". Escribe \"help\".", cmd),
        ts,
    });
    lines
}

// -----------------------------------------------------------------------------
// Persistencia local JSON (estrictamente sin contraseñas)
// -----------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SerializableExport {
    app: String,
    schema_version: u32,
    devices: Vec<NetworkDevice>,
    groups: Vec<DeviceGroup>,
    credential_profiles: Vec<CredentialProfile>,
    events: Vec<NetworkEvent>,
    settings: AppSettings,
}

pub fn state_file_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("LagPing").join("state.json");
        }
    }
    PathBuf::from("lagping_state.json")
}

pub fn build_export_json(state: &AppState) -> Result<String, String> {
    let payload = SerializableExport {
        app: APP_BRAND_NAME.to_string(),
        schema_version: SCHEMA_VERSION,
        devices: state.devices.clone(),
        groups: state.groups.clone(),
        credential_profiles: state.credential_profiles.clone(),
        events: state.events.clone(),
        settings: state.settings.clone(),
    };
    serde_json::to_string_pretty(&payload).map_err(|e| format!("Error al serializar JSON: {}", e))
}

pub fn parse_import_json(raw: &str) -> Result<AppState, String> {
    let parsed: SerializableExport =
        serde_json::from_str(raw).map_err(|e| format!("JSON inválido: {}", e))?;
    if parsed.groups.is_empty() {
        return Err("El archivo debe incluir al menos un grupo.".to_string());
    }
    Ok(AppState {
        schema_version: SCHEMA_VERSION,
        devices: parsed.devices,
        groups: parsed.groups,
        credential_profiles: parsed.credential_profiles,
        events: parsed.events,
        settings: parsed.settings,
    })
}

pub fn load_state() -> AppState {
    let path = state_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(st) = parse_import_json(&raw) {
            return st;
        }
    }
    let mut initial = create_initial_state();
    initial.settings.simulation_mode = false;
    initial.events.clear();
    clear_metrics_for_real_mode(&mut initial);
    initial
}

pub fn save_state(state: &AppState) {
    let path = state_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = build_export_json(state) {
        let _ = fs::write(path, json);
    }
}

// -----------------------------------------------------------------------------
// Pruebas unitarias automáticas (ejecutadas en GitHub Actions con `cargo test`)
// -----------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_state_matches_demo_seed() {
        let st = create_initial_state();
        assert_eq!(st.devices.len(), 9);
        assert_eq!(st.groups.len(), 4);
        assert_eq!(st.credential_profiles.len(), 2);
        assert!(st.events.len() >= 4);
    }

    #[test]
    fn summary_counts_and_unread_events() {
        let st = create_initial_state();
        let sum = compute_dashboard_summary(&st);
        assert_eq!(sum.total, 9);
        assert_eq!(sum.offline, 1);
        assert_eq!(sum.degraded, 1);
        assert_eq!(sum.unread_events, 2);
        assert!(sum.avg_local_ms.is_some());
        assert!(sum.avg_internet_ms.is_some());
    }

    #[test]
    fn filter_by_search_and_group() {
        let st = create_initial_state();
        let mut filter = DeviceFilter::default();
        filter.search = "mikrotik".into();
        let found = filter_devices(&st.devices, &st.groups, &filter);
        assert!(!found.is_empty());
        assert!(found.iter().any(|d| d.id == "dev-mk-core"));

        let mut f2 = DeviceFilter::default();
        f2.group_id = "grp-wisp".into();
        assert_eq!(filter_devices(&st.devices, &st.groups, &f2).len(), 2);
    }

    #[test]
    fn passwords_never_exported_in_json() {
        let st = create_initial_state();
        let mut secrets = SessionSecrets::default();
        secrets.set_profile_secret("cred-mikrotik", Some("SUPER_SECRETO_123"));
        secrets.set_device_secret("dev-srv-backup", Some("CLAVE_UNICA_XYZ"));

        let json = build_export_json(&st).expect("serialización");
        assert!(!json.contains("SUPER_SECRETO_123"));
        assert!(!json.contains("CLAVE_UNICA_XYZ"));

        let restored = parse_import_json(&json).expect("importación");
        assert_eq!(restored.devices.len(), st.devices.len());
        assert_eq!(restored.groups.len(), st.groups.len());
    }

    #[test]
    fn fault_mode_and_recovery_generate_events() {
        let mut st = create_initial_state();
        let mut rng = Rng::new(42);
        let evs = set_device_fault_mode(&mut st, "dev-mk-core", FaultMode::Offline, &mut rng);
        assert!(!evs.is_empty());
        assert_eq!(evs[0].severity, EventSeverity::Critical);
        let mk = st.devices.iter().find(|d| d.id == "dev-mk-core").unwrap();
        assert_eq!(get_diagnosis_label(mk).as_deref(), Some("Fallo LAN / enlace"));

        let rec = set_device_fault_mode(&mut st, "dev-mk-core", FaultMode::None, &mut rng);
        assert!(!rec.is_empty());
        assert_eq!(rec[0].severity, EventSeverity::Recovery);
    }

    #[test]
    fn topology_layout_has_edges_and_levels() {
        let st = create_initial_state();
        let layout = compute_topology_layout(&st.devices);
        assert_eq!(layout.nodes.len(), 9);
        assert_eq!(layout.edges.len(), 8);
    }

    #[test]
    fn terminal_commands_respond_cleanly() {
        let st = create_initial_state();
        let mk = st.devices.iter().find(|d| d.id == "dev-mk-core").unwrap();
        let out = execute_terminal_command(mk, "/system resource print");
        assert_eq!(out.len(), 1);
        assert!(out[0].text.contains("uptime:"));
    }

    #[test]
    fn group_batch_pause_and_profile_assign() {
        let mut st = create_initial_state();
        set_group_paused(&mut st, "grp-hosts", true);
        assert!(st
            .devices
            .iter()
            .filter(|d| d.group_id == "grp-hosts")
            .all(|d| d.paused && d.status == DeviceStatus::Paused));

        let updated = assign_profile_to_group(&mut st, "grp-hosts", "cred-mikrotik").unwrap();
        assert_eq!(updated, 2);
    }

    #[test]
    fn sparkline_path_commands_valid() {
        let st = create_initial_state();
        let mk = st.devices.iter().find(|d| d.id == "dev-mk-core").unwrap();
        let cmds = build_line_path_commands(&mk.history, false, 180.0, 44.0, history_max_ms(&mk.history));
        assert!(cmds.starts_with('M'));
        assert!(cmds.contains('L'));
        let dashed = build_dashed_line_path_commands(&mk.history, true, 180.0, 44.0, history_max_ms(&mk.history), 4.0, 3.0);
        assert!(dashed.starts_with('M'));
    }

    #[test]
    fn accent_with_system_rgb_computes_contrast() {
        let acc_dark = resolve_accent_with_system(AccentPresetId::Auto, ThemeMode::Dark, Some((255, 140, 0)));
        assert_eq!(acc_dark.label, "Automático (Windows)");
        assert!(acc_dark.hex.starts_with('#'));
        assert_eq!(acc_dark.hex.len(), 7);
        let acc_light = resolve_accent_with_system(AccentPresetId::Auto, ThemeMode::Light, Some((255, 220, 40)));
        assert_eq!(acc_light.contrast_hex, "#ffffff");
    }

    #[test]
    fn rename_group_and_update_profile_preserves_secret() {
        let mut st = create_initial_state();
        let mut secrets = SessionSecrets::default();
        secrets.set_profile_secret("cred-mikrotik", Some("CLAVE_INICIAL"));

        rename_group(&mut st, "grp-core", "Núcleo Principal").unwrap();
        assert_eq!(st.groups.iter().find(|g| g.id == "grp-core").unwrap().name, "Núcleo Principal");

        update_credential_profile(
            &mut st,
            &mut secrets,
            "cred-mikrotik",
            "RouterOS Editado",
            "admin_ro",
            "Solo lectura actualizado",
            Some(""),
        )
        .unwrap();
        assert!(secrets.has_profile_secret("cred-mikrotik"));
        assert_eq!(
            st.credential_profiles.iter().find(|p| p.id == "cred-mikrotik").unwrap().username,
            "admin_ro"
        );
    }

    #[test]
    fn loss_bars_and_dashed_bezier_and_toast_prune() {
        let st = create_initial_state();
        let patio = st.devices.iter().find(|d| d.id == "dev-ap-patio").unwrap();
        let bars = build_loss_bars_path(&patio.history, 240.0, 56.0, 14.0);
        assert!(bars.contains('Z'));

        let bez = build_dashed_bezier_commands(100.0, 80.0, 220.0, 200.0);
        assert!(bez.starts_with('M'));
        assert!(bez.contains('L'));

        let mut toasts = vec![
            crate::models::ToastMessage {
                id: "t1".into(),
                severity: EventSeverity::Info,
                title: "Vieja".into(),
                detail: "".into(),
                expires_at_ms: 1000,
            },
            crate::models::ToastMessage {
                id: "t2".into(),
                severity: EventSeverity::Warning,
                title: "Activa".into(),
                detail: "".into(),
                expires_at_ms: 5000,
            },
        ];
        assert!(prune_expired_toasts(&mut toasts, 2000));
        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].id, "t2");
    }

    #[test]
    fn real_mode_probe_leaves_wan_empty_and_avoids_false_wan_diagnosis() {
        let mut st = create_initial_state();
        st.settings.simulation_mode = false;
        clear_metrics_for_real_mode(&mut st);

        let now = now_ms();
        let results = vec![
            ProbeResult {
                device_id: "dev-mk-core".into(),
                local_ms: Some(2.4),
                jitter_ms: 0.6,
                packet_loss_pct: 0.0,
                method: ProbeMethod::Icmp,
                ts: now,
            },
            ProbeResult {
                device_id: "dev-ap-patio".into(),
                local_ms: None,
                jitter_ms: 0.0,
                packet_loss_pct: 100.0,
                method: ProbeMethod::None,
                ts: now,
            },
        ];
        let evs = apply_probe_results(&mut st, &results);
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].severity, EventSeverity::Critical);

        let mk = st.devices.iter().find(|d| d.id == "dev-mk-core").unwrap();
        assert_eq!(mk.status, DeviceStatus::Online);
        assert_eq!(mk.metrics.local_ms, Some(2.4));
        assert_eq!(mk.metrics.internet_ms, None);
        assert_eq!(mk.metrics.cpu_pct, None);
        assert_eq!(get_diagnosis_label_for_mode(mk, false), None);

        let patio = st.devices.iter().find(|d| d.id == "dev-ap-patio").unwrap();
        assert_eq!(patio.status, DeviceStatus::Offline);
        assert_eq!(patio.metrics.packet_loss_pct, 100.0);
    }
}
