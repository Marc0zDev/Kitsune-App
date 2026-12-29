//! Miniaturas carregadas em segundo plano.

use core_win32::thumbnail;
use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
};

type Loaded = (PathBuf, Option<ColorImage>);

pub enum Thumbnail {
    Loading,
    Ready(TextureHandle),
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
            let thumbnail = image.map_or(Thumbnail::Failed, |image| {
                let name = path.display().to_string();
                Thumbnail::Ready(self.ctx.load_texture(name, image, TextureOptions::LINEAR))
            });
            self.cache.insert(path, thumbnail);
        }
        self.cache.entry(path.to_owned()).or_insert_with(|| {
            let (path, sender, ctx) = (path.to_owned(), self.sender.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let image = thumbnail::load(&path, 960, 540)
                    .ok()
                    .map(|t| ColorImage::from_rgba_unmultiplied([t.width, t.height], &t.rgba));
                let _ = sender.send((path, image));
                ctx.request_repaint();
            });
            Thumbnail::Loading
        })
    }
}
