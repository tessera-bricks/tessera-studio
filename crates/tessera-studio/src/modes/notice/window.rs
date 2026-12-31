//! The notice in its window.

use super::*;

impl Mode for NoticeMode {
    fn working(&self, _win: &Win) -> bool {
        self.running || self.export_pending.is_some() || self.stream.is_some() || self.sharp_busy() || self.turning.as_ref().is_some_and(|t| t.job.is_some() || t.stale)
    }

    fn title(&self) -> String {
        format!("{} - {}", t("notice.title"), self.loaded.model.name)
    }

    fn redraw(&mut self, win: &mut Win) -> Flow {
        let ctx = win.ui.ctx.clone();
        self.ensure_big(&ctx);
        self.ensure_big_next(&ctx);
        let card = self.stream.as_ref().map(|s| (s.next, s.job.pages.len(), LANGUAGES[s.lang].1.to_string()));
        let raw = win.take_input();
        let name = self.loaded.model.name.clone();
        let mut act = Actions::default();
        let mut seen = Seen::default();
        let progress = self.running.then_some(self.progress);
        let subject = self.subject();
        let turning_here = self.turning.as_ref().filter(|t| Some(t.subject) == subject);
        let orientation = turning_here.map(|t| t.orientation).unwrap_or_else(|| subject.map_or(Orientation::DEFAULT, |s| self.orientation_of_subject(s)));
        let custom = subject.is_some_and(|s| self.given_orientation(s).is_some()) || turning_here.is_some();
        // the cameras and compositions a picture block can show
        let shots: Vec<(String, String, bool)> = win
            .ui
            .state
            .shots
            .cameras
            .iter()
            .map(|c| (c.id.clone(), c.name.clone(), false))
            .chain(win.ui.state.stage.state.compositions.iter().map(|c| (c.id.clone(), c.name.clone(), true)))
            .collect();
        let view = View {
            export_stem: self.export_stem(),
            infos: &self.infos,
            chapters: &self.chapters,
            map: &self.map,
            page_idx: self.current_page(),
            on_step_page: self.on_step_page(),
            on_cover: subject == Some(Subject::Cover),
            collapsed: &self.collapsed,
            manual_chapters: self.notice.chapter_starts.is_some(),
            thumbs: &self.thumbs,
            big: self.big.as_ref().map(|(_, t)| t),
            big_next: self.big_next.as_ref().map(|(p, t, _)| (*p, t)),
            page_count: self.page_count,
            progress,
            scale: self.scale,
            pic_rect: match subject {
                Some(Subject::Step(s)) => self.rects.get(&s).copied(),
                Some(Subject::Mount(c)) => self.build.as_ref().and_then(|b| b.mount_picture(c)),
                Some(_) => self.build.as_ref().and_then(|b| b.page_picture(self.current_page())),
                None => None,
            },
            other_pics: match self.map.pages.get(self.current_page()) {
                Some(PageKind::Steps(steps)) => steps.iter().filter(|&&s| s != self.step).filter_map(|&s| Some((Subject::Step(s), *self.rects.get(&s)?))).collect(),
                Some(PageKind::Attach { chapter, step }) => {
                    let mounted = matches!(subject, Some(Subject::Mount(_)));
                    let other = if mounted { self.rects.get(step).map(|r| (Subject::Step(*step), *r)) } else { self.build.as_ref().and_then(|b| b.mount_picture(*chapter)).map(|r| (Subject::Mount(*chapter), r)) };
                    other.into_iter().collect()
                }
                _ => vec![],
            },
            on_mount: matches!(subject, Some(Subject::Mount(_))),
            pose: {
                let steps = match self.map.pages.get(self.current_page()) {
                    Some(PageKind::Steps(steps)) => steps.clone(),
                    Some(PageKind::Attach { step, .. }) => vec![*step],
                    _ => vec![],
                };
                self.chapters.iter().find(|c| steps.contains(&c.last_step)).filter(|c| attachment(&self.loaded.model, c).is_some()).map(|c| c.last_step)
            },
            preview: turning_here.and_then(|t| t.texture.as_ref()),
            orientation,
            block_pics: &self.custom_cache,
            block_crops: &self.custom_crop,
            custom,
            has_prev: matches!(subject, Some(Subject::Step(s)) if s > 1),
            status: &self.status,
            reduced: (self.scale < 0.99).then_some(self.scale),
            export_card: card.as_ref().map(|(d, n, l)| (*d, *n, l.as_str())),
            model_name: &name,
            list_step: self.list_step,
            list_page: self.list_page,
            strip_page: self.strip_page,
            selected: &self.selected,
            shots: &shots,
        };
        if self.committed.is_none() {
            self.committed = Some(self.notice.clone());
        }
        let (notice, step, scope, export) = (&mut self.notice, &mut self.step, &mut self.scope, &mut self.export_ui);
        let shell = &mut win.ui.state.shell;
        shell.notice_dirty = self.unsaved;
        if shell.tutorial.active() {
            shell.tutorial.observe(tessera_studio_ui::tutorial::check::Snapshot { mode: Some(tessera_studio_ui::shell::ModeId::Notice), ..Default::default() });
        }
        let mut output = ctx.run_ui(raw, |ui| {
            act = draw(ui, shell, notice, step, scope, export, &view, &mut seen);
            // a text field has its own undo
            if !ui.ctx().egui_wants_keyboard_input() {
                let (undo, redo) = ui.ctx().input_mut(|i| {
                    let redo = i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z) || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y);
                    (i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z), redo)
                });
                act.undo = undo;
                act.redo = redo;
            }
        });
        win.give_output(std::mem::take(&mut output.platform_output));
        self.seen = seen.pages;
        self.two_pages = seen.two;
        self.list_step = self.step;
        self.list_page = self.current_page();
        self.strip_page = self.current_page();
        match win.ui.state.shell.take_command() {
            Some("file.export") => self.export_ui.open = true,
            // the browser has no file beside the model: the notice is offered as a download
            #[cfg(target_arch = "wasm32")]
            Some("file.save" | "file.save_as") => {
                let name = self.save_path.file_name().and_then(|n| n.to_str()).unwrap_or("notice.json").to_string();
                self.status = match &self.web_doc {
                    // the model and its notice, in one archive
                    Some(doc) => {
                        self.unsaved = false;
                        doc.download(&doc.with_notice(self.notice.to_json()))
                    }
                    None => match crate::platform::save_text(&name, &self.notice.to_json()) {
                        Ok(file) => {
                            self.unsaved = false;
                            tessera_studio_ui::i18n::ta("msg.saved", &[&file])
                        }
                        Err(e) => e,
                    },
                };
            }
            // the notice is kept beside the model at every change; this writes it again now and says so
            #[cfg(not(target_arch = "wasm32"))]
            Some("file.save") => {
                self.status = match crate::platform::write_file(&self.save_path, self.notice.to_json()) {
                    Ok(_) => {
                        self.unsaved = false;
                        tessera_studio_ui::i18n::ta("msg.saved", &[&self.save_path.display().to_string()])
                    }
                    Err(e) => e.to_string(),
                };
            }
            // the model and its notice in one archive, where the user chooses
            #[cfg(not(target_arch = "wasm32"))]
            Some("file.save_as") => {
                let stem = self.model_path.file_stem().and_then(|s| s.to_str()).unwrap_or("notice").to_string();
                if let Some(file) = rfd::FileDialog::new().add_filter("Tessera", &["tsra"]).set_file_name(format!("{stem}.tsra")).save_file() {
                    self.status = match crate::platform::write_file(&self.save_path, self.notice.to_json()).map_err(|e| e.to_string()).and_then(|_| crate::archive_io::save_model(&file, &self.model_path, None)) {
                        Ok(()) => {
                            self.unsaved = false;
                            tessera_studio_ui::i18n::ta("msg.saved", &[&file.display().to_string()])
                        }
                        Err(e) => e,
                    };
                }
            }
            _ => {}
        }
        // Arrows added in the inspector start as zero-length: aim them at the step's parts.
        for spec in self.notice.steps.iter_mut() {
            let fresh: Vec<usize> = spec.arrows.iter().enumerate().filter(|(_, a)| a.from == a.to).map(|(k, _)| k).collect();
            for k in fresh {
                if let Some(a) = default_arrow(&self.loaded.model, spec.step) {
                    spec.arrows[k] = a;
                }
            }
        }
        // The list and the strip choose what is shown; the chapters can be folded, cut and joined.
        if let Some(what) = act.select {
            if let Select::Page(p) = what {
                self.anchor = p;
            }
            self.select(what);
        }
        match act.fold {
            Some(Fold::Toggle(c)) => {
                if !self.collapsed.remove(&c) {
                    self.collapsed.insert(c);
                }
            }
            Some(Fold::All(true)) => {
                self.collapsed = (0..self.chapters.len()).collect();
                self.collapsed.insert(PARTS_FOLD);
            }
            Some(Fold::All(false)) => self.collapsed.clear(),
            None => {}
        }
        // the custom pages: made, moved by the list's drag and drop, taken away
        if let Some(place) = act.add_custom {
            let n = self.notice.custom.len() + 1;
            let i = self.notice.add_custom(&ta("notice.custom_default_name", &[&n.to_string()]), place);
            self.show_custom(i);
            act.changed = true;
        }
        if let Some((idx, place, order)) = act.move_custom {
            let i = custom::move_page(&mut self.notice, idx, place, order);
            self.show_custom(i);
            act.changed = true;
        }
        if let Some(idx) = act.delete_custom {
            if idx < self.notice.custom.len() {
                self.notice.custom.remove(idx);
                (self.chapters, self.map) = plan(&self.loaded.model, &self.notice);
                self.page_override = Some(0);
                act.changed = true;
            }
        }
        if let Some(edit) = act.chapter_edit {
            let now: Vec<u32> = self.chapters.iter().map(|c| c.first_step).collect();
            match edit {
                ChapterEdit::Split => self.notice.split_chapter_at(self.step, &now),
                ChapterEdit::Merge => {
                    if let Some(c) = self.chapters.iter().find(|c| c.first_step <= self.step && self.step <= c.last_step) {
                        self.notice.merge_chapter_at(c.first_step, &now);
                    }
                }
                ChapterEdit::Auto => self.notice.reset_chapters(),
            }
            self.page_override = None;
            act.changed = true;
        }
        // A picture of another step of the page was taken hold of: it is the one turned from now on.
        match act.pick {
            Some(Subject::Step(step)) => {
                self.mount_held = None;
                self.step = step;
                self.page_override = None;
            }
            Some(Subject::Mount(chapter)) => self.mount_held = Some(chapter),
            _ => {}
        }
        // Turning the view: the drag changes the orientation, letting go keeps it as the page's.
        if let Some(subject) = self.subject() {
            if let Some((dx, dy)) = act.turn {
                let o = self.turning.as_ref().filter(|t| t.subject == subject).map(|t| t.orientation).unwrap_or_else(|| self.orientation_of_subject(subject)).dragged(dx, dy);
                match self.turning.as_mut().filter(|t| t.subject == subject) {
                    Some(t) => {
                        t.orientation = o;
                        t.stale = true;
                        t.committed = false;
                    }
                    None => self.turning = Some(Turning { subject, orientation: o, job: None, texture: None, stale: true, committed: false }),
                }
            }
            if act.turn_done {
                if let Some(o) = self.turning.as_mut().filter(|t| t.subject == subject).map(|t| {
                    t.committed = true;
                    t.orientation
                }) {
                    self.set_orientation(subject, Some(o));
                    act.changed = true;
                }
            }
        }
        if let Some((o, done)) = act.set_angles {
            if let Some(subject) = self.subject() {
                match self.turning.as_mut().filter(|t| t.subject == subject) {
                    Some(t) => {
                        t.orientation = o;
                        t.stale = true;
                        t.committed = done;
                    }
                    None => self.turning = Some(Turning { subject, orientation: o, job: None, texture: None, stale: true, committed: done }),
                }
                if done {
                    self.set_orientation(subject, Some(o));
                    act.changed = true;
                }
            }
        }
        if act.copy_prev {
            if let Some(Subject::Step(step)) = self.subject() {
                let o = (1..step).rev().find_map(|s| self.notice.spec(s).orientation).unwrap_or(Orientation::DEFAULT);
                self.set_orientation(Subject::Step(step), Some(o));
                self.turning = Some(Turning { subject: Subject::Step(step), orientation: o, job: None, texture: None, stale: true, committed: true });
                act.changed = true;
            }
        }
        if let Some((scope, reset)) = act.apply {
            self.apply_orientation(scope, reset);
            act.changed = true;
        }
        self.live_drag = act.live;
        if act.redraw && !act.changed {
            // the change is kept (and goes in the history) when the gesture ends
            self.dirty_since = Some(Instant::now());
        }
        if act.changed {
            self.dirty_since = Some(Instant::now());
            self.unsaved = true;
            // the notice before this change goes in the history (quick changes in a row make one step)
            if let Some(before) = self.committed.take() {
                if before != self.notice {
                    let quick = self.history_at.is_some_and(|t| t.elapsed().as_millis() < 400);
                    if !quick || self.history.is_empty() {
                        self.history.push(before);
                        if self.history.len() > 100 {
                            self.history.remove(0);
                        }
                    }
                    self.history_at = Some(Instant::now());
                    self.future.clear();
                }
            }
            self.committed = Some(self.notice.clone());
        }
        if let Some(l) = act.lang {
            if l != notice_lang() {
                set_notice_lang(l);
                // the pages are drawn again in that language (this is not a change of the notice)
                self.dirty_since = Some(Instant::now());
            }
        }
        if act.undo || act.redo {
            let target = if act.undo { self.history.pop() } else { self.future.pop() };
            if let Some(target) = target {
                let now = std::mem::replace(&mut self.notice, target);
                if act.undo { self.future.push(now) } else { self.history.push(now) }
                self.committed = Some(self.notice.clone());
                self.history_at = None;
                (self.chapters, self.map) = plan(&self.loaded.model, &self.notice);
                self.custom_cache.clear();
                self.dirty_since = Some(Instant::now());
                self.unsaved = true;
            }
        }
        if let Some(page) = act.toggle_page {
            if !self.selected.remove(&page) {
                self.selected.insert(page);
            }
            self.anchor = page;
        }
        if let Some(to) = act.range_to {
            let (a, b) = (self.anchor.min(to), self.anchor.max(to));
            self.selected.extend(a..=b);
            self.anchor = to;
        }
        if act.cancel_export {
            self.stream = None;
            self.status = t("notice.export_cancelled");
        }
        if let Some(request) = act.export.take() {
            let pages = export_pages(request.scope, &request.range, self.current_page(), self.page_count, &self.selected);
            self.export(ExportJob::new(request.pdf, pages, request.langs));
        }
        let repaint_now = output.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.repaint_delay.is_zero());
        if let Some(tex) = win.acquire() {
            let view = tex.texture.create_view(&Default::default());
            let size = win.size();
            win.renderer.render(&view, size, [0.12, 0.12, 0.13], &[]);
            win.ui.paint(&win.device, win.renderer.queue(), &view, [size.0, size.1], output);
            win.present(tex);
        } else {
            win.ui.discard(&win.device, win.renderer.queue(), output);
            return Flow::Redraw;
        }
        // The pages come after the frame is shown, so a slow start never leaves the window blank, and
        // a change waits for the user to stop (a slider being dragged) before drawing everything again.
        if self.first_frame {
            self.first_frame = false;
        } else if self.dirty_since.is_some_and(|t| t.elapsed() >= SETTLE) {
            self.rebuild(win);
            self.live_at = Some(Instant::now());
        } else if self.live_drag && self.dirty_since.is_some() && self.live_at.is_none_or(|t| t.elapsed() >= LIVE_EVERY) {
            // a slider is moving: show what it does now, not only when it stops
            self.rebuild(win);
            self.live_at = Some(Instant::now());
        }
        self.advance(win);
        self.advance_sharp(win);
        self.advance_export(win);
        self.advance_turning(win);
        let custom_busy = self.advance_custom(win);
        if repaint_now || custom_busy || self.dirty_since.is_some() || self.running || self.first_frame || self.export_pending.is_some() || self.stream.is_some() || self.sharp_busy() || self.turning.as_ref().is_some_and(|t| t.job.is_some() || t.stale) {
            Flow::Redraw
        } else {
            Flow::Idle
        }
    }

    fn window_event(&mut self, win: &mut Win, event: &WindowEvent, consumed: bool) -> Flow {
        if let WindowEvent::KeyboardInput { event, .. } = event {
            if event.state == winit::event::ElementState::Pressed && !consumed {
                // Arrows walk the pages from the page on screen (a clicked page, the cover, an opener...),
                // not from the step cursor.
                let here = self.current_page();
                let to = match &event.logical_key {
                    Key::Named(NamedKey::Escape) => return crate::host::escape(&win.window),
                    Key::Named(NamedKey::ArrowRight | NamedKey::PageDown) => (here + 1).min(self.map.len().saturating_sub(1)),
                    Key::Named(NamedKey::ArrowLeft | NamedKey::PageUp) => here.saturating_sub(1),
                    _ => return Flow::Idle,
                };
                if to != here {
                    self.select(super::Select::Page(to));
                }
                return Flow::Redraw;
            }
        }
        Flow::Idle
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn mcp(&mut self, win: &mut Win, tool: &str, args: &serde_json::Value) -> Result<crate::mcp::McpReply, String> {
        self.mcp_exec(win, tool, args)
    }

    fn activate(&mut self, _win: &mut Win, _as_id: crate::shell::ModeId) {
        self.refresh();
        self.dirty_since = Some(Instant::now() - SETTLE);
    }
}
