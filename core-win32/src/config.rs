//! `config.json`, guardado ao lado dos executáveis.

use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub video_path: Option<PathBuf>,
    pub fit: Fit,
    pub muted: bool,
    pub pause_on_fullscreen: bool,
    pub taskbar_style: TaskbarStyle,
    /// Opacidade da barra inteira, ícones incluídos (0-255).
    pub taskbar_opacity: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            video_path: None,
            fit: Fit::Cover,
            muted: true,
            pause_on_fullscreen: true,
            taskbar_style: TaskbarStyle::Normal,
            taskbar_opacity: 255,
        }
    }
}

/// Caminho de um arquivo na pasta do executável atual.
pub fn beside_exe(name: &str) -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(name))
}

impl Config {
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
    fn json_round_trip() {
        let c = Config {
            video_path: Some(r"C:\Vídeos\ação.mp4".into()),
            fit: Fit::Contain,
            ..Config::default()
        };
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<Config>(&json).unwrap(), c);
    }
}
