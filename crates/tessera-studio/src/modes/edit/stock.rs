//! The stock: a list of parts to build with, imported, linked to the library and counted.

use super::*;

impl Data {
    /// The stock kept beside the model, if there is one.
    pub(super) fn load_stock_beside(&mut self) {
        let Some(path) = self.path.as_deref().map(parts::Stock::beside) else { return };
        if let Ok(text) = std::fs::read_to_string(&path) {
            let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().trim_end_matches(".stock.csv").to_string());
            match parts::Stock::parse(&name, &text) {
                Ok(stock) => {
                    self.set_stock(stock);
                    // a model with a list is being built from it: the panel shows it
                    self.parts_panel.tab = parts::Tab::Stock;
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let found = self.find_parts_beside();
                        if found > 0 {
                            self.status = tn("me.stock_found", found, &[]);
                        }
                    }
                }
                Err(e) => self.status = ta("me.stock_bad", &[&e]),
            }
        }
    }

    pub(super) fn set_stock(&mut self, mut stock: parts::Stock) {
        if let Some(text) = self.path.as_deref().and_then(|p| std::fs::read_to_string(parts::Stock::links_beside(p)).ok()) {
            stock.read_links(&text);
        }
        // a model that came alone still says what it is built with
        stock.links_from(&self.ws.ed.doc.substitutes());
        for i in 0..stock.lines.len() {
            stock.base[i] = tessera_core::base_parts(&stock.lines[i].part).into_iter().find(|b| self.ws.builder.part_description(b).is_some());
        }
        // the colours of the list: the names and the look come from the LDraw table (a converted list only has the codes)
        for l in &mut stock.lines {
            if let Some(def) = l.color.and_then(|c| self.ws.colors.get(&c)) {
                if l.color_name.is_empty() {
                    l.color_name = def.name.replace('_', " ");
                }
                if l.rgb.is_none() {
                    l.rgb = Some(def.value);
                }
                if def.alpha < 1.0 {
                    stock.see_through.insert(def.code);
                }
            }
        }
        self.parts_panel.taken = None;
        self.parts_panel.linking = None;
        self.parts_panel.stock = Some(stock);
        self.look_up_stock();
        self.use_model_parts();
    }

    /// Links the lines without a part to those the model brings under a longer name
    /// (`75297-1 - 42863.dat` for `42863.dat`).
    pub(super) fn use_model_parts(&mut self) {
        let names = self.ws.ed.doc.file_names();
        let Some(stock) = &mut self.parts_panel.stock else { return };
        for i in 0..stock.lines.len() {
            if !stock.missing[i] {
                continue;
            }
            let number = stock.part(i).trim_end_matches(".dat").to_string();
            let found = names.iter().map(|n| normalize_file_name(n)).find(|n| n.ends_with(".dat") && !n.contains("s/") && n.trim_end_matches(".dat").split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == number));
            if let Some(found) = found {
                stock.link(i, Some(found));
            }
        }
        self.count_stock();
    }

    /// Takes from a model the parts of the lines that have none. Returns how many it found.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn find_parts_in(&mut self, from: &Path) -> usize {
        let Ok(bytes) = std::fs::read(from) else { return 0 };
        let text = String::from_utf8_lossy(&bytes);
        let wanted: Vec<String> = self.parts_panel.stock.as_ref().map_or_else(Vec::new, |s| (0..s.lines.len()).filter(|&i| s.missing[i]).map(|i| s.part(i).to_string()).collect());
        let mut found = 0;
        for part in wanted {
            let Ok(sections) = tessera_core::extract_part(&text, part.trim_end_matches(".dat")) else { continue };
            if !self.ws.has_section(&part) {
                self.ws.embed(&sections);
                self.thumbs.forget(&part);
                found += 1;
            }
        }
        self.count_stock();
        found
    }

    /// Looks for the missing parts in the models of the same set beside the one being built.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn find_parts_beside(&mut self) -> usize {
        let Some(number) = self.parts_panel.stock.as_ref().and_then(|s| s.set_number()).map(String::from) else { return 0 };
        let Some(path) = self.path.clone() else { return 0 };
        let Some(dir) = self.folder() else { return 0 };
        let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
        let mut models: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mpd")) && p.file_name() != path.file_name())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().contains(&number)))
            .collect();
        models.sort();
        models.iter().map(|m| self.find_parts_in(m)).sum()
    }

    /// Which lines of the stock the library has, after the list or its links changed.
    pub(super) fn look_up_stock(&mut self) {
        let Some(stock) = &mut self.parts_panel.stock else { return };
        for i in 0..stock.lines.len() {
            let part = stock.part(i).to_string();
            stock.in_library[i] = self.ws.builder.part_description(&part).is_some();
        }
        self.count_stock();
    }

    /// Links a part to line `i` of the stock, and keeps the links beside the model.
    pub(super) fn link_stock(&mut self, i: usize, other: Option<String>) {
        self.parts_panel.linking = None;
        self.parts_panel.taken = None;
        let Some(stock) = &mut self.parts_panel.stock else { return };
        if i >= stock.lines.len() {
            return;
        }
        stock.link(i, other);
        if let Some(path) = self.path.as_deref().map(parts::Stock::links_beside) {
            let text = stock.links_text();
            let written = if text.is_empty() && !path.exists() { Ok(()) } else { std::fs::write(&path, text) };
            if let Err(e) = written {
                self.status = ta("msg.save_failed", &[&e.to_string()]);
            }
        }
        self.look_up_stock();
        self.parts_panel.tab = parts::Tab::Stock;
    }

    /// Takes the part of line `i` out of a `.dat` or multi-part file and puts it in the model.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn part_from_file(&mut self, i: usize, from: &Path) {
        let Some(part) = self.parts_panel.stock.as_ref().and_then(|s| s.lines.get(i)).map(|l| l.part.clone()) else { return };
        let number = part.trim_end_matches(".dat").to_string();
        let sections = std::fs::read(from).map_err(|e| e.to_string()).and_then(|b| tessera_core::extract_part(&String::from_utf8_lossy(&b), &number));
        match sections {
            Ok(sections) => {
                if !self.ws.has_section(&part) {
                    self.ws.embed(&sections);
                }
                self.thumbs.forget(&part);
                self.link_stock(i, None);
                self.status = ta("me.stock_part_added", &[&number]);
            }
            Err(e) => self.status = ta("me.stock_bad_part", &[&e]),
        }
    }

    /// What of the stock the model uses, after any change.
    pub(super) fn count_stock(&mut self) {
        // the linked mirrors follow first: their parts count too
        self.ws.sync_mirrors(&self.palette);
        if let Some(stock) = &mut self.parts_panel.stock {
            // the model itself says what it is built with (not an edit to be undone)
            self.ws.ed.doc.set_substitutes(&stock.substitutes());
            for i in 0..stock.lines.len() {
                stock.missing[i] = stock.lines[i].color.is_none() || !(stock.in_library[i] || self.ws.has_section(stock.part(i)));
            }
            let counts = tessera_core::piece_counts(&self.ws.ed.doc);
            stock.count(&counts);
            let (found, unsure) = stock.suggest_links(&counts);
            stock.suggested = (found.len(), unsure);
        }
    }

    /// The stock is a long list: the properties are folded while it is shown, and unfolded after.
    pub(super) fn make_room_for_stock(&mut self) {
        let shown = self.parts_panel.tab == parts::Tab::Stock && self.parts_panel.stock.is_some() && self.dock.is_open("parts");
        if self.parts_panel.was_shown == Some(shown) {
            return;
        }
        self.parts_panel.was_shown = Some(shown);
        let Some(properties) = self.dock.item_mut("properties") else { return };
        if shown && !properties.folded {
            properties.folded = true;
            self.parts_panel.set_folded_properties(true);
        } else if !shown && self.parts_panel.folded_properties {
            properties.folded = false;
            self.parts_panel.set_folded_properties(false);
        }
    }

    /// Says what is left of the line in hand, after one was placed.
    pub(super) fn placed_from_stock(&mut self) {
        self.count_stock();
        let (Some(i), Some(stock)) = (self.parts_panel.taken, &self.parts_panel.stock) else { return };
        let Some(line) = stock.lines.get(i) else { return };
        let number = if line.element.is_empty() { line.part.trim_end_matches(".dat") } else { &line.element };
        self.status = if stock.left(i) > 0 { ta("me.stock_in_hand", &[number, &stock.left(i).to_string()]) } else { ta("me.stock_none_left", &[number]) };
    }

    /// Writes the parts of the model (part, colour, how many) as a list in `format`, to a file chosen in a dialog.
    /// The numbers of other catalogues come from the Rebrickable data; when it is off, the formats that need it are not offered.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn export_parts(&mut self, format: tessera_core::stock_import::ExportFormat) {
        use tessera_core::stock_import::ListLine;
        let mut counts: Vec<((String, i32), u32)> = tessera_core::piece_counts(&self.ws.ed.doc).into_iter().collect();
        counts.sort();
        let lines: Vec<ListLine> = counts
            .into_iter()
            .map(|((part, color), quantity)| {
                let name = self.description(&part);
                let def = self.ws.colors.get(&color);
                ListLine { name, part: part.trim_end_matches(".dat").to_string(), color, quantity, color_name: def.map_or_else(String::new, |c| c.name.replace('_', " ")), rgb: def.map_or(0x808080, |c| c.value) }
            })
            .collect();
        self.export_lines(format, "parts", lines);
    }

    /// What is left to place of the imported list, as a list in the chosen format.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn export_missing(&mut self, format: tessera_core::stock_import::ExportFormat) {
        use tessera_core::stock_import::ListLine;
        let Some(stock) = &self.parts_panel.stock else { return };
        let lines: Vec<ListLine> = stock
            .lines
            .iter()
            .enumerate()
            .filter(|(i, l)| stock.left(*i) > 0 && l.color.is_some())
            .map(|(i, l)| ListLine { name: l.name.clone(), part: stock.part(i).trim_end_matches(".dat").to_string(), color: l.color.unwrap_or(0), quantity: stock.left(i), color_name: l.color_name.clone(), rgb: l.rgb.unwrap_or(0x808080) })
            .collect();
        self.export_lines(format, "missing", lines);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn export_lines(&mut self, format: tessera_core::stock_import::ExportFormat, suffix: &str, lines: Vec<tessera_core::stock_import::ListLine>) {
        use tessera_core::stock_import::{export, ExportFormat as F, ImportError, Maps};
        let stem = self.path.as_ref().and_then(|p| p.file_stem()).and_then(|n| n.to_str()).unwrap_or("model").to_string();
        let dir = self.panels.elements_key.as_ref().and_then(|k| k.0.clone());
        let read = |name: &str| dir.as_ref().and_then(|d| std::fs::read_to_string(d.join(name)).ok());
        let maps = match format {
            F::LdcadBin | F::Html => Maps::default(),
            F::Rebrickable => Maps::from_texts(None, read("color_mappings.csv").as_deref(), read("part_mappings.csv").as_deref()),
            F::PickABrick => Maps::from_texts(read("elements.csv").as_deref(), read("color_mappings.csv").as_deref(), read("part_mappings.csv").as_deref()),
            F::BrickLink | F::BrickStore => Maps::from_texts(None, read("color_mappings.csv").as_deref(), read("part_mappings.csv").as_deref()),
        };
        let written = match export(format, &stem, &lines, &maps) {
            Ok(w) => w,
            Err(ImportError::NeedsRebrickable(f)) => {
                self.status = ta("me.stock_needs_rb", &[f]);
                return;
            }
            Err(ImportError::Bad(e)) => {
                self.status = e;
                return;
            }
        };
        let ext = format.extension();
        let dialog = rfd::FileDialog::new().set_title(t("me.export_list")).set_file_name(format!("{stem}-{suffix}.{ext}")).add_filter(ext.to_uppercase(), &[ext]);
        let count = lines.len();
        self.asked.start(move || {
            let picked = dialog.save_file();
            Box::new(move |d: &mut Data| {
                let Some(file) = picked else { return };
                d.status = match crate::platform::write_file(&file, &written.text) {
                    Ok(()) => {
                        let mut s = ta("me.export_done", &[&file.to_string_lossy(), &count.to_string()]);
                        if written.skipped > 0 {
                            s = format!("{s} · {}", ta("me.export_skipped", &[&written.skipped.to_string()]));
                        }
                        if written.numbers_unconverted {
                            s = format!("{s} · {}", t("me.export_raw"));
                        }
                        s
                    }
                    Err(e) => format!("{}: {e}", file.display()),
                };
            }) as Then
        });
    }

    /// Reads a part list and keeps a copy beside the model.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn import_stock(&mut self, from: &Path) {
        // the Rebrickable data converts the numbers of other catalogues; off, the formats that need it say so
        let rebrickable = self.panels.elements_key.as_ref().and_then(|k| k.0.clone());
        match parts::read_list(from, rebrickable.as_deref()) {
            Ok(done) => {
                let text = done.stock.source.clone();
                let lines = done.stock.lines.len();
                self.set_stock(done.stock);
                self.parts_panel.tab = parts::Tab::Stock;
                self.dock.open("parts");
                let found = self.find_parts_beside();
                self.status = ta("me.stock_loaded", &[&lines.to_string()]);
                if found > 0 {
                    self.status = format!("{} · {}", self.status, tn("me.stock_found", found, &[]));
                }
                if done.skipped > 0 {
                    self.status = format!("{} · {}", self.status, ta("me.stock_skipped", &[&done.skipped.to_string()]));
                }
                if done.colors_unconverted {
                    self.status = format!("{} · {}", self.status, t("me.stock_colors_raw"));
                }
                if let Some(copy) = self.path.as_deref().map(parts::Stock::beside) {
                    if let Err(e) = crate::platform::write_file(&copy, text) {
                        self.status = ta("msg.save_failed", &[&e.to_string()]);
                    }
                }
            }
            Err(e) => self.status = ta("me.stock_bad", &[&e]),
        }
    }

    /// The parts the model uses, with how many and where they come from (for the parts panel).
    pub(super) fn model_parts(&mut self) -> Vec<parts::ModelPart> {
        let mut by_part: std::collections::BTreeMap<String, u32> = Default::default();
        for ((part, _), n) in tessera_core::piece_counts(&self.ws.ed.doc) {
            *by_part.entry(part).or_default() += n;
        }
        let sections: Vec<String> = self.ws.ed.doc.file_names().iter().map(|n| normalize_file_name(n)).collect();
        by_part
            .into_iter()
            .map(|(part, count)| {
                let origin = if sections.contains(&part) {
                    tessera_core::PartOrigin::Model
                } else {
                    *self.origins.entry(part.clone()).or_insert_with(|| self.ws.builder.part_origin(&part))
                };
                let description = self.description(&part);
                parts::ModelPart { part, description, count, origin }
            })
            .collect()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn say_found(&mut self, found: usize) {
        if found > 0 {
            self.status = format!("{} · {}", self.status, tn("me.stock_found", found, &[]));
        }
    }
}
