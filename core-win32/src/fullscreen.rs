//! Detecta se a janela em foco cobre um monitor inteiro.

use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{
        Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    },
    UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowRect, IsWindowVisible},
};

/// Janelas do próprio shell cobrem a tela sem serem apps em tela cheia.
const SHELL_CLASSES: [&str; 5] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "XamlExplorerHostIslandWindow",
    "ForegroundStaging",
];

pub fn is_fullscreen_active() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid()
            || !IsWindowVisible(hwnd).as_bool()
            || is_cloaked(hwnd)
            || SHELL_CLASSES.contains(&class_name(hwnd).as_str())
        {
            return false;
        }

        let mut window = RECT::default();
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetWindowRect(hwnd, &mut window).is_ok()
            && GetMonitorInfoW(monitor, &mut info).as_bool()
            && covers(window, info.rcMonitor)
    }
}

fn covers(window: RECT, monitor: RECT) -> bool {
    window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

unsafe fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

/// Apps UWP suspensos continuam "visíveis", mas ocultos pelo DWM.
unsafe fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    ok.is_ok() && cloaked != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: RECT = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };

    #[test]
    fn exact_size_is_fullscreen() {
        assert!(covers(MONITOR, MONITOR));
    }

    #[test]
    fn maximized_above_taskbar_is_not_fullscreen() {
        let maximized = RECT {
            left: -8,
            top: -8,
            right: 1928,
            bottom: 1040,
        };
        assert!(!covers(maximized, MONITOR));
    }

    #[test]
    fn works_on_monitor_with_negative_origin() {
        let left = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        assert!(covers(left, left));
        assert!(!covers(MONITOR, left));
    }
}
