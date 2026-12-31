//! Opening and writing `.tsra` archives on the desktop (see `tessera_player::archive` for the format).

use std::path::{Path, PathBuf};
use tessera_player::archive::{Archive, ModelFile};

/// Is `path` an archive, by its extension?
pub fn is_archive(path: &str) -> bool {
    Path::new(path).extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(tessera_player::archive::EXTENSION))
}

/// Reads the archive at `path`.
pub fn read(path: &Path) -> Result<Archive, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Archive::from_bytes(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Puts the model of `archive` (and its notice settings, which the notice mode finds next to the model) in a folder of its
/// own, since a model is opened from a file: returns the model's path. `None` when the archive has no model. The folder is
/// named after the archive's content, so opening it again reuses it.
pub fn extract_model(archive: &Archive, source: &Path) -> Result<Option<PathBuf>, String> {
    let Some(model) = &archive.model else { return Ok(None) };
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    model.bytes.hash(&mut hasher);
    archive.stock.hash(&mut hasher);
    source.file_stem().hash(&mut hasher);
    let stem = source.file_stem().and_then(|s| s.to_str()).unwrap_or("archive");
    let dir = std::env::temp_dir().join("tessera-archives").join(format!("{stem}-{:016x}", hasher.finish()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(&model.file_name);
    std::fs::write(&path, &model.bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    put_notice(&path, archive.notice.as_deref());
    write_stock(&path, archive.stock.as_deref(), archive.stock_links.as_deref());
    Ok(Some(path))
}

/// Puts the archive's notice settings next to the extracted model. The notice mode writes there, not into the archive:
/// what it changed is kept as long as the archive still holds the notice it was extracted from.
fn put_notice(model: &Path, notice: Option<&str>) {
    let (live, given) = (model.with_extension("notice.json"), model.with_extension("notice.archive"));
    let same = std::fs::read_to_string(&given).is_ok_and(|g| g == notice.unwrap_or(""));
    if same && (live.is_file() || notice.is_none()) {
        return;
    }
    let _ = match notice {
        Some(n) => std::fs::write(&live, n),
        None => std::fs::remove_file(&live),
    };
    let _ = std::fs::write(&given, notice.unwrap_or(""));
}

/// The model file at `path` as an archive part: its name and bytes.
pub fn read_model(path: &Path) -> Result<ModelFile, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("model.mpd").to_string();
    Ok(ModelFile { file_name, bytes })
}

/// The parts list and its links saved next to the model, if there are some.
pub fn read_stock(model: &Path) -> (Option<String>, Option<String>) {
    let read = |ext: &str| std::fs::read_to_string(model.with_extension(ext)).ok();
    (read("stock.csv"), read("stock-links.txt"))
}

/// Puts the parts list and its links next to the model, and removes what an earlier one left.
fn write_stock(model: &Path, stock: Option<&str>, links: Option<&str>) {
    for (ext, text) in [("stock.csv", stock), ("stock-links.txt", links)] {
        let path = model.with_extension(ext);
        let _ = match text {
            Some(t) => std::fs::write(path, t),
            None => std::fs::remove_file(path),
        };
    }
}

/// Where the model of the archive `file` is worked on, as `<name>.mpd` in a folder of its own.
pub fn work_model(file: &Path) -> Result<PathBuf, String> {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    file.hash(&mut hasher);
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
    let dir = std::env::temp_dir().join("tessera-archives").join(format!("{stem}-work-{:016x}", hasher.finish()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(dir.join(format!("{stem}.mpd")))
}

/// Writes the model at `model`, with its parts list and notice, into the archive `file`. The other
/// parts (staging, cameras, animation, pictures) are those of the archive `base`; without one, or
/// when it does not exist yet, there are none.
pub fn save_model(file: &Path, model: &Path, base: Option<&Path>) -> Result<(), String> {
    let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or("model").to_string();
    let mut archive = if let Some(base) = base.filter(|b| b.is_file()) {
        read(base)?
    } else {
        Archive::from_scene_file(&name, None, None, &tessera_player::scene_file::SceneFile::capture(&Default::default(), &Default::default(), &Default::default(), None), tessera_player::archive::Include { model: true, stage: false, cameras: false, animation: false, notice: true, lights: false, compositions: false })
    };
    if base != Some(file) {
        archive.name = name.clone();
    }
    if archive.model_name.is_none() {
        archive.model_name = Some(name);
    }
    archive.model = Some(read_model(model)?);
    archive.notice = read_notice(model).or(archive.notice);
    let (stock, links) = read_stock(model);
    write(&archive.with_stock(stock, links), file).map(|_| ())
}

/// The parts the archive at `path` holds that one written with `include` would not: what writing over it loses. None
/// when it cannot be read as an archive.
pub fn lost(path: &Path, include: tessera_player::archive::Include) -> Vec<String> {
    use tessera_studio_ui::archive_ui::{get, PARTS};
    let Ok(old) = read(path) else { return Vec::new() };
    let held = [old.model.is_some(), old.stage.is_some(), old.cameras.is_some(), old.animation.is_some(), old.notice.is_some()];
    (0..PARTS.len()).filter(|&n| held[n] && !get(&include, n)).map(|n| crate::i18n::t(PARTS[n])).collect()
}

/// Gives the archive `file` the staging, cameras and animation of `live` (when the screen holds a composition), and takes
/// out the parts `include` leaves out.
pub fn finish(file: &Path, live: Option<&Archive>, include: Option<tessera_player::archive::Include>) -> Result<(), String> {
    if live.is_none() && include.is_none() {
        return Ok(());
    }
    let mut archive = read(file)?;
    if let Some(live) = live {
        archive.stage.clone_from(&live.stage);
        archive.cameras.clone_from(&live.cameras);
        archive.animation.clone_from(&live.animation);
        archive.images.clone_from(&live.images);
    }
    if let Some(include) = include {
        if !include.stage {
            (archive.stage, archive.images) = (None, Vec::new());
        }
        if !include.cameras {
            archive.cameras = None;
        }
        if !include.animation {
            archive.animation = None;
        }
        if !include.notice {
            archive.notice = None;
        }
    }
    write(&archive, file).map(|_| ())
}

/// Puts a new picture (and the pose it was framed with) in the archive `file`, and nothing else.
pub fn set_thumbnail(file: &Path, png: Vec<u8>, pose: Option<tessera_player::archive::ThumbPose>) -> Result<(), String> {
    write(&read(file)?.with_thumbnail(Some(png)).with_thumbnail_pose(pose), file).map(|_| ())
}

/// The notice settings saved next to the model, if there are some.
pub fn read_notice(model: &Path) -> Option<String> {
    std::fs::read_to_string(model.with_extension("notice.json")).ok()
}

/// Writes `archive` to `path` (with the `.tsra` extension added when missing; the folder is created).
pub fn write(archive: &Archive, path: &Path) -> Result<PathBuf, String> {
    let mut path = path.to_path_buf();
    if !is_archive(&path.to_string_lossy()) {
        path.set_extension(tessera_player::archive::EXTENSION);
    }
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    crate::platform::write_file(&path, archive.to_bytes()?).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// `tessera-studio archive <model> <out.tsra> [--scene FILE] [--parts model,stage,scenery,lights,compositions,cameras,animation,notice] [--name TEXT] [--thumbnail FILE.png]`: builds an archive
/// from a model and a saved scene, without a window. `--parts` defaults to everything that is there.
pub fn run_cli(args: &[String]) -> Result<(), String> {
    use crate::library::opt;
    let model = args.first().filter(|a| !a.starts_with("--")).ok_or("usage: archive <model> <out.tsra> [--scene FILE] [--parts model,stage,scenery,lights,compositions,cameras,animation,notice] [--name TEXT] [--thumbnail FILE.png]")?;
    let out = args.get(1).filter(|a| !a.starts_with("--")).ok_or("missing <out.tsra>")?;
    let model_path = Path::new(model);
    let mut include = tessera_player::archive::Include::ALL;
    if let Some(parts) = opt(args, "--parts") {
        let has = |n: &str| parts.split(',').any(|p| p.trim() == n);
        // `stage` is the whole staging; `scenery`, `lights` and `compositions` take one part of it
        include = tessera_player::archive::Include { model: has("model"), stage: has("stage") || has("scenery"), lights: has("stage") || has("lights"), compositions: has("stage") || has("compositions"), cameras: has("cameras"), animation: has("animation"), notice: has("notice") };
    }
    let scene = match opt(args, "--scene") {
        Some(f) => tessera_player::scene_file::SceneFile::from_json(&std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?)?,
        None => {
            // no scene: only the model (and its notice settings) can be in the archive
            include.stage = false;
            include.lights = false;
            include.compositions = false;
            include.cameras = false;
            include.animation = false;
            tessera_player::scene_file::SceneFile::capture(&Default::default(), &Default::default(), &Default::default(), None)
        }
    };
    let stem = model_path.file_stem().and_then(|s| s.to_str()).unwrap_or("composition");
    let name = opt(args, "--name").unwrap_or(stem);
    let thumbnail = match opt(args, "--thumbnail") {
        Some(f) => Some(std::fs::read(f).map_err(|e| format!("{f}: {e}"))?),
        // none given: the model drawn with the scene's staging, for the Finder's preview (the archive is made without one if it cannot be)
        None if model_path.is_file() && crate::thumbs::is_model(model_path) && (include.model || include.stage || include.lights) => {
            let tmp = std::env::temp_dir().join(format!("tessera-archive-thumb-{}.png", std::process::id()));
            let mut shot = vec![model.to_string(), tmp.to_string_lossy().into_owned(), "--size".into(), "640x360".into()];
            if let Some(f) = opt(args, "--scene") {
                shot.extend(["--scene".to_string(), f.to_string()]);
            }
            let png = crate::shot::run(&shot).ok().and_then(|_| std::fs::read(&tmp).ok());
            let _ = std::fs::remove_file(&tmp);
            png
        }
        None => None,
    };
    // the pictures of the backdrops are files next to the scene file
    let mut pictures = std::collections::HashMap::new();
    if let Some(dir) = opt(args, "--scene").and_then(|f| Path::new(f).parent()) {
        for name in scene.stage.walls.iter().filter_map(|w| w.image.as_ref()).map(|i| i.file.as_str()).filter(|f| Path::new(f).components().count() == 1) {
            if let Ok(bytes) = std::fs::read(dir.join(name)) {
                pictures.insert(name.to_string(), std::sync::Arc::new(bytes));
            }
        }
    }
    let archive = Archive::from_scene_file(name, if include.model { Some(read_model(model_path)?) } else { None }, read_notice(model_path), &scene, include).with_stock(read_stock(model_path).0, read_stock(model_path).1).with_images(&pictures).with_thumbnail(thumbnail);
    let path = write(&archive, Path::new(out))?;
    println!("{}: model {}, staging {}, cameras {}, animation {}, notice {}", path.display(), archive.model.is_some(), archive.stage.is_some(), archive.cameras.is_some(), archive.animation.is_some(), archive.notice.is_some());
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_archive_saved_from_the_editor_keeps_or_takes_the_composition_and_says_what_is_lost() {
        use tessera_player::archive::{Archive, Include};
        let dir = std::env::temp_dir().join(format!("tessera-finish-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (model, file) = (dir.join("car.ldr"), dir.join("car.tsra"));
        std::fs::write(&model, "1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n").unwrap();
        super::save_model(&file, &model, None).unwrap();
        assert!(super::read(&file).unwrap().stage.is_none());
        let live = Archive::capture("", None, None, None, &Default::default(), &Default::default(), &Default::default(), Include::ALL);
        super::finish(&file, Some(&live), Some(Include::ALL)).unwrap();
        let saved = super::read(&file).unwrap();
        assert!(saved.model.is_some() && saved.stage.is_some() && saved.cameras.is_some() && saved.animation.is_some());
        let without = Include { animation: false, ..Include::ALL };
        assert_eq!(super::lost(&file, without), [crate::i18n::t("archive.animation")]);
        super::finish(&file, None, Some(without)).unwrap();
        assert!(super::read(&file).unwrap().animation.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;
    use tessera_player::archive::Include;
    use tessera_player::{shots::ShotState, stage::Stage, timeline::TimelineState};

    #[test]
    fn a_model_being_built_is_saved_with_its_list_and_found_again() {
        let root = std::env::temp_dir().join(format!("tessera-work-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let file = root.join("xwing.tsra");
        let model = work_model(&file).unwrap();
        std::fs::write(&model, "0 FILE main.ldr\n").unwrap();
        std::fs::write(model.with_extension("stock.csv"), "part,color_code,count\n3001,4,2\n").unwrap();
        std::fs::write(model.with_extension("stock-links.txt"), "a.dat\tb.dat\n").unwrap();
        save_model(&file, &model, Some(&file)).unwrap();
        let back = read(&file).unwrap();
        assert!(back.stock.is_some() && back.stock_links.is_some() && !back.has_scene_parts());
        let extracted = extract_model(&back, &file).unwrap().unwrap();
        assert_eq!(read_stock(&extracted), (back.stock.clone(), back.stock_links.clone()));
        // a link removed is removed from the archive and from the folder
        std::fs::remove_file(extracted.with_extension("stock-links.txt")).unwrap();
        save_model(&file, &extracted, Some(&file)).unwrap();
        assert_eq!(read(&file).unwrap().stock_links, None);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(model.parent().unwrap());
        let _ = std::fs::remove_dir_all(extracted.parent().unwrap());
    }

    #[test]
    fn an_archive_is_written_read_and_its_model_extracted_with_its_notice() {
        let root = std::env::temp_dir().join(format!("tessera-archive-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let model = ModelFile { file_name: "m.mpd".into(), bytes: b"0 FILE m.mpd\n".to_vec() };
        let a = Archive::capture("Compo", Some("m"), Some(model.clone()), Some("{\"layout\":{}}".into()), &Stage::default(), &ShotState::default(), &TimelineState::default(), Include::ALL);
        let path = write(&a, &root.join("out").join("compo")).unwrap();
        assert!(path.ends_with("compo.tsra"), "the extension is added: {path:?}");
        let back = read(&path).unwrap();
        assert_eq!(back, a);
        let extracted = extract_model(&back, &path).unwrap().unwrap();
        assert_eq!(std::fs::read(&extracted).unwrap(), model.bytes);
        assert_eq!(read_notice(&extracted).as_deref(), Some("{\"layout\":{}}"), "the notice is found next to the model");
        assert!(is_archive("a/B.TSRA") && !is_archive("a.mpd"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(extracted.parent().unwrap());
    }

    #[test]
    fn what_the_notice_mode_changed_survives_opening_the_archive_again() {
        let root = std::env::temp_dir().join(format!("tessera-notice-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let source = root.join(format!("keep-{}.tsra", std::process::id()));
        let model = ModelFile { file_name: "car.ldr".into(), bytes: b"0 keep\n".to_vec() };
        let with = |notice: Option<&str>| Archive::capture("a", None, Some(model.clone()), notice.map(str::to_string), &Stage::default(), &ShotState::default(), &TimelineState::default(), Include::ALL);
        let path = extract_model(&with(Some("one")), &source).unwrap().unwrap();
        let beside = path.with_extension("notice.json");
        // the notice mode writes beside the model; opening the same archive keeps it
        std::fs::write(&beside, "edited").unwrap();
        extract_model(&with(Some("one")), &source).unwrap();
        assert_eq!(std::fs::read_to_string(&beside).unwrap(), "edited");
        // an archive whose notice changed wins
        extract_model(&with(Some("two")), &source).unwrap();
        assert_eq!(std::fs::read_to_string(&beside).unwrap(), "two");
        // and one without notice does not keep another's
        extract_model(&with(None), &source).unwrap();
        assert!(!beside.exists());
        std::fs::write(&beside, "made here").unwrap();
        extract_model(&with(None), &source).unwrap();
        assert_eq!(std::fs::read_to_string(&beside).unwrap(), "made here");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
