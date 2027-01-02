//! Imagem parada como wallpaper: desenha um quadro e não gasta mais nada.

use crate::{layout, surface::Surface};
use core_win32::{Fit, Placement};
use skin_render::picture::{imaging_factory, load};
use std::path::Path;
use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{Common::*, *},
            Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGISurface},
            Imaging::*,
        },
    },
    core::{Interface, Result},
};

pub struct Image {
    pub surface: Surface,
}

impl Image {
    pub fn new(placement: &Placement) -> Result<Self> {
        let image = Self {
            surface: Surface::new(placement.areas.clone())?,
        };
        image.draw(&placement.path, placement.fit)?;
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
            for &area in &self.surface.areas {
                let (src, dst) = layout::place(fit, size, area);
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
