//! Miniaturas do Explorer, que servem tanto para vídeos quanto para imagens.

use std::path::Path;
use windows::{
    Win32::{
        Foundation::{E_FAIL, SIZE},
        Graphics::Gdi::*,
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::Shell::{
            IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_RESIZETOFIT,
            SIIGBF_THUMBNAILONLY,
        },
    },
    core::{HSTRING, Result},
};

pub struct Thumbnail {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Pode demorar (o Explorer decodifica o arquivo): chame fora da thread da UI.
pub fn load(path: &Path, max_width: i32, max_height: i32) -> Result<Thumbnail> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = load_initialized(
            path,
            SIZE {
                cx: max_width,
                cy: max_height,
            },
        );
        CoUninitialize();
        result
    }
}

unsafe fn load_initialized(path: &Path, size: SIZE) -> Result<Thumbnail> {
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        // Sem miniatura é erro: o ícone genérico do arquivo não serve de prévia.
        let bitmap = factory.GetImage(size, SIIGBF_RESIZETOFIT | SIIGBF_THUMBNAILONLY)?;
        let result = read_pixels(bitmap);
        let _ = DeleteObject(bitmap.into());
        result
    }
}

unsafe fn read_pixels(bitmap: HBITMAP) -> Result<Thumbnail> {
    unsafe {
        let mut info = BITMAP::default();
        GetObjectW(
            bitmap.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut info).cast()),
        );
        let (width, height) = (info.bmWidth, info.bmHeight);
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (width.max(0) * height.max(0) * 4) as usize];
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        if lines == 0 {
            return Err(E_FAIL.into());
        }
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Ok(Thumbnail {
            width: width as usize,
            height: height as usize,
            rgba: pixels,
        })
    }
}
