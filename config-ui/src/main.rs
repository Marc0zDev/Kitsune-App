//! Janela de configuração: edita o `config.json`, avisa o daemon e fecha.
#![windows_subsystem = "windows"]

mod gallery;
mod lock_screen;
mod pages;
mod stage;
mod theme;
mod thumbnails;
mod update;

use core_win32::{
    Config, MonitorWallpaper,
    config::beside_exe,
    desktop, icon, ipc,
    skin_library::{self, Positions},
};
use eframe::egui::{self, RichText};
use gallery::Gallery;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use stage::Stage;
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};
use theme::Palette;
use thumbnails::{Thumbnail, Thumbnails};
use update::{State, Updater};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1140.0, 720.0])
            .with_min_inner_size([860.0, 540.0])
            .with_icon(egui::IconData {
                rgba: icon::FACE.to_vec(),
                width: icon::FACE_SIZE,
                height: icon::FACE_SIZE,
            }),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Kitsune",
        options,
        Box::new(|cc| Ok(Box::new(ConfigApp::new(&cc.egui_ctx)))),
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Wallpaper,
    Skins,
    Taskbar,
}

struct ConfigApp {
    config: Config,
    /// Como está no disco, para saber se há algo a aplicar.
    saved: Config,
    /// Escolhida para a tela de bloqueio e ainda não aplicada. Não vai para o `config.json`:
    /// o Windows guarda a imagem, e ela pode ser trocada fora daqui.
    lock_screen: Option<PathBuf>,
    page: Page,
    stage: Stage,
    logo: egui::TextureHandle,
    thumbnails: Thumbnails,
    windows_wallpaper: Option<PathBuf>,
    skins: Vec<skin_library::Entry>,
    selected_skin: Option<String>,
    gallery: Gallery,
    mood: Mood,
    updater: Updater,
    /// Mensagem do rodapé e se ela é um erro.
    message: Option<(String, bool)>,
}

/// Transição da paleta quando o wallpaper muda.
struct Mood {
    from: Palette,
    to: Palette,
    start: Instant,
    animated: bool,
    /// Última paleta aplicada.
    shown: Option<Palette>,
}

const MOOD_SECONDS: f32 = 0.45;

impl ConfigApp {
    fn new(ctx: &egui::Context) -> Self {
        let (mut config, message) = match Config::load() {
            Ok(config) => (config, None),
            Err(e) => {
                let text = format!("config.json inválido, mostrando o padrão: {e}");
                (Config::default(), Some((text, true)))
            }
        };
        // Configurações antigas não guardavam os recentes.
        if config.recent.is_empty() {
            config.recent.extend(config.wallpaper_path.clone());
        }
        let stage = Stage::new();
        theme::setup(ctx, &stage.skin_fonts);
        let palette = Palette::new(None);
        let mut app = Self {
            saved: config.clone(),
            config,
            lock_screen: None,
            page: Page::Wallpaper,
            stage,
            logo: load_logo(ctx),
            thumbnails: Thumbnails::new(ctx.clone()),
            windows_wallpaper: desktop::windows_wallpaper(),
            skins: Vec::new(),
            selected_skin: None,
            gallery: Gallery::default(),
            mood: Mood {
                from: palette,
                to: palette,
                start: Instant::now(),
                animated: desktop::animations_enabled(),
                shown: None,
            },
            updater: Updater::new(ctx.clone()),
            message,
        };
        app.refresh_skins();
        app
    }

    fn refresh_skins(&mut self) {
        match skin_library::list() {
            Ok(skins) => self.skins = skins,
            Err(e) => self.message = Some((format!("Pasta de skins: {e}"), true)),
        }
    }

    fn has_changes(&self) -> bool {
        self.config != self.saved || !self.stage.moved.is_empty() || self.lock_screen.is_some()
    }

    fn apply(&mut self) -> bool {
        let lock_screen = self.lock_screen.as_deref();
        match save_and_notify(&self.config, &self.stage.moved, lock_screen) {
            Ok(()) => {
                self.lock_screen = None;
                self.saved = self.config.clone();
                self.stage.applied();
                self.message = Some(("Aplicado.".into(), false));
                true
            }
            Err(e) => {
                self.message = Some((format!("Não foi possível aplicar: {e}"), true));
                false
            }
        }
    }

    /// Wallpaper do monitor mostrado na prévia.
    fn shown_wallpaper(&self) -> MonitorWallpaper {
        self.config.wallpaper_of(&self.stage.monitor_id())
    }

    /// Leva a paleta em direção à cor do wallpaper mostrado.
    fn update_mood(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let shown = self.shown_wallpaper().wallpaper_path;
        let target = match shown.or_else(|| self.windows_wallpaper.clone()) {
            None => Palette::new(None),
            Some(path) => match self.thumbnails.get(&path) {
                Thumbnail::Loading => self.mood.to,
                Thumbnail::Failed => Palette::new(None),
                Thumbnail::Ready(_, tint) => Palette::new(Some(tint.unwrap_or(theme::BONE))),
            },
        };
        let mood = &mut self.mood;
        if target != mood.to {
            mood.from = mood.shown.unwrap_or(mood.to);
            mood.to = target;
            mood.start = Instant::now();
        }
        let mut t = mood.start.elapsed().as_secs_f32() / MOOD_SECONDS;
        if t >= 1.0 || !mood.animated {
            t = 1.0;
        } else {
            ctx.request_repaint();
        }
        let palette = mood.from.lerp(&mood.to, 1.0 - (1.0 - t).powi(3));
        if mood.shown != Some(palette) {
            mood.shown = Some(palette);
            palette.apply(ctx);
            if let Ok(handle) = frame.window_handle()
                && let RawWindowHandle::Win32(handle) = handle.as_raw()
            {
                let [r, g, b, _] = palette.ground.to_array();
                desktop::set_caption_color(handle.hwnd.get(), [r, g, b]);
            }
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.image((self.logo.id(), egui::vec2(32.0, 32.0)));
            ui.label(RichText::new("Kitsune").font(theme::title_font(22.0)));
            ui.add_space(8.0);
            self.update_button(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (page, label) in [
                    (Page::Taskbar, "Barra de tarefas"),
                    (Page::Skins, "Skins"),
                    (Page::Wallpaper, "Wallpaper"),
                ] {
                    if theme::tab(ui, self.page == page, label).clicked() {
                        self.page = page;
                    }
                }
            });
        });
    }

    fn update_button(&mut self, ui: &mut egui::Ui) {
        match self.updater.state.clone() {
            State::Idle => {}
            State::Available(version) => {
                let button = theme::button(ui, &format!("Atualizar para {version}"));
                if button
                    .on_hover_text("Baixa, instala e abre o Kitsune de novo")
                    .clicked()
                {
                    self.updater.download(version);
                }
            }
            State::Downloading => {
                theme::note(ui, "Baixando a atualização…");
            }
            State::Ready(_) => {
                theme::note(ui, "Aplique ou descarte as mudanças para atualizar.");
            }
        }
    }

    /// Instala assim que o download termina e não há nada que se perderia ao fechar.
    fn advance_update(&mut self, ctx: &egui::Context) {
        if let Some(error) = self.updater.poll() {
            self.message = Some((error, true));
        }
        if let State::Ready(setup) = &self.updater.state
            && !self.has_changes()
        {
            match update::install(setup) {
                Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Err(e) => {
                    self.message = Some((format!("Não foi possível atualizar: {e}"), true));
                }
            }
            self.updater.state = State::Idle;
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::primary_button(ui, "Aplicar e fechar").clicked() && self.apply() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if theme::button(ui, "Aplicar").clicked() {
                self.apply();
            }
            let changed = self.has_changes();
            if changed && theme::quiet_button(ui, "Descartar").clicked() {
                self.config = self.saved.clone();
                self.lock_screen = None;
                self.stage.moved.clear();
                self.message = None;
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let muted = Palette::of(ui.ctx()).muted;
                let (text, color) = match &self.message {
                    Some((text, true)) => (text.as_str(), theme::ERROR),
                    _ if changed => ("Por enquanto, só na prévia.", muted),
                    Some((text, false)) => (text.as_str(), muted),
                    None => return,
                };
                ui.add(egui::Label::new(RichText::new(text).color(color)).truncate());
            });
        });
    }
}

fn load_logo(ctx: &egui::Context) -> egui::TextureHandle {
    let image = egui::ColorImage::from_rgba_unmultiplied([icon::FACE_SIZE as usize; 2], icon::FACE);
    // Mipmaps, porque aparece bem menor do que é.
    let options = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
    ctx.load_texture("logo", image, options)
}

impl eframe::App for ConfigApp {
    /// Roda mesmo com a janela minimizada, para o download não ficar parado no fim.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.advance_update(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.accept_dropped_file(ui.ctx());
        self.update_mood(ui.ctx(), frame);
        let palette = Palette::of(ui.ctx());
        let before = self.config.clone();
        // Aparece atrás dos cantos arredondados do painel.
        ui.painter().rect_filled(ui.max_rect(), 0.0, palette.ground);
        let bar = egui::Frame::new()
            .fill(palette.ground)
            .inner_margin(egui::Margin::symmetric(24, 0));

        egui::Panel::top("header")
            .exact_size(58.0)
            .show_separator_line(false)
            .frame(bar)
            .show(ui, |ui| self.header(ui));
        egui::Panel::bottom("footer")
            .exact_size(60.0)
            .show_separator_line(false)
            .frame(bar)
            .show(ui, |ui| self.footer(ui));
        egui::Panel::right("controls")
            .exact_size(350.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(palette.panel)
                    .corner_radius(egui::CornerRadius {
                        nw: 14,
                        sw: 14,
                        ..Default::default()
                    })
                    .inner_margin(egui::Margin {
                        left: 20,
                        right: 12,
                        top: 18,
                        bottom: 12,
                    }),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(self.page as u8)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        // Espaço para a barra de rolagem não cobrir os controles.
                        ui.set_max_width(ui.available_width() - 10.0);
                        match self.page {
                            Page::Wallpaper => self.wallpaper_page(ui),
                            Page::Skins => self.skins_page(ui),
                            Page::Taskbar => self.taskbar_page(ui),
                        }
                    });
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(palette.ground)
                    .inner_margin(egui::Margin {
                        left: 24,
                        right: 24,
                        top: 4,
                        bottom: 4,
                    }),
            )
            .show(ui, |ui| {
                let choosing = self.gallery.open || self.config.skins.is_empty();
                if self.page == Page::Skins && choosing {
                    self.show_gallery(ui);
                } else {
                    self.show_stage(ui);
                }
            });

        // Um "Aplicado." antigo não vale mais depois de uma mudança.
        if self.config != before && self.message.as_ref().is_some_and(|(_, is_error)| !is_error) {
            self.message = None;
        }
    }
}

fn save_and_notify(
    config: &Config,
    moved: &Positions,
    lock_screen: Option<&Path>,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = lock_screen {
        lock_screen::set(path).map_err(|e| format!("tela de bloqueio: {e}"))?;
    }
    config.save()?;
    skin_library::save_positions(moved)?;
    if !ipc::notify_reload()? {
        let daemon = beside_exe("wallpaper-daemon.exe")?;
        Command::new(&daemon)
            .spawn()
            .map_err(|e| format!("{}: {e}", daemon.display()))?;
    }
    Ok(())
}
