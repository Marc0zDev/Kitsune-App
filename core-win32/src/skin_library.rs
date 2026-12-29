//! A pasta `skins`, ao lado dos executáveis.

use crate::{config::beside_exe, skin::Skin};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Skins que acompanham o app.
const BUILT_IN: [(&str, &str); 4] = [
    (
        "Kitsune/Relogio.ini",
        include_str!("../../skins/Kitsune/Relogio.ini"),
    ),
    (
        "Kitsune/Sistema.ini",
        include_str!("../../skins/Kitsune/Sistema.ini"),
    ),
    (
        "Kitsune/Rede.ini",
        include_str!("../../skins/Kitsune/Rede.ini"),
    ),
    (
        "Kitsune/Aneis.ini",
        include_str!("../../skins/Kitsune/Aneis.ini"),
    ),
];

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

/// Cria a pasta com as skins de fábrica na primeira vez; depois ela é da pessoa.
pub fn ensure_folder() -> io::Result<PathBuf> {
    let folder = folder()?;
    if !folder.exists() {
        for (id, text) in BUILT_IN {
            let path = folder.join(id);
            fs::create_dir_all(path.parent().unwrap_or(&folder))?;
            fs::write(path, text)?;
        }
    }
    Ok(folder)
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
    let skin = Skin::load(path).ok()?;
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
    fn built_in_skins_are_fully_supported() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../skins");
        for (id, _) in BUILT_IN {
            let skin = Skin::load(&root.join(id)).unwrap();
            assert!(skin.warnings.is_empty(), "{id}: {:?}", skin.warnings);
            assert!(
                !skin.meters.is_empty() && skin.metadata.name.is_some(),
                "{id}"
            );
        }
    }
}
