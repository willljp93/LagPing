use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowWindow,
    PollAll,
    ToggleMonitoring,
    OpenEvents,
    TestAlert,
    Quit,
}

/// Parsea un DWORD ABGR de Windows (`HKCU\...\DWM\AccentColor` = 0xAABBGGRR) a RGB.
pub fn parse_dwm_abgr(value: u32) -> (u8, u8, u8) {
    let r = (value & 0xFF) as u8;
    let g = ((value >> 8) & 0xFF) as u8;
    let b = ((value >> 16) & 0xFF) as u8;
    (r, g, b)
}

/// Parsea un DWORD ARGB de Windows (`ColorizationColor` = 0xAARRGGBB) a RGB.
pub fn parse_dwm_argb(value: u32) -> (u8, u8, u8) {
    let r = ((value >> 16) & 0xFF) as u8;
    let g = ((value >> 8) & 0xFF) as u8;
    let b = (value & 0xFF) as u8;
    (r, g, b)
}

/// Abre el diálogo del sistema para guardar una copia de configuración.
pub fn pick_save_json_path(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Exportar copia de configuración")
        .add_filter("Copia de configuración", &["json"])
        .set_file_name(default_name)
        .save_file()
}

/// Abre el diálogo del sistema para seleccionar una copia de configuración.
pub fn pick_open_json_path() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Importar copia de configuración")
        .add_filter("Copia de configuración", &["json"])
        .pick_file()
}

#[cfg(target_os = "windows")]
mod imp {
    use super::{parse_dwm_abgr, parse_dwm_argb, TrayAction};
    use crate::models::WindowMaterial;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::c_void;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HWND};
    use windows_sys::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute};
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    use windows_sys::Win32::UI::Controls::MARGINS;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsWindowVisible, SetWindowPos, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER,
    };

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
    const DWMWA_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;

    const DWMSBT_NONE: i32 = 1;
    const DWMSBT_MAINWINDOW: i32 = 2; // Mica
    const DWMSBT_TRANSIENTWINDOW: i32 = 3; // Acrylic
    const DWMSBT_TABBEDWINDOW: i32 = 4; // Mica Alt (Translúcido intenso)

    fn wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn try_wide_null(s: &str) -> Result<Vec<u16>, String> {
        if s.contains('\0') {
            return Err("El identificador de credencial contiene caracteres nulos no permitidos.".to_string());
        }
        Ok(wide_null(s))
    }

    fn read_dwm_dword(value_name: &str) -> Option<u32> {
        let subkey = wide_null(r"Software\Microsoft\Windows\DWM");
        let name = wide_null(value_name);
        let mut data: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut data as *mut u32).cast::<c_void>(),
                &mut size,
            )
        };
        if status == ERROR_SUCCESS {
            Some(data)
        } else {
            None
        }
    }

    pub fn read_windows_accent_rgb() -> Option<(u8, u8, u8)> {
        if let Some(abgr) = read_dwm_dword("AccentColor") {
            return Some(parse_dwm_abgr(abgr));
        }
        if let Some(argb) = read_dwm_dword("ColorizationColor") {
            return Some(parse_dwm_argb(argb));
        }
        None
    }

    pub fn init_transparent_backend() {
        let _ = slint::BackendSelector::new()
            .with_winit_window_attributes_hook(|attrs| attrs.with_transparent(true))
            .select();
    }

    /// Aplica el material DWM nativo en Windows 11.
    /// Devuelve `(hwnd_aplicado, backdrop_activo)`.
    pub fn apply_window_material(
        window: &slint::Window,
        material: WindowMaterial,
        dark: bool,
    ) -> (bool, bool) {
        let wh = window.window_handle();
        let Ok(raw) = wh.window_handle() else {
            return (false, false);
        };
        let RawWindowHandle::Win32(win32) = raw.as_raw() else {
            return (false, false);
        };
        let hwnd = win32.hwnd.get() as HWND;
        if hwnd.is_null() {
            return (false, false);
        }
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return (false, false);
            }
        }

        let dark_val: i32 = if dark { 1 } else { 0 };
        let backdrop: i32 = match material {
            WindowMaterial::Solid => DWMSBT_NONE,
            WindowMaterial::MicaSoft => DWMSBT_MAINWINDOW,
            WindowMaterial::Acrylic => DWMSBT_TRANSIENTWINDOW,
            WindowMaterial::TranslucentStrong => DWMSBT_TABBEDWINDOW,
        };

        // COLORREF usa 0x00BBGGRR
        let caption_color: u32 = match material {
            WindowMaterial::Solid => {
                if dark {
                    0x001D_1612 // #12161d
                } else {
                    0x00F8_F4F1 // #f1f4f8
                }
            }
            _ => DWMWA_COLOR_DEFAULT,
        };

        let margins = match material {
            WindowMaterial::Solid => MARGINS {
                cxLeftWidth: 0,
                cxRightWidth: 0,
                cyTopHeight: 0,
                cyBottomHeight: 0,
            },
            _ => MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            },
        };

        let (hr_margins, hr_backdrop) = unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark_val as *const i32).cast::<c_void>(),
                std::mem::size_of::<i32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR,
                (&caption_color as *const u32).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );
            let hr_m = DwmExtendFrameIntoClientArea(hwnd, &margins);
            let hr_b = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                (&backdrop as *const i32).cast::<c_void>(),
                std::mem::size_of::<i32>() as u32,
            );

            if material != WindowMaterial::Solid && (hr_m != 0 || hr_b != 0) {
                let reset_margins = MARGINS {
                    cxLeftWidth: 0,
                    cxRightWidth: 0,
                    cyTopHeight: 0,
                    cyBottomHeight: 0,
                };
                let _ = DwmExtendFrameIntoClientArea(hwnd, &reset_margins);
            }

            let _ = SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            (hr_m, hr_b)
        };

        (
            true,
            material != WindowMaterial::Solid && hr_margins == 0 && hr_backdrop == 0,
        )
    }

    fn load_embedded_tray_icon() -> Option<Icon> {
        let bytes = include_bytes!("../assets/lagping_icon.jpg");
        let img = image::load_from_memory(bytes).ok()?;
        let resized = img.resize_exact(32, 32, image::imageops::FilterType::Lanczos3);
        let rgba = resized.to_rgba8();
        Icon::from_rgba(rgba.into_raw(), 32, 32).ok()
    }

    pub struct SystemTrayController {
        tray: TrayIcon,
        item_show: MenuItem,
        item_poll: MenuItem,
        item_toggle: MenuItem,
        item_events: MenuItem,
        item_test: MenuItem,
        item_quit: MenuItem,
    }

    impl SystemTrayController {
        pub fn new(tooltip: &str, monitoring_active: bool, unread_events: usize) -> Option<Self> {
            let icon = load_embedded_tray_icon()?;
            let menu = Menu::new();
            let item_show = MenuItem::new("Abrir LagPing", true, None);
            let item_poll = MenuItem::new("Probar todos ahora", true, None);
            let toggle_label = if monitoring_active {
                "Pausar monitoreo"
            } else {
                "Reanudar monitoreo"
            };
            let item_toggle = MenuItem::new(toggle_label, true, None);
            let events_label = if unread_events > 0 {
                format!("Ver eventos ({})", unread_events)
            } else {
                "Ver eventos".to_string()
            };
            let item_events = MenuItem::new(&events_label, true, None);
            let sep1 = PredefinedMenuItem::separator();
            let item_test = MenuItem::new("Probar notificación", true, None);
            let sep2 = PredefinedMenuItem::separator();
            let item_quit = MenuItem::new("Salir de LagPing", true, None);

            let _ = menu.append(&item_show);
            let _ = menu.append(&item_poll);
            let _ = menu.append(&item_toggle);
            let _ = menu.append(&item_events);
            let _ = menu.append(&sep1);
            let _ = menu.append(&item_test);
            let _ = menu.append(&sep2);
            let _ = menu.append(&item_quit);

            let tray = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip(tooltip)
                .with_icon(icon)
                .with_menu_on_left_click(false)
                .build()
                .ok()?;

            Some(Self {
                tray,
                item_show,
                item_poll,
                item_toggle,
                item_events,
                item_test,
                item_quit,
            })
        }

        pub fn update_state(&self, tooltip: &str, monitoring_active: bool, unread_events: usize) {
            let _ = self.tray.set_tooltip(Some(tooltip));
            self.item_toggle.set_text(if monitoring_active {
                "Pausar monitoreo"
            } else {
                "Reanudar monitoreo"
            });
            self.item_events.set_text(if unread_events > 0 {
                format!("Ver eventos ({})", unread_events)
            } else {
                "Ver eventos".to_string()
            });
        }

        pub fn poll_actions(&self) -> Vec<TrayAction> {
            let mut actions = Vec::new();
            while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                match ev {
                    TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } => actions.push(TrayAction::ShowWindow),
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } => actions.push(TrayAction::ShowWindow),
                    _ => {}
                }
            }
            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                if ev.id == self.item_show.id() {
                    actions.push(TrayAction::ShowWindow);
                } else if ev.id == self.item_poll.id() {
                    actions.push(TrayAction::PollAll);
                } else if ev.id == self.item_toggle.id() {
                    actions.push(TrayAction::ToggleMonitoring);
                } else if ev.id == self.item_events.id() {
                    actions.push(TrayAction::OpenEvents);
                } else if ev.id == self.item_test.id() {
                    actions.push(TrayAction::TestAlert);
                } else if ev.id == self.item_quit.id() {
                    actions.push(TrayAction::Quit);
                }
            }
            actions
        }
    }

    pub fn save_credential_windows(target: &str, username: &str, secret: &str) -> Result<(), String> {
        use windows_sys::Win32::Security::Credentials::{
            CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
        };
        use zeroize::Zeroize;
        let mut target_w = try_wide_null(target)?;
        let mut user_w = try_wide_null(username)?;
        let mut blob = secret.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target_w.as_mut_ptr(),
            Comment: std::ptr::null_mut(),
            LastWritten: unsafe { std::mem::zeroed() },
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: user_w.as_mut_ptr(),
        };
        let ok = unsafe { CredWriteW(&cred, 0) };
        blob.zeroize();
        user_w.zeroize();
        if ok != 0 {
            Ok(())
        } else {
            Err("No se pudo guardar la contraseña en Windows.".to_string())
        }
    }

    pub fn load_credential_windows(target: &str) -> Option<zeroize::Zeroizing<String>> {
        use windows_sys::Win32::Security::Credentials::{
            CredFree, CredReadW, CREDENTIALW, CRED_TYPE_GENERIC,
        };
        use zeroize::Zeroizing;
        let target_w = try_wide_null(target).ok()?;
        let mut cred_ptr: *mut CREDENTIALW = std::ptr::null_mut();
        let ok = unsafe { CredReadW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred_ptr) };
        if ok == 0 || cred_ptr.is_null() {
            return None;
        }
        let secret = unsafe {
            let cred = &*cred_ptr;
            if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
                None
            } else {
                let slice = std::slice::from_raw_parts(
                    cred.CredentialBlob,
                    cred.CredentialBlobSize as usize,
                );
                use zeroize::Zeroize;
                let mut raw_bytes = slice.to_vec();
                let parsed = std::str::from_utf8(&raw_bytes)
                    .ok()
                    .map(|s| Zeroizing::new(s.to_string()));
                raw_bytes.zeroize();
                parsed
            }
        };
        unsafe { CredFree(cred_ptr as *const c_void) };
        secret
    }

    pub fn delete_credential_windows(target: &str) {
        use windows_sys::Win32::Security::Credentials::{CredDeleteW, CRED_TYPE_GENERIC};
        if let Ok(target_w) = try_wide_null(target) {
            unsafe {
                let _ = CredDeleteW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0);
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::TrayAction;
    use crate::models::WindowMaterial;

    pub fn read_windows_accent_rgb() -> Option<(u8, u8, u8)> {
        None
    }

    pub fn init_transparent_backend() {}

    pub fn apply_window_material(
        _window: &slint::Window,
        _material: WindowMaterial,
        _dark: bool,
    ) -> (bool, bool) {
        (true, false)
    }

    pub struct SystemTrayController;

    impl SystemTrayController {
        pub fn new(_tooltip: &str, _monitoring_active: bool, _unread_events: usize) -> Option<Self> {
            None
        }

        pub fn update_state(&self, _tooltip: &str, _monitoring_active: bool, _unread_events: usize) {}

        pub fn poll_actions(&self) -> Vec<TrayAction> {
            Vec::new()
        }
    }

    pub fn save_credential_windows(_target: &str, _username: &str, _secret: &str) -> Result<(), String> {
        Err("El guardado de credenciales solo está disponible en Windows.".to_string())
    }

    pub fn load_credential_windows(_target: &str) -> Option<zeroize::Zeroizing<String>> {
        None
    }

    pub fn delete_credential_windows(_target: &str) {}
}

pub fn profile_cred_target(profile_id: &str) -> String {
    format!("LagPing:profile:{}", profile_id)
}

pub fn device_cred_target(device_id: &str) -> String {
    format!("LagPing:device:{}", device_id)
}

pub use imp::{
    apply_window_material, delete_credential_windows, init_transparent_backend,
    load_credential_windows, read_windows_accent_rgb, save_credential_windows,
    SystemTrayController,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dwm_color_parsers_extract_rgb() {
        // 0xAABBGGRR -> (R, G, B)
        assert_eq!(parse_dwm_abgr(0xFF_33_88_CC), (0xCC, 0x88, 0x33));
        // 0xAARRGGBB -> (R, G, B)
        assert_eq!(parse_dwm_argb(0xC4_12_67_D4), (0x12, 0x67, 0xD4));
    }

    #[test]
    fn cred_target_names_are_scoped() {
        assert_eq!(profile_cred_target("cred-mikrotik"), "LagPing:profile:cred-mikrotik");
        assert_eq!(device_cred_target("dev-mk-core"), "LagPing:device:dev-mk-core");
    }
}
