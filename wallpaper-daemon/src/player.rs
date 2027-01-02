//! Toca o vídeo em loop: o Media Foundation decodifica na GPU e cada quadro vai direto
//! para a janela atrás dos ícones.

use crate::{layout, surface::Surface};
use core_win32::{Fit, Placement};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Direct3D11::ID3D11Device, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM},
        Media::MediaFoundation::*,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::WindowsAndMessaging::{PostMessageW, WM_APP},
    },
    core::{BSTR, HSTRING, Interface, Result, implement},
};

/// Eventos do media engine repassados à janela de controle (WPARAM = evento, LPARAM = HRESULT).
pub const WM_MEDIA_EVENT: u32 = WM_APP + 2;

pub struct Player {
    engine: IMFMediaEngine,
    pub surface: Surface,
    fit: Fit,
    paused: bool,
    has_frame: bool,
}

impl Player {
    pub fn new(control: HWND, placement: &Placement, muted: bool) -> Result<Self> {
        let surface = Surface::new(placement.areas.clone())?;
        unsafe {
            let engine = create_engine(&surface.device, control)?;
            engine.SetLoop(true)?;
            engine.SetMuted(muted)?;
            engine.SetSource(&BSTR::from_wide(&HSTRING::from(placement.path.as_path())))?;
            engine.Play()?;
            surface.attach()?;
            Ok(Self {
                engine,
                surface,
                fit: placement.fit,
                paused: false,
                has_frame: false,
            })
        }
    }

    pub fn set_options(&mut self, fit: Fit, muted: bool) -> Result<()> {
        self.fit = fit;
        unsafe { self.engine.SetMuted(muted) }
    }

    /// Se o vídeo parou com erro; o aviso do engine não diz de qual deles veio.
    pub fn has_failed(&self) -> bool {
        unsafe { self.engine.GetError() }.is_ok()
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

            let target = self.surface.begin()?;
            for &area in &self.surface.areas {
                let (src, dst) = layout::place(self.fit, size, area);
                self.engine
                    .TransferVideoFrame(&target, Some(&src), &dst, None)?;
            }
            self.surface.present()?;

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
