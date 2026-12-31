//! The windows of the timeline: sequence export, clean-up, motion conversion and formulas.

use super::*;
use crate::timeline_ui::Quality;

/// Where the Bézier window keeps its handles between frames: `Some` while it is open.
fn bezier_id() -> egui::Id {
    egui::Id::NULL.with("bezier_window")
}

impl TimelineUi {
    /// Opens the Bézier window on the curve of the selected key (a smooth start when it has none).
    pub(super) fn open_bezier(&self, ctx: &egui::Context, current: Easing) {
        let h = match current {
            Easing::Bezier { x1, y1, x2, y2 } => [x1, y1, x2, y2],
            _ => [0.42, 0.0, 0.58, 1.0],
        };
        ctx.data_mut(|d| d.insert_temp(bezier_id(), Some(h)));
    }

    /// The interpolation window: a curve with two handles, the four numbers, a few presets and
    /// "apply to the selected keys".
    pub(super) fn bezier_window(&mut self, ctx: &egui::Context) {
        use crate::tokens::{bg, border, radius, state, text, ACCENT};
        let Some(Some(mut h)) = ctx.data(|d| d.get_temp::<Option<[f64; 4]>>(bezier_id())) else {
            return;
        };
        let mut open = true;
        let mut apply = false;
        let title = t("bezier.title");
        crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "bezier", title: &title, width: 300.0 }, &mut open, |ui| {
            use crate::window_frame as frame;
            frame::body(ui, |ui| {
            let side = 220.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
            let painter = ui.painter_at(rect.expand(8.0));
            painter.rect_filled(rect, radius::FIELD, bg::GRAPH);
            painter.rect_stroke(rect, radius::FIELD, egui::Stroke::new(1.0, border::PANEL), egui::StrokeKind::Inside);
            let at = |x: f64, y: f64| egui::pos2(rect.left() + x as f32 * side, rect.bottom() - y as f32 * side);
            let (p0, p3) = (at(0.0, 0.0), at(1.0, 1.0));
            let (p1, p2) = (at(h[0], h[1]), at(h[2], h[3]));
            painter.line_segment([p0, p3], egui::Stroke::new(1.0, border::PANEL));
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke([p0, p1, p2, p3], false, egui::Color32::TRANSPARENT, egui::Stroke::new(2.0, ACCENT)));
            for (a, b, k) in [(p0, p1, 0usize), (p3, p2, 2usize)] {
                painter.line_segment([a, b], egui::Stroke::new(1.0, text::SECONDARY));
                let id = ui.scope_id().with(("handle", k));
                let r = ui.interact(egui::Rect::from_center_size(b, egui::vec2(16.0, 16.0)), id, egui::Sense::drag());
                if let Some(pos) = r.interact_pointer_pos() {
                    h[k] = (((pos.x - rect.left()) / side) as f64).clamp(0.0, 1.0);
                    h[k + 1] = (((rect.bottom() - pos.y) / side) as f64).clamp(-0.5, 1.5);
                }
                let hot = r.hovered() || r.dragged();
                painter.circle_filled(b, if hot { 6.0 } else { 5.0 }, if k == 0 { state::OK } else { crate::tokens::axis::Z });
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for (i, name) in ["x1", "y1", "x2", "y2"].iter().enumerate() {
                    ui.label(egui::RichText::new(*name).size(10.5).color(text::DIM));
                    ui.add(egui::DragValue::new(&mut h[i]).speed(0.01).range(if i % 2 == 0 { 0.0..=1.0 } else { -0.5..=1.5 }).fixed_decimals(2));
                }
            });
            ui.horizontal(|ui| {
                for (label, v) in [("bezier.ease", [0.42, 0.0, 0.58, 1.0]), ("bezier.ease_in", [0.42, 0.0, 1.0, 1.0]), ("bezier.ease_out", [0.0, 0.0, 0.58, 1.0]), ("bezier.overshoot", [0.34, 1.56, 0.64, 1.0])] {
                    if ui.small_button(t(label)).clicked() {
                        h = v;
                    }
                }
            });
            });
            apply |= frame::actions_wide(ui, &t("bezier.apply"), true);
        });
        if apply {
            self.set_selected_easing(Easing::Bezier { x1: h[0], y1: h[1], x2: h[2], y2: h[3] });
        }
        ctx.data_mut(|d| d.insert_temp(bezier_id(), if open && !apply { Some(h) } else { None }));
    }

    /// The export window: a picture of a camera or a composition, or the sequence as a video (desktop) or as numbered
    /// images, with its shape, size and quality, and what it will make.
    pub(super) fn export_window(&mut self, ctx: &egui::Context, shots: &mut ShotUi, stage: &mut StageUi) {
        if !self.export.open {
            return;
        }
        let mut open = true;
        let web = cfg!(target_arch = "wasm32");
        let mut start = false;
        let mut stop = false;
        let title = t("export.title");
        crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "export", title: &title, width: 480.0 }, &mut open, |ui| {
            use crate::window_frame as frame;
            let small = |key: &str| egui::RichText::new(t(key)).small().strong().weak();
            let running = self.job.is_some();
            let video_ok = !web && self.export.ffmpeg;
            if !web && !self.export.ffmpeg {
                frame::banner_text(ui, frame::Tone::Warn, &t("timeline.export_no_ffmpeg"), None);
            }
            let labels = [t("export.image"), t("export.video"), t("export.frames")];
            let mut current = if self.export.image { 0 } else if self.export.video { 1 } else { 2 };
            if frame::tabs_with(ui, &labels, &[!running, video_ok && !running, !running], &mut current) {
                (self.export.image, self.export.video) = (current == 0, current == 1);
            }
            let (frames, (w, h), fps) = (self.export_frames(self.export_zone).1, shots.output, self.tl.fps);
            frame::body(ui, |ui| {
                ui.add_enabled_ui(!running, |ui| {
                self.export_preview(ui, shots);
                if self.export.image {
                    self.export_source(ui, shots, &*stage);
                    ui.add_space(6.0);
                }
                ui.label(small("export.format"));
                format_row(ui, &mut shots.output);
                if !self.export.image {
                    ui.add_space(6.0);
                    ui.label(small("export.range"));
                    let names = [t("export.whole"), t("export.zone")];
                    let choices: Vec<(&str, bool)> = names.iter().map(|n| (n.as_str(), true)).collect();
                    if let Some(i) = crate::widgets::segmented(ui, &choices, usize::from(self.export_zone)) {
                        self.export_zone = i == 1;
                    }
                    ui.add_space(6.0);
                    ui.label(small("export.fps"));
                    ui.horizontal(|ui| {
                        for fps in [24.0, 30.0, 60.0] {
                            if ui.selectable_label(self.tl.fps == fps, format!("{fps}")).clicked() {
                                self.tl.fps = fps;
                            }
                        }
                    });
                    if self.export.video {
                        ui.add_space(6.0);
                        ui.label(small("export.quality"));
                        ui.horizontal(|ui| {
                            for (quality, key) in [(Quality::Light, "export.light"), (Quality::Normal, "export.normal"), (Quality::High, "export.high")] {
                                ui.selectable_value(&mut self.export.quality, quality, t(key));
                            }
                        });
                    }
                    ui.add_space(6.0);
                    ui.label(small(if self.export.video { "timeline.export_file" } else { "timeline.export_folder" }));
                    if web {
                        ui.label(t("timeline.export_download"));
                    } else {
                        self.export_target(ui);
                    }
                    if self.export.video {
                        ui.add_space(6.0);
                        self.export_credits(ui, &mut stage.state.decorator);
                    }
                }
            });
            ui.add_space(6.0);
            if !self.export.image {
                let summary = crate::i18n::ta("timeline.export_summary", &[&frames.to_string(), &format!("{w}\u{d7}{h}"), &format!("{fps}")]);
                if self.export.video {
                    let size = format!("{:.1}", self.export.quality.weight(frames, (w, h)) as f64 / 1e6);
                    ui.weak(format!("{summary} \u{b7} {}", crate::i18n::ta("export.about_mb", &[&size])));
                } else {
                    ui.weak(summary);
                }
            }
            ui.weak(t("export.full_quality"));
            if shots.cameras.is_empty() {
                ui.colored_label(ui.visuals().warn_fg_color, t("export.no_camera"));
            }
            if let Some(j) = &self.job {
                ui.add(egui::ProgressBar::new(j.next as f32 / j.total.max(1) as f32).text(crate::i18n::ta("timeline.rendering", &[&j.next.to_string(), &j.total.to_string()])));
            }
            ui.add_space(6.0);
            if self.export.image {
                if !shots.status.is_empty() {
                    ui.weak(&shots.status);
                }
            } else {
                let status = super::super::msg_text(&self.status);
                if !status.is_empty() {
                    ui.weak(status);
                }
                #[cfg(not(target_arch = "wasm32"))]
                self.export_written(ui);
            }
            });
            let can = !shots.cameras.is_empty() && if self.export.image { self.export.source.is_some() } else { frames > 0 };
            let close = t("timeline.export_close");
            if running {
                if frame::actions_plain(ui, &[], &t("timeline.export_stop"), true) == crate::widgets::Footer::Main {
                    stop = true;
                }
            } else {
                match frame::actions_plain(ui, &[&close], &t("timeline.export_go"), can) {
                    crate::widgets::Footer::Main => start = true,
                    crate::widgets::Footer::Cancel => self.export.open = false,
                    _ => {}
                }
            }
        });
        if !open {
            self.export.open = false;
        }
        if stop {
            self.job = None;
            self.export.video_out = None;
        }
        if start && self.export.image {
            shots.request = self.export.source;
        } else if start {
            self.export.written = None;
            // a video (desktop): the images are a step, they go to a temporary folder and the video to the chosen file
            #[cfg(not(target_arch = "wasm32"))]
            if self.export.video {
                let out = if self.export.video_file.trim().is_empty() { format!("{}/sequence.mp4", self.shots_dir) } else { self.export.video_file.trim().to_string() };
                self.export.extra = vec![("author".to_string(), self.tl.editor.clone()), ("composer".to_string(), stage.state.decorator.clone())];
                self.export_video(&out);
                return;
            }
            self.export.video_out = None;
            if !web && !self.export.images_dir.trim().is_empty() {
                self.export_dir = Some(self.export.images_dir.trim().to_string());
            }
            self.render_requested = true;
        }
    }

    /// The picture the export will frame: a small render of the camera, asked from the window that owns the renderer when
    /// the camera or the shape changed (or on a click), with the final frame drawn on it.
    fn export_preview(&mut self, ui: &mut egui::Ui, shots: &mut ShotUi) {
        use tessera_player::shots::CaptureRequest as Ask;
        let camera = match (self.export.image, self.export.source) {
            (true, Some(Ask::One(i))) => Some(i),
            _ => shots.selected.or(if shots.cameras.is_empty() { None } else { Some(0) }),
        }
        .filter(|i| *i < shots.cameras.len());
        let Some(camera) = camera else { return };
        let (ow, oh) = shots.output;
        let width = 320.0_f32;
        let height = (width * oh as f32 / ow.max(1) as f32).round().clamp(40.0, 360.0);
        let key = (camera, ow, oh);
        let id = egui::Id::NULL.with("export_preview_key");
        let seen: Option<(usize, u32, u32)> = ui.data(|d| d.get_temp(id));
        if seen != Some(key) {
            ui.data_mut(|d| d.insert_temp(id, key));
            shots.preview_wanted = Some((camera, (width as u32 * 2, height as u32 * 2)));
        }
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
        ui.painter().rect_filled(rect, 6.0, ui.visuals().extreme_bg_color);
        if let Some((rgba, w, h)) = &shots.preview {
            let texture_id = egui::Id::NULL.with("export_preview_texture");
            let image = egui::ColorImage::from_rgba_unmultiplied([*w as usize, *h as usize], rgba);
            let mut texture: Option<egui::TextureHandle> = ui.data(|d| d.get_temp(texture_id));
            match &mut texture {
                Some(t) if t.size() == [*w as usize, *h as usize] && ui.data(|d| d.get_temp::<usize>(texture_id.with("len"))) == Some(rgba.len() ^ rgba.iter().step_by(997).map(|b| *b as usize).sum::<usize>()) => {}
                Some(t) => t.set(image, egui::TextureOptions::LINEAR),
                None => texture = Some(ui.ctx().load_texture("export_preview", image, egui::TextureOptions::LINEAR)),
            }
            if let Some(t) = texture {
                ui.painter().image(t.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                ui.data_mut(|d| {
                    d.insert_temp(texture_id.with("len"), rgba.len() ^ rgba.iter().step_by(997).map(|b| *b as usize).sum::<usize>());
                    d.insert_temp(texture_id, t);
                });
            }
        } else {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, t("export.preview_wait"), egui::FontId::proportional(11.0), ui.visuals().weak_text_color());
        }
        ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(0xFF, 0xB3, 0x00)), egui::StrokeKind::Inside);
        if response.on_hover_text(t("export.preview_refresh")).clicked() {
            shots.preview_wanted = Some((camera, (width as u32 * 2, height as u32 * 2)));
        }
        // the time of the animation the picture shows
        if self.tl.duration > 0.0 {
            let mut time = shots.preview_time.unwrap_or(self.s.time);
            ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = width - 60.0;
                if ui.add(egui::Slider::new(&mut time, 0.0..=self.tl.duration).show_value(false)).changed() {
                    shots.preview_time = Some(time);
                    shots.preview_wanted = Some((camera, (width as u32 * 2, height as u32 * 2)));
                }
                ui.weak(format!("{time:.1} s"));
            });
        }
        ui.add_space(6.0);
    }

    /// What the picture is of: a camera, a composition, or each of them.
    /// What the video says of who made it: the title and the model's author and licence as they are (read), the editor
    /// (kept in the animation) and the decorator (kept in the scene) to write.
    fn export_credits(&mut self, ui: &mut egui::Ui, decorator: &mut String) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(t("export.credits")).small().strong().weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.weak(t("export.credits_in_mp4"));
            });
        });
        let read = |key: &str| self.export.credits.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_default();
        let rows = [("export.credit_title", read("title")), ("export.credit_author", read("artist")), ("export.credit_licence", read("copyright"))];
        egui::Grid::new("export_credits").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            for (label, value) in rows {
                ui.label(t(label));
                ui.add_enabled(false, egui::TextEdit::singleline(&mut value.clone()).desired_width(ui.available_width()));
                ui.end_row();
            }
            ui.label(egui::RichText::new(t("export.credit_editor")).strong());
            ui.add(egui::TextEdit::singleline(&mut self.tl.editor).desired_width(ui.available_width()).hint_text(t("export.credit_editor_hint")));
            ui.end_row();
            ui.label(egui::RichText::new(t("export.credit_decorator")).strong());
            ui.add(egui::TextEdit::singleline(decorator).desired_width(ui.available_width()).hint_text(t("export.credit_decorator_hint")));
            ui.end_row();
        });
        ui.weak(t("export.credits_help"));
    }

    fn export_source(&mut self, ui: &mut egui::Ui, shots: &ShotUi, stage: &StageUi) {
        use tessera_player::shots::CaptureRequest as Ask;
        let mut sources: Vec<(Ask, String)> = shots.cameras.iter().enumerate().map(|(i, c)| (Ask::One(i), c.name.clone())).collect();
        sources.extend(stage.state.compositions.iter().enumerate().map(|(i, c)| (Ask::Composition(i), c.name.clone())));
        if shots.cameras.len() > 1 {
            sources.push((Ask::Each, t("export.each_camera")));
        }
        if stage.state.compositions.len() > 1 {
            sources.push((Ask::Compositions, t("export.each_composition")));
        }
        // the camera looked through, else the selected one, unless another was picked
        if !sources.iter().any(|(a, _)| Some(*a) == self.export.source) {
            let shown = shots.looking.or(shots.selected).filter(|i| *i < shots.cameras.len());
            self.export.source = shown.map(Ask::One).or_else(|| sources.first().map(|s| s.0));
        }
        ui.label(egui::RichText::new(t("export.source")).small().strong().weak());
        let current = sources.iter().find(|(a, _)| Some(*a) == self.export.source).map_or_else(|| t("export.no_camera"), |s| s.1.clone());
        egui::ComboBox::from_id_salt("export_source").selected_text(current).width(300.0).show_ui(ui, |ui| {
            for (ask, name) in &sources {
                ui.selectable_value(&mut self.export.source, Some(*ask), name);
            }
        });
    }

    /// The file of the video, or the folder of the images.
    fn export_target(&mut self, ui: &mut egui::Ui) {
        let video = self.export.video;
        // where the export goes when the field is left empty (the desktop; the browser does not show the field)
        let folder = std::env::current_dir().unwrap_or_default().join(&self.shots_dir);
        let hint = crate::i18n::ta(if video { "timeline.export_file_hint" } else { "timeline.export_folder_hint" }, &[&folder.display().to_string()]);
        let field = if video { &mut self.export.video_file } else { &mut self.export.images_dir };
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(field).desired_width(300.0).hint_text(hint));
            #[cfg(not(target_arch = "wasm32"))]
            {
                let clicked = ui.button(t("timeline.export_browse")).clicked();
                let ask = move || {
                    // the dialog opens in the captures folder, which is made for it
                    if clicked {
                        let _ = std::fs::create_dir_all(&folder);
                    }
                    let dialog = rfd::FileDialog::new().set_directory(&folder);
                    if video { dialog.add_filter("MP4", &["mp4"]).set_file_name("sequence.mp4").save_file() } else { dialog.pick_folder() }
                };
                if let Some(Some(path)) = crate::sysdialog::picked(ui.ctx(), ui.scope_id().with(("export.browse", video)), clicked, ask) {
                    *field = path.display().to_string();
                }
            }
        });
    }

    /// Once `ffmpeg` is done (the folder of the images has gone): open the video, or the folder that holds it.
    #[cfg(not(target_arch = "wasm32"))]
    fn export_written(&mut self, ui: &mut egui::Ui) {
        let Some((file, images)) = &self.export.written else { return };
        let file = std::path::Path::new(file);
        if std::path::Path::new(images).exists() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t("export.encoding"));
            });
            return;
        }
        let Ok(size) = file.metadata().map(|m| m.len()) else { return };
        ui.horizontal(|ui| {
            ui.label(format!("{} \u{b7} {}", file.file_name().unwrap_or_default().to_string_lossy(), crate::i18n::ta("export.about_mb", &[&format!("{:.1}", size as f64 / 1e6)])));
            if ui.button(t("export.open")).clicked() {
                crate::logs_ui::open_in_system(file);
            }
            if ui.button(t("export.reveal")).clicked() {
                crate::logs_ui::open_in_system(file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new(".")));
            }
        });
    }

    /// The confirmation of a cleaning: says what would go, and does it only when told to.
    pub(super) fn cleanup_window(&mut self, ctx: &egui::Context, shots: &ShotUi, stage: &StageUi) {
        // the cameras that a composition cut to shows
        let used_by_compositions: Vec<String> = stage.state.compositions.iter().filter(|c| self.tl.is_cut_to(&c.id)).flat_map(|c| c.cameras().map(str::to_string)).collect();
        let Some(kind) = self.cleanup_confirm else { return };
        // The cameras that stay: the one the view looks through, those the split screen shows (the first four), and, in
        // the timeline itself, those a cut looks through.
        let mut why: Vec<(String, String, String)> = Vec::new(); // (id, name, reason)
        for (i, c) in shots.cameras.iter().enumerate() {
            let mut reasons = Vec::new();
            if shots.looking == Some(i) {
                reasons.push(t("timeline.keep_active"));
            }
            if shots.split && i < 4 {
                reasons.push(t("timeline.keep_split"));
            }
            if self.tl.is_cut_to(&c.id) || used_by_compositions.contains(&c.id) {
                reasons.push(t("timeline.keep_cut"));
            }
            if !reasons.is_empty() {
                why.push((c.id.clone(), c.name.clone(), reasons.join(", ")));
            }
        }
        let keep: Vec<String> = why.iter().map(|(id, _, _)| id.clone()).collect();
        let unused = self.tl.unused_tracks(&keep);
        let report = {
            let mut copy = self.tl.clone();
            copy.clean()
        };
        let nothing = match kind {
            super::super::Cleanup::Keys => report.keys == 0 && report.constant_tracks == 0,
            super::super::Cleanup::Unused => unused.is_empty(),
        };
        let mut decision: Option<bool> = None;
        let title = t(match kind {
            super::super::Cleanup::Keys => "timeline.clean",
            super::super::Cleanup::Unused => "timeline.unused",
        });
        let mut open = true;
        crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "cleanup", title: &title, width: 460.0 }, &mut open, |ui| {
            use crate::window_frame as frame;
            if !nothing {
                frame::banner_text(ui, frame::Tone::Warn, &t("timeline.destroys"), None);
            }
            frame::body(ui, |ui| {
                match kind {
                    super::super::Cleanup::Keys => {
                        ui.label(t("timeline.clean_what"));
                        ui.label(crate::i18n::ta("timeline.clean_found", &[&report.keys.to_string(), &report.constant_tracks.to_string()]));
                    }
                    super::super::Cleanup::Unused => {
                        ui.label(t("timeline.unused_what"));
                        let mut names: Vec<String> = unused.iter().map(|p| p.rsplit_once('/').map_or(p.clone(), |(o, _)| o.to_string())).collect();
                        names.sort();
                        names.dedup();
                        ui.label(crate::i18n::ta("timeline.unused_found", &[&unused.len().to_string(), &names.join(", ")]));
                        if !why.is_empty() {
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new(t("timeline.kept")).weak());
                            for (_, name, reason) in &why {
                                ui.label(format!("\u{2022}  {name} : {reason}"));
                            }
                        }
                    }
                }
            });
            match frame::actions_plain(ui, &[&t("timeline.motion_cancel")], &t("timeline.clean_do"), !nothing) {
                crate::widgets::Footer::Main => decision = Some(true),
                crate::widgets::Footer::Cancel => decision = Some(false),
                _ => {}
            }
        });
        let escaped = !open;
        if escaped {
            decision = Some(false);
        }
        if let Some(go) = decision {
            self.cleanup_confirm = None;
            if go {
                match kind {
                    super::super::Cleanup::Keys => {
                        self.tl.clean();
                    }
                    super::super::Cleanup::Unused => {
                        self.tl.remove_tracks(&unused);
                    }
                }
                self.selected_keys.clear();
                self.selected_track = None;
                self.dirty = true;
            }
        }
    }

    /// The confirmation of a change of mode that converts keys.
    pub(super) fn motion_window(&mut self, ctx: &egui::Context, stage: &mut StageUi, shots: &mut ShotUi) {
        let Some((object, orbit)) = self.motion_confirm.clone() else { return };
        let mut decision: Option<bool> = None;
        let title = t(if orbit { "timeline.motion_to_orbit" } else { "timeline.motion_to_position" });
        let mut open = true;
        crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "motion", title: &title, width: 420.0 }, &mut open, |ui| {
            use crate::window_frame as frame;
            frame::banner_text(ui, frame::Tone::Warn, &t(if orbit { "timeline.motion_warn_orbit" } else { "timeline.motion_warn_position" }), None);
            frame::body(ui, |ui| {
                ui.label(object.as_str());
            });
            match frame::actions_plain(ui, &[&t("timeline.motion_cancel")], &t("timeline.motion_convert"), true) {
                crate::widgets::Footer::Main => decision = Some(true),
                crate::widgets::Footer::Cancel => decision = Some(false),
                _ => {}
            }
        });
        let escaped = !open;
        if escaped {
            decision = Some(false);
        }
        if let Some(go) = decision {
            self.motion_confirm = None;
            if go {
                self.convert_motion(stage, shots, &object, orbit);
            }
        }
    }

    /// Removes the formula of `path`: the parameter goes back to its keys, or to its value.
    pub(super) fn remove_formula(&mut self, path: &str) {
        let _ = self.tl.set_formula(path, "");
        self.formula_text.remove(path);
        self.formula_typo.remove(path);
        self.formula_errors.retain(|(d, _)| d != path);
        self.dirty = true;
    }

    /// The formula of a parameter, in a small window (the layers column has only a line for it).
    pub(super) fn formula_window(&mut self, ctx: &egui::Context, stage: &mut StageUi, shots: &mut ShotUi) {
        let Some(path) = self.formula_dialog.clone() else { return };
        let mut open = true;
        let insertables: Vec<(String, Vec<String>)> = {
            let objects = self.scene(stage, shots).objects();
            objects.into_iter().map(|o| { let p = self.scene(stage, shots).paths_of(&o); (o, p) }).collect()
        };
        let title = format!("ƒ  {path}");
        let mut close = false;
        let mut remove = false;
        crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "formula", title: &title, width: 520.0 }, &mut open, |ui| {
            use crate::window_frame as frame;
            frame::body(ui, |ui| {
            let mut text = self.formula_text.get(&path).cloned().unwrap_or_default();
            let before = text.clone();
            ui.add(egui::TextEdit::singleline(&mut text).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).hint_text(t("timeline.formula_hint")));
            egui::ComboBox::from_id_salt("formula_insert_win").selected_text(t("timeline.formula_insert")).width(220.0).show_ui(ui, |ui| {
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for (object, params) in &insertables {
                        egui::CollapsingHeader::new(object).id_salt(("fw_obj", object)).show(ui, |ui| {
                            for p in params {
                                let name = p.strip_prefix(&format!("{object}/")).unwrap_or(p);
                                if ui.selectable_label(false, name).clicked() {
                                    text.push_str(&format!("get(\"{p}\")"));
                                }
                            }
                        });
                    }
                });
            });
            if text != before {
                self.formula_text.insert(path.clone(), text.clone());
                match self.tl.set_formula(&path, &text) {
                    Ok(()) => {
                        self.formula_typo.remove(&path);
                        self.dirty = true;
                    }
                    Err(e) => {
                        self.formula_typo.insert(path.clone(), e);
                    }
                }
            }
            match self.formula_typo.get(&path).cloned().or_else(|| self.formula_errors.iter().find(|(d, _)| *d == path).map(|(_, e)| e.clone())) {
                Some(e) => {
                    ui.colored_label(Color32::from_rgb(235, 110, 90), e);
                }
                None => {
                    ui.weak(t("timeline.formula_help"));
                }
            }
            });
            match frame::actions_plain(ui, &[&t("timeline.formula_delete")], &t("win.close"), true) {
                crate::widgets::Footer::Main => close = true,
                crate::widgets::Footer::Other(_) => {
                    remove = true;
                    close = true;
                }
                _ => {}
            }
        });
        if remove {
            self.remove_formula(&path);
        }
        if close {
            open = false;
        }
        if !open {
            self.formula_dialog = None;
        }
    }
}

/// The shape and the size of the pictures; a size set elsewhere stays until another is picked.
fn format_row(ui: &mut egui::Ui, output: &mut (u32, u32)) {
    const SHAPES: [(&str, u32, u32); 4] = [("16:9", 16, 9), ("1:1", 1, 1), ("4:5", 4, 5), ("9:16", 9, 16)];
    const SIZES: [(&str, u32); 3] = [("720p", 720), ("1080p", 1080), ("4K", 2160)];
    // the size is that of the short side
    let short = output.0.min(output.1);
    let shape = SHAPES.iter().position(|(_, a, b)| output.0 * b == output.1 * a);
    let sized = |(a, b): (u32, u32), short: u32| if a >= b { (short * a / b, short) } else { (short, short * b / a) };
    ui.horizontal(|ui| {
        for (i, (name, a, b)) in SHAPES.iter().enumerate() {
            if ui.selectable_label(shape == Some(i), *name).clicked() {
                *output = sized((*a, *b), short);
            }
        }
        // free: any width and height, written by hand (the size row then shows both fields)
        if ui.selectable_label(shape.is_none(), t("export.free")).clicked() && shape.is_some() {
            // a hair off the ratio, so that it no longer matches one
            output.0 += 2;
        }
    });
    ui.horizontal(|ui| {
        for (name, side) in SIZES {
            if ui.selectable_label(short == side, name).clicked() {
                let (a, b) = shape.map_or(*output, |i| (SHAPES[i].1, SHAPES[i].2));
                *output = sized((a, b), side);
            }
        }
        if shape.is_none() {
            ui.add(egui::DragValue::new(&mut output.0).range(64..=8192).speed(2));
            ui.weak("\u{d7}");
            ui.add(egui::DragValue::new(&mut output.1).range(64..=8192).speed(2));
        } else {
            ui.weak(format!("{} \u{d7} {}", output.0, output.1));
        }
    });
}
