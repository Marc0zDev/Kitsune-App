//! Ícone da bandeja. Os cliques viram mensagens para a janela de controle.

use core_win32::icon;
use std::sync::Arc;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

/// WPARAM = um dos `CMD_*`.
pub const WM_TRAY: u32 = WM_APP + 3;
pub const CMD_CONFIGURE: usize = 1;
pub const CMD_TOGGLE_PAUSE: usize = 2;
pub const CMD_QUIT: usize = 3;

pub struct Tray {
    icon: TrayIcon,
    pause: MenuItem,
}

impl Tray {
    pub fn new(control: HWND) -> Result<Self, Box<dyn std::error::Error>> {
        let pause = MenuItem::with_id(CMD_TOGGLE_PAUSE.to_string(), "Pausar", true, None);
        let menu = Menu::with_items(&[
            &MenuItem::with_id(CMD_CONFIGURE.to_string(), "Configurar…", true, None),
            &pause,
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(CMD_QUIT.to_string(), "Sair", true, None),
        ])?;

        let control = control.0 as isize;
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if let Ok(command) = event.id.as_ref().parse() {
                let control = HWND(control as *mut _);
                let _ = unsafe { PostMessageW(Some(control), WM_TRAY, WPARAM(command), LPARAM(0)) };
            }
        })));

        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon(Icon::from_rgba(
                icon::TRAY.to_vec(),
                icon::TRAY_SIZE,
                icon::TRAY_SIZE,
            )?)
            .with_tooltip("Kitsune")
            .build()?;
        Ok(Self { icon, pause })
    }

    pub fn set_paused(&self, paused: bool) {
        self.pause
            .set_text(if paused { "Retomar" } else { "Pausar" });
    }

    pub fn set_status(&self, status: &str) {
        let _ = self.icon.set_tooltip(Some(format!("Kitsune: {status}")));
    }
}
