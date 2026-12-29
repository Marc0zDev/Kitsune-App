//! Janela de configuração: edita o `config.json`, avisa o daemon e fecha.
#![windows_subsystem = "windows"]

mod pages;
mod theme;
mod thumbnails;

use core_win32::{Config, config::beside_exe, icon, ipc, skin_library};
use eframe::egui::{self, RichText};
use std::process::Command;
use thumbnails::Thumbnails;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 640.0])
            .with_min_inner_size([720.0, 480.0])
            .with_icon(egui::IconData {
                rgba: icon::rgba(64),
                width: 64,
                height: 64,
            }),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Kitsune",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(ConfigApp::new(&cc.egui_ctx)))
        }),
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
    page: Page,
    logo: egui::TextureHandle,
    thumbnails: Thumbnails,
    skins: Vec<skin_library::Entry>,
    /// Mensagem do rodapé e se ela é um erro.
    message: Option<(String, bool)>,
}

impl ConfigApp {
    fn new(ctx: &egui::Context) -> Self {
        let (config, message) = match Config::load() {
            Ok(config) => (config, None),
            Err(e) => {
                let text = format!("config.json inválido, mostrando o padrão: {e}");
                (Config::default(), Some((text, true)))
            }
        };
        let logo = egui::ColorImage::from_rgba_unmultiplied([96, 96], &icon::rgba(96));
        let mut app = Self {
            saved: config.clone(),
            config,
            page: Page::Wallpaper,
            logo: ctx.load_texture("logo", logo, egui::TextureOptions::LINEAR),
            thumbnails: Thumbnails::new(ctx.clone()),
            skins: Vec::new(),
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

    fn apply(&mut self) -> bool {
        match save_and_notify(&self.config) {
            Ok(()) => {
                self.saved = self.config.clone();
                self.message = Some(("Aplicado.".into(), false));
                true
            }
            Err(e) => {
                self.message = Some((format!("Não foi possível aplicar: {e}"), true));
                false
            }
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.image((self.logo.id(), egui::vec2(36.0, 36.0)));
            ui.label(
                RichText::new("Kitsune")
                    .size(20.0)
                    .strong()
                    .color(theme::TEXT),
            );
        });
        ui.add_space(20.0);
        for (page, label) in [
            (Page::Wallpaper, "Wallpaper"),
            (Page::Skins, "Skins"),
            (Page::Taskbar, "Barra de tarefas"),
        ] {
            if theme::nav_item(ui, self.page == page, label).clicked() {
                self.page = page;
            }
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            if let Some((text, is_error)) = &self.message {
                let color = if *is_error {
                    theme::ERROR
                } else {
                    theme::MUTED
                };
                ui.add(egui::Label::new(RichText::new(text).color(color)).truncate());
            } else if self.config != self.saved {
                ui.label(RichText::new("Há mudanças não aplicadas.").color(theme::MUTED));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::primary_button(ui, "Aplicar e fechar").clicked() && self.apply() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if theme::button(ui, "Aplicar").clicked() {
                    self.apply();
                }
            });
        });
    }
}

impl eframe::App for ConfigApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.accept_dropped_file(ui.ctx());
        let before = self.config.clone();

        egui::Panel::left("sidebar")
            .exact_size(190.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(theme::SIDEBAR).inner_margin(16.0))
            .show(ui, |ui| self.sidebar(ui));
        egui::Panel::bottom("footer")
            .exact_size(64.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDEBAR)
                    .inner_margin(egui::Margin::symmetric(24, 0)),
            )
            .show(ui, |ui| self.footer(ui));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BACKGROUND)
                    .inner_margin(24.0),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| match self.page {
                        Page::Wallpaper => self.wallpaper_page(ui),
                        Page::Skins => self.skins_page(ui),
                        Page::Taskbar => self.taskbar_page(ui),
                    });
            });

        // Um "Aplicado." antigo não vale mais depois de uma mudança.
        if self.config != before && self.message.as_ref().is_some_and(|(_, is_error)| !is_error) {
            self.message = None;
        }
    }
}

fn save_and_notify(config: &Config) -> Result<(), Box<dyn std::error::Error>> {
    config.save()?;
    if !ipc::notify_reload()? {
        let daemon = beside_exe("wallpaper-daemon.exe")?;
        Command::new(&daemon)
            .spawn()
            .map_err(|e| format!("{}: {e}", daemon.display()))?;
    }
    Ok(())
}
