//! Estilo da barra de tarefas (principal e dos monitores secundários).
//!
//! `SetWindowCompositionAttribute` não é documentada. Em builds recentes do Windows 11
//! a barra é desenhada em XAML e pode ignorá-la; a opacidade usa a API documentada
//! de janelas layered.

use crate::TaskbarStyle;
use std::ffi::c_void;
use windows::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, PCWSTR, Result, s, w},
};

const WCA_ACCENT_POLICY: u32 = 19;

#[repr(C)]
struct AccentPolicy {
    state: u32,
    flags: u32,
    /// 0xAABBGGRR
    color: u32,
    animation: u32,
}

#[repr(C)]
struct CompositionAttributeData {
    attribute: u32,
    data: *mut c_void,
    size: usize,
}

type SetWindowCompositionAttribute =
    unsafe extern "system" fn(HWND, *mut CompositionAttributeData) -> BOOL;

pub fn set_taskbar_style(style: TaskbarStyle, opacity: u8) -> Result<()> {
    for bar in taskbars() {
        set_accent(bar, style)?;
        set_opacity(bar, opacity)?;
    }
    Ok(())
}

/// Devolve a barra ao estado original do Windows.
pub fn restore_taskbar() -> Result<()> {
    set_taskbar_style(TaskbarStyle::Normal, 255)?;
    for bar in taskbars() {
        // Faz o Explorer reaplicar o próprio fundo.
        unsafe {
            SendMessageTimeoutW(
                bar,
                WM_DWMCOMPOSITIONCHANGED,
                WPARAM(1),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                500,
                None,
            )
        };
    }
    Ok(())
}

fn taskbars() -> Vec<HWND> {
    let mut bars = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut previous = None;
        while let Ok(bar) = unsafe { FindWindowExW(None, previous, class, PCWSTR::null()) } {
            bars.push(bar);
            previous = Some(bar);
        }
    }
    bars
}

fn set_accent(bar: HWND, style: TaskbarStyle) -> Result<()> {
    let (state, color) = match style {
        TaskbarStyle::Normal => (0, 0),
        TaskbarStyle::Transparent => (2, 0),
        TaskbarStyle::Blur => (3, 0),
        // Com alfa zero o acrílico vira transparência total.
        TaskbarStyle::Acrylic => (4, 0x4020_2020),
    };
    let mut accent = AccentPolicy {
        state,
        flags: 2,
        color,
        animation: 0,
    };
    let mut data = CompositionAttributeData {
        attribute: WCA_ACCENT_POLICY,
        data: (&raw mut accent).cast(),
        size: size_of::<AccentPolicy>(),
    };
    unsafe {
        let user32 = GetModuleHandleW(w!("user32.dll"))?;
        let set = GetProcAddress(user32, s!("SetWindowCompositionAttribute"))
            .ok_or_else(windows::core::Error::from_thread)?;
        let set: SetWindowCompositionAttribute = std::mem::transmute(set);
        set(bar, &mut data).ok()
    }
}

fn set_opacity(bar: HWND, opacity: u8) -> Result<()> {
    unsafe {
        let ex = GetWindowLongPtrW(bar, GWL_EXSTYLE);
        let layered = WS_EX_LAYERED.0 as isize;
        if opacity == 255 {
            // Opaca: devolve o estilo original do Explorer.
            if ex & layered != 0 {
                SetLayeredWindowAttributes(bar, COLORREF(0), 255, LWA_ALPHA)?;
                SetWindowLongPtrW(bar, GWL_EXSTYLE, ex & !layered);
            }
            return Ok(());
        }
        if ex & layered == 0 {
            SetWindowLongPtrW(bar, GWL_EXSTYLE, ex | layered);
        }
        SetLayeredWindowAttributes(bar, COLORREF(0), opacity, LWA_ALPHA)
    }
}
