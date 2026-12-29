//! Abre imagens com o WIC, o decodificador do Windows.

use std::path::Path;
use windows::{
    Win32::{
        Foundation::GENERIC_READ,
        Graphics::Imaging::*,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    },
    core::{HSTRING, Interface, Result, w},
};

pub fn imaging_factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Imagem decodificada, no formato do Direct2D e já com a rotação da câmera aplicada.
pub fn load(imaging: &IWICImagingFactory, path: &Path) -> Result<IWICBitmapSource> {
    unsafe {
        let decoder = imaging.CreateDecoderFromFilename(
            &HSTRING::from(path),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let rotation = rotation(&frame);

        let converter = imaging.CreateFormatConverter()?;
        converter.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        // Em memória, porque girar e recortar leem fora de ordem.
        let bitmap = imaging.CreateBitmapFromSource(&converter, WICBitmapCacheOnLoad)?;
        if rotation == WICBitmapTransformRotate0 {
            return bitmap.cast();
        }
        let rotator = imaging.CreateBitmapFlipRotator()?;
        rotator.Initialize(&bitmap, rotation)?;
        imaging
            .CreateBitmapFromSource(&rotator, WICBitmapCacheOnLoad)?
            .cast()
    }
}

/// Orientação EXIF (só as rotações; fotos espelhadas são raríssimas).
fn rotation(frame: &IWICBitmapFrameDecode) -> WICBitmapTransformOptions {
    let orientation = unsafe {
        frame
            .GetMetadataQueryReader()
            .and_then(|reader| {
                let mut value = Default::default();
                reader.GetMetadataByName(w!("System.Photo.Orientation"), &mut value)?;
                u16::try_from(&value)
            })
            .unwrap_or(1)
    };
    match orientation {
        3 => WICBitmapTransformRotate180,
        6 => WICBitmapTransformRotate90,
        8 => WICBitmapTransformRotate270,
        _ => WICBitmapTransformRotate0,
    }
}
