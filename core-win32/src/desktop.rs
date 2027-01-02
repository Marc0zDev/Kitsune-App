//! Localiza a camada entre o papel de parede e os ícones e prende uma janela nela.

use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, PCWSTR, Result, w},
};

/// Mensagem não documentada que faz o Progman criar o WorkerW do papel de parede.
const WM_SPAWN_WORKERW: u32 = 0x052C;

#[derive(Clone, Copy, Debug)]
pub enum DesktopLayer {
    /// Até o Windows 11 23H2: WorkerW de nível superior, atrás dos ícones.
    Classic { workerw: HWND },
    /// Windows 11 24H2+: ícones e WorkerW são filhos do próprio Progman.
    Raised {
        progman: HWND,
        icons: HWND,
        workerw: Option<HWND>,
    },
}

pub fn find_workerw() -> Result<DesktopLayer> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), None)?;
        SendMessageTimeoutW(
            progman,
            WM_SPAWN_WORKERW,
            WPARAM(0xD),
            LPARAM(1),
            SMTO_NORMAL,
            1000,
            None,
        );

        let ex_style = GetWindowLongPtrW(progman, GWL_EXSTYLE) as u32;
        if ex_style & WS_EX_NOREDIRECTIONBITMAP.0 != 0 {
            return Ok(DesktopLayer::Raised {
                progman,
                icons: FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), None)?,
                workerw: FindWindowExW(Some(progman), None, w!("WorkerW"), None).ok(),
            });
        }

        // O WorkerW certo vem logo depois da janela que contém os ícones.
        let mut found = HWND::default();
        let _ = EnumWindows(Some(find_classic), LPARAM(&raw mut found as isize));
        if found.is_invalid() {
            return Err(ERROR_NOT_FOUND.into());
        }
        Ok(DesktopLayer::Classic { workerw: found })
    }
}

unsafe extern "system" fn find_classic(top: HWND, out: LPARAM) -> BOOL {
    unsafe {
        if FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), None).is_ok()
            && let Ok(workerw) = FindWindowExW(None, Some(top), w!("WorkerW"), None)
        {
            *(out.0 as *mut HWND) = workerw;
            return false.into();
        }
        true.into()
    }
}

impl DesktopLayer {
    /// Prende `hwnd` atrás dos ícones, ocupando `screen` (coordenadas da tela virtual).
    pub fn attach(&self, hwnd: HWND, screen: RECT) -> Result<()> {
        unsafe {
            let (parent, insert_after) = match *self {
                Self::Classic { workerw } => (workerw, HWND_TOP),
                Self::Raised { progman, icons, .. } => (progman, icons),
            };

            let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            let style = (style & !WS_POPUP.0) | WS_CHILD.0;
            SetWindowLongPtrW(hwnd, GWL_STYLE, style as isize);

            if matches!(self, Self::Raised { .. }) {
                // O Progman não tem superfície própria aqui; a filha precisa ser layered.
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) | WS_EX_LAYERED.0 as isize;
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
                SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            }

            SetParent(hwnd, Some(parent))?;

            let mut origin = [POINT {
                x: screen.left,
                y: screen.top,
            }];
            MapWindowPoints(None, Some(parent), &mut origin);
            SetWindowPos(
                hwnd,
                Some(insert_after),
                origin[0].x,
                origin[0].y,
                screen.right - screen.left,
                screen.bottom - screen.top,
                SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
            )?;

            if let Self::Raised {
                workerw: Some(workerw),
                ..
            } = *self
            {
                // Mantém o papel de parede estático abaixo de todos os wallpapers do Kitsune.
                SetWindowPos(
                    workerw,
                    Some(HWND_BOTTOM),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                )?;
            }
            Ok(())
        }
    }
}

/// Monitor em coordenadas da tela virtual.
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    /// Continua o mesmo depois de reiniciar o Windows.
    pub id: String,
    pub rect: RECT,
    /// Sem a barra de tarefas.
    pub work: RECT,
    pub primary: bool,
}

/// O principal vem primeiro.
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn push(handle: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        let mut extended = MONITORINFOEXW::default();
        extended.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        unsafe {
            if GetMonitorInfoW(handle, (&raw mut extended).cast()).as_bool() {
                let info = extended.monitorInfo;
                (*(out.0 as *mut Vec<Monitor>)).push(Monitor {
                    id: monitor_id(&extended.szDevice),
                    rect: info.rcMonitor,
                    work: info.rcWork,
                    primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
                });
            }
        }
        true.into()
    }
    let mut list: Vec<Monitor> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(push), LPARAM(&raw mut list as isize)) };
    list.sort_by_key(|m| (!m.primary, m.rect.left, m.rect.top));
    list
}

/// Caminho do dispositivo ligado à saída de vídeo, ou o nome da saída se ele faltar.
unsafe fn monitor_id(output: &[u16; 32]) -> String {
    const GET_DEVICE_INTERFACE_NAME: u32 = 1;
    let mut device = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    let found = unsafe {
        EnumDisplayDevicesW(
            PCWSTR(output.as_ptr()),
            0,
            &mut device,
            GET_DEVICE_INTERFACE_NAME,
        )
    };
    let name: &[u16] = if found.as_bool() && device.DeviceID[0] != 0 {
        &device.DeviceID
    } else {
        output
    };
    let length = name.iter().position(|c| *c == 0).unwrap_or(name.len());
    String::from_utf16_lossy(&name[..length])
}

pub fn bounding_rect(rects: &[RECT]) -> Option<RECT> {
    rects.iter().copied().reduce(|a, b| RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    })
}

/// Preferência do Windows por animações na interface.
pub fn animations_enabled() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    on.as_bool()
}

/// Papel de parede do próprio Windows, que aparece quando o Kitsune não tem um.
pub fn windows_wallpaper() -> Option<std::path::PathBuf> {
    let mut path = [0u16; 1024];
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            path.len() as u32,
            Some(path.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .ok()?;
    }
    let length = path.iter().position(|c| *c == 0)?;
    (length > 0).then(|| String::from_utf16_lossy(&path[..length]).into())
}

/// Pinta a barra de título; versões sem suporte ignoram.
pub fn set_caption_color(window: isize, [r, g, b]: [u8; 3]) {
    let color = COLORREF(u32::from_le_bytes([r, g, b, 0]));
    let _ = unsafe {
        DwmSetWindowAttribute(
            HWND(window as _),
            DWMWA_CAPTION_COLOR,
            (&raw const color).cast(),
            size_of::<COLORREF>() as u32,
        )
    };
}
