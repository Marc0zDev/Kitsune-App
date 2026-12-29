//! A galeria: todas as skins desenhadas de verdade, para escolher pela aparência.

use crate::{
    ConfigApp,
    theme::{self, Palette, segmented},
};
use core_win32::{
    SkinSettings,
    skin_library::{self, Category},
};
use eframe::egui::{
    self, Align2, CursorIcon, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, vec2,
};

const TILE_WIDTH: f32 = 210.0;
const GAP: f32 = 12.0;
/// Altura do nome, embaixo do desenho.
const CAPTION: f32 = 30.0;

#[derive(Default)]
pub struct Gallery {
    pub open: bool,
    filter: Option<Category>,
}

impl ConfigApp {
    pub fn show_gallery(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.set_min_height(36.0);
            ui.label(egui::RichText::new("Escolha uma skin").font(theme::title_font(20.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !self.config.skins.is_empty()
                    && theme::button(ui, "Voltar para a tela").clicked()
                {
                    self.gallery.open = false;
                }
                if theme::quiet_button(ui, "Atualizar").clicked() {
                    self.refresh_skins();
                    self.stage.reload_files();
                }
                if theme::quiet_button(ui, "Abrir pasta").clicked() {
                    let folder = skin_library::ensure_folder();
                    self.open_with("explorer.exe", folder);
                }
            });
        });
        ui.scope(|ui| {
            ui.set_max_width(400.0);
            segmented(
                ui,
                &mut self.gallery.filter,
                &[
                    (None, "Todas"),
                    (Some(Category::Clock), "Relógios"),
                    (Some(Category::System), "Sistema"),
                    (Some(Category::Other), "Outras"),
                ],
            );
        });
        ui.add_space(2.0);

        let filter = self.gallery.filter;
        let shown: Vec<usize> = (0..self.skins.len())
            .filter(|&i| filter.is_none_or(|category| self.skins[i].category == category))
            .collect();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let room = ui.available_width() - 12.0;
            let columns = ((room + GAP) / (TILE_WIDTH + GAP)).floor().max(1.0) as usize;
            let width = (room - GAP * (columns - 1) as f32) / columns as f32;
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            // Depois das skins vem o convite para fazer a sua.
            let tiles: Vec<Option<usize>> = shown.into_iter().map(Some).chain([None]).collect();
            for line in tiles.chunks(columns) {
                ui.horizontal(|ui| {
                    for tile in line {
                        match tile {
                            Some(index) => self.skin_tile(ui, *index, width),
                            None => self.new_tile(ui, width),
                        }
                    }
                });
            }
        });
    }

    fn skin_tile(&mut self, ui: &mut Ui, index: usize, width: f32) {
        let palette = Palette::of(ui.ctx());
        let size = vec2(width, width * 0.66 + CAPTION);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let skin = &self.skins[index];
        let (id, name) = (skin.id.clone(), skin.name.clone());
        let on = self.config.skins.contains(&id);
        let picture = Rect::from_min_size(rect.min, size - vec2(0.0, CAPTION));

        ui.painter().rect_filled(picture, 10.0, palette.panel);
        let key = format!("galeria:{id}");
        self.stage
            .paint_fitted(ui, &key, &id, &SkinSettings::default(), picture, 1.0);
        let stroke = match (response.hovered() || response.has_focus(), on) {
            (true, _) => Stroke::new(2.0, palette.text),
            (false, true) => Stroke::new(2.0, palette.accent),
            (false, false) => Stroke::NONE,
        };
        ui.painter()
            .rect_stroke(picture, 10.0, stroke, StrokeKind::Inside);

        let caption = Rect::from_min_max(picture.left_bottom(), rect.max).shrink2(vec2(4.0, 0.0));
        ui.painter().text(
            caption.left_center(),
            Align2::LEFT_CENTER,
            &name,
            theme::title_font(15.0),
            palette.text,
        );
        let warnings = &self.skins[index].warnings;
        let (status, color) = if on {
            ("Na tela", palette.accent)
        } else if warnings.is_empty() {
            ("", palette.muted)
        } else {
            ("Incompleta", theme::ERROR)
        };
        ui.painter().text(
            caption.right_center(),
            Align2::RIGHT_CENTER,
            status,
            egui::FontId::proportional(12.0),
            color,
        );

        let mut hint = self.skins[index].information.clone().unwrap_or_default();
        if !warnings.is_empty() {
            hint = format!("{hint}\nO Kitsune não entende:\n{}", warnings.join("\n"));
        }
        let label = format!("Adicionar {name}");
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &label));
        let mut response = response.on_hover_cursor(CursorIcon::PointingHand);
        if !hint.trim().is_empty() {
            response = response.on_hover_text(hint.trim());
        }
        if response.clicked() {
            self.add_skin(&id);
        }
    }

    fn new_tile(&mut self, ui: &mut Ui, width: f32) {
        let palette = Palette::of(ui.ctx());
        let size = vec2(width, width * 0.66 + CAPTION);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let picture = Rect::from_min_size(rect.min, size - vec2(0.0, CAPTION));
        let color = if response.hovered() || response.has_focus() {
            palette.text
        } else {
            palette.hover
        };
        ui.painter()
            .rect_stroke(picture, 10.0, Stroke::new(2.0, color), StrokeKind::Inside);
        ui.painter().text(
            picture.center(),
            Align2::CENTER_CENTER,
            "+",
            theme::title_font(44.0),
            palette.accent,
        );
        ui.painter().text(
            picture.left_bottom() + vec2(4.0, CAPTION / 2.0),
            Align2::LEFT_CENTER,
            "Criar a minha",
            theme::title_font(15.0),
            palette.text,
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, "Criar a minha skin")
        });
        let response = response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(
                "Abre um modelo explicado linha por linha. Salve para ver o resultado aqui.",
            );
        if response.clicked() {
            self.adopt(skin_library::create(), SkinSettings::default());
        }
    }

    /// Põe na tela e já abre os ajustes dela.
    pub fn add_skin(&mut self, id: &str) {
        if !self.config.skins.iter().any(|other| other == id) {
            let settings = self.config.skin_settings.entry(id.into()).or_default();
            self.stage.place_new(id, settings.scale);
            self.config.skins.push(id.into());
        }
        self.selected_skin = Some(id.into());
        self.gallery.open = false;
    }

    /// Recebe uma skin recém-criada: põe na tela e abre o arquivo para editar.
    pub fn adopt(&mut self, created: std::io::Result<String>, settings: SkinSettings) {
        match created {
            Ok(id) => {
                self.refresh_skins();
                self.config.skin_settings.insert(id.clone(), settings);
                self.add_skin(&id);
                self.open_with("notepad.exe", skin_library::path_of(&id));
            }
            Err(e) => self.message = Some((format!("Não foi possível criar a skin: {e}"), true)),
        }
    }
}
