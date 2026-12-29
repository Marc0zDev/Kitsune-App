//! `config.json`, guardado ao lado dos executáveis.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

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

    /// Escolhe o wallpaper e o põe no topo dos recentes.
    pub fn set_wallpaper(&mut self, path: PathBuf) {
        self.recent.retain(|p| *p != path);
        self.recent.insert(0, path.clone());
        self.recent.truncate(MAX_RECENT);
        self.wallpaper_path = Some(path);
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
            c.set_wallpaper(format!("{i}.png").into());
        }
        c.set_wallpaper("8.png".into());
        assert_eq!(c.recent.len(), MAX_RECENT);
        assert_eq!(c.recent[0], PathBuf::from("8.png"));
        assert_eq!(
            c.recent.iter().filter(|p| p.as_os_str() == "8.png").count(),
            1
        );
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
