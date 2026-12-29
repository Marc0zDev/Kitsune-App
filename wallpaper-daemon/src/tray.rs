//! Ícone da bandeja. Os cliques viram mensagens para a janela de controle.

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
            .with_icon(play_icon()?)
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

/// Quadrado escuro com um triângulo de "play" laranja.
fn play_icon() -> Result<Icon, tray_icon::BadIcon> {
    const SIZE: i32 = 32;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let half_height = (24 - x) * 9 / 14;
            let inside = (10..24).contains(&x) && (y - SIZE / 2).abs() <= half_height;
            rgba.extend(if inside {
                [255, 122, 26, 255]
            } else {
                [24, 24, 27, 255]
            });
        }
    }
    Icon::from_rgba(rgba, SIZE as u32, SIZE as u32)
}
