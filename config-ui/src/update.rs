//! Atualização: procura uma versão nova nos releases do GitHub, baixa o instalador e o executa.

use eframe::egui::Context;
use std::{
    error::Error,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::{Receiver, Sender, channel},
};

const RELEASES: &str = "https://github.com/Marc0zDev/Kitsune-App/releases";

type Outcome<T> = Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Version([u32; 3]);

impl Version {
    /// Só `x.y.z`: o texto vem da internet e vira endereço e nome de arquivo.
    fn parse(text: &str) -> Option<Self> {
        let parts: Option<Vec<u32>> = text.split('.').map(|part| part.parse().ok()).collect();
        parts?.try_into().ok().map(Self)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

#[derive(Clone)]
pub enum State {
    /// Nada de novo, ou ainda não se sabe.
    Idle,
    Available(Version),
    Downloading,
    /// Instalador baixado, à espera de não haver mudanças por aplicar.
    Ready(PathBuf),
}

pub struct Updater {
    pub state: State,
    ctx: Context,
    sender: Sender<(State, Option<String>)>,
    receiver: Receiver<(State, Option<String>)>,
}

impl Updater {
    /// Já começa a procurar. Sem internet, fica quieto.
    pub fn new(ctx: Context) -> Self {
        let (sender, receiver) = channel();
        let updater = Self {
            state: State::Idle,
            ctx,
            sender,
            receiver,
        };
        updater.in_background(|| {
            let current = Version::parse(env!("CARGO_PKG_VERSION"));
            let newer = latest().ok().flatten().filter(|v| Some(*v) > current);
            (newer.map_or(State::Idle, State::Available), None)
        });
        updater
    }

    pub fn download(&mut self, version: Version) {
        self.state = State::Downloading;
        self.in_background(move || match download(version) {
            Ok(setup) => (State::Ready(setup), None),
            Err(e) => (
                State::Available(version),
                Some(format!("Não foi possível baixar a atualização: {e}")),
            ),
        });
    }

    /// Recebe o que terminou em segundo plano; devolve o erro, se houve.
    pub fn poll(&mut self) -> Option<String> {
        let (state, error) = self.receiver.try_recv().ok()?;
        self.state = state;
        error
    }

    fn in_background(&self, work: impl FnOnce() -> (State, Option<String>) + Send + 'static) {
        let (sender, ctx) = (self.sender.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = sender.send(work());
            ctx.request_repaint();
        });
    }
}

/// Instala por cima da pasta atual. O instalador fecha o daemon e reabre o Kitsune no fim.
pub fn install(setup: &Path) -> std::io::Result<()> {
    let mut folder = std::ffi::OsString::from("/DIR=");
    folder.push(std::env::current_exe()?.parent().unwrap_or(Path::new("")));
    Command::new(setup)
        .args(["/SILENT", "/NORESTART", "/REABRIR=1"])
        .arg(folder)
        .spawn()?;
    Ok(())
}

/// O GitHub redireciona `/latest` para `/tag/vX.Y.Z`, ou para a lista se não houver nenhum.
fn latest() -> Outcome<Option<Version>> {
    let url = curl(&[
        "--max-time",
        "20",
        "--output",
        "NUL",
        "--write-out",
        "%{redirect_url}",
        &format!("{RELEASES}/latest"),
    ])?;
    Ok(version_in(&url))
}

fn version_in(url: &str) -> Option<Version> {
    Version::parse(url.rsplit_once("/tag/v")?.1)
}

fn download(version: Version) -> Outcome<PathBuf> {
    let name = format!("Kitsune-Setup-{version}.exe");
    let target = std::env::temp_dir().join(&name);
    curl(&[
        "--location",
        // Desiste se a conexão morrer no meio.
        "--speed-limit",
        "100",
        "--speed-time",
        "30",
        "--output",
        target.to_str().ok_or("pasta temporária inválida")?,
        &format!("{RELEASES}/download/v{version}/{name}"),
    ])?;
    Ok(target)
}

/// O curl vem com o Windows; o caminho completo evita outro que esteja na pasta do app.
fn curl(args: &[&str]) -> Outcome<String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let windows = std::env::var_os("SystemRoot").ok_or("SystemRoot não definido")?;
    let output = Command::new(Path::new(&windows).join(r"System32\curl.exe"))
        .args(["--fail", "--silent", "--show-error"])
        .args(["--proto", "=https", "--connect-timeout", "15"])
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_compares_versions() {
        let version = |tag: &str| version_in(&format!("{RELEASES}/tag/{tag}"));
        assert!(version("v0.10.0") > version("v0.9.9"));
        assert!(version("v1.0.0") > version("v0.99.0"));
        assert_eq!(version("v0.4.0").unwrap().to_string(), "0.4.0");
        for bad in ["0.4.0", "v0.4", "v0.4.0.1", "v0.4.0-beta", "v0.4.0/../x"] {
            assert_eq!(version(bad), None, "{bad}");
        }
        // Sem nenhum release publicado.
        assert_eq!(version_in(RELEASES), None);
        assert!(Version::parse(env!("CARGO_PKG_VERSION")).is_some());
    }
}
