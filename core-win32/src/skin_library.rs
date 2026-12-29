//! A pasta `skins`, ao lado dos executáveis.

use crate::{
    config::{SkinSettings, beside_exe},
    desktop::Monitor,
    skin::Skin,
};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

/// Skins que acompanham o app.
macro_rules! built_in {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_bytes!(concat!("../../skins/", $path)))),*]
    };
}

const BUILT_IN: &[(&str, &[u8])] = built_in![
    "Kitsune/Relogio.ini",
    "Kitsune/Sistema.ini",
    "Kitsune/Rede.ini",
    "Kitsune/Aneis.ini",
    "Lofi/Madrugada.ini",
    "Lofi/Neon.ini",
    "Lofi/Toquio.ini",
    "Lofi/Fita.ini",
    "Lofi/Vitrola.ini",
    "Lofi/Arcade.ini",
    "Lofi/@Resources/Fonts/DotGothic16.ttf",
    "Lofi/@Resources/Fonts/DotGothic16-OFL.txt",
    "Lofi/@Resources/Fonts/Monoton.ttf",
    "Lofi/@Resources/Fonts/Monoton-OFL.txt",
    "Lofi/@Resources/Fonts/PixelifySans.ttf",
    "Lofi/@Resources/Fonts/PixelifySans-OFL.txt",
    "Lofi/@Resources/Fonts/PoiretOne.ttf",
    "Lofi/@Resources/Fonts/PoiretOne-OFL.txt",
    "Lofi/@Resources/Fonts/ReenieBeanie.ttf",
    "Lofi/@Resources/Fonts/ReenieBeanie-OFL.txt",
    "Lofi/@Resources/Fonts/Shrikhand.ttf",
    "Lofi/@Resources/Fonts/Shrikhand-OFL.txt",
];

/// Lista do que já foi entregue, para não ressuscitar o que a pessoa apagou.
const DELIVERED_FILE: &str = ".entregues";

/// Entregues antes de a lista existir.
const FIRST_DELIVERY: &str =
    "Kitsune/Relogio.ini\nKitsune/Sistema.ini\nKitsune/Rede.ini\nKitsune/Aneis.ini";

pub struct Entry {
    /// Caminho relativo com `/`, usado no `config.json`.
    pub id: String,
    pub name: String,
    pub author: Option<String>,
    pub information: Option<String>,
    pub warnings: Vec<String>,
}

pub fn folder() -> io::Result<PathBuf> {
    beside_exe("skins")
}

/// Versões antigas das skins de fábrica: se o arquivo for igual a uma delas, ninguém o editou
/// e ele pode ser atualizado.
const SUPERSEDED: [u64; 4] = [
    0x83C800852BB26456,
    0x7A561B7C246D2823,
    0x45820B28D62FCA74,
    0xA9A8AFD5B7E34486,
];

/// Entrega as skins de fábrica que ainda não foram entregues. Depois disso a pasta é da pessoa:
/// só são atualizadas as de fábrica que continuam sem edição.
pub fn ensure_folder() -> io::Result<PathBuf> {
    let folder = folder()?;
    deliver(&folder)?;
    Ok(folder)
}

fn deliver(folder: &Path) -> io::Result<()> {
    let list = folder.join(DELIVERED_FILE);
    let before = match fs::read_to_string(&list) {
        Ok(text) => text,
        Err(_) if folder.exists() => FIRST_DELIVERY.into(),
        Err(_) => String::new(),
    };
    let mut delivered: Vec<&str> = before.lines().collect();
    let known = delivered.len();
    for (id, bytes) in BUILT_IN {
        let path = folder.join(id);
        let is_new = !delivered.contains(id);
        let outdated = || {
            id.ends_with(".ini")
                && fs::read(&path).is_ok_and(|old| SUPERSEDED.contains(&fingerprint(&old)))
        };
        if (is_new && !path.exists()) || outdated() {
            fs::create_dir_all(path.parent().unwrap_or(folder))?;
            fs::write(&path, bytes)?;
        }
        if is_new {
            delivered.push(id);
        }
    }
    if delivered.len() > known || !list.exists() {
        fs::write(list, delivered.join("\n"))?;
    }
    Ok(())
}

/// Fontes que vêm com as skins, em `@Resources/Fonts`, como no Rainmeter.
pub fn font_files() -> Vec<PathBuf> {
    let Ok(root) = folder() else {
        return Vec::new();
    };
    let files_in = |dir: PathBuf| fs::read_dir(dir).into_iter().flatten().flatten();
    let mut fonts: Vec<_> = files_in(root)
        .flat_map(|skin| files_in(skin.path().join("@Resources").join("Fonts")))
        .map(|file| file.path())
        .filter(|path| {
            let extension = path.extension().unwrap_or_default();
            ["ttf", "otf", "ttc"]
                .iter()
                .any(|e| extension.eq_ignore_ascii_case(e))
        })
        .collect();
    fonts.sort();
    fonts
}

/// FNV-1a, sem contar a diferença entre quebras de linha.
fn fingerprint(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .filter(|b| **b != b'\r')
        .fold(0xCBF2_9CE4_8422_2325, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01B3)
        })
}

/// Arquivo de uma skin, recusando ids que apontem para fora da pasta.
pub fn path_of(id: &str) -> io::Result<PathBuf> {
    if id.contains(':')
        || id
            .split(['/', '\\'])
            .any(|part| part.is_empty() || part == "..")
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "caminho inválido",
        ));
    }
    Ok(folder()?.join(id))
}

/// Onde aparece uma skin que ainda não tem posição salva: no alto, à direita.
pub fn first_position(monitor: &Monitor) -> [i32; 2] {
    [
        (monitor.work.right - 340).max(monitor.work.left),
        monitor.work.top + 40,
    ]
}

const POSITIONS_FILE: &str = "skins-positions.json";

/// Canto superior esquerdo de cada skin, em coordenadas da tela virtual.
pub type Positions = BTreeMap<String, [i32; 2]>;

pub fn load_positions() -> Positions {
    beside_exe(POSITIONS_FILE)
        .and_then(fs::read_to_string)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Muda só as posições dadas, para continuar lembrando das outras skins.
pub fn save_positions(changed: &Positions) -> io::Result<()> {
    if changed.is_empty() {
        return Ok(());
    }
    let mut all = load_positions();
    all.extend(changed.iter().map(|(id, at)| (id.clone(), *at)));
    fs::write(
        beside_exe(POSITIONS_FILE)?,
        serde_json::to_string_pretty(&all)?,
    )
}

pub fn list() -> io::Result<Vec<Entry>> {
    let root = ensure_folder()?;
    let mut files = Vec::new();
    collect(&root, 0, &mut files)?;
    files.sort();
    Ok(files.iter().filter_map(|path| entry(&root, path)).collect())
}

fn entry(root: &Path, path: &Path) -> Option<Entry> {
    let id = path.strip_prefix(root).ok()?.to_str()?.replace('\\', "/");
    let skin = Skin::load(path, &SkinSettings::default()).ok()?;
    // Arquivos de variáveis também terminam em `.ini`, mas não desenham nada.
    if skin.meters.is_empty() && skin.warnings.is_empty() {
        return None;
    }
    let name = skin.metadata.name.filter(|n| !n.is_empty());
    Some(Entry {
        name: name.unwrap_or_else(|| id.trim_end_matches(".ini").replace('/', " › ")),
        id,
        author: skin.metadata.author,
        information: skin.metadata.information,
        warnings: skin.warnings,
    })
}

fn collect(folder: &Path, depth: usize, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for item in fs::read_dir(folder)?.flatten() {
        let path = item.path();
        if path.is_dir() {
            if depth < 4 && !item.file_name().eq_ignore_ascii_case("@Resources") {
                collect(&path, depth + 1, out)?;
            }
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ini"))
        {
            out.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_skins_arrive_without_bringing_back_deleted_ones() {
        let folder = std::env::temp_dir().join(format!("kitsune-skins-{}", std::process::id()));
        fs::create_dir_all(folder.join("Kitsune")).unwrap();
        // Pasta da versão anterior, em que a pessoa apagou todas as skins.
        deliver(&folder).unwrap();
        assert!(!folder.join("Kitsune/Rede.ini").exists());
        assert!(folder.join("Lofi/Fita.ini").exists());
        fs::remove_file(folder.join("Lofi/Fita.ini")).unwrap();
        deliver(&folder).unwrap();
        assert!(!folder.join("Lofi/Fita.ini").exists());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn built_in_skins_are_fully_supported() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../skins");
        for (id, _) in BUILT_IN.iter().filter(|(id, _)| id.ends_with(".ini")) {
            let skin = Skin::load(&root.join(id), &SkinSettings::default()).unwrap();
            assert!(skin.warnings.is_empty(), "{id}: {:?}", skin.warnings);
            assert!(
                !skin.meters.is_empty() && skin.metadata.name.is_some(),
                "{id}"
            );
        }
    }
}
