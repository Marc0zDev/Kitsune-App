//! Skins na área de trabalho: cada uma é uma janela transparente logo acima dos ícones.

use crate::log::log;
use core_win32::{
    Config,
    config::SkinSettings,
    desktop,
    skin::Skin,
    skin_library::{self, Positions},
};
use skin_render::{Graphics, SkinView};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, Result, w},
};

const SKIN_CLASS: PCWSTR = w!("Kitsune.Skin");

pub struct Skins {
    graphics: Graphics,
    windows: Vec<SkinWindow>,
}

impl Skins {
    pub fn new() -> Result<Self> {
        Ok(Self {
            graphics: Graphics::new()?,
            windows: Vec::new(),
        })
    }

    /// Recria todas as skins ativas a partir dos arquivos.
    pub fn reload(&mut self, config: &Config) {
        self.windows.clear();
        if let Err(e) = skin_library::ensure_folder() {
            return log(&format!("pasta de skins: {e}"));
        }
        if let Err(e) = self.graphics.load_fonts(&skin_library::font_files()) {
            log(&format!("fontes das skins: {e}"));
        }
        let positions = skin_library::load_positions();
        let [x, y] = desktop::monitors()
            .first()
            .map_or([40, 40], skin_library::first_position);
        let mut next = POINT { x, y };
        for id in &config.skins {
            let settings = config.settings_of(id);
            let loaded = skin_library::path_of(id).and_then(|path| Skin::load(&path, &settings));
            let skin = match loaded {
                Ok(skin) => skin,
                Err(e) => {
                    log(&format!("skin {id}: {e}"));
                    continue;
                }
            };
            for warning in &skin.warnings {
                log(&format!("skin {id}: não suportado: {warning}"));
            }
            let saved = positions
                .get(id)
                .map(|&[x, y]| POINT { x, y })
                .filter(|p| on_screen(*p));
            let created = SkinWindow::new(
                &self.graphics,
                id.clone(),
                skin,
                saved.unwrap_or(next),
                &settings,
                config.skins_locked,
            );
            match created {
                Ok(window) => {
                    if saved.is_none() {
                        next.y += window.size.cy + 16;
                    }
                    self.windows.push(window);
                }
                Err(e) => log(&format!("skin {id}: {e}")),
            }
        }
        self.keep_on_desktop();
        // Para a UI saber onde ficaram as que acabaram de aparecer.
        self.save_positions();
    }

    /// Redesenha as que estão na hora; devolve quando será a próxima.
    pub fn update(&mut self) -> Option<Instant> {
        let now = Instant::now();
        for window in &mut self.windows {
            if window.next_update <= now {
                window.next_update = now + Duration::from_millis(window.view.skin.update_ms);
                window.view.sample();
                if let Err(e) = window.draw(&self.graphics) {
                    log(&format!("skin {}: {e}", window.id));
                }
            }
        }
        self.windows.iter().map(|w| w.next_update).min()
    }

    /// Mantém as skins logo acima da área de trabalho e abaixo de todo o resto, inclusive
    /// quando o Win+D traz a área de trabalho para a frente.
    pub fn keep_on_desktop(&self) {
        let Ok(progman) = (unsafe { FindWindowW(w!("Progman"), None) }) else {
            return;
        };
        for window in &self.windows {
            if !is_right_above(window.hwnd, progman) {
                unsafe {
                    let above = GetWindow(progman, GW_HWNDPREV).unwrap_or(HWND_TOP);
                    let _ = SetWindowPos(
                        window.hwnd,
                        Some(above),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }

    pub fn save_positions(&self) {
        let mut positions = Positions::new();
        for window in &self.windows {
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(window.hwnd, &mut rect) }.is_ok() {
                positions.insert(window.id.clone(), [rect.left, rect.top]);
            }
        }
        if let Err(e) = skin_library::save_positions(&positions) {
            log(&format!("falha ao salvar a posição das skins: {e}"));
        }
    }
}

/// Entre a skin e o Progman só pode haver janelas invisíveis ou outras skins.
fn is_right_above(skin: HWND, progman: HWND) -> bool {
    let mut current = skin;
    while let Ok(next) = unsafe { GetWindow(current, GW_HWNDNEXT) } {
        if next == progman {
            return true;
        }
        let mut class = [0u16; 32];
        let length = unsafe { GetClassNameW(next, &mut class) }.max(0) as usize;
        let is_skin = class[..length] == *unsafe { SKIN_CLASS.as_wide() };
        if !is_skin && unsafe { IsWindowVisible(next) }.as_bool() {
            return false;
        }
        current = next;
    }
    false
}

fn on_screen(p: POINT) -> bool {
    let inside = POINT {
        x: p.x + 20,
        y: p.y + 20,
    };
    !unsafe { MonitorFromPoint(inside, MONITOR_DEFAULTTONULL) }.is_invalid()
}

struct SkinWindow {
    id: String,
    hwnd: HWND,
    view: SkinView,
    size: SIZE,
    scale: f32,
    opacity: u8,
    locked: bool,
    next_update: Instant,
}

impl SkinWindow {
    fn new(
        graphics: &Graphics,
        id: String,
        skin: Skin,
        position: POINT,
        settings: &SkinSettings,
        locked: bool,
    ) -> Result<Self> {
        let view = SkinView::new(graphics, skin)?;
        let mut window = Self {
            id,
            hwnd: unsafe { create_window(position, locked)? },
            view,
            size: SIZE::default(),
            scale: settings.scale.clamp(25, 400) as f32 / 100.0,
            opacity: (settings.opacity.clamp(10, 100) * 255 / 100) as u8,
            locked,
            next_update: Instant::now() + Duration::from_millis(250),
        };
        window.draw(graphics)?;
        let _ = unsafe { ShowWindow(window.hwnd, SW_SHOWNOACTIVATE) };
        Ok(window)
    }

    fn draw(&mut self, graphics: &Graphics) -> Result<()> {
        let canvas = self.view.draw(graphics, self.scale, !self.locked)?;
        self.size = canvas.size();
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                None,
                None,
                Some(&self.size),
                Some(canvas.dc()),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    SourceConstantAlpha: self.opacity,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                    ..Default::default()
                }),
                ULW_ALPHA,
            )
        }
    }
}

impl Drop for SkinWindow {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

unsafe fn create_window(position: POINT, locked: bool) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: SKIN_CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let mut style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if locked {
            style |= WS_EX_TRANSPARENT;
        }
        CreateWindowExW(
            style,
            SKIN_CLASS,
            None,
            WS_POPUP,
            position.x,
            position.y,
            1,
            1,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

thread_local! {
    /// Distância do cursor ao canto da janela que está sendo arrastada.
    static DRAG: Cell<Option<POINT>> = const { Cell::new(None) };
}

/// Arrasta na mão: o modo nativo (HTCAPTION) prende a thread num laço próprio e
/// congelaria o vídeo.
unsafe extern "system" fn wndproc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_LBUTTONDOWN => {
                let (mut cursor, mut rect) = (POINT::default(), RECT::default());
                if GetCursorPos(&mut cursor).is_ok() && GetWindowRect(h, &mut rect).is_ok() {
                    DRAG.set(Some(POINT {
                        x: cursor.x - rect.left,
                        y: cursor.y - rect.top,
                    }));
                    SetCapture(h);
                }
            }
            WM_MOUSEMOVE => {
                let mut cursor = POINT::default();
                if let Some(grab) = DRAG.get()
                    && GetCursorPos(&mut cursor).is_ok()
                {
                    let _ = SetWindowPos(
                        h,
                        None,
                        cursor.x - grab.x,
                        cursor.y - grab.y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
            }
            WM_CAPTURECHANGED => {
                if DRAG.take().is_some() {
                    crate::push_event(crate::Event::SkinMoved);
                }
            }
            _ => return DefWindowProcW(h, msg, w, l),
        }
        LRESULT(0)
    }
}
