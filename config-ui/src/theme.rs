//! Cores e componentes da interface.

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, vec2,
};
use std::sync::Arc;

pub const ACCENT: Color32 = Color32::from_rgb(255, 122, 26);
pub const TEXT: Color32 = Color32::from_rgb(236, 236, 240);
pub const MUTED: Color32 = Color32::from_rgb(150, 150, 160);
pub const ERROR: Color32 = Color32::from_rgb(255, 110, 100);
pub const BACKGROUND: Color32 = Color32::from_rgb(20, 20, 23);
pub const SIDEBAR: Color32 = Color32::from_rgb(14, 14, 16);
pub const CARD: Color32 = Color32::from_rgb(30, 30, 34);
const CONTROL: Color32 = Color32::from_rgb(44, 44, 50);
const HOVER: Color32 = Color32::from_rgb(56, 56, 64);

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    if let Some(font) = windows_font() {
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert("segoe".into(), Arc::new(font));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe".into());
        ctx.set_fonts(fonts);
    }
    ctx.all_styles_mut(|style| {
        for font in style.text_styles.values_mut() {
            font.size = font.size.max(11.0) + 1.0;
        }
        style.spacing.item_spacing = vec2(8.0, 10.0);
        style.spacing.button_padding = vec2(14.0, 7.0);
        style.spacing.slider_width = 220.0;
        let v = &mut style.visuals;
        v.panel_fill = BACKGROUND;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = ACCENT;
        v.slider_trailing_fill = true;
        for (widget, fill) in [
            (&mut v.widgets.noninteractive, CARD),
            (&mut v.widgets.inactive, CONTROL),
            (&mut v.widgets.hovered, HOVER),
            (&mut v.widgets.active, HOVER),
        ] {
            widget.corner_radius = CornerRadius::same(6);
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::NONE;
            widget.expansion = 0.0;
        }
    });
}

/// A fonte do sistema deixa a janela com cara de Windows; sem ela, fica a do egui.
fn windows_font() -> Option<FontData> {
    let windows = std::env::var_os("SystemRoot")?;
    let path = std::path::Path::new(&windows)
        .join("Fonts")
        .join("segoeui.ttf");
    std::fs::read(path).ok().map(FontData::from_owned)
}

pub fn title(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(24.0).strong());
    ui.label(RichText::new(subtitle).color(MUTED));
    ui.add_space(8.0);
}

pub fn card<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(10.0)
        .inner_margin(16.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui)
        })
        .inner
}

pub fn button(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(text).min_size(vec2(0.0, 34.0)))
        .on_hover_cursor(CursorIcon::PointingHand)
}

pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    let text = RichText::new(text).color(Color32::BLACK).strong();
    ui.add(
        egui::Button::new(text)
            .fill(ACCENT)
            .min_size(vec2(0.0, 34.0)),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}

pub fn nav_item(ui: &mut Ui, selected: bool, text: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    let fill = match (selected, response.hovered()) {
        (true, _) => CARD,
        (false, true) => BACKGROUND,
        (false, false) => Color32::TRANSPARENT,
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    if selected {
        let mark = egui::Rect::from_min_size(rect.left_center() - vec2(0.0, 9.0), vec2(3.0, 18.0));
        ui.painter().rect_filled(mark, 2.0, ACCENT);
    }
    ui.painter().text(
        rect.left_center() + vec2(14.0, 0.0),
        egui::Align2::LEFT_CENTER,
        text,
        egui::FontId::proportional(15.0),
        if selected { TEXT } else { MUTED },
    );
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, selected, text));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Opções lado a lado, com uma escolhida.
pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for &(option, label) in options {
            let selected = *value == option;
            let color = if selected { Color32::BLACK } else { TEXT };
            let button = egui::Button::new(RichText::new(label).color(color)).fill(if selected {
                ACCENT
            } else {
                CONTROL
            });
            if ui
                .add(button)
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                *value = option;
            }
        }
    });
}

/// Linha com texto à esquerda e chave à direita.
pub fn toggle_row(ui: &mut Ui, on: &mut bool, title: &str, detail: &str) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - 60.0).max(0.0));
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(title);
            if !detail.is_empty() {
                ui.label(RichText::new(detail).small().color(MUTED));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            switch(ui, on, title);
        });
    });
}

fn switch(ui: &mut Ui, on: &mut bool, label: &str) {
    let (rect, mut response) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, *on, label));
    let position = ui.ctx().animate_bool_responsive(response.id, *on);
    let fill = CONTROL.lerp_to_gamma(ACCENT, position);
    ui.painter().rect_filled(rect, 11.0, fill);
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, position);
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 8.0, Color32::WHITE);
    if response.has_focus() {
        let ring = Stroke::new(1.5, TEXT);
        ui.painter()
            .rect_stroke(rect.expand(2.0), 13.0, ring, StrokeKind::Outside);
    }
    response.on_hover_cursor(CursorIcon::PointingHand);
}
