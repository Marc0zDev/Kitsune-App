//! Janela atrás dos ícones, cobrindo todos os monitores, com uma swap chain Direct3D 11.

use core_win32::find_workerw;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{Common::*, *},
            Gdi::{EnumDisplayMonitors, HDC, HMONITOR},
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, Interface, PCWSTR, Result, w},
};

const WALLPAPER_CLASS: PCWSTR = w!("Kitsune.Wallpaper");

pub struct Surface {
    window: Window,
    screen: RECT,
    pub device: ID3D11Device,
    context: ID3D11DeviceContext,
    swap_chain: IDXGISwapChain1,
    /// Monitores em coordenadas da janela.
    pub monitors: Vec<RECT>,
}

impl Surface {
    /// A janela só aparece depois de `attach`.
    pub fn new() -> Result<Self> {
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
            Ok(Self {
                window,
                screen,
                device,
                context,
                swap_chain,
                monitors,
            })
        }
    }

    pub fn attach(&self) -> Result<()> {
        find_workerw()?.attach(self.window.0, self.screen)
    }

    /// `false` se o Explorer reiniciou e levou a janela junto.
    pub fn is_alive(&self) -> bool {
        unsafe { IsWindow(Some(self.window.0)).as_bool() }
    }

    /// Próximo quadro, já pintado de preto.
    pub fn begin(&self) -> Result<ID3D11Texture2D> {
        unsafe {
            let target: ID3D11Texture2D = self.swap_chain.GetBuffer(0)?;
            let mut view = None;
            self.device
                .CreateRenderTargetView(&target, None, Some(&mut view))?;
            if let Some(view) = &view {
                self.context
                    .ClearRenderTargetView(view, &[0.0, 0.0, 0.0, 1.0]);
            }
            Ok(target)
        }
    }

    pub fn present(&self) -> Result<()> {
        unsafe { self.swap_chain.Present(1, DXGI_PRESENT(0)).ok() }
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
