//! "My settings": the stagings the user made or imported, kept as one JSON file each in a folder of the config
//! (`stages/<name>.json`). The name of a staging is its file's name. Desktop only: the browser keeps none.

use tessera_stage::{SkySpec, StageState};

/// What `Stage::preset` starts with for a staging of this folder.
pub const PREFIX: &str = "mine/";

/// A staging of the user, as the gallery shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Mine {
    pub name: String,
    /// The colour of its tile.
    pub color: u32,
}

/// The colour that stands for a staging: its ground, else the bottom of its sky.
pub fn swatch(state: &StageState) -> u32 {
    if let Some(g) = &state.ground {
        return g.texture.color;
    }
    match &state.sky {
        SkySpec::Gradient { bottom, .. } => *bottom,
        _ => 0x808890,
    }
}

/// A name that is safe as a file's: no separators, no dots at the start, not empty.
pub fn clean(name: &str) -> String {
    let s: String = name.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c }).collect();
    s.trim().trim_start_matches('.').trim().to_string()
}

/// `base`, or `base 2`, `base 3`… when a staging of that name exists.
pub fn unique(base: &str) -> String {
    let base = clean(base);
    let base = if base.is_empty() { "Décor".to_string() } else { base };
    let taken: Vec<String> = list().into_iter().map(|m| m.name.to_lowercase()).collect();
    if !taken.contains(&base.to_lowercase()) {
        return base;
    }
    (2..).map(|n| format!("{base} {n}")).find(|n| !taken.contains(&n.to_lowercase())).unwrap_or(base)
}

#[cfg(not(target_arch = "wasm32"))]
mod disk {
    use super::*;
    use std::path::PathBuf;

    pub fn dir() -> Option<PathBuf> {
        crate::config::config_dir().map(|d| d.join("stages"))
    }

    fn file(name: &str) -> Option<PathBuf> {
        let n = clean(name);
        (!n.is_empty()).then(|| dir().map(|d| d.join(format!("{n}.json")))).flatten()
    }

    pub fn list() -> Vec<Mine> {
        let Some(d) = dir() else { return vec![] };
        let mut out: Vec<Mine> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| {
                let name = e.path().file_stem()?.to_string_lossy().into_owned();
                let state = StageState::from_json(&std::fs::read_to_string(e.path()).ok()?).ok()?;
                Some(Mine { name, color: swatch(&state) })
            })
            .collect();
        out.sort_by_key(|m| m.name.to_lowercase());
        out
    }

    pub fn load_json(name: &str) -> Option<String> {
        std::fs::read_to_string(file(name)?).ok()
    }

    pub fn save_json(name: &str, json: &str) -> Result<(), String> {
        let path = file(name).ok_or("no name")?;
        std::fs::create_dir_all(path.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn delete(name: &str) {
        if let Some(p) = file(name) {
            let _ = std::fs::remove_file(p);
        }
    }

    pub fn rename(old: &str, new: &str) -> Result<(), String> {
        let (a, b) = (file(old).ok_or("no name")?, file(new).ok_or("no name")?);
        std::fs::rename(a, b).map_err(|e| e.to_string())
    }
}

#[cfg(target_arch = "wasm32")]
mod disk {
    use super::*;
    pub fn list() -> Vec<Mine> {
        vec![]
    }
    pub fn load_json(_: &str) -> Option<String> {
        None
    }
    pub fn save_json(_: &str, _: &str) -> Result<(), String> {
        Err("the browser keeps no settings of its own".into())
    }
    pub fn delete(_: &str) {}
    pub fn rename(_: &str, _: &str) -> Result<(), String> {
        Err("the browser keeps no settings of its own".into())
    }
}

pub use disk::{delete, list, load_json, rename, save_json};

/// Whether a staging can be kept here at all (not in the browser).
pub fn available() -> bool {
    !cfg!(target_arch = "wasm32")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe_for_files() {
        assert_eq!(clean("  ../a/b:c "), "-a-b-c");
        assert_eq!(clean("Mon salon"), "Mon salon");
        assert_eq!(clean("..."), "");
    }
}
