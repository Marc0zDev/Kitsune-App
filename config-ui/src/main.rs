//! Janela de configuração: edita o `config.json`, avisa o daemon e fecha.
#![windows_subsystem = "windows"]

use core_win32::{Config, Fit, TaskbarStyle, config::beside_exe, ipc};
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke};
use std::process::Command;

const ACCENT: Color32 = Color32::from_rgb(255, 122, 26);
const MUTED: Color32 = Color32::from_rgb(150, 150, 158);

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([460.0, 520.0])
            .with_resizable(false)
            .with_maximize_button(false),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Kitsune",
        options,
        Box::new(|cc| {
            apply_theme(&cc.egui_ctx);
            Ok(Box::new(ConfigApp::new()))
        }),
    )
}

struct ConfigApp {
    config: Config,
    /// Mensagem do rodapé e se ela é um erro.
    message: Option<(String, bool)>,
}

impl ConfigApp {
    fn new() -> Self {
        match Config::load() {
            Ok(config) => Self {
                config,
                message: None,
            },
            Err(e) => Self {
                config: Config::default(),
                message: Some((
                    format!("config.json inválido, mostrando o padrão: {e}"),
                    true,
                )),
            },
        }
    }

    fn apply(&mut self) -> bool {
        match save_and_notify(&self.config) {
            Ok(()) => {
                self.message = Some(("Configuração aplicada.".into(), false));
                true
            }
            Err(e) => {
                self.message = Some((format!("Não foi possível aplicar: {e}"), true));
                false
            }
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

impl eframe::App for ConfigApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let background = ui.visuals().panel_fill;
        egui::Frame::new()
            .fill(background)
            .inner_margin(24.0)
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.spacing_mut().item_spacing.y = 10.0;

                section(ui, "WALLPAPER");
                self.video_row(ui);
                ui.horizontal(|ui| {
                    ui.label("Ajuste");
                    let fit = &mut self.config.fit;
                    ui.selectable_value(fit, Fit::Cover, "Preencher");
                    ui.selectable_value(fit, Fit::Contain, "Inteiro");
                    ui.selectable_value(fit, Fit::Stretch, "Esticar");
                });
                ui.checkbox(&mut self.config.muted, "Sem som");
                ui.checkbox(
                    &mut self.config.pause_on_fullscreen,
                    "Pausar com app em tela cheia",
                );

                ui.add_space(14.0);
                section(ui, "BARRA DE TAREFAS");
                ui.horizontal(|ui| {
                    ui.label("Fundo");
                    let style = &mut self.config.taskbar_style;
                    ui.selectable_value(style, TaskbarStyle::Normal, "Padrão");
                    ui.selectable_value(style, TaskbarStyle::Transparent, "Transparente");
                    ui.selectable_value(style, TaskbarStyle::Blur, "Desfoque");
                    ui.selectable_value(style, TaskbarStyle::Acrylic, "Acrílico");
                });
                ui.horizontal(|ui| {
                    ui.label("Opacidade");
                    let mut percent = (self.config.taskbar_opacity as f32 / 2.55).round() as u8;
                    // Mínimo de 20% para a barra nunca sumir.
                    let slider = egui::Slider::new(&mut percent, 20..=100).suffix("%");
                    if ui.add(slider).changed() {
                        self.config.taskbar_opacity = (percent as f32 * 2.55).round() as u8;
                    }
                });
                ui.label(
                    RichText::new("A opacidade vale para a barra inteira, com os ícones.")
                        .small()
                        .color(MUTED),
                );

                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    let primary = egui::Button::new(
                        RichText::new("Aplicar e fechar")
                            .color(Color32::BLACK)
                            .strong(),
                    )
                    .fill(ACCENT)
                    .min_size([150.0, 34.0].into());
                    if ui.add(primary).clicked() && self.apply() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui
                        .add(egui::Button::new("Aplicar").min_size([90.0, 34.0].into()))
                        .clicked()
                    {
                        self.apply();
                    }
                });
                if let Some((text, is_error)) = &self.message {
                    let color = if *is_error {
                        ui.visuals().error_fg_color
                    } else {
                        MUTED
                    };
                    ui.label(RichText::new(text).color(color));
                }
            });
    }
}

impl ConfigApp {
    fn video_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Escolher vídeo…").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Vídeo", &["mp4", "m4v", "mov", "wmv"])
                    .pick_file()
            {
                self.config.video_path = Some(path);
            }
            if self.config.video_path.is_some() && ui.button("Remover").clicked() {
                self.config.video_path = None;
            }
        });
        let text = match &self.config.video_path {
            Some(path) => path.display().to_string(),
            None => "Nenhum vídeo: o papel de parede do Windows continua.".into(),
        };
        ui.add(egui::Label::new(RichText::new(text).monospace().color(MUTED)).truncate());
    }
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).monospace().strong().color(ACCENT));
    ui.separator();
}

fn apply_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.panel_fill = Color32::from_rgb(18, 18, 20);
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0, Color32::BLACK);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            w.corner_radius = CornerRadius::same(2);
        }
        style.spacing.button_padding = [10.0, 6.0].into();
    });
}
