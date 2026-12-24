//! Where the model of a tutorial is put to be worked on: a copy in the data folder, so the original of the pack is never changed.

use std::path::PathBuf;
use tessera_studio_ui::tutorial::pack::Pack;

/// Writes a fresh copy of the pack's model into `<data>/tutorials/<id>/work/` and returns its path. A copy left by an earlier run is replaced:
/// starting a tutorial again starts from the model as the pack made it.
pub fn work_copy(pack: &Pack, chapter: Option<usize>) -> Result<PathBuf, String> {
    // the model of the chapter when it has one of its own, else the pack's
    let own = chapter.and_then(|c| pack.chapters.get(c)).and_then(|c| c.model.as_ref().map(|m| (m, c.id.as_str())));
    let ((name, bytes), stem) = match own {
        Some((m, id)) => (m, id.to_string()),
        None => (pack.model.as_ref().ok_or_else(|| "this tutorial has no model".to_string())?, pack.manifest.id.clone()),
    };
    let extension = std::path::Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("mpd");
    let dir = tessera_studio_ui::config::data_dir().ok_or_else(|| "no data folder".to_string())?.join("tutorials").join(&pack.manifest.id).join("work");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{stem}.{extension}"));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}
