//! O palco: um monitor em miniatura com o wallpaper, as skins ao vivo e a barra de tarefas,
//! do jeito que vão ficar depois de aplicar.

use crate::{
    ConfigApp, Page,
    theme::{Palette, segmented},
    thumbnails::Thumbnail,
};
use core_win32::{
    Config, Fit, SkinSettings, Spread, TaskbarStyle,
    desktop::{self, Monitor},
    skin::{Skin, Variable},
    skin_library::{self, Positions},
};
use eframe::egui::{
    self, Align2, Color32, ColorImage, CursorIcon, EventFilter, FontId, Id, Key, Rect, Sense,
    Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};
use skin_render::{Graphics, SkinView};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

pub struct Stage {
    /// `None` se o Direct2D falhar; a prévia segue sem as skins.
    graphics: Option<Graphics>,
    pub fonts: Vec<String>,
    /// Nome e arquivo das fontes que vêm com as skins.
    pub skin_fonts: Vec<(String, PathBuf)>,
    pub monitors: Vec<Monitor>,
    pub monitor: usize,
    skins: HashMap<String, Actor>,
    /// Como estão na área de trabalho agora.
    positions: Positions,
    /// Arrastadas aqui e ainda não aplicadas.
    pub moved: Positions,
    drag_start: [i32; 2],
    next_refresh: Instant,
}

/// Uma skin carregada na prévia.
struct Actor {
    settings: SkinSettings,
    /// `None` se o arquivo não abrir.
    view: Option<SkinView>,
    texture: Option<TextureHandle>,
    /// Escala em que a textura foi desenhada.
    drawn_scale: f32,
    next_update: Instant,
    /// Data do arquivo, para acompanhar quem está editando a skin.
    modified: Option<SystemTime>,
}

impl Stage {
    pub fn new() -> Self {
        let _ = skin_library::ensure_folder();
        let mut stage = Self {
            graphics: Graphics::new().ok(),
            fonts: Vec::new(),
            skin_fonts: Vec::new(),
            monitors: desktop::monitors(),
            monitor: 0,
            skins: HashMap::new(),
            positions: skin_library::load_positions(),
            moved: Positions::new(),
            drag_start: [0, 0],
            next_refresh: Instant::now(),
        };
        stage.load_fonts();
        stage
    }

    fn load_fonts(&mut self) {
        if let Some(graphics) = &mut self.graphics {
            let loaded = graphics.load_fonts(&skin_library::font_files());
            self.skin_fonts = loaded.unwrap_or_default();
            self.fonts = graphics.font_families().unwrap_or_default();
        }
    }

    /// Relê os arquivos, para mostrar edições feitas fora do app.
    pub fn reload_files(&mut self) {
        self.skins.clear();
        self.load_fonts();
    }

    /// O que foi movido aqui passou a ser a posição de verdade.
    pub fn applied(&mut self) {
        self.positions.append(&mut self.moved);
        // Dá tempo ao daemon de recriar as skins antes da próxima leitura.
        self.next_refresh = Instant::now() + Duration::from_secs(2);
        self.reload_files();
    }

    pub fn current_monitor(&self) -> Option<Monitor> {
        self.monitors.get(self.monitor).cloned()
    }

    pub fn monitor_id(&self) -> String {
        self.current_monitor().map_or_else(String::new, |m| m.id)
    }

    pub fn variables(&self, id: &str) -> Vec<Variable> {
        let view = self.skins.get(id).and_then(|actor| actor.view.as_ref());
        view.map_or_else(Vec::new, |view| view.skin.variables.clone())
    }

    /// Se a skin está fora do monitor mostrado.
    pub fn is_elsewhere(&self, id: &str) -> bool {
        let position = self.moved.get(id).or(self.positions.get(id));
        match (position, self.current_monitor()) {
            (Some(at), Some(monitor)) => !contains(&monitor, *at),
            _ => false,
        }
    }

    pub fn bring_here(&mut self, id: &str) {
        if let Some(monitor) = self.current_monitor() {
            self.moved
                .insert(id.into(), skin_library::first_position(&monitor));
        }
    }

    /// Põe uma skin nova no meio do monitor mostrado; as que já tiveram lugar voltam para ele.
    pub fn place_new(&mut self, id: &str, scale: u32) {
        let Some(monitor) = self.current_monitor() else {
            return;
        };
        let known = self.moved.get(id).or(self.positions.get(id));
        if known.is_some_and(|at| contains(&monitor, *at)) {
            return;
        }
        let gallery = format!("galeria:{id}");
        let size = self.natural_size(&gallery).unwrap_or(vec2(300.0, 160.0)) * scale as f32 / 100.0;
        // Um degrau por skin, para uma não cobrir a outra por completo.
        let step = 24 * (self.moved.len() % 6) as i32;
        let r = monitor.work;
        self.moved.insert(
            id.into(),
            [
                ((r.left + r.right - size.x as i32) / 2 + step).max(r.left),
                ((r.top + r.bottom - size.y as i32) / 2 + step).max(r.top),
            ],
        );
    }

    /// Tamanho da skin em 100%, depois de desenhada uma vez.
    fn natural_size(&self, key: &str) -> Option<Vec2> {
        let actor = self.skins.get(key)?;
        Some(actor.texture.as_ref()?.resolution_vec2() / actor.drawn_scale)
    }

    /// Desenha a skin no centro de `rect`, no maior tamanho que couber.
    pub fn paint_fitted(
        &mut self,
        ui: &Ui,
        key: &str,
        id: &str,
        settings: &SkinSettings,
        rect: Rect,
        max_zoom: f32,
    ) {
        if self.natural_size(key).is_none() {
            self.prepare(ui.ctx(), key, id, settings, 1.0);
        }
        let Some(natural) = self.natural_size(key) else {
            return;
        };
        let zoom = fit_zoom(natural, rect, max_zoom);
        let pixels = ui.ctx().pixels_per_point();
        self.prepare(ui.ctx(), key, id, settings, zoom * pixels);
        if let Some(texture) = self.skins.get(key).and_then(|a| a.texture.as_ref()) {
            let opacity = settings.opacity.clamp(10, 100) * 255 / 100;
            ui.painter().image(
                texture.id(),
                Rect::from_center_size(rect.center(), texture.resolution_vec2() / pixels),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::from_white_alpha(opacity as u8),
            );
        }
    }

    /// Acompanha o que muda fora do app: skins arrastadas na área de trabalho e monitores.
    fn refresh(&mut self) {
        if self.next_refresh <= Instant::now() {
            self.next_refresh = Instant::now() + Duration::from_secs(1);
            self.positions = skin_library::load_positions();
            let monitors = desktop::monitors();
            if monitors != self.monitors {
                self.monitors = monitors;
                self.monitor = 0;
            }
        }
    }

    /// Carrega e desenha a skin se algo mudou.
    fn prepare(
        &mut self,
        ctx: &egui::Context,
        key: &str,
        id: &str,
        settings: &SkinSettings,
        scale: f32,
    ) {
        let Some(graphics) = &self.graphics else {
            return;
        };
        let now = Instant::now();
        let load = || {
            skin_library::path_of(id)
                .and_then(|path| Skin::load(&path, settings))
                .ok()
        };
        let actor = self.skins.entry(key.into()).or_insert_with(|| Actor {
            settings: settings.clone(),
            view: load().and_then(|skin| SkinView::new(graphics, skin).ok()),
            texture: None,
            drawn_scale: 0.0,
            next_update: now + Duration::from_millis(400),
            modified: modified(id),
        });
        let mut dirty = actor.texture.is_none() || actor.drawn_scale != scale;
        let tick = actor.next_update <= now;
        let saved = if tick { modified(id) } else { actor.modified };
        if actor.settings != *settings || actor.modified != saved {
            actor.modified = saved;
            if let (Some(view), Some(skin)) = (&mut actor.view, load()) {
                view.replace_skin(skin);
            }
            actor.settings = settings.clone();
            dirty = true;
        }
        let Some(view) = &mut actor.view else {
            return;
        };
        if tick {
            actor.next_update = now + Duration::from_millis(view.skin.update_ms.max(250));
            view.sample();
            dirty = true;
        }
        ctx.request_repaint_after(actor.next_update.saturating_duration_since(now));
        if !dirty {
            return;
        }
        let Ok(canvas) = view.draw(graphics, scale, false) else {
            return;
        };
        let size = canvas.size();
        let size = [size.cx as usize, size.cy as usize];
        let image = ColorImage::from_rgba_premultiplied(size, &canvas.to_rgba());
        actor.drawn_scale = scale;
        match &mut actor.texture {
            Some(texture) => texture.set(image, TextureOptions::LINEAR),
            None => actor.texture = Some(ctx.load_texture(key, image, TextureOptions::LINEAR)),
        }
    }

    /// Posição de cada skin ativa, com a mesma regra do daemon para as que ainda não têm uma.
    fn layout(&self, config: &Config, zoom: f32) -> Vec<(String, [i32; 2])> {
        let mut next = self
            .monitors
            .first()
            .map_or([40, 40], skin_library::first_position);
        let on_screen = |at: &[i32; 2]| {
            let inside = [at[0] + 20, at[1] + 20];
            self.monitors.iter().any(|m| contains(m, inside))
        };
        let mut list = Vec::new();
        for id in &config.skins {
            let known = self.moved.get(id).or(self.positions.get(id));
            let at = known.copied().filter(on_screen).unwrap_or(next);
            if at == next {
                let texture = self.skins.get(id).and_then(|a| a.texture.as_ref());
                next[1] += texture.map_or(0, |t| (t.resolution()[1] as f32 / zoom) as i32) + 16;
            }
            list.push((id.clone(), at));
        }
        list
    }
}

fn modified(id: &str) -> Option<SystemTime> {
    let path = skin_library::path_of(id).ok()?;
    std::fs::metadata(path).ok()?.modified().ok()
}

fn contains(monitor: &Monitor, [x, y]: [i32; 2]) -> bool {
    let r = monitor.rect;
    (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
}

impl ConfigApp {
    pub fn show_stage(&mut self, ui: &mut Ui) {
        self.stage.refresh();
        let Some(monitor) = self.stage.current_monitor() else {
            return;
        };
        let palette = Palette::of(ui.ctx());
        let several = self.stage.monitors.len() > 1;
        let area = ui.available_size() - vec2(0.0, if several { 48.0 } else { 0.0 });
        let real = vec2(
            (monitor.rect.right - monitor.rect.left) as f32,
            (monitor.rect.bottom - monitor.rect.top) as f32,
        );
        let points_per_pixel = (area.x / real.x).min(area.y / real.y).max(0.01);
        let size = real * points_per_pixel;

        ui.vertical_centered(|ui| {
            let slack = (area.y - size.y).max(0.0);
            ui.add_space(slack * 0.4);
            let (screen, _) = ui.allocate_exact_size(size, Sense::hover());
            self.paint_wallpaper(ui, screen);
            // A barra vem antes: as skins ficam atrás dela só quando se cruzam, o que é raro,
            // e assim continuam fáceis de pegar.
            self.paint_taskbar(ui, screen, &monitor, points_per_pixel);
            self.paint_skins(ui, screen, &monitor, points_per_pixel);
            ui.painter().rect_stroke(
                screen,
                8.0,
                Stroke::new(1.0, palette.hover),
                StrokeKind::Outside,
            );
            if several {
                ui.add_space(8.0);
                let names: Vec<_> = (1..=self.stage.monitors.len())
                    .map(|n| format!("Monitor {n}"))
                    .collect();
                let options: Vec<_> = names.iter().map(String::as_str).enumerate().collect();
                ui.scope(|ui| {
                    ui.set_max_width(110.0 * options.len() as f32);
                    segmented(ui, &mut self.stage.monitor, &options);
                });
            }
        });
    }

    fn paint_wallpaper(&mut self, ui: &mut Ui, screen: Rect) {
        self.paint_current(ui, screen);
        if ui.input(|i| !i.raw.hovered_files.is_empty()) {
            ui.painter()
                .rect_filled(screen, 8.0, Color32::from_black_alpha(170));
            ui.painter().text(
                screen.center(),
                Align2::CENTER_CENTER,
                "Solte para usar como wallpaper",
                crate::theme::title_font(22.0),
                Color32::WHITE,
            );
        }
    }

    fn paint_current(&mut self, ui: &mut Ui, screen: Rect) {
        let shown = self.shown_wallpaper();
        if let Some(path) = shown.wallpaper_path {
            let whole = self.wallpaper_rect(screen);
            let radius = if whole == screen { 8.0 } else { 0.0 };
            let mut ui = ui.new_child(egui::UiBuilder::new());
            ui.set_clip_rect(screen.intersect(ui.clip_rect()));
            self.paint_thumbnail(&ui, whole, &path, shown.fit, radius);
        } else if let Some(path) = self.windows_wallpaper.clone() {
            self.paint_thumbnail(ui, screen, &path, Fit::Cover, 8.0);
        } else {
            ui.painter().rect_filled(screen, 8.0, Color32::BLACK);
        }
    }

    /// Onde o wallpaper cai na prévia; estendido, ele passa das bordas do monitor mostrado.
    fn wallpaper_rect(&self, screen: Rect) -> Rect {
        let rects: Vec<_> = self.stage.monitors.iter().map(|m| m.rect).collect();
        let (Some(monitor), Some(all)) =
            (self.stage.current_monitor(), desktop::bounding_rect(&rects))
        else {
            return screen;
        };
        if self.config.spread != Spread::Extend || all == monitor.rect {
            return screen;
        }
        let r = monitor.rect;
        let zoom = screen.width() / (r.right - r.left) as f32;
        let offset = vec2((all.left - r.left) as f32, (all.top - r.top) as f32);
        let size = vec2((all.right - all.left) as f32, (all.bottom - all.top) as f32);
        Rect::from_min_size(screen.min + offset * zoom, size * zoom)
    }

    /// Miniatura já no enquadramento escolhido, ou um texto explicando a falta dela.
    pub fn paint_thumbnail(&mut self, ui: &Ui, rect: Rect, path: &Path, fit: Fit, radius: f32) {
        let painter = ui.painter();
        painter.rect_filled(rect, radius, Color32::BLACK);
        let text = match self.thumbnails.get(path) {
            Thumbnail::Loading => "Carregando…",
            Thumbnail::Failed if path.exists() => "Sem prévia",
            Thumbnail::Failed => "Arquivo não encontrado",
            Thumbnail::Ready(texture, _) => {
                let size = texture.resolution_vec2();
                let ratio = (size.x / size.y) / rect.aspect_ratio();
                let mut uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                let mut target = rect;
                match fit {
                    Fit::Stretch => {}
                    Fit::Cover if ratio > 1.0 => uv = scaled(uv, vec2(1.0 / ratio, 1.0)),
                    Fit::Cover => uv = scaled(uv, vec2(1.0, ratio)),
                    Fit::Contain if ratio > 1.0 => target = scaled(rect, vec2(1.0, 1.0 / ratio)),
                    Fit::Contain => target = scaled(rect, vec2(ratio, 1.0)),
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
            FontId::proportional(12.0),
            Color32::from_gray(190),
        );
    }

    fn paint_skins(&mut self, ui: &mut Ui, screen: Rect, monitor: &Monitor, zoom: f32) {
        let palette = Palette::of(ui.ctx());
        // Desenha já no tamanho final em pixels, para o texto não borrar.
        let pixels = zoom * ui.ctx().pixels_per_point();
        for id in self.config.skins.clone() {
            let settings = self.config.settings_of(&id);
            let scale = settings.scale.clamp(25, 400) as f32 / 100.0;
            self.stage
                .prepare(ui.ctx(), &id, &id, &settings, scale * pixels);
        }
        let painter = ui.painter().with_clip_rect(screen);
        for (id, at) in self.stage.layout(&self.config, pixels) {
            let Some(texture) = self.stage.skins.get(&id).and_then(|a| a.texture.as_ref()) else {
                continue;
            };
            let offset = vec2(
                (at[0] - monitor.rect.left) as f32,
                (at[1] - monitor.rect.top) as f32,
            );
            let size = texture.resolution_vec2() / ui.ctx().pixels_per_point();
            let rect = Rect::from_min_size(screen.min + offset * zoom, size);
            if !rect.intersects(screen) {
                continue;
            }
            let opacity = self.config.settings_of(&id).opacity.clamp(10, 100) * 255 / 100;
            painter.image(
                texture.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::from_white_alpha(opacity as u8),
            );

            // Uma skin pequena continua fácil de pegar.
            let handle = rect.expand2((vec2(24.0, 24.0) - size).max(Vec2::ZERO) / 2.0);
            let response = ui
                .interact(
                    handle.intersect(screen),
                    Id::unique(("skin", &id)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(CursorIcon::Grab);
            let name = self
                .skins
                .iter()
                .find(|s| s.id == id)
                .map_or(id.as_str(), |s| s.name.as_str());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Mover {name}"))
            });

            if response.clicked() || response.drag_started() {
                response.request_focus();
                self.selected_skin = Some(id.clone());
                self.page = Page::Skins;
            }
            if response.drag_started() {
                self.stage.drag_start = at;
            }
            let mut target = None;
            if response.dragged()
                && let Some((from, to)) =
                    ui.input(|i| i.pointer.press_origin().zip(i.pointer.latest_pos()))
            {
                let moved = (to - from) / zoom;
                let start = self.stage.drag_start;
                target = Some([start[0] + moved.x as i32, start[1] + moved.y as i32]);
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            }
            if response.has_focus() {
                let [dx, dy] = arrow_keys(ui, response.id);
                if dx != 0 || dy != 0 {
                    target = Some([at[0] + dx, at[1] + dy]);
                }
            }
            if let Some([x, y]) = target {
                let r = monitor.rect;
                let at = [x.clamp(r.left, r.right - 40), y.clamp(r.top, r.bottom - 40)];
                self.stage.moved.insert(id.clone(), at);
            }

            let selected = self.selected_skin.as_ref() == Some(&id) && self.page == Page::Skins;
            if selected || response.hovered() || response.has_focus() {
                let color = if selected {
                    palette.accent
                } else {
                    Color32::WHITE
                };
                painter.rect_stroke(
                    rect.expand(3.0),
                    5.0,
                    Stroke::new(1.5, color),
                    StrokeKind::Outside,
                );
            }
        }
    }

    /// A skin de perto, sobre o wallpaper, para enxergar o que os ajustes mudam.
    pub fn paint_closeup(&mut self, ui: &mut Ui, id: &str, settings: &SkinSettings) {
        const HEIGHT: f32 = 128.0;
        let size = vec2(ui.available_width(), HEIGHT);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let Some(monitor) = self.stage.current_monitor() else {
            return;
        };
        let Some(natural) = self.stage.natural_size(id) else {
            return;
        };
        let zoom = fit_zoom(natural, rect, 1.5);
        // O pedaço do wallpaper que fica mesmo atrás dela.
        let real_zoom = zoom * 100.0 / settings.scale.clamp(25, 400) as f32;
        let r = monitor.rect;
        let at = self
            .stage
            .layout(&self.config, 1.0)
            .into_iter()
            .find(|(other, _)| other == id)
            .map_or([r.left, r.top], |(_, at)| at);
        let offset = vec2((at[0] - r.left) as f32, (at[1] - r.top) as f32) * real_zoom;
        let skin_rect = Rect::from_center_size(rect.center(), natural * zoom);
        let screen = Rect::from_min_size(
            skin_rect.min - offset,
            vec2((r.right - r.left) as f32, (r.bottom - r.top) as f32) * real_zoom,
        );
        // Aparece quando a skin está na beirada do monitor.
        ui.painter()
            .rect_filled(rect, 0.0, Palette::of(ui.ctx()).ground);
        ui.scope(|ui| {
            ui.set_clip_rect(rect.intersect(ui.clip_rect()));
            self.paint_current(ui, screen);
        });
        let key = format!("perto:{id}");
        self.stage.paint_fitted(ui, &key, id, settings, rect, 1.5);
    }

    /// Uma ideia da barra: o acrílico de verdade é o Windows que desenha.
    fn paint_taskbar(&self, ui: &Ui, screen: Rect, monitor: &Monitor, zoom: f32) {
        let real_height = monitor.rect.bottom - monitor.work.bottom;
        if real_height <= 0 && !monitor.primary {
            return;
        }
        let height = (if real_height > 0 { real_height } else { 48 }) as f32 * zoom;
        let bar = Rect::from_min_max(pos2(screen.left(), screen.bottom() - height), screen.max);
        let opacity = f32::from(self.config.taskbar_opacity) / 255.0;
        let fill = match self.config.taskbar_style {
            TaskbarStyle::Normal => 235,
            TaskbarStyle::Acrylic => 175,
            TaskbarStyle::Blur => 110,
            TaskbarStyle::Transparent => 0,
        };
        let radius = egui::CornerRadius {
            sw: 8,
            se: 8,
            ..Default::default()
        };
        let color = Color32::from_rgba_unmultiplied(28, 28, 32, fill).gamma_multiply(opacity);
        ui.painter().rect_filled(bar, radius, color);

        let icon = height * 0.46;
        let icons = Color32::from_white_alpha(170).gamma_multiply(opacity);
        for i in 0..5 {
            let x = bar.center().x + (i as f32 - 2.0) * icon * 1.8;
            let rect = Rect::from_center_size(pos2(x, bar.center().y), Vec2::splat(icon));
            ui.painter().rect_filled(rect, icon * 0.22, icons);
        }
    }
}

/// Setas movem 10 pixels; com Shift, 1.
fn arrow_keys(ui: &Ui, id: Id) -> [i32; 2] {
    let filter = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
    ui.input(|i| {
        let step = if i.modifiers.shift { 1 } else { 10 };
        let axis =
            |less, more| (i32::from(i.key_pressed(more)) - i32::from(i.key_pressed(less))) * step;
        [
            axis(Key::ArrowLeft, Key::ArrowRight),
            axis(Key::ArrowUp, Key::ArrowDown),
        ]
    })
}

/// Zoom para caber em `rect` com uma folga nas bordas.
fn fit_zoom(natural: Vec2, rect: Rect, max: f32) -> f32 {
    let room = rect.size() - vec2(16.0, 16.0);
    (room.x / natural.x).min(room.y / natural.y).min(max)
}

fn scaled(rect: Rect, factor: Vec2) -> Rect {
    Rect::from_center_size(rect.center(), rect.size() * factor)
}
