//! Controles de cada aba, no painel ao lado da prévia.

use crate::{
    ConfigApp,
    theme::{self, Palette, heading, note, row, segmented, toggle_row},
};
use core_win32::{
    Fit, Look, MonitorWallpaper, SkinSettings, Spread, TaskbarStyle,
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
        if self.stage.monitors.len() > 1 {
            heading(ui, "Nos monitores");
            segmented(
                ui,
                &mut self.config.spread,
                &[
                    (Spread::Repeat, "Repetir"),
                    (Spread::Extend, "Estender"),
                    (Spread::Each, "Um em cada"),
                ],
            );
            match self.config.spread {
                Spread::Repeat => note(ui, "O mesmo wallpaper, inteiro, em cada monitor."),
                Spread::Extend => note(ui, "Um wallpaper só, atravessando todos os monitores."),
                Spread::Each => note(
                    ui,
                    "Escolha o monitor embaixo da prévia. Com vários vídeos, só um tem som.",
                ),
            };
            ui.add_space(10.0);
            if self.config.spread == Spread::Each {
                heading(ui, &format!("Monitor {}", self.stage.monitor + 1));
            }
        }

        let monitor = self.stage.monitor_id();
        let before = self.config.wallpaper_of(&monitor);
        let mut chosen = before.clone();
        let current = before.wallpaper_path.clone();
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
                self.config.remember(path.clone());
                chosen.wallpaper_path = Some(path);
            }
            if current.is_some() && theme::quiet_button(ui, "Remover").clicked() {
                chosen.wallpaper_path = None;
            }
        });
        note(ui, "Você também pode arrastar um arquivo para esta janela.");

        ui.add_space(10.0);
        heading(ui, "Ajuste à tela");
        segmented(
            ui,
            &mut chosen.fit,
            &[
                (Fit::Cover, "Preencher"),
                (Fit::Contain, "Inteiro"),
                (Fit::Stretch, "Esticar"),
            ],
        );
        // Som e pausa só existem para vídeos.
        if current.as_ref().is_some_and(|path| is_video(path)) {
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
            self.recent_grid(ui, &mut chosen);
        }
        if chosen != before {
            self.config.set_wallpaper_of(&monitor, chosen);
        }

        ui.add_space(10.0);
        self.lock_screen_section(ui, current);
    }

    fn lock_screen_section(&mut self, ui: &mut Ui, wallpaper: Option<PathBuf>) {
        heading(ui, "Tela de bloqueio");
        match self.lock_screen.clone() {
            Some(path) => {
                let width = ui.available_width();
                let size = vec2(width, width * 9.0 / 16.0);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                self.paint_thumbnail(ui, rect, &path, Fit::Cover, 6.0);
                if is_video(&path) {
                    note(ui, "O Windows não aceita vídeo aqui: fica uma imagem dele.");
                }
            }
            None => {
                note(
                    ui,
                    "Escolha um arquivo para trocar a tela de bloqueio ao aplicar.",
                );
            }
        }
        ui.horizontal_wrapped(|ui| {
            if wallpaper.is_some() && theme::button(ui, "Usar este wallpaper").clicked() {
                self.lock_screen = wallpaper;
            }
            if theme::button(ui, "Escolher outro").clicked()
                && let Some(path) = pick_file()
            {
                self.lock_screen = Some(path);
            }
            if self.lock_screen.is_some() && theme::quiet_button(ui, "Desistir").clicked() {
                self.lock_screen = None;
            }
        });
        if self.lock_screen.is_some() {
            note(
                ui,
                "Para voltar à de antes, use Configurações > Personalização > Tela de bloqueio.",
            );
        }
    }

    fn recent_grid(&mut self, ui: &mut Ui, chosen: &mut MonitorWallpaper) {
        let palette = Palette::of(ui.ctx());
        let width = (ui.available_width() - 8.0) / 2.0;
        let recent = self.config.recent.clone();
        for pair in recent.chunks(2) {
            ui.horizontal(|ui| {
                for path in pair {
                    let size = vec2(width, width * 9.0 / 16.0);
                    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                    self.paint_thumbnail(ui, rect, path, Fit::Cover, 6.0);
                    let selected = chosen.wallpaper_path.as_ref() == Some(path);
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
                        chosen.wallpaper_path = Some(path.clone());
                    }
                }
            });
        }
    }

    pub fn accept_dropped_file(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()));
        if let Some(path) = dropped {
            if is_image(&path) || is_video(&path) {
                self.config.remember(path.clone());
                let chosen = MonitorWallpaper {
                    wallpaper_path: Some(path),
                    ..self.shown_wallpaper()
                };
                let monitor = self.stage.monitor_id();
                self.config.set_wallpaper_of(&monitor, chosen);
                self.page = crate::Page::Wallpaper;
                self.message = None;
            } else {
                let text = "Esse arquivo não serve como wallpaper. Use um vídeo MP4 ou uma imagem.";
                self.message = Some((text.into(), true));
            }
        }
    }

    pub fn skins_page(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if theme::primary_button(ui, "Adicionar skin").clicked() {
                self.gallery.open = true;
            }
            if let Some(id) = self
                .selected_skin
                .clone()
                .filter(|_| !self.config.skins.is_empty())
                && theme::quiet_button(ui, "Tirar da tela").clicked()
            {
                self.config.skins.retain(|other| *other != id);
            }
        });
        ui.add_space(4.0);

        let on_screen = self.config.skins.clone();
        // Sempre há uma escolhida enquanto houver skins na tela.
        if !self
            .selected_skin
            .as_ref()
            .is_some_and(|id| on_screen.contains(id))
        {
            self.selected_skin = on_screen.last().cloned();
        }
        let Some(mut id) = self.selected_skin.clone() else {
            heading(ui, "Nenhuma skin na tela");
            note(ui, "Escolha uma na galeria ao lado para começar.");
            return;
        };
        row(ui, "Ajustando", |ui| {
            let width = ui.available_width() - 16.0;
            egui::ComboBox::from_id_salt("skin")
                .width(width)
                .selected_text(self.skin_name(&id))
                .show_ui(ui, |ui| {
                    for other in &on_screen {
                        let name = self.skin_name(other);
                        ui.selectable_value(&mut id, other.clone(), name);
                    }
                });
        });
        self.selected_skin = Some(id.clone());
        let warnings = self.skins.iter().find(|skin| skin.id == id);
        if let Some(warnings) = warnings
            .map(|skin| &skin.warnings)
            .filter(|w| !w.is_empty())
        {
            let text = RichText::new("Está incompleta: usa recursos que o Kitsune não tem")
                .small()
                .color(theme::ERROR);
            ui.label(text).on_hover_text(warnings.join("\n"));
        }
        ui.push_id(&id, |ui| self.customize(ui, &id));

        ui.add_space(10.0);
        let mut movable = !self.config.skins_locked;
        toggle_row(ui, &mut movable, "Mover na área de trabalho");
        self.config.skins_locked = !movable;
        if !movable {
            note(ui, "As skins estão fixas e os cliques passam por elas.");
        }
    }

    fn skin_name(&self, id: &str) -> String {
        let skin = self.skins.iter().find(|skin| skin.id == id);
        skin.map_or_else(|| id.to_owned(), |skin| skin.name.clone())
    }

    /// Ajustes de uma skin; tudo aparece na hora na prévia.
    fn customize(&mut self, ui: &mut Ui, id: &str) {
        let mut settings = self.config.settings_of(id);
        let before = settings.clone();

        self.paint_closeup(ui, id, &settings);
        segmented(
            ui,
            &mut settings.look,
            &[
                (Look::Full, "Completa"),
                (Look::NoBackground, "Sem fundo"),
                (Look::NumbersOnly, "Só números"),
            ],
        );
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
        });
        ui.add_space(10.0);
        heading(ui, "Mudar o desenho");
        note(
            ui,
            "Abra o arquivo, edite e salve: a prévia acompanha. Numa cópia, a original fica intacta.",
        );
        ui.horizontal(|ui| {
            if theme::button(ui, "Fazer uma cópia").clicked() {
                let copy = skin_library::duplicate(id, &self.skin_name(id));
                self.adopt(copy, settings.clone());
            }
            if theme::quiet_button(ui, "Abrir o arquivo").clicked() {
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

    pub fn open_with(&mut self, program: &str, path: std::io::Result<PathBuf>) {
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
