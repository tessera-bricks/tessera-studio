//! What the panels list: the model's lines, the breadcrumb of the groups, the colours.

use super::*;

impl Data {
    /// The kind of each colour: 0 solid, 1 transparent (crystal), 2 pattern (glitter, speckle), plus
    /// [`palette::TRANSLUCENT`] when the colour lets light through: the groups of the Official colours.
    pub(super) fn color_kinds(table: &ColorTable) -> std::collections::HashMap<i32, u8> {
        table
            .values()
            .map(|c| {
                let name = c.name.to_lowercase();
                let pattern = c.finish == Some(tessera_core::colors::Finish::Material) || name.contains("glitter") || name.contains("speckle");
                (c.code, (if pattern { 2 } else if c.alpha < 1.0 { 1 } else { 0 }) | if c.alpha < 1.0 { palette::TRANSLUCENT } else { 0 })
            })
            .collect()
    }

    pub(super) fn description(&mut self, part: &str) -> String {
        if !self.descriptions.contains_key(part) {
            let text = self.ws.builder.part_description(part).unwrap_or_default();
            self.descriptions.insert(part.to_string(), text.split_whitespace().collect::<Vec<_>>().join(" "));
        }
        self.descriptions[part].clone()
    }

    pub(super) fn rgb(&self, code: i32) -> u32 {
        if (0x200_0000..0x300_0000).contains(&code) {
            return code as u32 & 0xff_ffff;
        }
        self.ws.colors.get(&code).map_or(0x808080, |c| c.value)
    }

    /// The breadcrumb: always there; the badge and the way out only while a sub-model is edited.
    pub(super) fn crumbs(&self) -> Option<Crumbs> {
        let names = self.ws.ed.doc.file_names();
        let active = self.ws.ed.doc.active();
        let entered = self.ws.entered();
        let name = |i: usize| if i == 0 { t("me.main_model") } else { names.get(i).map_or_else(String::new, |n| n.rsplit_once('.').map_or(n.clone(), |s| s.0.to_string())) };
        let from = self.ws.entered_from();
        let mut levels = vec![from];
        levels.extend(entered.iter().copied());
        // a sub-model taken from the list: the main model is not above it, but is shown to go back to
        if from != 0 {
            levels.insert(0, 0);
        }
        let file_of = |part: &str| self.ws.group_named(part);
        // the sub-models a file places, in order, once each
        let children = |f: usize| -> Vec<usize> {
            let mut out: Vec<usize> = Vec::new();
            for p in self.ws.ed.doc.parts_of(f) {
                if let Some(c) = file_of(&p.part).filter(|c| *c != f && !out.contains(c)) {
                    out.push(c);
                }
            }
            out
        };
        let entry = |f: usize, current: bool| {
            let subs = children(f);
            let parts = self.ws.ed.doc.parts_of(f).filter(|p| file_of(&p.part).is_none()).count();
            LevelEntry { file: f, name: name(f), subs: subs.len(), parts, current }
        };
        let options: Vec<Vec<LevelEntry>> = levels
            .iter()
            .enumerate()
            .map(|(l, &f)| {
                if l == 0 {
                    return vec![entry(f, true)];
                }
                let mut files = children(levels[l - 1]);
                if !files.contains(&f) {
                    files.push(f);
                }
                files.into_iter().map(|c| entry(c, c == f)).collect()
            })
            .collect();
        Some(Crumbs {
            names: levels.iter().map(|&f| name(f)).collect(),
            copies: self.ws.ed.doc.instances_of(active).len(),
            entered: !entered.is_empty(),
            local: active != 0 || !entered.is_empty(),
            levels,
            options,
        })
    }

    /// A click on level `n` of the breadcrumb.
    pub(super) fn go_up(&mut self, level: usize) -> bool {
        let extra = usize::from(self.ws.entered_from() != 0);
        if level >= extra {
            return self.ws.leave_to(level - extra);
        }
        // back to the main model from a sub-model taken from the list
        self.ws.goto_file(0)
    }

    /// What the panels show for the document as it is now.
    pub(super) fn editor_view(&mut self) -> EditorView {
        self.refresh_history();
        self.refresh_file_panel();
        let names = self.ws.ed.doc.file_names();
        let lines: Vec<Placed> = self.ed_lines();
        let mut rows = Vec::with_capacity(lines.len());
        for p in &lines {
            let file = self.ws.group_named(&p.part);
            let open = file.is_some() && self.unfolded.contains(&p.id);
            let row = self.row(&p.part, p.color, file.map(|f| (names[f].clone(), self.ws.ed.doc.parts_of(f).count())));
            rows.push(Row { id: Some(p.id), open, selected: self.ws.is_selected(p.id), hidden: self.ws.is_hidden(p.id), locked: self.ws.is_locked(p.id), ..row });
            if let (true, Some(f)) = (open, file) {
                let inside: Vec<Placed> = self.ws.ed.doc.parts_of(f).cloned().collect();
                for q in inside {
                    let sub = self.ws.group_named(&q.part).map(|g| (names[g].clone(), self.ws.ed.doc.parts_of(g).count()));
                    let row = self.row(&q.part, q.color, sub);
                    rows.push(Row { depth: 1, file: None, owner: Some(p.id), inner: Some(q.id), selected: self.ws.is_selected(p.id), ..row });
                }
            }
        }
        let held = self.with_children(lines.clone());
        let unofficial = self.ws.unofficial_among(held.iter().map(|p| p.part.as_str()));
        let unofficial_count = held.iter().filter(|p| unofficial.contains(&p.part)).count();
        let counts = [held.len(), held.iter().map(|p| p.part.as_str()).collect::<std::collections::HashSet<_>>().len(), names.len().saturating_sub(1), self.ws.ed.doc.step_count() as usize];
        for row in &mut rows {
            row.unofficial = match row.file {
                None if row.rgb.is_some() => usize::from(unofficial.contains(&row.part)),
                _ => {
                    let inside = self.ws.group_named(&row.part).map(|f| self.ws.ed.doc.parts_of(f).cloned().collect()).unwrap_or_default();
                    self.with_children(inside).iter().filter(|p| unofficial.contains(&p.part)).count()
                }
            };
        }
        let props = self.ws.primary().and_then(|id| self.ws.ed.doc.get(id).cloned()).map(|p| {
            let position = self.ws.position_from(self.base).unwrap_or([p.matrix[3], p.matrix[7], p.matrix[11]]);
            let others: Vec<[f64; 3]> = self.ws.selection().iter().filter_map(|id| self.ws.ed.doc.get(*id)).map(|q| [q.matrix[3], q.matrix[7], q.matrix[11]]).collect();
            let own = [p.matrix[3], p.matrix[7], p.matrix[11]];
            let mixed = [0, 1, 2].map(|k| others.iter().any(|o| (o[k] - own[k]).abs() > 1e-6));
            let color_name = self.ws.colors.get(&p.color).map_or_else(|| p.color.to_string(), |c| c.name.replace('_', " "));
            let clash = if self.ws.selection().len() == 1 {
                self.ws.clash_of(p.id).map(|c| {
                    let file_name = names.get(c.file).map(|n| if n.is_empty() { t("me.main_model") } else { n.clone() }).unwrap_or_default();
                    let distance = c.way_out.iter().map(|v| v * v).sum::<f64>().sqrt();
                    crate::modes::edit::panels::ClashView { id: c.id, file: c.file, part: c.part, file_name, distance }
                })
            } else {
                None
            };
            Props { clash, count: self.ws.selection().len(), description: self.description(&p.part), part: p.part.clone(), color: p.color, color_name, position, mixed, angles: crate::workspace::orientation(&p.matrix), base: self.base, referenced: self.ws.reference_line().is_some(), axes: self.axes }
        });
        let steps = self.ws.ed.doc.part_steps();
        let row_steps = rows.iter().map(|r| r.id.and_then(|id| steps.get(&id).copied()).unwrap_or(0)).collect();
        let (active, header) = (self.ws.ed.doc.active(), self.ws.ed.doc.header(self.ws.ed.doc.active()));
        let file_name = names.get(active).map(|n| if n.is_empty() { t("me.main_model") } else { n.clone() }).unwrap_or_default();
        let tally = |ls: Vec<Placed>| -> Vec<(i32, usize)> {
            let mut used: std::collections::HashMap<i32, usize> = Default::default();
            for l in &ls {
                *used.entry(l.color).or_default() += 1;
            }
            used.into_iter().collect()
        };
        let colors_used = tally(self.with_children(lines.clone()));
        let colors_sel = tally(self.with_children(self.selected_lines()));
        let other_headers = self.ws.ed.doc.model_headers().into_iter().filter(|(f, _)| *f != active).map(|(_, h)| h).collect();
        EditorView { unofficial_count, counts, unofficial: self.ws.unofficial, other_headers, colors_used, colors_sel, header, file_name, row_steps, tool: self.tool, rows, props, steps: (self.ws.ed.doc.step_count(), self.ws.view_step()), step_sizes: self.ws.ed.doc.step_sizes(), build_step: self.ws.build_step(), grid: self.ws.grid, angle: self.angle, ghost_rest: self.ws.ghost_rest }
    }

    pub(super) fn selected_lines(&self) -> Vec<Placed> {
        self.ws.selection().iter().filter_map(|id| self.ws.ed.doc.get(*id).cloned()).collect()
    }

    /// The lines and, for the sub-models among them, everything they hold (to any depth).
    pub(super) fn with_children(&self, roots: Vec<Placed>) -> Vec<Placed> {
        let mut out = Vec::new();
        let mut stack: Vec<(Placed, u8)> = roots.into_iter().map(|p| (p, 0)).collect();
        while let Some((p, depth)) = stack.pop() {
            if let Some(f) = self.ws.group_named(&p.part).filter(|_| depth < 16) {
                stack.extend(self.ws.ed.doc.parts_of(f).cloned().map(|q| (q, depth + 1)));
            }
            out.push(p);
        }
        out
    }

    pub(super) fn ed_lines(&self) -> Vec<Placed> {
        self.ws.ed.doc.parts().cloned().collect()
    }

    /// A tree line for a part, or for a sub-model (`file`: its name and how many lines it holds).
    pub(super) fn row(&mut self, part: &str, color: i32, file: Option<(String, usize)>) -> Row {
        let stem = part.rsplit_once('.').map_or(part, |s| s.0).to_string();
        let (label, rgb, count, file) = match file {
            Some((name, count)) => (name.rsplit_once('.').map_or(name.clone(), |s| s.0.to_string()), None, Some(count), Some(name)),
            None => (format!("{stem}  {}", self.description(part)), Some(self.rgb(color)), None, None),
        };
        let unavailable = rgb.is_some() && color != 16 && color != 24 && self.panels.elements.as_ref().and_then(|e| e.colors_of(part)).is_some_and(|cs| !cs.contains(&color));
        let color_label = self.ws.colors.get(&color).map_or(format!("({color})"), |c| format!("{} ({color})", c.name.replace('_', " ")));
        Row { id: None, owner: None, inner: None, file, depth: 0, label, rgb, color_label, part: part.to_string(), unavailable, count, open: false, selected: false, hidden: false, locked: false, unofficial: 0 }
    }

    /// Takes the parts list when the thread that reads it has finished.
    pub(super) fn poll_palette(&mut self) {
        let Some(rx) = &self.palette_job else { return };
        match rx.try_recv() {
            Ok(list) => {
                self.haystack = list.iter().map(|(n, d)| format!("{} {}", n.to_lowercase(), d.to_lowercase())).collect();
                self.palette = list;
                self.palette_job = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.palette_job = None,
        }
    }

    /// Rebuilds the scenes: everything but the selection, the selection alone, and its primary line
    /// (only used for the heavier outline).
    /// The scenes that outline the chosen part of the list of differences: in the saved model, and in the draft.
    pub(super) fn focus_outlines(&mut self, r: &mut Renderer) -> (Option<Scene>, Option<Scene>) {
        let Some(c) = self.focus.and_then(|i| self.changes.0.get(i)).cloned() else { return (None, None) };
        let near = |p: &tessera_core::edit::Placed, at: [f64; 3]| p.part.eq_ignore_ascii_case(&c.part) && (p.matrix[3] - at[0]).abs() < 0.6 && (p.matrix[7] - at[1]).abs() < 0.6 && (p.matrix[11] - at[2]).abs() < 0.6;
        let find = |doc: &Document, at: Option<[f64; 3]>| -> Option<u64> {
            let at = at?;
            (0..doc.file_names().len().max(1)).find_map(|f| doc.parts_of(f).find(|p| near(p, at)).map(|p| p.id))
        };
        use crate::recovery::Sign;
        // where the part is in each: a part that came is only in the draft, one that went only in the saved model
        let (here, there) = match c.sign {
            Sign::Added => (None, c.at),
            Sign::Removed => (c.at, None),
            Sign::Changed => (c.old_at.or(c.at), c.at),
        };
        let cur = find(&self.ws.ed.doc, here).and_then(|id| {
            let before = self.ws.selection().to_vec();
            self.ws.select_only(Some(id));
            let built = self.ws.display().and_then(|shown| r.build_scene(&mut self.ws.builder, &self.ws.colors, &shown.selected));
            self.ws.select_many(&before);
            built.ok()
        });
        let draft = self.draft.as_ref().map(|d| d.text.clone()).and_then(|text| {
            self.ws.with_document(Document::from_text(&text), |ws| {
                let id = find(&ws.ed.doc, there)?;
                ws.select_only(Some(id));
                let shown = ws.display().ok()?;
                r.build_scene(&mut ws.builder, &ws.colors, &shown.selected).ok()
            })
        });
        (cur, draft)
    }

    /// The dates written on the views of the comparison.
    pub(super) fn compare_dates(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let saved = self.path.as_ref().and_then(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
            let drafted = self.draft.as_ref().and_then(|d| d.modified);
            self.dates = (saved.map(tessera_studio_ui::start::date_text).unwrap_or_default(), drafted.map(tessera_studio_ui::start::date_text).unwrap_or_default());
        }
    }

    /// How many differences with the draft each file of the model has (empty when nothing is compared).
    pub(super) fn file_diffs(&self) -> Vec<usize> {
        if !self.comparing {
            return vec![];
        }
        let names = self.ws.ed.doc.file_names();
        let mut counts = vec![0; names.len()];
        for c in &self.changes.0 {
            let at = if c.file.is_empty() || names.first().is_some_and(|n| n.eq_ignore_ascii_case(&c.file)) { Some(0) } else { names.iter().position(|n| n.eq_ignore_ascii_case(&c.file)) };
            if let Some(i) = at {
                counts[i] += 1;
            }
        }
        counts
    }

    /// The scene of the draft, built with the model's own library and geometry.
    pub(super) fn draft_scene(&mut self, r: &mut Renderer, text: &str) -> Result<Scene, String> {
        let doc = Document::from_text(text);
        // the file looked at in the saved model is the one the draft shows
        let active = self.ws.ed.doc.file_names().get(self.ws.ed.doc.active()).filter(|_| self.ws.ed.doc.active() > 0).cloned();
        self.ws.with_document(doc, |ws| {
            if let Some(f) = active.and_then(|a| ws.ed.doc.file_names().iter().position(|n| !n.is_empty() && n.eq_ignore_ascii_case(&a))) {
                ws.goto_file(f);
            }
            let shown = ws.display()?;
            r.build_scene(&mut ws.builder, &ws.colors, &shown.rest)
        })
    }

    pub(super) fn scenes(&mut self, r: &mut Renderer) -> Result<(Scene, Scene, Scene), String> {
        self.count_stock();
        let shown = self.ws.display()?;
        let ws = &mut self.ws;
        let mut build = |model| r.build_scene(&mut ws.builder, &ws.colors, model);
        let out = (build(&shown.rest)?, build(&shown.selected)?, build(&shown.primary)?);
        self.reference_scene = Some(build(&shown.reference)?);
        Ok(out)
    }
}
