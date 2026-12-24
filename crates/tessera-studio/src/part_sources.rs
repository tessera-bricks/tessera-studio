//! What the part editor can open when it is reached from a model: the parts the model places, the user's recent
//! `.dat` files, and (searched as the user types) the library; and how a choice becomes a part to edit.

use tessera_studio_ui::part_picker::{Choice, Origin, PartPicker};
use std::path::{Path, PathBuf};

/// The window's first content: what the model places (the most used first) and the recent files.
pub fn picker(model: Option<PathBuf>, parts: Vec<(String, usize)>) -> PartPicker {
    let ldraw = crate::library::find_ldraw(None).ok();
    let model_name = model.as_ref().and_then(|m| m.file_name()).map_or_else(|| tessera_studio_ui::i18n::t("title.untitled"), |n| n.to_string_lossy().into_owned());
    let in_model = parts
        .into_iter()
        .map(|(name, count)| {
            let description = ldraw.as_ref().and_then(|l| describe(&find_in_library(l, &name))).unwrap_or_default();
            Choice { origin: Origin::Model, name, description, count, path: None }
        })
        .collect();
    let settings = crate::config::Settings::load();
    let mut seen = std::collections::HashSet::new();
    let files = settings
        .recent
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dat")) && p.is_file() && seen.insert((*p).clone()))
        .map(|p| Choice {
            origin: Origin::File,
            name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            description: p.parent().map(|d| tidy(d)).unwrap_or_default(),
            count: 0,
            path: Some(p.clone()),
        })
        .collect();
    PartPicker::new(model_name, in_model, files)
}

/// A folder as it is shown: with `~` for the home folder.
fn tidy(dir: &Path) -> String {
    let shown = dir.to_string_lossy().into_owned();
    match std::env::var("HOME") {
        Ok(home) if shown.starts_with(&home) => format!("~{}", &shown[home.len()..]),
        _ => shown,
    }
}

/// Where the library keeps a part: `parts/`, else `p/` (a primitive), else the same two inside the
/// unofficial library (`unofficial/`, whose spelling varies).
pub fn find_in_library(ldraw: &Path, name: &str) -> PathBuf {
    let name = name.replace('\\', "/");
    let roots = [ldraw.to_path_buf(), ldraw.join("unofficial"), ldraw.join("Unofficial"), ldraw.join("UnOfficial")];
    roots.iter().flat_map(|r| [r.join("parts").join(&name), r.join("p").join(&name)]).find(|p| p.is_file()).unwrap_or_else(|| ldraw.join("parts").join(&name))
}

fn describe(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut buf = [0u8; 160];
    let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut buf)).ok()?;
    let text = String::from_utf8_lossy(&buf[..n]).into_owned();
    text.lines().next().and_then(|l| l.strip_prefix("0 ")).map(|d| d.trim().to_string())
}

/// The file to read for a choice, and whether the part is a copy (the editor must not write over it).
pub fn resolve(choice: &Choice, model: Option<&Path>, ldraw: &Path) -> (PathBuf, bool) {
    if let Some(p) = &choice.path {
        // a part of the model that was extracted from it is a copy; a file the user picked is edited in place
        return (p.clone(), choice.origin == Origin::Model);
    }
    // a part of the model that sits as a file beside it belongs to the user
    if choice.origin == Origin::Model {
        if let Some(beside) = model.and_then(|m| m.parent()).map(|d| d.join(&choice.name)).filter(|p| p.is_file()) {
            return (beside, false);
        }
    }
    (find_in_library(ldraw, &choice.name), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_part_is_a_copy_and_a_file_beside_the_model_is_not() {
        let root = std::env::temp_dir().join(format!("tessera-psrc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("lib/parts")).unwrap();
        std::fs::write(root.join("lib/parts/3001.dat"), "0 Brick 2 x 4\n").unwrap();
        std::fs::write(root.join("mine.dat"), "0 Mine\n").unwrap();
        let model = root.join("m.mpd");
        let pick = |name: &str, origin| Choice { origin, name: name.into(), description: String::new(), count: 1, path: None };
        let (path, copy) = resolve(&pick("3001.dat", Origin::Model), Some(&model), &root.join("lib"));
        assert!(copy && path.ends_with("parts/3001.dat"));
        let (path, copy) = resolve(&pick("mine.dat", Origin::Model), Some(&model), &root.join("lib"));
        assert!(!copy && path == root.join("mine.dat"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_unofficial_part_is_found_in_the_unofficial_library() {
        let root = std::env::temp_dir().join(format!("tessera-psrc-unoff-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("lib/unofficial/parts/s")).unwrap();
        std::fs::create_dir_all(root.join("lib/parts")).unwrap();
        std::fs::write(root.join("lib/unofficial/parts/9999.dat"), "0 New\n").unwrap();
        std::fs::write(root.join("lib/unofficial/parts/s/9999s01.dat"), "0 Sub\n").unwrap();
        assert!(find_in_library(&root.join("lib"), "9999.dat").ends_with("unofficial/parts/9999.dat"));
        assert!(find_in_library(&root.join("lib"), "s\\9999s01.dat").ends_with("unofficial/parts/s/9999s01.dat"));
        assert!(find_in_library(&root.join("lib"), "nothing.dat").ends_with("parts/nothing.dat"), "a missing part stays where the official one would be");
        let _ = std::fs::remove_dir_all(&root);
    }
}
