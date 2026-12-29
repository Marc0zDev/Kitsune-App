//! Miniaturas carregadas em segundo plano.

use crate::theme::{Tint, dominant_tint};
use core_win32::thumbnail;
use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
};

type Loaded = (PathBuf, Option<(ColorImage, Option<Tint>)>);

pub enum Thumbnail {
    Loading,
    Ready(TextureHandle, Option<Tint>),
    Failed,
}

pub struct Thumbnails {
    ctx: Context,
    cache: HashMap<PathBuf, Thumbnail>,
    sender: Sender<Loaded>,
    receiver: Receiver<Loaded>,
}

impl Thumbnails {
    pub fn new(ctx: Context) -> Self {
        let (sender, receiver) = channel();
        Self {
            ctx,
            cache: HashMap::new(),
            sender,
            receiver,
        }
    }

    pub fn get(&mut self, path: &Path) -> &Thumbnail {
        for (path, image) in self.receiver.try_iter() {
            let thumbnail = image.map_or(Thumbnail::Failed, |(image, tint)| {
                let name = path.display().to_string();
                let texture = self.ctx.load_texture(name, image, TextureOptions::LINEAR);
                Thumbnail::Ready(texture, tint)
            });
            self.cache.insert(path, thumbnail);
        }
        self.cache.entry(path.to_owned()).or_insert_with(|| {
            let (path, sender, ctx) = (path.to_owned(), self.sender.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let image = thumbnail::load(&path, 960, 540).ok().map(|t| {
                    let image = ColorImage::from_rgba_unmultiplied([t.width, t.height], &t.rgba);
                    let tint = dominant_tint(image.pixels());
                    (image, tint)
                });
                let _ = sender.send((path, image));
                ctx.request_repaint();
            });
            Thumbnail::Loading
        })
    }
}
