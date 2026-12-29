//! Skins na área de trabalho: cada uma é uma janela transparente logo acima dos ícones.

mod render;
mod sample;

use crate::log::log;
use core_win32::{Config, config::beside_exe, skin::Skin, skin_library};
use render::{Graphics, Images};
use sample::State;
use std::{
    cell::Cell,
    collections::HashMap,
    fs,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::ID2D1DCRenderTarget, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, Result, w},
};

const SKIN_CLASS: PCWSTR = w!("Kitsune.Skin");
/// Maior lado de uma skin, em pixels; protege contra tamanhos absurdos no `.ini`.
const MAX_SIDE: f32 = 8192.0;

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
        self.save_positions();
        self.windows.clear();
        let Ok(folder) =
            skin_library::ensure_folder().inspect_err(|e| log(&format!("pasta de skins: {e}")))
        else {
            return;
        };
        let positions = load_positions();
        let scale = config.skins_scale.clamp(25, 400) as f32 / 100.0;
        let mut next = work_area_corner();
        for id in &config.skins {
            // O id vem do config.json: não pode apontar para fora da pasta de skins.
            if id.split(['/', '\\']).any(|part| part == "..") || id.contains(':') {
                log(&format!("skin ignorada, caminho inválido: {id}"));
                continue;
            }
            let skin = match Skin::load(&folder.join(id)) {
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
                scale,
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
    }

    /// Redesenha as que estão na hora; devolve quando será a próxima.
    pub fn update(&mut self) -> Option<Instant> {
        let now = Instant::now();
        for window in &mut self.windows {
            if window.next_update <= now {
                window.next_update = now + Duration::from_millis(window.skin.update_ms);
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
        if self.windows.is_empty() {
            return;
        }
        // Parte do que já existe, para lembrar também das skins desligadas.
        let mut positions = load_positions();
        for window in &self.windows {
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(window.hwnd, &mut rect) }.is_ok() {
                positions.insert(window.id.clone(), [rect.left, rect.top]);
            }
        }
        let saved = serde_json::to_string_pretty(&positions)
            .map_err(Into::into)
            .and_then(|json| fs::write(beside_exe(POSITIONS_FILE)?, json));
        if let Err(e) = saved {
            log(&format!("falha ao salvar a posição das skins: {e}"));
        }
    }
}

const POSITIONS_FILE: &str = "skins-positions.json";

fn load_positions() -> HashMap<String, [i32; 2]> {
    beside_exe(POSITIONS_FILE)
        .and_then(fs::read_to_string)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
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

fn work_area_corner() -> POINT {
    let mut area = RECT::default();
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut area).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    POINT {
        x: (area.right - 340).max(area.left),
        y: area.top + 40,
    }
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
    skin: Skin,
    states: Vec<State>,
    images: Images,
    target: ID2D1DCRenderTarget,
    canvas: Option<Canvas>,
    size: SIZE,
    scale: f32,
    next_update: Instant,
}

impl SkinWindow {
    fn new(
        graphics: &Graphics,
        id: String,
        skin: Skin,
        position: POINT,
        scale: f32,
        locked: bool,
    ) -> Result<Self> {
        let hwnd = unsafe { create_window(position, locked)? };
        // A partir daqui o `Drop` cuida da janela, mesmo se algo falhar.
        let target = graphics.create_target().inspect_err(|_| {
            let _ = unsafe { DestroyWindow(hwnd) };
        })?;
        let mut window = Self {
            states: skin.measures.iter().map(|_| State::default()).collect(),
            id,
            hwnd,
            skin,
            images: Images::new(),
            target,
            canvas: None,
            size: SIZE::default(),
            scale,
            // Uso de CPU e rede precisam de duas leituras: a segunda vem logo.
            next_update: Instant::now() + Duration::from_millis(250),
        };
        window.draw(graphics)?;
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        Ok(window)
    }

    fn draw(&mut self, graphics: &Graphics) -> Result<()> {
        let values = sample::sample(&self.skin.measures, &mut self.states);
        let (placed, (w, h)) = render::arrange(graphics, &self.skin, &values, &mut self.images)?;
        let side = |n: f32| (n * self.scale).ceil().clamp(1.0, MAX_SIDE) as i32;
        self.size = SIZE {
            cx: side(w),
            cy: side(h),
        };

        if self.canvas.as_ref().is_none_or(|c| c.size != self.size) {
            self.canvas = Some(Canvas::new(self.size)?);
        }
        let Some(canvas) = &self.canvas else {
            return Ok(());
        };
        unsafe {
            let bounds = RECT {
                left: 0,
                top: 0,
                right: self.size.cx,
                bottom: self.size.cy,
            };
            self.target.BindDC(canvas.dc, &bounds)?;
            render::draw(
                graphics,
                &self.target,
                &self.skin,
                &placed,
                &values,
                &mut self.images,
                self.scale,
            )?;
            UpdateLayeredWindow(
                self.hwnd,
                None,
                None,
                Some(&self.size),
                Some(canvas.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    SourceConstantAlpha: 255,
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

/// Bitmap com transparência onde a skin é desenhada.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    original: HGDIOBJ,
    size: SIZE,
}

impl Canvas {
    fn new(size: SIZE) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.cx,
                biHeight: -size.cy,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let original = SelectObject(dc, bitmap.into());
            Ok(Self {
                dc,
                bitmap,
                original,
                size,
            })
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.original);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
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
