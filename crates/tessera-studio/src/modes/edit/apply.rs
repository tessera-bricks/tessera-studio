//! Carries out what the panels, menus and keys ask for.

use super::*;

impl Data {
    /// Applies what the panels asked for. Returns true if the document or selection changed.
    pub(super) fn apply(&mut self, actions: Vec<Action>) -> bool {
        let mut changed = false;
        if !actions.is_empty() {
            self.status.clear();
        }
        for a in actions {
            changed = true;
            // looking at the draft: only the choice about it is carried out
            if self.comparing && !matches!(a, Action::TakeDraft | Action::IgnoreDraft | Action::CompareDraft(_) | Action::FocusPiece(_) | Action::SetFile(_)) {
                changed = false;
                continue;
            }
            match a {
                Action::TakeDraft => {
                    self.comparing = false;
                    self.take_draft()
                }
                Action::IgnoreDraft => {
                    self.comparing = false;
                    if let Some(draft) = self.draft.take() {
                        draft.ignore();
                    }
                    changed = false;
                }
                Action::FocusPiece(i) => {
                    // a part of another file: that file is shown first, in both views
                    let file = self.changes.0.get(i).map(|c| c.file.clone()).unwrap_or_default();
                    let names = self.ws.ed.doc.file_names();
                    let target = if file.is_empty() || names.first().is_some_and(|n| n.eq_ignore_ascii_case(&file)) { Some(0) } else { names.iter().position(|n| n.eq_ignore_ascii_case(&file)) };
                    changed = target.is_some_and(|f| f != self.ws.ed.doc.active() && self.ws.goto_file(f));
                    self.focus = Some(i);
                    self.focus_camera = true;
                    self.focus_scenes = true;
                }
                Action::CompareDraft(on) => {
                    self.focus = None;
                    self.focus_distance = None;
                    self.comparing = on && self.draft.is_some();
                    if self.comparing {
                        self.changes = self.draft.as_ref().map(crate::recovery::piece_changes).unwrap_or_default();
                        self.compare_dates();
                    }
                    changed = false;
                }
                // the part chosen for a line of the stock
                Action::Add(part) if self.parts_panel.linking.is_some() => {
                    let Some(i) = self.parts_panel.linking else { continue };
                    self.link_stock(i, Some(part));
                    changed = false;
                }
                Action::Link(i, other) => {
                    self.link_stock(i, other);
                    changed = false;
                }
                Action::LinkSuggested => {
                    let found = match &self.parts_panel.stock {
                        Some(s) => s.suggest_links(&tessera_core::piece_counts(&self.ws.ed.doc)).0,
                        None => Vec::new(),
                    };
                    let n = found.len();
                    for (i, part) in found {
                        self.link_stock(i, Some(part));
                    }
                    self.status = ta("me.stock_linked", &[&n.to_string()]);
                    changed = false;
                }
                Action::LinkPick(i) => {
                    self.parts_panel.linking = Some(i);
                    self.parts_panel.taken = None;
                    // the part to link to is picked in the library
                    self.parts_panel.tab = parts::Tab::Library;
                    changed = false;
                }
                // the window opens the file dialog; the scenes then follow the model
                Action::LinkFile(_) | Action::FindParts => {}
                Action::Add(part) if self.panels.replacing => {
                    let missing = self.missing_for(&part);
                    if !missing.is_empty() {
                        self.pending = Some(Action::Add(part));
                        self.to_fetch = missing;
                        changed = false;
                        continue;
                    }
                    self.panels.replacing = false;
                    changed = self.ws.replace_selected(&part);
                    if changed {
                        self.parts_panel.used(&part);
                    }
                }
                Action::Add(part) => {
                    // In the browser the part's files may not be here yet: wait for them.
                    let missing = self.missing_for(&part);
                    if !missing.is_empty() {
                        self.pending = Some(Action::Add(part));
                        self.to_fetch = missing;
                        changed = false;
                        continue;
                    }
                    self.last_part = Some(part.clone());
                    self.parts_panel.used(&part);
                    self.parts_panel.taken = None;
                    let t = self.camera_target;
                    if self.ws.add(&part, self.color, -t.x as f64, t.z as f64).is_none() {
                        self.status = crate::i18n::ta("me.part_failed", &[&part]);
                        changed = false;
                    }
                }
                // replacing the selection: the part goes in at once, nothing is held
                Action::Hold(part) if self.panels.replacing => {
                    let missing = self.missing_for(&part);
                    if !missing.is_empty() {
                        self.pending = Some(Action::Hold(part));
                        self.to_fetch = missing;
                        changed = false;
                        continue;
                    }
                    self.panels.replacing = false;
                    changed = self.ws.replace_selected(&part);
                    if changed {
                        self.parts_panel.used(&part);
                    }
                }
                Action::Hold(part) => {
                    // the files of the part may not be here yet (browser): wait for them
                    let missing = self.missing_for(&part);
                    if !missing.is_empty() {
                        self.pending = Some(Action::Hold(part));
                        self.to_fetch = missing;
                        changed = false;
                        continue;
                    }
                    self.last_part = Some(part.clone());
                    self.parts_panel.taken = None;
                    self.status = ta("me.hold_hint", &[part.trim_end_matches(".dat")]);
                    self.hold = Some(part);
                    changed = false;
                }
                Action::Open => changed = false, // handled by the window, which owns the event proxy
                Action::ReplaceColor(from, to, in_selection) => {
                    let roots = if in_selection { self.selected_lines() } else { self.ed_lines() };
                    let ids: Vec<u64> = self.with_children(roots).iter().filter(|p| p.color == from).map(|p| p.id).collect();
                    changed = !ids.is_empty();
                    if changed {
                        self.ws.ed.edit(|d| {
                            for id in ids {
                                d.set_color(id, to);
                            }
                        });
                        self.status = ta("me.colors_replaced", &[&from.to_string(), &to.to_string()]);
                    }
                }
                Action::FixOfficialColors => {
                    let Some(elements) = self.panels.elements.clone() else { continue };
                    let roots = if self.ws.selection().is_empty() { self.ed_lines() } else { self.selected_lines() };
                    let (mut fix, mut left) = (Vec::new(), 0usize);
                    for p in self.with_children(roots).into_iter().filter(|p| p.color != 16 && p.color != 24) {
                        match elements.only_color(&p.part) {
                            Some(c) if c == p.color => {}
                            Some(c) => fix.push((p.id, c)),
                            // several official colours: only a colour that is none of them is a doubt, and we cannot choose
                            None => left += usize::from(elements.colors_of(&p.part).is_none_or(|cs| !cs.contains(&p.color))),
                        }
                    }
                    changed = !fix.is_empty();
                    let n = fix.len();
                    if changed {
                        self.ws.ed.edit(|d| {
                            for (id, c) in fix {
                                d.set_color(id, c);
                            }
                        });
                    }
                    self.status = ta("me.colors_fixed", &[&n.to_string(), &left.to_string()]);
                }
                Action::PickPartColor(part, line) => {
                    changed = false;
                    if let Some(id) = line {
                        self.ws.select_only(Some(id));
                        changed = true;
                    }
                    self.poll_settings(true);
                    self.panels.palette.tab = palette::Tab::Official;
                    self.panels.palette.search = format!("piece:{}", part.rsplit_once('.').map_or(part.as_str(), |s| s.0));
                    self.dock.open("palette");
                }
                Action::OpenPalette => {
                    self.dock.open("palette");
                    changed = false;
                }
                Action::SetColor(c) => {
                    // the colour of the next parts, and of the selection if there is one
                    self.color = c;
                    self.panels.recent.retain(|r| *r != c);
                    self.panels.recent.insert(0, c);
                    self.panels.recent.truncate(12);
                    changed = !self.ws.selection().is_empty();
                    self.ws.set_color_selected(c);
                }
                Action::Enter(id) => changed = self.ws.enter(id),
                Action::OpenPart(id) => (self.asked_part, changed) = (Some(id), false),
                Action::GoUp(level) => changed = self.go_up(level),
                Action::OpenLevel(level, file) => {
                    let Some(c) = self.crumbs() else { continue };
                    if c.levels.get(level) == Some(&file) {
                        changed = self.go_up(level);
                    } else if level > 0 {
                        // back to the file above, then into the copy of the other one that it places; else just open it
                        self.go_up(level - 1);
                        let names = self.ws.ed.doc.file_names();
                        let key = normalize_file_name(names.get(file).map_or("", String::as_str));
                        let line = self.ws.ed.doc.parts_of(self.ws.ed.doc.active()).find(|p| normalize_file_name(&p.part) == key).map(|p| p.id);
                        match line {
                            Some(id) => {
                                self.ws.enter(id);
                            }
                            None => {
                                self.ws.goto_file(file);
                            }
                        }
                        changed = true;
                    }
                }
                Action::Take(i) => {
                    changed = false;
                    let Some(stock) = &self.parts_panel.stock else { continue };
                    let Some(line) = stock.lines.get(i).filter(|_| !stock.missing[i]) else { continue };
                    let (part, color, left) = (stock.part(i).to_string(), line.color.unwrap_or(16), stock.left(i));
                    let number = if line.element.is_empty() { part.trim_end_matches(".dat").to_string() } else { line.element.clone() };
                    self.color = color;
                    self.last_part = Some(part);
                    self.parts_panel.taken = Some(i);
                    self.panels.replacing = false;
                    self.tool = Tool::Add;
                    self.status = if left > 0 { ta("me.stock_in_hand", &[&number, &left.to_string()]) } else { ta("me.stock_none_left", &[&number]) };
                }
                Action::ImportStock => changed = false, // handled by the window, which opens the file dialog
                Action::Favorite(part) => {
                    self.parts_panel.toggle_favorite(&part);
                    changed = false;
                }
                Action::Replacing(on) => {
                    self.panels.replacing = on;
                    changed = false;
                }
                Action::Tool(tool) => {
                    self.tool = tool;
                    self.align.reset();
                    self.parts_panel.taken = None;
                    self.part_gizmo.mode = if tool == Tool::Rotate { crate::gizmo::Mode::Rotate } else { crate::gizmo::Mode::Move };
                    changed = false;
                }
                Action::Grid(g) => {
                    self.ws.grid = g;
                    changed = false;
                }
                Action::Angle(a) => {
                    self.angle = a;
                    self.part_gizmo.step = a;
                    changed = false;
                }
                Action::Hide => changed = self.ws.hide_selected(),
                Action::HideOthers => changed = self.ws.hide_others(),
                Action::ShowAll => changed = self.ws.show_all(),
                Action::MarkVersion(name) => {
                    let text = self.ws.ed.doc.to_text();
                    self.keep_version(super::versions::Kind::Marked, &name, &text);
                    self.panels.history.name.clear();
                    changed = false;
                }
                Action::PickVersion(id) => {
                    self.panels.history.picked = Some(id);
                    self.panels.history.stale = true;
                    changed = false;
                }
                Action::RestoreVersion(id) => self.restore_version(id),
                Action::ExportVersion(id) => {
                    self.export_version(id);
                    changed = false;
                }
                Action::SelectColor(code) => {
                    let ids: Vec<u64> = self.ws.ed.doc.parts().filter(|p| p.color == code).map(|p| p.id).collect();
                    self.ws.select_many(&ids);
                }
                Action::LockSelected => {
                    for id in self.ws.selection().to_vec() {
                        if !self.ws.is_locked(id) {
                            self.ws.toggle_locked(id);
                        }
                    }
                }
                Action::FoldAll(open) => {
                    self.unfolded.clear();
                    if open {
                        self.unfolded.extend(self.ed_lines().iter().map(|p| p.id));
                    }
                    changed = false;
                }
                Action::RenameStart(name) => {
                    if let Some(file) = self.ws.group_named(&name) {
                        self.panels.renaming = Some((file, name.trim_end_matches(".ldr").to_string()));
                    }
                    changed = false;
                }
                Action::OpenSelected => (self.asked_part, changed) = (self.ws.selection().first().copied(), false),
                Action::GhostRest(ghost) => self.ws.ghost_rest = ghost,
                Action::Frame => {
                    self.want_frame = true;
                    changed = false;
                }
                Action::SelectLine { id, add } => {
                    if add {
                        self.ws.toggle_selected(id);
                    } else {
                        self.ws.select_only(Some(id));
                    }
                }
                Action::ToggleHidden(id) => self.ws.toggle_hidden(id),
                Action::ViewUnofficial(view) => self.ws.unofficial = view,
                Action::ToggleLocked(id) => self.ws.toggle_locked(id),
                Action::Fold(id) => {
                    if !self.unfolded.remove(&id) {
                        self.unfolded.insert(id);
                    }
                    changed = false;
                }
                Action::SetPosition { axis, value } => {
                    let Some(now) = self.ws.position_from(self.base) else { continue };
                    let mut by = [0.0; 3];
                    by[axis] = value - now[axis];
                    changed = self.ws.shift_selected(self.base, by);
                }
                Action::Shift { axis, value } => {
                    let mut by = [0.0; 3];
                    by[axis] = value - self.live_shift[axis];
                    self.live_shift[axis] = value;
                    changed = self.ws.shift_selected(self.base, by);
                }
                Action::LiveBegin => {
                    if !self.ws.live {
                        self.ws.ed.checkpoint();
                        self.ws.live = true;
                    }
                    changed = false;
                }
                Action::LiveEnd { cancel } => {
                    if std::mem::take(&mut self.ws.live) && cancel {
                        self.ws.undo();
                    }
                    self.live_shift = [0.0; 3];
                }
                Action::SetBase(base) => {
                    self.base = base;
                    changed = false;
                }
                Action::ToggleAxes => {
                    self.axes = !self.axes;
                    changed = false;
                }
                Action::TakeReference => {
                    // the same part again lets go of it
                    let primary = self.ws.primary();
                    self.ws.reference = if primary == self.ws.reference { None } else { primary };
                    self.base = if self.ws.reference.is_some() { crate::workspace::Base::Reference } else { crate::workspace::Base::World };
                    self.status = t(if self.ws.reference.is_some() { "me.reference_taken" } else { "me.reference_dropped" });
                    changed = false;
                }
                Action::GroupOrigin => match self.ws.set_group_origin() {
                    Some(name) => self.status = ta("me.origin_done", &[&name]),
                    None => {
                        self.status = t("me.origin_nothing");
                        changed = false;
                    }
                },
                Action::CleanCoordinates => match self.ws.clean_coordinates() {
                    0 => {
                        self.status = t("me.clean_nothing");
                        changed = false;
                    }
                    n => self.status = ta("me.cleaned", &[&n.to_string()]),
                },
                Action::SetAngles(angles) => changed = self.ws.set_orientation(angles),
                Action::Align { axis, to } => changed = self.ws.align_selected(axis, to),
                Action::Distribute(axis) => changed = self.ws.distribute_selected(axis),
                Action::MatchOrientation => changed = self.ws.match_orientation_selected(),
                Action::Turn { axis, degrees } => {
                    if !self.ws.rotate_selected_degrees(axis, degrees) {
                        self.status = t("me.cannot_rotate");
                        changed = false;
                    }
                }
                Action::CopyGroup { id, linked, mirrored } => match self.ws.copy_group(id, linked, mirrored, &self.palette) {
                    Some(odd) if odd.is_empty() => {}
                    Some(odd) => self.status = ta("me.no_mirror", &[&odd.iter().map(|p| p.trim_end_matches(".dat")).collect::<Vec<_>>().join(", ")]),
                    None => {
                        self.status = t("me.cannot_duplicate");
                        changed = false;
                    }
                },
                Action::SelectRange(ids) => self.ws.select_many(&ids),
                Action::RemoveUnused => {
                    let n = self.ws.remove_unused_files();
                    changed = n > 0;
                    self.status = ta("me.removed_unused", &[&n.to_string()]);
                }
                Action::RemoveFile(file) => match self.ws.remove_unused_file(file) {
                    Some(name) => self.status = ta("me.removed_file", &[&name]),
                    None => {
                        self.status = ta("me.file_held", &[&self.ws.ed.doc.holder_of(file).unwrap_or_default()]);
                        changed = false;
                    }
                },
                Action::PlaceFile(file) => {
                    let t = self.camera_target;
                    if self.ws.place_file(file, -t.x as f64, t.z as f64).is_none() {
                        self.status = ta("me.part_failed", &[self.ws.ed.doc.file_names().get(file).map_or("", String::as_str)]);
                        changed = false;
                    }
                }
                Action::ApplyHeader(h) => {
                    let file = self.ws.ed.doc.active();
                    changed = self.ws.ed.edit(|doc| doc.set_header(file, &h));
                    self.panels.loaded = Default::default();
                }
                Action::PropagateHeader(h) => {
                    let file = self.ws.ed.doc.active();
                    let mut filled = 0;
                    // one edit: one undo takes everything back
                    changed = self.ws.ed.edit(|doc| {
                        let applied = doc.header(file) != h && doc.set_header(file, &h);
                        filled = doc.fill_headers(&h).len();
                        applied || filled > 0
                    });
                    self.status = ta("hd.propagated", &[&filled.to_string()]);
                    self.panels.loaded = Default::default();
                }
                Action::ExportParts(_i) => {
                    changed = false;
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(format) = tessera_core::stock_import::ExportFormat::ALL.get(_i).copied() {
                        self.export_parts(format);
                    }
                }
                Action::ExportMissing(_i) => {
                    changed = false;
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(format) = tessera_core::stock_import::ExportFormat::ALL.get(_i).copied() {
                        self.export_missing(format);
                    }
                }
                Action::FileTab(tab) => {
                    changed = false;
                    self.panels.file_tab = tab;
                    if tab != panels::FileTab::Info {
                        self.analyze();
                    }
                }
                Action::ShowFile(f) => {
                    changed = self.ws.goto_file(f);
                    self.panels.chosen_file = Some(f);
                    self.panels.source_file = f;
                    self.panels.source = self.ws.ed.doc.file_lines_of(f);
                    self.panels.picked = self.panels.issues.iter().position(|i| i.file == f);
                }
                Action::ShowProblem(i) => {
                    changed = false;
                    self.panels.chosen_file = None;
                    self.panels.file_tab = panels::FileTab::Text;
                    self.pick_issue(i);
                }
                Action::ExportFile(name) => {
                    changed = false;
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let Some((text, several)) = self.ws.ed.doc.section_of(&name).and_then(|f| self.ws.ed.doc.export_file(f)) else {
                            self.status = t("me.export_file_none");
                            continue;
                        };
                        let stem = name.rsplit_once('.').map_or(name.clone(), |s| s.0.to_string());
                        let mut dialog = rfd::FileDialog::new().set_title(t("me.export_file")).set_file_name(format!("{stem}.{}", if several { "mpd" } else { "ldr" })).add_filter("LDraw", &["mpd", "ldr"]);
                        if let Some(dir) = self.folder() {
                            dialog = dialog.set_directory(dir);
                        }
                        self.asked.start(move || {
                            let picked = dialog.save_file();
                            Box::new(move |d: &mut Data| {
                                let Some(mut file) = picked else { return };
                                // several files in one need the MPD form
                                if several && !file.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("mpd")) {
                                    file.set_extension("mpd");
                                }
                                let shown = file.to_string_lossy().to_string();
                                d.status = match crate::platform::write_file(&file, text) {
                                    Ok(()) => ta("me.export_file_done", &[&shown]),
                                    Err(err) => format!("{shown}: {err}"),
                                };
                            }) as Then
                        });
                    }
                    #[cfg(target_arch = "wasm32")]
                    let _ = name;
                }
                Action::ExportQuality => {
                    changed = false;
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let stem = self.path.as_ref().and_then(|p| p.file_stem()).and_then(|n| n.to_str()).unwrap_or("model").to_string();
                        let dialog = rfd::FileDialog::new()
                            .set_title(t("dbg.export"))
                            .set_file_name(format!("{stem}-quality.json"))
                            .add_filter("JSON", &["json"])
                            .add_filter("CSV", &["csv"])
                            .add_filter("Text", &["txt", "md"]);
                        self.asked.start(move || {
                            let picked = dialog.save_file();
                            Box::new(move |d: &mut Data| {
                                let Some(file) = picked else { return };
                                let name = file.to_string_lossy().to_string();
                                let text = crate::quality::render(&stem, &d.panels.issues, &d.ws.ed.doc.file_names(), crate::quality::Format::from_path(&name));
                                d.status = match crate::platform::write_file(&file, text) {
                                    Ok(()) => ta("dbg.exported", &[&name]),
                                    Err(err) => format!("{name}: {err}"),
                                };
                            }) as Then
                        });
                    }
                }
                Action::Analyze => {
                    self.panels.debug_open = true;
                    self.analyze();
                    changed = false;
                }
                Action::DeleteLine { file, line, text } => {
                    let at = line - 1;
                    // the text on screen may be older than the document: only take out the line that was shown
                    let shown = self.ws.ed.doc.file_lines_of(file).get(at).is_some_and(|l| l.text == text);
                    let taken = if shown { self.ws.ed.edit(|doc| doc.delete_line(file, line)) } else { None };
                    match taken {
                        Some(text) => {
                            // the ghosts after it come one line closer; this one goes before them
                            let g = &mut self.panels.ghosts;
                            let place = g.iter().position(|x| x.file == file && x.at > at).unwrap_or(g.len());
                            for x in g.iter_mut().filter(|x| x.file == file && x.at > at) {
                                x.at -= 1;
                            }
                            g.insert(place, panels::Ghost { file, at, text, lines: 0 });
                            self.ghosts_in_step(file);
                            self.ws.reset_view_state();
                        }
                        None => {
                            if shown {
                                self.ws.ed.cancel_checkpoint();
                            }
                            changed = false;
                        }
                    }
                    self.refresh_source();
                }
                Action::RestoreLine(k) => {
                    if k < self.panels.ghosts.len() {
                        let g = self.panels.ghosts.remove(k);
                        let ok = self.ws.ed.edit(|doc| doc.insert_line(g.file, g.at, &g.text));
                        // those after it in the list are one line further
                        for x in self.panels.ghosts[k..].iter_mut().filter(|x| x.file == g.file) {
                            x.at += 1;
                        }
                        self.ghosts_in_step(g.file);
                        self.ws.reset_view_state();
                        changed = ok;
                    }
                    self.refresh_source();
                }
                Action::PickIssue(i) => {
                    self.pick_issue(i);
                    // where it can be mended: the part in the model, or the header panel with the fields to fill blinking
                    changed = self.show_issue(i);
                }
                Action::SelectPart(part) => {
                    // the first group that holds it, the one being edited first
                    let key = normalize_file_name(&part);
                    let n = self.ws.ed.doc.file_count();
                    let active = self.ws.ed.doc.active();
                    let found = (0..n).map(|k| (active + k) % n).find_map(|f| {
                        let ids: Vec<u64> = self.ws.ed.doc.parts_of(f).filter(|p| normalize_file_name(&p.part) == key).map(|p| p.id).collect();
                        (!ids.is_empty()).then_some((f, ids))
                    });
                    match found {
                        Some((f, ids)) => {
                            self.ws.goto_file(f);
                            self.ws.select_many(&ids);
                        }
                        None => self.status = t("me.model_inside"),
                    }
                    changed = false;
                }
                #[cfg(not(target_arch = "wasm32"))]
                Action::PrepareSubmission(part) => {
                    self.status = match self.prepare_submission(&part) {
                        Ok(dir) => ta("me.submit_done", &[&dir.display().to_string()]),
                        Err(e) => ta("me.submit_failed", &[&e]),
                    };
                    changed = false;
                }
                #[cfg(target_arch = "wasm32")]
                Action::PrepareSubmission(_) => changed = false,
                Action::ClearClash => {
                    if let Some(id) = self.ws.primary() {
                        if !self.ws.clear_clash(id) {
                            self.status = t("me.clash_stuck");
                        }
                    }
                }
                Action::GoToLine { file, id } => {
                    self.ws.goto_file(file);
                    self.ws.select_many(&[id]);
                }
                Action::GoToIssue(i) => {
                    if let Some(it) = self.panels.issues.get(i).cloned() {
                        self.ws.goto_file(it.file);
                        if let Some(id) = it.line.and_then(|l| self.ws.ed.doc.file_lines_of(it.file).into_iter().find(|v| v.line == l)).and_then(|v| v.id) {
                            self.ws.select_many(&[id]);
                            // « see the part »: the view goes to it
                            self.want_frame = true;
                        }
                    }
                }
                Action::FixIssue(i) => {
                    let fix = self.panels.issues.get(i).and_then(|it| it.fix.clone());
                    changed = fix.is_some_and(|f| self.ws.ed.edit(|doc| doc.apply_fix(&f)));
                    self.ws.reset_view_state();
                    self.analyze();
                }
                Action::FixChecked(keys) => {
                    let mut fixes: Vec<tessera_core::Fix> = self.panels.issues.iter().filter(|i| keys.contains(&panels::issue_key(i))).filter_map(|i| i.fix.clone()).collect();
                    // what takes a line or a file out goes last, from the end, so the others keep their places
                    fixes.sort_by_key(|f| match f {
                        tessera_core::Fix::RemoveLine { file, line } => (1, std::cmp::Reverse(*file), std::cmp::Reverse(*line)),
                        tessera_core::Fix::RemoveFile(file) => (2, std::cmp::Reverse(*file), std::cmp::Reverse(0)),
                        _ => (0, std::cmp::Reverse(0), std::cmp::Reverse(0)),
                    });
                    self.ws.ed.checkpoint();
                    let done = fixes.iter().filter(|f| self.ws.ed.doc.apply_fix(f)).count();
                    if done == 0 {
                        self.ws.ed.cancel_checkpoint();
                    }
                    changed = done > 0;
                    self.panels.checked.clear();
                    self.ws.reset_view_state();
                    self.analyze();
                    self.status = ta("dbg.fixed", &[&done.to_string()]);
                }
                Action::FixAll => {
                    // one at a time, looking again after each: a fix can move the lines of the next ones
                    let mut done = 0;
                    self.ws.ed.checkpoint();
                    for _ in 0..500 {
                        self.analyze();
                        let Some(f) = self.panels.issues.iter().find_map(|it| it.fix.clone().filter(|f| !matches!(f, tessera_core::Fix::SetColor(..) | tessera_core::Fix::Nudge(..)))) else { break };
                        if !self.ws.ed.doc.apply_fix(&f) {
                            break;
                        }
                        done += 1;
                    }
                    if done == 0 {
                        self.ws.ed.cancel_checkpoint();
                    }
                    changed = done > 0;
                    self.ws.reset_view_state();
                    self.analyze();
                    self.status = ta("dbg.fixed", &[&done.to_string()]);
                }
                Action::Straighten => match self.ws.straighten() {
                    Some((reference, count)) => self.status = ta("me.straightened", &[reference.trim_end_matches(".dat"), &count.to_string()]),
                    None => {
                        self.status = t("me.straighten_nothing");
                        changed = false;
                    }
                },
                Action::DropToFloor => match self.ws.drop_to_floor() {
                    Some(up) => self.status = ta("me.dropped", &[&up.abs().round().to_string()]),
                    None => {
                        self.status = t("me.drop_nothing");
                        changed = false;
                    }
                },
                Action::Recenter => match self.ws.recenter_model() {
                    Some(d) => self.status = ta("me.recentered", &[&d[0].to_string(), &(-d[1]).to_string(), &d[2].to_string()]),
                    None => {
                        self.status = t("me.recenter_nothing");
                        changed = false;
                    }
                },
                Action::ChooseStep(n) => self.ws.choose_step(n),
                Action::NewStep => self.ws.new_step(),
                Action::RemoveStep => changed = self.ws.remove_step(),
                Action::StepHere(n) => changed = self.ws.selection_to_step(n),
                Action::SetFile(f) => changed = self.ws.goto_file(f),
                Action::Undo => {
                    self.panels.ghosts.clear();
                    self.ws.undo()
                }
                Action::Redo => {
                    self.panels.ghosts.clear();
                    self.ws.redo()
                }
                Action::Save => {
                    // a model never saved: ask where
                    if cfg!(not(target_arch = "wasm32")) && self.archive.is_none() && !self.path.as_ref().is_some_and(|p| p.exists()) {
                        self.ask_save = true;
                    } else {
                        self.save();
                    }
                    changed = false;
                }
                Action::SaveAs => {
                    if cfg!(target_arch = "wasm32") {
                        self.save();
                    } else {
                        self.ask_save = true;
                    }
                    changed = false;
                }
                Action::Rename(file, name) => match self.ws.rename_file(file, &name) {
                    Some(name) => self.status = ta("me.renamed", &[&name]),
                    None => {
                        self.status = t("me.cannot_rename");
                        changed = false;
                    }
                },
                Action::Delete => self.ws.remove_selected(),
                Action::Rotate => {
                    if !self.ws.rotate_selected(1) {
                        self.status = t("me.cannot_rotate");
                        changed = false;
                    }
                }
                Action::Group => match self.ws.group_selected(&t("me.group_name")) {
                    Some(name) => self.status = ta("me.grouped", &[&name]),
                    None => {
                        self.status = t("me.cannot_group");
                        changed = false;
                    }
                },
                Action::Duplicate => {
                    if !self.ws.duplicate_selected() {
                        self.status = t("me.cannot_duplicate");
                        changed = false;
                    }
                }
                Action::Copy => {
                    self.ws.copy_selected();
                    changed = false;
                }
                Action::Cut => changed = self.ws.cut_selected(),
                Action::Paste => {
                    changed = match self.paste_point.take() {
                        Some(point) => self.ws.paste_at(point),
                        // from the menu: beside where they were copied
                        None => self.ws.paste(),
                    }
                }
                Action::StepEnd => {
                    changed = self.ws.end_step_after_selected();
                }
            }
        }
        changed
    }
}
