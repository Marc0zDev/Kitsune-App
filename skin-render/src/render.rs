//! Desenha os meters de uma skin com Direct2D e DirectWrite.

use crate::{picture, sample::Value};
use core_win32::skin::{
    Align, Color, Coord, Geometry, Meter, MeterKind, Shape, Skin, TextEffect, TextMeter,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use windows::{
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        Imaging::{IWICBitmapSource, IWICImagingFactory},
    },
    core::{HSTRING, Interface, Result, w},
};
use windows_numerics::{Matrix3x2, Vector2};

/// Fábricas compartilhadas por todas as skins.
pub struct Graphics {
    d2d: ID2D1Factory,
    write: IDWriteFactory5,
    /// As do Windows mais as das skins; `None` até `load_fonts`.
    fonts: Option<IDWriteFontCollection>,
    imaging: IWICImagingFactory,
}

impl Graphics {
    pub fn new() -> Result<Self> {
        unsafe {
            Ok(Self {
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                fonts: None,
                imaging: picture::imaging_factory()?,
            })
        }
    }

    pub fn create_target(&self) -> Result<ID2D1DCRenderTarget> {
        unsafe {
            self.d2d
                .CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                    // Por software: são áreas pequenas, e evita mais um contexto de GPU.
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                })
        }
    }

    /// Junta às fontes do Windows as que vêm com as skins, sem instalar nada. Devolve o nome de
    /// cada uma que abriu.
    pub fn load_fonts(&mut self, files: &[PathBuf]) -> Result<Vec<(String, PathBuf)>> {
        unsafe {
            let all = self.write.CreateFontSetBuilder()?;
            all.AddFontSet(&self.write.GetSystemFontSet()?)?;
            let mut loaded = Vec::new();
            for path in files {
                // Um arquivo com defeito não pode tirar as outras fontes.
                let Ok(names) = self.add_font(&all, path) else {
                    continue;
                };
                loaded.extend(names.into_iter().map(|name| (name, path.clone())));
            }
            self.fonts = Some(self.collection(&all)?);
            Ok(loaded)
        }
    }

    unsafe fn add_font(&self, all: &IDWriteFontSetBuilder1, path: &Path) -> Result<Vec<String>> {
        unsafe {
            let file = self
                .write
                .CreateFontFileReference(&HSTRING::from(path), None)?;
            let alone = self.write.CreateFontSetBuilder()?;
            alone.AddFontFile(&file)?;
            let names = family_names(&self.collection(&alone)?)?;
            all.AddFontFile(&file)?;
            Ok(names)
        }
    }

    unsafe fn collection(&self, fonts: &IDWriteFontSetBuilder1) -> Result<IDWriteFontCollection> {
        unsafe {
            let set = fonts.CreateFontSet()?;
            self.write.CreateFontCollectionFromFontSet(&set)?.cast()
        }
    }

    /// Famílias que as skins podem usar, em ordem alfabética.
    pub fn font_families(&self) -> Result<Vec<String>> {
        self.fonts.as_ref().map_or(Ok(Vec::new()), family_names)
    }
}

fn family_names(fonts: &IDWriteFontCollection) -> Result<Vec<String>> {
    unsafe {
        let mut names = Vec::new();
        for i in 0..fonts.GetFontFamilyCount() {
            let localized = fonts.GetFontFamily(i)?.GetFamilyNames()?;
            // Fontes japonesas trazem também o nome em japonês.
            let (mut index, mut exists) = (0, false.into());
            localized.FindLocaleName(w!("en-us"), &mut index, &mut exists)?;
            let index = if exists.as_bool() { index } else { 0 };
            let mut name = vec![0u16; localized.GetStringLength(index)? as usize + 1];
            localized.GetString(index, &mut name)?;
            name.pop();
            names.push(String::from_utf16_lossy(&name));
        }
        names.sort_by_key(|name| name.to_lowercase());
        Ok(names)
    }
}

/// Imagens já carregadas da skin; `None` para as que falharam.
pub type Images = HashMap<PathBuf, Option<IWICBitmapSource>>;

/// Meter com posição e tamanho resolvidos.
pub struct Placed {
    rect: D2D_RECT_F,
    text: Option<IDWriteTextLayout>,
}

/// Calcula as posições e o tamanho total, antes da escala.
pub fn arrange(
    graphics: &Graphics,
    skin: &Skin,
    values: &[Value],
    images: &mut Images,
) -> Result<(Vec<Placed>, (f32, f32))> {
    let mut placed: Vec<Placed> = Vec::with_capacity(skin.meters.len());
    let mut size = (0.0f32, 0.0f32);
    for meter in &skin.meters {
        let previous = placed.last().map(|p| p.rect).unwrap_or_default();
        let resolve = |coord, start, end| match coord {
            Coord::Absolute(n) => n,
            Coord::FromStart(n) => start + n,
            Coord::FromEnd(n) => end + n,
        };
        let mut x = resolve(meter.x, previous.left, previous.right);
        let mut y = resolve(meter.y, previous.top, previous.bottom);

        let text = match &meter.kind {
            MeterKind::Text(spec) => Some(text_layout(graphics, meter, spec, values)?),
            _ => None,
        };
        let (natural_w, natural_h) = match (&meter.kind, &text) {
            (_, Some(layout)) => text_size(layout)?,
            (
                MeterKind::Image {
                    path: Some(path), ..
                },
                _,
            ) => load_image(graphics, images, path).map_or((0.0, 0.0), |i| image_size(&i)),
            (MeterKind::Shape(shapes), _) => shapes_size(shapes),
            (MeterKind::Roundline(line), _) => (line.outer * 2.0, line.outer * 2.0),
            _ => (0.0, 0.0),
        };
        let (w, h) = (meter.w.unwrap_or(natural_w), meter.h.unwrap_or(natural_h));
        if let (MeterKind::Text(spec), Some(layout)) = (&meter.kind, &text) {
            // No Rainmeter, X e Y são o ponto de âncora do alinhamento.
            x -= anchor(spec.align_x) * w;
            y -= anchor(spec.align_y) * h;
            unsafe {
                layout.SetMaxWidth(w.max(0.0))?;
                layout.SetMaxHeight(h.max(0.0))?;
            }
        }
        let rect = D2D_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        size = (size.0.max(rect.right), size.1.max(rect.bottom));
        placed.push(Placed { rect, text });
    }
    Ok((placed, size))
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    graphics: &Graphics,
    target: &ID2D1RenderTarget,
    skin: &Skin,
    placed: &[Placed],
    values: &[Value],
    images: &mut Images,
    scale: f32,
    clear: Option<Color>,
) -> Result<()> {
    unsafe {
        target.BeginDraw();
        target.SetTransform(&Matrix3x2 {
            M11: scale,
            M12: 0.0,
            M21: 0.0,
            M22: scale,
            M31: 0.0,
            M32: 0.0,
        });
        // ClearType não funciona sobre fundo transparente.
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        target.Clear(clear.map(color_f).as_ref().map(|c| c as *const _));
        for (meter, place) in skin.meters.iter().zip(placed) {
            if meter.visible {
                draw_meter(graphics, target, meter, place, values, images, skin.shadow)?;
            }
        }
        target.EndDraw(None, None)
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_meter(
    graphics: &Graphics,
    target: &ID2D1RenderTarget,
    meter: &Meter,
    place: &Placed,
    values: &[Value],
    images: &mut Images,
    shadow: bool,
) -> Result<()> {
    let rect = place.rect;
    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
    let fraction = meter
        .measures
        .first()
        .and_then(|&i| values.get(i))
        .map(|v| v.fraction() as f32);
    unsafe {
        if let Some(color) = meter.background {
            target.FillRectangle(&rect, &brush(target, color)?);
        }
        match &meter.kind {
            MeterKind::Text(spec) => {
                if let Some(layout) = &place.text {
                    let mut straight = Matrix3x2::default();
                    target.GetTransform(&mut straight);
                    if spec.angle != 0.0 {
                        let turned = rotation(spec.angle, rect.left, rect.top) * straight;
                        target.SetTransform(&turned);
                    }
                    const AROUND: [(f32, f32); 4] =
                        [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)];
                    if shadow {
                        let soft = Color([0, 0, 0, 105]);
                        draw_copies(target, layout, rect, soft, &AROUND)?;
                        draw_copies(target, layout, rect, soft, &[(1.0, 2.0)])?;
                    }
                    match spec.effect {
                        Some(TextEffect::Shadow(color)) => {
                            // Letras grandes pedem uma sombra maior para ela aparecer.
                            let d = (spec.size / 18.0).max(1.0);
                            draw_copies(target, layout, rect, color, &[(d, d)])?;
                        }
                        Some(TextEffect::Border(color)) => {
                            draw_copies(target, layout, rect, color, &AROUND)?;
                        }
                        None => {}
                    }
                    draw_copies(target, layout, rect, spec.color, &[(0.0, 0.0)])?;
                    target.SetTransform(&straight);
                }
            }
            MeterKind::Bar { color, horizontal } => {
                let f = fraction.unwrap_or(0.0);
                let filled = if *horizontal {
                    D2D_RECT_F {
                        right: rect.left + w * f,
                        ..rect
                    }
                } else {
                    D2D_RECT_F {
                        top: rect.bottom - h * f,
                        ..rect
                    }
                };
                target.FillRectangle(&filled, &brush(target, *color)?);
            }
            MeterKind::Image {
                path,
                preserve_aspect,
                alpha,
            } => {
                let picture = path.as_ref().and_then(|p| load_image(graphics, images, p));
                if let Some(picture) = picture {
                    let bitmap = target.CreateBitmapFromWicBitmap(&picture, None)?;
                    let mut dst = rect;
                    let (iw, ih) = image_size(&picture);
                    if *preserve_aspect && iw > 0.0 && ih > 0.0 {
                        let ratio = (w / iw).min(h / ih);
                        let (mx, my) = ((w - iw * ratio) / 2.0, (h - ih * ratio) / 2.0);
                        dst = D2D_RECT_F {
                            left: rect.left + mx,
                            top: rect.top + my,
                            right: rect.right - mx,
                            bottom: rect.bottom - my,
                        };
                    }
                    target.DrawBitmap(
                        &bitmap,
                        Some(&dst),
                        f32::from(*alpha) / 255.0,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                }
            }
            MeterKind::Roundline(line) => {
                let center = Vector2 {
                    X: rect.left + w / 2.0,
                    Y: rect.top + h / 2.0,
                };
                let brush = brush(target, line.color)?;
                let sweep = line.sweep * fraction.unwrap_or(1.0);
                if line.solid {
                    let radius = (line.inner + line.outer) / 2.0;
                    let width = (line.outer - line.inner).abs();
                    draw_arc(
                        graphics, target, &brush, center, radius, width, line.start, sweep,
                    )?;
                } else {
                    let angle = line.start + sweep;
                    let from = on_circle(center, line.inner, angle);
                    let to = on_circle(center, line.outer, angle);
                    target.DrawLine(from, to, &brush, line.width, None);
                }
            }
            MeterKind::Shape(shapes) => {
                for shape in shapes.iter().filter(|s| s.visible) {
                    draw_shape(target, shape, rect.left, rect.top)?;
                }
            }
        }
        Ok(())
    }
}

/// Desenha o texto numa cor só, uma vez para cada deslocamento.
unsafe fn draw_copies(
    target: &ID2D1RenderTarget,
    layout: &IDWriteTextLayout,
    rect: D2D_RECT_F,
    color: Color,
    offsets: &[(f32, f32)],
) -> Result<()> {
    unsafe {
        let brush = brush(target, color)?;
        for (dx, dy) in offsets {
            let origin = Vector2 {
                X: rect.left + dx,
                Y: rect.top + dy,
            };
            let options = D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
            target.DrawTextLayout(origin, layout, &brush, options);
        }
        Ok(())
    }
}

/// Giro em torno de um ponto.
fn rotation(angle: f32, x: f32, y: f32) -> Matrix3x2 {
    let (sin, cos) = angle.sin_cos();
    Matrix3x2 {
        M11: cos,
        M12: sin,
        M21: -sin,
        M22: cos,
        M31: x - x * cos + y * sin,
        M32: y - x * sin - y * cos,
    }
}

unsafe fn draw_shape(target: &ID2D1RenderTarget, shape: &Shape, ox: f32, oy: f32) -> Result<()> {
    unsafe {
        let fill = brush(target, shape.fill)?;
        let stroke = brush(target, shape.stroke)?;
        let width = shape.stroke_width;
        match shape.geometry {
            Geometry::Rectangle { x, y, w, h, radius } => {
                let rounded = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: ox + x,
                        top: oy + y,
                        right: ox + x + w,
                        bottom: oy + y + h,
                    },
                    radiusX: radius,
                    radiusY: radius,
                };
                target.FillRoundedRectangle(&rounded, &fill);
                if width > 0.0 {
                    target.DrawRoundedRectangle(&rounded, &stroke, width, None);
                }
            }
            Geometry::Ellipse { x, y, rx, ry } => {
                let ellipse = D2D1_ELLIPSE {
                    point: Vector2 {
                        X: ox + x,
                        Y: oy + y,
                    },
                    radiusX: rx,
                    radiusY: ry,
                };
                target.FillEllipse(&ellipse, &fill);
                if width > 0.0 {
                    target.DrawEllipse(&ellipse, &stroke, width, None);
                }
            }
            Geometry::Line { x1, y1, x2, y2 } => {
                let (from, to) = (
                    Vector2 {
                        X: ox + x1,
                        Y: oy + y1,
                    },
                    Vector2 {
                        X: ox + x2,
                        Y: oy + y2,
                    },
                );
                target.DrawLine(from, to, &stroke, width, None);
            }
        }
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_arc(
    graphics: &Graphics,
    target: &ID2D1RenderTarget,
    brush: &ID2D1SolidColorBrush,
    center: Vector2,
    radius: f32,
    width: f32,
    start: f32,
    sweep: f32,
) -> Result<()> {
    unsafe {
        if sweep.abs() >= std::f32::consts::TAU - 0.001 {
            let ellipse = D2D1_ELLIPSE {
                point: center,
                radiusX: radius,
                radiusY: radius,
            };
            target.DrawEllipse(&ellipse, brush, width, None);
            return Ok(());
        }
        if sweep.abs() < 0.001 {
            return Ok(());
        }
        let path = graphics.d2d.CreatePathGeometry()?;
        let sink = path.Open()?;
        sink.BeginFigure(on_circle(center, radius, start), D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: on_circle(center, radius, start + sweep),
            size: D2D_SIZE_F {
                width: radius,
                height: radius,
            },
            rotationAngle: 0.0,
            sweepDirection: if sweep > 0.0 {
                D2D1_SWEEP_DIRECTION_CLOCKWISE
            } else {
                D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
            },
            arcSize: if sweep.abs() > std::f32::consts::PI {
                D2D1_ARC_SIZE_LARGE
            } else {
                D2D1_ARC_SIZE_SMALL
            },
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close()?;
        target.DrawGeometry(&path, brush, width, None);
        Ok(())
    }
}

fn on_circle(center: Vector2, radius: f32, angle: f32) -> Vector2 {
    Vector2 {
        X: center.X + radius * angle.cos(),
        Y: center.Y + radius * angle.sin(),
    }
}

fn text_layout(
    graphics: &Graphics,
    meter: &Meter,
    spec: &TextMeter,
    values: &[Value],
) -> Result<IDWriteTextLayout> {
    let bound: Vec<_> = meter
        .measures
        .iter()
        .filter_map(|&i| values.get(i))
        .map(|v| (v.number, v.text.as_deref(), v.fraction()))
        .collect();
    let text: Vec<u16> = spec.render(&bound).encode_utf16().collect();
    // "Segoe UI Light" é um peso de "Segoe UI", não uma família para o DirectWrite.
    let (family, light) = match spec.font.strip_suffix(" Light") {
        Some(family) => (family, true),
        None => (spec.font.as_str(), false),
    };
    let weight = match (spec.bold, light) {
        (true, _) => DWRITE_FONT_WEIGHT_BOLD,
        (false, true) => DWRITE_FONT_WEIGHT_LIGHT,
        (false, false) => DWRITE_FONT_WEIGHT_NORMAL,
    };
    unsafe {
        let format = graphics.write.CreateTextFormat(
            &HSTRING::from(family),
            graphics.fonts.as_ref(),
            weight,
            if spec.italic {
                DWRITE_FONT_STYLE_ITALIC
            } else {
                DWRITE_FONT_STYLE_NORMAL
            },
            DWRITE_FONT_STRETCH_NORMAL,
            // O tamanho vem em pontos.
            spec.size * 96.0 / 72.0,
            w!(""),
        )?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        format.SetTextAlignment(match spec.align_x {
            Align::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
            Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Align::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
        })?;
        format.SetParagraphAlignment(match spec.align_y {
            Align::Start => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            Align::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            Align::End => DWRITE_PARAGRAPH_ALIGNMENT_FAR,
        })?;
        let layout = graphics.write.CreateTextLayout(
            &text,
            &format,
            f32::from(i16::MAX),
            f32::from(i16::MAX),
        )?;
        if spec.spacing != 0.0 {
            let range = DWRITE_TEXT_RANGE {
                startPosition: 0,
                length: text.len() as u32,
            };
            layout.cast::<IDWriteTextLayout1>()?.SetCharacterSpacing(
                0.0,
                spec.spacing,
                0.0,
                range,
            )?;
        }
        Ok(layout)
    }
}

fn text_size(layout: &IDWriteTextLayout) -> Result<(f32, f32)> {
    let mut metrics = DWRITE_TEXT_METRICS::default();
    unsafe { layout.GetMetrics(&mut metrics)? };
    Ok((
        metrics.widthIncludingTrailingWhitespace.ceil(),
        metrics.height.ceil(),
    ))
}

fn anchor(align: Align) -> f32 {
    match align {
        Align::Start => 0.0,
        Align::Center => 0.5,
        Align::End => 1.0,
    }
}

fn shapes_size(shapes: &[Shape]) -> (f32, f32) {
    shapes.iter().fold((0.0, 0.0), |(w, h), shape| {
        let half = shape.stroke_width / 2.0;
        let (right, bottom) = match shape.geometry {
            Geometry::Rectangle { x, y, w, h, .. } => (x + w, y + h),
            Geometry::Ellipse { x, y, rx, ry } => (x + rx, y + ry),
            Geometry::Line { x1, y1, x2, y2 } => (x1.max(x2), y1.max(y2)),
        };
        (f32::max(w, right + half), f32::max(h, bottom + half))
    })
}

fn load_image(
    graphics: &Graphics,
    images: &mut Images,
    path: &PathBuf,
) -> Option<IWICBitmapSource> {
    if !images.contains_key(path) {
        images.insert(path.clone(), picture::load(&graphics.imaging, path).ok());
    }
    images.get(path).cloned().flatten()
}

fn image_size(image: &IWICBitmapSource) -> (f32, f32) {
    let mut size = (0u32, 0u32);
    let _ = unsafe { image.GetSize(&mut size.0, &mut size.1) };
    (size.0 as f32, size.1 as f32)
}

fn color_f(Color([r, g, b, a]): Color) -> D2D1_COLOR_F {
    let channel = |c| f32::from(c) / 255.0;
    D2D1_COLOR_F {
        r: channel(r),
        g: channel(g),
        b: channel(b),
        a: channel(a),
    }
}

unsafe fn brush(target: &ID2D1RenderTarget, color: Color) -> Result<ID2D1SolidColorBrush> {
    unsafe { target.CreateSolidColorBrush(&color_f(color), None) }
}
