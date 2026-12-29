//! Conteúdo de cada aba.

use crate::{
    ConfigApp,
    theme::{self, card, segmented, title, toggle_row},
    thumbnails::Thumbnail,
};
use core_win32::{
    Fit, TaskbarStyle,
    config::{IMAGE_EXTENSIONS, VIDEO_EXTENSIONS, is_image, is_video},
    skin_library,
};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

impl ConfigApp {
    pub fn wallpaper_page(&mut self, ui: &mut Ui) {
        title(
            ui,
            "Wallpaper",
            "Escolha um vídeo ou uma imagem, ou arraste o arquivo para cá.",
        );

        let current = self.config.wallpaper_path.clone();
        let width = ui.available_width().min(560.0);
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, width * 9.0 / 16.0), Sense::click());
        self.paint_preview(ui, rect, current.as_deref(), self.config.fit, 10.0);
        let mut choose = response.on_hover_cursor(CursorIcon::PointingHand).clicked();

        ui.horizontal(|ui| {
            choose |= theme::primary_button(ui, "Escolher arquivo…").clicked();
            if current.is_some() && theme::button(ui, "Remover").clicked() {
                self.config.wallpaper_path = None;
            }
            if let Some(name) = current.as_ref().and_then(|p| p.file_name()) {
                let name = RichText::new(name.to_string_lossy()).color(theme::MUTED);
                ui.add(egui::Label::new(name).truncate());
            }
        });
        if choose && let Some(path) = pick_file() {
            self.config.set_wallpaper(path);
        }

        self.recent_row(ui);

        card(ui, |ui| {
            ui.label("Ajuste à tela");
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
            if !current.is_some_and(|path| is_image(&path)) {
                ui.add_space(4.0);
                toggle_row(ui, &mut self.config.muted, "Sem som", "");
                toggle_row(
                    ui,
                    &mut self.config.pause_on_fullscreen,
                    "Pausar com app em tela cheia",
                    "Libera a placa de vídeo para jogos e filmes.",
                );
            }
        });
    }

    fn recent_row(&mut self, ui: &mut Ui) {
        if self.config.recent.is_empty() {
            return;
        }
        ui.add_space(4.0);
        ui.label(RichText::new("Recentes").color(theme::MUTED));
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            for path in self.config.recent.clone() {
                let (rect, response) = ui.allocate_exact_size(vec2(128.0, 72.0), Sense::click());
                self.paint_preview(ui, rect, Some(&path), Fit::Cover, 6.0);
                let selected = self.config.wallpaper_path.as_ref() == Some(&path);
                if selected || response.hovered() {
                    let color = if selected {
                        theme::ACCENT
                    } else {
                        theme::MUTED
                    };
                    ui.painter().rect_stroke(
                        rect,
                        6.0,
                        Stroke::new(2.0, color),
                        StrokeKind::Inside,
                    );
                }
                let response = response
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(path.display().to_string());
                if response.clicked() {
                    chosen = Some(path);
                }
            }
        });
        // Sem reordenar: a lista não pode pular debaixo do cursor.
        if chosen.is_some() {
            self.config.wallpaper_path = chosen;
        }
        ui.add_space(4.0);
    }

    /// Miniatura já no enquadramento escolhido, ou um texto explicando a falta dela.
    fn paint_preview(&mut self, ui: &Ui, rect: Rect, path: Option<&Path>, fit: Fit, radius: f32) {
        let painter = ui.painter();
        painter.rect_filled(
            rect,
            radius,
            if path.is_some() {
                Color32::BLACK
            } else {
                theme::CARD
            },
        );
        let text = match path.map(|p| self.thumbnails.get(p)) {
            None => "Nenhum wallpaper escolhido.\nO papel de parede do Windows continua.",
            Some(Thumbnail::Loading) => "Carregando…",
            Some(Thumbnail::Failed) => "Sem prévia",
            Some(Thumbnail::Ready(texture)) => {
                let size = texture.resolution_vec2();
                let ratio = (size.x / size.y) / rect.aspect_ratio();
                let mut uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                let mut target = rect;
                match fit {
                    Fit::Stretch => {}
                    Fit::Cover if ratio > 1.0 => uv = scale_x(uv, 1.0 / ratio),
                    Fit::Cover => uv = scale_y(uv, ratio),
                    Fit::Contain if ratio > 1.0 => target = scale_y(rect, 1.0 / ratio),
                    Fit::Contain => target = scale_x(rect, ratio),
                }
                egui::Image::new((texture.id(), target.size()))
                    .uv(uv)
                    .corner_radius(if target == rect { radius } else { 0.0 })
                    .paint_at(ui, target);
                return;
            }
        };
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(13.0),
            theme::MUTED,
        );
    }

    pub fn accept_dropped_file(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()));
        if let Some(path) = dropped {
            if is_image(&path) || is_video(&path) {
                self.config.set_wallpaper(path);
                self.page = crate::Page::Wallpaper;
                self.message = None;
            } else {
                self.message = Some(("Esse tipo de arquivo não é suportado.".into(), true));
            }
        }
    }

    pub fn skins_page(&mut self, ui: &mut Ui) {
        title(
            ui,
            "Skins",
            "Widgets na área de trabalho, no formato .ini do Rainmeter.",
        );

        ui.horizontal(|ui| {
            if theme::button(ui, "Abrir pasta de skins").clicked()
                && let Err(e) = open_skins_folder()
            {
                self.message = Some((format!("Não foi possível abrir a pasta: {e}"), true));
            }
            if theme::button(ui, "Atualizar lista").clicked() {
                self.refresh_skins();
            }
        });

        card(ui, |ui| {
            let mut movable = !self.config.skins_locked;
            toggle_row(
                ui,
                &mut movable,
                "Mover com o mouse",
                "Desligado, as skins ficam fixas e os cliques passam por elas.",
            );
            self.config.skins_locked = !movable;
            ui.horizontal(|ui| {
                ui.label("Tamanho");
                ui.add(egui::Slider::new(&mut self.config.skins_scale, 50..=200).suffix("%"));
            });
        });

        for skin in &self.skins {
            card(ui, |ui| {
                let was_on = self.config.skins.contains(&skin.id);
                let mut on = was_on;
                let author = skin.author.as_ref().map(|a| format!("por {a}"));
                let details: Vec<_> = skin
                    .information
                    .iter()
                    .chain(author.iter())
                    .map(String::as_str)
                    .collect();
                toggle_row(ui, &mut on, &skin.name, &details.join("  •  "));
                if !skin.warnings.is_empty() {
                    let text = format!(
                        "Vai aparecer incompleta: {} não suportado(s).",
                        skin.warnings.len()
                    );
                    ui.label(RichText::new(text).small().color(theme::ERROR))
                        .on_hover_text(skin.warnings.join("\n"));
                }
                if on && !was_on {
                    self.config.skins.push(skin.id.clone());
                } else if was_on && !on {
                    self.config.skins.retain(|id| *id != skin.id);
                }
            });
        }
        if self.skins.is_empty() {
            ui.label(RichText::new("Nenhuma skin encontrada na pasta.").color(theme::MUTED));
        }
    }

    pub fn taskbar_page(&mut self, ui: &mut Ui) {
        title(
            ui,
            "Barra de tarefas",
            "Muda a barra enquanto o Kitsune estiver aberto.",
        );
        card(ui, |ui| {
            ui.label("Fundo");
            segmented(
                ui,
                &mut self.config.taskbar_style,
                &[
                    (TaskbarStyle::Normal, "Padrão"),
                    (TaskbarStyle::Transparent, "Transparente"),
                    (TaskbarStyle::Blur, "Desfoque"),
                    (TaskbarStyle::Acrylic, "Acrílico"),
                ],
            );
            let note = "Versões recentes do Windows 11 podem ignorar esta opção.";
            ui.label(RichText::new(note).small().color(theme::MUTED));
        });
        card(ui, |ui| {
            ui.label("Opacidade");
            let mut percent = (f32::from(self.config.taskbar_opacity) / 2.55).round() as u8;
            // Mínimo de 20% para a barra nunca sumir.
            if ui
                .add(egui::Slider::new(&mut percent, 20..=100).suffix("%"))
                .changed()
            {
                self.config.taskbar_opacity = (f32::from(percent) * 2.55).round() as u8;
            }
            let note = "Vale para a barra inteira, com os ícones.";
            ui.label(RichText::new(note).small().color(theme::MUTED));
        });
    }
}

fn scale_x(rect: Rect, factor: f32) -> Rect {
    Rect::from_center_size(rect.center(), vec2(rect.width() * factor, rect.height()))
}

fn scale_y(rect: Rect, factor: f32) -> Rect {
    Rect::from_center_size(rect.center(), vec2(rect.width(), rect.height() * factor))
}

fn pick_file() -> Option<PathBuf> {
    let all: Vec<_> = VIDEO_EXTENSIONS.iter().chain(&IMAGE_EXTENSIONS).collect();
    rfd::FileDialog::new()
        .add_filter("Vídeos e imagens", &all)
        .add_filter("Vídeos", &VIDEO_EXTENSIONS)
        .add_filter("Imagens", &IMAGE_EXTENSIONS)
        .pick_file()
}

fn open_skins_folder() -> std::io::Result<()> {
    Command::new("explorer.exe")
        .arg(skin_library::ensure_folder()?)
        .spawn()
        .map(|_| ())
}
