//! The model's files: loading what it needs, saving it, its archive, preparing a submission.

use super::*;
use super::versions;

impl Data {
    /// Replaces the model being edited by `text` (a file the user opened).
    pub(super) fn load_text(&mut self, name: &str, text: &str) {
        self.ws.ed = tessera_core::Editor::new(Document::from_text(text));
        self.ws.reset_view_state();
        // the draft of the document being left stays on disk for its next opening
        self.draft = None;
        self.ws.forget_clipboard();
        self.path = Some(PathBuf::from(name));
        self.archive = None;
        self.saved = self.ws.ed.doc.to_text();
        self.status.clear();
        self.pending = None;
        self.check_missing = true;
        self.parts_panel.stock = None;
        self.load_stock_beside();
    }

    /// Library files the whole model needs and the browser has not fetched yet. Never any on the
    /// desktop, where the library is read synchronously.
    pub(super) fn missing_model(&self) -> Vec<String> {
        self.missing_in(&self.ws.ed.doc.to_text())
    }

    /// Library files that placing `part` needs (a model of that one part).
    pub(super) fn missing_for(&self, part: &str) -> Vec<String> {
        self.missing_in(&format!("1 16 0 0 0 1 0 0 0 1 0 0 0 1 {part}\n"))
    }

    pub(super) fn missing_in(&self, text: &str) -> Vec<String> {
        let Some(web) = &self.web else { return Vec::new() };
        match try_load(&web.mem, &self.ws.colors, text) {
            Ok(_) => Vec::new(),
            // An `error:` entry is a real error: the build reports it.
            Err(names) => names.into_iter().filter(|n| !n.starts_with("error:")).collect(),
        }
    }

    /// Starts fetching `names` in the browser; `AppEvent::LibraryReady` follows.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn fetch(&self, names: Vec<String>, proxy: &EventLoopProxy<AppEvent>) {
        if let Some(w) = &self.web {
            crate::web::fetch_library(w.mem.clone(), w.base.clone(), names, proxy.clone());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn fetch(&self, _names: Vec<String>, _proxy: &EventLoopProxy<AppEvent>) {}

    /// Scenes of an empty model, shown while the library is being fetched.
    pub(super) fn empty_scenes(&mut self, r: &mut Renderer) -> Result<(Scene, Scene, Scene), String> {
        let blank = Document::new();
        let mut build = |ws: &mut Workspace| -> Result<Scene, String> {
            let model = ws.model(&blank)?;
            r.build_scene(&mut ws.builder, &ws.colors, &model)
        };
        Ok((build(&mut self.ws)?, build(&mut self.ws)?, build(&mut self.ws)?))
    }

    /// Writes a folder beside the model with a copy of `part` (and the sub-parts it uses) and a
    /// report of what the debugger finds in it, ready to be looked over before a submission to the
    /// LDraw Parts Tracker. The model is not touched; nothing is sent anywhere.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn prepare_submission(&mut self, part: &str) -> Result<PathBuf, String> {
        let key = normalize_file_name(part);
        let names = self.ws.ed.doc.file_names();
        let text = match names.iter().position(|n| normalize_file_name(n) == key) {
            Some(f) => self.ws.ed.doc.file_lines_of(f).into_iter().skip(1).map(|l| l.text).collect::<Vec<_>>().join("\n") + "\n",
            None => self.ws.builder.part_text(&key).ok_or_else(|| t("me.submit_nofile"))?,
        };
        let stem = key.trim_end_matches(".dat").replace(['/', '\\', ' '], "_");
        let dir = self.folder().ok_or_else(|| t("me.submit_nodir"))?.join("soumission").join(&stem);
        std::fs::create_dir_all(dir.join("s")).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(format!("{stem}.dat")), &text).map_err(|e| e.to_string())?;
        // the sub-parts it places (`s\x.dat`), copied beside it
        let mut report = String::new();
        for line in text.lines() {
            let mut w = line.split_whitespace();
            if w.next() == Some("1") {
                if let Some(sub) = line.split_whitespace().nth(14).map(|s| s.replace('\\', "/")).filter(|s| s.to_lowercase().starts_with("s/")) {
                    match self.ws.builder.part_text(&sub) {
                        Some(body) => {
                            let _ = std::fs::write(dir.join("s").join(sub.trim_start_matches("s/").trim_start_matches("S/")), body);
                        }
                        None => report.push_str(&format!("! {sub}: {}\n", t("me.submit_sub_missing"))),
                    }
                }
            }
        }
        // what the debugger finds in the file
        let doc = Document::from_text(&text);
        let known: std::cell::RefCell<std::collections::HashMap<String, bool>> = Default::default();
        let ws = std::cell::RefCell::new(&mut self.ws);
        let exists = |name: &str| *known.borrow_mut().entry(normalize_file_name(name)).or_insert_with(|| ws.borrow_mut().info(name).is_some());
        let colour = |c: i32| ws.borrow().colors.contains_key(&c);
        for i in tessera_core::check(&doc, &tessera_core::CheckEnv { part_exists: &exists, color_known: &colour, official_colors: None, nearest_color: None, part_info: None, part_connectors: None }) {
            let sev = match i.severity { tessera_core::Severity::Error => "ERR ", tessera_core::Severity::Warning => "WARN", tessera_core::Severity::Info => "info" };
            report.push_str(&format!("{sev} {} {}{}\n", t(&format!("dbg.{}", i.code)), i.subject, i.line.map_or(String::new(), |l| format!(" (l.{l})"))));
        }
        if report.is_empty() {
            report.push_str(&t("me.submit_clean"));
            report.push('\n');
        }
        report.push_str(&format!("\n{}\n", t("me.submit_note")));
        std::fs::write(dir.join("rapport.txt"), report).map_err(|e| e.to_string())?;
        Ok(dir)
    }

    /// The copy kept for a crash: by the archive when there is one, as the model is then a copy.
    #[cfg(not(target_arch = "wasm32"))]
    fn recovery_file(&self) -> Option<PathBuf> {
        let document = self.archive.as_deref().or(self.path.as_deref());
        Some(crate::recovery::file(&crate::recovery::folder()?, document, "mpd"))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn autosave(&mut self) {
        let Some(file) = self.recovery_file() else { return };
        let text = self.dirty().then(|| self.ws.ed.doc.to_text());
        self.kept.keep(file, text.as_deref());
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn recover(&mut self) {
        let Some(file) = self.recovery_file() else { return };
        self.draft = crate::recovery::Draft::find(file, &self.ws.ed.doc.to_text());
        // « Compare » on the start screen: the comparison is already open
        if tessera_studio_ui::start::COMPARE_NEXT.swap(false, std::sync::atomic::Ordering::Relaxed) && self.draft.is_some() {
            self.comparing = true;
            self.changes = self.draft.as_ref().map(crate::recovery::piece_changes).unwrap_or_default();
            self.compare_dates();
        }
    }

    /// The draft becomes the model being edited. The file stays as it was: what comes back is
    /// still to be saved.
    pub(super) fn take_draft(&mut self) {
        let Some(draft) = self.draft.take() else { return };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let text = draft.take(&mut self.kept);
            self.ws.ed = tessera_core::Editor::new(Document::from_text(&text));
            self.ws.reset_view_state();
            self.check_missing = true;
            self.status = t("recover.done");
        }
        #[cfg(target_arch = "wasm32")]
        drop(draft);
    }

    /// The history of the model on disk. None in the browser, for a model never saved, and in tests.
    fn history(&self) -> Option<versions::Store> {
        if cfg!(test) || cfg!(target_arch = "wasm32") {
            return None;
        }
        let file = self.path.as_deref()?;
        Some(versions::Store::of(&crate::config::data_dir()?, file))
    }

    /// Adds `text` to the history; a failure is logged and stops nothing.
    pub(super) fn keep_version(&mut self, kind: versions::Kind, name: &str, text: &str) {
        let Some(store) = self.history() else { return };
        if let Err(e) = store.record(kind, name, text, versions::now()) {
            crate::applog::warn(&format!("history: {e}"));
        }
        self.panels.history.stale = true;
    }

    /// What the History panel shows: the versions, and the differences with the one picked.
    pub(super) fn refresh_history(&mut self) {
        if !self.dock.is_open("history") {
            return;
        }
        let now = self.ws.ed.doc.to_text();
        let h = &self.panels.history;
        if !h.stale && h.text == now && h.file == self.path {
            return;
        }
        let store = self.history();
        let h = &mut self.panels.history;
        h.available = store.is_some();
        h.versions = store.as_ref().map(versions::Store::list).unwrap_or_default();
        h.unsaved = now != self.saved;
        h.picked = h.picked.filter(|id| h.versions.iter().any(|v| v.id == *id)).or(h.versions.first().map(|v| v.id));
        h.changes = None;
        h.too_big = false;
        if let Some(old) = store.zip(h.picked).and_then(|(s, id)| s.text(id)) {
            match versions::diff(&old, &now) {
                Some(lines) => h.changes = Some(panels::changed_lines(&lines)),
                None => h.too_big = true,
            }
        }
        h.text = now;
        h.file = self.path.clone();
        h.stale = false;
    }

    /// Goes back to version `id`: the model as it is now is kept in the history first.
    pub(super) fn restore_version(&mut self, id: u64) {
        let Some(old) = self.history().and_then(|s| s.text(id)) else { return };
        let current = self.ws.ed.doc.to_text();
        self.keep_version(versions::Kind::Saved, "", &current);
        self.ws.ed = tessera_core::Editor::new(Document::from_text(&old));
        self.ws.reset_view_state();
        self.check_missing = true;
        self.status = t("history.restored");
    }

    /// Writes version `id` beside the model.
    pub(super) fn export_version(&mut self, id: u64) {
        let Some((text, path)) = self.history().and_then(|s| s.text(id)).zip(self.path.clone()) else { return };
        let stem = path.file_stem().map_or_else(|| "model".to_string(), |s| s.to_string_lossy().into_owned());
        let extension = path.extension().map_or_else(|| "mpd".to_string(), |s| s.to_string_lossy().into_owned());
        let out = path.with_file_name(format!("{stem}-v{id}.{extension}"));
        // never over a file that is there
        let result = std::fs::OpenOptions::new().write(true).create_new(true).open(&out).and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()));
        self.status = match result {
            Ok(()) => ta("msg.saved", &[&out.display().to_string()]),
            Err(e) => ta("msg.save_failed", &[&e.to_string()]),
        };
    }

    pub(super) fn dirty(&self) -> bool {
        self.ws.ed.doc.to_text() != self.saved
    }

    /// The folder of what the user opened or saved: the archive's, or the model's.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(super) fn folder(&self) -> Option<PathBuf> {
        let file = self.archive.as_deref().or(self.path.as_deref())?;
        Some(file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf())
    }

    pub(super) fn title(&self) -> String {
        let name = self.archive.as_ref().or(self.path.as_ref()).and_then(|p| p.file_name()).map_or(t("title.untitled"), |n| n.to_string_lossy().into_owned());
        format!("{name}{}", if self.dirty() { " *" } else { "" })
    }

    pub(super) fn save(&mut self) {
        let path = self.path.clone().unwrap_or_else(|| PathBuf::from("untitled.ldr"));
        let text = self.ws.ed.doc.to_text();
        #[cfg(target_arch = "wasm32")]
        if let Some(doc) = &self.web_doc {
            let doc = crate::web_doc::WebDoc::new(&doc.name, &text, doc.archive.as_ref());
            let mut archive = doc.archive.clone().expect("a web document of the editor comes from an archive");
            archive.model = Some(doc.model.clone());
            self.status = doc.download(&archive);
            self.keep_version(versions::Kind::Saved, "", &text);
            self.saved = text;
            return;
        }
        self.status = match crate::platform::save_text(&path.to_string_lossy(), &text) {
            Ok(where_to) => {
                self.path = Some(path);
                self.save_stock_beside();
                match self.save_archive(self.archive.as_deref()) {
                    Ok(archive) => {
                        self.keep_version(versions::Kind::Saved, "", &text);
                        self.saved = text;
                        ta("msg.saved", &[&archive.unwrap_or(where_to)])
                    }
                    Err(e) => ta("msg.save_failed", &[&e]),
                }
            }
            Err(e) => ta("msg.save_failed", &[&e.to_string()]),
        };
    }

    /// Writes the model just saved into its archive, if it has one; returns the archive's name. The other parts of the
    /// archive are taken from `base`.
    pub(super) fn save_archive(&self, base: Option<&Path>) -> Result<Option<String>, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let (Some(file), Some(model)) = (&self.archive, &self.path) {
            crate::archive_io::save_model(file, model, base)?;
            crate::archive_io::finish(file, self.live_composition.as_ref(), self.include)?;
            return Ok(Some(file.display().to_string()));
        }
        let _ = base;
        Ok(None)
    }

    /// The model just opened is the copy of the archive `file`: parts are looked for beside it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn bind_archive(&mut self, file: PathBuf) {
        self.archive = Some(file);
        let found = self.find_parts_beside();
        if found > 0 {
            self.status = tn("me.stock_found", found, &[]);
        }
    }

    /// Saves into the archive `file` from now on, with what the current one holds besides the model.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn save_as_archive(&mut self, file: PathBuf) {
        let model = match crate::archive_io::work_model(&file) {
            Ok(m) => m,
            Err(e) => {
                self.status = ta("msg.save_failed", &[&e]);
                return;
            }
        };
        // read before the working folder is cleared: it may be the one the current model is in
        let notice = self.path.as_deref().and_then(crate::archive_io::read_notice);
        // what an earlier save of this name left in the working folder is not this model's
        for ext in ["stock.csv", "stock-links.txt", "notice.json"] {
            let _ = std::fs::remove_file(model.with_extension(ext));
        }
        if let Some(notice) = notice {
            let _ = std::fs::write(model.with_extension("notice.json"), notice);
        }
        let before = (self.path.clone(), self.archive.clone());
        self.path = Some(model.clone());
        self.archive = Some(file.clone());
        let text = self.ws.ed.doc.to_text();
        let written = std::fs::write(&model, &text).map_err(|e| e.to_string()).and_then(|()| {
            self.save_stock_beside();
            // the staging comes from the archive being edited (none for a plain model), never from another file
            // that `file` replaces; that one stays whole until the new archive is written
            self.save_archive(before.1.as_deref())
        });
        match written {
            Ok(_) => {
                self.saved = text;
                self.status = ta("msg.saved", &[&file.display().to_string()]);
            }
            Err(e) => {
                (self.path, self.archive) = before;
                self.status = ta("msg.save_failed", &[&e]);
            }
        }
    }

    /// The stock and its links go with the model, wherever it is saved.
    pub(super) fn save_stock_beside(&self) {
        // the browser has no file system
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (Some(path), Some(stock)) = (self.path.as_deref(), &self.parts_panel.stock) else { return };
            let _ = crate::platform::write_file(parts::Stock::beside(path), &stock.source);
            let links = stock.links_text();
            if !links.is_empty() || parts::Stock::links_beside(path).exists() {
                let _ = crate::platform::write_file(parts::Stock::links_beside(path), links);
            }
        }
    }

    /// Opens « Save as » on the model being edited.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn save_offer(&self) -> tessera_studio_ui::archive_ui::Offer {
        use tessera_studio_ui::archive_ui::{Format, Offer};
        let named = self.archive.as_deref().or(self.path.as_deref());
        let building = self.archive.is_some() || self.parts_panel.stock.is_some();
        // the format of the file being edited stays; a new model with groups is offered as an MPD
        let own = self.path.as_deref().and_then(|p| p.extension()).map(|e| e.to_string_lossy().to_lowercase());
        let format = match own.as_deref() {
            _ if building => Format::Tsra,
            Some("ldr") => Format::Ldr,
            Some("mpd") => Format::Mpd,
            _ if self.ws.ed.doc.file_names().len() > 1 => Format::Mpd,
            _ => Format::Ldr,
        };
        let base = self.archive.as_deref().and_then(|f| crate::archive_io::read(f).ok());
        let has = |live: bool, held: bool| live || held;
        let live = self.live_composition.is_some();
        let notice = self.path.as_deref().and_then(crate::archive_io::read_notice).is_some() || base.as_ref().is_some_and(|b| b.notice.is_some());
        let text = self.ws.ed.doc.to_text();
        Offer {
            name: named.and_then(|p| p.file_stem()).map_or_else(|| "model".to_string(), |n| n.to_string_lossy().into_owned()),
            folder: crate::save_folder(named),
            format,
            available: [true, has(live, base.as_ref().is_some_and(|b| b.stage.is_some())), has(live, base.as_ref().is_some_and(|b| b.cameras.is_some())), has(live, base.as_ref().is_some_and(|b| b.animation.is_some())), notice],
            details: Default::default(),
            model_locked: true,
            weight: text.len() as u64 + 4000,
            thumbnail: None,
        }
    }

    /// The file chosen in « Save as »: an archive takes the parts asked for.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn save_picked(&mut self, request: &tessera_studio_ui::archive_ui::SaveRequest) {
        self.include = Some(request.include);
        self.save_to(request.path());
        // the choice holds for the next saves of this archive: what was left out stays out
        if self.archive.is_none() {
            self.include = None;
        }
    }

    /// The panel asking where to put a model never saved; `None` when it has its place.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn closing_panel(&self) -> Option<crate::host::SavePanel> {
        if self.archive.is_some() || self.path.as_ref().is_some_and(|p| p.exists()) {
            return None;
        }
        let mut dialog = rfd::FileDialog::new().add_filter("LDraw / Tessera", &["mpd", "ldr", "tsra"]).set_file_name("model.mpd");
        if let Some(dir) = self.folder() {
            dialog = dialog.set_directory(dir);
        }
        Some(Box::new(move || dialog.save_file()))
    }

    /// « Save » asked by the closing confirmation. False when the model is still unsaved.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn save_before_closing(&mut self, place: Option<PathBuf>) -> bool {
        match place {
            Some(file) => self.save_to(file),
            None => self.save(),
        }
        !self.dirty()
    }

    /// Saves under the name chosen in « Save as ».
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn save_to(&mut self, file: PathBuf) {
        if crate::archive_io::is_archive(&file.to_string_lossy()) {
            // look for missing parts where the archive goes, before it is written
            let earlier = self.archive.replace(file.clone());
            let found = self.find_parts_beside();
            self.archive = earlier;
            self.save_as_archive(file.clone());
            self.say_found(found);
        } else {
            self.archive = None;
            self.path = Some(file.clone());
            let found = self.find_parts_beside();
            self.save();
            self.say_found(found);
        }
        // the next « Open recent » finds it
        if let Ok(abs) = std::fs::canonicalize(&file) {
            let mut settings = crate::config::Settings::load();
            settings.add_recent(&abs);
            settings.last_dir = abs.parent().map(Path::to_path_buf);
            if !cfg!(test) {
                let _ = settings.save();
            }
        }
    }
}
