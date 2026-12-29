//! Controles de cada aba, no painel ao lado da prévia.

use crate::{
    ConfigApp,
    theme::{self, Palette, heading, note, row, segmented, toggle_row},
};
use core_win32::{
    Fit, Look, SkinSettings, TaskbarStyle,
    config::{IMAGE_EXTENSIONS, VIDEO_EXTENSIONS, is_image, is_video},
    skin::{Color, Variable, VariableKind, parse_color},
    skin_library,
};
use eframe::egui::{
    self, CursorIcon, Label, RichText, Sense, Slider, Stroke, StrokeKind, Ui, vec2,
};
use std::{ffi::OsStr, path::PathBuf, process::Command};

impl ConfigApp {
    pub fn wallpaper_page(&mut self, ui: &mut Ui) {
        let current = self.config.wallpaper_path.clone();
        match current.as_ref().and_then(|p| p.file_stem()) {
            Some(name) => {
                let name = RichText::new(name.to_string_lossy()).font(theme::title_font(17.0));
                ui.add(Label::new(name).truncate());
            }
            None => {
                heading(ui, "Sem wallpaper do Kitsune");
                note(ui, "O papel de parede do Windows continua aparecendo.");
            }
        }
        ui.horizontal(|ui| {
            if theme::button(ui, "Escolher vídeo ou imagem").clicked()
                && let Some(path) = pick_file()
            {
                self.config.set_wallpaper(path);
            }
            if current.is_some() && theme::quiet_button(ui, "Remover").clicked() {
                self.config.wallpaper_path = None;
            }
        });
        note(ui, "Você também pode arrastar um arquivo para esta janela.");

        ui.add_space(10.0);
        heading(ui, "Ajuste à tela");
        segmented(
            ui,
            &mut self.config.fit,
            &[
                (Fit::Cover, "Preencher"),
                (Fit::Contain, "Inteiro"),
                (Fit::Stretch, "Esticar"),
            ],
        );
        // Som e pausa só existem para vídeos.
        if current.is_some_and(|path| is_video(&path)) {
            toggle_row(ui, &mut self.config.muted, "Sem som");
            toggle_row(
                ui,
                &mut self.config.pause_on_fullscreen,
                "Pausar com app em tela cheia",
            );
        }

        if !self.config.recent.is_empty() {
            ui.add_space(10.0);
            heading(ui, "Usados há pouco");
            self.recent_grid(ui);
        }
    }

    fn recent_grid(&mut self, ui: &mut Ui) {
        let palette = Palette::of(ui.ctx());
        let width = (ui.available_width() - 8.0) / 2.0;
        let recent = self.config.recent.clone();
        for pair in recent.chunks(2) {
            ui.horizontal(|ui| {
                for path in pair {
                    let size = vec2(width, width * 9.0 / 16.0);
                    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                    self.paint_thumbnail(ui, rect, path, Fit::Cover, 6.0);
                    let selected = self.config.wallpaper_path.as_ref() == Some(path);
                    if selected || response.hovered() || response.has_focus() {
                        let color = if selected {
                            palette.accent
                        } else {
                            palette.text
                        };
                        let stroke = Stroke::new(2.0, color);
                        ui.painter()
                            .rect_stroke(rect, 6.0, stroke, StrokeKind::Inside);
                    }
                    let name = path.file_name().unwrap_or(OsStr::new("")).to_string_lossy();
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, true, selected, &name)
                    });
                    let response = response
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(name);
                    // Sem reordenar: a lista não pode pular debaixo do cursor.
                    if response.clicked() {
                        self.config.wallpaper_path = Some(path.clone());
                    }
                }
            });
        }
    }

    pub fn accept_dropped_file(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()));
        if let Some(path) = dropped {
            if is_image(&path) || is_video(&path) {
                self.config.set_wallpaper(path);
                self.page = crate::Page::Wallpaper;
                self.message = None;
            } else {
                let text = "Esse arquivo não serve como wallpaper. Use um vídeo MP4 ou uma imagem.";
                self.message = Some((text.into(), true));
            }
        }
    }

    pub fn skins_page(&mut self, ui: &mut Ui) {
        if self.selected_skin.is_none() {
            self.revealed_skin = None;
        }
        for index in 0..self.skins.len() {
            ui.scope(|ui| self.skin_row(ui, index));
        }
        if self.skins.is_empty() {
            heading(ui, "Nenhuma skin na pasta");
            note(
                ui,
                "Abra a pasta, copie uma skin do Rainmeter para dentro dela e atualize a lista.",
            );
        }

        ui.add_space(6.0);
        let mut movable = !self.config.skins_locked;
        toggle_row(ui, &mut movable, "Mover na área de trabalho");
        self.config.skins_locked = !movable;
        if !movable {
            note(ui, "As skins estão fixas e os cliques passam por elas.");
        }

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if theme::button(ui, "Abrir pasta").clicked() {
                let folder = skin_library::ensure_folder();
                self.open_with("explorer.exe", folder);
            }
            if theme::button(ui, "Atualizar lista").clicked() {
                self.refresh_skins();
                self.stage.reload_files();
            }
        });
    }

    fn skin_row(&mut self, ui: &mut Ui, index: usize) {
        ui.spacing_mut().item_spacing.y = 4.0;
        let skin = &self.skins[index];
        let (id, name) = (skin.id.clone(), skin.name.clone());
        let details = skin.information.clone().or(skin.author.clone());
        let warnings = skin.warnings.clone();
        let palette = Palette::of(ui.ctx());

        let was_on = self.config.skins.contains(&id);
        let mut on = was_on;
        let is_open = was_on && self.selected_skin.as_ref() == Some(&id);
        let response = ui
            .horizontal(|ui| {
                ui.set_min_height(30.0);
                let color = if was_on { palette.text } else { palette.muted };
                let text = RichText::new(&name)
                    .font(theme::title_font(17.0))
                    .color(color);
                let response = ui.add(Label::new(text).selectable(false).sense(Sense::click()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::switch(ui, &mut on, &name);
                    if was_on {
                        let text = if is_open { "Fechar" } else { "Personalizar" };
                        if theme::quiet_button(ui, text).clicked() {
                            self.selected_skin = (!is_open).then(|| id.clone());
                        }
                    }
                });
                response
            })
            .inner;
        if is_open && self.revealed_skin != self.selected_skin {
            self.revealed_skin = self.selected_skin.clone();
            response.scroll_to_me(Some(egui::Align::TOP));
        }
        if response.clicked() && was_on {
            self.selected_skin = (!is_open).then(|| id.clone());
        }
        if on && !was_on {
            self.config.skins.push(id.clone());
            self.selected_skin = Some(id.clone());
        } else if was_on && !on {
            self.config.skins.retain(|other| *other != id);
        }
        if !was_on && let Some(details) = details {
            note(ui, details);
        }
        if !warnings.is_empty() {
            let text = RichText::new("Vai aparecer incompleta")
                .small()
                .color(theme::ERROR);
            let list = format!("O Kitsune não entende:\n{}", warnings.join("\n"));
            ui.label(text).on_hover_text(list);
        }
        if is_open && on {
            egui::Frame::new()
                .fill(palette.ground)
                .corner_radius(10.0)
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.push_id(&id, |ui| self.customize(ui, &id));
                });
        }
        ui.add_space(2.0);
    }

    /// Ajustes de uma skin; tudo aparece na hora na prévia.
    fn customize(&mut self, ui: &mut Ui, id: &str) {
        ui.spacing_mut().item_spacing.y = 10.0;
        let palette = Palette::of(ui.ctx());
        let mut settings = self.config.settings_of(id);
        let before = settings.clone();

        self.paint_closeup(ui, id, &settings);
        // O trilho precisa se destacar do fundo mais escuro deste bloco.
        egui::Frame::new()
            .fill(palette.control)
            .corner_radius(9.0)
            .inner_margin(1.0)
            .show(ui, |ui| {
                segmented(
                    ui,
                    &mut settings.look,
                    &[
                        (Look::Full, "Completa"),
                        (Look::NoBackground, "Sem fundo"),
                        (Look::NumbersOnly, "Só números"),
                    ],
                );
            });
        row(ui, "Tamanho", |ui| {
            ui.add(Slider::new(&mut settings.scale, 50..=200).suffix("%"));
        });
        row(ui, "Opacidade", |ui| {
            ui.add(Slider::new(&mut settings.opacity, 20..=100).suffix("%"));
        });
        for variable in self.stage.variables(id) {
            row(ui, &variable.label, |ui| {
                self.edit_variable(ui, &variable, &mut settings);
            });
        }

        ui.horizontal_wrapped(|ui| {
            if self.stage.is_elsewhere(id)
                && theme::button(ui, "Trazer para este monitor").clicked()
            {
                self.stage.bring_here(id);
            }
            if theme::quiet_button(ui, "Voltar ao original").clicked() {
                settings = SkinSettings::default();
            }
            if theme::quiet_button(ui, "Editar arquivo").clicked() {
                let file = skin_library::path_of(id);
                self.open_with("notepad.exe", file);
            }
        });
        if settings != before {
            self.config.skin_settings.insert(id.into(), settings);
        }
    }

    fn edit_variable(&self, ui: &mut Ui, variable: &Variable, settings: &mut SkinSettings) {
        let current = settings
            .variables
            .get(&variable.key)
            .unwrap_or(&variable.value)
            .clone();
        let mut value = current.clone();
        match variable.kind {
            VariableKind::Color => {
                let Color(mut rgba) = parse_color(&current).unwrap_or(Color([255; 4]));
                if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
                    let [r, g, b, a] = rgba;
                    value = format!("{r},{g},{b},{a}");
                }
            }
            VariableKind::Font => {
                egui::ComboBox::from_id_salt(&variable.key)
                    .selected_text(theme::font_name(ui, &current))
                    .show_ui(ui, |ui| {
                        for (font, _) in &self.stage.skin_fonts {
                            let name = theme::font_name(ui, font);
                            ui.selectable_value(&mut value, font.clone(), name);
                        }
                        ui.separator();
                        for font in &self.stage.fonts {
                            if !self.stage.skin_fonts.iter().any(|(name, _)| name == font) {
                                ui.selectable_value(&mut value, font.clone(), font);
                            }
                        }
                    });
            }
            VariableKind::Number => {
                let mut number: f64 = current.trim().parse().unwrap_or_default();
                if ui
                    .add(egui::DragValue::new(&mut number).max_decimals(2))
                    .changed()
                {
                    value = number.to_string();
                }
            }
            VariableKind::Text => {
                ui.add(egui::TextEdit::singleline(&mut value).desired_width(160.0));
            }
        }
        if value == variable.value {
            settings.variables.remove(&variable.key);
        } else if value != current {
            settings.variables.insert(variable.key.clone(), value);
        }
    }

    fn open_with(&mut self, program: &str, path: std::io::Result<PathBuf>) {
        let opened = path.and_then(|path| Command::new(program).arg(path).spawn());
        if let Err(e) = opened {
            self.message = Some((format!("Não foi possível abrir: {e}"), true));
        }
    }

    pub fn taskbar_page(&mut self, ui: &mut Ui) {
        heading(ui, "Fundo da barra");
        segmented(
            ui,
            &mut self.config.taskbar_style,
            &[
                (TaskbarStyle::Normal, "Padrão"),
                (TaskbarStyle::Transparent, "Nenhum"),
                (TaskbarStyle::Blur, "Desfoque"),
                (TaskbarStyle::Acrylic, "Acrílico"),
            ],
        );
        note(
            ui,
            "Se nada mudar depois de aplicar, a sua versão do Windows 11 não permite trocar o \
             fundo. A opacidade funciona em todas.",
        );
        ui.add_space(10.0);
        let mut percent = (f32::from(self.config.taskbar_opacity) / 2.55).round() as u8;
        row(ui, "Opacidade", |ui| {
            // Mínimo de 20% para a barra nunca sumir.
            if ui
                .add(Slider::new(&mut percent, 20..=100).suffix("%"))
                .changed()
            {
                self.config.taskbar_opacity = (f32::from(percent) * 2.55).round() as u8;
            }
        });
        note(ui, "Vale para a barra inteira, com os ícones.");
        ui.add_space(10.0);
        note(ui, "A barra volta ao normal quando você sai do Kitsune.");
    }
}

fn pick_file() -> Option<PathBuf> {
    let all: Vec<_> = VIDEO_EXTENSIONS.iter().chain(&IMAGE_EXTENSIONS).collect();
    rfd::FileDialog::new()
        .add_filter("Vídeos e imagens", &all)
        .add_filter("Vídeos", &VIDEO_EXTENSIONS)
        .add_filter("Imagens", &IMAGE_EXTENSIONS)
        .pick_file()
}
