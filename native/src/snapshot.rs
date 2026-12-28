use std::fs;
use std::path::Path;
use std::rc::Rc;

use image::{save_buffer, ColorType};
use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType,
};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, PhysicalSize};

use crate::backend;
use crate::models::{EventSeverity, NavSection, ThemeMode};
use crate::{sync_ui_from_state, AppRuntime, AppWindow};

const SNAP_W: usize = 1280;
const SNAP_H: usize = 800;

struct SoftwarePlatform {
    window: Rc<MinimalSoftwareWindow>,
}

impl Platform for SoftwarePlatform {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
}

fn save_snapshot(
    window: &MinimalSoftwareWindow,
    buffer: &mut Vec<PremultipliedRgbaColor>,
    rgba_bytes: &mut Vec<u8>,
    bg_rgb: (u8, u8, u8),
    path: &Path,
) -> Result<(), String> {
    window.request_redraw();
    window.draw_if_needed(|renderer| {
        renderer.render(buffer, SNAP_W);
    });

    rgba_bytes.clear();
    rgba_bytes.reserve(SNAP_W * SNAP_H * 4);
    for px in buffer.iter() {
        let a = px.alpha as f32 / 255.0;
        let inv = 1.0 - a;
        let r = (px.red as f32 + bg_rgb.0 as f32 * inv).clamp(0.0, 255.0) as u8;
        let g = (px.green as f32 + bg_rgb.1 as f32 * inv).clamp(0.0, 255.0) as u8;
        let b = (px.blue as f32 + bg_rgb.2 as f32 * inv).clamp(0.0, 255.0) as u8;
        rgba_bytes.push(r);
        rgba_bytes.push(g);
        rgba_bytes.push(b);
        rgba_bytes.push(255);
    }

    save_buffer(
        path,
        rgba_bytes,
        SNAP_W as u32,
        SNAP_H as u32,
        ColorType::Rgba8,
    )
    .map_err(|e| format!("Error al guardar {:?}: {}", path, e))
}

/// Genera 14 capturas PNG (5 vistas base + modal añadir equipo + inspector/toast) en oscuro y claro.
pub fn run_snapshots(output_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(output_dir)
        .map_err(|e| format!("No se pudo crear carpeta de capturas {:?}: {}", output_dir, e))?;

    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    window.set_size(PhysicalSize::new(SNAP_W as u32, SNAP_H as u32));

    slint::platform::set_platform(Box::new(SoftwarePlatform {
        window: window.clone(),
    }))
    .map_err(|e| format!("No se pudo inicializar plataforma de capturas: {}", e))?;

    let ui = AppWindow::new().map_err(|e| format!("Error al crear AppWindow: {}", e))?;
    ui.window().set_size(PhysicalSize::new(SNAP_W as u32, SNAP_H as u32));
    ui.show().map_err(|e| format!("Error al mostrar ventana virtual: {}", e))?;

    let mut rt = AppRuntime::new(backend::create_initial_state());
    rt.state.settings.simulation_mode = true;
    rt.native_backdrop_active = false;
    rt.system_accent_rgb = None;

    // Abrir una sesión SSH simulada realista en Terminal
    if let Some(mk) = rt.state.devices.iter().find(|d| d.id == "dev-mk-core").cloned() {
        rt.terminal_device_id = Some(mk.id.clone());
        let mut lines = backend::execute_terminal_command(&mk, "/system resource print");
        rt.terminal_lines.append(&mut lines);
        let mut ping_lines = backend::execute_terminal_command(&mk, "/ping 1.1.1.1 count=4");
        rt.terminal_lines.append(&mut ping_lines);
    }

    let mut buffer = vec![PremultipliedRgbaColor::default(); SNAP_W * SNAP_H];
    let mut rgba_bytes = Vec::with_capacity(SNAP_W * SNAP_H * 4);

    let views: [(NavSection, &str); 5] = [
        (NavSection::Dashboard, "01_dashboard"),
        (NavSection::Topology, "02_topologia"),
        (NavSection::Terminal, "03_terminal"),
        (NavSection::Events, "04_eventos"),
        (NavSection::Settings, "05_ajustes"),
    ];

    for (nav, prefix) in views {
        rt.active_nav = nav;
        for (theme, suffix, bg_rgb) in [
            (ThemeMode::Dark, "oscuro", (18, 22, 29)),
            (ThemeMode::Light, "claro", (241, 244, 248)),
        ] {
            rt.state.settings.theme = theme;
            sync_ui_from_state(&ui, &rt);
            let filename = format!("{}_{}.png", prefix, suffix);
            let target = output_dir.join(&filename);
            save_snapshot(&window, &mut buffer, &mut rgba_bytes, bg_rgb, &target)?;
            println!("Captura generada: {}", target.display());
        }
    }

    // Captura extra: Modal Añadir elemento a la red completo (oscuro y claro)
    rt.active_nav = NavSection::Dashboard;
    ui.set_device_modal_edit(false);
    ui.set_form_name("MikroTik Torre Norte".into());
    ui.set_form_host("10.10.20.2".into());
    ui.set_form_type_id("mikrotik".into());
    ui.set_form_type_label("MikroTik".into());
    ui.set_form_group_label("Enlaces UBNT".into());
    ui.set_form_parent_label("MikroTik Core CCR".into());
    ui.set_form_protocol_id("ssh".into());
    ui.set_form_protocol_label("SSH".into());
    ui.set_form_port("22".into());
    ui.set_form_model("RB5009UG+S+IN".into());
    ui.set_form_cred_mode("shared".into());
    ui.set_form_cred_profile_label("RouterOS Monitoreo (@lagping_ro)".into());
    ui.set_form_remote_supported(true);
    ui.set_form_interface_supported(true);
    ui.set_form_creds_supported(true);
    ui.set_form_is_wan(false);
    ui.set_form_is_domain(false);
    ui.set_form_supports_wan(true);
    ui.set_form_outbound_interface("WAN1".into());
    ui.set_form_outbound_interface_label("WAN1".into());
    ui.set_form_wan_interface_label("".into());
    ui.set_form_wan_target("1.1.1.1".into());
    ui.set_form_warn_local("25".into());
    ui.set_form_warn_wan("90".into());
    ui.set_device_modal_open(true);
    for (theme, suffix, bg_rgb) in [
        (ThemeMode::Dark, "oscuro", (18, 22, 29)),
        (ThemeMode::Light, "claro", (241, 244, 248)),
    ] {
        rt.state.settings.theme = theme;
        sync_ui_from_state(&ui, &rt);
        let target = output_dir.join(format!("06_modal_equipo_{}.png", suffix));
        save_snapshot(&window, &mut buffer, &mut rgba_bytes, bg_rgb, &target)?;
        println!("Captura generada: {}", target.display());
    }
    ui.set_device_modal_open(false);

    // Captura extra: Inspector detallado + notificación Toast estilizada (oscuro y claro)
    rt.active_nav = NavSection::Dashboard;
    rt.selected_device_id = Some("dev-ubnt-sur".into());
    rt.push_toast(
        EventSeverity::Warning,
        "Latencia elevada · UBNT Enlace Almacén Sur".into(),
        "Hacia 8.8.8.8 superó 95 ms (se cierra en 4 s).".into(),
    );
    for (theme, suffix, bg_rgb) in [
        (ThemeMode::Dark, "oscuro", (18, 22, 29)),
        (ThemeMode::Light, "claro", (241, 244, 248)),
    ] {
        rt.state.settings.theme = theme;
        sync_ui_from_state(&ui, &rt);
        let target = output_dir.join(format!("07_inspector_toast_{}.png", suffix));
        save_snapshot(&window, &mut buffer, &mut rgba_bytes, bg_rgb, &target)?;
        println!("Captura generada: {}", target.display());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_smoke_renders_png() {
        let dir = std::env::temp_dir().join(format!("lagping_snap_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        run_snapshots(&dir).expect("run_snapshots debe generar todas las capturas PNG");
        let entries: Vec<_> = fs::read_dir(&dir)
            .expect("debe existir la carpeta de capturas")
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("png"))
            .collect();
        assert_eq!(entries.len(), 14, "Se esperaban 14 capturas PNG");
        for ent in &entries {
            let meta = ent.metadata().unwrap();
            assert!(meta.len() > 1000, "PNG vacío: {:?}", ent.path());
        }
        let _ = fs::remove_dir_all(&dir);
    }
}

