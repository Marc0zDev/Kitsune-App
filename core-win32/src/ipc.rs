//! Avisos da UI para o daemon, por mensagens de janela.

use windows::{
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::{PCWSTR, Result, w},
};

/// Classe da janela oculta de controle do daemon.
pub const DAEMON_CLASS: PCWSTR = w!("Kitsune.Daemon");

/// Pede ao daemon para reler o `config.json`.
pub const WM_RELOAD: u32 = WM_APP + 1;

/// `false` se o daemon não estiver rodando.
pub fn notify_reload() -> Result<bool> {
    unsafe {
        match FindWindowW(DAEMON_CLASS, None) {
            Ok(daemon) => PostMessageW(Some(daemon), WM_RELOAD, WPARAM(0), LPARAM(0)).map(|_| true),
            Err(_) => Ok(false),
        }
    }
}
