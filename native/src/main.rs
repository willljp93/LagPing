#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod backend;
mod models;
mod net_probe;
mod snapshot;
mod ssh_client;
mod win_platform;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use slint::{CloseRequestResponse, Color, ModelRc, SharedString, Timer, TimerMode, VecModel};
use zeroize::Zeroizing;

use models::{
    AccentPresetId, AppState, CardColumnsOption, CardSizeOption, CredentialMode,
    DashboardViewMode, DeviceFilter, DeviceFormInput, DeviceStatus, DeviceType, EventSeverity,
    ExternalCheckStatus, FaultMode, HostKeyMismatch, NavSection, ProbeResult, ProbeTarget,
    ProtocolType, SidebarMode, SshCredentials, SshReply, SshTask, TerminalLine, TerminalLineKind,
    TextSizeOption, ThemeMode, ToastMessage, WindowMaterial,
};

slint::include_modules!();

const TOAST_TTL_MS: i64 = 4200;

pub struct AppRuntime {
    pub state: AppState,
    pub secrets: backend::SessionSecrets,
    pub active_nav: NavSection,
    pub filter: DeviceFilter,
    pub event_severity_filter: String,
    pub selected_device_id: Option<String>,
    pub terminal_device_id: Option<String>,
    pub terminal_lines: Vec<TerminalLine>,
    pub editing_device_id: Option<String>,
    pub toasts: Vec<ToastMessage>,
    pub system_accent_rgb: Option<(u8, u8, u8)>,
    pub native_backdrop_active: bool,
    pub last_poll_ms: i64,
    pub last_ssh_poll_ms: i64,
    pub poll_rx: Option<Receiver<Vec<ProbeResult>>>,
    pub poll_manual_pending: bool,
    pub ssh_worker: Option<ssh_client::SshWorker>,
    pub host_key_mismatches: HashMap<String, HostKeyMismatch>,
    pub ssh_test_seq: u64,
    pub active_ssh_test_id: Option<u64>,
    pub active_ssh_ifaces_id: Option<u64>,
    pub active_ssh_exec_id: Option<u64>,
    pub ssh_in_flight: HashSet<String>,
    pub saved_win_profiles: HashSet<String>,
    pub saved_win_devices: HashSet<String>,
    pub settings_save_due_ms: Option<i64>,
    pub bg_notify: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl AppRuntime {
    pub fn new(state: AppState) -> Self {
        let initial_term_id = state
            .devices
            .iter()
            .find(|d| d.id == "dev-mk-core")
            .or_else(|| state.devices.first())
            .map(|d| d.id.clone());

        let init_lines = vec![TerminalLine {
            id: "term-init".to_string(),
            kind: TerminalLineKind::Info,
            text: "Consola lista · Escribe \"help\" o elige un comando rápido.".to_string(),
            ts: backend::now_ms(),
        }];

        let mut rt = Self {
            state,
            secrets: backend::SessionSecrets::default(),
            active_nav: NavSection::Dashboard,
            filter: DeviceFilter::default(),
            event_severity_filter: "all".to_string(),
            selected_device_id: None,
            terminal_device_id: initial_term_id,
            terminal_lines: init_lines,
            editing_device_id: None,
            toasts: Vec::new(),
            system_accent_rgb: None,
            native_backdrop_active: false,
            last_poll_ms: backend::now_ms(),
            last_ssh_poll_ms: 0,
            poll_rx: None,
            poll_manual_pending: false,
            ssh_worker: None,
            host_key_mismatches: HashMap::new(),
            ssh_test_seq: 0,
            active_ssh_test_id: None,
            active_ssh_ifaces_id: None,
            active_ssh_exec_id: None,
            ssh_in_flight: HashSet::new(),
            saved_win_profiles: HashSet::new(),
            saved_win_devices: HashSet::new(),
            settings_save_due_ms: None,
            bg_notify: None,
        };
        rt.refresh_saved_win_profiles();
        rt.refresh_saved_win_devices();
        rt
    }

    pub fn refresh_saved_win_profiles(&mut self) {
        self.saved_win_profiles.clear();
        for p in &self.state.credential_profiles {
            if backend::has_profile_saved_in_windows(p) {
                self.saved_win_profiles.insert(p.id.clone());
            }
        }
    }

    pub fn refresh_saved_win_devices(&mut self) {
        self.saved_win_devices.clear();
        for d in &self.state.devices {
            if backend::has_device_saved_in_windows(d) {
                self.saved_win_devices.insert(d.id.clone());
            }
        }
    }

    pub fn push_toast(&mut self, severity: EventSeverity, title: String, detail: String) {
        let now = backend::now_ms();
        self.toasts.push(ToastMessage {
            id: backend::next_id("t"),
            severity,
            title,
            detail,
            expires_at_ms: now + TOAST_TTL_MS,
        });
        if self.toasts.len() > 3 {
            let overflow = self.toasts.len() - 3;
            self.toasts.drain(0..overflow);
        }
    }
}

fn ssh_port_for(protocol: ProtocolType, port: u16) -> u16 {
    if protocol == ProtocolType::Ssh && port > 0 {
        port
    } else {
        22
    }
}

fn parse_hex_color(hex: &str) -> Color {
    let clean = hex.trim_start_matches('#');
    if clean.len() == 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(96);
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(205);
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(255);
        return Color::from_rgb_u8(r, g, b);
    }
    Color::from_rgb_u8(96, 205, 255)
}

fn status_key(s: DeviceStatus) -> &'static str {
    match s {
        DeviceStatus::Online => "online",
        DeviceStatus::Degraded => "degraded",
        DeviceStatus::Offline => "offline",
        DeviceStatus::Paused => "paused",
    }
}

fn type_key(t: DeviceType) -> &'static str {
    backend::device_type_key(t)
}

fn parse_device_type(id: &str) -> DeviceType {
    match id {
        "mikrotik" => DeviceType::Mikrotik,
        "ubnt" | "ubiquiti" => DeviceType::Ubnt,
        "ap_wifi" => DeviceType::ApWifi,
        "wifi_client" => DeviceType::WifiClient,
        "switch" => DeviceType::Switch,
        "pc" => DeviceType::Pc,
        "ip_target" => DeviceType::IpTarget,
        "domain_target" => DeviceType::DomainTarget,
        "wan" | "wan_connection" => DeviceType::Wan,
        _ => DeviceType::Mikrotik,
    }
}

fn apply_form_type_capabilities(u: &AppWindow, dt: DeviceType) {
    let caps = backend::element_capabilities(dt);
    u.set_form_remote_supported(caps.supports_remote_ping);
    u.set_form_interface_supported(caps.supports_outbound_interface);
    u.set_form_creds_supported(caps.supports_credentials);
    u.set_form_is_wan(caps.is_wan_connection);
    u.set_form_is_domain(caps.is_domain_target);

    let current_proto = parse_protocol(u.get_form_protocol_id().as_str());
    let next_proto = if caps.allowed_protocols.contains(&current_proto) {
        current_proto
    } else {
        caps.default_protocol
    };
    u.set_form_protocol_id(SharedString::from(protocol_key(next_proto)));
    u.set_form_protocol_label(SharedString::from(backend::protocol_label(next_proto)));
    if next_proto != current_proto || (next_proto == ProtocolType::Icmp && u.get_form_port().as_str() != "") {
        let def_p = backend::default_port(next_proto);
        u.set_form_port(SharedString::from(if def_p > 0 {
            def_p.to_string()
        } else {
            String::new()
        }));
    }
}

fn protocol_picker_label(p: ProtocolType) -> &'static str {
    match p {
        ProtocolType::Ssh => "SSH (puerto 22)",
        ProtocolType::ApiMikrotik => "API RouterOS (puerto 8728)",
        ProtocolType::ApiUbnt => "API UBNT (puerto 443)",
        ProtocolType::Icmp => "ICMP (Ping)",
    }
}

fn protocol_key(p: ProtocolType) -> &'static str {
    match p {
        ProtocolType::Icmp => "icmp",
        ProtocolType::Ssh => "ssh",
        ProtocolType::ApiMikrotik => "api_mikrotik",
        ProtocolType::ApiUbnt => "api_ubnt",
    }
}

fn parse_protocol(id: &str) -> ProtocolType {
    match id {
        "icmp" => ProtocolType::Icmp,
        "api_mikrotik" => ProtocolType::ApiMikrotik,
        "api_ubnt" => ProtocolType::ApiUbnt,
        _ => ProtocolType::Ssh,
    }
}

fn severity_key(s: EventSeverity) -> &'static str {
    match s {
        EventSeverity::Critical => "critical",
        EventSeverity::Warning => "warning",
        EventSeverity::Recovery => "recovery",
        EventSeverity::Info => "info",
    }
}

fn fault_key(f: FaultMode) -> &'static str {
    match f {
        FaultMode::None => "none",
        FaultMode::HighLatency => "high_latency",
        FaultMode::PacketLoss => "packet_loss",
        FaultMode::Offline => "offline",
    }
}

fn nav_key(n: NavSection) -> (&'static str, &'static str) {
    match n {
        NavSection::Dashboard => ("dashboard", "Equipos"),
        NavSection::Topology => ("topology", "Topología"),
        NavSection::Terminal => ("terminal", "Consola"),
        NavSection::Events => ("events", "Eventos"),
        NavSection::Settings => ("settings", "Ajustes"),
    }
}

fn accent_key(a: AccentPresetId) -> &'static str {
    match a {
        AccentPresetId::Auto => "auto",
        AccentPresetId::WindowsBlue => "windows_blue",
        AccentPresetId::Copper => "copper",
        AccentPresetId::Emerald => "emerald",
        AccentPresetId::Violet => "violet",
        AccentPresetId::Teal => "teal",
        AccentPresetId::Coral => "coral",
    }
}

fn material_key(m: WindowMaterial) -> &'static str {
    match m {
        WindowMaterial::Solid => "solid",
        WindowMaterial::MicaSoft => "mica_soft",
        WindowMaterial::Acrylic => "acrylic",
        WindowMaterial::TranslucentStrong => "translucent_strong",
    }
}

fn cols_key(c: CardColumnsOption) -> &'static str {
    match c {
        CardColumnsOption::Auto => "auto",
        CardColumnsOption::Cols2 => "2",
        CardColumnsOption::Cols3 => "3",
        CardColumnsOption::Cols4 => "4",
        CardColumnsOption::Cols5 => "5",
    }
}

fn size_key(s: CardSizeOption) -> &'static str {
    match s {
        CardSizeOption::Compact => "compact",
        CardSizeOption::Standard => "standard",
        CardSizeOption::Large => "large",
    }
}

fn text_size_key(s: TextSizeOption) -> &'static str {
    match s {
        TextSizeOption::Small => "small",
        TextSizeOption::Normal => "normal",
        TextSizeOption::Large => "large",
    }
}

fn sidebar_key(s: SidebarMode) -> &'static str {
    match s {
        SidebarMode::Expanded => "expanded",
        SidebarMode::Collapsed => "collapsed",
        SidebarMode::Hidden => "hidden",
    }
}

fn opt(id: &str, label: &str) -> SelectOptionItem {
    SelectOptionItem {
        id: SharedString::from(id),
        label: SharedString::from(label),
        is_header: false,
    }
}

fn opt_header(label: &str) -> SelectOptionItem {
    SelectOptionItem {
        id: SharedString::from("__header__"),
        label: SharedString::from(label),
        is_header: true,
    }
}

fn status_filter_label(id: &str) -> &'static str {
    match id {
        "online" => "En línea",
        "degraded" => "Latencia elevada",
        "offline" => "Sin respuesta",
        "paused" => "En pausa",
        _ => "Todos",
    }
}

fn type_filter_label(id: &str) -> &'static str {
    if id == "all" || id.is_empty() {
        return "Todos";
    }
    match id {
        "mikrotik" => backend::device_type_label(DeviceType::Mikrotik),
        "ubnt" | "ubiquiti" => backend::device_type_label(DeviceType::Ubnt),
        "ap_wifi" => backend::device_type_label(DeviceType::ApWifi),
        "wifi_client" => backend::device_type_label(DeviceType::WifiClient),
        "switch" => backend::device_type_label(DeviceType::Switch),
        "pc" => backend::device_type_label(DeviceType::Pc),
        "ip_target" => backend::device_type_label(DeviceType::IpTarget),
        "domain_target" => backend::device_type_label(DeviceType::DomainTarget),
        "wan" | "wan_connection" => backend::device_type_label(DeviceType::Wan),
        _ => "Todos",
    }
}

fn tray_tooltip(rt: &AppRuntime) -> String {
    let sum = backend::compute_dashboard_summary(&rt.state);
    format!(
        "LagPing · {} en línea · {} incidencias · {}",
        sum.online,
        sum.degraded + sum.offline,
        if rt.state.settings.monitoring_active {
            "Monitoreo activo"
        } else {
            "En pausa"
        }
    )
}

fn grouped_type_options(include_all: bool) -> Vec<SelectOptionItem> {
    let mut items = Vec::new();
    if include_all {
        items.push(opt("all", "Todos"));
    }
    let mut last_cat = "";
    for &dt in backend::ALL_DEVICE_TYPES_GROUPED {
        let cat = backend::element_capabilities(dt).category_label;
        if cat != last_cat {
            items.push(opt_header(cat));
            last_cat = cat;
        }
        items.push(opt(backend::device_type_key(dt), backend::device_type_label(dt)));
    }
    items
}

fn build_picker_options(
    rt: &AppRuntime,
    picker: &str,
    form_type_id: &str,
    form_outbound_iface: &str,
) -> (&'static str, String, Vec<SelectOptionItem>) {
    match picker {
        "filter_group" => {
            let mut items = vec![opt("all", "Todos los grupos")];
            for g in &rt.state.groups {
                items.push(opt(&g.id, &g.name));
            }
            ("Filtrar por grupo", rt.filter.group_id.clone(), items)
        }
        "filter_status" => (
            "Filtrar por estado",
            rt.filter.status.clone(),
            vec![
                opt("all", "Todos"),
                opt("online", "En línea"),
                opt("degraded", "Latencia elevada"),
                opt("offline", "Sin respuesta"),
                opt("paused", "En pausa"),
            ],
        ),
        "filter_type" => (
            "Filtrar por tipo de elemento",
            rt.filter.device_type.clone(),
            grouped_type_options(true),
        ),
        "batch_profile" => {
            let items = rt
                .state
                .credential_profiles
                .iter()
                .map(|p| opt(&p.id, &format!("{} (@{})", p.name, p.username)))
                .collect();
            ("Asignar perfil al grupo", String::new(), items)
        }
        "term_device" => {
            let items = rt
                .state
                .devices
                .iter()
                .filter(|d| backend::element_capabilities(d.device_type).supports_ssh_terminal)
                .map(|d| opt(&d.id, &format!("{} ({})", d.name, d.host)))
                .collect();
            (
                "Seleccionar equipo SSH",
                rt.terminal_device_id.clone().unwrap_or_default(),
                items,
            )
        }
        "wan_target" => {
            let items = backend::INTERNET_TARGET_OPTIONS
                .iter()
                .map(|t| opt(t, t))
                .collect();
            (
                "Destino externo predeterminado",
                rt.state.settings.default_internet_target.clone(),
                items,
            )
        }
        "form_type" => (
            "Tipo de elemento",
            String::new(),
            grouped_type_options(false),
        ),
        "form_group" => {
            let items = rt
                .state
                .groups
                .iter()
                .map(|g| opt(&g.id, &g.name))
                .collect();
            ("Grupo del elemento", String::new(), items)
        }
        "form_parent" => {
            let mut items = vec![opt("", "Sin equipo principal")];
            for d in &rt.state.devices {
                if rt.editing_device_id.as_deref() != Some(d.id.as_str()) {
                    items.push(opt(&d.id, &format!("{} ({})", d.name, d.host)));
                }
            }
            ("Equipo principal", String::new(), items)
        }
        "form_protocol" => {
            let dt = parse_device_type(form_type_id);
            let caps = backend::element_capabilities(dt);
            let items = caps
                .allowed_protocols
                .iter()
                .map(|&p| opt(protocol_key(p), protocol_picker_label(p)))
                .collect();
            ("Protocolo compatible", String::new(), items)
        }
        "form_outbound_iface" => {
            let mut items = vec![
                opt("default", "Ruta predeterminada"),
                opt("WAN1", "WAN1"),
                opt("WAN2", "WAN2"),
            ];
            let mut seen = vec!["default".to_string(), "WAN1".to_string(), "WAN2".to_string()];
            if let Some(edit_id) = &rt.editing_device_id {
                if let Some(dev) = rt.state.devices.iter().find(|d| &d.id == edit_id) {
                    for iface in &dev.detected_interfaces {
                        if !seen.iter().any(|x| x == iface) {
                            seen.push(iface.clone());
                            items.push(opt(iface, iface));
                        }
                    }
                }
            }
            let trimmed = form_outbound_iface.trim();
            if !trimmed.is_empty() && !seen.iter().any(|x| x == trimmed) {
                items.push(opt(trimmed, trimmed));
            }
            ("Interfaz de salida", trimmed.to_string(), items)
        }
        "form_cred_profile" => {
            let items = rt
                .state
                .credential_profiles
                .iter()
                .map(|p| opt(&p.id, &format!("{} (@{})", p.name, p.username)))
                .collect();
            ("Perfil de acceso", String::new(), items)
        }
        _ => ("", String::new(), Vec::new()),
    }
}

pub fn sync_ui_from_state(ui: &AppWindow, rt: &AppRuntime) {
    let settings = &rt.state.settings;
    let theme = ui.global::<Theme>();
    theme.set_dark(settings.theme == ThemeMode::Dark);
    theme.set_high_contrast(settings.high_contrast);
    theme.set_text_scale(backend::text_scale_factor(settings.text_size));
    theme.set_surface_tint_pct(settings.surface_tint_pct);
    theme.set_overlay_opacity_pct(settings.overlay_opacity_pct);
    theme.set_material_mode(SharedString::from(material_key(settings.window_material)));
    theme.set_material_label(SharedString::from(backend::window_material_label(
        settings.window_material,
    )));
    theme.set_native_backdrop_active(rt.native_backdrop_active);

    let accent = backend::resolve_accent_with_system(
        settings.accent_preset,
        settings.theme,
        rt.system_accent_rgb,
    );
    theme.set_accent(parse_hex_color(&accent.hex));
    theme.set_accent_soft(parse_hex_color(&accent.soft_hex));
    theme.set_accent_contrast(parse_hex_color(&accent.contrast_hex));
    ui.set_accent_source_label(SharedString::from(accent.label.as_str()));

    let (nk, nt) = nav_key(rt.active_nav);
    ui.set_active_nav(SharedString::from(nk));
    ui.set_nav_title(SharedString::from(nt));
    ui.set_sidebar_mode(SharedString::from(sidebar_key(settings.sidebar_mode)));
    ui.set_monitoring_active(settings.monitoring_active);
    ui.set_simulation_mode(settings.simulation_mode);
    ui.set_poll_interval_sec(settings.poll_interval_sec as i32);
    ui.set_ssh_poll_interval_sec(settings.ssh_poll_interval_sec as i32);
    ui.set_accent_preset(SharedString::from(accent_key(settings.accent_preset)));
    ui.set_window_material(SharedString::from(material_key(settings.window_material)));
    ui.set_text_size(SharedString::from(text_size_key(settings.text_size)));
    ui.set_dashboard_view_mode(SharedString::from(
        if settings.dashboard_view_mode == DashboardViewMode::Cards {
            "cards"
        } else {
            "table"
        },
    ));
    ui.set_card_columns_opt(SharedString::from(cols_key(settings.card_columns)));
    ui.set_card_size(SharedString::from(size_key(settings.card_size)));

    // Etiquetas de filtros activos
    ui.set_selected_group_filter(SharedString::from(rt.filter.group_id.as_str()));
    let grp_lbl = if rt.filter.group_id == "all" {
        "Todos".to_string()
    } else {
        rt.state
            .groups
            .iter()
            .find(|g| g.id == rt.filter.group_id)
            .map(|g| g.name.clone())
            .unwrap_or_else(|| "Todos".to_string())
    };
    ui.set_selected_group_filter_label(SharedString::from(grp_lbl));
    ui.set_selected_status_filter(SharedString::from(rt.filter.status.as_str()));
    ui.set_selected_status_filter_label(SharedString::from(status_filter_label(
        &rt.filter.status,
    )));
    ui.set_selected_type_filter(SharedString::from(rt.filter.device_type.as_str()));
    ui.set_selected_type_filter_label(SharedString::from(type_filter_label(
        &rt.filter.device_type,
    )));

    // Resumen KPI
    let sum = backend::compute_dashboard_summary(&rt.state);
    ui.set_summary(KpiSummaryData {
        total: sum.total as i32,
        online: sum.online as i32,
        degraded: sum.degraded as i32,
        offline: sum.offline as i32,
        paused: sum.paused as i32,
        avg_local_text: SharedString::from(backend::format_ms(sum.avg_local_ms)),
        avg_wan_text: SharedString::from(backend::format_ms(sum.avg_internet_ms)),
        unread_events: sum.unread_events as i32,
    });

    // Elementos filtrados con visualización dinámica según capacidades
    let filtered = backend::filter_devices(&rt.state.devices, &rt.state.groups, &rt.filter);
    let mut any_dual = false;
    let device_items: Vec<DeviceCardItem> = filtered
        .into_iter()
        .map(|d| {
            let caps = backend::element_capabilities(d.device_type);
            let ext_active = backend::effective_remote_ping_enabled(d);
            let has_ext_data = d.metrics.internet_ms.is_some()
                || d.history.iter().any(|s| s.internet_ms.is_some());
            let dual_charts = ext_active && has_ext_data;
            if dual_charts {
                any_dual = true;
            }
            let (vs_key, vs_label) = backend::visual_status(d, settings.simulation_mode);
            let group_name = rt
                .state
                .groups
                .iter()
                .find(|g| g.id == d.group_id)
                .map(|g| g.name.as_str())
                .unwrap_or("Sin grupo");
            let local_max = backend::series_max_ms(&d.history, false);
            let ext_max = backend::series_max_ms(&d.history, true);
            let chart_h = if dual_charts { 28.0 } else { 44.0 };
            let bar_max_h = if dual_charts { 10.0 } else { 14.0 };
            let ext_status_k = backend::external_status_key(d.metrics.external_status);
            let ext_status_lbl = backend::external_status_label(d.metrics.external_status);
            let dns_short = if d.metrics.last_dns_error.is_some() {
                "Error DNS".to_string()
            } else if let Some(ref ip) = d.metrics.last_resolved_ip {
                format!("→ {}", ip)
            } else {
                String::new()
            };
            let method = d.metrics.local_probe_method.trim();
            let origin = if caps.is_wan_connection {
                "Directo hacia destino externo".to_string()
            } else if caps.is_domain_target {
                if method.is_empty() {
                    "DNS + ICMP".to_string()
                } else {
                    format!("DNS + {}", method)
                }
            } else if method.is_empty() {
                "Desde este equipo".to_string()
            } else {
                format!("Local ({})", method)
            };
            DeviceCardItem {
                id: SharedString::from(d.id.as_str()),
                name: SharedString::from(d.name.as_str()),
                host: SharedString::from(d.host.as_str()),
                type_key: SharedString::from(type_key(d.device_type)),
                type_label: SharedString::from(backend::device_type_label(d.device_type)),
                protocol_label: SharedString::from(backend::protocol_label(d.protocol)),
                port_text: SharedString::from(if d.port > 0 {
                    d.port.to_string()
                } else {
                    String::new()
                }),
                wan_target: SharedString::from(d.internet_target.as_str()),
                outbound_interface_label: SharedString::from(backend::outbound_interface_label(
                    &d.outbound_interface,
                )),
                wan_interface_label: SharedString::from(d.wan_interface_label.as_str()),
                group_name: SharedString::from(group_name),
                status_key: SharedString::from(vs_key),
                status_label: SharedString::from(vs_label),
                diagnosis: SharedString::from(
                    backend::get_diagnosis_label_for_mode(d, settings.simulation_mode)
                        .unwrap_or_default(),
                ),
                local_label: SharedString::from(caps.local_label),
                local_loss_label: SharedString::from(caps.local_loss_label),
                local_ms_text: SharedString::from(backend::format_ms(d.metrics.local_ms)),
                wan_ms_text: SharedString::from(if ext_active {
                    backend::format_ms(d.metrics.internet_ms)
                } else {
                    String::new()
                }),
                show_external: ext_active,
                dual_charts,
                supports_ssh: caps.supports_ssh_terminal,
                is_domain_target: caps.is_domain_target,
                is_wan_connection: caps.is_wan_connection,
                external_status_key: SharedString::from(ext_status_k),
                external_status_label: SharedString::from(ext_status_lbl),
                loss_text: SharedString::from(format!("{:.0}%", d.metrics.packet_loss_pct)),
                external_loss_text: SharedString::from(
                    d.metrics
                        .external_packet_loss_pct
                        .map(|p| format!("{:.0}%", p))
                        .unwrap_or_else(|| "0%".to_string()),
                ),
                has_loss: d.metrics.packet_loss_pct > 0.0,
                has_external_loss: d.metrics.external_packet_loss_pct.unwrap_or(0.0) > 0.0,
                jitter_text: SharedString::from(format!("{:.1} ms", d.metrics.jitter_ms)),
                cpu_text: SharedString::from(
                    d.metrics
                        .cpu_pct
                        .map(|c| format!("{}%", c))
                        .unwrap_or_else(|| "—".to_string()),
                ),
                uptime_text: SharedString::from(d.metrics.uptime_text.as_str()),
                min_avg_max_local: SharedString::from(format!(
                    "{} / {} / {}",
                    backend::format_ms(d.metrics.min_local_ms),
                    backend::format_ms(d.metrics.avg_local_ms),
                    backend::format_ms(d.metrics.max_local_ms)
                )),
                min_avg_max_wan: SharedString::from(if dual_charts {
                    format!(
                        "{} / {} / {}",
                        backend::format_ms(d.metrics.min_internet_ms),
                        backend::format_ms(d.metrics.avg_internet_ms),
                        backend::format_ms(d.metrics.max_internet_ms)
                    )
                } else {
                    String::new()
                }),
                dns_info_text: SharedString::from(dns_short),
                probe_origin_text: SharedString::from(origin),
                model_text: SharedString::from(d.model.as_str()),
                notes_text: SharedString::from(d.notes.as_str()),
                paused: d.paused,
                spark_local_path: SharedString::from(backend::build_line_path_commands(
                    &d.history, false, 180.0, chart_h, local_max,
                )),
                spark_wan_path: SharedString::from(if dual_charts {
                    backend::build_line_path_commands(&d.history, true, 180.0, 28.0, ext_max)
                } else {
                    String::new()
                }),
                spark_loss_path: SharedString::from(backend::build_loss_bars_path_for(
                    &d.history, false, 180.0, chart_h, bar_max_h,
                )),
                spark_ext_loss_path: SharedString::from(if dual_charts {
                    backend::build_loss_bars_path_for(&d.history, true, 180.0, 28.0, 10.0)
                } else {
                    String::new()
                }),
            }
        })
        .collect();
    ui.set_any_dual_card(any_dual);
    ui.set_devices(ModelRc::new(VecModel::from(device_items)));

    // Grupos
    let group_items: Vec<GroupOptionItem> = rt
        .state
        .groups
        .iter()
        .map(|g| GroupOptionItem {
            id: SharedString::from(g.id.as_str()),
            name: SharedString::from(g.name.as_str()),
            device_count: rt
                .state
                .devices
                .iter()
                .filter(|d| d.group_id == g.id)
                .count() as i32,
        })
        .collect();
    ui.set_groups(ModelRc::new(VecModel::from(group_items)));

    // Perfiles de credenciales (solo metadatos, nunca contraseñas)
    let cred_items: Vec<CredProfileItem> = rt
        .state
        .credential_profiles
        .iter()
        .map(|p| {
            let count = rt
                .state
                .devices
                .iter()
                .filter(|d| d.credential_profile_id.as_deref() == Some(p.id.as_str()))
                .count();
            let has_sec = rt.secrets.has_profile_secret(&p.id);
            let saved_win = rt.saved_win_profiles.contains(&p.id);
            CredProfileItem {
                id: SharedString::from(p.id.as_str()),
                name: SharedString::from(p.name.as_str()),
                username: SharedString::from(p.username.as_str()),
                notes: SharedString::from(p.notes.as_str()),
                used_by_text: SharedString::from(format!("{} equipos asignados", count)),
                status_text: SharedString::from(if saved_win {
                    "Guardada en Windows"
                } else if has_sec {
                    "Clave en sesión"
                } else {
                    "Sin contraseña"
                }),
                has_secret: has_sec,
                save_in_windows: p.save_in_windows,
                saved_in_windows: saved_win,
            }
        })
        .collect();
    ui.set_cred_profiles(ModelRc::new(VecModel::from(cred_items)));

    // Eventos
    let now = backend::now_ms();
    let event_items: Vec<EventItem> = rt
        .state
        .events
        .iter()
        .filter(|e| {
            rt.event_severity_filter == "all"
                || severity_key(e.severity) == rt.event_severity_filter
        })
        .map(|e| {
            let lw = if e.local_ms.is_some() || e.internet_ms.is_some() {
                format!(
                    "{} / {}",
                    backend::format_ms(e.local_ms),
                    backend::format_ms(e.internet_ms)
                )
            } else {
                "—".to_string()
            };
            EventItem {
                id: SharedString::from(e.id.as_str()),
                device_id: SharedString::from(e.device_id.as_deref().unwrap_or("")),
                device_name: SharedString::from(e.device_name.as_str()),
                severity_key: SharedString::from(severity_key(e.severity)),
                severity_label: SharedString::from(backend::severity_label(e.severity)),
                title: SharedString::from(e.title.as_str()),
                detail: SharedString::from(e.detail.as_str()),
                local_wan_text: SharedString::from(lw),
                time_text: SharedString::from(backend::format_relative_time(e.ts, now)),
                datetime_text: SharedString::from(backend::format_date_time(e.ts)),
                read: e.read,
            }
        })
        .collect();
    ui.set_events(ModelRc::new(VecModel::from(event_items)));

    // Topología
    let topo = backend::compute_topology_layout(&rt.state.devices);
    ui.set_topo_canvas_width(topo.width);
    ui.set_topo_canvas_height(topo.height);
    let topo_nodes: Vec<TopoNodeItem> = topo
        .nodes
        .into_iter()
        .map(|n| {
            let dev_ref = rt.state.devices.iter().find(|d| d.id == n.device_id);
            let gname = dev_ref
                .and_then(|d| rt.state.groups.iter().find(|g| g.id == d.group_id))
                .map(|g| g.name.as_str())
                .unwrap_or("—");
            let (vs_key, vs_label) = if let Some(d) = dev_ref {
                backend::visual_status(d, settings.simulation_mode)
            } else {
                (status_key(n.status), backend::status_label(n.status))
            };
            TopoNodeItem {
                device_id: SharedString::from(n.device_id),
                name: SharedString::from(n.name),
                host: SharedString::from(n.host),
                type_key: SharedString::from(type_key(n.device_type)),
                type_label: SharedString::from(backend::device_type_label(n.device_type)),
                group_name: SharedString::from(gname),
                status_key: SharedString::from(vs_key),
                status_label: SharedString::from(vs_label),
                local_ms_text: SharedString::from(n.local_ms_label),
                wan_ms_text: SharedString::from(n.internet_ms_label),
                x: n.x,
                y: n.y,
            }
        })
        .collect();
    let mut placed_labels: Vec<(f32, f32)> = Vec::new();
    let topo_edges: Vec<TopoEdgeItem> = topo
        .edges
        .into_iter()
        .map(|e| {
            let offline = e.status == DeviceStatus::Offline;
            let mid_y = (e.y1 + e.y2) / 2.0;
            let cmd = if offline {
                backend::build_dashed_bezier_commands(e.x1, e.y1, e.x2, e.y2)
            } else {
                format!(
                    "M {:.1} {:.1} C {:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
                    e.x1, e.y1, e.x1, mid_y, e.x2, mid_y, e.x2, e.y2
                )
            };

            let eval_bezier = |t: f32| -> (f32, f32) {
                let mt = 1.0 - t;
                let lx = mt * mt * mt * e.x1
                    + 3.0 * mt * mt * t * e.x1
                    + 3.0 * mt * t * t * e.x2
                    + t * t * t * e.x2;
                let ly = mt * mt * mt * e.y1
                    + 3.0 * mt * mt * t * mid_y
                    + 3.0 * mt * t * t * mid_y
                    + t * t * t * e.y2;
                (lx, ly)
            };

            let candidates = [0.50_f32, 0.36, 0.64, 0.28, 0.72, 0.43, 0.57, 0.22, 0.78];
            let mut chosen = eval_bezier(0.50);
            for &t in &candidates {
                let pt = eval_bezier(t);
                let collides = placed_labels
                    .iter()
                    .any(|&(px, py)| (pt.0 - px).abs() < 60.0 && (pt.1 - py).abs() < 22.0);
                if !collides {
                    chosen = pt;
                    break;
                }
            }
            placed_labels.push(chosen);

            TopoEdgeItem {
                path_commands: SharedString::from(cmd),
                status_key: SharedString::from(status_key(e.status)),
                offline,
                label: SharedString::from(e.latency_label),
                lx: chosen.0,
                ly: chosen.1,
            }
        })
        .collect();
    ui.set_topo_nodes(ModelRc::new(VecModel::from(topo_nodes)));
    ui.set_topo_edges(ModelRc::new(VecModel::from(topo_edges)));

    // Terminal SSH
    if let Some(tid) = &rt.terminal_device_id {
        if let Some(dev) = rt.state.devices.iter().find(|d| &d.id == tid) {
            let cred = backend::get_effective_credential(
                dev,
                &rt.state.credential_profiles,
                &rt.secrets,
            );
            let cred_label = match cred.mode {
                CredentialMode::Shared => format!(
                    "Perfil: {} ({})",
                    cred.profile_name.as_deref().unwrap_or("—"),
                    cred.username
                ),
                CredentialMode::Custom => format!("Acceso propio ({})", cred.username),
                CredentialMode::None => "Sin acceso".to_string(),
            };
            ui.set_term_device_id(SharedString::from(dev.id.as_str()));
            ui.set_term_device_name(SharedString::from(dev.name.as_str()));
            ui.set_term_device_host(SharedString::from(dev.host.as_str()));
            ui.set_term_device_status(SharedString::from(status_key(dev.status)));
            ui.set_term_device_protocol(SharedString::from(backend::protocol_label(dev.protocol)));
            ui.set_term_prompt(SharedString::from(backend::get_terminal_prompt(dev, &cred)));
            ui.set_term_cred_label(SharedString::from(cred_label));
            let qcmds: Vec<SharedString> = backend::get_quick_commands(dev)
                .into_iter()
                .map(SharedString::from)
                .collect();
            ui.set_quick_commands(ModelRc::new(VecModel::from(qcmds)));
        }
    }
    let tlines: Vec<TermLineItem> = rt
        .terminal_lines
        .iter()
        .map(|l| TermLineItem {
            kind: SharedString::from(match l.kind {
                TerminalLineKind::Command => "command",
                TerminalLineKind::Output => "output",
                TerminalLineKind::Success => "success",
                TerminalLineKind::Error => "error",
                TerminalLineKind::Info => "info",
            }),
            text: SharedString::from(l.text.as_str()),
        })
        .collect();
    ui.set_term_lines(ModelRc::new(VecModel::from(tlines)));

    // Inspector lateral adaptado a capacidades y dos direcciones independientes
    if let Some(sel_id) = &rt.selected_device_id {
        if let Some(d) = rt.state.devices.iter().find(|x| &x.id == sel_id) {
            let caps = backend::element_capabilities(d.device_type);
            let ext_active = backend::effective_remote_ping_enabled(d);
            let has_ext_data = d.metrics.internet_ms.is_some()
                || d.history.iter().any(|s| s.internet_ms.is_some());
            let dual_charts = ext_active && has_ext_data;
            let (vs_key, vs_label) = backend::visual_status(d, settings.simulation_mode);

            let (l_ceil, l_mid_lbl, l_max_lbl, t1, t2, t3, l_count_txt) =
                backend::build_series_chart_meta(&d.history, false, d.warn_local_ms);
            let (e_ceil, e_mid_lbl, e_max_lbl, _, _, _, e_count_txt) =
                backend::build_series_chart_meta(&d.history, true, d.warn_internet_ms);

            let gname = rt
                .state
                .groups
                .iter()
                .find(|g| g.id == d.group_id)
                .map(|g| g.name.as_str())
                .unwrap_or("—");
            let pname = d
                .parent_id
                .as_ref()
                .and_then(|pid| rt.state.devices.iter().find(|x| &x.id == pid))
                .map(|x| x.name.as_str())
                .unwrap_or("Raíz");
            let cred = backend::get_effective_credential(
                d,
                &rt.state.credential_profiles,
                &rt.secrets,
            );
            let cred_txt = match cred.mode {
                CredentialMode::Shared => format!(
                    "{} ({})",
                    cred.profile_name.as_deref().unwrap_or("Compartido"),
                    cred.username
                ),
                CredentialMode::Custom => format!("Propio ({})", cred.username),
                CredentialMode::None => "Sin acceso".to_string(),
            };
            let dns_info = if let Some(ref err) = d.metrics.last_dns_error {
                format!("Error DNS: {}", err)
            } else if let Some(ref ip) = d.metrics.last_resolved_ip {
                format!("IP resuelta: {}", ip)
            } else {
                String::new()
            };
            let method = d.metrics.local_probe_method.trim();
            let origin = if caps.is_wan_connection {
                "Directo hacia destino externo".to_string()
            } else if caps.is_domain_target {
                if method.is_empty() {
                    "DNS e ICMP desde este equipo".to_string()
                } else {
                    format!("DNS + {} desde este equipo", method)
                }
            } else if method.is_empty() {
                "Desde este equipo".to_string()
            } else {
                format!("Local ({}) desde este equipo", method)
            };
            ui.set_inspector(InspectorData {
                visible: true,
                id: SharedString::from(d.id.as_str()),
                name: SharedString::from(d.name.as_str()),
                host: SharedString::from(d.host.as_str()),
                type_key: SharedString::from(type_key(d.device_type)),
                type_label: SharedString::from(backend::device_type_label(d.device_type)),
                group_name: SharedString::from(gname),
                parent_name: SharedString::from(pname),
                protocol_label: SharedString::from(backend::protocol_label(d.protocol)),
                port_text: SharedString::from(if d.port > 0 {
                    d.port.to_string()
                } else {
                    String::new()
                }),
                wan_target: SharedString::from(d.internet_target.as_str()),
                outbound_interface_label: SharedString::from(backend::outbound_interface_label(
                    &d.outbound_interface,
                )),
                wan_interface_label: SharedString::from(d.wan_interface_label.as_str()),
                warn_local_text: SharedString::from(format!("{:.0} ms", d.warn_local_ms)),
                warn_wan_text: SharedString::from(format!("{:.0} ms", d.warn_internet_ms)),
                last_checked_text: SharedString::from(backend::format_relative_time(
                    d.metrics.last_checked_ts,
                    now,
                )),
                status_key: SharedString::from(vs_key),
                status_label: SharedString::from(vs_label),
                diagnosis: SharedString::from(
                    backend::get_diagnosis_label_for_mode(d, settings.simulation_mode)
                        .unwrap_or_default(),
                ),
                local_label: SharedString::from(caps.local_label),
                local_loss_label: SharedString::from(caps.local_loss_label),
                local_ms_text: SharedString::from(backend::format_ms(d.metrics.local_ms)),
                wan_ms_text: SharedString::from(if ext_active {
                    backend::format_ms(d.metrics.internet_ms)
                } else {
                    String::new()
                }),
                show_external: ext_active,
                dual_charts,
                supports_ssh: caps.supports_ssh_terminal,
                supports_credentials: caps.supports_credentials,
                is_domain_target: caps.is_domain_target,
                is_wan_connection: caps.is_wan_connection,
                external_status_key: SharedString::from(backend::external_status_key(
                    d.metrics.external_status,
                )),
                external_status_label: SharedString::from(backend::external_status_label(
                    d.metrics.external_status,
                )),
                dns_info_text: SharedString::from(dns_info),
                probe_origin_text: SharedString::from(origin),
                jitter_text: SharedString::from(format!("{:.1} ms", d.metrics.jitter_ms)),
                loss_text: SharedString::from(format!("{:.0}%", d.metrics.packet_loss_pct)),
                external_loss_text: SharedString::from(
                    d.metrics
                        .external_packet_loss_pct
                        .map(|p| format!("{:.0}%", p))
                        .unwrap_or_else(|| "—".to_string()),
                ),
                cpu_text: SharedString::from(
                    d.metrics
                        .cpu_pct
                        .map(|c| format!("{}%", c))
                        .unwrap_or_else(|| "—".to_string()),
                ),
                uptime_text: SharedString::from(d.metrics.uptime_text.as_str()),
                stats_local: SharedString::from(format!(
                    "{} / {} / {}",
                    backend::format_ms(d.metrics.min_local_ms),
                    backend::format_ms(d.metrics.avg_local_ms),
                    backend::format_ms(d.metrics.max_local_ms)
                )),
                stats_wan: SharedString::from(
                    if !settings.simulation_mode
                        && ext_active
                        && d.metrics.internet_ms.is_none()
                    {
                        backend::external_status_label(d.metrics.external_status).to_string()
                    } else if ext_active {
                        format!(
                            "{} / {} / {}",
                            backend::format_ms(d.metrics.min_internet_ms),
                            backend::format_ms(d.metrics.avg_internet_ms),
                            backend::format_ms(d.metrics.max_internet_ms)
                        )
                    } else {
                        String::new()
                    },
                ),
                model_text: SharedString::from(d.model.as_str()),
                firmware_text: SharedString::from(d.firmware.as_str()),
                notes_text: SharedString::from(d.notes.as_str()),
                credential_text: SharedString::from(cred_txt),
                has_secret: cred.has_password_in_session,
                host_key_mismatch: rt.host_key_mismatches.contains_key(&d.id),
                host_key_prev: SharedString::from(
                    rt.host_key_mismatches
                        .get(&d.id)
                        .map(|m| m.previous_fingerprint.as_str())
                        .unwrap_or(""),
                ),
                host_key_new: SharedString::from(
                    rt.host_key_mismatches
                        .get(&d.id)
                        .map(|m| m.new_fingerprint.as_str())
                        .unwrap_or(""),
                ),
                host_key_alg: SharedString::from(
                    rt.host_key_mismatches
                        .get(&d.id)
                        .map(|m| m.algorithm.as_str())
                        .unwrap_or(""),
                ),
                fault_mode: SharedString::from(fault_key(d.fault_mode)),
                paused: d.paused,
                chart_local_path: SharedString::from(backend::build_line_path_commands(
                    &d.history, false, 300.0, 96.0, l_ceil,
                )),
                chart_wan_path: SharedString::from(if dual_charts {
                    backend::build_line_path_commands(&d.history, true, 300.0, 96.0, e_ceil)
                } else {
                    String::new()
                }),
                chart_loss_path: SharedString::from(backend::build_loss_bars_path_for(
                    &d.history, false, 300.0, 96.0, 24.0,
                )),
                chart_ext_loss_path: SharedString::from(if dual_charts {
                    backend::build_loss_bars_path_for(&d.history, true, 300.0, 96.0, 24.0)
                } else {
                    String::new()
                }),
                chart_mid_label: SharedString::from(l_mid_lbl),
                chart_max_label: SharedString::from(l_max_lbl),
                chart_ext_mid_label: SharedString::from(e_mid_lbl),
                chart_ext_max_label: SharedString::from(e_max_lbl),
                chart_t1: SharedString::from(t1),
                chart_t2: SharedString::from(t2),
                chart_t3: SharedString::from(t3),
                chart_samples_text: SharedString::from(l_count_txt),
                chart_ext_samples_text: SharedString::from(e_count_txt),
            });
        } else {
            ui.set_inspector(InspectorData::default());
        }
    } else {
        ui.set_inspector(InspectorData::default());
    }

    // Resumen ajustes
    ui.set_settings_summary_text(SharedString::from(format!(
        "{} equipos · {} grupos · {} perfiles",
        rt.state.devices.len(),
        rt.state.groups.len(),
        rt.state.credential_profiles.len()
    )));
    ui.set_default_wan_target(SharedString::from(settings.default_internet_target.as_str()));
    ui.set_warn_local_text(SharedString::from(format!("{:.0}", settings.global_warn_local_ms)));
    ui.set_warn_wan_text(SharedString::from(format!(
        "{:.0}",
        settings.global_warn_internet_ms
    )));

    // Toasts
    let toast_items: Vec<ToastItem> = rt
        .toasts
        .iter()
        .map(|t| ToastItem {
            id: SharedString::from(t.id.as_str()),
            severity_key: SharedString::from(severity_key(t.severity)),
            title: SharedString::from(t.title.as_str()),
            detail: SharedString::from(t.detail.as_str()),
        })
        .collect();
    ui.set_toasts(ModelRc::new(VecModel::from(toast_items)));
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Modo headless para capturas PNG automáticas en GitHub Actions (sin llamadas DWM ni bandeja)
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--snapshot") {
        let out_dir = args
            .get(pos + 1)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("screenshots"));
        let _ = fs::create_dir_all(&out_dir);
        let err_path = out_dir.join("snapshot_error.txt");
        let _ = fs::remove_file(&err_path);
        let err_path_panic = err_path.clone();
        std::panic::set_hook(Box::new(move |info| {
            let msg = format!("PANIC en --snapshot: {}", info);
            eprintln!("{}", msg);
            let _ = fs::write(&err_path_panic, &msg);
        }));
        if let Err(err) = snapshot::run_snapshots(&out_dir) {
            let msg = format!("ERROR en --snapshot: {}", err);
            eprintln!("{}", msg);
            let _ = fs::write(&err_path, &msg);
            std::process::exit(1);
        }
        return Ok(());
    }

    // Habilita transparencia real de ventana para Mica / Acrylic / Mica Alt en Windows 11
    win_platform::init_transparent_backend();

    let ui = AppWindow::new()?;
    let weak_ui = ui.as_weak();
    let wake_weak = weak_ui.clone();
    let bg_notify: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        let w = wake_weak.clone();
        let _ = w.upgrade_in_event_loop(|u| {
            u.invoke_bg_wake();
        });
    });

    let (loaded_state, load_warning) = backend::load_state_with_warning();
    let mut initial_rt = AppRuntime::new(loaded_state);
    if let Some(warn_msg) = load_warning {
        initial_rt.push_toast(
            EventSeverity::Warning,
            "Estado restaurado con respaldo".to_string(),
            warn_msg,
        );
    }
    initial_rt.system_accent_rgb = win_platform::read_windows_accent_rgb();
    initial_rt.native_backdrop_active = false;
    initial_rt.bg_notify = Some(bg_notify.clone());
    initial_rt.ssh_worker = Some(ssh_client::SshWorker::spawn_with_notify(Some(bg_notify)));

    let rt = Rc::new(RefCell::new(initial_rt));
    sync_ui_from_state(&ui, &rt.borrow());

    // Icono real en la zona de notificaciones de Windows
    let tray = Rc::new(win_platform::SystemTrayController::new(
        &tray_tooltip(&rt.borrow()),
        rt.borrow().state.settings.monitoring_active,
        backend::compute_dashboard_summary(&rt.borrow().state).unread_events,
    ));

    let refresh_tray = {
        let tray = tray.clone();
        move |r: &AppRuntime| {
            if let Some(t) = tray.as_ref() {
                let sum = backend::compute_dashboard_summary(&r.state);
                t.update_state(
                    &tray_tooltip(r),
                    r.state.settings.monitoring_active,
                    sum.unread_events,
                );
            }
        }
    };

    // Al pulsar X: minimizar a la bandeja de notificaciones; salir solo desde menú del icono
    {
        let has_tray = tray.is_some();
        ui.window().on_close_requested(move || {
            if has_tray {
                CloseRequestResponse::HideWindow
            } else {
                let _ = slint::quit_event_loop();
                CloseRequestResponse::HideWindow
            }
        });
    }

    // Selector desplegable centralizado
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_open_picker(move |picker| {
            let Some(u) = w.upgrade() else { return };
            let r = rt.borrow();
            let pk = picker.as_str();
            let ft = u.get_form_type_id().to_string();
            let fo = u.get_form_outbound_interface().to_string();
            let (title, mut selected_id, opts) = build_picker_options(&r, pk, &ft, &fo);
            match pk {
                "form_type" => selected_id = ft,
                "form_group" => selected_id = u.get_form_group_id().to_string(),
                "form_parent" => selected_id = u.get_form_parent_id().to_string(),
                "form_protocol" => selected_id = u.get_form_protocol_id().to_string(),
                "form_outbound_iface" => selected_id = fo,
                "form_cred_profile" => selected_id = u.get_form_cred_profile_id().to_string(),
                _ => {}
            }
            u.set_picker_title(SharedString::from(title));
            u.set_picker_selected_id(SharedString::from(selected_id));
            u.set_picker_options(ModelRc::new(VecModel::from(opts)));
            u.set_active_picker(picker);
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_picker_chosen(move |picker, val| {
            let Some(u) = w.upgrade() else { return };
            let mut r = rt.borrow_mut();
            let v = val.as_str();
            match picker.as_str() {
                "filter_group" => {
                    r.filter.group_id = v.to_string();
                }
                "filter_status" => {
                    r.filter.status = v.to_string();
                }
                "filter_type" => {
                    r.filter.device_type = v.to_string();
                }
                "batch_profile" => {
                    let gid = r.filter.group_id.clone();
                    if gid != "all" {
                        match backend::assign_profile_to_group(&mut r.state, &gid, v) {
                            Ok(cnt) => {
                                r.push_toast(
                                    EventSeverity::Info,
                                    "Perfil asignado al grupo".into(),
                                    format!("Actualizados {} equipos.", cnt),
                                );
                                backend::save_state(&r.state);
                            }
                            Err(err) => {
                                r.push_toast(EventSeverity::Warning, "No se pudo asignar".into(), err);
                            }
                        }
                    }
                }
                "term_device" => {
                    r.terminal_device_id = Some(v.to_string());
                }
                "wan_target" => {
                    r.state.settings.default_internet_target = v.to_string();
                    backend::save_state(&r.state);
                    r.push_toast(
                        EventSeverity::Info,
                        "Destino externo actualizado".into(),
                        format!("Por defecto: {}", v),
                    );
                }
                "form_type" => {
                    let dt = parse_device_type(v);
                    u.set_form_type_id(SharedString::from(backend::device_type_key(dt)));
                    u.set_form_type_label(SharedString::from(backend::device_type_label(dt)));
                    apply_form_type_capabilities(&u, dt);
                }
                "form_group" => {
                    u.set_form_group_id(SharedString::from(v));
                    let lbl = r
                        .state
                        .groups
                        .iter()
                        .find(|g| g.id == v)
                        .map(|g| g.name.clone())
                        .unwrap_or_default();
                    u.set_form_group_label(SharedString::from(lbl));
                }
                "form_parent" => {
                    u.set_form_parent_id(SharedString::from(v));
                    let lbl = if v.is_empty() {
                        "Raíz (sin padre)".to_string()
                    } else {
                        r.state
                            .devices
                            .iter()
                            .find(|d| d.id == v)
                            .map(|d| d.name.clone())
                            .unwrap_or_else(|| "Raíz (sin padre)".to_string())
                    };
                    u.set_form_parent_label(SharedString::from(lbl));
                }
                "form_protocol" => {
                    let p = parse_protocol(v);
                    u.set_form_protocol_id(SharedString::from(v));
                    u.set_form_protocol_label(SharedString::from(backend::protocol_label(p)));
                    let def_p = backend::default_port(p);
                    u.set_form_port(SharedString::from(if def_p > 0 {
                        def_p.to_string()
                    } else {
                        String::new()
                    }));
                }
                "form_outbound_iface" => {
                    u.set_form_outbound_interface(SharedString::from(v));
                    u.set_form_outbound_interface_label(SharedString::from(
                        backend::outbound_interface_label(v),
                    ));
                }
                "form_cred_profile" => {
                    u.set_form_cred_profile_id(SharedString::from(v));
                    let lbl = r
                        .state
                        .credential_profiles
                        .iter()
                        .find(|p| p.id == v)
                        .map(|p| format!("{} (@{})", p.name, p.username))
                        .unwrap_or_else(|| "Sin perfil".to_string());
                    u.set_form_cred_profile_label(SharedString::from(lbl));
                }
                _ => {}
            }
            sync_ui_from_state(&u, &r);
            refresh_tray(&r);
        });
    }

    // Navegación
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_nav_changed(move |nav| {
            let mut r = rt.borrow_mut();
            r.active_nav = match nav.as_str() {
                "topology" => NavSection::Topology,
                "terminal" => NavSection::Terminal,
                "events" => NavSection::Events,
                "settings" => NavSection::Settings,
                _ => NavSection::Dashboard,
            };
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }

    // Sidebar 3 estados
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_set_sidebar_mode(move |m| {
            let mut r = rt.borrow_mut();
            r.state.settings.sidebar_mode = match m.as_str() {
                "collapsed" => SidebarMode::Collapsed,
                "hidden" => SidebarMode::Hidden,
                _ => SidebarMode::Expanded,
            };
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }

    // Tema claro / oscuro + reaplica DWM de Windows 11
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_toggle_theme(move || {
            let mut r = rt.borrow_mut();
            r.state.settings.theme = if r.state.settings.theme == ThemeMode::Dark {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            r.system_accent_rgb = win_platform::read_windows_accent_rgb();
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                let (_, backdrop_ok) = win_platform::apply_window_material(
                    u.window(),
                    r.state.settings.window_material,
                    r.state.settings.theme == ThemeMode::Dark,
                );
                r.native_backdrop_active = backdrop_ok;
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_set_theme(move |t| {
            let mut r = rt.borrow_mut();
            r.state.settings.theme = if t.as_str() == "light" {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            r.system_accent_rgb = win_platform::read_windows_accent_rgb();
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                let (_, backdrop_ok) = win_platform::apply_window_material(
                    u.window(),
                    r.state.settings.window_material,
                    r.state.settings.theme == ThemeMode::Dark,
                );
                r.native_backdrop_active = backdrop_ok;
                sync_ui_from_state(&u, &r);
            }
        });
    }

    // Acento, material real DWM, tinte, opacidad, tamaño texto y alto contraste
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_set_accent(move |a| {
            let mut r = rt.borrow_mut();
            r.state.settings.accent_preset = match a.as_str() {
                "windows_blue" => AccentPresetId::WindowsBlue,
                "copper" => AccentPresetId::Copper,
                "emerald" => AccentPresetId::Emerald,
                "violet" => AccentPresetId::Violet,
                "teal" => AccentPresetId::Teal,
                "coral" => AccentPresetId::Coral,
                _ => AccentPresetId::Auto,
            };
            r.system_accent_rgb = win_platform::read_windows_accent_rgb();
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_set_material(move |m| {
            let mut r = rt.borrow_mut();
            r.state.settings.window_material = match m.as_str() {
                "solid" => WindowMaterial::Solid,
                "acrylic" => WindowMaterial::Acrylic,
                "translucent_strong" => WindowMaterial::TranslucentStrong,
                _ => WindowMaterial::MicaSoft,
            };
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                let (_, backdrop_ok) = win_platform::apply_window_material(
                    u.window(),
                    r.state.settings.window_material,
                    r.state.settings.theme == ThemeMode::Dark,
                );
                r.native_backdrop_active = backdrop_ok;
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_set_surface_tint(move |v| {
            let mut r = rt.borrow_mut();
            r.state.settings.surface_tint_pct = v.clamp(10, 90);
            r.settings_save_due_ms = Some(backend::now_ms() + 400);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_set_overlay_opacity(move |v| {
            let mut r = rt.borrow_mut();
            r.state.settings.overlay_opacity_pct = v.clamp(40, 100);
            r.settings_save_due_ms = Some(backend::now_ms() + 400);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_set_text_size(move |s| {
            let mut r = rt.borrow_mut();
            r.state.settings.text_size = match s.as_str() {
                "small" => TextSizeOption::Small,
                "large" => TextSizeOption::Large,
                _ => TextSizeOption::Normal,
            };
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_toggle_high_contrast(move |hc| {
            let mut r = rt.borrow_mut();
            r.state.settings.high_contrast = hc;
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }

    // Vista tarjetas/lista, columnas y tamaño
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_set_view_mode(move |m| {
            let mut r = rt.borrow_mut();
            r.state.settings.dashboard_view_mode = if m.as_str() == "table" {
                DashboardViewMode::Table
            } else {
                DashboardViewMode::Cards
            };
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_set_card_columns(move |c| {
            let mut r = rt.borrow_mut();
            r.state.settings.card_columns = match c.as_str() {
                "2" => CardColumnsOption::Cols2,
                "3" => CardColumnsOption::Cols3,
                "4" => CardColumnsOption::Cols4,
                "5" => CardColumnsOption::Cols5,
                _ => CardColumnsOption::Auto,
            };
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_set_card_size(move |s| {
            let mut r = rt.borrow_mut();
            r.state.settings.card_size = match s.as_str() {
                "compact" => CardSizeOption::Compact,
                "large" => CardSizeOption::Large,
                _ => CardSizeOption::Standard,
            };
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }

    // Filtros Dashboard y lotes por grupo
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_search_changed(move |q| {
            let mut r = rt.borrow_mut();
            r.filter.search = q.to_string();
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_reset_filters(move || {
            let mut r = rt.borrow_mut();
            r.filter = DeviceFilter::default();
            if let Some(u) = w.upgrade() {
                u.set_search_query("".into());
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_poll_group(move |gid| {
            let mut r = rt.borrow_mut();
            if r.state.settings.simulation_mode {
                let mut rng = backend::Rng::new(backend::now_ms() as u64 ^ 0xCAFE);
                let (cnt, _evs) = backend::poll_group(&mut r.state, gid.as_str(), &mut rng);
                r.push_toast(
                    EventSeverity::Info,
                    "Comprobación de grupo lista".into(),
                    format!("Se revisaron {} equipos.", cnt),
                );
                backend::save_state(&r.state);
            } else {
                let ids: Vec<String> = r
                    .state
                    .devices
                    .iter()
                    .filter(|d| d.group_id == gid.as_str() && !d.paused)
                    .map(|d| d.id.clone())
                    .collect();
                let dispatched = start_real_poll_wave(&mut r, Some(&ids), true);
                let mut ssh_dispatched = 0usize;
                for id in &ids {
                    ssh_dispatched += start_real_ssh_poll_wave(&mut r, Some(id));
                }
                if dispatched > 0 || ssh_dispatched > 0 {
                    r.push_toast(
                        EventSeverity::Info,
                        "Comprobando grupo".into(),
                        format!("Probando {} equipos…", dispatched.max(ssh_dispatched)),
                    );
                } else if r.poll_rx.is_some() {
                    r.push_toast(
                        EventSeverity::Info,
                        "Comprobación en curso".into(),
                        "Espera a que termine la actual.".into(),
                    );
                }
            }
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
            refresh_tray(&r);
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_set_group_paused(move |gid, paused| {
            let mut r = rt.borrow_mut();
            backend::set_group_paused(&mut r.state, gid.as_str(), paused);
            r.push_toast(
                EventSeverity::Info,
                if paused {
                    "Grupo en pausa".into()
                } else {
                    "Grupo reanudado".into()
                },
                String::new(),
            );
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
            refresh_tray(&r);
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_event_filter_changed(move |sev| {
            let mut r = rt.borrow_mut();
            r.event_severity_filter = sev.to_string();
            if let Some(u) = w.upgrade() {
                u.set_selected_event_severity(sev);
                sync_ui_from_state(&u, &r);
            }
        });
    }

    // Sondeo y alertas
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_poll_now(move |target| {
            let mut r = rt.borrow_mut();
            if r.state.settings.simulation_mode {
                let target_opt = if target.is_empty() {
                    None
                } else {
                    Some(target.as_str())
                };
                let mut rng = backend::Rng::new(backend::now_ms() as u64 ^ 0xBEEF);
                let evs = backend::run_poll_cycle(&mut r.state, target_opt, &mut rng);
                r.last_poll_ms = backend::now_ms();
                if let Some(first) = evs.first() {
                    r.push_toast(
                        first.severity,
                        format!("{}: {}", first.device_name, first.title),
                        first.detail.clone(),
                    );
                } else {
                    r.push_toast(
                        EventSeverity::Info,
                        "Prueba completada".to_string(),
                        "Datos actualizados.".to_string(),
                    );
                }
                backend::save_state(&r.state);
            } else {
                let filter_ids = if target.is_empty() {
                    None
                } else {
                    Some(vec![target.to_string()])
                };
                let dispatched = start_real_poll_wave(&mut r, filter_ids.as_deref(), true);
                let ssh_target = if target.is_empty() {
                    None
                } else {
                    Some(target.as_str())
                };
                let ssh_dispatched = start_real_ssh_poll_wave(&mut r, ssh_target);
                if dispatched > 0 || ssh_dispatched > 0 {
                    r.push_toast(
                        EventSeverity::Info,
                        "Comprobando equipos".to_string(),
                        format!("Probando {} equipo(s)…", dispatched.max(ssh_dispatched)),
                    );
                } else if r.poll_rx.is_some() {
                    r.push_toast(
                        EventSeverity::Info,
                        "Comprobación en curso".to_string(),
                        "Espera a que termine la actual.".to_string(),
                    );
                } else {
                    r.push_toast(
                        EventSeverity::Info,
                        "Sin equipos activos".to_string(),
                        "Reanuda un equipo para sondear.".to_string(),
                    );
                }
            }
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
            refresh_tray(&r);
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_toggle_monitoring(move || {
            let mut r = rt.borrow_mut();
            r.state.settings.monitoring_active = !r.state.settings.monitoring_active;
            let active = r.state.settings.monitoring_active;
            r.push_toast(
                EventSeverity::Info,
                if active {
                    "Monitoreo reanudado".into()
                } else {
                    "Monitoreo en pausa".into()
                },
                String::new(),
            );
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
            refresh_tray(&r);
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_test_alert(move || {
            let mut r = rt.borrow_mut();
            let op = r.state.settings.overlay_opacity_pct;
            r.push_toast(
                EventSeverity::Info,
                "Alerta de prueba · MikroTik Core CCR".into(),
                format!("Opacidad actual: {}% · Se cierra en 4 s.", op),
            );
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_dismiss_toast(move |id| {
            let mut r = rt.borrow_mut();
            r.toasts.retain(|t| t.id != id.as_str());
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }

    // Inspector y CRUD de equipos
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_select_device(move |id| {
            let mut r = rt.borrow_mut();
            r.selected_device_id = Some(id.to_string());
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_close_inspector(move || {
            let mut r = rt.borrow_mut();
            r.selected_device_id = None;
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_toggle_device_pause(move |id| {
            let mut r = rt.borrow_mut();
            backend::toggle_device_paused(&mut r.state, id.as_str());
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
            refresh_tray(&r);
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_set_fault_mode(move |id, mode| {
            let mut r = rt.borrow_mut();
            if !r.state.settings.simulation_mode {
                r.push_toast(
                    EventSeverity::Info,
                    "Solo en modo de prueba".into(),
                    "Activa \"Modo de prueba\" en Ajustes para simular fallos.".into(),
                );
                if let Some(u) = w.upgrade() {
                    sync_ui_from_state(&u, &r);
                }
                return;
            }
            let fm = match mode.as_str() {
                "high_latency" => FaultMode::HighLatency,
                "packet_loss" => FaultMode::PacketLoss,
                "offline" => FaultMode::Offline,
                _ => FaultMode::None,
            };
            let mut rng = backend::Rng::new(backend::now_ms() as u64);
            let evs = backend::set_device_fault_mode(&mut r.state, id.as_str(), fm, &mut rng);
            if let Some(first) = evs.first() {
                r.push_toast(
                    first.severity,
                    format!("{}: {}", first.device_name, first.title),
                    first.detail.clone(),
                );
            }
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
            refresh_tray(&r);
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_delete_device_confirmed(move |id| {
            let mut r = rt.borrow_mut();
            let mut secrets = std::mem::take(&mut r.secrets);
            backend::delete_device(&mut r.state, &mut secrets, id.as_str());
            r.secrets = secrets;
            r.host_key_mismatches.remove(id.as_str());
            if r.selected_device_id.as_deref() == Some(id.as_str()) {
                r.selected_device_id = None;
            }
            if r.terminal_device_id.as_deref() == Some(id.as_str()) {
                r.terminal_device_id = r
                    .state
                    .devices
                    .iter()
                    .find(|d| backend::element_capabilities(d.device_type).supports_ssh_terminal)
                    .or_else(|| r.state.devices.first())
                    .map(|d| d.id.clone());
            }
            r.push_toast(
                EventSeverity::Info,
                "Equipo eliminado".into(),
                "Topología actualizada.".into(),
            );
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
            refresh_tray(&r);
        });
    }

    // Modal crear / editar equipo (todos los campos)
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_open_create_device(move || {
            let mut r = rt.borrow_mut();
            r.editing_device_id = None;
            r.active_ssh_test_id = None;
            let def_grp = r
                .state
                .groups
                .first()
                .map(|g| (g.id.clone(), g.name.clone()))
                .unwrap_or_else(|| ("grp-core".into(), "Núcleo y Enrutamiento".into()));
            let def_parent = r
                .state
                .devices
                .first()
                .map(|d| (d.id.clone(), d.name.clone()))
                .unwrap_or_else(|| (String::new(), "Raíz (sin padre)".into()));
            let def_prof = r
                .state
                .credential_profiles
                .first()
                .map(|p| (p.id.clone(), format!("{} (@{})", p.name, p.username)))
                .unwrap_or_else(|| (String::new(), "Sin perfil".into()));
            let wan_target = r.state.settings.default_internet_target.clone();
            let warn_l = format!("{:.0}", r.state.settings.global_warn_local_ms);
            let warn_w = format!("{:.0}", r.state.settings.global_warn_internet_ms);

            if let Some(u) = w.upgrade() {
                u.set_device_modal_edit(false);
                u.set_form_name("".into());
                u.set_form_host("".into());
                u.set_form_type_id("mikrotik".into());
                u.set_form_type_label("MikroTik".into());
                u.set_form_group_id(def_grp.0.into());
                u.set_form_group_label(def_grp.1.into());
                u.set_form_parent_id(def_parent.0.into());
                u.set_form_parent_label(def_parent.1.into());
                u.set_form_protocol_id("ssh".into());
                u.set_form_protocol_label("SSH".into());
                u.set_form_port("22".into());
                u.set_form_model("".into());
                u.set_form_cred_mode("none".into());
                u.set_form_cred_profile_id(def_prof.0.into());
                u.set_form_cred_profile_label(def_prof.1.into());
                u.set_form_username("".into());
                u.set_form_password("".into());
                u.set_form_save_in_windows(false);
                u.set_form_ssh_legacy_algos(false);
                u.set_form_has_saved_secret(false);
                u.set_form_ssh_testing(false);
                u.set_form_ssh_test_ok(false);
                u.set_form_ssh_test_msg("".into());
                u.set_form_detecting_ifaces(false);
                u.set_form_supports_wan(true);
                u.set_form_outbound_interface("default".into());
                u.set_form_outbound_interface_label("Ruta predeterminada".into());
                u.set_form_wan_interface_label("".into());
                u.set_form_wan_target(wan_target.into());
                u.set_form_warn_local(warn_l.into());
                u.set_form_warn_wan(warn_w.into());
                u.set_form_notes("".into());
                u.set_form_error("".into());
                apply_form_type_capabilities(&u, DeviceType::Mikrotik);
                u.set_device_modal_open(true);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_open_edit_device(move |id| {
            let mut r = rt.borrow_mut();
            if let Some(d) = r.state.devices.iter().find(|x| x.id == id.as_str()).cloned() {
                r.editing_device_id = Some(d.id.clone());
                r.active_ssh_test_id = None;
                let glbl = r
                    .state
                    .groups
                    .iter()
                    .find(|g| g.id == d.group_id)
                    .map(|g| g.name.clone())
                    .unwrap_or_else(|| "Sin grupo".into());
                let (pid, plbl) = d
                    .parent_id
                    .as_ref()
                    .and_then(|pid| r.state.devices.iter().find(|x| &x.id == pid))
                    .map(|p| (p.id.clone(), p.name.clone()))
                    .unwrap_or_else(|| (String::new(), "Raíz (sin padre)".into()));
                let (cpid, cplbl) = d
                    .credential_profile_id
                    .as_ref()
                    .and_then(|pid| r.state.credential_profiles.iter().find(|p| &p.id == pid))
                    .map(|p| (p.id.clone(), format!("{} (@{})", p.name, p.username)))
                    .unwrap_or_else(|| {
                        r.state
                            .credential_profiles
                            .first()
                            .map(|p| (p.id.clone(), format!("{} (@{})", p.name, p.username)))
                            .unwrap_or_else(|| (String::new(), "Sin perfil".into()))
                    });
                let cmode = match d.credential_mode {
                    CredentialMode::Shared => "shared",
                    CredentialMode::Custom => "custom",
                    CredentialMode::None => "none",
                };
                if let Some(u) = w.upgrade() {
                    let has_dev_sec = r.secrets.has_device_secret(&d.id)
                        || r.saved_win_devices.contains(&d.id);
                    u.set_device_modal_edit(true);
                    u.set_form_name(d.name.into());
                    u.set_form_host(d.host.into());
                    u.set_form_type_id(SharedString::from(type_key(d.device_type)));
                    u.set_form_type_label(SharedString::from(backend::device_type_label(
                        d.device_type,
                    )));
                    u.set_form_group_id(d.group_id.into());
                    u.set_form_group_label(glbl.into());
                    u.set_form_parent_id(pid.into());
                    u.set_form_parent_label(plbl.into());
                    u.set_form_protocol_id(SharedString::from(protocol_key(d.protocol)));
                    u.set_form_protocol_label(SharedString::from(backend::protocol_label(
                        d.protocol,
                    )));
                    u.set_form_port(SharedString::from(if d.port > 0 {
                        d.port.to_string()
                    } else {
                        String::new()
                    }));
                    u.set_form_model(d.model.into());
                    u.set_form_cred_mode(cmode.into());
                    u.set_form_cred_profile_id(cpid.into());
                    u.set_form_cred_profile_label(cplbl.into());
                    u.set_form_username(d.username.into());
                    u.set_form_password("".into());
                    u.set_form_save_in_windows(d.save_in_windows);
                    u.set_form_ssh_legacy_algos(d.ssh_legacy_algos);
                    u.set_form_has_saved_secret(has_dev_sec);
                    u.set_form_ssh_testing(false);
                    u.set_form_ssh_test_ok(false);
                    u.set_form_ssh_test_msg("".into());
                    u.set_form_detecting_ifaces(false);
                    u.set_form_supports_wan(d.supports_internet_ping);
                    u.set_form_outbound_interface(d.outbound_interface.clone().into());
                    u.set_form_outbound_interface_label(SharedString::from(
                        backend::outbound_interface_label(&d.outbound_interface),
                    ));
                    u.set_form_wan_interface_label(d.wan_interface_label.into());
                    u.set_form_wan_target(d.internet_target.into());
                    u.set_form_warn_local(SharedString::from(format!("{:.0}", d.warn_local_ms)));
                    u.set_form_warn_wan(SharedString::from(format!("{:.0}", d.warn_internet_ms)));
                    u.set_form_notes(d.notes.into());
                    u.set_form_error("".into());
                    apply_form_type_capabilities(&u, d.device_type);
                    u.set_device_modal_open(true);
                }
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_close_device_modal(move || {
            if let Some(u) = w.upgrade() {
                u.set_device_modal_open(false);
                u.set_form_password("".into());
                u.set_form_ssh_testing(false);
                u.set_form_detecting_ifaces(false);
            }
            let mut r = rt.borrow_mut();
            r.editing_device_id = None;
            r.active_ssh_test_id = None;
            r.active_ssh_ifaces_id = None;
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_submit_device_form(move || {
            let Some(u) = w.upgrade() else { return };
            let mut r = rt.borrow_mut();

            let proto = parse_protocol(u.get_form_protocol_id().as_str());
            let port_parsed = u.get_form_port().trim().parse::<u16>().unwrap_or(0);
            let parent_raw = u.get_form_parent_id().to_string();
            let cmode = match u.get_form_cred_mode().as_str() {
                "shared" => CredentialMode::Shared,
                "custom" => CredentialMode::Custom,
                _ => CredentialMode::None,
            };
            let prof_raw = u.get_form_cred_profile_id().to_string();
            let pwd_raw = u.get_form_password().to_string();
            let warn_l = u
                .get_form_warn_local()
                .trim()
                .parse::<f64>()
                .unwrap_or(r.state.settings.global_warn_local_ms);
            let warn_w = u
                .get_form_warn_wan()
                .trim()
                .parse::<f64>()
                .unwrap_or(r.state.settings.global_warn_internet_ms);
            let wan_target = {
                let raw = u.get_form_wan_target().trim().to_string();
                if raw.is_empty() {
                    r.state.settings.default_internet_target.clone()
                } else {
                    raw
                }
            };

            let input = DeviceFormInput {
                name: u.get_form_name().to_string(),
                host: u.get_form_host().to_string(),
                device_type: parse_device_type(u.get_form_type_id().as_str()),
                group_id: u.get_form_group_id().to_string(),
                parent_id: if parent_raw.is_empty() {
                    None
                } else {
                    Some(parent_raw)
                },
                protocol: proto,
                port: port_parsed,
                username: u.get_form_username().to_string(),
                credential_mode: cmode,
                credential_profile_id: if cmode == CredentialMode::Shared && !prof_raw.is_empty() {
                    Some(prof_raw)
                } else {
                    None
                },
                session_password: if pwd_raw.is_empty() {
                    None
                } else {
                    Some(Zeroizing::new(pwd_raw))
                },
                save_in_windows: u.get_form_save_in_windows(),
                ssh_legacy_algos: u.get_form_ssh_legacy_algos(),
                internet_target: wan_target,
                supports_internet_ping: u.get_form_supports_wan(),
                outbound_interface: u.get_form_outbound_interface().to_string(),
                wan_interface_label: u.get_form_wan_interface_label().to_string(),
                warn_local_ms: warn_l,
                warn_internet_ms: warn_w,
                model: u.get_form_model().to_string(),
                notes: u.get_form_notes().to_string(),
            };
            let mut secrets = std::mem::take(&mut r.secrets);
            let mut rng = backend::Rng::new(backend::now_ms() as u64);
            let is_edit = r.editing_device_id.is_some();
            let res = if let Some(edit_id) = r.editing_device_id.clone() {
                let target_changed = r
                    .state
                    .devices
                    .iter()
                    .find(|d| d.id == edit_id)
                    .map(|d| {
                        d.host != input.host || d.port != input.port || d.protocol != input.protocol
                    })
                    .unwrap_or(false);
                let out = backend::update_device(&mut r.state, &mut secrets, &edit_id, input)
                    .map(|_| edit_id.clone());
                if out.is_ok() && target_changed {
                    r.host_key_mismatches.remove(&edit_id);
                }
                out
            } else {
                backend::add_device(&mut r.state, &mut secrets, input, &mut rng)
            };
            r.secrets = secrets;
            match res {
                Ok(dev_id) => {
                    r.refresh_saved_win_devices();
                    r.selected_device_id = Some(dev_id.clone());
                    r.editing_device_id = None;
                    r.active_ssh_test_id = None;
                    r.active_ssh_ifaces_id = None;
                    u.set_device_modal_open(false);
                    u.set_form_password("".into());
                    r.push_toast(
                        EventSeverity::Info,
                        if is_edit {
                            "Elemento actualizado".into()
                        } else {
                            "Elemento añadido a la red".into()
                        },
                        String::new(),
                    );
                    if !r.state.settings.simulation_mode {
                        let ids = vec![dev_id];
                        let _ = start_real_poll_wave(&mut r, Some(&ids), false);
                    }
                    backend::save_state(&r.state);
                    sync_ui_from_state(&u, &r);
                    refresh_tray(&r);
                }
                Err(err) => {
                    u.set_form_error(SharedString::from(err));
                }
            }
        });
    }

    // Grupos (crear / renombrar en línea / eliminar con mensajes de error)
    {
        let w = weak_ui.clone();
        ui.on_open_groups_modal(move || {
            if let Some(u) = w.upgrade() {
                u.set_groups_error("".into());
                u.set_renaming_group_id("".into());
                u.set_groups_modal_open(true);
            }
        });
    }
    {
        let w = weak_ui.clone();
        ui.on_close_groups_modal(move || {
            if let Some(u) = w.upgrade() {
                u.set_groups_modal_open(false);
                u.set_groups_error("".into());
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_add_group(move |name| {
            let mut r = rt.borrow_mut();
            match backend::add_group(&mut r.state, name.as_str()) {
                Ok(_) => {
                    backend::save_state(&r.state);
                    if let Some(u) = w.upgrade() {
                        u.set_groups_error("".into());
                        sync_ui_from_state(&u, &r);
                    }
                }
                Err(err) => {
                    if let Some(u) = w.upgrade() {
                        u.set_groups_error(SharedString::from(err));
                    }
                }
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_rename_group(move |gid, name| {
            let mut r = rt.borrow_mut();
            match backend::rename_group(&mut r.state, gid.as_str(), name.as_str()) {
                Ok(()) => {
                    backend::save_state(&r.state);
                    if let Some(u) = w.upgrade() {
                        u.set_groups_error("".into());
                        sync_ui_from_state(&u, &r);
                    }
                }
                Err(err) => {
                    if let Some(u) = w.upgrade() {
                        u.set_groups_error(SharedString::from(err));
                    }
                }
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_delete_group(move |gid| {
            let mut r = rt.borrow_mut();
            match backend::delete_group(&mut r.state, gid.as_str()) {
                Ok(()) => {
                    if r.filter.group_id == gid.as_str() {
                        r.filter.group_id = "all".to_string();
                    }
                    backend::save_state(&r.state);
                    if let Some(u) = w.upgrade() {
                        u.set_groups_error("".into());
                        sync_ui_from_state(&u, &r);
                    }
                }
                Err(err) => {
                    if let Some(u) = w.upgrade() {
                        u.set_groups_error(SharedString::from(err));
                    }
                }
            }
        });
    }

    // CRUD Perfiles de credenciales (Ajustes)
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_save_cred_profile(move || {
            let Some(u) = w.upgrade() else { return };
            let mut r = rt.borrow_mut();
            let edit_id = u.get_prof_edit_id().to_string();
            let name = u.get_prof_name().to_string();
            let user = u.get_prof_username().to_string();
            let pwd = u.get_prof_password().to_string();
            let notes = u.get_prof_notes().to_string();
            let save_win = u.get_prof_save_in_windows();
            let pwd_opt = if pwd.is_empty() {
                None
            } else {
                Some(pwd.as_str())
            };
            let mut secrets = std::mem::take(&mut r.secrets);
            let res = if edit_id.is_empty() {
                backend::add_credential_profile(
                    &mut r.state,
                    &mut secrets,
                    &name,
                    &user,
                    &notes,
                    pwd_opt,
                    save_win,
                )
            } else {
                backend::update_credential_profile(
                    &mut r.state,
                    &mut secrets,
                    &edit_id,
                    &name,
                    &user,
                    &notes,
                    pwd_opt,
                    save_win,
                )
                .map(|_| edit_id.clone())
            };
            r.secrets = secrets;
            match res {
                Ok(saved_pid) => {
                    r.refresh_saved_win_profiles();
                    let stored_in_win = r.saved_win_profiles.contains(&saved_pid);
                    u.set_prof_edit_id("".into());
                    u.set_prof_name("".into());
                    u.set_prof_username("".into());
                    u.set_prof_password("".into());
                    u.set_prof_save_in_windows(false);
                    u.set_prof_notes("".into());
                    u.set_prof_error("".into());
                    let detail = if save_win && stored_in_win {
                        "Contraseña guardada en Windows.".into()
                    } else if save_win && !stored_in_win {
                        "Perfil guardado (no se pudo persistir la contraseña en Windows).".into()
                    } else {
                        "Contraseña solo en esta sesión.".into()
                    };
                    r.push_toast(
                        if save_win && !stored_in_win {
                            EventSeverity::Warning
                        } else {
                            EventSeverity::Info
                        },
                        if edit_id.is_empty() {
                            "Perfil creado".into()
                        } else {
                            "Perfil actualizado".into()
                        },
                        detail,
                    );
                    backend::save_state(&r.state);
                    sync_ui_from_state(&u, &r);
                }
                Err(err) => {
                    u.set_prof_error(SharedString::from(err));
                }
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_delete_cred_profile(move |pid| {
            let mut r = rt.borrow_mut();
            let mut secrets = std::mem::take(&mut r.secrets);
            backend::delete_credential_profile(&mut r.state, &mut secrets, pid.as_str());
            r.secrets = secrets;
            r.refresh_saved_win_profiles();
            r.push_toast(
                EventSeverity::Info,
                "Perfil eliminado".into(),
                "Los equipos asociados pasaron a Sin acceso.".into(),
            );
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                if u.get_prof_edit_id().as_str() == pid.as_str() {
                    u.set_prof_edit_id("".into());
                    u.set_prof_name("".into());
                    u.set_prof_username("".into());
                    u.set_prof_password("".into());
                    u.set_prof_save_in_windows(false);
                    u.set_prof_notes("".into());
                    u.set_prof_error("".into());
                }
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_forget_cred_profile(move |pid| {
            let mut r = rt.borrow_mut();
            let mut secrets = std::mem::take(&mut r.secrets);
            backend::forget_profile_secret(&mut r.state, &mut secrets, pid.as_str());
            r.secrets = secrets;
            r.refresh_saved_win_profiles();
            r.push_toast(
                EventSeverity::Info,
                "Contraseña olvidada".into(),
                "Se eliminó de la sesión y de Windows.".into(),
            );
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_forget_device_secret(move || {
            let mut r = rt.borrow_mut();
            if let Some(edit_id) = r.editing_device_id.clone() {
                let mut secrets = std::mem::take(&mut r.secrets);
                backend::forget_device_secret(&mut r.state, &mut secrets, &edit_id);
                r.secrets = secrets;
                r.refresh_saved_win_devices();
                backend::save_state(&r.state);
                if let Some(u) = w.upgrade() {
                    u.set_form_password("".into());
                    u.set_form_save_in_windows(false);
                    u.set_form_has_saved_secret(false);
                    u.set_form_ssh_test_ok(true);
                    u.set_form_ssh_test_msg("Contraseña eliminada.".into());
                    sync_ui_from_state(&u, &r);
                }
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_test_ssh_connection(move || {
            let Some(u) = w.upgrade() else { return };
            let mut r = rt.borrow_mut();
            match resolve_form_ssh_target(&u, &r) {
                Ok((dt, host, port, creds)) => {
                    if r.ssh_worker.is_some() {
                        r.ssh_test_seq += 1;
                        let req_id = r.ssh_test_seq;
                        let dev_id = r.editing_device_id.clone();
                        r.active_ssh_test_id = Some(req_id);
                        u.set_form_ssh_testing(true);
                        u.set_form_ssh_test_ok(false);
                        u.set_form_ssh_test_msg("Conectando por SSH…".into());
                        if let Some(worker) = r.ssh_worker.as_ref() {
                            worker.submit(SshTask::TestConnection {
                                request_id: req_id,
                                device_id: dev_id,
                                device_type: dt,
                                host,
                                port,
                                creds,
                            });
                        }
                    } else {
                        u.set_form_ssh_test_ok(false);
                        u.set_form_ssh_test_msg("Motor SSH no disponible.".into());
                    }
                }
                Err(msg) => {
                    u.set_form_ssh_test_ok(false);
                    u.set_form_ssh_test_msg(SharedString::from(msg));
                }
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_detect_interfaces(move || {
            let Some(u) = w.upgrade() else { return };
            let mut r = rt.borrow_mut();
            let Some(edit_id) = r.editing_device_id.clone() else {
                u.set_form_ssh_test_ok(false);
                u.set_form_ssh_test_msg("Guarda el equipo antes de detectar interfaces.".into());
                return;
            };
            match resolve_form_ssh_target(&u, &r) {
                Ok((_dt, host, port, creds)) => {
                    if r.ssh_worker.is_some() {
                        r.ssh_test_seq += 1;
                        let req_id = r.ssh_test_seq;
                        r.active_ssh_ifaces_id = Some(req_id);
                        u.set_form_detecting_ifaces(true);
                        u.set_form_ssh_test_ok(false);
                        u.set_form_ssh_test_msg("Leyendo interfaces…".into());
                        if let Some(worker) = r.ssh_worker.as_ref() {
                            worker.submit(SshTask::DetectInterfaces {
                                request_id: req_id,
                                device_id: edit_id,
                                host,
                                port,
                                creds,
                            });
                        }
                    }
                }
                Err(msg) => {
                    u.set_form_ssh_test_ok(false);
                    u.set_form_ssh_test_msg(SharedString::from(msg));
                }
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_trust_host_key(move |dev_id| {
            let mut r = rt.borrow_mut();
            if let Some(mm) = r.host_key_mismatches.remove(dev_id.as_str()) {
                if let Some(worker) = r.ssh_worker.as_ref() {
                    worker.submit(SshTask::TrustHostKey {
                        host: mm.host,
                        port: mm.port,
                        algorithm: mm.algorithm,
                        fingerprint: mm.new_fingerprint,
                    });
                }
                if let Some(dev) = r.state.devices.iter_mut().find(|d| d.id == dev_id.as_str()) {
                    dev.metrics.external_status = ExternalCheckStatus::PendingSsh;
                }
                r.push_toast(
                    EventSeverity::Info,
                    "Nueva huella aceptada".into(),
                    "Reconectando por SSH…".into(),
                );
                if !r.state.settings.simulation_mode {
                    start_real_ssh_poll_wave(&mut r, Some(dev_id.as_str()));
                }
                backend::save_state(&r.state);
                if let Some(u) = w.upgrade() {
                    sync_ui_from_state(&u, &r);
                }
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_keep_host_key_block(move |_dev_id| {
            let mut r = rt.borrow_mut();
            r.push_toast(
                EventSeverity::Warning,
                "Conexión SSH bloqueada".into(),
                "Se mantuvo el bloqueo hasta verificar la huella del equipo.".into(),
            );
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_set_ssh_interval(move |sec| {
            let mut r = rt.borrow_mut();
            let clean = match sec {
                15 | 30 | 60 | 120 => sec as u32,
                _ => 30,
            };
            r.state.settings.ssh_poll_interval_sec = clean;
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }

    // Terminal SSH
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_open_terminal_for(move |id| {
            let mut r = rt.borrow_mut();
            r.terminal_device_id = Some(id.to_string());
            r.active_nav = NavSection::Terminal;
            r.selected_device_id = None;
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_clear_terminal(move || {
            let mut r = rt.borrow_mut();
            r.terminal_lines.clear();
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_run_terminal_cmd(move |cmd| {
            let trimmed = cmd.trim().to_string();
            if trimmed.is_empty() {
                return;
            }
            let mut r = rt.borrow_mut();
            if trimmed.eq_ignore_ascii_case("clear") {
                r.terminal_lines.clear();
            } else if let Some(tid) = r.terminal_device_id.clone() {
                if let Some(dev) = r.state.devices.iter().find(|d| d.id == tid).cloned() {
                    let cred = backend::get_effective_credential(
                        &dev,
                        &r.state.credential_profiles,
                        &r.secrets,
                    );
                    let prompt = backend::get_terminal_prompt(&dev, &cred);
                    r.terminal_lines.push(TerminalLine {
                        id: backend::next_id("cmd"),
                        kind: TerminalLineKind::Command,
                        text: format!("{} {}", prompt, trimmed),
                        ts: backend::now_ms(),
                    });
                    if r.state.settings.simulation_mode || trimmed.eq_ignore_ascii_case("help") {
                        let mut out = backend::execute_terminal_command(&dev, &trimmed);
                        r.terminal_lines.append(&mut out);
                    } else if !backend::element_capabilities(dev.device_type).supports_ssh_terminal {
                        r.terminal_lines.push(TerminalLine {
                            id: backend::next_id("err"),
                            kind: TerminalLineKind::Error,
                            text: "Este tipo de equipo no admite consola SSH.".to_string(),
                            ts: backend::now_ms(),
                        });
                    } else if r.host_key_mismatches.contains_key(&dev.id) {
                        r.terminal_lines.push(TerminalLine {
                            id: backend::next_id("err"),
                            kind: TerminalLineKind::Error,
                            text: "Conexión bloqueada: la huella SSH del equipo cambió.".to_string(),
                            ts: backend::now_ms(),
                        });
                    } else {
                        match backend::resolve_ssh_credentials(
                            &dev,
                            &r.state.credential_profiles,
                            &r.secrets,
                        ) {
                            Ok(creds) => {
                                if r.ssh_worker.is_some() {
                                    r.ssh_test_seq += 1;
                                    let req_id = r.ssh_test_seq;
                                    r.active_ssh_exec_id = Some(req_id);
                                    let port = ssh_port_for(dev.protocol, dev.port);
                                    if let Some(worker) = r.ssh_worker.as_ref() {
                                        worker.submit(SshTask::ExecCommand {
                                            request_id: req_id,
                                            device_id: dev.id.clone(),
                                            host: dev.host.clone(),
                                            port,
                                            creds,
                                            command: trimmed,
                                        });
                                    }
                                } else {
                                    r.terminal_lines.push(TerminalLine {
                                        id: backend::next_id("err"),
                                        kind: TerminalLineKind::Error,
                                        text: "Motor SSH no disponible.".to_string(),
                                        ts: backend::now_ms(),
                                    });
                                }
                            }
                            Err(_) => {
                                r.terminal_lines.push(TerminalLine {
                                    id: format!("err-{}", backend::now_ms()),
                                    kind: TerminalLineKind::Error,
                                    text: "Falta usuario o contraseña para conectar por SSH.".to_string(),
                                    ts: backend::now_ms(),
                                });
                            }
                        }
                    }
                    if r.terminal_lines.len() > 220 {
                        let overflow = r.terminal_lines.len() - 220;
                        r.terminal_lines.drain(0..overflow);
                    }
                }
            }
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }

    // Eventos y ajustes extra (umbrales, destino WAN, exportar/importar JSON)
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_mark_events_read(move || {
            let mut r = rt.borrow_mut();
            backend::mark_all_events_read(&mut r.state);
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
            refresh_tray(&r);
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_clear_all_events(move || {
            let mut r = rt.borrow_mut();
            backend::clear_events(&mut r.state);
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
            refresh_tray(&r);
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_set_poll_interval(move |sec| {
            let mut r = rt.borrow_mut();
            r.state.settings.poll_interval_sec = sec.max(2) as u32;
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_save_global_thresholds(move |local_str, wan_str| {
            let mut r = rt.borrow_mut();
            let l = local_str
                .trim()
                .parse::<f64>()
                .unwrap_or(r.state.settings.global_warn_local_ms)
                .clamp(5.0, 5000.0);
            let wn = wan_str
                .trim()
                .parse::<f64>()
                .unwrap_or(r.state.settings.global_warn_internet_ms)
                .clamp(10.0, 5000.0);
            r.state.settings.global_warn_local_ms = l;
            r.state.settings.global_warn_internet_ms = wn;
            r.push_toast(
                EventSeverity::Info,
                "Límites globales actualizados".into(),
                format!("Local: {:.0} ms · Externa: {:.0} ms", l, wn),
            );
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_export_json(move || {
            let mut r = rt.borrow_mut();
            if let Some(path) = win_platform::pick_save_json_path("lagping-respaldo.json") {
                match backend::build_export_json(&r.state)
                    .and_then(|json| fs::write(&path, json).map_err(|e| format!("Error al escribir archivo: {}", e)))
                {
                    Ok(()) => {
                        r.push_toast(
                            EventSeverity::Recovery,
                            "Copia exportada".into(),
                            format!("Guardada sin contraseñas en {}", path.display()),
                        );
                    }
                    Err(err) => {
                        r.push_toast(EventSeverity::Critical, "Error al exportar".into(), err);
                    }
                }
                if let Some(u) = w.upgrade() {
                    sync_ui_from_state(&u, &r);
                }
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_import_json(move || {
            let Some(path) = win_platform::pick_open_json_path() else {
                return;
            };
            let read_res = fs::metadata(&path)
                .map_err(|e| format!("No se pudo inspeccionar el archivo: {}", e))
                .and_then(|meta| {
                    if meta.len() > 10 * 1024 * 1024 {
                        Err("El archivo excede el límite máximo permitido (10 MB).".to_string())
                    } else {
                        fs::read_to_string(&path)
                            .map_err(|e| format!("No se pudo leer el archivo: {}", e))
                    }
                })
                .and_then(|raw| backend::parse_import_json(&raw));

            let mut r = rt.borrow_mut();
            match read_res {
                Ok(imported) => {
                    r.poll_rx = None;
                    r.poll_manual_pending = false;
                    r.ssh_in_flight.clear();
                    r.editing_device_id = None;
                    r.active_ssh_test_id = None;
                    r.active_ssh_ifaces_id = None;
                    r.active_ssh_exec_id = None;
                    r.state = imported;
                    r.selected_device_id = None;
                    r.filter = DeviceFilter::default();
                    r.terminal_device_id = r
                        .state
                        .devices
                        .iter()
                        .find(|d| backend::element_capabilities(d.device_type).supports_ssh_terminal)
                        .or_else(|| r.state.devices.first())
                        .map(|d| d.id.clone());
                    r.secrets = backend::SessionSecrets::default();
                    r.host_key_mismatches.clear();
                    r.refresh_saved_win_profiles();
                    r.refresh_saved_win_devices();
                    let dev_count = r.state.devices.len();
                    r.push_toast(
                        EventSeverity::Recovery,
                        "Copia importada".into(),
                        format!(
                            "{} equipos cargados (reingresa contraseñas si aplica).",
                            dev_count
                        ),
                    );
                    backend::save_state(&r.state);
                }
                Err(err) => {
                    r.push_toast(EventSeverity::Critical, "Error al importar".into(), err);
                }
            }
            if let Some(u) = w.upgrade() {
                u.set_search_query("".into());
                u.set_device_modal_open(false);
                sync_ui_from_state(&u, &r);
            }
            refresh_tray(&r);
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_set_simulation_mode(move |sim| {
            let mut r = rt.borrow_mut();
            r.state.settings.simulation_mode = sim;
            r.poll_rx = None;
            r.poll_manual_pending = false;
            r.ssh_in_flight.clear();
            r.active_ssh_test_id = None;
            r.active_ssh_ifaces_id = None;
            r.active_ssh_exec_id = None;
            r.terminal_lines = vec![TerminalLine {
                id: backend::next_id("term"),
                kind: TerminalLineKind::Info,
                text: if sim {
                    "Modo de prueba activo · Escribe \"help\" o elige un comando rápido.".into()
                } else {
                    "Modo en vivo activo · Escribe un comando SSH o elige uno rápido.".into()
                },
                ts: backend::now_ms(),
            }];
            if sim {
                let mut rng = backend::Rng::new(backend::now_ms() as u64 ^ 0x51A0);
                let _ = backend::run_poll_cycle(&mut r.state, None, &mut rng);
                r.push_toast(
                    EventSeverity::Info,
                    "Modo de prueba activo".into(),
                    "Mostrando datos de ejemplo.".into(),
                );
            } else {
                r.state.events.clear();
                backend::clear_metrics_for_real_mode(&mut r.state);
                let dispatched = start_real_poll_wave(&mut r, None, false);
                let ssh_dispatched = start_real_ssh_poll_wave(&mut r, None);
                r.push_toast(
                    EventSeverity::Info,
                    "Monitoreo en vivo activo".into(),
                    if dispatched > 0 {
                        if ssh_dispatched > 0 {
                            format!("Probando {} equipos ({} por SSH)…", dispatched, ssh_dispatched)
                        } else {
                            format!("Probando {} equipos…", dispatched)
                        }
                    } else {
                        "Sin equipos activos para probar.".into()
                    },
                );
            }
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
            refresh_tray(&r);
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        ui.on_reset_demo_data(move || {
            let mut r = rt.borrow_mut();
            r.poll_rx = None;
            r.poll_manual_pending = false;
            r.ssh_in_flight.clear();
            r.editing_device_id = None;
            r.active_ssh_test_id = None;
            r.active_ssh_ifaces_id = None;
            r.active_ssh_exec_id = None;
            r.state = backend::create_initial_state();
            r.state.settings.simulation_mode = true;
            r.selected_device_id = None;
            r.terminal_device_id = r
                .state
                .devices
                .iter()
                .find(|d| d.id == "dev-mk-core")
                .or_else(|| r.state.devices.first())
                .map(|d| d.id.clone());
            r.terminal_lines = vec![TerminalLine {
                id: backend::next_id("term"),
                kind: TerminalLineKind::Info,
                text: "Consola de prueba lista · Escribe \"help\" o elige un comando rápido.".into(),
                ts: backend::now_ms(),
            }];
            r.secrets = backend::SessionSecrets::default();
            r.host_key_mismatches.clear();
            r.last_ssh_poll_ms = 0;
            r.refresh_saved_win_profiles();
            r.refresh_saved_win_devices();
            r.filter = DeviceFilter::default();
            r.push_toast(
                EventSeverity::Info,
                "Datos de ejemplo restablecidos".into(),
                "Modo de prueba activado.".into(),
            );
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                u.set_search_query("".into());
                u.set_device_modal_open(false);
                sync_ui_from_state(&u, &r);
            }
            refresh_tray(&r);
        });
    }

    // Temporizador 1: sondeo automático respetando poll_interval_sec dinámicamente
    let poll_timer = Timer::default();
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        poll_timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            let mut r = rt.borrow_mut();
            if !r.state.settings.monitoring_active {
                return;
            }
            let now = backend::now_ms();
            let interval_ms = (r.state.settings.poll_interval_sec.max(2) as i64) * 1000;
            if r.state.settings.simulation_mode {
                if now - r.last_poll_ms < interval_ms {
                    return;
                }
                r.last_poll_ms = now;
                let mut rng = backend::Rng::new(now as u64 ^ 0x1337);
                let evs = backend::run_poll_cycle(&mut r.state, None, &mut rng);
                if let Some(first) = evs.first() {
                    r.push_toast(
                        first.severity,
                        format!("{}: {}", first.device_name, first.title),
                        first.detail.clone(),
                    );
                }
                if let Some(u) = w.upgrade() {
                    sync_ui_from_state(&u, &r);
                }
                refresh_tray(&r);
            } else {
                if now - r.last_poll_ms >= interval_ms && r.poll_rx.is_none() {
                    start_real_poll_wave(&mut r, None, false);
                }
                let ssh_iv_ms = (r.state.settings.ssh_poll_interval_sec.max(15) as i64) * 1000;
                if now - r.last_ssh_poll_ms >= ssh_iv_ms {
                    start_real_ssh_poll_wave(&mut r, None);
                }
            }
        });
    }

    // Drenaje instantáneo push (invoke_from_event_loop) + respaldo por temporizador
    let drain_bg_and_maintenance = {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let refresh_tray = refresh_tray.clone();
        move || {
            let Ok(mut r) = rt.try_borrow_mut() else {
                return;
            };
            let now = backend::now_ms();
            let mut dirty = backend::prune_expired_toasts(&mut r.toasts, now);
            let mut refresh_needed = false;

            if let Some(due) = r.settings_save_due_ms {
                if now >= due {
                    r.settings_save_due_ms = None;
                    backend::save_state(&r.state);
                }
            }

            let recv_outcome = r.poll_rx.as_ref().map(|rx| rx.try_recv());
            if let Some(outcome) = recv_outcome {
                match outcome {
                    Ok(results) => {
                        r.poll_rx = None;
                        let manual = r.poll_manual_pending;
                        r.poll_manual_pending = false;
                        let evs = backend::apply_probe_results(&mut r.state, &results);
                        if let Some(first) = evs.first() {
                            r.push_toast(
                                first.severity,
                                format!("{}: {}", first.device_name, first.title),
                                first.detail.clone(),
                            );
                        } else if manual {
                            r.push_toast(
                                EventSeverity::Info,
                                "Comprobación completada".into(),
                                format!("{} equipo(s) actualizados.", results.len()),
                            );
                        }
                        if !evs.is_empty() || manual {
                            backend::save_state(&r.state);
                        }
                        dirty = true;
                        refresh_needed = true;
                    }
                    Err(TryRecvError::Disconnected) => {
                        r.poll_rx = None;
                        r.poll_manual_pending = false;
                    }
                    Err(TryRecvError::Empty) => {}
                }
            }

            let ssh_replies: Vec<SshReply> = r
                .ssh_worker
                .as_ref()
                .map(|worker| worker.drain_replies())
                .unwrap_or_default();
            for rep in ssh_replies {
                match rep {
                    SshReply::Metrics(res) => {
                        r.ssh_in_flight.remove(&res.device_id);
                        if let Some(mm) = res.host_key_mismatch.clone() {
                            r.host_key_mismatches.insert(res.device_id.clone(), mm);
                        } else if matches!(
                            res.external_status,
                            ExternalCheckStatus::Ok | ExternalCheckStatus::Degraded
                        ) {
                            r.host_key_mismatches.remove(&res.device_id);
                        }
                        let evs = backend::apply_ssh_metrics_result(&mut r.state, &res);
                        if let Some(first) = evs.first() {
                            r.push_toast(
                                first.severity,
                                format!("{}: {}", first.device_name, first.title),
                                first.detail.clone(),
                            );
                        }
                        if !evs.is_empty() || res.model.is_some() || res.firmware.is_some() {
                            backend::save_state(&r.state);
                        }
                        dirty = true;
                        refresh_needed = true;
                    }
                    SshReply::Test(res) => {
                        let is_active = r.active_ssh_test_id == Some(res.request_id);
                        if let Some(target_id) = res.device_id.clone() {
                            if let Some(mm) = res.host_key_mismatch {
                                r.host_key_mismatches.insert(target_id.clone(), mm);
                            } else if res.ok {
                                r.host_key_mismatches.remove(&target_id);
                                if !res.interfaces.is_empty() {
                                    backend::apply_ssh_interfaces(
                                        &mut r.state,
                                        &target_id,
                                        &res.interfaces,
                                    );
                                }
                                if let Some(dev) =
                                    r.state.devices.iter_mut().find(|d| d.id == target_id)
                                {
                                    if let Some(m) = res.model {
                                        dev.model = m;
                                    }
                                    if let Some(f) = res.firmware {
                                        dev.firmware = f;
                                    }
                                }
                                backend::save_state(&r.state);
                            }
                        }
                        if is_active {
                            r.active_ssh_test_id = None;
                            if let Some(u) = w.upgrade() {
                                u.set_form_ssh_testing(false);
                                u.set_form_ssh_test_ok(res.ok);
                                u.set_form_ssh_test_msg(SharedString::from(res.message));
                            }
                            dirty = true;
                        }
                    }
                    SshReply::Interfaces(res) => {
                        let is_active = r.active_ssh_ifaces_id == Some(res.request_id);
                        if let Some(mm) = res.host_key_mismatch {
                            r.host_key_mismatches.insert(res.device_id.clone(), mm);
                        } else if res.error.is_none() {
                            backend::apply_ssh_interfaces(&mut r.state, &res.device_id, &res.interfaces);
                            backend::save_state(&r.state);
                        }
                        if is_active {
                            r.active_ssh_ifaces_id = None;
                            if let Some(u) = w.upgrade() {
                                u.set_form_detecting_ifaces(false);
                                if let Some(err) = res.error {
                                    u.set_form_ssh_test_ok(false);
                                    u.set_form_ssh_test_msg(SharedString::from(err));
                                } else {
                                    u.set_form_ssh_test_ok(true);
                                    u.set_form_ssh_test_msg(SharedString::from(format!(
                                        "Se detectaron {} interfaces.",
                                        res.interfaces.len()
                                    )));
                                }
                            }
                            dirty = true;
                        }
                    }
                    SshReply::Exec(res) => {
                        if let Some(mm) = res.host_key_mismatch {
                            r.host_key_mismatches.insert(res.device_id.clone(), mm);
                        }
                        let same_dev = r.terminal_device_id.as_deref() == Some(res.device_id.as_str());
                        let is_active = r.active_ssh_exec_id == Some(res.request_id);
                        if is_active {
                            r.active_ssh_exec_id = None;
                        }
                        if same_dev {
                            r.terminal_lines.push(TerminalLine {
                                id: backend::next_id("ssh-out"),
                                kind: if res.ok {
                                    TerminalLineKind::Output
                                } else {
                                    TerminalLineKind::Error
                                },
                                text: res.output,
                                ts: backend::now_ms(),
                            });
                            if r.terminal_lines.len() > 220 {
                                let overflow = r.terminal_lines.len() - 220;
                                r.terminal_lines.drain(0..overflow);
                            }
                            dirty = true;
                        }
                    }
                }
            }

            if dirty {
                if let Some(u) = w.upgrade() {
                    sync_ui_from_state(&u, &r);
                }
            }
            if refresh_needed {
                refresh_tray(&r);
            }
        }
    };

    {
        let f = drain_bg_and_maintenance.clone();
        ui.on_bg_wake(move || f());
    }

    // Temporizador 2: caducidad de toasts, flush de guardado diferido y respaldo de drenaje
    let toast_timer = Timer::default();
    {
        let f = drain_bg_and_maintenance;
        toast_timer.start(TimerMode::Repeated, Duration::from_millis(450), move || f());
    }

    // Temporizador 3: cola de eventos del icono nativo en la zona de notificaciones de Windows
    let tray_timer = Timer::default();
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        let tray = tray.clone();
        let refresh_tray = refresh_tray.clone();
        tray_timer.start(TimerMode::Repeated, Duration::from_millis(150), move || {
            let Some(t) = tray.as_ref() else { return };
            let actions = t.poll_actions();
            if actions.is_empty() {
                return;
            }
            for act in actions {
                match act {
                    win_platform::TrayAction::ShowWindow => {
                        if let Some(u) = w.upgrade() {
                            let _ = u.show();
                            let mut r = rt.borrow_mut();
                            let (_, backdrop_ok) = win_platform::apply_window_material(
                                u.window(),
                                r.state.settings.window_material,
                                r.state.settings.theme == ThemeMode::Dark,
                            );
                            r.native_backdrop_active = backdrop_ok;
                            sync_ui_from_state(&u, &r);
                        }
                    }
                    win_platform::TrayAction::PollAll => {
                        let mut r = rt.borrow_mut();
                        if r.state.settings.simulation_mode {
                            let mut rng = backend::Rng::new(backend::now_ms() as u64 ^ 0xFEED);
                            let evs = backend::run_poll_cycle(&mut r.state, None, &mut rng);
                            r.last_poll_ms = backend::now_ms();
                            if let Some(first) = evs.first() {
                                r.push_toast(
                                    first.severity,
                                    format!("{}: {}", first.device_name, first.title),
                                    first.detail.clone(),
                                );
                            }
                        } else {
                            let _ = start_real_poll_wave(&mut r, None, true);
                            let _ = start_real_ssh_poll_wave(&mut r, None);
                        }
                        if let Some(u) = w.upgrade() {
                            sync_ui_from_state(&u, &r);
                        }
                        refresh_tray(&r);
                    }
                    win_platform::TrayAction::ToggleMonitoring => {
                        let mut r = rt.borrow_mut();
                        r.state.settings.monitoring_active = !r.state.settings.monitoring_active;
                        backend::save_state(&r.state);
                        if let Some(u) = w.upgrade() {
                            sync_ui_from_state(&u, &r);
                        }
                        refresh_tray(&r);
                    }
                    win_platform::TrayAction::OpenEvents => {
                        let mut r = rt.borrow_mut();
                        r.active_nav = NavSection::Events;
                        if let Some(u) = w.upgrade() {
                            let _ = u.show();
                            let (_, backdrop_ok) = win_platform::apply_window_material(
                                u.window(),
                                r.state.settings.window_material,
                                r.state.settings.theme == ThemeMode::Dark,
                            );
                            r.native_backdrop_active = backdrop_ok;
                            sync_ui_from_state(&u, &r);
                        }
                    }
                    win_platform::TrayAction::TestAlert => {
                        let mut r = rt.borrow_mut();
                        r.push_toast(
                            EventSeverity::Info,
                            "Alerta de prueba".into(),
                            "Notificación enviada desde la bandeja del sistema.".into(),
                        );
                        if let Some(u) = w.upgrade() {
                            let _ = u.show();
                            let (_, backdrop_ok) = win_platform::apply_window_material(
                                u.window(),
                                r.state.settings.window_material,
                                r.state.settings.theme == ThemeMode::Dark,
                            );
                            r.native_backdrop_active = backdrop_ok;
                            sync_ui_from_state(&u, &r);
                        }
                    }
                    win_platform::TrayAction::Quit => {
                        let _ = slint::quit_event_loop();
                    }
                }
            }
        });
    }

    // Mostrar ventana y aplicar material DWM real una vez que winit cree y muestre el HWND
    ui.show()?;
    {
        let mut r = rt.borrow_mut();
        let (hwnd_ok, backdrop_ok) = win_platform::apply_window_material(
            ui.window(),
            r.state.settings.window_material,
            r.state.settings.theme == ThemeMode::Dark,
        );
        if hwnd_ok {
            r.native_backdrop_active = backdrop_ok;
            sync_ui_from_state(&ui, &r);
        }
    }

    let dwm_init_timer = Rc::new(Timer::default());
    {
        let dwm_timer_ref = dwm_init_timer.clone();
        let rt = rt.clone();
        let w = weak_ui.clone();
        let attempts = Rc::new(RefCell::new(0u32));
        dwm_init_timer.start(TimerMode::Repeated, Duration::from_millis(25), move || {
            let mut att = attempts.borrow_mut();
            *att += 1;
            let Some(u) = w.upgrade() else {
                dwm_timer_ref.stop();
                return;
            };
            let mut r = rt.borrow_mut();
            let (hwnd_ok, backdrop_ok) = win_platform::apply_window_material(
                u.window(),
                r.state.settings.window_material,
                r.state.settings.theme == ThemeMode::Dark,
            );
            if hwnd_ok || *att >= 40 {
                if hwnd_ok {
                    r.native_backdrop_active = backdrop_ok;
                    sync_ui_from_state(&u, &r);
                    // Segundo refresco tras el primer intercambio del compositor DWM
                    let rt2 = rt.clone();
                    let w2 = w.clone();
                    Timer::single_shot(Duration::from_millis(140), move || {
                        if let Some(u2) = w2.upgrade() {
                            let mut r2 = rt2.borrow_mut();
                            let (ok2, b2) = win_platform::apply_window_material(
                                u2.window(),
                                r2.state.settings.window_material,
                                r2.state.settings.theme == ThemeMode::Dark,
                            );
                            if ok2 {
                                r2.native_backdrop_active = b2;
                                sync_ui_from_state(&u2, &r2);
                            }
                        }
                    });
                }
                dwm_timer_ref.stop();
            }
        });
    }

    // Disparar una oleada real inicial al abrir para mostrar latencias reales de inmediato
    {
        let mut r = rt.borrow_mut();
        if r.state.settings.monitoring_active && !r.state.settings.simulation_mode {
            start_real_poll_wave(&mut r, None, false);
            start_real_ssh_poll_wave(&mut r, None);
        }
    }

    // Bucle nativo de Slint: permanece vivo mientras el icono de la bandeja esté activo
    slint::run_event_loop_until_quit()?;
    Ok(())
}

fn resolve_form_ssh_target(
    u: &AppWindow,
    r: &AppRuntime,
) -> Result<(DeviceType, String, u16, SshCredentials), String> {
    let host = u.get_form_host().trim().to_string();
    if host.is_empty() {
        return Err("Escribe la dirección IP o dominio primero.".to_string());
    }
    let dt = parse_device_type(u.get_form_type_id().as_str());
    let proto = parse_protocol(u.get_form_protocol_id().as_str());
    let port_raw = u.get_form_port().trim().parse::<u16>().unwrap_or(0);
    let port = ssh_port_for(proto, port_raw);
    let legacy_algos = u.get_form_ssh_legacy_algos();
    let cmode = u.get_form_cred_mode().to_string();
    let (username, password) = match cmode.as_str() {
        "shared" => {
            let pid = u.get_form_cred_profile_id().to_string();
            let prof = r
                .state
                .credential_profiles
                .iter()
                .find(|p| p.id == pid)
                .ok_or_else(|| "Selecciona un perfil de acceso.".to_string())?;
            let pwd = r
                .secrets
                .get_profile_secret(&pid)
                .or_else(|| {
                    if prof.save_in_windows {
                        win_platform::load_credential_windows(&win_platform::profile_cred_target(
                            &pid,
                        ))
                    } else {
                        None
                    }
                })
                .ok_or_else(|| "Falta la contraseña del perfil seleccionado.".to_string())?;
            (prof.username.clone(), pwd)
        }
        "custom" => {
            let user = u.get_form_username().trim().to_string();
            if user.is_empty() {
                return Err("Escribe el usuario SSH.".to_string());
            }
            let typed = u.get_form_password().to_string();
            let pwd = if !typed.is_empty() {
                Zeroizing::new(typed)
            } else if let Some(edit_id) = r.editing_device_id.as_deref() {
                let save_win = r
                    .state
                    .devices
                    .iter()
                    .find(|d| d.id == edit_id)
                    .map(|d| d.save_in_windows)
                    .unwrap_or(false);
                r.secrets
                    .get_device_secret(edit_id)
                    .or_else(|| {
                        if save_win {
                            win_platform::load_credential_windows(
                                &win_platform::device_cred_target(edit_id),
                            )
                        } else {
                            None
                        }
                    })
                    .ok_or_else(|| "Escribe la contraseña SSH.".to_string())?
            } else {
                return Err("Escribe la contraseña SSH.".to_string());
            };
            (user, pwd)
        }
        _ => return Err("Elige un perfil o credenciales propias.".to_string()),
    };
    Ok((
        dt,
        host,
        port,
        SshCredentials {
            username,
            password,
            legacy_algos,
        },
    ))
}

fn start_real_ssh_poll_wave(rt: &mut AppRuntime, only_device_id: Option<&str>) -> usize {
    let Some(worker) = rt.ssh_worker.as_ref() else {
        return 0;
    };
    let now = backend::now_ms();
    if only_device_id.is_none() {
        rt.last_ssh_poll_ms = now;
    }
    let mut dispatched = 0usize;
    let mut missing_ids = Vec::new();
    let mut tasks = Vec::new();
    for d in &rt.state.devices {
        if d.paused {
            continue;
        }
        if let Some(target_id) = only_device_id {
            if d.id != target_id {
                continue;
            }
        }
        if !matches!(d.device_type, DeviceType::Mikrotik | DeviceType::Ubnt) {
            continue;
        }
        if rt.host_key_mismatches.contains_key(&d.id) {
            continue;
        }
        // Deduplicación: no encolar un nuevo sondeo SSH si el equipo ya tiene uno en vuelo
        if rt.ssh_in_flight.contains(&d.id) {
            continue;
        }
        let remote_on = backend::effective_remote_ping_enabled(d);
        match backend::resolve_ssh_credentials(d, &rt.state.credential_profiles, &rt.secrets) {
            Ok(creds) => {
                let port = ssh_port_for(d.protocol, d.port);
                tasks.push(SshTask::PollDevice {
                    device_id: d.id.clone(),
                    device_type: d.device_type,
                    host: d.host.clone(),
                    port,
                    creds,
                    internet_target: d.internet_target.clone(),
                    outbound_interface: d.outbound_interface.clone(),
                    run_external_ping: remote_on,
                    ts: now,
                });
            }
            Err(_) => {
                if remote_on {
                    missing_ids.push(d.id.clone());
                }
            }
        }
    }
    for mid in missing_ids {
        if let Some(dev) = rt.state.devices.iter_mut().find(|d| d.id == mid) {
            dev.metrics.external_status = ExternalCheckStatus::MissingSecret;
        }
    }
    for t in tasks {
        if let SshTask::PollDevice { ref device_id, .. } = t {
            rt.ssh_in_flight.insert(device_id.clone());
        }
        if let Some(worker) = rt.ssh_worker.as_ref() {
            if worker.submit(t) {
                dispatched += 1;
            }
        }
    }
    dispatched
}

fn start_real_poll_wave(
    rt: &mut AppRuntime,
    filter_ids: Option<&[String]>,
    manual: bool,
) -> usize {
    if rt.poll_rx.is_some() {
        return 0;
    }
    let targets: Vec<ProbeTarget> = rt
        .state
        .devices
        .iter()
        .filter(|d| !d.paused)
        .filter(|d| match filter_ids {
            Some(ids) => ids.iter().any(|id| id == &d.id),
            None => true,
        })
        .map(|d| ProbeTarget {
            device_id: d.id.clone(),
            host: d.host.clone(),
            port: d.port,
            protocol: d.protocol,
            is_domain_target: backend::element_capabilities(d.device_type).is_domain_target,
        })
        .collect();
    let count = targets.len();
    if count == 0 {
        return 0;
    }
    rt.last_poll_ms = backend::now_ms();
    rt.poll_manual_pending = manual;
    rt.poll_rx = Some(net_probe::spawn_probe_batch_with_notify(
        targets,
        rt.bg_notify.clone(),
    ));
    count
}
