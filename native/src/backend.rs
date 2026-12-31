use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::models::{
    AccentPresetId, AppSettings, AppState, CardColumnsOption, CardSizeOption, CredentialMode,
    CredentialProfile, DashboardSummary, DashboardViewMode, DeviceFilter, DeviceFormInput,
    DeviceGroup, DeviceMetrics, DeviceStatus, DeviceType, EffectiveCredential,
    ElementCapabilities, EventSeverity, ExternalCheckStatus, FaultMode, LatencySample,
    NetworkDevice, NetworkEvent, ProbeMethod, ProbeResult, ProtocolType, ResolvedAccent,
    SidebarMode, SshCredentials, SshMetricsResult, TerminalLine, TerminalLineKind, TextSizeOption,
    ThemeMode, TopologyEdgeLayout, TopologyLayout, TopologyNodeLayout, WindowMaterial,
};

pub const APP_BRAND_NAME: &str = "LagPing";
pub const SCHEMA_VERSION: u32 = 2;
pub const INTERNET_TARGET_OPTIONS: &[&str] = &["1.1.1.1", "8.8.8.8", "9.9.9.9", "208.67.222.222"];
const MAX_HISTORY_SAMPLES: usize = 36;
const MAX_EVENTS: usize = 160;

// -----------------------------------------------------------------------------
// Almacén volátil en memoria de sesión para contraseñas SSH / API.
// Nunca se serializa ni escribe en disco.
// -----------------------------------------------------------------------------

const MAX_IMPORT_BYTES: usize = 10 * 1024 * 1024;
static ID_COUNTER: AtomicU64 = AtomicU64::new(1);

pub fn next_id(prefix: &str) -> String {
    let seq = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{}-{}-{}", prefix, now_ms(), seq)
}

#[derive(Default)]
pub struct SessionSecrets {
    profiles: HashMap<String, Zeroizing<String>>,
    devices: HashMap<String, Zeroizing<String>>,
}

impl SessionSecrets {
    pub fn set_profile_secret(&mut self, profile_id: &str, secret: Option<&str>) {
        if let Some(s) = secret {
            if !s.is_empty() {
                self.profiles
                    .insert(profile_id.to_string(), Zeroizing::new(s.to_string()));
            }
        }
    }

    pub fn has_profile_secret(&self, profile_id: &str) -> bool {
        self.profiles.contains_key(profile_id)
    }

    pub fn get_profile_secret(&self, profile_id: &str) -> Option<Zeroizing<String>> {
        self.profiles.get(profile_id).cloned()
    }

    pub fn remove_profile_secret(&mut self, profile_id: &str) {
        self.profiles.remove(profile_id);
    }

    pub fn set_device_secret(&mut self, device_id: &str, secret: Option<&str>) {
        if let Some(s) = secret {
            if !s.is_empty() {
                self.devices
                    .insert(device_id.to_string(), Zeroizing::new(s.to_string()));
            }
        }
    }

    pub fn has_device_secret(&self, device_id: &str) -> bool {
        self.devices.contains_key(device_id)
    }

    pub fn get_device_secret(&self, device_id: &str) -> Option<Zeroizing<String>> {
        self.devices.get(device_id).cloned()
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

const PROTOCOLS_ICMP_ONLY: &[ProtocolType] = &[ProtocolType::Icmp];
const PROTOCOLS_ICMP_SSH: &[ProtocolType] = &[ProtocolType::Icmp, ProtocolType::Ssh];
const PROTOCOLS_MIKROTIK: &[ProtocolType] = &[
    ProtocolType::Icmp,
    ProtocolType::Ssh,
    ProtocolType::ApiMikrotik,
];
const PROTOCOLS_UBNT: &[ProtocolType] = &[
    ProtocolType::Icmp,
    ProtocolType::Ssh,
    ProtocolType::ApiUbnt,
];

/// Orden oficial agrupado para selectores de tipo de elemento.
pub const ALL_DEVICE_TYPES_GROUPED: &[DeviceType] = &[
    DeviceType::Mikrotik,
    DeviceType::Ubnt,
    DeviceType::ApWifi,
    DeviceType::WifiClient,
    DeviceType::Switch,
    DeviceType::Pc,
    DeviceType::IpTarget,
    DeviceType::DomainTarget,
    DeviceType::Wan,
];

/// Matriz centralizada de capacidades reales por tipo de elemento.
pub fn element_capabilities(t: DeviceType) -> ElementCapabilities {
    match t {
        DeviceType::Mikrotik => ElementCapabilities {
            category_label: "Equipos y dispositivos",
            allowed_protocols: PROTOCOLS_MIKROTIK,
            default_protocol: ProtocolType::Ssh,
            supports_credentials: true,
            supports_ssh_terminal: true,
            supports_remote_ping: true,
            supports_outbound_interface: true,
            is_domain_target: false,
            is_wan_connection: false,
            local_label: "Latencia local",
            local_loss_label: "Pérdida local",
        },
        DeviceType::Ubnt => ElementCapabilities {
            category_label: "Equipos y dispositivos",
            allowed_protocols: PROTOCOLS_UBNT,
            default_protocol: ProtocolType::ApiUbnt,
            supports_credentials: true,
            supports_ssh_terminal: true,
            supports_remote_ping: true,
            supports_outbound_interface: false,
            is_domain_target: false,
            is_wan_connection: false,
            local_label: "Latencia local",
            local_loss_label: "Pérdida local",
        },
        DeviceType::ApWifi => ElementCapabilities {
            category_label: "Equipos y dispositivos",
            allowed_protocols: PROTOCOLS_ICMP_SSH,
            default_protocol: ProtocolType::Ssh,
            supports_credentials: true,
            supports_ssh_terminal: true,
            supports_remote_ping: false,
            supports_outbound_interface: false,
            is_domain_target: false,
            is_wan_connection: false,
            local_label: "Latencia local",
            local_loss_label: "Pérdida local",
        },
        DeviceType::WifiClient => ElementCapabilities {
            category_label: "Equipos y dispositivos",
            allowed_protocols: PROTOCOLS_ICMP_ONLY,
            default_protocol: ProtocolType::Icmp,
            supports_credentials: false,
            supports_ssh_terminal: false,
            supports_remote_ping: false,
            supports_outbound_interface: false,
            is_domain_target: false,
            is_wan_connection: false,
            local_label: "Latencia local",
            local_loss_label: "Pérdida local",
        },
        DeviceType::Switch => ElementCapabilities {
            category_label: "Equipos y dispositivos",
            allowed_protocols: PROTOCOLS_MIKROTIK,
            default_protocol: ProtocolType::Ssh,
            supports_credentials: true,
            supports_ssh_terminal: true,
            supports_remote_ping: false,
            supports_outbound_interface: false,
            is_domain_target: false,
            is_wan_connection: false,
            local_label: "Latencia local",
            local_loss_label: "Pérdida local",
        },
        DeviceType::Pc => ElementCapabilities {
            category_label: "Equipos y dispositivos",
            allowed_protocols: PROTOCOLS_ICMP_SSH,
            default_protocol: ProtocolType::Icmp,
            supports_credentials: true,
            supports_ssh_terminal: true,
            supports_remote_ping: false,
            supports_outbound_interface: false,
            is_domain_target: false,
            is_wan_connection: false,
            local_label: "Latencia local",
            local_loss_label: "Pérdida local",
        },
        DeviceType::IpTarget => ElementCapabilities {
            category_label: "Destinos y conectividad",
            allowed_protocols: PROTOCOLS_ICMP_ONLY,
            default_protocol: ProtocolType::Icmp,
            supports_credentials: false,
            supports_ssh_terminal: false,
            supports_remote_ping: false,
            supports_outbound_interface: false,
            is_domain_target: false,
            is_wan_connection: false,
            local_label: "Latencia local",
            local_loss_label: "Pérdida local",
        },
        DeviceType::DomainTarget => ElementCapabilities {
            category_label: "Destinos y conectividad",
            allowed_protocols: PROTOCOLS_ICMP_ONLY,
            default_protocol: ProtocolType::Icmp,
            supports_credentials: false,
            supports_ssh_terminal: false,
            supports_remote_ping: false,
            supports_outbound_interface: false,
            is_domain_target: true,
            is_wan_connection: false,
            local_label: "Latencia local",
            local_loss_label: "Pérdida local",
        },
        DeviceType::Wan => ElementCapabilities {
            category_label: "Destinos y conectividad",
            allowed_protocols: PROTOCOLS_ICMP_ONLY,
            default_protocol: ProtocolType::Icmp,
            supports_credentials: false,
            supports_ssh_terminal: false,
            supports_remote_ping: false,
            supports_outbound_interface: false,
            is_domain_target: false,
            is_wan_connection: true,
            local_label: "Latencia",
            local_loss_label: "Pérdida",
        },
    }
}

pub fn effective_remote_ping_enabled(device: &NetworkDevice) -> bool {
    element_capabilities(device.device_type).supports_remote_ping && device.supports_internet_ping
}

pub fn outbound_interface_label(id: &str) -> String {
    match id.trim() {
        "" | "default" => "Ruta predeterminada".to_string(),
        other => other.to_string(),
    }
}

pub fn external_status_key(s: ExternalCheckStatus) -> &'static str {
    match s {
        ExternalCheckStatus::Disabled => "disabled",
        ExternalCheckStatus::Unavailable => "unavailable",
        ExternalCheckStatus::PendingSsh => "pending_ssh",
        ExternalCheckStatus::InsufficientData => "insufficient_data",
        ExternalCheckStatus::Ok => "ok",
        ExternalCheckStatus::Degraded => "high_latency",
        ExternalCheckStatus::Failed => "external_failed",
        ExternalCheckStatus::AuthError => "auth_error",
        ExternalCheckStatus::HostKeyChanged => "host_key_changed",
        ExternalCheckStatus::MissingSecret => "missing_secret",
        ExternalCheckStatus::SshTimeout => "ssh_timeout",
    }
}

pub fn external_status_label(s: ExternalCheckStatus) -> &'static str {
    match s {
        ExternalCheckStatus::Disabled => "Deshabilitada",
        ExternalCheckStatus::Unavailable => "No disponible",
        ExternalCheckStatus::PendingSsh => "Requiere SSH",
        ExternalCheckStatus::InsufficientData => "Sin datos",
        ExternalCheckStatus::Ok => "En línea",
        ExternalCheckStatus::Degraded => "Latencia elevada",
        ExternalCheckStatus::Failed => "Sin salida externa",
        ExternalCheckStatus::AuthError => "Error de acceso",
        ExternalCheckStatus::HostKeyChanged => "Huella cambiada",
        ExternalCheckStatus::MissingSecret => "Sin contraseña",
        ExternalCheckStatus::SshTimeout => "Sin respuesta SSH",
    }
}

pub fn device_type_key(t: DeviceType) -> &'static str {
    match t {
        DeviceType::Mikrotik => "mikrotik",
        DeviceType::Ubnt => "ubnt",
        DeviceType::ApWifi => "ap_wifi",
        DeviceType::WifiClient => "wifi_client",
        DeviceType::Switch => "switch",
        DeviceType::Pc => "pc",
        DeviceType::IpTarget => "ip_target",
        DeviceType::DomainTarget => "domain_target",
        DeviceType::Wan => "wan",
    }
}

pub fn device_type_label(t: DeviceType) -> &'static str {
    match t {
        DeviceType::Mikrotik => "MikroTik",
        DeviceType::Ubnt => "Ubiquiti",
        DeviceType::ApWifi => "AP Wi-Fi (otros fabricantes)",
        DeviceType::WifiClient => "Cliente Wi-Fi",
        DeviceType::Switch => "Switch",
        DeviceType::Pc => "PC / Estación de trabajo",
        DeviceType::IpTarget => "Destino IP",
        DeviceType::DomainTarget => "Destino por dominio",
        DeviceType::Wan => "Conexión WAN",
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
        DeviceStatus::Degraded => "Latencia elevada",
        DeviceStatus::Offline => "Sin respuesta",
        DeviceStatus::Paused => "En pausa",
    }
}

/// Estado visual enriquecido de 7 estados sin confundir fallo externo con caída local.
pub fn visual_status(device: &NetworkDevice, _simulation_mode: bool) -> (&'static str, &'static str) {
    if device.paused {
        return ("paused", "En pausa");
    }
    if device.history.is_empty() {
        return ("insufficient_data", "Sin datos suficientes");
    }
    if device.status == DeviceStatus::Offline {
        if device.metrics.last_dns_error.is_some() {
            return ("offline", "Sin respuesta (DNS)");
        }
        return ("offline", "Sin respuesta");
    }
    if effective_remote_ping_enabled(device) {
        match device.metrics.external_status {
            ExternalCheckStatus::Failed => {
                return ("external_failed", "Conectividad externa fallida");
            }
            ExternalCheckStatus::HostKeyChanged => {
                return ("external_failed", "Huella SSH cambiada");
            }
            ExternalCheckStatus::AuthError => {
                return ("external_failed", "Error de acceso SSH");
            }
            _ => {}
        }
    }
    if device.status == DeviceStatus::Degraded {
        return ("degraded", "Latencia elevada");
    }
    ("online", "En línea")
}

/// Normaliza protocolo, credenciales y metadatos según la matriz de capacidades sin borrar config remota guardada.
pub fn sanitize_device_for_capabilities(dev: &mut NetworkDevice) {
    let caps = element_capabilities(dev.device_type);
    if !caps.allowed_protocols.contains(&dev.protocol) {
        dev.protocol = caps.default_protocol;
        dev.port = default_port(dev.protocol);
    }
    if dev.protocol == ProtocolType::Icmp {
        dev.port = 0;
    } else if dev.port == 0 {
        dev.port = default_port(dev.protocol);
    }
    if !caps.supports_credentials {
        dev.credential_mode = CredentialMode::None;
        dev.credential_profile_id = None;
        dev.username.clear();
    }
    if dev.outbound_interface.trim().is_empty() {
        dev.outbound_interface = "default".to_string();
    }
    if !caps.supports_remote_ping {
        dev.metrics.external_status = ExternalCheckStatus::Unavailable;
    } else if !dev.supports_internet_ping {
        dev.metrics.external_status = ExternalCheckStatus::Disabled;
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
        WindowMaterial::MicaSoft => "Translúcido",
        WindowMaterial::Acrylic => "Cristal",
        WindowMaterial::TranslucentStrong => "Intenso",
    }
}

pub fn text_scale_factor(s: TextSizeOption) -> f32 {
    match s {
        TextSizeOption::Small => 0.90,
        TextSizeOption::Normal => 1.0,
        TextSizeOption::Large => 1.14,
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
                label: "Automático".to_string(),
            };
        }
    }

    match preset {
        AccentPresetId::Auto | AccentPresetId::WindowsBlue => ResolvedAccent {
            hex: if dark { "#60cdff" } else { "#0067c0" }.to_string(),
            soft_hex: if dark { "#1b3547" } else { "#e6f1fb" }.to_string(),
            contrast_hex: if dark { "#11161d" } else { "#ffffff" }.to_string(),
            label: if preset == AccentPresetId::Auto {
                "Automático (azul)"
            } else {
                "Azul"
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

pub fn get_diagnosis_label(device: &NetworkDevice) -> Option<String> {
    get_diagnosis_label_for_mode(device, true)
}

pub fn get_diagnosis_label_for_mode(
    device: &NetworkDevice,
    simulation_mode: bool,
) -> Option<String> {
    if device.paused || device.history.is_empty() {
        return None;
    }
    let remote_active = effective_remote_ping_enabled(device);
    if device.status == DeviceStatus::Offline {
        if let Some(err) = &device.metrics.last_dns_error {
            return Some(if err.len() > 26 { "Error DNS".to_string() } else { err.clone() });
        }
        return Some(if element_capabilities(device.device_type).is_wan_connection {
            "Sin respuesta externa".to_string()
        } else {
            "Sin respuesta local".to_string()
        });
    }
    if remote_active {
        match device.metrics.external_status {
            ExternalCheckStatus::Failed => return Some("Conectividad externa fallida".to_string()),
            ExternalCheckStatus::HostKeyChanged => return Some("Huella SSH cambiada".to_string()),
            ExternalCheckStatus::AuthError => return Some("Error de acceso SSH".to_string()),
            ExternalCheckStatus::MissingSecret => return Some("Falta contraseña SSH".to_string()),
            ExternalCheckStatus::SshTimeout => return Some("Sin respuesta SSH".to_string()),
            _ => {}
        }
    }
    if simulation_mode
        && remote_active
        && device.metrics.local_ms.is_some()
        && device.metrics.internet_ms.is_none()
    {
        return Some("Conectividad externa fallida".to_string());
    }
    if device.metrics.packet_loss_pct >= 12.0 {
        return Some(format!("Pérdida local {:.0}%", device.metrics.packet_loss_pct));
    }
    if remote_active && device.metrics.external_packet_loss_pct.unwrap_or(0.0) >= 12.0 {
        return Some(format!(
            "Pérdida externa {:.0}%",
            device.metrics.external_packet_loss_pct.unwrap_or(0.0)
        ));
    }
    let local_high = device
        .metrics
        .local_ms
        .map(|v| v > device.warn_local_ms)
        .unwrap_or(false);
    let ext_high = remote_active
        && device
            .metrics
            .internet_ms
            .map(|v| v > device.warn_internet_ms)
            .unwrap_or(false);
    if local_high && ext_high {
        Some("Latencia local y externa".to_string())
    } else if ext_high {
        Some("Latencia externa elevada".to_string())
    } else if local_high {
        Some("Latencia local elevada".to_string())
    } else {
        None
    }
}

// -----------------------------------------------------------------------------
// Credenciales efectivas
// -----------------------------------------------------------------------------

pub fn has_profile_saved_in_windows(profile: &CredentialProfile) -> bool {
    profile.save_in_windows
        && crate::win_platform::load_credential_windows(&crate::win_platform::profile_cred_target(
            &profile.id,
        ))
        .is_some()
}

pub fn has_device_saved_in_windows(device: &NetworkDevice) -> bool {
    device.save_in_windows
        && crate::win_platform::load_credential_windows(&crate::win_platform::device_cred_target(
            &device.id,
        ))
        .is_some()
}

pub fn resolve_ssh_credentials(
    device: &NetworkDevice,
    profiles: &[CredentialProfile],
    secrets: &SessionSecrets,
) -> Result<SshCredentials, ExternalCheckStatus> {
    match device.credential_mode {
        CredentialMode::None => Err(ExternalCheckStatus::MissingSecret),
        CredentialMode::Shared => {
            let pid = device
                .credential_profile_id
                .as_deref()
                .ok_or(ExternalCheckStatus::MissingSecret)?;
            let profile = profiles
                .iter()
                .find(|p| p.id == pid)
                .ok_or(ExternalCheckStatus::MissingSecret)?;
            let username = profile.username.trim();
            if username.is_empty() {
                return Err(ExternalCheckStatus::MissingSecret);
            }
            let password = secrets
                .get_profile_secret(pid)
                .or_else(|| {
                    if profile.save_in_windows {
                        crate::win_platform::load_credential_windows(
                            &crate::win_platform::profile_cred_target(pid),
                        )
                    } else {
                        None
                    }
                })
                .ok_or(ExternalCheckStatus::MissingSecret)?;
            Ok(SshCredentials {
                username: username.to_string(),
                password,
                legacy_algos: device.ssh_legacy_algos,
            })
        }
        CredentialMode::Custom => {
            let username = device.username.trim();
            if username.is_empty() {
                return Err(ExternalCheckStatus::MissingSecret);
            }
            let password = secrets
                .get_device_secret(&device.id)
                .or_else(|| {
                    if device.save_in_windows {
                        crate::win_platform::load_credential_windows(
                            &crate::win_platform::device_cred_target(&device.id),
                        )
                    } else {
                        None
                    }
                })
                .ok_or(ExternalCheckStatus::MissingSecret)?;
            Ok(SshCredentials {
                username: username.to_string(),
                password,
                legacy_algos: device.ssh_legacy_algos,
            })
        }
    }
}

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
                        has_password_in_session: secrets.has_profile_secret(&profile.id)
                            || has_profile_saved_in_windows(profile),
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
            has_password_in_session: secrets.has_device_secret(&device.id)
                || has_device_saved_in_windows(device),
        },
    }
}

// -----------------------------------------------------------------------------
// Simulación realista de muestras y evaluación de estado
// -----------------------------------------------------------------------------

fn baseline_for_type(t: DeviceType) -> (f64, f64) {
    match t {
        DeviceType::Wan => (28.0, 0.0),
        DeviceType::IpTarget => (24.5, 0.0),
        DeviceType::DomainTarget => (29.2, 0.0),
        DeviceType::Mikrotik => (1.3, 31.5),
        DeviceType::Switch => (0.9, 0.0),
        DeviceType::Ubnt => (9.5, 42.0),
        DeviceType::ApWifi => (3.8, 0.0),
        DeviceType::WifiClient => (11.4, 0.0),
        DeviceType::Pc => (1.9, 0.0),
    }
}

fn generate_sample(
    device_type: DeviceType,
    remote_enabled: bool,
    fault_mode: FaultMode,
    ts: i64,
    rng: &mut Rng,
) -> LatencySample {
    let active_remote = element_capabilities(device_type).supports_remote_ping && remote_enabled;
    if fault_mode == FaultMode::Offline {
        return LatencySample {
            ts,
            local_ms: None,
            internet_ms: None,
            packet_loss_pct: 100.0,
            external_packet_loss_pct: if active_remote { Some(100.0) } else { None },
        };
    }

    let (base_local, base_wan) = baseline_for_type(device_type);
    let local_noise = rng.range(-0.35, 1.4).max(-base_local * 0.35);
    let wan_noise = rng.range(-2.5, 6.5);

    let (local_ms, internet_ms, loss, ext_loss) = match fault_mode {
        FaultMode::HighLatency => {
            let l = round1((base_local * 3.1 + rng.range(18.0, 36.0)).max(1.0));
            let (w, el) = if active_remote {
                (Some(round1(base_wan + rng.range(95.0, 145.0))), Some(round1(rng.range(0.0, 6.0))))
            } else {
                (None, None)
            };
            (Some(l), w, round1(rng.range(1.0, 5.0)), el)
        }
        FaultMode::PacketLoss => {
            let drop_local = rng.next_f64() < 0.25;
            let l = if drop_local {
                None
            } else {
                Some(round1((base_local + rng.range(6.0, 22.0)).max(0.5)))
            };
            let (w, el) = if !active_remote {
                (None, None)
            } else if drop_local {
                (None, Some(100.0))
            } else {
                (Some(round1(base_wan + rng.range(28.0, 74.0))), Some(round1(rng.range(15.0, 40.0))))
            };
            (l, w, round1(rng.range(18.0, 42.0)), el)
        }
        FaultMode::None | FaultMode::Offline => {
            let l = round1((base_local + local_noise).max(0.4));
            let (w, el) = if active_remote {
                (Some(round1((base_wan + wan_noise).max(8.0))), Some(0.0))
            } else {
                (None, None)
            };
            (Some(l), w, 0.0, el)
        }
    };

    LatencySample {
        ts,
        local_ms,
        internet_ms,
        packet_loss_pct: loss,
        external_packet_loss_pct: ext_loss,
    }
}

fn compute_metrics_from_history(
    history: &[LatencySample],
    device_type: DeviceType,
    remote_enabled: bool,
    warn_internet_ms: f64,
    prev_uptime: &str,
    now_ts: i64,
    fault_mode: FaultMode,
    rng: &mut Rng,
) -> DeviceMetrics {
    let caps = element_capabilities(device_type);
    let active_remote = caps.supports_remote_ping && remote_enabled;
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

    let supports_sys_metrics = matches!(device_type, DeviceType::Mikrotik | DeviceType::Ubnt);
    let cpu_pct = if fault_mode == FaultMode::Offline || !supports_sys_metrics {
        None
    } else {
        let base = match device_type {
            DeviceType::Mikrotik => 14,
            DeviceType::Ubnt => 28,
            _ => 0,
        };
        let extra = if fault_mode == FaultMode::HighLatency { 16 } else { 0 };
        Some((base + extra + (rng.range(-4.0, 9.0) as i32)).clamp(2, 98))
    };

    let ext_ms = if active_remote {
        last.and_then(|s| s.internet_ms)
    } else {
        None
    };
    let ext_loss = if active_remote {
        last.and_then(|s| s.external_packet_loss_pct)
    } else {
        None
    };
    let ext_status = if !caps.supports_remote_ping {
        ExternalCheckStatus::Unavailable
    } else if !remote_enabled {
        ExternalCheckStatus::Disabled
    } else if let Some(ms) = ext_ms {
        if ms > warn_internet_ms || ext_loss.unwrap_or(0.0) >= 12.0 {
            ExternalCheckStatus::Degraded
        } else {
            ExternalCheckStatus::Ok
        }
    } else if last.is_some() {
        ExternalCheckStatus::Failed
    } else {
        ExternalCheckStatus::InsufficientData
    };

    DeviceMetrics {
        local_ms: last.and_then(|s| s.local_ms),
        internet_ms: ext_ms,
        jitter_ms,
        packet_loss_pct: last.map(|s| s.packet_loss_pct).unwrap_or(0.0),
        external_packet_loss_pct: ext_loss,
        external_status: ext_status,
        local_probe_method: if caps.is_domain_target {
            "DNS+ICMP (sim.)".to_string()
        } else {
            "ICMP (sim.)".to_string()
        },
        last_resolved_ip: if caps.is_domain_target {
            Some("1.1.1.1".to_string())
        } else {
            None
        },
        last_dns_error: None,
        external_last_checked_ts: if active_remote && ext_ms.is_some() {
            Some(now_ts)
        } else {
            None
        },
        cpu_pct,
        uptime_text: if !supports_sys_metrics {
            "—".to_string()
        } else if fault_mode == FaultMode::Offline {
            "0m".to_string()
        } else {
            prev_uptime.to_string()
        },
        avg_local_ms: avg_l,
        min_local_ms: min_l,
        max_local_ms: max_l,
        avg_internet_ms: if active_remote { avg_w } else { None },
        min_internet_ms: if active_remote { min_w } else { None },
        max_internet_ms: if active_remote { max_w } else { None },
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
    let remote_active = effective_remote_ping_enabled(device);
    let local_bad = sample
        .local_ms
        .map(|v| v > device.warn_local_ms)
        .unwrap_or(true);
    let ext_bad = remote_active
        && (sample
            .internet_ms
            .map(|v| v > device.warn_internet_ms)
            .unwrap_or(false)
            || sample.external_packet_loss_pct.unwrap_or(0.0) >= 12.0
            || device.metrics.external_status == ExternalCheckStatus::Failed);
    if local_bad || ext_bad {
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
        ssh_poll_interval_sec: 30,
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
    outbound_interface: &str,
    wan_interface_label: &str,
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
    let caps = element_capabilities(device_type);
    let effective_proto = if caps.allowed_protocols.contains(&protocol) {
        protocol
    } else {
        caps.default_protocol
    };
    let effective_remote = caps.supports_remote_ping && supports_internet_ping;
    let mut history = Vec::with_capacity(MAX_HISTORY_SAMPLES);
    for i in (0..MAX_HISTORY_SAMPLES).rev() {
        let ts = now_ts - (i as i64) * (interval_sec as i64) * 1000;
        history.push(generate_sample(
            device_type,
            effective_remote,
            fault_mode,
            ts,
            rng,
        ));
    }
    let metrics = compute_metrics_from_history(
        &history,
        device_type,
        effective_remote,
        warn_internet_ms,
        uptime_text,
        now_ts,
        fault_mode,
        rng,
    );
    let mut dev = NetworkDevice {
        id: id.to_string(),
        name: name.to_string(),
        host: host.to_string(),
        device_type,
        group_id: group_id.to_string(),
        parent_id: parent_id.map(|s| s.to_string()),
        protocol: effective_proto,
        port: if effective_proto == ProtocolType::Icmp { 0 } else if port == 0 { default_port(effective_proto) } else { port },
        username: if caps.supports_credentials { username.to_string() } else { String::new() },
        credential_mode: if caps.supports_credentials { credential_mode } else { CredentialMode::None },
        credential_profile_id: if caps.supports_credentials { credential_profile_id.map(|s| s.to_string()) } else { None },
        internet_target: internet_target.to_string(),
        supports_internet_ping,
        outbound_interface: if outbound_interface.trim().is_empty() { "default".to_string() } else { outbound_interface.trim().to_string() },
        wan_interface_label: wan_interface_label.trim().to_string(),
        local_check_enabled: true,
        save_in_windows: false,
        ssh_legacy_algos: false,
        detected_interfaces: Vec::new(),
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
    sanitize_device_for_capabilities(&mut dev);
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
        DeviceGroup { id: "grp-hosts".into(), name: "Estaciones y Destinos".into(), order: 4 },
    ];

    let credential_profiles = vec![
        CredentialProfile {
            id: "cred-mikrotik".into(),
            name: "RouterOS Monitoreo".into(),
            username: "lagping_ro".into(),
            notes: "Perfil compartido para routers y switches MikroTik.".into(),
            save_in_windows: false,
        },
        CredentialProfile {
            id: "cred-ubnt".into(),
            name: "Ubiquiti airOS / UniFi".into(),
            username: "ubnt_ro".into(),
            notes: "Perfil compartido para antenas y AP Ubiquiti.".into(),
            save_in_windows: false,
        },
    ];

    let iv = settings.poll_interval_sec;
    let devices = vec![
        seed_device("dev-wan-1", "Fibra ISP Principal", "1.1.1.1", DeviceType::Wan, "grp-core", None, ProtocolType::Icmp, 0, "", CredentialMode::None, None, "1.1.1.1", false, "default", "WAN1 · Fibra", 85.0, 120.0, "Enlace salida", "Anycast", "Enlace directo de salida a Internet.", FaultMode::None, "—", now, iv, &mut rng),
        seed_device("dev-mk-core", "MikroTik Core CCR", "192.168.88.1", DeviceType::Mikrotik, "grp-core", Some("dev-wan-1"), ProtocolType::Ssh, 22, "lagping_ro", CredentialMode::Shared, Some("cred-mikrotik"), "1.1.1.1", true, "WAN1", "", 15.0, 85.0, "CCR2004-16G-2S+", "RouterOS 7.16.1", "Router principal con comprobación externa por WAN1.", FaultMode::None, "42d 11h 18m", now, iv, &mut rng),
        seed_device("dev-sw-main", "Switch Principal Rack A", "192.168.88.2", DeviceType::Switch, "grp-core", Some("dev-mk-core"), ProtocolType::ApiMikrotik, 8728, "lagping_ro", CredentialMode::Shared, Some("cred-mikrotik"), "8.8.8.8", false, "default", "", 12.0, 90.0, "CRS326-24G-2S+RM", "RouterOS 7.15.3", "Switch principal hacia enlaces exteriores, AP Wi-Fi y PCs.", FaultMode::None, "64d 03h 52m", now, iv, &mut rng),
        seed_device("dev-ubnt-torre", "UBNT PtP Torre Norte", "10.10.20.11", DeviceType::Ubnt, "grp-wisp", Some("dev-mk-core"), ProtocolType::ApiUbnt, 443, "ubnt_ro", CredentialMode::Shared, Some("cred-ubnt"), "1.1.1.1", true, "default", "", 25.0, 95.0, "LiteBeam 5AC Gen2", "airOS WA.v8.7.11", "Enlace punto a punto hacia edificio anexo (señal -58 dBm).", FaultMode::None, "19d 21h 04m", now, iv, &mut rng),
        seed_device("dev-ubnt-sur", "UBNT Enlace Almacén Sur", "10.10.20.14", DeviceType::Ubnt, "grp-wisp", Some("dev-ubnt-torre"), ProtocolType::Ssh, 22, "ubnt_ro", CredentialMode::Shared, Some("cred-ubnt"), "8.8.8.8", true, "default", "", 28.0, 95.0, "NanoStation 5AC Loco", "airOS WA.v8.7.11", "Receptor con interferencia en horas pico.", FaultMode::HighLatency, "7d 09h 31m", now, iv, &mut rng),
        seed_device("dev-ap-oficina", "AP Wi-Fi Oficina Central", "192.168.88.21", DeviceType::ApWifi, "grp-wifi", Some("dev-sw-main"), ProtocolType::Ssh, 22, "ubnt_ro", CredentialMode::Shared, Some("cred-ubnt"), "1.1.1.1", false, "default", "", 20.0, 90.0, "UniFi U6 Pro", "6.6.73", "Cobertura 2.4/5 GHz en planta baja.", FaultMode::None, "31d 14h 22m", now, iv, &mut rng),
        seed_device("dev-ap-patio", "AP Wi-Fi Terraza / Patio", "192.168.88.22", DeviceType::ApWifi, "grp-wifi", Some("dev-sw-main"), ProtocolType::Ssh, 22, "lagping_ro", CredentialMode::Shared, Some("cred-mikrotik"), "1.1.1.1", false, "default", "", 20.0, 90.0, "MikroTik cAP ax", "RouterOS 7.16.1", "Pendiente revisar conector exterior.", FaultMode::Offline, "0m", now, iv, &mut rng),
        seed_device("dev-pc-admin", "PC Administración", "192.168.88.105", DeviceType::Pc, "grp-hosts", Some("dev-sw-main"), ProtocolType::Icmp, 0, "", CredentialMode::None, None, "1.1.1.1", false, "default", "", 25.0, 95.0, "Windows 11 Pro", "24H2", "Equipo principal de supervisión.", FaultMode::None, "3d 06h 15m", now, iv, &mut rng),
        seed_device("dev-dom-dns", "Cloudflare DNS (Dominio)", "one.one.one.one", DeviceType::DomainTarget, "grp-hosts", Some("dev-wan-1"), ProtocolType::Icmp, 0, "", CredentialMode::None, None, "", false, "default", "", 80.0, 120.0, "Destino DNS", "Anycast", "Comprueba resolución DNS e ICMP.", FaultMode::None, "—", now, iv, &mut rng),
    ];

    let events = vec![
        NetworkEvent {
            id: "evt-1".into(),
            device_id: Some("dev-ap-patio".into()),
            device_name: "AP Wi-Fi Terraza / Patio".into(),
            severity: EventSeverity::Critical,
            title: "Sin respuesta local".into(),
            detail: "No responde en 192.168.88.22 (100% pérdida local).".into(),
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
            title: "Latencia externa elevada".into(),
            detail: "Ping remoto desde 10.10.20.14 hacia 8.8.8.8 superó el umbral de 95 ms.".into(),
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
            title: "Conectividad externa estabilizada".into(),
            detail: "La latencia externa hacia 1.1.1.1 (WAN1) descendió a rango normal (31.2 ms).".into(),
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
            detail: "Se cargaron 9 elementos y 2 perfiles compartidos de credenciales.".into(),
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
        let active_remote = effective_remote_ping_enabled(device);
        let sample = generate_sample(
            device.device_type,
            active_remote,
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
            active_remote,
            device.warn_internet_ms,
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
                    if element_capabilities(device.device_type).is_wan_connection {
                        "Conexión WAN sin respuesta".to_string()
                    } else {
                        "Sin respuesta local".to_string()
                    },
                    format!("{} no responde (100% pérdida).", device.host),
                ),
                DeviceStatus::Degraded => (
                    EventSeverity::Warning,
                    get_diagnosis_label(device).unwrap_or_else(|| "Latencia elevada".to_string()),
                    if active_remote {
                        format!(
                            "Local: {} · Externa: {}",
                            format_ms(sample.local_ms),
                            format_ms(sample.internet_ms)
                        )
                    } else {
                        format!("Latencia local: {}", format_ms(sample.local_ms))
                    },
                ),
                DeviceStatus::Online => (
                    EventSeverity::Recovery,
                    "Elemento recuperado".to_string(),
                    format!(
                        "Volvió a rango normal ({} {}).",
                        element_capabilities(device.device_type).local_label.to_lowercase(),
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
        sanitize_device_for_capabilities(device);
        let caps = element_capabilities(device.device_type);
        let ext_status = if !caps.supports_remote_ping {
            ExternalCheckStatus::Unavailable
        } else if !device.supports_internet_ping {
            ExternalCheckStatus::Disabled
        } else {
            ExternalCheckStatus::PendingSsh
        };
        device.history.clear();
        device.metrics = DeviceMetrics {
            local_ms: None,
            internet_ms: None,
            jitter_ms: 0.0,
            packet_loss_pct: 0.0,
            external_packet_loss_pct: None,
            external_status: ext_status,
            local_probe_method: String::new(),
            last_resolved_ip: None,
            last_dns_error: None,
            external_last_checked_ts: None,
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

/// Aplica resultados reales (DNS/ICMP/TCP) al estado del app.
/// Mantiene `internet_ms`, `cpu_pct` y `uptime` sin dato hasta integrar SSH real,
/// pero preserva el historial externo previo si existía.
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

        let caps = element_capabilities(device.device_type);
        let prev_status = device.status;
        let prev_local = device.metrics.local_ms;
        let had_real_history = !device.history.is_empty();

        let sample = LatencySample {
            ts: res.ts,
            local_ms: res.local_ms,
            internet_ms: None,
            packet_loss_pct: res.packet_loss_pct,
            external_packet_loss_pct: None,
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

        let jitter_ms = if res.jitter_ms > 0.0 {
            res.jitter_ms
        } else if let (Some(prev), Some(curr)) = (prev_local, res.local_ms) {
            round1((curr - prev).abs())
        } else {
            0.0
        };

        let method_tag = match res.method {
            ProbeMethod::Icmp => if caps.is_domain_target { "DNS+ICMP" } else { "ICMP" },
            ProbeMethod::Tcp => if caps.is_domain_target { "DNS+TCP" } else { "TCP (respaldo)" },
            ProbeMethod::None => if res.dns_error.is_some() { "Error DNS" } else { "ICMP/TCP" },
        };

        let ext_status = if !caps.supports_remote_ping {
            ExternalCheckStatus::Unavailable
        } else if !device.supports_internet_ping {
            ExternalCheckStatus::Disabled
        } else {
            match device.metrics.external_status {
                ExternalCheckStatus::Ok
                | ExternalCheckStatus::Degraded
                | ExternalCheckStatus::Failed
                | ExternalCheckStatus::AuthError
                | ExternalCheckStatus::HostKeyChanged
                | ExternalCheckStatus::MissingSecret
                | ExternalCheckStatus::SshTimeout => device.metrics.external_status,
                _ => ExternalCheckStatus::PendingSsh,
            }
        };

        let prev_ext_ms = device.metrics.internet_ms;
        let prev_ext_loss = device.metrics.external_packet_loss_pct;
        let prev_avg_ext = device.metrics.avg_internet_ms;
        let prev_min_ext = device.metrics.min_internet_ms;
        let prev_max_ext = device.metrics.max_internet_ms;
        let prev_ext_ts = device.metrics.external_last_checked_ts;
        let prev_cpu = device.metrics.cpu_pct;
        let prev_uptime = device.metrics.uptime_text.clone();

        device.metrics = DeviceMetrics {
            local_ms: res.local_ms,
            internet_ms: if effective_remote_ping_enabled(device) { prev_ext_ms } else { None },
            jitter_ms,
            packet_loss_pct: res.packet_loss_pct,
            external_packet_loss_pct: if effective_remote_ping_enabled(device) { prev_ext_loss } else { None },
            external_status: ext_status,
            local_probe_method: method_tag.to_string(),
            last_resolved_ip: res.resolved_ip.clone(),
            last_dns_error: res.dns_error.clone(),
            external_last_checked_ts: if effective_remote_ping_enabled(device) { prev_ext_ts } else { None },
            cpu_pct: prev_cpu,
            uptime_text: prev_uptime,
            avg_local_ms: avg_l,
            min_local_ms: min_l,
            max_local_ms: max_l,
            avg_internet_ms: if effective_remote_ping_enabled(device) { prev_avg_ext } else { None },
            min_internet_ms: if effective_remote_ping_enabled(device) { prev_min_ext } else { None },
            max_internet_ms: if effective_remote_ping_enabled(device) { prev_max_ext } else { None },
            last_checked_ts: res.ts,
        };

        let next_status = evaluate_status(device, &sample);
        device.status = next_status;

        if (had_real_history && next_status != prev_status)
            || (!had_real_history && next_status != DeviceStatus::Online)
        {
            let (severity, title, detail) = match next_status {
                DeviceStatus::Offline => (
                    EventSeverity::Critical,
                    if res.dns_error.is_some() {
                        "Error de DNS".to_string()
                    } else if caps.is_wan_connection {
                        "Conexión WAN sin respuesta".to_string()
                    } else {
                        "Sin respuesta local".to_string()
                    },
                    if let Some(err) = &res.dns_error {
                        err.clone()
                    } else {
                        format!("{} no responde por {} (100% pérdida).", device.host, method_tag)
                    },
                ),
                DeviceStatus::Degraded => (
                    EventSeverity::Warning,
                    get_diagnosis_label_for_mode(device, false)
                        .unwrap_or_else(|| "Latencia o pérdida elevada".to_string()),
                    format!(
                        "{} ({}): {} · Pérdida {:.0}%",
                        caps.local_label,
                        method_tag,
                        format_ms(sample.local_ms),
                        sample.packet_loss_pct
                    ),
                ),
                DeviceStatus::Online => (
                    EventSeverity::Recovery,
                    "Elemento recuperado".to_string(),
                    format!(
                        "Volvió a rango normal por {} ({} {}).",
                        method_tag,
                        caps.local_label.to_lowercase(),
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

/// Aplica resultados SSH reales (ping remoto, CPU, uptime, modelo y firmware)
/// sin modificar la latencia local ni marcar como caído localmente un equipo accesible.
pub fn apply_ssh_metrics_result(state: &mut AppState, res: &SshMetricsResult) -> Vec<NetworkEvent> {
    let mut new_events = Vec::new();
    let Some(device) = state.devices.iter_mut().find(|d| d.id == res.device_id) else {
        return new_events;
    };
    if device.paused {
        return new_events;
    }

    let remote_enabled = effective_remote_ping_enabled(device);
    let prev_ext_status = device.metrics.external_status;

    if let Some(cpu) = res.cpu_pct {
        device.metrics.cpu_pct = Some(cpu.clamp(0, 100));
    }
    if let Some(ref up) = res.uptime_text {
        if !up.trim().is_empty() {
            device.metrics.uptime_text = up.clone();
        }
    }
    if let Some(ref model) = res.model {
        if !model.trim().is_empty() {
            device.model = model.clone();
        }
    }
    if let Some(ref fw) = res.firmware {
        if !fw.trim().is_empty() {
            device.firmware = fw.clone();
        }
    }

    let next_ext_status = if !remote_enabled {
        let caps = element_capabilities(device.device_type);
        if caps.supports_remote_ping {
            ExternalCheckStatus::Disabled
        } else {
            ExternalCheckStatus::Unavailable
        }
    } else if res.external_status == ExternalCheckStatus::Ok {
        let ms_high = res
            .internet_ms
            .map(|v| v > device.warn_internet_ms)
            .unwrap_or(false);
        let loss_high = res.external_packet_loss_pct.unwrap_or(0.0) >= 12.0;
        if ms_high || loss_high {
            ExternalCheckStatus::Degraded
        } else {
            ExternalCheckStatus::Ok
        }
    } else {
        res.external_status
    };

    device.metrics.external_status = next_ext_status;
    if remote_enabled {
        device.metrics.external_last_checked_ts = Some(res.ts);
        match next_ext_status {
            ExternalCheckStatus::Ok | ExternalCheckStatus::Degraded | ExternalCheckStatus::Failed => {
                device.metrics.internet_ms = res.internet_ms;
                device.metrics.external_packet_loss_pct = res.external_packet_loss_pct;

                // Adjuntar muestra externa a la última muestra local reciente o crear nueva sin alterar local_ms
                let attach_to_last = device
                    .history
                    .last()
                    .map(|s| {
                        s.internet_ms.is_none()
                            && s.external_packet_loss_pct.is_none()
                            && (res.ts - s.ts).abs() <= 15_000
                    })
                    .unwrap_or(false);
                if attach_to_last {
                    if let Some(last) = device.history.last_mut() {
                        last.internet_ms = res.internet_ms;
                        last.external_packet_loss_pct = res.external_packet_loss_pct;
                    }
                } else {
                    device.history.push(LatencySample {
                        ts: res.ts,
                        local_ms: device.metrics.local_ms,
                        internet_ms: res.internet_ms,
                        packet_loss_pct: device.metrics.packet_loss_pct,
                        external_packet_loss_pct: res.external_packet_loss_pct,
                    });
                    if device.history.len() > MAX_HISTORY_SAMPLES {
                        let overflow = device.history.len() - MAX_HISTORY_SAMPLES;
                        device.history.drain(0..overflow);
                    }
                }

                let wans: Vec<f64> = device.history.iter().filter_map(|s| s.internet_ms).collect();
                if !wans.is_empty() {
                    let mut min = wans[0];
                    let mut max = wans[0];
                    let mut sum = 0.0;
                    for &v in &wans {
                        if v < min {
                            min = v;
                        }
                        if v > max {
                            max = v;
                        }
                        sum += v;
                    }
                    device.metrics.avg_internet_ms = Some(round1(sum / wans.len() as f64));
                    device.metrics.min_internet_ms = Some(round1(min));
                    device.metrics.max_internet_ms = Some(round1(max));
                }
            }
            _ => {}
        }

        // Reevaluar estado local solo si ya tenemos muestra local; un fallo SSH nunca marca Offline local
        if device.metrics.local_ms.is_some() {
            let eval_sample = LatencySample {
                ts: res.ts,
                local_ms: device.metrics.local_ms,
                internet_ms: device.metrics.internet_ms,
                packet_loss_pct: device.metrics.packet_loss_pct,
                external_packet_loss_pct: device.metrics.external_packet_loss_pct,
            };
            device.status = evaluate_status(device, &eval_sample);
        }

        // Eventos concisos solo en transiciones relevantes
        if next_ext_status != prev_ext_status {
            let ev = match next_ext_status {
                ExternalCheckStatus::HostKeyChanged => Some((
                    EventSeverity::Critical,
                    "Huella SSH cambiada".to_string(),
                    res.error_detail
                        .clone()
                        .unwrap_or_else(|| "La clave del equipo cambió. Revisa la conexión antes de confiar.".to_string()),
                )),
                ExternalCheckStatus::AuthError => Some((
                    EventSeverity::Warning,
                    "Error de acceso SSH".to_string(),
                    res.error_detail
                        .clone()
                        .unwrap_or_else(|| "Usuario o contraseña rechazados.".to_string()),
                )),
                ExternalCheckStatus::Failed => Some((
                    EventSeverity::Warning,
                    "Conectividad externa fallida".to_string(),
                    format!("Sin respuesta hacia {} desde {}.", device.internet_target, device.name),
                )),
                ExternalCheckStatus::Ok if matches!(
                    prev_ext_status,
                    ExternalCheckStatus::Failed
                        | ExternalCheckStatus::HostKeyChanged
                        | ExternalCheckStatus::AuthError
                        | ExternalCheckStatus::SshTimeout
                        | ExternalCheckStatus::Degraded
                ) => Some((
                    EventSeverity::Recovery,
                    "Salida externa recuperada".to_string(),
                    format!("{} responde hacia {} ({}).", device.name, device.internet_target, format_ms(device.metrics.internet_ms)),
                )),
                _ => None,
            };

            if let Some((severity, title, detail)) = ev {
                new_events.push(NetworkEvent {
                    id: format!("evt-ssh-{}-{}", res.ts, device.id),
                    device_id: Some(device.id.clone()),
                    device_name: device.name.clone(),
                    severity,
                    title,
                    detail,
                    local_ms: device.metrics.local_ms,
                    internet_ms: device.metrics.internet_ms,
                    ts: res.ts,
                    read: false,
                });
            }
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

pub fn apply_ssh_interfaces(state: &mut AppState, device_id: &str, interfaces: &[String]) {
    if let Some(device) = state.devices.iter_mut().find(|d| d.id == device_id) {
        let mut clean = Vec::new();
        for iface in interfaces {
            let t = iface.trim();
            if !t.is_empty() && !clean.iter().any(|x: &String| x == t) {
                clean.push(t.to_string());
            }
        }
        device.detected_interfaces = clean;
    }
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
            DeviceStatus::Online => {
                // En modo real, un equipo aún sin muestras no se cuenta como "En línea".
                if state.settings.simulation_mode || !d.history.is_empty() {
                    s.online += 1;
                }
            }
            DeviceStatus::Degraded => s.degraded += 1,
            DeviceStatus::Offline => s.offline += 1,
            DeviceStatus::Paused => s.paused += 1,
        }
        if !d.paused {
            if let Some(l) = d.metrics.local_ms {
                local_sum += l;
                local_cnt += 1;
            }
            if effective_remote_ping_enabled(d) {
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
            if filter.device_type != "all" && device_type_key(d.device_type) != filter.device_type {
                return false;
            }
            if !q.is_empty() {
                let gname = group_names
                    .get(d.group_id.as_str())
                    .map(|s| s.as_str())
                    .unwrap_or("");
                let hay = format!(
                    "{} {} {} {} {} {}",
                    d.name.to_lowercase(),
                    d.host.to_lowercase(),
                    d.model.to_lowercase(),
                    d.wan_interface_label.to_lowercase(),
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
        return Err("El nombre del elemento es obligatorio.".to_string());
    }
    if input.host.trim().is_empty() {
        return Err("La dirección IP o dominio es obligatoria.".to_string());
    }
    let caps = element_capabilities(input.device_type);
    let now = now_ms();
    let id = next_id("dev");
    let proto = if caps.allowed_protocols.contains(&input.protocol) {
        input.protocol
    } else {
        caps.default_protocol
    };
    let port = if proto == ProtocolType::Icmp {
        0
    } else if input.port == 0 {
        default_port(proto)
    } else {
        input.port
    };
    let mut dev = seed_device(
        &id,
        input.name.trim(),
        input.host.trim(),
        input.device_type,
        &input.group_id,
        input.parent_id.as_deref(),
        proto,
        port,
        input.username.trim(),
        input.credential_mode,
        input.credential_profile_id.as_deref(),
        input.internet_target.trim(),
        input.supports_internet_ping,
        input.outbound_interface.trim(),
        input.wan_interface_label.trim(),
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
    if !state.settings.simulation_mode {
        dev.history.clear();
        dev.metrics.local_ms = None;
        dev.metrics.jitter_ms = 0.0;
        dev.metrics.internet_ms = None;
        dev.metrics.packet_loss_pct = 0.0;
        dev.metrics.external_packet_loss_pct = None;
        dev.metrics.avg_local_ms = None;
        dev.metrics.min_local_ms = None;
        dev.metrics.max_local_ms = None;
        dev.metrics.avg_internet_ms = None;
        dev.metrics.min_internet_ms = None;
        dev.metrics.max_internet_ms = None;
        dev.metrics.cpu_pct = None;
        dev.metrics.uptime_text = "—".to_string();
        dev.metrics.local_probe_method.clear();
        dev.metrics.last_resolved_ip = None;
        dev.metrics.last_dns_error = None;
        dev.metrics.external_last_checked_ts = None;
        dev.metrics.external_status = if !caps.supports_remote_ping {
            ExternalCheckStatus::Unavailable
        } else if !dev.supports_internet_ping {
            ExternalCheckStatus::Disabled
        } else {
            ExternalCheckStatus::PendingSsh
        };
        dev.status = DeviceStatus::Online;
    }
    dev.save_in_windows = caps.supports_credentials && input.save_in_windows;
    dev.ssh_legacy_algos = caps.supports_ssh_terminal && input.ssh_legacy_algos;
    if caps.supports_credentials && input.credential_mode == CredentialMode::Custom {
        if let Some(pwd) = input.session_password.as_ref().map(|p| p.as_str()) {
            if !pwd.is_empty() {
                secrets.set_device_secret(&id, Some(pwd));
                if dev.save_in_windows {
                    let _ = crate::win_platform::save_credential_windows(
                        &crate::win_platform::device_cred_target(&id),
                        &dev.username,
                        pwd,
                    );
                }
            }
        }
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
        return Err("El nombre del elemento es obligatorio.".to_string());
    }
    if input.host.trim().is_empty() {
        return Err("La dirección IP o dominio es obligatoria.".to_string());
    }
    let sim_mode = state.settings.simulation_mode;
    let dev = state
        .devices
        .iter_mut()
        .find(|d| d.id == device_id)
        .ok_or_else(|| "Elemento no encontrado.".to_string())?;

    let prev_host = dev.host.clone();
    let prev_type = dev.device_type;
    let prev_target = dev.internet_target.clone();
    let prev_iface = dev.outbound_interface.clone();
    let prev_remote_active = effective_remote_ping_enabled(dev);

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
    // Preservar los valores guardados de ping remoto incluso cuando la casilla está desmarcada
    let new_target = input.internet_target.trim();
    if !new_target.is_empty() {
        dev.internet_target = new_target.to_string();
    }
    let new_iface = input.outbound_interface.trim();
    if !new_iface.is_empty() {
        dev.outbound_interface = new_iface.to_string();
    }
    dev.wan_interface_label = input.wan_interface_label.trim().to_string();
    dev.supports_internet_ping = input.supports_internet_ping;
    dev.warn_local_ms = input.warn_local_ms.max(5.0);
    dev.warn_internet_ms = input.warn_internet_ms.max(10.0);
    dev.model = input.model.trim().to_string();
    dev.notes = input.notes.trim().to_string();

    sanitize_device_for_capabilities(dev);
    let caps = element_capabilities(dev.device_type);
    dev.save_in_windows = caps.supports_credentials && dev.credential_mode == CredentialMode::Custom && input.save_in_windows;
    dev.ssh_legacy_algos = caps.supports_ssh_terminal && input.ssh_legacy_algos;
    let now_remote_active = effective_remote_ping_enabled(dev);

    // Si cambió el host o tipo, limpiar métricas previas (locales, WAN y sistema) para no mezclar resultados obsoletos
    if prev_host != dev.host || prev_type != dev.device_type {
        dev.history.clear();
        dev.metrics.local_ms = None;
        dev.metrics.avg_local_ms = None;
        dev.metrics.min_local_ms = None;
        dev.metrics.max_local_ms = None;
        dev.metrics.packet_loss_pct = 0.0;
        dev.metrics.jitter_ms = 0.0;
        dev.metrics.internet_ms = None;
        dev.metrics.external_packet_loss_pct = None;
        dev.metrics.avg_internet_ms = None;
        dev.metrics.min_internet_ms = None;
        dev.metrics.max_internet_ms = None;
        dev.metrics.external_last_checked_ts = None;
        dev.metrics.cpu_pct = None;
        dev.metrics.uptime_text = "—".to_string();
        dev.firmware = "—".to_string();
        dev.metrics.local_probe_method.clear();
        dev.metrics.last_resolved_ip = None;
        dev.metrics.last_dns_error = None;
        dev.detected_interfaces.clear();
        dev.metrics.external_status = if !caps.supports_remote_ping {
            ExternalCheckStatus::Unavailable
        } else if !now_remote_active {
            ExternalCheckStatus::Disabled
        } else if sim_mode {
            ExternalCheckStatus::InsufficientData
        } else {
            ExternalCheckStatus::PendingSsh
        };
    }

    // Si se deshabilitó el ping remoto o el tipo no lo soporta, detener comprobación y limpiar métricas activas
    if !now_remote_active {
        dev.metrics.internet_ms = None;
        dev.metrics.external_packet_loss_pct = None;
        dev.metrics.avg_internet_ms = None;
        dev.metrics.min_internet_ms = None;
        dev.metrics.max_internet_ms = None;
        dev.metrics.external_last_checked_ts = None;
        dev.metrics.external_status = if caps.supports_remote_ping {
            ExternalCheckStatus::Disabled
        } else {
            ExternalCheckStatus::Unavailable
        };
    } else if !prev_remote_active
        || prev_target != dev.internet_target
        || prev_iface != dev.outbound_interface
    {
        dev.metrics.internet_ms = None;
        dev.metrics.external_packet_loss_pct = None;
        dev.metrics.avg_internet_ms = None;
        dev.metrics.min_internet_ms = None;
        dev.metrics.max_internet_ms = None;
        dev.metrics.external_last_checked_ts = None;
        for sample in &mut dev.history {
            sample.internet_ms = None;
        }
        dev.metrics.external_status = if sim_mode {
            ExternalCheckStatus::InsufficientData
        } else {
            ExternalCheckStatus::PendingSsh
        };
    }

    if let Some(last) = dev.history.last().cloned() {
        dev.status = evaluate_status(dev, &last);
    }

    let dev_username = dev.username.clone();
    let dev_save_win = dev.save_in_windows;
    let dev_mode = dev.credential_mode;

    if caps.supports_credentials && dev_mode == CredentialMode::Custom {
        if let Some(pwd) = input.session_password.as_ref().map(|p| p.as_str()) {
            if !pwd.is_empty() {
                secrets.set_device_secret(device_id, Some(pwd));
            }
        }
        if dev_save_win {
            if let Some(pwd) = secrets.get_device_secret(device_id) {
                let _ = crate::win_platform::save_credential_windows(
                    &crate::win_platform::device_cred_target(device_id),
                    &dev_username,
                    &pwd,
                );
            }
        } else {
            crate::win_platform::delete_credential_windows(
                &crate::win_platform::device_cred_target(device_id),
            );
        }
    } else {
        secrets.remove_device_secret(device_id);
        crate::win_platform::delete_credential_windows(
            &crate::win_platform::device_cred_target(device_id),
        );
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
    crate::win_platform::delete_credential_windows(
        &crate::win_platform::device_cred_target(device_id),
    );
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
    let id = next_id("grp");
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
        if d.group_id == group_id && element_capabilities(d.device_type).supports_credentials {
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
    save_in_windows: bool,
) -> Result<String, String> {
    if name.trim().is_empty() || username.trim().is_empty() {
        return Err("Nombre y usuario son obligatorios.".to_string());
    }
    let id = next_id("cred");
    let clean_user = username.trim().to_string();
    state.credential_profiles.push(CredentialProfile {
        id: id.clone(),
        name: name.trim().to_string(),
        username: clean_user.clone(),
        notes: notes.trim().to_string(),
        save_in_windows,
    });
    if let Some(pwd) = session_password {
        if !pwd.is_empty() {
            secrets.set_profile_secret(&id, Some(pwd));
            if save_in_windows {
                let _ = crate::win_platform::save_credential_windows(
                    &crate::win_platform::profile_cred_target(&id),
                    &clean_user,
                    pwd,
                );
            }
        }
    }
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
    save_in_windows: bool,
) -> Result<(), String> {
    if name.trim().is_empty() || username.trim().is_empty() {
        return Err("Nombre y usuario son obligatorios.".to_string());
    }
    let clean_user = username.trim().to_string();
    let profile = state
        .credential_profiles
        .iter_mut()
        .find(|p| p.id == profile_id)
        .ok_or_else(|| "Perfil no encontrado.".to_string())?;
    profile.name = name.trim().to_string();
    profile.username = clean_user.clone();
    profile.notes = notes.trim().to_string();
    profile.save_in_windows = save_in_windows;
    // Si la contraseña viene vacía, conserva el secreto actual en sesión.
    if let Some(pwd) = session_password {
        if !pwd.is_empty() {
            secrets.set_profile_secret(profile_id, Some(pwd));
        }
    }
    if save_in_windows {
        if let Some(pwd) = secrets.get_profile_secret(profile_id) {
            let _ = crate::win_platform::save_credential_windows(
                &crate::win_platform::profile_cred_target(profile_id),
                &clean_user,
                &pwd,
            );
        }
    } else {
        crate::win_platform::delete_credential_windows(
            &crate::win_platform::profile_cred_target(profile_id),
        );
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
    crate::win_platform::delete_credential_windows(
        &crate::win_platform::profile_cred_target(profile_id),
    );
}

pub fn forget_device_secret(state: &mut AppState, secrets: &mut SessionSecrets, device_id: &str) {
    secrets.remove_device_secret(device_id);
    crate::win_platform::delete_credential_windows(
        &crate::win_platform::device_cred_target(device_id),
    );
    if let Some(d) = state.devices.iter_mut().find(|d| d.id == device_id) {
        d.save_in_windows = false;
    }
}

pub fn forget_profile_secret(state: &mut AppState, secrets: &mut SessionSecrets, profile_id: &str) {
    secrets.remove_profile_secret(profile_id);
    crate::win_platform::delete_credential_windows(
        &crate::win_platform::profile_cred_target(profile_id),
    );
    if let Some(p) = state.credential_profiles.iter_mut().find(|p| p.id == profile_id) {
        p.save_in_windows = false;
    }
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

/// Genera rectángulos verticales para barras de pérdida de paquetes (local o externa).
pub fn build_loss_bars_path_for(
    samples: &[LatencySample],
    use_external: bool,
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
        let loss = if use_external {
            s.external_packet_loss_pct.unwrap_or(0.0)
        } else {
            s.packet_loss_pct
        };
        if loss > 0.0 {
            let x_center = (i as f32 / (n - 1.0)) * width;
            let x0 = (x_center - bar_w * 0.5).max(0.0);
            let x1 = (x_center + bar_w * 0.5).min(width);
            let frac = (loss as f32 / 100.0).clamp(0.18, 1.0);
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

pub fn build_series_chart_meta(
    samples: &[LatencySample],
    use_external: bool,
    warn_ms: f64,
) -> (f64, String, String, String, String, String, String) {
    let mut max = warn_ms.max(20.0);
    for s in samples {
        let v = if use_external { s.internet_ms } else { s.local_ms };
        if let Some(ms) = v {
            if ms > max {
                max = ms;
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
    let valid_count = samples
        .iter()
        .filter(|s| if use_external { s.internet_ms.is_some() } else { s.local_ms.is_some() })
        .count();
    let count_text = format!("{} muestras", valid_count);
    (ceil, mid_label, max_label, first_t, mid_t, last_t, count_text)
}

pub fn series_max_ms(samples: &[LatencySample], use_external: bool) -> f64 {
    let mut max = if use_external { 40.0_f64 } else { 20.0_f64 };
    for s in samples {
        let v = if use_external { s.internet_ms } else { s.local_ms };
        if let Some(ms) = v {
            if ms > max {
                max = ms;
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
    let target = if device.internet_target.trim().is_empty() {
        "1.1.1.1"
    } else {
        device.internet_target.as_str()
    };
    match device.device_type {
        DeviceType::Mikrotik => {
            let iface_part = if device.outbound_interface != "default" && !device.outbound_interface.trim().is_empty() {
                format!(" interface={}", device.outbound_interface.trim())
            } else {
                String::new()
            };
            vec![
                format!("/ping {} count=4{}", target, iface_part),
                "/system resource print".to_string(),
                "/interface print".to_string(),
                "help".to_string(),
            ]
        }
        DeviceType::Switch => vec![
            format!("/ping {} count=4", target),
            "/system resource print".to_string(),
            "/interface print".to_string(),
            "help".to_string(),
        ],
        DeviceType::Ubnt | DeviceType::ApWifi => vec![
            format!("ping -c 4 {}", target),
            "mca-status".to_string(),
            "uptime".to_string(),
            "help".to_string(),
        ],
        DeviceType::Pc => vec![
            format!("ping -c 4 {}", target),
            format!("traceroute {}", target),
            "uptime".to_string(),
            "help".to_string(),
        ],
        _ => vec!["help".to_string()],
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
            text: "Comandos de prueba: ping, /ping, /system resource print, /interface print, mca-status, traceroute, uptime, clear".into(),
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
        let iface_note = if device.device_type == DeviceType::Mikrotik
            && !device.outbound_interface.trim().is_empty()
            && device.outbound_interface != "default"
        {
            format!(" via {}", device.outbound_interface.trim())
        } else {
            String::new()
        };
        if device.fault_mode == FaultMode::Offline {
            lines.push(TerminalLine {
                id: format!("term-{}-e", ts),
                kind: TerminalLineKind::Error,
                text: format!("Sin respuesta desde {}{} ({}): tiempo agotado (100% pérdida).", device.host, iface_note, target),
                ts,
            });
        } else {
            let ms = device.metrics.internet_ms.or(device.metrics.local_ms).unwrap_or(31.4);
            let loss = device.metrics.external_packet_loss_pct.unwrap_or(device.metrics.packet_loss_pct);
            lines.push(TerminalLine {
                id: format!("term-{}-p", ts),
                kind: TerminalLineKind::Success,
                text: format!(
                    "PING {} desde {}{}\nseq=0 size=56 ttl=57 time={:.1} ms\nseq=1 size=56 ttl=57 time={:.1} ms\nseq=2 size=56 ttl=57 time={:.1} ms\nseq=3 size=56 ttl=57 time={:.1} ms\n4 enviados, {:.0}% pérdida.",
                    target,
                    device.host,
                    iface_note,
                    ms,
                    ms + 0.4,
                    (ms - 0.3).max(0.5),
                    ms + 0.9,
                    loss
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
        text: format!("Comando no reconocido: \"{}\". Escribe \"help\".", cmd),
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
    serde_json::to_string_pretty(&payload).map_err(|e| format!("No se pudo generar la copia: {}", e))
}

pub fn atomic_write_text(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("No se pudo crear la carpeta de datos: {}", e))?;
        }
    }
    let tmp_name = format!(
        "{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("lagping")
    );
    let tmp_path = path.with_file_name(tmp_name);
    let write_res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp_path)?;
        f.write_all(content.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("No se pudo escribir archivo temporal: {}", e));
    }
    fs::rename(&tmp_path, path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("No se pudo reemplazar el archivo de datos: {}", e)
    })
}

fn break_parent_cycles(devices: &mut [NetworkDevice]) {
    let valid_ids: HashSet<String> = devices.iter().map(|d| d.id.clone()).collect();
    let parent_map: HashMap<String, Option<String>> = devices
        .iter()
        .map(|d| {
            let p = d
                .parent_id
                .clone()
                .filter(|pid| pid != &d.id && valid_ids.contains(pid));
            (d.id.clone(), p)
        })
        .collect();

    for d in devices.iter_mut() {
        let mut current = d
            .parent_id
            .clone()
            .filter(|pid| pid != &d.id && valid_ids.contains(pid));
        if let Some(start_parent) = current.clone() {
            let mut visited = HashSet::new();
            visited.insert(d.id.clone());
            let mut has_cycle = false;
            while let Some(pid) = current {
                if !visited.insert(pid.clone()) {
                    has_cycle = true;
                    break;
                }
                current = parent_map.get(&pid).and_then(|x| x.clone());
            }
            d.parent_id = if has_cycle { None } else { Some(start_parent) };
        } else {
            d.parent_id = None;
        }
    }
}

pub fn parse_import_json(raw: &str) -> Result<AppState, String> {
    if raw.len() > MAX_IMPORT_BYTES {
        return Err("El archivo excede el límite máximo permitido (10 MB).".to_string());
    }
    let parsed: SerializableExport =
        serde_json::from_str(raw).map_err(|e| format!("Archivo inválido: {}", e))?;
    if parsed.groups.is_empty() {
        return Err("El archivo debe incluir al menos un grupo.".to_string());
    }

    let mut groups = Vec::with_capacity(parsed.groups.len());
    let mut seen_groups = HashSet::new();
    for g in parsed.groups {
        if !g.id.trim().is_empty() && seen_groups.insert(g.id.clone()) {
            groups.push(g);
        }
    }
    if groups.is_empty() {
        return Err("El archivo debe incluir al menos un grupo válido.".to_string());
    }
    let fallback_group_id = groups[0].id.clone();

    let mut credential_profiles = Vec::with_capacity(parsed.credential_profiles.len());
    let mut seen_profiles = HashSet::new();
    for p in parsed.credential_profiles {
        if !p.id.trim().is_empty() && seen_profiles.insert(p.id.clone()) {
            credential_profiles.push(p);
        }
    }

    let mut devices = Vec::with_capacity(parsed.devices.len());
    let mut seen_devices = HashSet::new();
    for mut d in parsed.devices {
        if d.id.trim().is_empty() || !seen_devices.insert(d.id.clone()) {
            d.id = next_id("dev");
            seen_devices.insert(d.id.clone());
        }
        if !seen_groups.contains(&d.group_id) {
            d.group_id = fallback_group_id.clone();
        }
        if d.credential_mode == CredentialMode::Shared {
            let valid_prof = d
                .credential_profile_id
                .as_deref()
                .map(|pid| seen_profiles.contains(pid))
                .unwrap_or(false);
            if !valid_prof {
                d.credential_mode = CredentialMode::None;
                d.credential_profile_id = None;
            }
        }
        d.warn_local_ms = d.warn_local_ms.max(5.0);
        d.warn_internet_ms = d.warn_internet_ms.max(10.0);
        if d.history.len() > MAX_HISTORY_SAMPLES {
            let drop_n = d.history.len() - MAX_HISTORY_SAMPLES;
            d.history.drain(0..drop_n);
        }
        sanitize_device_for_capabilities(&mut d);
        devices.push(d);
    }
    break_parent_cycles(&mut devices);

    let mut events = parsed.events;
    if events.len() > MAX_EVENTS {
        events.truncate(MAX_EVENTS);
    }

    let mut settings = parsed.settings;
    settings.poll_interval_sec = settings.poll_interval_sec.clamp(2, 300);
    settings.ssh_poll_interval_sec = settings.ssh_poll_interval_sec.clamp(15, 600);

    Ok(AppState {
        schema_version: SCHEMA_VERSION,
        devices,
        groups,
        credential_profiles,
        events,
        settings,
    })
}

pub fn load_state_from_path(path: &Path) -> (AppState, Option<String>) {
    match fs::read_to_string(path) {
        Ok(raw) => match parse_import_json(&raw) {
            Ok(st) => (st, None),
            Err(err) => {
                let backup = path.with_file_name(format!(
                    "{}.corrupt",
                    path.file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("state.json")
                ));
                let _ = fs::copy(path, &backup);
                let mut initial = create_initial_state();
                initial.settings.simulation_mode = false;
                initial.events.clear();
                clear_metrics_for_real_mode(&mut initial);
                (
                    initial,
                    Some(format!(
                        "Se detectó un archivo de estado dañado ({}). Se respaldó una copia y se inició limpio.",
                        err
                    )),
                )
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut initial = create_initial_state();
            initial.settings.simulation_mode = false;
            initial.events.clear();
            clear_metrics_for_real_mode(&mut initial);
            (initial, None)
        }
        Err(e) => {
            let mut initial = create_initial_state();
            initial.settings.simulation_mode = false;
            initial.events.clear();
            clear_metrics_for_real_mode(&mut initial);
            (
                initial,
                Some(format!("No se pudo leer el estado guardado: {}", e)),
            )
        }
    }
}

pub fn load_state_with_warning() -> (AppState, Option<String>) {
    let path = state_file_path();
    load_state_from_path(&path)
}

pub fn save_state(state: &AppState) {
    let path = state_file_path();
    if let Ok(json) = build_export_json(state) {
        let _ = atomic_write_text(&path, &json);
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
        assert_eq!(get_diagnosis_label(mk).as_deref(), Some("Sin respuesta local"));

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
        let ping_cmd = get_quick_commands(mk);
        assert!(ping_cmd[0].contains("interface=WAN1"));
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

        // grp-hosts tiene una PC (compatible con SSH/credenciales) y un destino por dominio (no compatible)
        let assigned_hosts = assign_profile_to_group(&mut st, "grp-hosts", "cred-mikrotik").unwrap();
        assert_eq!(assigned_hosts, 1);
        let pc = st.devices.iter().find(|d| d.id == "dev-pc-admin").unwrap();
        let dom = st.devices.iter().find(|d| d.id == "dev-dom-dns").unwrap();
        assert_eq!(pc.credential_mode, CredentialMode::Shared);
        assert_eq!(dom.credential_mode, CredentialMode::None);
        // grp-core incluye equipos compatibles con credenciales
        let updated = assign_profile_to_group(&mut st, "grp-core", "cred-mikrotik").unwrap();
        assert!(updated >= 1);
    }

    #[test]
    fn sparkline_path_commands_valid() {
        let st = create_initial_state();
        let mk = st.devices.iter().find(|d| d.id == "dev-mk-core").unwrap();
        let cmds = build_line_path_commands(&mk.history, false, 180.0, 44.0, series_max_ms(&mk.history, false));
        assert!(cmds.starts_with('M'));
        assert!(cmds.contains('L'));
        let ext = build_line_path_commands(&mk.history, true, 180.0, 44.0, series_max_ms(&mk.history, true));
        assert!(ext.starts_with('M'));
        assert!(ext.contains('L'));
    }

    #[test]
    fn accent_with_system_rgb_computes_contrast() {
        let acc_dark = resolve_accent_with_system(AccentPresetId::Auto, ThemeMode::Dark, Some((255, 140, 0)));
        assert_eq!(acc_dark.label, "Automático");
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
            false,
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
        let bars = build_loss_bars_path_for(&patio.history, false, 240.0, 56.0, 14.0);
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
                resolved_ip: Some("192.168.88.1".into()),
                dns_error: None,
                ts: now,
            },
            ProbeResult {
                device_id: "dev-ap-patio".into(),
                local_ms: None,
                jitter_ms: 0.0,
                packet_loss_pct: 100.0,
                method: ProbeMethod::None,
                resolved_ip: Some("192.168.88.22".into()),
                dns_error: None,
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
        assert_eq!(mk.metrics.external_status, ExternalCheckStatus::PendingSsh);
        assert_eq!(mk.metrics.cpu_pct, None);
        assert_eq!(get_diagnosis_label_for_mode(mk, false), None);

        let patio = st.devices.iter().find(|d| d.id == "dev-ap-patio").unwrap();
        assert_eq!(patio.status, DeviceStatus::Offline);
        assert_eq!(patio.metrics.packet_loss_pct, 100.0);
        assert_eq!(patio.metrics.external_status, ExternalCheckStatus::Unavailable);
    }

    // -------------------------------------------------------------------------
    // Los 10 escenarios de aceptación requeridos por tipo y dirección
    // -------------------------------------------------------------------------

    #[test]
    fn scenario_01_mikrotik_local_and_remote_enabled() {
        let caps = element_capabilities(DeviceType::Mikrotik);
        assert!(caps.supports_remote_ping);
        assert!(caps.supports_outbound_interface);
        assert!(caps.supports_ssh_terminal);
        let st = create_initial_state();
        let mk = st.devices.iter().find(|d| d.id == "dev-mk-core").unwrap();
        assert!(effective_remote_ping_enabled(mk));
        assert!(mk.metrics.local_ms.is_some());
        assert!(mk.metrics.internet_ms.is_some());
        assert!(mk.metrics.external_packet_loss_pct.is_some());
        assert_eq!(mk.outbound_interface, "WAN1");
    }

    #[test]
    fn scenario_02_mikrotik_local_only_preserves_saved_remote_config() {
        let mut st = create_initial_state();
        let mut secrets = SessionSecrets::default();
        let input = DeviceFormInput {
            name: "MikroTik Core CCR".into(),
            host: "192.168.88.1".into(),
            device_type: DeviceType::Mikrotik,
            group_id: "grp-core".into(),
            parent_id: Some("dev-wan-1".into()),
            protocol: ProtocolType::Ssh,
            port: 22,
            username: "lagping_ro".into(),
            credential_mode: CredentialMode::Shared,
            credential_profile_id: Some("cred-mikrotik".into()),
            session_password: None,
            save_in_windows: false,
            ssh_legacy_algos: false,
            internet_target: "8.8.8.8".into(),
            supports_internet_ping: false,
            outbound_interface: "WAN2".into(),
            wan_interface_label: String::new(),
            warn_local_ms: 15.0,
            warn_internet_ms: 85.0,
            model: "CCR2004".into(),
            notes: String::new(),
        };
        update_device(&mut st, &mut secrets, "dev-mk-core", input).unwrap();
        let mk = st.devices.iter().find(|d| d.id == "dev-mk-core").unwrap();
        assert!(!effective_remote_ping_enabled(mk));
        assert_eq!(mk.metrics.external_status, ExternalCheckStatus::Disabled);
        assert_eq!(mk.metrics.internet_ms, None);
        // Valores guardados conservados intactos
        assert_eq!(mk.internet_target, "8.8.8.8");
        assert_eq!(mk.outbound_interface, "WAN2");
    }

    #[test]
    fn scenario_03_ubiquiti_local_and_remote_enabled() {
        let caps = element_capabilities(DeviceType::Ubnt);
        assert!(caps.supports_remote_ping);
        assert!(!caps.supports_outbound_interface);
        let st = create_initial_state();
        let ub = st.devices.iter().find(|d| d.id == "dev-ubnt-torre").unwrap();
        assert!(effective_remote_ping_enabled(ub));
        assert!(ub.metrics.local_ms.is_some());
        assert!(ub.metrics.internet_ms.is_some());
    }

    #[test]
    fn scenario_04_switch_local_only_disallows_remote_ping() {
        let caps = element_capabilities(DeviceType::Switch);
        assert!(!caps.supports_remote_ping);
        let st = create_initial_state();
        let sw = st.devices.iter().find(|d| d.id == "dev-sw-main").unwrap();
        assert!(!effective_remote_ping_enabled(sw));
        assert_eq!(sw.metrics.external_status, ExternalCheckStatus::Unavailable);
        assert_eq!(sw.metrics.internet_ms, None);
    }

    #[test]
    fn scenario_05_pc_local_only_icmp() {
        let caps = element_capabilities(DeviceType::Pc);
        assert!(!caps.supports_remote_ping);
        assert!(caps.allowed_protocols.contains(&ProtocolType::Icmp));
        let st = create_initial_state();
        let pc = st.devices.iter().find(|d| d.id == "dev-pc-admin").unwrap();
        assert_eq!(pc.protocol, ProtocolType::Icmp);
        assert_eq!(pc.port, 0);
        assert!(!effective_remote_ping_enabled(pc));
    }

    #[test]
    fn scenario_06_ip_target_no_ssh_no_remote_ping() {
        let mut st = create_initial_state();
        let mut secrets = SessionSecrets::default();
        let mut rng = Rng::new(7);
        let id = add_device(
            &mut st,
            &mut secrets,
            DeviceFormInput {
                name: "DNS Google".into(),
                host: "8.8.8.8".into(),
                device_type: DeviceType::IpTarget,
                group_id: "grp-hosts".into(),
                parent_id: None,
                protocol: ProtocolType::Ssh, // debe normalizarse a ICMP
                port: 22,
                username: "admin".into(),
                credential_mode: CredentialMode::Custom,
                credential_profile_id: None,
                session_password: Some(Zeroizing::new("no_usar".into())),
                save_in_windows: true,
                ssh_legacy_algos: true,
                internet_target: "1.1.1.1".into(),
                supports_internet_ping: true, // debe ser ignorado por capacidades
                outbound_interface: "WAN1".into(),
                wan_interface_label: String::new(),
                warn_local_ms: 80.0,
                warn_internet_ms: 100.0,
                model: String::new(),
                notes: String::new(),
            },
            &mut rng,
        )
        .unwrap();
        let d = st.devices.iter().find(|x| x.id == id).unwrap();
        assert_eq!(d.protocol, ProtocolType::Icmp);
        assert_eq!(d.port, 0);
        assert_eq!(d.credential_mode, CredentialMode::None);
        assert!(!effective_remote_ping_enabled(d));
        assert!(!secrets.has_device_secret(&id));
    }

    #[test]
    fn scenario_07_domain_target_handles_dns_error_and_resolution() {
        let mut st = create_initial_state();
        st.settings.simulation_mode = false;
        clear_metrics_for_real_mode(&mut st);
        let now = now_ms();
        let evs = apply_probe_results(
            &mut st,
            &[ProbeResult {
                device_id: "dev-dom-dns".into(),
                local_ms: None,
                jitter_ms: 0.0,
                packet_loss_pct: 100.0,
                method: ProbeMethod::None,
                resolved_ip: None,
                dns_error: Some("No se pudo resolver one.one.one.one".into()),
                ts: now,
            }],
        );
        assert_eq!(evs[0].title, "Error de DNS");
        let dom = st.devices.iter().find(|d| d.id == "dev-dom-dns").unwrap();
        let (_, lbl) = visual_status(dom, false);
        assert_eq!(lbl, "Sin respuesta (DNS)");

        apply_probe_results(
            &mut st,
            &[ProbeResult {
                device_id: "dev-dom-dns".into(),
                local_ms: Some(19.5),
                jitter_ms: 1.2,
                packet_loss_pct: 0.0,
                method: ProbeMethod::Icmp,
                resolved_ip: Some("1.1.1.1".into()),
                dns_error: None,
                ts: now + 5000,
            }],
        );
        let dom2 = st.devices.iter().find(|d| d.id == "dev-dom-dns").unwrap();
        assert_eq!(dom2.status, DeviceStatus::Online);
        assert_eq!(dom2.metrics.last_resolved_ip.as_deref(), Some("1.1.1.1"));
        assert_eq!(dom2.metrics.local_probe_method, "DNS+ICMP");
    }

    #[test]
    fn scenario_08_wan_connection_direct_probe_with_interface_label() {
        let caps = element_capabilities(DeviceType::Wan);
        assert!(caps.is_wan_connection);
        assert!(!caps.supports_ssh_terminal);
        assert!(!caps.supports_remote_ping);
        assert_eq!(caps.local_label, "Latencia");
        let st = create_initial_state();
        let wan = st.devices.iter().find(|d| d.id == "dev-wan-1").unwrap();
        assert_eq!(wan.wan_interface_label, "WAN1 · Fibra");
        assert!(!effective_remote_ping_enabled(wan));
        assert!(wan.metrics.local_ms.is_some());
    }

    #[test]
    fn scenario_09_device_offline_locally_preserves_historical_remote_results() {
        let mut st = create_initial_state();
        let prev_ext = st
            .devices
            .iter()
            .find(|d| d.id == "dev-mk-core")
            .unwrap()
            .metrics
            .internet_ms;
        assert!(prev_ext.is_some());
        apply_probe_results(
            &mut st,
            &[ProbeResult {
                device_id: "dev-mk-core".into(),
                local_ms: None,
                jitter_ms: 0.0,
                packet_loss_pct: 100.0,
                method: ProbeMethod::None,
                resolved_ip: Some("192.168.88.1".into()),
                dns_error: None,
                ts: now_ms(),
            }],
        );
        let mk = st.devices.iter().find(|d| d.id == "dev-mk-core").unwrap();
        assert_eq!(mk.status, DeviceStatus::Offline);
        // La última métrica externa histórica permanece diferenciada sin falsificar un nuevo dato
        assert_eq!(mk.metrics.internet_ms, prev_ext);
    }

    #[test]
    fn scenario_10_device_online_locally_external_failed_not_marked_offline() {
        let mut st = create_initial_state();
        let mk = st.devices.iter_mut().find(|d| d.id == "dev-mk-core").unwrap();
        mk.metrics.local_ms = Some(1.4);
        mk.metrics.packet_loss_pct = 0.0;
        mk.metrics.internet_ms = None;
        mk.metrics.external_packet_loss_pct = Some(100.0);
        mk.metrics.external_status = ExternalCheckStatus::Failed;
        let sample = LatencySample {
            ts: now_ms(),
            local_ms: Some(1.4),
            internet_ms: None,
            packet_loss_pct: 0.0,
            external_packet_loss_pct: Some(100.0),
        };
        mk.status = evaluate_status(mk, &sample);
        assert_eq!(mk.status, DeviceStatus::Degraded);
        let (k, lbl) = visual_status(mk, true);
        assert_eq!(k, "external_failed");
        assert_eq!(lbl, "Conectividad externa fallida");
    }

    #[test]
    fn apply_ssh_metrics_updates_wan_cpu_uptime_without_marking_local_offline() {
        let mut st = create_initial_state();
        st.settings.simulation_mode = false;
        clear_metrics_for_real_mode(&mut st);
        let now = now_ms();
        apply_probe_results(
            &mut st,
            &[ProbeResult {
                device_id: "dev-mk-core".into(),
                local_ms: Some(1.6),
                jitter_ms: 0.2,
                packet_loss_pct: 0.0,
                method: ProbeMethod::Icmp,
                resolved_ip: Some("192.168.88.1".into()),
                dns_error: None,
                ts: now,
            }],
        );

        let evs = apply_ssh_metrics_result(
            &mut st,
            &SshMetricsResult {
                device_id: "dev-mk-core".into(),
                internet_ms: Some(27.4),
                external_packet_loss_pct: Some(0.0),
                external_status: ExternalCheckStatus::Ok,
                cpu_pct: Some(19),
                uptime_text: Some("5d 2h 10m".into()),
                model: Some("CCR2004-16G-2S+".into()),
                firmware: Some("7.16.2".into()),
                error_detail: None,
                host_key_mismatch: None,
                ts: now + 2000,
            },
        );
        assert!(evs.is_empty());
        let mk = st.devices.iter().find(|d| d.id == "dev-mk-core").unwrap();
        assert_eq!(mk.status, DeviceStatus::Online);
        assert_eq!(mk.metrics.internet_ms, Some(27.4));
        assert_eq!(mk.metrics.cpu_pct, Some(19));
        assert_eq!(mk.metrics.uptime_text, "5d 2h 10m");
        assert_eq!(mk.firmware, "7.16.2");

        // Un fallo posterior de SSH no debe marcar el equipo como Offline local ni borrar CPU
        let evs2 = apply_ssh_metrics_result(
            &mut st,
            &SshMetricsResult {
                device_id: "dev-mk-core".into(),
                internet_ms: None,
                external_packet_loss_pct: None,
                external_status: ExternalCheckStatus::HostKeyChanged,
                cpu_pct: None,
                uptime_text: None,
                model: None,
                firmware: None,
                error_detail: Some("La huella SSH cambió.".into()),
                host_key_mismatch: None,
                ts: now + 32000,
            },
        );
        assert_eq!(evs2.len(), 1);
        assert_eq!(evs2[0].severity, EventSeverity::Critical);
        let mk2 = st.devices.iter().find(|d| d.id == "dev-mk-core").unwrap();
        assert_ne!(mk2.status, DeviceStatus::Offline);
        assert_eq!(mk2.metrics.external_status, ExternalCheckStatus::HostKeyChanged);
        assert_eq!(mk2.metrics.cpu_pct, Some(19));

        // Un sondeo local ICMP posterior no debe borrar las métricas SSH ya recogidas
        apply_probe_results(
            &mut st,
            &[ProbeResult {
                device_id: "dev-mk-core".into(),
                local_ms: Some(1.5),
                jitter_ms: 0.1,
                packet_loss_pct: 0.0,
                method: ProbeMethod::Icmp,
                resolved_ip: Some("192.168.88.1".into()),
                dns_error: None,
                ts: now + 37000,
            }],
        );
        let mk3 = st.devices.iter().find(|d| d.id == "dev-mk-core").unwrap();
        assert_eq!(mk3.metrics.external_status, ExternalCheckStatus::HostKeyChanged);
        assert_eq!(mk3.metrics.cpu_pct, Some(19));
        assert_eq!(mk3.metrics.uptime_text, "5d 2h 10m");
    }

    #[test]
    fn json_backup_never_exports_secrets_even_with_windows_flag() {
        let mut st = create_initial_state();
        st.credential_profiles[0].save_in_windows = true;
        st.devices[1].save_in_windows = true;
        let json = build_export_json(&st).unwrap();
        assert!(!json.contains("password"));
        assert!(!json.contains("sessionPassword"));
        assert!(json.contains("saveInWindows"));
    }

    #[test]
    fn next_id_is_monotonic_and_unique() {
        let a = next_id("dev");
        let b = next_id("dev");
        assert_ne!(a, b);
    }

    #[test]
    fn add_device_real_mode_clears_jitter_and_online_kpi() {
        let mut st = create_initial_state();
        st.settings.simulation_mode = false;
        st.devices.clear();
        let mut secrets = SessionSecrets::default();
        let mut rng = Rng::new(99);
        let group_id = st.groups[0].id.clone();
        let id = add_device(
            &mut st,
            &mut secrets,
            DeviceFormInput {
                name: "MK Real".into(),
                host: "10.0.0.1".into(),
                device_type: DeviceType::Mikrotik,
                group_id,
                parent_id: None,
                protocol: ProtocolType::Ssh,
                port: 22,
                username: "admin".into(),
                credential_mode: CredentialMode::None,
                credential_profile_id: None,
                session_password: None,
                save_in_windows: false,
                ssh_legacy_algos: false,
                internet_target: "1.1.1.1".into(),
                supports_internet_ping: true,
                outbound_interface: "default".into(),
                wan_interface_label: String::new(),
                warn_local_ms: 40.0,
                warn_internet_ms: 95.0,
                model: String::new(),
                notes: String::new(),
            },
            &mut rng,
        )
        .unwrap();
        let dev = st.devices.iter().find(|d| d.id == id).unwrap();
        assert_eq!(dev.metrics.jitter_ms, 0.0);
        assert!(dev.history.is_empty());
        assert_eq!(compute_dashboard_summary(&st).online, 0);
    }

    #[test]
    fn update_device_clears_stale_wan_and_system_metrics() {
        let mut st = create_initial_state();
        let mut secrets = SessionSecrets::default();
        let mk_before = st.devices.iter().find(|d| d.id == "dev-mk-core").unwrap().clone();
        assert!(mk_before.metrics.internet_ms.is_some());

        update_device(
            &mut st,
            &mut secrets,
            "dev-mk-core",
            DeviceFormInput {
                name: mk_before.name,
                host: "10.99.99.1".into(),
                device_type: mk_before.device_type,
                group_id: mk_before.group_id,
                parent_id: mk_before.parent_id,
                protocol: mk_before.protocol,
                port: mk_before.port,
                username: mk_before.username,
                credential_mode: mk_before.credential_mode,
                credential_profile_id: mk_before.credential_profile_id,
                session_password: None,
                save_in_windows: mk_before.save_in_windows,
                ssh_legacy_algos: mk_before.ssh_legacy_algos,
                internet_target: mk_before.internet_target,
                supports_internet_ping: true,
                outbound_interface: mk_before.outbound_interface,
                wan_interface_label: mk_before.wan_interface_label,
                warn_local_ms: mk_before.warn_local_ms,
                warn_internet_ms: mk_before.warn_internet_ms,
                model: mk_before.model,
                notes: mk_before.notes,
            },
        )
        .unwrap();
        let mk_after = st.devices.iter().find(|d| d.id == "dev-mk-core").unwrap();
        assert_eq!(mk_after.metrics.internet_ms, None);
        assert_eq!(mk_after.metrics.avg_internet_ms, None);
        assert_eq!(mk_after.metrics.cpu_pct, None);
        assert_eq!(mk_after.metrics.uptime_text, "—");
    }

    #[test]
    fn parse_import_json_sanitizes_cycles_duplicates_and_bounds() {
        let mut st = create_initial_state();
        st.settings.poll_interval_sec = 0;
        st.settings.ssh_poll_interval_sec = 1;
        st.devices[0].parent_id = Some(st.devices[1].id.clone());
        st.devices[1].parent_id = Some(st.devices[0].id.clone());
        st.devices[2].id = st.devices[0].id.clone();
        st.devices[2].group_id = "grp-inexistente".into();

        let json = build_export_json(&st).unwrap();
        let imported = parse_import_json(&json).unwrap();
        assert_eq!(imported.settings.poll_interval_sec, 2);
        assert_eq!(imported.settings.ssh_poll_interval_sec, 15);

        let unique_ids: HashSet<_> = imported.devices.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(unique_ids.len(), imported.devices.len());
        assert!(imported.devices.iter().all(|d| d.parent_id.is_none() || imported.devices.iter().any(|p| Some(p.id.as_str()) == d.parent_id.as_deref())));
        assert!(imported.devices.iter().all(|d| imported.groups.iter().any(|g| g.id == d.group_id)));
    }

    #[test]
    fn load_state_backs_up_corrupt_file_with_warning() {
        let path = std::env::temp_dir().join(format!("lagping_corrupt_test_{}.json", now_ms()));
        let backup = path.with_file_name(format!(
            "{}.corrupt",
            path.file_name().unwrap().to_str().unwrap()
        ));
        let _ = fs::write(&path, "{ invalid json");
        let (_, warning) = load_state_from_path(&path);
        assert!(warning.is_some());
        assert!(backup.exists());
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&backup);
    }

    #[test]
    fn redacted_debug_never_exposes_ssh_passwords() {
        let creds = SshCredentials {
            username: "admin".into(),
            password: Zeroizing::new("SUPER_CLAVE_999".into()),
            legacy_algos: false,
        };
        let dbg = format!("{:?}", creds);
        assert!(!dbg.contains("SUPER_CLAVE_999"));
        assert!(dbg.contains("<redacted>"));
    }
}
