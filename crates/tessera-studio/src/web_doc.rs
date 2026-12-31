//! Saving in the browser (wasm only): the browser has no file to write over, so File > Save offers the whole document as a
//! download: a `.tsra` archive holding the model and what the mode works on (the composition in the Viewer, the notice
//! in Instructions). Before, only the small side files (`scene.json`, `notice.json`) were offered.

use tessera_player::archive::{Archive, Include, ModelFile};

/// What the page opened, kept by the modes that save.
#[derive(Clone)]
pub struct WebDoc {
    /// The name of the file opened (`model.mpd`, `Defender.tsra`): the download takes its name.
    pub name: String,
    /// The model as it is now (the editor's text if it changed it).
    pub model: ModelFile,
    /// The archive the page opened, if it was one: its other parts (and picture) stay in what is saved.
    pub archive: Option<Archive>,
}

impl WebDoc {
    pub fn new(name: &str, text: &str, archive: Option<&Archive>) -> WebDoc {
        let file_name = archive.and_then(|a| a.model.as_ref()).map_or_else(|| name.to_string(), |m| m.file_name.clone());
        WebDoc { name: name.to_string(), model: ModelFile { file_name, bytes: text.as_bytes().to_vec() }, archive: archive.cloned() }
    }

    /// The name of the download: the file's own, with `.tsra`.
    pub fn download_name(&self) -> String {
        let stem = self.name.rsplit('/').next().unwrap_or(&self.name);
        let stem = stem.rsplit_once('.').map_or(stem, |(s, _)| s);
        format!("{}.{}", if stem.is_empty() { "model" } else { stem }, tessera_player::archive::EXTENSION)
    }

    /// Offers `archive` as a download; the message for the status line.
    pub fn download(&self, archive: &Archive) -> String {
        let written = archive.to_bytes().and_then(|bytes| tessera_studio_ui::platform::save_bytes(&self.download_name(), &bytes));
        match written {
            Ok(file) => crate::i18n::ta("msg.saved", &[&file]),
            Err(e) => e,
        }
    }

    /// The archive of the Instructions: the page's own (or an empty one) with the model and the notice put in.
    pub fn with_notice(&self, notice_json: String) -> Archive {
        let mut archive = self.archive.clone().unwrap_or_else(|| {
            let include = Include { model: true, stage: false, cameras: false, animation: false, notice: true, lights: false, compositions: false };
            Archive::capture(&self.name, None, Some(self.model.clone()), Some(notice_json.clone()), &Default::default(), &Default::default(), &Default::default(), include)
        });
        archive.model = Some(self.model.clone());
        archive.notice = Some(notice_json);
        archive
    }
}
