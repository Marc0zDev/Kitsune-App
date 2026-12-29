//! Localiza a camada entre o papel de parede e os ícones e prende uma janela nela.

use windows::{
    Win32::{Foundation::*, Graphics::Gdi::MapWindowPoints, UI::WindowsAndMessaging::*},
    core::{BOOL, Result, w},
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
                // Mantém o papel de parede estático abaixo do vídeo.
                SetWindowPos(
                    workerw,
                    Some(hwnd),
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
