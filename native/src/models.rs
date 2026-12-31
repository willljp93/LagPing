use serde::{Deserialize, Serialize};
use std::fmt;
use zeroize::Zeroizing;

// Tipos planos compatibles 1:1 con src/types/app.ts

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceType {
    Mikrotik,
    #[serde(alias = "ubiquiti")]
    Ubnt,
    ApWifi,
    WifiClient,
    Switch,
    Pc,
    IpTarget,
    DomainTarget,
    #[serde(alias = "wan_connection")]
    Wan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExternalCheckStatus {
    Disabled,
    Unavailable,
    PendingSsh,
    #[default]
    InsufficientData,
    Ok,
    Degraded,
    Failed,
    AuthError,
    HostKeyChanged,
    MissingSecret,
    SshTimeout,
}

#[derive(Debug, Clone, Copy)]
pub struct ElementCapabilities {
    pub category_label: &'static str,
    pub allowed_protocols: &'static [ProtocolType],
    pub default_protocol: ProtocolType,
    pub supports_credentials: bool,
    pub supports_ssh_terminal: bool,
    pub supports_remote_ping: bool,
    pub supports_outbound_interface: bool,
    pub is_domain_target: bool,
    pub is_wan_connection: bool,
    pub local_label: &'static str,
    pub local_loss_label: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolType {
    Icmp,
    Ssh,
    ApiMikrotik,
    ApiUbnt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceStatus {
    Online,
    Degraded,
    Offline,
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultMode {
    None,
    HighLatency,
    PacketLoss,
    Offline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventSeverity {
    Critical,
    Warning,
    Recovery,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavSection {
    Dashboard,
    Topology,
    Terminal,
    Events,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowMaterial {
    Solid,
    MicaSoft,
    Acrylic,
    TranslucentStrong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentPresetId {
    Auto,
    WindowsBlue,
    Copper,
    Emerald,
    Violet,
    Teal,
    Coral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidebarMode {
    Expanded,
    Collapsed,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DashboardViewMode {
    Cards,
    Table,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextSizeOption {
    Small,
    Normal,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardColumnsOption {
    Auto,
    Cols2,
    Cols3,
    Cols4,
    Cols5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardSizeOption {
    Compact,
    Standard,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialMode {
    None,
    Shared,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalLineKind {
    Command,
    Output,
    Success,
    Error,
    Info,
}

/// Solo metadatos seguros; la contraseña vive en sesión o en el Administrador de credenciales de Windows.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialProfile {
    pub id: String,
    pub name: String,
    pub username: String,
    pub notes: String,
    #[serde(default)]
    pub save_in_windows: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatencySample {
    pub ts: i64,
    pub local_ms: Option<f64>,
    pub internet_ms: Option<f64>,
    pub packet_loss_pct: f64,
    #[serde(default)]
    pub external_packet_loss_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceMetrics {
    pub local_ms: Option<f64>,
    pub internet_ms: Option<f64>,
    pub jitter_ms: f64,
    pub packet_loss_pct: f64,
    #[serde(default)]
    pub external_packet_loss_pct: Option<f64>,
    #[serde(default)]
    pub external_status: ExternalCheckStatus,
    #[serde(default)]
    pub local_probe_method: String,
    #[serde(default)]
    pub last_resolved_ip: Option<String>,
    #[serde(default)]
    pub last_dns_error: Option<String>,
    #[serde(default)]
    pub external_last_checked_ts: Option<i64>,
    pub cpu_pct: Option<i32>,
    pub uptime_text: String,
    pub avg_local_ms: Option<f64>,
    pub min_local_ms: Option<f64>,
    pub max_local_ms: Option<f64>,
    pub avg_internet_ms: Option<f64>,
    pub min_internet_ms: Option<f64>,
    pub max_internet_ms: Option<f64>,
    pub last_checked_ts: i64,
}

fn default_outbound_interface() -> String {
    "default".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkDevice {
    pub id: String,
    pub name: String,
    pub host: String,
    #[serde(rename = "type")]
    pub device_type: DeviceType,
    pub group_id: String,
    pub parent_id: Option<String>,
    pub protocol: ProtocolType,
    pub port: u16,
    pub username: String,
    pub credential_mode: CredentialMode,
    pub credential_profile_id: Option<String>,
    pub internet_target: String,
    pub supports_internet_ping: bool,
    #[serde(default = "default_outbound_interface")]
    pub outbound_interface: String,
    #[serde(default)]
    pub wan_interface_label: String,
    #[serde(default = "default_true")]
    pub local_check_enabled: bool,
    #[serde(default)]
    pub save_in_windows: bool,
    #[serde(default)]
    pub ssh_legacy_algos: bool,
    #[serde(default)]
    pub detected_interfaces: Vec<String>,
    pub warn_local_ms: f64,
    pub warn_internet_ms: f64,
    pub model: String,
    pub firmware: String,
    pub notes: String,
    pub status: DeviceStatus,
    pub fault_mode: FaultMode,
    pub paused: bool,
    pub metrics: DeviceMetrics,
    pub history: Vec<LatencySample>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceGroup {
    pub id: String,
    pub name: String,
    pub order: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkEvent {
    pub id: String,
    pub device_id: Option<String>,
    pub device_name: String,
    pub severity: EventSeverity,
    pub title: String,
    pub detail: String,
    pub local_ms: Option<f64>,
    pub internet_ms: Option<f64>,
    pub ts: i64,
    pub read: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub accent_preset: AccentPresetId,
    pub window_material: WindowMaterial,
    pub surface_tint_pct: i32,
    pub overlay_opacity_pct: i32,
    pub sidebar_mode: SidebarMode,
    pub dashboard_view_mode: DashboardViewMode,
    pub card_columns: CardColumnsOption,
    pub card_size: CardSizeOption,
    pub text_size: TextSizeOption,
    pub high_contrast: bool,
    pub poll_interval_sec: u32,
    #[serde(default = "default_ssh_poll_interval_sec")]
    pub ssh_poll_interval_sec: u32,
    pub default_internet_target: String,
    pub global_warn_local_ms: f64,
    pub global_warn_internet_ms: f64,
    pub monitoring_active: bool,
    #[serde(default)]
    pub simulation_mode: bool,
}

fn default_ssh_poll_interval_sec() -> u32 {
    30
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub schema_version: u32,
    pub devices: Vec<NetworkDevice>,
    pub groups: Vec<DeviceGroup>,
    pub credential_profiles: Vec<CredentialProfile>,
    pub events: Vec<NetworkEvent>,
    pub settings: AppSettings,
}

#[derive(Debug, Clone, Default)]
pub struct DashboardSummary {
    pub total: usize,
    pub online: usize,
    pub degraded: usize,
    pub offline: usize,
    pub paused: usize,
    pub avg_local_ms: Option<f64>,
    pub avg_internet_ms: Option<f64>,
    pub unread_events: usize,
}

#[derive(Debug, Clone)]
pub struct DeviceFilter {
    pub search: String,
    pub group_id: String,
    pub status: String,
    pub device_type: String,
}

impl Default for DeviceFilter {
    fn default() -> Self {
        Self {
            search: String::new(),
            group_id: "all".to_string(),
            status: "all".to_string(),
            device_type: "all".to_string(),
        }
    }
}

#[derive(Clone)]
pub struct DeviceFormInput {
    pub name: String,
    pub host: String,
    pub device_type: DeviceType,
    pub group_id: String,
    pub parent_id: Option<String>,
    pub protocol: ProtocolType,
    pub port: u16,
    pub username: String,
    pub credential_mode: CredentialMode,
    pub credential_profile_id: Option<String>,
    /// Solo memoria de sesión o guardado seguro opcional en Windows; nunca se serializa en JSON.
    pub session_password: Option<Zeroizing<String>>,
    pub save_in_windows: bool,
    pub ssh_legacy_algos: bool,
    pub internet_target: String,
    pub supports_internet_ping: bool,
    pub outbound_interface: String,
    pub wan_interface_label: String,
    pub warn_local_ms: f64,
    pub warn_internet_ms: f64,
    pub model: String,
    pub notes: String,
}

impl fmt::Debug for DeviceFormInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceFormInput")
            .field("name", &self.name)
            .field("host", &self.host)
            .field("device_type", &self.device_type)
            .field("group_id", &self.group_id)
            .field("protocol", &self.protocol)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("credential_mode", &self.credential_mode)
            .field(
                "session_password",
                &self.session_password.as_ref().map(|_| "<redacted>"),
            )
            .field("save_in_windows", &self.save_in_windows)
            .field("ssh_legacy_algos", &self.ssh_legacy_algos)
            .finish()
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct EffectiveCredential {
    pub mode: CredentialMode,
    pub profile_name: Option<String>,
    pub username: String,
    pub has_password_in_session: bool,
}

#[derive(Debug, Clone)]
pub struct TerminalLine {
    pub id: String,
    pub kind: TerminalLineKind,
    pub text: String,
    pub ts: i64,
}

#[derive(Debug, Clone)]
pub struct TopologyNodeLayout {
    pub device_id: String,
    pub name: String,
    pub host: String,
    pub device_type: DeviceType,
    pub status: DeviceStatus,
    pub local_ms_label: String,
    pub internet_ms_label: String,
    pub x: f32,
    pub y: f32,
    #[allow(dead_code)]
    pub level: usize,
}

#[derive(Debug, Clone)]
pub struct TopologyEdgeLayout {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub status: DeviceStatus,
    pub latency_label: String,
}

#[derive(Debug, Clone)]
pub struct TopologyLayout {
    #[allow(dead_code)]
    pub width: f32,
    #[allow(dead_code)]
    pub height: f32,
    pub nodes: Vec<TopologyNodeLayout>,
    pub edges: Vec<TopologyEdgeLayout>,
}

#[derive(Debug, Clone)]
pub struct ToastMessage {
    pub id: String,
    pub severity: EventSeverity,
    pub title: String,
    pub detail: String,
    pub expires_at_ms: i64,
}

#[derive(Debug, Clone)]
pub struct ResolvedAccent {
    pub hex: String,
    pub soft_hex: String,
    pub contrast_hex: String,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeMethod {
    Icmp,
    Tcp,
    None,
}

#[derive(Debug, Clone)]
pub struct ProbeTarget {
    pub device_id: String,
    pub host: String,
    pub port: u16,
    pub protocol: ProtocolType,
    pub is_domain_target: bool,
}

#[derive(Debug, Clone)]
pub struct ProbeResult {
    pub device_id: String,
    pub local_ms: Option<f64>,
    pub jitter_ms: f64,
    pub packet_loss_pct: f64,
    pub method: ProbeMethod,
    pub resolved_ip: Option<String>,
    pub dns_error: Option<String>,
    pub ts: i64,
}

// -----------------------------------------------------------------------------
// Tipos SSH real (TOFU, métricas remotas, interfaces, consola y pruebas)
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownHostEntry {
    pub algorithm: String,
    pub fingerprint: String,
    pub first_seen_ts: i64,
    pub last_seen_ts: i64,
}

#[derive(Debug, Clone)]
pub struct HostKeyMismatch {
    pub host: String,
    pub port: u16,
    pub algorithm: String,
    pub previous_fingerprint: String,
    pub new_fingerprint: String,
}

#[derive(Clone)]
pub struct SshCredentials {
    pub username: String,
    pub password: Zeroizing<String>,
    pub legacy_algos: bool,
}

impl fmt::Debug for SshCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SshCredentials")
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .field("legacy_algos", &self.legacy_algos)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct SshMetricsResult {
    pub device_id: String,
    pub internet_ms: Option<f64>,
    pub external_packet_loss_pct: Option<f64>,
    pub external_status: ExternalCheckStatus,
    pub cpu_pct: Option<i32>,
    pub uptime_text: Option<String>,
    pub model: Option<String>,
    pub firmware: Option<String>,
    pub error_detail: Option<String>,
    pub host_key_mismatch: Option<HostKeyMismatch>,
    pub ts: i64,
}

#[derive(Debug, Clone)]
pub struct SshTestResult {
    pub request_id: u64,
    pub device_id: Option<String>,
    pub ok: bool,
    pub message: String,
    pub model: Option<String>,
    pub firmware: Option<String>,
    pub interfaces: Vec<String>,
    pub host_key_mismatch: Option<HostKeyMismatch>,
}

#[derive(Debug, Clone)]
pub struct SshInterfacesResult {
    pub request_id: u64,
    pub device_id: String,
    pub interfaces: Vec<String>,
    pub error: Option<String>,
    pub host_key_mismatch: Option<HostKeyMismatch>,
}

#[derive(Debug, Clone)]
pub struct SshExecResult {
    pub request_id: u64,
    pub device_id: String,
    pub command: String,
    pub ok: bool,
    pub output: String,
    pub host_key_mismatch: Option<HostKeyMismatch>,
}

#[derive(Debug, Clone)]
pub enum SshTask {
    PollDevice {
        device_id: String,
        device_type: DeviceType,
        host: String,
        port: u16,
        creds: SshCredentials,
        internet_target: String,
        outbound_interface: String,
        run_external_ping: bool,
        ts: i64,
    },
    TestConnection {
        request_id: u64,
        device_id: Option<String>,
        device_type: DeviceType,
        host: String,
        port: u16,
        creds: SshCredentials,
    },
    DetectInterfaces {
        request_id: u64,
        device_id: String,
        host: String,
        port: u16,
        creds: SshCredentials,
    },
    ExecCommand {
        request_id: u64,
        device_id: String,
        host: String,
        port: u16,
        creds: SshCredentials,
        command: String,
    },
    TrustHostKey {
        host: String,
        port: u16,
        algorithm: String,
        fingerprint: String,
    },
}

#[derive(Debug, Clone)]
pub enum SshReply {
    Metrics(SshMetricsResult),
    Test(SshTestResult),
    Interfaces(SshInterfacesResult),
    Exec(SshExecResult),
}
