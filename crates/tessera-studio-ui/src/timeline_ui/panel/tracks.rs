//! The layers and their tracks: ruler, keys and cuts.

use super::*;

pub(super) fn draw_key(p: &egui::Painter, c: egui::Pos2, shape: Shape, fill: Color32, ring: Option<Color32>) {
    let r = 5.0;
    match shape {
        Shape::Diamond => {
            p.add(egui::Shape::convex_polygon(vec![c + vec2(0.0, -r - 1.0), c + vec2(r + 1.0, 0.0), c + vec2(0.0, r + 1.0), c + vec2(-r - 1.0, 0.0)], fill, Stroke::NONE));
        }
        Shape::Circle => {
            p.circle_filled(c, r, fill);
        }
        Shape::Square => {
            p.rect_filled(Rect::from_center_size(c, vec2(r * 1.7, r * 1.7)), 1.0, fill);
        }
    }
    if let Some(ring) = ring {
        p.circle_stroke(c, r + 3.0, Stroke::new(1.5, ring));
    }
}

/// Whether the value of `path` is picked by name in a list.
fn is_choice(path: &str, stage: &StageUi) -> bool {
    match path.strip_prefix("params/") {
        Some(id) => stage.state.params.iter().any(|p| p.id == id && !p.options.is_empty() && !p.is_switch()),
        None => tessera_timeline::PropKind::of(path) == tessera_timeline::PropKind::Choice,
    }
}

/// The value cell of a setting of the scene, after what it declares: a box for a switch, the list of its options, or a
/// number dragged by its step within its bounds. Returns whether the hand changed it, and the value.
fn param_cell(ui: &mut egui::Ui, r: Rect, path: &str, spec: &tessera_stage::ParamSpec, value: f64) -> (bool, f64) {
    if spec.is_switch() {
        let mut on = value >= 0.5;
        let changed = ui.put(r, egui::Checkbox::without_text(&mut on)).changed();
        return (changed, f64::from(on));
    }
    if !spec.options.is_empty() {
        let mut n = (value.round().max(0.0) as usize).min(spec.options.len() - 1);
        let name = |i: usize| crate::i18n::decor(&spec.options[i]);
        let changed = ui
            .scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                let mut picked = false;
                egui::ComboBox::from_id_salt(("tl_param", path)).selected_text(name(n)).width((r.width() - 6.0).max(40.0)).show_ui(ui, |ui| {
                    for i in 0..spec.options.len() {
                        picked |= ui.selectable_value(&mut n, i, name(i)).clicked();
                    }
                });
                picked
            })
            .inner;
        return (changed, n as f64);
    }
    let step = spec.step();
    let decimals = if step >= 1.0 { 0 } else if step >= 0.1 { 1 } else { 2 };
    let mut v = value;
    let mut drag = egui::DragValue::new(&mut v).speed(if step >= 1.0 { 0.2 } else { step * 0.5 }).max_decimals(decimals);
    if let Some((lo, hi)) = spec.bounds() {
        drag = drag.range(lo..=hi);
    }
    let reply = ui.put(r, drag);
    let changed = reply.changed() && (reply.dragged() || reply.has_focus() || reply.lost_focus() || reply.drag_stopped());
    (changed, if changed { (v / step).round() * step } else { value })
}

impl TimelineUi {
    pub(super) fn body(&mut self, ui: &mut egui::Ui, stage: &mut StageUi, shots: &mut ShotUi, rows: &[Row], st: &CardStyle) {
        let width = ui.available_width();
        let track_w = (width - LEFT_W).max(100.0);
        self.clamp_view(track_w);
        let ctx = ui.ctx().clone();

        // What is read once for the whole panel: the value of every parameter shown.
        let mut values: HashMap<String, f64> = HashMap::new();
        for r in rows {
            if let Row::Param { paths, .. } = r {
                for p in paths {
                    if let Some(v) = self.scene(stage, shots).get(p) {
                        // the scene knows an angle within one turn: the track says how many turns it has made
                        values.insert(p.clone(), self.tl.unwrapped(p, self.time, v));
                    }
                }
            }
        }
        self.key_hits.clear();
        self.row_paths.clear();
        self.aim_weights = shots.cameras.iter().map(|c| (format!("cameras/{}", c.id), c.aim_weight)).collect();
        // the cuts row is not part of what scrolls
        let rows = &rows[1..];
        let total_h = rows.len() as f32 * ROW_H;
        let mut edits: Vec<(String, f64, bool)> = Vec::new();
        let mut key_now: Vec<(Vec<String>, bool)> = Vec::new();
        let mut clear_keys: Vec<Vec<String>> = Vec::new();
        let mut toggle_layer: Option<String> = None;
        let mut toggle_group: Option<String> = None;
        let mut mute_layer: Option<String> = None;
        let mut open_formula: Option<String> = None;
        let mut delete_formula: Option<String> = None;
        let mut switch_motion: Option<(String, bool)> = None;
        let mut toggle_row: Option<Vec<String>> = None;

        // The time bar stays at the top while the rows scroll under it: the rectangle that selects
        // keys never takes it, so the playhead can always be moved.
        let (head, _) = ui.allocate_exact_size(vec2(width, RULER_H), egui::Sense::hover());
        {
            let hp = ui.painter().with_clip_rect(head.intersect(ui.clip_rect()));
            let hleft = Rect::from_min_size(head.min, vec2(LEFT_W, RULER_H));
            let hruler = Rect::from_min_size(pos2(head.min.x + LEFT_W, head.min.y), vec2(track_w, RULER_H));
            hp.rect_filled(hleft, 0.0, st.header);
            ui.put(hleft.shrink2(vec2(8.0, 3.0)), egui::TextEdit::singleline(&mut self.layer_filter).hint_text(t("timeline.filter")).frame(egui::Frame::NONE).font(egui::FontId::proportional(11.0)));
            hp.line_segment([pos2(hruler.left(), head.top()), pos2(hruler.left(), head.bottom())], Stroke::new(1.0, st.border));
            hp.rect_filled(hruler, 0.0, st.header.gamma_multiply(0.8));
            self.ruler(ui, &hp, hruler, st);
            // the head of the playhead
            let x = self.x_of(hruler.left(), track_w, self.time);
            if x >= hruler.left() && x <= hruler.right() {
                hp.line_segment([pos2(x, hruler.top() + 6.0), pos2(x, hruler.bottom())], Stroke::new(1.5, ORANGE));
                hp.add(egui::Shape::convex_polygon(vec![pos2(x - 6.0, hruler.bottom() - 9.0), pos2(x + 6.0, hruler.bottom() - 9.0), pos2(x, hruler.bottom() - 1.0)], ORANGE, Stroke::NONE));
            }
        }
        // The cuts stay there too, under the time bar.
        ui.spacing_mut().item_spacing.y = 0.0;
        let (cuts_row, _) = ui.allocate_exact_size(vec2(width, ROW_H), egui::Sense::hover());
        {
            let cp = ui.painter().with_clip_rect(cuts_row.intersect(ui.clip_rect()));
            let lrow = Rect::from_min_size(cuts_row.min, vec2(LEFT_W, ROW_H));
            let trow = Rect::from_min_size(pos2(cuts_row.min.x + LEFT_W, cuts_row.min.y), vec2(track_w, ROW_H));
            cp.rect_filled(cuts_row, 0.0, st.header.gamma_multiply(0.55));
            cp.line_segment([cuts_row.left_bottom(), cuts_row.right_bottom()], Stroke::new(1.0, st.border));
            cp.line_segment([trow.left_top(), trow.left_bottom()], Stroke::new(1.0, st.border));
            draw_icon(&cp, Rect::from_center_size(lrow.left_center() + vec2(22.0, 0.0), vec2(14.0, 14.0)), Icon::Cut, st.icon);
            cp.text(lrow.left_center() + vec2(36.0, 0.0), egui::Align2::LEFT_CENTER, format!("{} ({})", t("timeline.cuts"), self.tl.cuts.len()), egui::FontId::proportional(13.0), st.title);
            self.cut_track(ui, &cp, trow, shots, stage, st);
            let x = self.x_of(trow.left(), track_w, self.time);
            if x >= trow.left() && x <= trow.right() {
                cp.line_segment([pos2(x, trow.top()), pos2(x, trow.bottom())], Stroke::new(1.5, ORANGE));
            }
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(width, total_h.max(ui.available_height())), egui::Sense::hover());
            let left = Rect::from_min_size(rect.min, vec2(LEFT_W, rect.height()));
            let tracks = Rect::from_min_size(pos2(rect.min.x + LEFT_W, rect.min.y), vec2(track_w, rect.height()));
            let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            p.rect_filled(left, 0.0, st.card.gamma_multiply(0.9));
            p.line_segment([pos2(tracks.left(), rect.top()), pos2(tracks.left(), rect.bottom())], Stroke::new(1.0, st.border));

            // ---- the rows
            let mut y = rect.top();
            for (i, row) in rows.iter().enumerate() {
                let line = Rect::from_min_size(pos2(rect.left(), y), vec2(width, ROW_H));
                let selected = match row {
                    Row::Param { paths, .. } => paths.iter().any(|p| self.selected_track.as_deref() == Some(p.as_str())),
                    _ => false,
                };
                if selected {
                    p.rect_filled(line, 0.0, ORANGE.gamma_multiply(0.13));
                } else if matches!(row, Row::Layer(_) | Row::Cuts) {
                    p.rect_filled(line, 0.0, st.header.gamma_multiply(0.55));
                } else if i % 2 == 1 {
                    p.rect_filled(line, 0.0, Color32::from_white_alpha(3));
                }
                p.line_segment([pos2(rect.left(), y + ROW_H), pos2(rect.right(), y + ROW_H)], Stroke::new(1.0, st.border.gamma_multiply(0.5)));
                let lrow = Rect::from_min_size(pos2(left.left(), y), vec2(LEFT_W, ROW_H));
                let trow = Rect::from_min_size(pos2(tracks.left(), y), vec2(track_w, ROW_H));
                match row {
                    Row::Layer(object) => {
                        let open = self.layers_open.contains(object);
                        let muted = self.tl.muted.contains(object);
                        // eye (mute) and chevron (open)
                        let eye = ui.interact(Rect::from_center_size(lrow.left_center() + vec2(14.0, 0.0), vec2(20.0, 20.0)), egui::Id::NULL.with(("eye", object)), egui::Sense::click());
                        draw_eye(&p, eye.rect.center(), !muted, if eye.hovered() { st.title } else { st.icon });
                        if eye.on_hover_text(t("timeline.mute_tip")).clicked() {
                            mute_layer = Some(object.clone());
                        }
                        let chev = ui.interact(Rect::from_min_max(lrow.left_top() + vec2(28.0, 0.0), lrow.right_bottom()), egui::Id::NULL.with(("layer", object)), egui::Sense::click());
                        draw_chevron(&p, lrow.left_center() + vec2(42.0, 0.0), open, st.icon);
                        draw_icon(&p, Rect::from_center_size(lrow.left_center() + vec2(60.0, 0.0), vec2(14.0, 14.0)), layer_icon(object), if muted { st.grip } else { st.icon });
                        p.text(lrow.left_center() + vec2(74.0, 0.0), egui::Align2::LEFT_CENTER, layer_title(object, shots, &stage.state), egui::FontId::proportional(13.0), if muted { st.grip } else { st.title });
                        if chev.clicked() {
                            toggle_layer = Some(object.clone());
                        }
                        // only the keys that have a row below: a track the scene cannot play (the depth of field of a camera
                        // that has none, a light that changed kind...) is not drawn, or the line shows a key attached to nothing
                        let prefix = format!("{object}/");
                        let keyed: Vec<String> = self.tl.tracks.iter().filter(|t| t.path.starts_with(&prefix) && !self.tl.is_inactive_motion(&t.path)).map(|t| t.path.clone()).collect();
                        let live: Vec<String> = {
                            let mut sc = self.scene(stage, shots);
                            keyed.into_iter().filter(|q| sc.get(q).is_some()).collect()
                        };
                        self.layer_track(ui, &p, trow, &live, muted, st);
                    }
                    // a group unfolded: a title (the numbers have their own rows below), with a summary of their keys
                    Row::Param { label, paths, group: Some((id, true)), depth } => {
                        let indent = PROP_INDENT + 16.0 * *depth as f32;
                        draw_chevron(&p, lrow.left_center() + vec2(14.0 + indent, 0.0), true, st.icon);
                        p.text(lrow.left_center() + vec2(46.0 + indent, 0.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(12.0), st.title);
                        let hit = ui.interact(Rect::from_min_max(lrow.left_top(), pos2(lrow.left() + 150.0, lrow.bottom())), egui::Id::NULL.with(("group", id)), egui::Sense::click());
                        if hit.clicked() {
                            toggle_group = Some(id.clone());
                        }
                        self.group_summary(&p, trow, paths, st);
                        if let Some((obj, orbit)) = motion_switch(id, &self.tl) {
                            if motion_choice(ui, &p, lrow, indent, orbit) {
                                switch_motion = Some((obj, !orbit));
                            }
                        }
                    }
                    Row::Param { label, paths, group, depth } => {
                        let indent = PROP_INDENT + 16.0 * *depth as f32;
                        // The name stops where the values begin (cut with an ellipsis): a long one never runs over them.
                        let numbers = if paths.len() > 3 { 0 } else { paths.len() };
                        let cell = if paths.first().is_some_and(|q| is_choice(q, stage)) { 146.0 } else { 52.0 };
                        let room = (lrow.right() - 58.0 - cell * numbers as f32 - 8.0) - (lrow.left() + 46.0 + indent);
                        let text_color = if selected { ORANGE } else { st.title.gamma_multiply(0.9) };
                        let galley = ellipsized(&p, label, egui::FontId::proportional(12.0), text_color, room.max(24.0));
                        p.galley(pos2(lrow.left() + 46.0 + indent, lrow.center().y - galley.size().y / 2.0), galley, text_color);
                        // a folded group: a chevron to unfold it (its numbers are shown in the row)
                        if let Some((id, _)) = group {
                            draw_chevron(&p, lrow.left_center() + vec2(14.0 + indent, 0.0), false, st.icon);
                            let hit = ui.interact(Rect::from_min_max(lrow.left_top(), pos2(lrow.left() + 22.0 + indent, lrow.bottom())), egui::Id::NULL.with(("group", id)), egui::Sense::click());
                            if hit.clicked() {
                                toggle_group = Some(id.clone());
                            }
                            if let Some((obj, orbit)) = motion_switch(id, &self.tl) {
                                if motion_pill(ui, &p, lrow, indent, orbit) {
                                    switch_motion = Some((obj, !orbit));
                                }
                            }
                        }
                        // the values: one drag value per number
                        let animated = paths.iter().any(|q| self.tl.track(q).is_some());
                        let driven = paths.iter().any(|q| self.tl.formula_of(q).is_some());
                        // a choice shows its option's name: a wider cell
                        let cell_w = if paths.first().is_some_and(|q| is_choice(q, stage)) { 146.0 } else { 52.0 };
                        // a group of many numbers shows none of them while folded (the width is not there): unfold it
                        let shown: &[String] = if paths.len() > 3 { &[] } else { paths };
                        let x0 = lrow.right() - 58.0 - cell_w * shown.len() as f32;
                        for (k, path) in shown.iter().enumerate() {
                            let mut v = values.get(path).copied().unwrap_or(0.0);
                            let r = Rect::from_min_size(pos2(x0 + k as f32 * cell_w, y + 3.0), vec2(cell_w - 4.0, ROW_H - 6.0));
                            let speed = (v.abs() * 0.01).max(0.01);
                            let kind = tessera_timeline::PropKind::of(path);
                            // a setting of the scene says itself what it takes
                            let param = path.strip_prefix("params/").and_then(|id| stage.state.params.iter().find(|p| p.id == id));
                            let changed = if let Some(spec) = param {
                                let (c, value) = ui.add_enabled_ui(!driven, |ui| param_cell(ui, r, path, spec, v)).inner;
                                v = value;
                                c
                            } else if kind == tessera_timeline::PropKind::Switch {
                                let mut on = v >= 0.5;
                                let c = ui.put(r, egui::Checkbox::without_text(&mut on)).changed();
                                v = f64::from(on);
                                c
                            } else if kind == tessera_timeline::PropKind::Choice {
                                // a drop-down of the options by name; the track keeps the choice held between keys
                                let count = tessera_timeline::PropKind::options(path).unwrap_or(1);
                                let mut n = v.round().clamp(0.0, count.saturating_sub(1) as f64);
                                let name = |i: usize| crate::assembly_panel::choice_label(path, i).unwrap_or_default();
                                let c = ui
                                    .scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                                        // the name stays on one line (cut with an ellipsis if it is too long)
                                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                                        let mut picked = false;
                                        ui.add_enabled_ui(!driven, |ui| {
                                            egui::ComboBox::from_id_salt(("tl_choice", path)).selected_text(name(n as usize)).width((r.width() - 6.0).max(40.0)).show_ui(ui, |ui| {
                                                for i in 0..count {
                                                    picked |= ui.selectable_value(&mut n, i as f64, name(i)).clicked();
                                                }
                                            });
                                        });
                                        picked
                                    })
                                    .inner;
                                v = n;
                                c
                            } else {
                                let mut dv = egui::DragValue::new(&mut v).speed(speed).max_decimals(2);
                                if kind == tessera_timeline::PropKind::Channel {
                                    dv = dv.range(0.0..=255.0).max_decimals(0);
                                } else if kind == tessera_timeline::PropKind::Integer {
                                    // one step at a time, from 0
                                    dv = dv.speed(0.1).max_decimals(0);
                                    if let Some((lo, hi)) = tessera_timeline::PropKind::range(path) {
                                        dv = dv.range(lo..=hi);
                                    }
                                } else if let Some((lo, hi)) = tessera_timeline::PropKind::range(path) {
                                    // strict: the drag stops at the bounds, nothing outside is ever shown or kept
                                    dv = dv.range(lo..=hi);
                                    if hi - lo <= 1000.0 {
                                        dv = dv.speed(((hi - lo) / 300.0).max(0.002));
                                    }
                                }
                                // Only the hand counts: a value the animation wrote (and the cell clamped to its range, or rounded) is not an edit,
                                // or every seek would key it again.
                                let reply = ui.add_enabled_ui(!driven, |ui| ui.put(r, dv)).inner;
                                let c = reply.changed() && (reply.dragged() || reply.has_focus() || reply.lost_focus() || reply.drag_stopped());
                                if c && kind == tessera_timeline::PropKind::Integer {
                                    v = v.round();
                                }
                                c
                            };
                            if changed {
                                // a number with no keys yet gets its first one, at the playhead, as soon as it is dragged
                                edits.push((path.clone(), v, true));
                            }
                        }
                        // the stopwatch: key every number of the row at the playhead
                        let sw = ui.interact(Rect::from_center_size(lrow.right_center() - vec2(16.0, 0.0), vec2(22.0, 22.0)), egui::Id::NULL.with(("watch", &paths[0])), egui::Sense::click());
                        let keyed_here = paths.iter().any(|q| self.tl.track(q).is_some_and(|tr| tr.keys.iter().any(|k| (k.t - self.time).abs() < 1e-6)));
                        draw_stopwatch(&p, sw.rect.center(), if keyed_here { ORANGE } else if animated { ORANGE.gamma_multiply(0.7) } else if sw.hovered() { st.title } else { st.icon });
                        // the keys of an animated row can be switched off (they stay, greyed, and nothing plays them)
                        let (row_off, layer_off) = (paths.iter().all(|q| self.tl.is_muted(q)), paths.iter().all(|q| self.tl.is_muted(q)) && !paths.iter().any(|q| self.tl.muted.contains(q)));
                        if animated && !layer_off {
                            let toggle = ui.interact(Rect::from_center_size(lrow.right_center() - vec2(40.0, 0.0), vec2(22.0, 22.0)), egui::Id::NULL.with(("keys_on", &paths[0])), egui::Sense::click());
                            draw_eye(&p, toggle.rect.center(), !row_off, if toggle.hovered() { st.title } else if row_off { st.grip } else { st.icon });
                            if toggle.on_hover_text(t(if row_off { "timeline.keys_on" } else { "timeline.keys_off" })).clicked() {
                                toggle_row = Some(paths.iter().filter(|q| self.tl.track(q).is_some()).cloned().collect());
                            }
                        }
                        // a lit stopwatch (the row has keys) removes them all; an unlit one keys the values at the playhead
                        if sw.on_hover_text(t(if animated { "timeline.clear_keys" } else { "timeline.key_prop" })).clicked() {
                            if animated {
                                clear_keys.push(paths.clone());
                            } else {
                                key_now.push((paths.clone(), true));
                            }
                        }
                        // the ƒ: a formula for the first number (a vector keeps one formula per number)
                        let fx = ui.interact(Rect::from_center_size(lrow.left_center() + vec2(28.0 + indent, 0.0), vec2(14.0, 20.0)), egui::Id::NULL.with(("f", &paths[0])), egui::Sense::click());
                        let blue = Color32::from_rgb(0x4F, 0xC3, 0xF7);
                        p.text(fx.rect.center(), egui::Align2::CENTER_CENTER, "ƒ", egui::FontId::proportional(13.0), if driven { blue } else if fx.hovered() { st.title } else { st.grip.gamma_multiply(0.8) });
                        if fx.on_hover_text(t("timeline.formula_tip")).clicked() {
                            open_formula = Some(paths[0].clone());
                        }
                        self.param_track(ui, &p, trow, row, selected, st);
                    }
                    Row::Formula { path } => {
                        let blue = Color32::from_rgb(0x4F, 0xC3, 0xF7);
                        p.text(lrow.left_center() + vec2(46.0 + PROP_INDENT, 0.0), egui::Align2::LEFT_CENTER, format!("ƒ {}", t("timeline.expression")), egui::FontId::proportional(12.0), blue);
                        let src = self.tl.formula_of(path).unwrap_or_default().to_string();
                        let err = self.formula_errors.iter().any(|(d, _)| d == path);
                        let galley = p.layout_no_wrap(format!("= {src}"), egui::FontId::monospace(11.0), if err { Color32::from_rgb(235, 110, 90) } else { st.icon });
                        let clip = Rect::from_min_max(lrow.left_top() + vec2(150.0, 0.0), lrow.right_bottom());
                        p.with_clip_rect(clip).galley(pos2(clip.left(), lrow.center().y - galley.size().y / 2.0), galley, st.icon);
                        let hit = ui.interact(lrow, egui::Id::NULL.with(("fr", path)), egui::Sense::click());
                        if hit.clicked() {
                            open_formula = Some(path.clone());
                        }
                        // the bin: removes the formula
                        let bin = ui.interact(Rect::from_center_size(pos2(lrow.right() - 14.0, lrow.center().y), vec2(20.0, 20.0)), egui::Id::NULL.with(("fdel", path)), egui::Sense::click());
                        crate::widgets::trash(&p, bin.rect.center(), if bin.hovered() { st.title } else { st.grip.gamma_multiply(0.8) });
                        if bin.on_hover_text(t("timeline.formula_delete")).clicked() {
                            delete_formula = Some(path.clone());
                        }
                        // the bar of a formula: the whole timeline, as in the mock-up
                        p.line_segment([pos2(trow.left() + 6.0, trow.center().y), pos2(trow.right() - 6.0, trow.center().y)], Stroke::new(2.0, blue.gamma_multiply(0.55)));
                    }
                    // drawn above, outside what scrolls
                    Row::Cuts => {}
                }
                y += ROW_H;
            }

            // ---- the playhead through everything
            let x = self.x_of(tracks.left(), track_w, self.time);
            if x >= tracks.left() && x <= tracks.right() {
                p.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.5, ORANGE));
            }

            // the rectangle that selects keys
            if let Some((a, b)) = self.marquee {
                let r = Rect::from_two_pos(a, b);
                p.rect_filled(r, 0.0, ORANGE.gamma_multiply(0.12));
                p.rect_stroke(r, 0.0, Stroke::new(1.0, ORANGE), egui::StrokeKind::Inside);
            }

            // wheel: Ctrl zooms around the pointer, Shift (or a sideways scroll) pans
            let over_cuts = |pos: &egui::Pos2| cuts_row.contains(*pos) && pos.x >= tracks.left();
            if let Some(pos) = ctx.pointer_hover_pos().filter(|pos| tracks.contains(*pos) || over_cuts(pos)) {
                let (scroll, ctrl) = ctx.input(|i| (i.smooth_scroll_delta, i.modifiers.command || i.modifiers.ctrl));
                if ctrl && scroll.y != 0.0 {
                    let at = self.t_of(tracks.left(), track_w, pos.x);
                    self.zoom = (self.zoom * (1.0 + scroll.y as f64 * 0.003)).clamp(1.0, 40.0);
                    self.view_start = at - (pos.x - tracks.left() - PAD) as f64 / self.px_per_second(track_w);
                    self.clamp_view(track_w);
                } else if scroll.x != 0.0 || (ctx.input(|i| i.modifiers.shift) && scroll.y != 0.0) {
                    let d = if scroll.x != 0.0 { scroll.x } else { scroll.y };
                    self.view_start -= d as f64 / self.px_per_second(track_w);
                    self.clamp_view(track_w);
                }
            }
            self.shortcuts(&ctx, rect);
        });

        // ---- the marquee ended: the keys inside it are the selection (Shift adds)
        if std::mem::take(&mut self.marquee_done) {
            if let Some((a, b)) = self.marquee.take() {
                let r = Rect::from_two_pos(a, b);
                let inside: Vec<(String, f64)> = self.key_hits.iter().filter(|(_, _, pos)| r.contains(*pos)).map(|(lead, t, _)| (lead.clone(), *t)).collect();
                if !ctx.input(|i| i.modifiers.shift) {
                    self.selected_keys.clear();
                }
                for k in inside {
                    if !self.selected_keys.iter().any(|s| s.0 == k.0 && (s.1 - k.1).abs() < 1e-6) {
                        self.selected_keys.push(k);
                    }
                }
            }
        }

        // ---- what the clicks asked for
        if let Some(o) = toggle_layer {
            if !self.layers_open.remove(&o) {
                self.layers_open.insert(o);
            }
        }
        if let Some(paths) = toggle_row {
            let off = paths.iter().all(|q| self.tl.muted.contains(q));
            if off {
                self.tl.muted.retain(|m| !paths.contains(m));
            } else {
                for q in paths {
                    if !self.tl.muted.contains(&q) {
                        self.tl.muted.push(q);
                    }
                }
            }
            self.dirty = true;
        }
        if let Some(g) = toggle_group {
            if !self.groups_open.remove(&g) {
                self.groups_open.insert(g);
            }
        }
        if let Some(o) = mute_layer {
            if let Some(k) = self.tl.muted.iter().position(|m| *m == o) {
                self.tl.muted.remove(k);
            } else {
                self.tl.muted.push(o);
            }
            self.dirty = true;
        }
        if let Some(path) = delete_formula {
            self.remove_formula(&path);
        }
        if let Some(path) = open_formula {
            self.formula_open = Some(path.clone());
            let existing = self.tl.formula_of(&path).map(str::to_string).unwrap_or_default();
            self.formula_text.entry(path.clone()).or_insert(existing);
            self.formula_dialog = Some(path);
        }
        let (time, chosen) = (self.time, self.easing);
        for (path, v, key) in edits {
            self.scene(stage, shots).set(&path, v);
            if key {
                // keyed as typed: the cell shows the whole angle, so 720 means two turns
                self.tl.set_key(&path, time, v, easing_for(&path, chosen));
            }
            self.dirty = true;
        }
        // the stopwatch of an animated row: its keys go, the value stays what it is now
        for paths in clear_keys {
            for path in &paths {
                self.tl.remove_track(path);
            }
            self.selected_keys.retain(|(lead, _)| !paths.contains(lead));
            if self.selected_track.as_ref().is_some_and(|s| paths.contains(s)) {
                self.selected_track = None;
            }
            self.dirty = true;
        }
        for (paths, _) in key_now {
            for path in paths {
                if let Some(v) = self.scene(stage, shots).get(&path) {
                    let v = self.tl.unwrapped(&path, time, v);
                    self.tl.set_key(&path, time, v, easing_for(&path, chosen));
                }
            }
            self.dirty = true;
        }
        if let Some((object, orbit)) = switch_motion {
            let old = if orbit { "position" } else { "orbit" };
            let has_keys = self.tl.tracks.iter().any(|t| t.path.starts_with(&format!("{object}/{old}/")));
            if has_keys {
                self.motion_confirm = Some((object, orbit));
            } else {
                self.convert_motion(stage, shots, &object, orbit);
            }
        }
        self.motion_window(&ctx, stage, shots);
        self.cleanup_window(&ctx, shots, stage);
        self.export_window(&ctx, shots, stage);
        self.bezier_window(&ctx);
        self.transition_window(&ctx, stage, shots);
        self.formula_window(&ctx, stage, shots);
    }

    /// Changes how a camera or a light is moved (position or orbit), converting its keys.
    pub(super) fn convert_motion(&mut self, stage: &mut StageUi, shots: &mut ShotUi, object: &str, orbit: bool) {
        let time = self.time;
        let s = &mut self.s;
        let mut scene = tessera_timeline::SceneProps { stage: &mut stage.state, cameras: &mut shots.cameras, extras: &mut s.extras };
        s.tl.set_orbit_mode(object, orbit, &mut scene);
        // the converting played the keys at their times: put the scene back at the playhead
        s.tl.apply(time, &mut scene);
        self.selected_keys.retain(|(p, _)| !p.starts_with(&format!("{object}/{}/", if orbit { "position" } else { "orbit" })));
        self.dirty = true;
    }

    /// The ruler: seconds, the work zone, and the seeking: press or drag on it (or on the playhead's
    /// head) to move the playhead. It snaps to the frames and, within a few pixels, to a key (Alt
    /// frees it); dragging past an edge scrolls the timeline.
    pub(super) fn ruler(&mut self, ui: &mut egui::Ui, p: &egui::Painter, ruler: Rect, st: &CardStyle) {
        let w = ruler.width();
        let pps = self.px_per_second(w);
        // a tick every 60+ pixels, on a round number of seconds
        let step = [0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0].into_iter().find(|s| s * pps >= 60.0).unwrap_or(60.0);
        let (a, b) = self.work_zone();
        // outside the work zone, darker
        for (from, to) in [(0.0, a), (b, self.tl.duration)] {
            let (x0, x1) = (self.x_of(ruler.left(), w, from).clamp(ruler.left(), ruler.right()), self.x_of(ruler.left(), w, to).clamp(ruler.left(), ruler.right()));
            if x1 > x0 && self.work.is_some() {
                p.rect_filled(Rect::from_min_max(pos2(x0, ruler.top()), pos2(x1, ruler.bottom())), 0.0, Color32::from_black_alpha(80));
            }
        }
        let mut s = (self.view_start / step).floor() * step;
        while s <= self.view_start + w as f64 / pps + step {
            let x = self.x_of(ruler.left(), w, s);
            if x >= ruler.left() - 1.0 && x <= ruler.right() {
                p.line_segment([pos2(x, ruler.top() + 4.0), pos2(x, ruler.bottom())], Stroke::new(1.0, st.border));
                p.text(pos2(x + 4.0, ruler.top() + 12.0), egui::Align2::LEFT_CENTER, format!("{} s", trim(s)), egui::FontId::proportional(10.0), st.grip);
            }
            s += step;
        }
        // the end of the timeline
        let xe = self.x_of(ruler.left(), w, self.tl.duration);
        if xe <= ruler.right() {
            p.line_segment([pos2(xe, ruler.top()), pos2(xe, ruler.bottom())], Stroke::new(1.0, ORANGE.gamma_multiply(0.5)));
        }
        let resp = ui.interact(ruler, egui::Id::NULL.with("ruler"), egui::Sense::click_and_drag());
        if let (true, Some(pos)) = (resp.clicked() || resp.dragged() || resp.drag_started(), resp.interact_pointer_pos().or(resp.hover_pos())) {
            let free = ui.input(|i| i.modifiers.alt);
            let mut t = self.t_of(ruler.left(), w, pos.x).clamp(0.0, self.tl.duration);
            // to the frame
            t = (t * self.tl.fps).round() / self.tl.fps;
            // to a key, when one is within a few pixels
            if !free {
                let keys: Vec<f64> = self.tl.tracks.iter().flat_map(|tr| tr.keys.iter().map(|k| k.t)).collect();
                if let Some(k) = keys.into_iter().filter(|k| (self.x_of(ruler.left(), w, *k) - pos.x).abs() <= 6.0).min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs())) {
                    t = k;
                }
            }
            self.time = t.clamp(0.0, self.tl.duration);
            self.dirty = true;
            // past an edge the view follows, faster the further out
            if resp.dragged() {
                let over = if pos.x < ruler.left() + 24.0 { pos.x - (ruler.left() + 24.0) } else if pos.x > ruler.right() - 24.0 { pos.x - (ruler.right() - 24.0) } else { 0.0 };
                if over != 0.0 {
                    self.view_start += over as f64 / self.px_per_second(w) * 0.25;
                    self.clamp_view(w);
                    ui.ctx().request_repaint();
                }
            }
        }
        // the edges of the work zone are dragged
        if let Some((za, zb)) = self.work {
            for (k, edge) in [za, zb].into_iter().enumerate() {
                let x = self.x_of(ruler.left(), w, edge);
                let h = Rect::from_center_size(pos2(x, ruler.bottom() - 4.0), vec2(10.0, 12.0));
                p.rect_filled(Rect::from_center_size(pos2(x, ruler.bottom() - 3.0), vec2(4.0, 10.0)), 1.0, ORANGE);
                let r = ui.interact(h, egui::Id::NULL.with(("zone", k)), egui::Sense::drag());
                if let (true, Some(pos)) = (r.dragged(), r.interact_pointer_pos()) {
                    let t = self.t_of(ruler.left(), w, pos.x).clamp(0.0, self.tl.duration);
                    self.work = Some(if k == 0 { (t.min(zb - 0.1), zb) } else { (za, t.max(za + 0.1)) });
                }
            }
        }
    }

    /// The keys of an unfolded group as one summary line (its numbers have their own rows below).
    pub(super) fn group_summary(&self, p: &egui::Painter, trow: Rect, paths: &[String], st: &CardStyle) {
        let mut times: Vec<f64> = paths.iter().filter_map(|q| self.tl.track(q)).flat_map(|t| t.keys.iter().map(|k| k.t)).collect();
        times.sort_by(f64::total_cmp);
        times.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        let (Some(first), Some(last)) = (times.first(), times.last()) else { return };
        let w = trow.width();
        let clip = p.with_clip_rect(trow);
        let (x0, x1) = (self.x_of(trow.left(), w, *first), self.x_of(trow.left(), w, *last));
        clip.line_segment([pos2(x0, trow.center().y), pos2(x1, trow.center().y)], Stroke::new(2.0, st.grip.gamma_multiply(0.4)));
        for t in times {
            clip.circle_filled(pos2(self.x_of(trow.left(), w, t), trow.center().y), 2.5, st.grip.gamma_multiply(0.8));
        }
    }

    /// The keys of an object as one summary line: a bar from its first to its last key, a dot at each.
    pub(super) fn layer_track(&mut self, _ui: &mut egui::Ui, p: &egui::Painter, trow: Rect, paths: &[String], muted: bool, st: &CardStyle) {
        let mut times: Vec<f64> = paths.iter().filter_map(|q| self.tl.track(q)).flat_map(|t| t.keys.iter().map(|k| k.t)).collect();
        times.sort_by(f64::total_cmp);
        times.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        let (Some(first), Some(last)) = (times.first(), times.last()) else { return };
        let col = if muted { st.grip.gamma_multiply(0.5) } else { st.grip };
        let w = trow.width();
        let (x0, x1) = (self.x_of(trow.left(), w, *first), self.x_of(trow.left(), w, *last));
        p.with_clip_rect(trow).line_segment([pos2(x0, trow.center().y), pos2(x1, trow.center().y)], Stroke::new(3.0, col.gamma_multiply(0.7)));
        let clip = p.with_clip_rect(trow);
        for t in times {
            clip.circle_filled(pos2(self.x_of(trow.left(), w, t), trow.center().y), 3.5, col);
        }
    }

    /// How much the keys of `path` count at `t`: 1 for anything but the aim of a camera. The aim point (`target/*`) counts as its weight,
    /// the heading (`heading/*`) as what is left of it (never less than a quarter, so that it can still be seen and grabbed).
    fn aim_share(&self, path: &str, t: f64) -> f32 {
        let Some((object, rest)) = path.strip_prefix("cameras/").and_then(|r| r.split_once('/')).map(|(id, rest)| (format!("cameras/{id}"), rest)) else { return 1.0 };
        let by_point = if rest.starts_with("target/") {
            true
        } else if rest.starts_with("heading/") {
            false
        } else {
            return 1.0;
        };
        let weight = self.tl.track(&format!("{object}/aim/weight")).and_then(|tr| tr.value_at(t)).or_else(|| self.aim_weights.get(&object).copied()).unwrap_or(1.0).clamp(0.0, 1.0) as f32;
        (0.25 + 0.75 * if by_point { weight } else { 1.0 - weight }).clamp(0.25, 1.0)
    }

    /// The keys of one parameter: select (click, Shift, or a rectangle dragged from an empty place),
    /// move (drag), re-ease and delete (menu), add (double click).
    pub(super) fn param_track(&mut self, ui: &mut egui::Ui, p: &egui::Painter, trow: Rect, row: &Row, selected: bool, st: &CardStyle) {
        let Row::Param { paths, .. } = row else { return };
        let w = trow.width();
        let clip = p.with_clip_rect(trow);
        // switched off (by its own eye or its layer's): the keys and the bar are grey
        let off = paths.iter().all(|q| self.tl.is_muted(q));
        // every key of every number of the row, one dot per time
        let mut keys: Vec<(f64, Easing)> = Vec::new();
        for path in paths {
            if let Some(tr) = self.tl.track(path) {
                for k in &tr.keys {
                    if !keys.iter().any(|(t, _)| (t - k.t).abs() < 1e-6) {
                        keys.push((k.t, k.easing));
                    }
                }
            }
        }
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        let cy = trow.center().y;
        self.row_paths.insert(paths[0].clone(), paths.clone());
        for (t, _) in &keys {
            self.key_hits.push((paths[0].clone(), *t, pos2(self.x_of(trow.left(), w, *t), cy)));
        }
        if let (Some(f), Some(l)) = (keys.first(), keys.last()) {
            clip.line_segment([pos2(self.x_of(trow.left(), w, f.0), cy), pos2(self.x_of(trow.left(), w, l.0), cy)], Stroke::new(3.0, if off { st.grip.gamma_multiply(0.3) } else if selected { ORANGE.gamma_multiply(0.7) } else { st.grip.gamma_multiply(0.6) }));
        }
        let resp = ui.interact(trow, egui::Id::NULL.with(("track", &paths[0])), egui::Sense::click_and_drag());
        let near = |pos: egui::Pos2, me: &Self| keys.iter().map(|(t, _)| *t).find(|t| (me.x_of(trow.left(), w, *t) - pos.x).abs() <= GRAB);
        let is_selected = |me: &Self, t: f64| me.selected_keys.iter().any(|(pp, tt)| pp == &paths[0] && (tt - t).abs() < 1e-6);
        for (t, easing) in &keys {
            let sel = is_selected(self, *t);
            let at_head = (*t - self.time).abs() < 1e-6;
            let fill = if off { st.grip.gamma_multiply(0.7) } else if sel || at_head || selected { ORANGE } else { crate::tokens::text::SOFT };
            // a camera's point and heading count as much as its weight says at that time: the one that counts less is paler
            let fill = fill.gamma_multiply(self.aim_share(&paths[0], *t));
            draw_key(&clip, pos2(self.x_of(trow.left(), w, *t), cy), shape_of(*easing), fill, if sel { Some(Color32::WHITE) } else { None });
        }
        // press: select the key under the pointer (shift adds), else scrub or start a rectangle
        if resp.drag_started() || resp.clicked() {
            // a drag is reported once the pointer has moved a few pixels: where it was pressed is what it grabbed
            let pressed = if resp.drag_started() { ui.input(|i| i.pointer.press_origin()) } else { None };
            if let Some(pos) = pressed.or_else(|| resp.interact_pointer_pos()) {
                self.selected_track = Some(paths[0].clone());
                match near(pos, self) {
                    // Option / Alt + click: the key's interpolation goes round, ◆ linear → ● eased → ■ held → ◆
                    Some(t) if resp.clicked() && ui.input(|i| i.modifiers.alt) => {
                        let current = keys.iter().find(|(kt, _)| (kt - t).abs() < 1e-6).map_or(Easing::Smooth, |(_, e)| *e);
                        let next = match shape_of(current) {
                            Shape::Diamond => Easing::Smooth,
                            Shape::Circle => Easing::Step,
                            Shape::Square => Easing::Linear,
                        };
                        self.selected_keys = vec![(paths[0].clone(), t)];
                        self.set_selected_easing(next);
                    }
                    Some(t) => {
                        let shift = ui.input(|i| i.modifiers.shift);
                        let key = (paths[0].clone(), t);
                        if shift {
                            if let Some(k) = self.selected_keys.iter().position(|s| s.0 == key.0 && (s.1 - t).abs() < 1e-6) {
                                self.selected_keys.remove(k);
                            } else {
                                self.selected_keys.push(key);
                            }
                        } else if !is_selected(self, t) {
                            self.selected_keys = vec![key];
                        }
                        if resp.drag_started() {
                            self.drag_key = Some((paths[0].clone(), t));
                        }
                    }
                    None if resp.clicked() => {
                        self.selected_keys.clear();
                        self.time = self.t_of(trow.left(), w, pos.x).clamp(0.0, self.tl.duration);
                        self.dirty = true;
                    }
                    // a drag from an empty place draws a rectangle that selects the keys it covers
                    None if resp.drag_started() => self.marquee = Some((pos, pos)),
                    None => {}
                }
            }
        }
        // drag: a rectangle, or every selected key moving by the same time
        if resp.dragged() && self.marquee.is_some() {
            if let (Some(pos), Some((a, _))) = (resp.interact_pointer_pos(), self.marquee) {
                self.marquee = Some((a, pos));
            }
        } else if resp.dragged() {
            if let (Some((_, from)), Some(pos)) = (self.drag_key.clone(), resp.interact_pointer_pos()) {
                let to = self.t_of(trow.left(), w, pos.x).clamp(0.0, self.tl.duration);
                let delta = to - from;
                if delta.abs() > 1e-9 {
                    self.move_selected(delta);
                    self.drag_key = Some((paths[0].clone(), from + delta));
                }
            }
        }
        if resp.drag_stopped() {
            if self.marquee.is_some() {
                self.marquee_done = true;
            }
            self.drag_key = None;
            self.dirty = true;
        }
        if resp.double_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let at = self.t_of(trow.left(), w, pos.x).clamp(0.0, self.tl.duration);
                for path in paths {
                    if let Some(v) = self.tl.track(path).and_then(|tr| tr.value_at(at)) {
                        let easing = easing_for(path, self.easing);
                        self.tl.set_key(path, at, v, easing);
                    }
                }
                self.time = at;
                self.dirty = true;
            }
        }
        // the menu of a key: interpolation, delete. The key is found at the click, once: the menu stays
        // open over the following frames, when the pointer is no longer where it was pressed.
        if resp.secondary_clicked() {
            self.menu_key = resp.interact_pointer_pos().and_then(|pos| near(pos, self)).map(|t| (paths[0].clone(), t));
            if let Some((lead, hit)) = self.menu_key.clone() {
                if !is_selected(self, hit) {
                    self.selected_keys = vec![(lead, hit)];
                }
            }
        }
        resp.context_menu(|ui| {
            let Some(_hit) = self.menu_key.as_ref().filter(|(lead, _)| *lead == paths[0]).map(|(_, t)| *t) else {
                ui.weak(t("timeline.no_key_here"));
                return;
            };
            for (label, e) in [("timeline.ease_linear", Easing::Linear), ("timeline.ease_smooth", Easing::Smooth), ("timeline.ease_hold", Easing::Step)] {
                if ui.button(format!("{}  {}", match shape_of(e) { Shape::Diamond => "◆", Shape::Circle => "●", Shape::Square => "■" }, crate::i18n::t(label))).clicked() {
                    self.set_selected_easing(e);
                    ui.close();
                }
            }
            if ui.button(format!("∿  {}", crate::i18n::t("bezier.menu"))).clicked() {
                let current = keys.iter().find(|(kt, _)| (kt - _hit).abs() < 1e-6).map_or(Easing::Smooth, |(_, e)| *e);
                self.open_bezier(ui.ctx(), current);
                ui.close();
            }
            ui.separator();
            if ui.button(t("timeline.delete_keys")).clicked() {
                self.delete_selected();
                ui.close();
            }
        });
    }

    /// The cuts between cameras, as squares; a right click removes one, a double click adds one.
    pub(super) fn cut_track(&mut self, ui: &mut egui::Ui, p: &egui::Painter, trow: Rect, shots: &ShotUi, stage: &StageUi, st: &CardStyle) {
        let w = trow.width();
        let clip = p.with_clip_rect(trow);
        let cy = trow.center().y;
        // the transitions, drawn over the blocks: (cut time, bar)
        let bars: Vec<(f64, Rect)> = self
            .tl
            .cuts
            .iter()
            .skip(1)
            .filter_map(|c| {
                let (a, b) = c.transition.as_ref()?.window(c.t);
                Some((c.t, Rect::from_min_max(pos2(self.x_of(trow.left(), w, a), cy - 9.0), pos2(self.x_of(trow.left(), w, b), cy + 9.0))))
            })
            .collect();
        let current = self.tl.cuts.iter().rposition(|c| c.t <= self.time + 1e-6);
        for (i, shot) in self.shots_of_the_montage(shots, stage).iter().enumerate() {
            let x = self.x_of(trow.left(), w, shot.start);
            let r = Rect::from_min_max(pos2(x, cy - 11.0), pos2(self.x_of(trow.left(), w, shot.end) - 1.0, cy + 11.0));
            let chosen = self.selected_cut.is_some_and(|s| (s - shot.start).abs() < 1e-6);
            let inset = bars.iter().find(|(t, _)| *t == shot.start).map_or(2.0, |(_, bar)| (bar.right() - x).max(2.0));
            super::super::player::draw_shot(&clip, r, shot, current == Some(i), chosen, inset, st);
            // the cut itself: the edge that is dragged
            clip.line_segment([pos2(x, cy - 11.0), pos2(x, cy + 11.0)], Stroke::new(if chosen { 3.0 } else { 2.0 }, if chosen { ORANGE } else { st.title.gamma_multiply(0.7) }));
        }
        for (at, r) in &bars {
            let on = self.transition_open.is_some_and(|s| (s - at).abs() < 1e-6);
            clip.rect_filled(*r, 4.0, if on { ORANGE.gamma_multiply(0.75) } else { st.grip.gamma_multiply(0.7) });
            clip.line_segment([r.left_bottom(), r.right_top()], Stroke::new(1.0, Color32::from_white_alpha(90)));
        }
        let resp = ui.interact(trow, egui::Id::NULL.with("cuts_track"), egui::Sense::click_and_drag());
        let near = |pos: egui::Pos2, me: &Self| me.tl.cuts.iter().map(|c| c.t).find(|t| (me.x_of(trow.left(), w, *t) - pos.x).abs() <= GRAB + 2.0);
        let snap = |me: &Self, t: f64| {
            let t = t.clamp(0.0, me.tl.duration.max(0.1));
            if me.tl.fps > 0.0 { (t * me.tl.fps).round() / me.tl.fps } else { t }
        };
        // press: grab the cut under the pointer (a drag then moves it), else the playhead follows
        if resp.drag_started() {
            if let Some(pos) = ui.input(|i| i.pointer.press_origin()) {
                self.drag_cut = near(pos, self);
                self.selected_cut = self.drag_cut;
            }
        }
        if resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let to = snap(self, self.t_of(trow.left(), w, pos.x));
                match self.drag_cut {
                    Some(from) if (to - from).abs() > 1e-9 => {
                        self.tl.move_cut(from, to);
                        self.drag_cut = Some(to);
                        self.selected_cut = Some(to);
                        self.time = to;
                        self.dirty = true;
                    }
                    Some(_) => {}
                    None => {
                        self.time = to;
                        self.dirty = true;
                    }
                }
            }
        }
        if resp.drag_stopped() {
            self.drag_cut = None;
        }
        if let Some(pos) = resp.interact_pointer_pos() {
            if resp.secondary_clicked() {
                // the menu of the pointer's place: change a cut's camera or remove it, or cut to a camera here
                self.cut_menu = Some((snap(self, self.t_of(trow.left(), w, pos.x)), near(pos, self)));
            } else if resp.double_clicked() {
                if let Some(cam) = cut_target(shots) {
                    let at = snap(self, self.t_of(trow.left(), w, pos.x));
                    self.tl.set_cut(at, &cam);
                    self.selected_cut = Some(at);
                    self.dirty = true;
                }
            } else if resp.clicked() {
                match near(pos, self) {
                    Some(t) => {
                        self.selected_cut = Some(t);
                        self.time = t;
                    }
                    None => match bars.iter().find(|(_, r)| r.contains(pos)) {
                        // a click on a transition opens its card
                        Some((t, _)) => {
                            self.selected_cut = Some(*t);
                            self.transition_open = Some(*t);
                        }
                        None => {
                            self.selected_cut = None;
                            self.time = self.t_of(trow.left(), w, pos.x).clamp(0.0, self.tl.duration);
                        }
                    },
                }
                self.dirty = true;
            }
        }
        // what can be cut to: the cameras, then the compositions
        let sources: Vec<(String, String)> = shots.cameras.iter().map(|c| c.id.clone()).chain(stage.state.compositions.iter().map(|c| c.id.clone())).map(|id| (id.clone(), super::super::transition::source_name(&id, shots, stage))).collect();
        resp.context_menu(|ui| {
            let Some((at, on)) = self.cut_menu else {
                ui.close();
                return;
            };
            if sources.is_empty() {
                ui.label(t("timeline.cut_no_camera"));
            }
            match on {
                Some(cut_t) => {
                    let index = self.tl.cuts.iter().position(|c| (c.t - cut_t).abs() < 1e-6);
                    let current = index.map(|i| self.tl.cuts[i].camera.clone());
                    ui.label(egui::RichText::new(crate::i18n::ta("timeline.cut_at", &[&trim(cut_t)])).weak());
                    for (id, name) in &sources {
                        if ui.radio(current.as_deref() == Some(id.as_str()), name).clicked() {
                            self.tl.set_cut_camera(cut_t, id);
                            self.dirty = true;
                            ui.close();
                        }
                    }
                    ui.separator();
                    if index.is_some_and(|i| i > 0) && ui.button(t("transition.menu")).clicked() {
                        self.transition_open = Some(cut_t);
                        ui.close();
                    }
                    if ui.button(t("timeline.cut_remove")).clicked() {
                        self.tl.remove_cut(cut_t);
                        self.selected_cut = None;
                        self.dirty = true;
                        ui.close();
                    }
                }
                None => {
                    ui.label(egui::RichText::new(crate::i18n::ta("timeline.cut_here", &[&trim(at)])).weak());
                    for (id, name) in &sources {
                        if ui.button(name).clicked() {
                            self.tl.set_cut(at, id);
                            self.selected_cut = Some(at);
                            self.dirty = true;
                            ui.close();
                        }
                    }
                }
            }
        });
    }
}

pub(super) fn layer_title(object: &str, shots: &ShotUi, state: &tessera_stage::StageState) -> String {
    // a wall or a solid the user named shows that name (its id, the key of its tracks, never changes)
    if let Some(id) = object.strip_prefix("walls/") {
        if let Some((i, w)) = state.walls.iter().enumerate().find(|(_, w)| w.id == id) {
            // the same default as the panel's: "Wall 2"
            return if w.name.is_empty() { format!("{} {}", t("stage.wall"), i + 1) } else { w.name.clone() };
        }
    }
    if let Some(id) = object.strip_prefix("solids/") {
        if let Some(s) = state.solids.iter().find(|s| s.id == id) {
            return if s.name.is_empty() { s.id.clone() } else { s.name.clone() };
        }
    }
    if let Some(id) = object.strip_prefix("cameras/") {
        if let Some(c) = shots.cameras.iter().find(|c| c.id == id) {
            return c.name.clone();
        }
    }
    if let Some((comp, layer)) = object.strip_prefix("compositions/").and_then(|r| r.split_once('/')) {
        if let Some(c) = state.compositions.iter().find(|c| c.id == comp) {
            if let Some(l) = c.cells.iter().find(|l| l.id == layer) {
                return format!("{} · {}", c.name, l.name);
            }
        }
    }
    if let Some(id) = object.strip_prefix("scatter/") {
        let key = format!("stage.scatter.{id}");
        let name = t(&key);
        return if name == key { id.to_string() } else { name };
    }
    if let Some(id) = object.strip_prefix("waterfalls/") {
        return format!("{} {id}", t("timeline.l.waterfall"));
    }
    match object {
        "model" => t("timeline.l.model"),
        "view" => t("timeline.l.view"),
        "stage" => t("timeline.l.stage"),
        "sky" => t("timeline.l.sky"),
        "ground" => t("timeline.l.ground"),
        "platform" => t("timeline.l.platform"),
        "params" => t("timeline.l.params"),
        other => other.to_string(),
    }
}

/// `text` on one line, cut with an ellipsis so that it is at most `max_width` wide.
fn ellipsized(p: &egui::Painter, text: &str, font: egui::FontId, color: Color32, max_width: f32) -> std::sync::Arc<egui::Galley> {
    let whole = p.layout_no_wrap(text.to_string(), font.clone(), color);
    if whole.size().x <= max_width {
        return whole;
    }
    let mut chars: Vec<char> = text.chars().collect();
    while chars.len() > 1 {
        chars.pop();
        let cut: String = chars.iter().collect::<String>().trim_end().to_string() + "\u{2026}";
        let galley = p.layout_no_wrap(cut, font.clone(), color);
        if galley.size().x <= max_width {
            return galley;
        }
    }
    p.layout_no_wrap("\u{2026}".to_string(), font, color)
}
