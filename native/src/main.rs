#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod backend;
mod models;
mod snapshot;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use slint::{Color, ModelRc, SharedString, Timer, TimerMode, VecModel};

use models::{
    AccentPresetId, AppState, CardColumnsOption, CardSizeOption, CredentialMode,
    DashboardViewMode, DeviceFilter, DeviceFormInput, DeviceStatus, DeviceType, EventSeverity,
    FaultMode, NavSection, ProtocolType, SidebarMode, TerminalLine, TerminalLineKind,
    TextSizeOption, ThemeMode, ToastMessage, WindowMaterial,
};

slint::include_modules!();

pub struct AppRuntime {
    pub state: AppState,
    pub secrets: backend::SessionSecrets,
    pub rng: backend::Rng,
    pub active_nav: NavSection,
    pub filter: DeviceFilter,
    pub event_severity_filter: String,
    pub selected_device_id: Option<String>,
    pub terminal_device_id: Option<String>,
    pub terminal_lines: Vec<TerminalLine>,
    pub editing_device_id: Option<String>,
    pub toasts: Vec<ToastMessage>,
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
            text: "Consola SSH simulada lista · Escribe \"help\" o pulsa un comando rápido.".to_string(),
            ts: backend::now_ms(),
        }];

        Self {
            state,
            secrets: backend::SessionSecrets::default(),
            rng: backend::Rng::new(backend::now_ms() as u64 ^ 0xA5A5_5A5A),
            active_nav: NavSection::Dashboard,
            filter: DeviceFilter::default(),
            event_severity_filter: "all".to_string(),
            selected_device_id: None,
            terminal_device_id: initial_term_id,
            terminal_lines: init_lines,
            editing_device_id: None,
            toasts: Vec::new(),
        }
    }

    pub fn push_toast(&mut self, severity: EventSeverity, title: String, detail: String) {
        self.toasts.push(ToastMessage {
            id: format!("t-{}", backend::now_ms()),
            severity,
            title,
            detail,
        });
        if self.toasts.len() > 3 {
            let overflow = self.toasts.len() - 3;
            self.toasts.drain(0..overflow);
        }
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
        NavSection::Terminal => ("terminal", "Terminal SSH"),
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

pub fn sync_ui_from_state(ui: &AppWindow, rt: &AppRuntime) {
    let settings = &rt.state.settings;
    let theme = ui.global::<Theme>();
    theme.set_dark(settings.theme == ThemeMode::Dark);
    theme.set_high_contrast(settings.high_contrast);
    theme.set_text_scale(backend::text_scale_factor(settings.text_size));
    theme.set_surface_tint_pct(settings.surface_tint_pct);
    theme.set_overlay_opacity_pct(settings.overlay_opacity_pct);
    theme.set_material_label(SharedString::from(backend::window_material_label(
        settings.window_material,
    )));

    let accent = backend::resolve_accent(settings.accent_preset, settings.theme);
    theme.set_accent(parse_hex_color(accent.hex));
    theme.set_accent_soft(parse_hex_color(accent.soft_hex));
    theme.set_accent_contrast(parse_hex_color(accent.contrast_hex));

    let (nk, nt) = nav_key(rt.active_nav);
    ui.set_active_nav(SharedString::from(nk));
    ui.set_nav_title(SharedString::from(nt));
    ui.set_sidebar_mode(SharedString::from(sidebar_key(settings.sidebar_mode)));
    ui.set_monitoring_active(settings.monitoring_active);
    ui.set_poll_interval_sec(settings.poll_interval_sec as i32);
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
    ui.set_effective_columns(backend::effective_card_columns(settings.card_columns, 1012.0) as i32);
    ui.set_card_size(SharedString::from(size_key(settings.card_size)));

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

    // Equipos filtrados
    let filtered = backend::filter_devices(&rt.state.devices, &rt.state.groups, &rt.filter);
    let device_items: Vec<DeviceCardItem> = filtered
        .into_iter()
        .map(|d| {
            let group_name = rt
                .state
                .groups
                .iter()
                .find(|g| g.id == d.group_id)
                .map(|g| g.name.as_str())
                .unwrap_or("Sin grupo");
            let max_ms = backend::history_max_ms(&d.history);
            DeviceCardItem {
                id: SharedString::from(d.id.as_str()),
                name: SharedString::from(d.name.as_str()),
                host: SharedString::from(d.host.as_str()),
                type_label: SharedString::from(backend::device_type_label(d.device_type)),
                group_name: SharedString::from(group_name),
                status_key: SharedString::from(status_key(d.status)),
                status_label: SharedString::from(backend::status_label(d.status)),
                diagnosis: SharedString::from(
                    backend::get_diagnosis_label(d).unwrap_or_default(),
                ),
                local_ms_text: SharedString::from(backend::format_ms(d.metrics.local_ms)),
                wan_ms_text: SharedString::from(backend::format_ms(d.metrics.internet_ms)),
                supports_wan: d.supports_internet_ping,
                loss_text: SharedString::from(format!("{:.0}%", d.metrics.packet_loss_pct)),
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
                min_avg_max_wan: SharedString::from(format!(
                    "{} / {} / {}",
                    backend::format_ms(d.metrics.min_internet_ms),
                    backend::format_ms(d.metrics.avg_internet_ms),
                    backend::format_ms(d.metrics.max_internet_ms)
                )),
                model_text: SharedString::from(d.model.as_str()),
                notes_text: SharedString::from(d.notes.as_str()),
                paused: d.paused,
                spark_local_path: SharedString::from(backend::build_line_path_commands(
                    &d.history, false, 180.0, 44.0, max_ms,
                )),
                spark_wan_path: SharedString::from(backend::build_line_path_commands(
                    &d.history, true, 180.0, 44.0, max_ms,
                )),
            }
        })
        .collect();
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
            CredProfileItem {
                id: SharedString::from(p.id.as_str()),
                name: SharedString::from(p.name.as_str()),
                username: SharedString::from(p.username.as_str()),
                used_by_text: SharedString::from(format!("{} equipos asignados", count)),
                has_secret: rt.secrets.has_profile_secret(&p.id),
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
        .map(|e| EventItem {
            id: SharedString::from(e.id.as_str()),
            device_id: SharedString::from(e.device_id.as_deref().unwrap_or("")),
            device_name: SharedString::from(e.device_name.as_str()),
            severity_key: SharedString::from(severity_key(e.severity)),
            severity_label: SharedString::from(backend::severity_label(e.severity)),
            title: SharedString::from(e.title.as_str()),
            detail: SharedString::from(e.detail.as_str()),
            time_text: SharedString::from(backend::format_relative_time(e.ts, now)),
            read: e.read,
        })
        .collect();
    ui.set_events(ModelRc::new(VecModel::from(event_items)));

    // Topología
    let topo = backend::compute_topology_layout(&rt.state.devices);
    let topo_nodes: Vec<TopoNodeItem> = topo
        .nodes
        .into_iter()
        .map(|n| TopoNodeItem {
            device_id: SharedString::from(n.device_id),
            name: SharedString::from(n.name),
            host: SharedString::from(n.host),
            type_label: SharedString::from(backend::device_type_label(n.device_type)),
            status_key: SharedString::from(status_key(n.status)),
            local_ms_text: SharedString::from(n.local_ms_label),
            wan_ms_text: SharedString::from(n.internet_ms_label),
            x: n.x,
            y: n.y,
        })
        .collect();
    let topo_edges: Vec<TopoEdgeItem> = topo
        .edges
        .into_iter()
        .map(|e| {
            let mid_y = (e.y1 + e.y2) / 2.0;
            let cmd = format!(
                "M {:.1} {:.1} C {:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
                e.x1, e.y1, e.x1, mid_y, e.x2, mid_y, e.x2, e.y2
            );
            TopoEdgeItem {
                path_commands: SharedString::from(cmd),
                status_key: SharedString::from(status_key(e.status)),
                label: SharedString::from(e.latency_label),
                lx: (e.x1 + e.x2) / 2.0,
                ly: mid_y,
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
                models::CredentialMode::Shared => format!(
                    "Perfil: {} ({})",
                    cred.profile_name.as_deref().unwrap_or("—"),
                    cred.username
                ),
                models::CredentialMode::Custom => format!("Credencial propia ({})", cred.username),
                models::CredentialMode::None => "Sin credenciales asignadas".to_string(),
            };
            ui.set_term_device_name(SharedString::from(dev.name.as_str()));
            ui.set_term_device_host(SharedString::from(dev.host.as_str()));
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

    // Inspector lateral
    if let Some(sel_id) = &rt.selected_device_id {
        if let Some(d) = rt.state.devices.iter().find(|x| &x.id == sel_id) {
            let max_ms = backend::history_max_ms(&d.history);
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
                CredentialMode::Custom => format!("Propia ({})", cred.username),
                CredentialMode::None => "Sin credenciales".to_string(),
            };
            ui.set_inspector(InspectorData {
                visible: true,
                id: SharedString::from(d.id.as_str()),
                name: SharedString::from(d.name.as_str()),
                host: SharedString::from(d.host.as_str()),
                type_label: SharedString::from(backend::device_type_label(d.device_type)),
                group_name: SharedString::from(gname),
                parent_name: SharedString::from(pname),
                protocol_label: SharedString::from(backend::protocol_label(d.protocol)),
                status_key: SharedString::from(status_key(d.status)),
                status_label: SharedString::from(backend::status_label(d.status)),
                diagnosis: SharedString::from(backend::get_diagnosis_label(d).unwrap_or_default()),
                local_ms_text: SharedString::from(backend::format_ms(d.metrics.local_ms)),
                wan_ms_text: SharedString::from(if d.supports_internet_ping {
                    backend::format_ms(d.metrics.internet_ms)
                } else {
                    "—".to_string()
                }),
                jitter_text: SharedString::from(format!("{:.1} ms", d.metrics.jitter_ms)),
                loss_text: SharedString::from(format!("{:.0}%", d.metrics.packet_loss_pct)),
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
                stats_wan: SharedString::from(format!(
                    "{} / {} / {}",
                    backend::format_ms(d.metrics.min_internet_ms),
                    backend::format_ms(d.metrics.avg_internet_ms),
                    backend::format_ms(d.metrics.max_internet_ms)
                )),
                model_text: SharedString::from(d.model.as_str()),
                firmware_text: SharedString::from(d.firmware.as_str()),
                notes_text: SharedString::from(d.notes.as_str()),
                credential_text: SharedString::from(cred_txt),
                fault_mode: SharedString::from(fault_key(d.fault_mode)),
                paused: d.paused,
                chart_local_path: SharedString::from(backend::build_line_path_commands(
                    &d.history, false, 300.0, 96.0, max_ms,
                )),
                chart_wan_path: SharedString::from(if d.supports_internet_ping {
                    backend::build_line_path_commands(&d.history, true, 300.0, 96.0, max_ms)
                } else {
                    String::new()
                }),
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
    ui.set_warn_wan_text(SharedString::from(format!("{:.0}", settings.global_warn_internet_ms)));

    // Toasts
    let toast_items: Vec<ToastItem> = rt
        .toasts
        .iter()
        .map(|t| ToastItem {
            severity_key: SharedString::from(severity_key(t.severity)),
            title: SharedString::from(t.title.as_str()),
            detail: SharedString::from(t.detail.as_str()),
        })
        .collect();
    ui.set_toasts(ModelRc::new(VecModel::from(toast_items)));
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Modo headless para capturas PNG automáticas en GitHub Actions
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--snapshot") {
        let out_dir = args
            .get(pos + 1)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("screenshots"));
        snapshot::run_snapshots(&out_dir)?;
        return Ok(());
    }

    let ui = AppWindow::new()?;
    let rt = Rc::new(RefCell::new(AppRuntime::new(backend::load_state())));
    sync_ui_from_state(&ui, &rt.borrow());

    let weak_ui = ui.as_weak();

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

    // Tema claro / oscuro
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
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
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
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }

    // Acento, material, tinte, opacidad, tamaño texto y alto contraste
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
            backend::save_state(&r.state);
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
            r.state.settings.overlay_opacity_pct = v.clamp(50, 100);
            backend::save_state(&r.state);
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

    // Filtros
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
        ui.on_filter_status_changed(move |s| {
            let mut r = rt.borrow_mut();
            r.filter.status = s.to_string();
            if let Some(u) = w.upgrade() {
                u.set_selected_status_filter(s);
                sync_ui_from_state(&u, &r);
            }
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
        ui.on_poll_now(move |target| {
            let mut r = rt.borrow_mut();
            let target_opt = if target.is_empty() {
                None
            } else {
                Some(target.as_str())
            };
            let mut rng = backend::Rng::new(backend::now_ms() as u64 ^ 0xBEEF);
            let evs = backend::run_poll_cycle(&mut r.state, target_opt, &mut rng);
            if let Some(first) = evs.first() {
                r.push_toast(
                    first.severity,
                    format!("{}: {}", first.device_name, first.title),
                    first.detail.clone(),
                );
            } else {
                r.push_toast(
                    EventSeverity::Info,
                    "Sondeo completado".to_string(),
                    "Métricas duales actualizadas.".to_string(),
                );
            }
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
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
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_test_alert(move || {
            let mut r = rt.borrow_mut();
            let op = r.state.settings.overlay_opacity_pct;
            r.push_toast(
                EventSeverity::Warning,
                "Alerta de prueba · MikroTik Core CCR".into(),
                format!("Opacidad flotante actual: {}%", op),
            );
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
        ui.on_toggle_device_pause(move |id| {
            let mut r = rt.borrow_mut();
            backend::toggle_device_paused(&mut r.state, id.as_str());
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_set_fault_mode(move |id, mode| {
            let mut r = rt.borrow_mut();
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
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_delete_device_confirmed(move |id| {
            let mut r = rt.borrow_mut();
            let mut secrets = std::mem::take(&mut r.secrets);
            backend::delete_device(&mut r.state, &mut secrets, id.as_str());
            r.secrets = secrets;
            if r.selected_device_id.as_deref() == Some(id.as_str()) {
                r.selected_device_id = None;
            }
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }

    // Modal crear / editar equipo
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_open_create_device(move || {
            rt.borrow_mut().editing_device_id = None;
            if let Some(u) = w.upgrade() {
                u.set_device_modal_edit(false);
                u.set_form_name("".into());
                u.set_form_host("".into());
                u.set_form_model("".into());
                u.set_form_error("".into());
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
                if let Some(u) = w.upgrade() {
                    u.set_device_modal_edit(true);
                    u.set_form_name(d.name.into());
                    u.set_form_host(d.host.into());
                    u.set_form_model(d.model.into());
                    u.set_form_error("".into());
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
            }
            rt.borrow_mut().editing_device_id = None;
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_submit_device_form(move || {
            let Some(u) = w.upgrade() else { return };
            let mut r = rt.borrow_mut();
            let default_group = r
                .state
                .groups
                .first()
                .map(|g| g.id.clone())
                .unwrap_or_else(|| "grp-core".into());
            let input = DeviceFormInput {
                name: u.get_form_name().to_string(),
                host: u.get_form_host().to_string(),
                device_type: DeviceType::Mikrotik,
                group_id: default_group,
                parent_id: r.state.devices.first().map(|d| d.id.clone()),
                protocol: ProtocolType::Ssh,
                port: 22,
                username: "lagping_ro".to_string(),
                credential_mode: CredentialMode::None,
                credential_profile_id: None,
                session_password: None,
                internet_target: r.state.settings.default_internet_target.clone(),
                supports_internet_ping: true,
                warn_local_ms: r.state.settings.global_warn_local_ms,
                warn_internet_ms: r.state.settings.global_warn_internet_ms,
                model: u.get_form_model().to_string(),
                notes: String::new(),
            };
            let mut secrets = std::mem::take(&mut r.secrets);
            let mut rng = backend::Rng::new(backend::now_ms() as u64);
            let res = if let Some(edit_id) = r.editing_device_id.clone() {
                backend::update_device(&mut r.state, &mut secrets, &edit_id, input)
                    .map(|_| edit_id)
            } else {
                backend::add_device(&mut r.state, &mut secrets, input, &mut rng)
            };
            r.secrets = secrets;
            match res {
                Ok(dev_id) => {
                    r.selected_device_id = Some(dev_id);
                    r.editing_device_id = None;
                    u.set_device_modal_open(false);
                    backend::save_state(&r.state);
                    sync_ui_from_state(&u, &r);
                }
                Err(err) => {
                    u.set_form_error(SharedString::from(err));
                }
            }
        });
    }

    // Grupos
    {
        let w = weak_ui.clone();
        ui.on_open_groups_modal(move || {
            if let Some(u) = w.upgrade() {
                u.set_groups_modal_open(true);
            }
        });
    }
    {
        let w = weak_ui.clone();
        ui.on_close_groups_modal(move || {
            if let Some(u) = w.upgrade() {
                u.set_groups_modal_open(false);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_add_group(move |name| {
            let mut r = rt.borrow_mut();
            if backend::add_group(&mut r.state, name.as_str()).is_ok() {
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
        ui.on_delete_group(move |gid| {
            let mut r = rt.borrow_mut();
            if backend::delete_group(&mut r.state, gid.as_str()).is_ok() {
                backend::save_state(&r.state);
                if let Some(u) = w.upgrade() {
                    sync_ui_from_state(&u, &r);
                }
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
        ui.on_select_next_terminal_device(move || {
            let mut r = rt.borrow_mut();
            if !r.state.devices.is_empty() {
                let idx = r
                    .terminal_device_id
                    .as_ref()
                    .and_then(|id| r.state.devices.iter().position(|d| &d.id == id))
                    .unwrap_or(0);
                let next = (idx + 1) % r.state.devices.len();
                r.terminal_device_id = Some(r.state.devices[next].id.clone());
                if let Some(u) = w.upgrade() {
                    sync_ui_from_state(&u, &r);
                }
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
                        id: format!("cmd-{}", backend::now_ms()),
                        kind: TerminalLineKind::Command,
                        text: format!("{} {}", prompt, trimmed),
                        ts: backend::now_ms(),
                    });
                    let mut out = backend::execute_terminal_command(&dev, &trimmed);
                    r.terminal_lines.append(&mut out);
                }
            }
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }

    // Eventos y ajustes extra
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_mark_events_read(move || {
            let mut r = rt.borrow_mut();
            backend::mark_all_events_read(&mut r.state);
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        ui.on_clear_all_events(move || {
            let mut r = rt.borrow_mut();
            backend::clear_events(&mut r.state);
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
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
        ui.on_reset_demo_data(move || {
            let mut r = rt.borrow_mut();
            r.state = backend::create_initial_state();
            r.selected_device_id = None;
            r.push_toast(
                EventSeverity::Info,
                "Datos demo restablecidos".into(),
                String::new(),
            );
            backend::save_state(&r.state);
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }

    // Temporizador único de sondeo automático
    let timer = Timer::default();
    {
        let rt = rt.clone();
        let w = weak_ui.clone();
        timer.start(TimerMode::Repeated, Duration::from_secs(5), move || {
            let mut r = rt.borrow_mut();
            if !r.state.settings.monitoring_active {
                return;
            }
            let mut rng = backend::Rng::new(backend::now_ms() as u64 ^ 0x1337);
            let evs = backend::run_poll_cycle(&mut r.state, None, &mut rng);
            if let Some(first) = evs.first() {
                if first.severity == EventSeverity::Critical
                    || first.severity == EventSeverity::Recovery
                {
                    r.push_toast(
                        first.severity,
                        format!("{}: {}", first.device_name, first.title),
                        first.detail.clone(),
                    );
                }
            }
            if let Some(u) = w.upgrade() {
                sync_ui_from_state(&u, &r);
            }
        });
    }

    ui.run()?;
    Ok(())
}
