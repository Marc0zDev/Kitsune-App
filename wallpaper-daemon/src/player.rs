//! Toca o vídeo em loop numa janela atrás dos ícones: Media Foundation decodifica na GPU
//! e cada quadro vai direto para uma swap chain Direct3D 11.

use crate::layout;
use core_win32::{Config, Fit, find_workerw};
use std::path::Path;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{Common::*, *},
            Gdi::{EnumDisplayMonitors, HDC, HMONITOR},
        },
        Media::MediaFoundation::*,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            LibraryLoader::GetModuleHandleW,
        },
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, BSTR, Interface, PCWSTR, Result, implement, w},
};

/// Eventos do media engine repassados à janela de controle (WPARAM = evento, LPARAM = HRESULT).
pub const WM_MEDIA_EVENT: u32 = WM_APP + 2;

const WALLPAPER_CLASS: PCWSTR = w!("Kitsune.Wallpaper");

pub struct Player {
    window: Window,
    engine: IMFMediaEngine,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swap_chain: IDXGISwapChain1,
    /// Monitores em coordenadas da janela.
    monitors: Vec<RECT>,
    fit: Fit,
    paused: bool,
    has_frame: bool,
}

impl Player {
    pub fn new(control: HWND, video: &Path, config: &Config) -> Result<Self> {
        let mut monitors = monitor_rects();
        let screen = bounding_rect(&monitors).ok_or(ERROR_NOT_FOUND)?;
        for m in &mut monitors {
            m.left -= screen.left;
            m.right -= screen.left;
            m.top -= screen.top;
            m.bottom -= screen.top;
        }

        unsafe {
            let window = Window::create(screen)?;
            let (device, context) = create_device()?;
            let swap_chain = create_swap_chain(&device, window.0, screen)?;
            let engine = create_engine(&device, control)?;

            engine.SetLoop(true)?;
            engine.SetMuted(config.muted)?;
            engine.SetSource(&BSTR::from_wide(&wide(video)))?;
            engine.Play()?;

            find_workerw()?.attach(window.0, screen)?;

            Ok(Self {
                window,
                engine,
                device,
                context,
                swap_chain,
                monitors,
                fit: config.fit,
                paused: false,
                has_frame: false,
            })
        }
    }

    /// `false` se o Explorer reiniciou e levou a janela junto.
    pub fn is_alive(&self) -> bool {
        unsafe { IsWindow(Some(self.window.0)).as_bool() }
    }

    pub fn set_options(&mut self, config: &Config) -> Result<()> {
        self.fit = config.fit;
        unsafe { self.engine.SetMuted(config.muted) }
    }

    pub fn set_paused(&mut self, paused: bool) -> Result<()> {
        if self.paused == paused {
            return Ok(());
        }
        self.paused = paused;
        match (paused, self.has_frame) {
            // Sem nenhum quadro ainda: `render` pausa logo após o primeiro, para não ficar preto.
            (true, false) => Ok(()),
            (true, true) => unsafe { self.engine.Pause() },
            (false, _) => unsafe { self.engine.Play() },
        }
    }

    pub fn needs_render(&self) -> bool {
        !self.paused || !self.has_frame
    }

    /// Mostra o próximo quadro, se já houver um novo.
    pub fn render(&mut self) -> Result<()> {
        unsafe {
            // Chamada crua: o wrapper não distingue S_OK (quadro novo) de S_FALSE (nenhum).
            let mut time = 0i64;
            let tick = (Interface::vtable(&self.engine).OnVideoStreamTick)(
                Interface::as_raw(&self.engine),
                &mut time,
            );
            if tick != S_OK {
                return tick.ok();
            }

            let mut size = (0u32, 0u32);
            self.engine
                .GetNativeVideoSize(Some(&mut size.0), Some(&mut size.1))?;
            if size.0 == 0 || size.1 == 0 {
                return Ok(());
            }

            let target: ID3D11Texture2D = self.swap_chain.GetBuffer(0)?;
            // Barras do "contain" e vãos entre monitores de tamanhos diferentes.
            let mut view = None;
            self.device
                .CreateRenderTargetView(&target, None, Some(&mut view))?;
            if let Some(view) = &view {
                self.context
                    .ClearRenderTargetView(view, &[0.0, 0.0, 0.0, 1.0]);
            }
            for &monitor in &self.monitors {
                let (src, dst) = layout::place(self.fit, size, monitor);
                self.engine
                    .TransferVideoFrame(&target, Some(&src), &dst, None)?;
            }
            self.swap_chain.Present(1, DXGI_PRESENT(0)).ok()?;

            if !self.has_frame {
                self.has_frame = true;
                if self.paused {
                    self.engine.Pause()?;
                }
            }
            Ok(())
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // O engine tem threads próprias; precisa parar antes de a janela sumir.
        let _ = unsafe { self.engine.Shutdown() };
    }
}

struct Window(HWND);

impl Window {
    unsafe fn create(screen: RECT) -> Result<Self> {
        unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            // Nas próximas chamadas a classe já existe, e tudo bem.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance,
                lpszClassName: WALLPAPER_CLASS,
                ..Default::default()
            });
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                WALLPAPER_CLASS,
                None,
                WS_POPUP,
                screen.left,
                screen.top,
                screen.right - screen.left,
                screen.bottom - screen.top,
                None,
                None,
                Some(instance),
                None,
            )
            .map(Self)
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

#[implement(IMFMediaEngineNotify)]
struct Notify {
    /// HWND da janela de controle; guardado como inteiro por cruzar threads.
    control: isize,
}

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, _param1: usize, param2: u32) -> Result<()> {
        let control = HWND(self.control as *mut _);
        unsafe {
            PostMessageW(
                Some(control),
                WM_MEDIA_EVENT,
                WPARAM(event as usize),
                LPARAM(param2 as isize),
            )
        }
    }
}

unsafe fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    let device: ID3D11Device = device.ok_or(E_POINTER)?;
    // O decodificador usa o mesmo device em outras threads.
    let _ = unsafe {
        device
            .cast::<ID3D11Multithread>()?
            .SetMultithreadProtected(true)
    };
    Ok((device, context.ok_or(E_POINTER)?))
}

unsafe fn create_swap_chain(
    device: &ID3D11Device,
    hwnd: HWND,
    screen: RECT,
) -> Result<IDXGISwapChain1> {
    unsafe {
        let factory: IDXGIFactory2 = device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: (screen.right - screen.left) as u32,
            Height: (screen.bottom - screen.top) as u32,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            ..Default::default()
        };
        factory.CreateSwapChainForHwnd(device, hwnd, &desc, None, None)
    }
}

unsafe fn create_engine(device: &ID3D11Device, control: HWND) -> Result<IMFMediaEngine> {
    unsafe {
        let (mut token, mut manager) = (0, None);
        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
        let manager: IMFDXGIDeviceManager = manager.ok_or(E_POINTER)?;
        manager.ResetDevice(device, token)?;

        let notify: IMFMediaEngineNotify = Notify {
            control: control.0 as isize,
        }
        .into();
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 3)?;
        let attributes: IMFAttributes = attributes.ok_or(E_POINTER)?;
        attributes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
        attributes.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manager)?;
        attributes.SetUINT32(
            &MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT,
            DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32,
        )?;

        let factory: IMFMediaEngineClassFactory =
            CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
        factory.CreateInstance(0, &attributes)
    }
}

fn monitor_rects() -> Vec<RECT> {
    unsafe extern "system" fn push(_: HMONITOR, _: HDC, rect: *mut RECT, out: LPARAM) -> BOOL {
        unsafe { (*(out.0 as *mut Vec<RECT>)).push(*rect) };
        true.into()
    }
    let mut rects: Vec<RECT> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(push), LPARAM(&raw mut rects as isize)) };
    rects
}

fn bounding_rect(rects: &[RECT]) -> Option<RECT> {
    rects.iter().copied().reduce(|a, b| RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    })
}

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().collect()
}
