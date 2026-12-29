//! Lê os valores e desenha uma skin num bitmap com transparência. O daemon usa o resultado na
//! área de trabalho e a UI, na prévia, então as duas ficam idênticas.

pub mod picture;
mod render;
mod sample;

pub use render::Graphics;

use core_win32::skin::{Color, Skin};
use render::Images;
use sample::{State, Value};
use windows::{
    Win32::{
        Foundation::{RECT, SIZE},
        Graphics::{Direct2D::ID2D1DCRenderTarget, Gdi::*},
    },
    core::Result,
};

/// Maior lado de uma skin, em pixels; protege contra tamanhos absurdos no `.ini`.
const MAX_SIDE: f32 = 8192.0;

pub struct SkinView {
    pub skin: Skin,
    states: Vec<State>,
    values: Vec<Value>,
    images: Images,
    target: ID2D1DCRenderTarget,
    canvas: Option<Canvas>,
}

impl SkinView {
    pub fn new(graphics: &Graphics, skin: Skin) -> Result<Self> {
        let mut view = Self {
            states: skin.measures.iter().map(|_| State::default()).collect(),
            skin,
            values: Vec::new(),
            images: Images::new(),
            target: graphics.create_target()?,
            canvas: None,
        };
        view.sample();
        Ok(view)
    }

    /// Troca a aparência sem zerar as leituras de CPU e rede.
    pub fn replace_skin(&mut self, skin: Skin) {
        let same_measures = skin.measures.len() == self.skin.measures.len();
        self.skin = skin;
        if !same_measures {
            self.states = self
                .skin
                .measures
                .iter()
                .map(|_| State::default())
                .collect();
            self.sample();
        }
    }

    /// Lê os valores de novo. CPU e rede são a diferença desde a leitura anterior.
    pub fn sample(&mut self) {
        self.values = sample::sample(&self.skin.measures, &mut self.states);
    }

    /// Com `grabbable`, até as partes vazias recebem o mouse; sem isso, os cliques passam.
    pub fn draw(&mut self, graphics: &Graphics, scale: f32, grabbable: bool) -> Result<&Canvas> {
        let (placed, (w, h)) =
            render::arrange(graphics, &self.skin, &self.values, &mut self.images)?;
        let side = |n: f32| (n * scale).ceil().clamp(1.0, MAX_SIDE) as i32;
        let size = SIZE {
            cx: side(w),
            cy: side(h),
        };
        let canvas = match self.canvas.take() {
            Some(canvas) if canvas.size == size => canvas,
            _ => Canvas::new(size)?,
        };
        let canvas = self.canvas.insert(canvas);

        // Alfa 1 de 255 é invisível, mas basta para o Windows entregar o clique.
        let nearly_nothing = grabbable.then_some(Color([0, 0, 0, 1]));
        unsafe {
            self.target.BindDC(
                canvas.dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: size.cx,
                    bottom: size.cy,
                },
            )?;
        }
        render::draw(
            graphics,
            &self.target,
            &self.skin,
            &placed,
            &self.values,
            &mut self.images,
            scale,
            self.skin.background.or(nearly_nothing),
        )?;
        Ok(canvas)
    }
}

/// Bitmap de 32 bits com alfa pré-multiplicado.
pub struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    original: HGDIOBJ,
    bits: *const u8,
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
                bits: bits.cast(),
                size,
            })
        }
    }

    pub fn dc(&self) -> HDC {
        self.dc
    }

    pub fn size(&self) -> SIZE {
        self.size
    }

    /// Cópia em RGBA, ainda com alfa pré-multiplicado.
    pub fn to_rgba(&self) -> Vec<u8> {
        let length = self.size.cx as usize * self.size.cy as usize * 4;
        let pixels = unsafe {
            // O GDI pode adiar o desenho; os bits só valem depois disto.
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, length)
        };
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[b, g, r, a]| [r, g, b, a])
            .collect()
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
