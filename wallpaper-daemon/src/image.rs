//! Imagem parada como wallpaper: desenha um quadro e não gasta mais nada.

use crate::{layout, surface::Surface};
use core_win32::Fit;
use std::path::Path;
use windows::{
    Win32::{
        Foundation::{GENERIC_READ, RECT},
        Graphics::{
            Direct2D::{Common::*, *},
            Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGISurface},
            Imaging::*,
        },
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    },
    core::{HSTRING, Interface, Result, w},
};

pub struct Image {
    pub surface: Surface,
}

impl Image {
    pub fn new(path: &Path, fit: Fit) -> Result<Self> {
        let image = Self {
            surface: Surface::new()?,
        };
        image.draw(path, fit)?;
        image.surface.attach()?;
        Ok(image)
    }

    pub fn draw(&self, path: &Path, fit: Fit) -> Result<()> {
        unsafe {
            let imaging = imaging_factory()?;
            let picture = load(&imaging, path)?;
            let mut size = (0u32, 0u32);
            picture.GetSize(&mut size.0, &mut size.1)?;

            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDxgiSurfaceRenderTarget(
                &self.surface.begin()?.cast::<IDXGISurface>()?,
                &D2D1_RENDER_TARGET_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_IGNORE,
                    },
                    // 96 DPI: aqui tudo está em pixels.
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                },
            )?;

            target.BeginDraw();
            for &monitor in &self.surface.monitors {
                let (src, dst) = layout::place(fit, size, monitor);
                let crop = crop_in_pixels(src, size);
                let scaled = scale(&imaging, &picture, crop, dst)?;
                let bitmap = target.CreateBitmapFromWicBitmap(&scaled, None)?;
                let dst = D2D_RECT_F {
                    left: dst.left as f32,
                    top: dst.top as f32,
                    right: dst.right as f32,
                    bottom: dst.bottom as f32,
                };
                target.DrawBitmap(
                    &bitmap,
                    Some(&dst),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                    None,
                );
            }
            target.EndDraw(None, None)?;
            self.surface.present()
        }
    }
}

fn crop_in_pixels(
    src: windows::Win32::Media::MediaFoundation::MFVideoNormalizedRect,
    size: (u32, u32),
) -> WICRect {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let (x, y) = ((src.left * w).round() as i32, (src.top * h).round() as i32);
    WICRect {
        X: x.min(size.0 as i32 - 1),
        Y: y.min(size.1 as i32 - 1),
        Width: ((src.right * w).round() as i32 - x).max(1),
        Height: ((src.bottom * h).round() as i32 - y).max(1),
    }
}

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

unsafe fn scale(
    imaging: &IWICImagingFactory,
    picture: &IWICBitmapSource,
    crop: WICRect,
    dst: RECT,
) -> Result<IWICBitmapScaler> {
    unsafe {
        let clipper = imaging.CreateBitmapClipper()?;
        clipper.Initialize(picture, &crop)?;
        let scaler = imaging.CreateBitmapScaler()?;
        scaler.Initialize(
            &clipper,
            (dst.right - dst.left).max(1) as u32,
            (dst.bottom - dst.top).max(1) as u32,
            WICBitmapInterpolationModeFant,
        )?;
        Ok(scaler)
    }
}
