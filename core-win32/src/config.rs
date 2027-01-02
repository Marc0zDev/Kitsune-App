//! `config.json`, guardado ao lado dos executáveis.

use crate::desktop::{Monitor, bounding_rect};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};
use windows::Win32::Foundation::RECT;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Preenche o monitor, cortando o excesso.
    #[default]
    Cover,
    /// Mostra o vídeo inteiro, com barras pretas.
    Contain,
    /// Estica para o tamanho do monitor.
    Stretch,
}

/// Como o wallpaper se divide entre os monitores.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spread {
    /// O mesmo, inteiro, em cada monitor.
    #[default]
    Repeat,
    /// Um só, atravessando todos.
    Extend,
    /// Cada monitor com o seu.
    Each,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MonitorWallpaper {
    pub wallpaper_path: Option<PathBuf>,
    pub fit: Fit,
}

/// Um wallpaper a mostrar e os retângulos da tela virtual em que ele aparece inteiro.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub path: PathBuf,
    pub fit: Fit,
    pub areas: Vec<RECT>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskbarStyle {
    #[default]
    Normal,
    Transparent,
    Blur,
    Acrylic,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    /// Como a skin foi desenhada.
    #[default]
    Full,
    /// Sem o painel de fundo.
    NoBackground,
    /// Só os textos que mostram valores.
    NumbersOnly,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkinSettings {
    pub look: Look,
    /// Porcentagem.
    pub scale: u32,
    /// Porcentagem.
    pub opacity: u32,
    /// Valores que substituem os de `[Variables]`; nomes em minúsculas.
    pub variables: BTreeMap<String, String>,
}

impl Default for SkinSettings {
    fn default() -> Self {
        Self {
            look: Look::Full,
            scale: 100,
            opacity: 100,
            variables: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Vídeo ou imagem.
    #[serde(alias = "video_path")]
    pub wallpaper_path: Option<PathBuf>,
    /// Últimos wallpapers usados, do mais novo para o mais antigo.
    pub recent: Vec<PathBuf>,
    pub fit: Fit,
    pub spread: Spread,
    /// Wallpapers do modo `Each`, pelo id do monitor; quem não está aqui usa o geral.
    pub monitors: BTreeMap<String, MonitorWallpaper>,
    pub muted: bool,
    pub pause_on_fullscreen: bool,
    pub taskbar_style: TaskbarStyle,
    /// Opacidade da barra inteira, ícones incluídos (0-255).
    pub taskbar_opacity: u8,
    /// Skins ativas, pelo caminho relativo à pasta `skins`.
    pub skins: Vec<String>,
    /// Skins travadas não se movem e deixam os cliques passarem.
    pub skins_locked: bool,
    /// Tamanho das skins que ainda não têm ajuste próprio, em porcentagem.
    pub skins_scale: u32,
    /// Personalização de cada skin, pelo mesmo id de `skins`.
    pub skin_settings: BTreeMap<String, SkinSettings>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            wallpaper_path: None,
            recent: Vec::new(),
            fit: Fit::Cover,
            spread: Spread::Repeat,
            monitors: BTreeMap::new(),
            muted: true,
            pause_on_fullscreen: true,
            taskbar_style: TaskbarStyle::Normal,
            taskbar_opacity: 255,
            skins: Vec::new(),
            skins_locked: false,
            skins_scale: 100,
            skin_settings: BTreeMap::new(),
        }
    }
}

pub const IMAGE_EXTENSIONS: [&str; 7] = ["jpg", "jpeg", "png", "bmp", "webp", "tif", "tiff"];
pub const VIDEO_EXTENSIONS: [&str; 4] = ["mp4", "m4v", "mov", "wmv"];
const MAX_RECENT: usize = 8;

pub fn is_image(path: &Path) -> bool {
    has_extension(path, &IMAGE_EXTENSIONS)
}

pub fn is_video(path: &Path) -> bool {
    has_extension(path, &VIDEO_EXTENSIONS)
}

fn has_extension(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| list.iter().any(|known| e.eq_ignore_ascii_case(known)))
}

/// Caminho de um arquivo na pasta do executável atual.
pub fn beside_exe(name: &str) -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(name))
}

impl Config {
    pub fn settings_of(&self, skin: &str) -> SkinSettings {
        self.skin_settings
            .get(skin)
            .cloned()
            .unwrap_or_else(|| SkinSettings {
                scale: self.skins_scale,
                ..SkinSettings::default()
            })
    }

    /// Põe um wallpaper no topo dos recentes.
    pub fn remember(&mut self, path: PathBuf) {
        self.recent.retain(|p| *p != path);
        self.recent.insert(0, path);
        self.recent.truncate(MAX_RECENT);
    }

    /// O que vale para um monitor no modo atual.
    pub fn wallpaper_of(&self, monitor: &str) -> MonitorWallpaper {
        let own = self.monitors.get(monitor);
        own.filter(|_| self.spread == Spread::Each)
            .cloned()
            .unwrap_or_else(|| MonitorWallpaper {
                wallpaper_path: self.wallpaper_path.clone(),
                fit: self.fit,
            })
    }

    /// Muda só o monitor no modo `Each`; nos outros, o wallpaper geral.
    pub fn set_wallpaper_of(&mut self, monitor: &str, wallpaper: MonitorWallpaper) {
        if self.spread == Spread::Each {
            self.monitors.insert(monitor.into(), wallpaper);
        } else {
            self.wallpaper_path = wallpaper.wallpaper_path;
            self.fit = wallpaper.fit;
        }
    }

    pub fn placements(&self, monitors: &[Monitor]) -> Vec<Placement> {
        let rects: Vec<RECT> = monitors.iter().map(|m| m.rect).collect();
        let groups: Vec<(&str, Vec<RECT>)> = match self.spread {
            Spread::Repeat => vec![("", rects)],
            Spread::Extend => vec![("", bounding_rect(&rects).into_iter().collect())],
            // shortcut: o mesmo vídeo em dois monitores é decodificado duas vezes; agrupar se pesar.
            Spread::Each => monitors
                .iter()
                .map(|m| (m.id.as_str(), vec![m.rect]))
                .collect(),
        };
        groups
            .into_iter()
            .filter_map(|(monitor, areas)| {
                let MonitorWallpaper {
                    wallpaper_path,
                    fit,
                } = self.wallpaper_of(monitor);
                wallpaper_path.map(|path| Placement { path, fit, areas })
            })
            .collect()
    }

    pub fn path() -> io::Result<PathBuf> {
        beside_exe("config.json")
    }

    /// Arquivo ausente vira a configuração padrão; arquivo inválido é erro.
    pub fn load() -> io::Result<Self> {
        match fs::read_to_string(Self::path()?) {
            Ok(text) => Ok(serde_json::from_str(&text)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// Grava num temporário e renomeia, para o daemon nunca ler um arquivo pela metade.
    pub fn save(&self) -> io::Result<()> {
        let path = Self::path()?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_use_defaults() {
        let c: Config = serde_json::from_str(r#"{"taskbar_style":"blur"}"#).unwrap();
        assert_eq!(c.taskbar_style, TaskbarStyle::Blur);
        assert!(c.muted && c.pause_on_fullscreen);
        assert_eq!(c.taskbar_opacity, 255);
    }

    #[test]
    fn reads_the_old_video_path_key() {
        let c: Config = serde_json::from_str(r#"{"video_path":"a.mp4"}"#).unwrap();
        assert_eq!(c.wallpaper_path, Some("a.mp4".into()));
    }

    #[test]
    fn recent_is_unique_and_limited() {
        let mut c = Config::default();
        for i in 0..12 {
            c.remember(format!("{i}.png").into());
        }
        c.remember("8.png".into());
        assert_eq!(c.recent.len(), MAX_RECENT);
        assert_eq!(c.recent[0], PathBuf::from("8.png"));
        assert_eq!(
            c.recent.iter().filter(|p| p.as_os_str() == "8.png").count(),
            1
        );
    }

    #[test]
    fn placements_follow_the_spread() {
        let monitor = |id: &str, left, right| Monitor {
            id: id.into(),
            rect: RECT {
                left,
                top: 0,
                right,
                bottom: 1080,
            },
            work: RECT::default(),
            primary: left == 0,
        };
        let monitors = [monitor("a", 0, 1920), monitor("b", -1280, 0)];
        let mut c = Config {
            wallpaper_path: Some("geral.png".into()),
            ..Config::default()
        };
        let all = c.placements(&monitors);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].areas, [monitors[0].rect, monitors[1].rect]);

        c.spread = Spread::Extend;
        let all = c.placements(&monitors);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].areas, [monitor("", -1280, 1920).rect]);

        c.spread = Spread::Each;
        let own = MonitorWallpaper {
            wallpaper_path: Some("b.mp4".into()),
            fit: Fit::Contain,
        };
        c.set_wallpaper_of("b", own);
        let all = c.placements(&monitors);
        assert_eq!(all[0].path, PathBuf::from("geral.png"));
        assert_eq!(
            (&all[1].path, all[1].fit),
            (&PathBuf::from("b.mp4"), Fit::Contain)
        );
        assert_eq!(all[1].areas, [monitors[1].rect]);

        // Remover de um monitor não afeta o outro.
        c.set_wallpaper_of("b", MonitorWallpaper::default());
        assert_eq!(c.placements(&monitors).len(), 1);
    }

    #[test]
    fn file_kinds() {
        assert!(is_image(Path::new("a.JPG")) && !is_image(Path::new("a.mp4")));
        assert!(is_video(Path::new("a.Mp4")) && !is_video(Path::new("mp4")));
    }

    #[test]
    fn json_round_trip() {
        let c = Config {
            wallpaper_path: Some(r"C:\Vídeos\ação.mp4".into()),
            fit: Fit::Contain,
            ..Config::default()
        };
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<Config>(&json).unwrap(), c);
    }
}
