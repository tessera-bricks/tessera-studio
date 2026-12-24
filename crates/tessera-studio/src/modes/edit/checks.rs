//! The checks of the model and what they point at.

use super::*;

impl Data {
    /// The model of a file (or of an archive) opened for a check, without a window: its problems are found.
    /// `rebrickable`: a folder of Rebrickable CSV files that replaces the one of the settings.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn open_checked(file: &str, ldraw: &Path, rebrickable: Option<&Path>) -> Result<Data, String> {
        // an archive holds the model: check that one
        let extracted = if crate::archive_io::is_archive(file) {
            let archive = crate::archive_io::read(Path::new(file))?;
            crate::archive_io::extract_model(&archive, Path::new(file))?.ok_or(format!("{file}: no model in the archive"))?
        } else {
            Path::new(file).to_path_buf()
        };
        let mut data = Data::open(Some(&extracted.to_string_lossy()), ldraw)?;
        match rebrickable {
            Some(dir) => {
                let moulds = crate::config::Settings::load().rebrickable_moulds;
                let mut elements = crate::library::load_rebrickable(dir, moulds)?.elements;
                elements.add_equivalents(&tessera_core::colors::rubber_bases(&data.ws.colors));
                data.panels.elements = Some(std::rc::Rc::new(elements));
            }
            None => data.poll_settings(true),
        }
        data.analyze();
        Ok(data)
    }

    /// The problems found, and the names of the files (taken: the list is left empty).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn take_issues(&mut self) -> (Vec<tessera_core::Issue>, Vec<String>) {
        (std::mem::take(&mut self.panels.issues), self.ws.ed.doc.file_names())
    }

    /// A picture of each problem that is about a part (`None` for the others, and for what goes past `per_file` in
    /// a file): the part framed with its surroundings, outlined, in each of `looks`. JPEG bytes.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn problem_pictures(&mut self, issues: &[tessera_core::Issue], looks: &[tessera_render::Look], per_file: usize, size: (u32, u32)) -> Result<Vec<Option<Vec<Vec<u8>>>>, String> {
        let (device, queue) = headless_device()?;
        let mut r = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        let mut taken: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        let mut out = Vec::with_capacity(issues.len());
        for it in issues {
            let n = taken.entry(it.file).or_insert(0);
            let id = it.line.and_then(|l| self.ws.ed.doc.file_lines_of(it.file).into_iter().find(|v| v.line == l)).and_then(|v| v.id);
            let Some(id) = id.filter(|_| *n < per_file && !matches!(it.code, "unplaced" | "cycle" | "bad_line" | "empty_step")) else {
                out.push(None);
                continue;
            };
            *n += 1;
            self.ws.goto_file(it.file);
            self.ws.select_many(&[id]);
            let (scene, sel, primary) = self.scenes(&mut r)?;
            let aspect = size.0 as f32 / size.1 as f32;
            let mut cam = fit_camera(&scene, &sel, aspect);
            cam.yaw = 0.7;
            cam.pitch = 0.5;
            // the part and what is around it
            cam.fit_to_points(sel.fit_points(), aspect);
            cam.distance *= 2.0;
            let mut pictures = Vec::new();
            for &look in looks {
                r.set_look(look);
                let views = [View { scene: &scene, camera: &cam, rect: None, backdrop: None }, View { scene: &sel, camera: &cam, rect: None, backdrop: None }];
                let pixels = r
                    .picture_start(size, |r, v, size| {
                        r.render(v, size, [0.008, 0.01, 0.014], &views);
                        r.outline(v, size, &Outline { occluders: &[&scene, &sel], selected: &sel, primary: &primary, camera: &cam, rect: None, scale: 1.0 });
                    })
                    .wait(r.device())?;
                // a JPEG: the thin lines of the ghost make a PNG ten times heavier
                let rgb: Vec<u8> = pixels.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
                let mut jpg = Vec::new();
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 82).encode(&rgb, size.0, size.1, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())?;
                pictures.push(jpg);
            }
            out.push(Some(pictures));
        }
        r.set_look(tessera_render::Look::Color);
        Ok(out)
    }

    /// The debugger: looks the whole document over, keeps what it found and shows the first problem.
    pub(super) fn analyze(&mut self) {
        use std::cell::RefCell;
        self.forget_stale_ghosts();
        let known: RefCell<std::collections::HashMap<String, bool>> = RefCell::new(Default::default());
        // a copy to read while the checks ask the workspace about parts
        let doc = self.ws.ed.doc.clone();
        self.panels.analysed = doc.to_text();
        let ws = RefCell::new(&mut self.ws);
        let exists = |name: &str| {
            let key = normalize_file_name(name);
            *known.borrow_mut().entry(key).or_insert_with(|| ws.borrow_mut().info(name).is_some())
        };
        let colour = |c: i32| ws.borrow().colors.contains_key(&c);
        let info_of = |name: &str| ws.borrow_mut().info(name);
        let connectors_of = |name: &str| tessera_core::connect::connectors(ws.borrow_mut().builder.resolver_mut(), &normalize_file_name(name)).ok();
        let elements = self.panels.elements.clone();
        // the closest official colour: by eye (weighted RGB), and see-through stays see-through
        let table: Vec<(i32, [f32; 3], bool)> = ws.borrow().colors.values().map(|c| (c.code, [(c.value >> 16 & 255) as f32, (c.value >> 8 & 255) as f32, (c.value & 255) as f32], c.alpha < 1.0)).collect();
        let nearest = |from: i32, among: &[i32]| -> Option<i32> {
            let me = table.iter().find(|c| c.0 == from)?;
            among
                .iter()
                .filter_map(|code| table.iter().find(|c| c.0 == *code))
                .map(|c| {
                    let (dr, dg, db) = (c.1[0] - me.1[0], c.1[1] - me.1[1], c.1[2] - me.1[2]);
                    let mean = (c.1[0] + me.1[0]) / 2.0;
                    let d = (2.0 + mean / 256.0) * dr * dr + 4.0 * dg * dg + (2.0 + (255.0 - mean) / 256.0) * db * db;
                    (c.0, d + if c.2 != me.2 { 60_000.0 } else { 0.0 })
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|c| c.0)
        };
        let official = |part: &str| elements.as_ref().and_then(|e| e.colors_of(part)).map(<[i32]>::to_vec);
        let issues = tessera_core::check(&doc, &tessera_core::CheckEnv { part_exists: &exists, color_known: &colour, official_colors: elements.is_some().then_some(&official as &dyn Fn(&str) -> Option<Vec<i32>>), nearest_color: Some(&nearest), part_info: Some(&info_of), part_connectors: Some(&connectors_of) });
        let was = self.panels.picked.and_then(|i| self.panels.issues.get(i)).map(|i| (i.code, i.file, i.line, i.subject.clone()));
        self.panels.issues = issues;
        // keep the same problem chosen when it is still there
        self.panels.picked = was.and_then(|w| self.panels.issues.iter().position(|i| (i.code, i.file, i.line, i.subject.clone()) == w)).or(if self.panels.issues.is_empty() { None } else { Some(0) });
        if let Some(i) = self.panels.picked {
            self.pick_issue(i);
        } else {
            // nothing wrong: the text of the file being edited
            self.panels.source_file = self.ws.ed.doc.active();
            self.panels.source = self.ws.ed.doc.file_lines_of(self.panels.source_file);
        }
        // the File panel stays on the file chosen in it, whatever the first problem is
        if let Some(f) = self.panels.chosen_file {
            if self.panels.source_file != f {
                self.panels.picked = self.panels.issues.iter().position(|i| i.file == f);
                self.panels.source_file = f;
                self.panels.source = self.ws.ed.doc.file_lines_of(f);
            }
        }
    }

    /// Notes how many lines `file` has now, for the ghosts of that file.
    pub(super) fn ghosts_in_step(&mut self, file: usize) {
        let n = self.ws.ed.doc.file_lines_of(file).len();
        for g in self.panels.ghosts.iter_mut().filter(|g| g.file == file) {
            g.lines = n;
        }
    }

    /// Drops the ghosts of a file that something else changed (the place they go back to is lost).
    pub(super) fn forget_stale_ghosts(&mut self) {
        let doc = &self.ws.ed.doc;
        self.panels.ghosts.retain(|g| g.lines == doc.file_lines_of(g.file).len());
    }

    /// Shows the text of the file again, and looks the document over.
    pub(super) fn refresh_source(&mut self) {
        self.analyze();
    }

    /// The File panel shows the text or the problems: they follow the edits.
    pub(super) fn refresh_file_panel(&mut self) {
        if self.panels.file_tab != panels::FileTab::Info && self.dock.is_open("header") {
            if self.ws.ed.doc.to_text() != self.panels.analysed {
                self.analyze();
            }
            // what is selected in the model is lit in the text, which shows its file and scrolls to it
            if self.ws.selection() != self.panels.sel_ids.as_slice() {
                self.panels.sel_ids = self.ws.selection().to_vec();
                let active = self.ws.ed.doc.active();
                if self.panels.file_tab == panels::FileTab::Text && !self.panels.sel_ids.is_empty() {
                    if self.panels.source_file != active {
                        self.panels.source_file = active;
                        self.panels.source = self.ws.ed.doc.file_lines_of(active);
                    }
                    self.panels.sel_scroll = true;
                }
            }
        }
    }

    /// Takes the user to what an issue is about: the part (selected and framed), or the header panel with
    /// the missing fields blinking. Returns true when the selection changed.
    pub(super) fn show_issue(&mut self, i: usize) -> bool {
        let Some(it) = self.panels.issues.get(i).cloned() else { return false };
        match it.code {
            "header_incomplete" | "name_differs" => {
                self.ws.goto_file(it.file);
                let keys: Vec<String> = if it.code == "name_differs" { vec!["Name".into()] } else { it.subject.split(", ").map(String::from).collect() };
                self.panels.header_flash = Some(panels::HeaderFlash { start: None, keys });
                self.dock.open("header");
                true
            }
            "unplaced" | "cycle" | "bad_line" | "empty_step" => false,
            // a colour the part never came in: the part, and its colours in the palette
            "color_not_official" => {
                let Some(id) = it.line.and_then(|l| self.ws.ed.doc.file_lines_of(it.file).into_iter().find(|v| v.line == l)).and_then(|v| v.id) else { return false };
                self.ws.goto_file(it.file);
                self.ws.select_many(&[id]);
                self.want_frame = true;
                if let Some(part) = self.ws.ed.doc.get(id).map(|p| p.part.clone()) {
                    self.panels.palette.tab = palette::Tab::Official;
                    self.panels.palette.search = format!("piece:{}", part.rsplit_once('.').map_or(part.as_str(), |s| s.0));
                    self.dock.open("palette");
                }
                true
            }
            _ => {
                let Some(id) = it.line.and_then(|l| self.ws.ed.doc.file_lines_of(it.file).into_iter().find(|v| v.line == l)).and_then(|v| v.id) else { return false };
                self.ws.goto_file(it.file);
                self.ws.select_many(&[id]);
                self.want_frame = true;
                true
            }
        }
    }

    pub(super) fn pick_issue(&mut self, i: usize) {
        if let Some(it) = self.panels.issues.get(i) {
            self.panels.source_file = it.file;
            self.panels.source = self.ws.ed.doc.file_lines_of(it.file);
            self.panels.picked = Some(i);
        }
    }
}
