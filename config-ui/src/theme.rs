//! Cores e componentes. A paleta nasce da cor principal do wallpaper.

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, Id,
    Response, RichText, Sense, Stroke, StrokeKind, Ui, vec2,
};
use std::{path::PathBuf, sync::Arc};

pub const ERROR: Color32 = Color32::from_rgb(255, 176, 160);
const TITLE_FONT: &str = "title";

/// Matiz (0 a 1) e quanto da cor usar (0 a 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    pub hue: f32,
    pub strength: f32,
}

/// Crepúsculo: usado quando não há wallpaper para dar o tom.
const DUSK: Tint = Tint {
    hue: 0.64,
    strength: 0.75,
};

/// Osso sobre grafite, para wallpapers em preto e branco.
pub const BONE: Tint = Tint {
    hue: 0.1,
    strength: 0.22,
};

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    /// Fundo da janela.
    pub ground: Color32,
    /// Painel dos controles.
    pub panel: Color32,
    /// Botões e trilhos.
    pub control: Color32,
    pub hover: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
}

impl Palette {
    pub fn new(tint: Option<Tint>) -> Self {
        let Tint { hue, strength } = tint.unwrap_or(DUSK);
        let tone = |saturation: f32, value: f32| hsv(hue, saturation * strength, value);
        Self {
            ground: tone(0.42, 0.17),
            panel: tone(0.38, 0.23),
            control: tone(0.34, 0.33),
            hover: tone(0.32, 0.41),
            text: tone(0.03, 0.97),
            muted: tone(0.14, 0.76),
            accent: tone(0.52, 1.0),
        }
    }

    pub fn lerp(&self, to: &Self, t: f32) -> Self {
        let mix = |a: Color32, b: Color32| a.lerp_to_gamma(b, t);
        Self {
            ground: mix(self.ground, to.ground),
            panel: mix(self.panel, to.panel),
            control: mix(self.control, to.control),
            hover: mix(self.hover, to.hover),
            text: mix(self.text, to.text),
            muted: mix(self.muted, to.muted),
            accent: mix(self.accent, to.accent),
        }
    }

    pub fn of(ctx: &egui::Context) -> Self {
        ctx.data(|d| d.get_temp(Id::NULL))
            .unwrap_or_else(|| Self::new(None))
    }

    pub fn apply(&self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_temp(Id::NULL, *self));
        ctx.all_styles_mut(|style| {
            let v = &mut style.visuals;
            v.panel_fill = self.ground;
            v.window_fill = self.panel;
            v.window_stroke = Stroke::new(1.0, self.control);
            v.extreme_bg_color = self.ground;
            v.override_text_color = Some(self.text);
            v.selection.bg_fill = self.accent.gamma_multiply(0.45);
            v.selection.stroke = Stroke::new(1.5, self.accent);
            v.slider_trailing_fill = true;
            for (widget, fill) in [
                (&mut v.widgets.noninteractive, self.panel),
                (&mut v.widgets.inactive, self.control),
                (&mut v.widgets.hovered, self.hover),
                (&mut v.widgets.active, self.hover),
                (&mut v.widgets.open, self.hover),
            ] {
                widget.corner_radius = CornerRadius::same(7);
                widget.bg_fill = fill;
                widget.weak_bg_fill = fill;
                widget.bg_stroke = Stroke::NONE;
                widget.fg_stroke.color = self.text;
                widget.expansion = 0.0;
            }
        });
    }
}

fn hsv(hue: f32, saturation: f32, value: f32) -> Color32 {
    let channel = |offset: f32| {
        let k = (offset + hue * 6.0) % 6.0;
        let v = value - value * saturation * k.min(4.0 - k).clamp(0.0, 1.0);
        (v * 255.0).round() as u8
    };
    Color32::from_rgb(channel(5.0), channel(3.0), channel(1.0))
}

/// Cor mais presente entre as vivas da imagem; `None` se ela for quase cinza.
pub fn dominant_tint(pixels: &[Color32]) -> Option<Tint> {
    const BINS: usize = 24;
    let mut weights = [0.0f32; BINS];
    let mut sampled = 0.0;
    for pixel in pixels.iter().step_by((pixels.len() / 20_000).max(1)) {
        sampled += 1.0;
        let [r, g, b] = [pixel.r(), pixel.g(), pixel.b()].map(|c| f32::from(c) / 255.0);
        let max = r.max(g).max(b);
        let chroma = max - r.min(g).min(b);
        if chroma < 0.08 {
            continue;
        }
        let sector = if max == r {
            ((g - b) / chroma).rem_euclid(6.0)
        } else if max == g {
            (b - r) / chroma + 2.0
        } else {
            (r - g) / chroma + 4.0
        };
        weights[(sector / 6.0 * BINS as f32) as usize % BINS] += chroma;
    }
    // Soma dos vizinhos, para uma cor que caia na divisa entre duas faixas não perder.
    let around =
        |i: usize| weights[i] + 0.5 * (weights[(i + 1) % BINS] + weights[(i + BINS - 1) % BINS]);
    let best = (0..BINS).max_by(|a, b| around(*a).total_cmp(&around(*b)))?;
    let presence = around(best) / f32::max(sampled, 1.0);
    (presence > 0.004).then(|| Tint {
        hue: (best as f32 + 0.5) / BINS as f32,
        strength: (0.6 + presence * 4.0).min(1.0),
    })
}

/// Fontes e medidas, que não mudam com a paleta.
pub fn setup(ctx: &egui::Context, skin_fonts: &[(String, PathBuf)]) {
    ctx.set_theme(egui::Theme::Dark);
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (family, file) in [
        (FontFamily::Proportional, "segoeui.ttf"),
        (FontFamily::Name(TITLE_FONT.into()), "Candarab.ttf"),
    ] {
        let mut names = fallback.clone();
        if let Some(font) = windows_font(file) {
            fonts.font_data.insert(file.into(), Arc::new(font));
            names.insert(0, file.into());
        }
        fonts.families.insert(family, names);
    }
    let mut known: Vec<String> = Vec::new();
    for (name, path) in skin_fonts {
        if let Ok(bytes) = std::fs::read(path) {
            let font = Arc::new(FontData::from_owned(bytes));
            fonts.font_data.insert(name.clone(), font);
            known.push(name.clone());
            let mut names = fallback.clone();
            names.insert(0, name.clone());
            fonts
                .families
                .insert(FontFamily::Name(name.as_str().into()), names);
        }
    }
    // Usar uma família que o egui não conhece derruba o app: guarda as que ele tem.
    ctx.data_mut(|d| d.insert_temp(Id::NULL, known));
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|style| {
        for font in style.text_styles.values_mut() {
            font.size = font.size.max(11.0) + 1.0;
        }
        style.spacing.item_spacing = vec2(8.0, 10.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.slider_width = 128.0;
        style.spacing.combo_width = 170.0;
    });
}

/// `None` se a fonte não estiver instalada; a do egui assume o lugar.
fn windows_font(file: &str) -> Option<FontData> {
    let windows = std::env::var_os("SystemRoot")?;
    let path = std::path::Path::new(&windows).join("Fonts").join(file);
    std::fs::read(path).ok().map(FontData::from_owned)
}

/// O nome da fonte escrito nela mesma, quando ela veio com uma skin.
pub fn font_name(ui: &Ui, name: &str) -> RichText {
    let known: Vec<String> = ui.data(|d| d.get_temp(Id::NULL)).unwrap_or_default();
    if known.iter().any(|k| k == name) {
        RichText::new(name).font(FontId::new(18.0, FontFamily::Name(name.into())))
    } else {
        RichText::new(name)
    }
}

pub fn title_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(TITLE_FONT.into()))
}

pub fn heading(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text).font(title_font(17.0)))
}

pub fn note(ui: &mut Ui, text: impl Into<String>) -> Response {
    let color = Palette::of(ui.ctx()).muted;
    ui.label(RichText::new(text).small().color(color))
}

pub fn button(ui: &mut Ui, text: &str) -> Response {
    let button = egui::Button::new(text).min_size(vec2(0.0, 32.0));
    ui.add(button).on_hover_cursor(CursorIcon::PointingHand)
}

/// Ação de menor peso, só com texto.
pub fn quiet_button(ui: &mut Ui, text: &str) -> Response {
    let color = Palette::of(ui.ctx()).muted;
    let button = egui::Button::new(RichText::new(text).color(color)).fill(Color32::TRANSPARENT);
    ui.add(button).on_hover_cursor(CursorIcon::PointingHand)
}

pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    let palette = Palette::of(ui.ctx());
    let text = RichText::new(text).color(palette.ground);
    let button = egui::Button::new(text)
        .fill(palette.accent)
        .corner_radius(16.0)
        .min_size(vec2(0.0, 32.0));
    ui.add(button).on_hover_cursor(CursorIcon::PointingHand)
}

/// Abas do topo: a escolhida ganha um traço da cor do wallpaper.
pub fn tab(ui: &mut Ui, selected: bool, text: &str) -> Response {
    let palette = Palette::of(ui.ctx());
    let color = if selected {
        palette.text
    } else {
        palette.muted
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), title_font(16.5), color);
    let size = vec2(galley.size().x + 20.0, ui.available_height());
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let color = if response.hovered() {
        palette.text
    } else {
        color
    };
    ui.painter().galley_with_override_text_color(
        rect.center() - galley.size() / 2.0,
        galley,
        color,
    );
    let shown = ui.ctx().animate_bool_responsive(response.id, selected);
    if shown > 0.0 {
        let line = egui::Rect::from_center_size(
            rect.center_bottom() - vec2(0.0, 1.5),
            vec2((rect.width() - 20.0) * shown, 3.0),
        );
        ui.painter().rect_filled(line, 1.5, palette.accent);
    }
    focus_ring(ui, &response, rect, 6.0);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, selected, text));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Opções num trilho só, com uma escolhida, ocupando a largura toda.
pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) {
    let palette = Palette::of(ui.ctx());
    let (track, group) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    ui.painter().rect_filled(track, 8.0, palette.ground);
    let width = track.width() / options.len() as f32;
    for (i, &(option, label)) in options.iter().enumerate() {
        let min = track.min + vec2(width * i as f32, 0.0);
        let rect = egui::Rect::from_min_size(min, vec2(width, track.height())).shrink(3.0);
        let id = group.id.with(i);
        let response = ui
            .interact(rect, id, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let selected = *value == option;
        if selected {
            ui.painter().rect_filled(rect, 6.0, palette.hover);
        }
        let color = if selected || response.hovered() {
            palette.text
        } else {
            palette.muted
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::proportional(13.0),
            color,
        );
        focus_ring(ui, &response, rect, 6.0);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, label)
        });
        if response.clicked() {
            *value = option;
        }
    }
}

/// Nome do ajuste à esquerda e o controle alinhado à direita.
pub fn row(ui: &mut Ui, label: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

pub fn toggle_row(ui: &mut Ui, on: &mut bool, label: &str) {
    row(ui, label, |ui| {
        switch(ui, on, label);
    });
}

pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let palette = Palette::of(ui.ctx());
    let (rect, mut response) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, *on, label));
    let position = ui.ctx().animate_bool_responsive(response.id, *on);
    let fill = palette.control.lerp_to_gamma(palette.accent, position);
    ui.painter().rect_filled(rect, 11.0, fill);
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, position);
    let knob = palette.muted.lerp_to_gamma(palette.ground, position);
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 7.0, knob);
    focus_ring(ui, &response, rect, 11.0);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn focus_ring(ui: &Ui, response: &Response, rect: egui::Rect, radius: f32) {
    if response.has_focus() {
        let ring = Stroke::new(1.5, Palette::of(ui.ctx()).text);
        ui.painter()
            .rect_stroke(rect.expand(2.0), radius + 2.0, ring, StrokeKind::Outside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uma família desconhecida derrubaria o app ao abrir a lista de fontes.
    #[test]
    fn font_names_never_crash_and_have_portuguese_letters() {
        let folder = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../skins/Lofi/@Resources/Fonts/"
        );
        let mut skin_fonts = Vec::new();
        for name in ["PoiretOne", "ReenieBeanie", "Shrikhand", "PixelifySans"] {
            skin_fonts.push((
                name.to_owned(),
                PathBuf::from(format!("{folder}{name}.ttf")),
            ));
        }
        skin_fonts.push(("Sumiu".into(), PathBuf::from("nao-existe.ttf")));
        let ctx = egui::Context::default();
        setup(&ctx, &skin_fonts);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            for (name, path) in &skin_fonts {
                let text = font_name(ui, name);
                ui.label(text);
                if path.exists() {
                    let font = FontId::new(18.0, FontFamily::Name(name.as_str().into()));
                    assert!(ui.fonts_mut(|f| f.has_glyphs(&font, "terça sábado março 0123456789")));
                }
            }
            ui.label(font_name(ui, "Arial"));
        });
        output.textures_delta.clear();
    }

    #[test]
    fn hsv_matches_known_colors() {
        assert_eq!(hsv(0.0, 1.0, 1.0), Color32::from_rgb(255, 0, 0));
        assert_eq!(hsv(1.0 / 3.0, 1.0, 1.0), Color32::from_rgb(0, 255, 0));
        assert_eq!(hsv(2.0 / 3.0, 1.0, 1.0), Color32::from_rgb(0, 0, 255));
        assert_eq!(hsv(0.3, 0.0, 1.0), Color32::WHITE);
    }

    #[test]
    fn finds_the_tint_even_in_a_mostly_dark_image() {
        let mut pixels = vec![Color32::BLACK; 900];
        pixels.extend([Color32::from_rgb(20, 40, 220); 100]);
        let tint = dominant_tint(&pixels).unwrap();
        assert!((tint.hue - 0.65).abs() < 0.05, "{tint:?}");
        assert_eq!(dominant_tint(&[Color32::GRAY; 100]), None);
        assert_eq!(dominant_tint(&[]), None);
    }

    /// Texto precisa ficar legível seja qual for o wallpaper.
    #[test]
    fn every_hue_has_enough_contrast() {
        let luminance = |c: Color32| {
            let [r, g, b] = [c.r(), c.g(), c.b()].map(|v| {
                let v = f32::from(v) / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let contrast = |a, b| {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for i in 0..48 {
            for strength in [BONE.strength, 0.6, 1.0] {
                let p = Palette::new(Some(Tint {
                    hue: i as f32 / 48.0,
                    strength,
                }));
                for (front, back) in [
                    (p.text, p.hover),
                    (p.muted, p.panel),
                    (p.muted, p.ground),
                    (p.ground, p.accent),
                    (ERROR, p.panel),
                ] {
                    assert!(
                        contrast(front, back) >= 4.5,
                        "matiz {i}: {}",
                        contrast(front, back)
                    );
                }
            }
        }
    }
}
