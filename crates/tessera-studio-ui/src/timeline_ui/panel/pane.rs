//! The side pane of the timeline: what is selected, the settings of the sequence, the tools.

use super::*;
use crate::i18n::ta;
use crate::stage_panel::group;
use super::super::{easing_picker, Cleanup};

/// The width of the pane, and the narrowest timeline that still shows it beside the tracks.
pub(super) const PANE_W: f32 = 280.0;
pub(super) const PANE_FROM: f32 = LEFT_W + PANE_W + 380.0;

impl TimelineUi {
    pub(super) fn side_pane(&mut self, ui: &mut egui::Ui, stage: &mut StageUi, shots: &mut ShotUi) {
        let tabs = [t("timeline.pane_selection"), t("timeline.pane_sequence"), t("timeline.pane_tools")];
        let choices: Vec<(&str, bool)> = tabs.iter().map(|s| (s.as_str(), true)).collect();
        if let Some(i) = crate::widgets::segmented(ui, &choices, self.pane_tab) {
            self.pane_tab = i;
        }
        ui.add_space(4.0);
        match self.pane_tab {
            0 => self.pane_selection(ui, stage, shots),
            1 => self.pane_sequence(ui),
            _ => self.pane_tools(ui, stage, shots),
        }
        let status = super::super::msg_text(&self.status);
        if !status.is_empty() {
            ui.weak(status);
        }
        if let Some(j) = &self.job {
            ui.add(egui::ProgressBar::new(j.next as f32 / j.total.max(1) as f32).text(ta("timeline.rendering", &[&j.next.to_string(), &j.total.to_string()])));
        }
    }

    /// The key selected (else the one at the playhead on the selected track), its track, its link and its formula.
    fn pane_selection(&mut self, ui: &mut egui::Ui, stage: &mut StageUi, shots: &mut ShotUi) {
        let time = self.time;
        let (path, at) = match self.selected_keys.last() {
            Some((path, at)) => (path.clone(), Some(*at)),
            None => match self.selected_track.clone() {
                Some(path) if self.tl.track(&path).is_some() => {
                    let at = self.tl.track(&path).and_then(|tr| tr.keys.iter().find(|k| (k.t - time).abs() < 1e-6)).map(|k| k.t);
                    (path, at)
                }
                _ => {
                    for step in 1..=4 {
                        ui.label(ta("timeline.howto_step", &[&step.to_string(), &t(&format!("timeline.howto_{step}"))]));
                    }
                    return;
                }
            },
        };
        let paths = self.row_paths.get(&path).cloned().unwrap_or_else(|| vec![path.clone()]);
        let title = match at {
            Some(at) => ta("timeline.key_at", &[&format!("{at:.2}"), &path]),
            None => path.clone(),
        };
        let (mut remove_key, mut remove_track) = (false, false);
        group(ui, "tl_sel_key", &title, true, None, |ui| {
            if let Some(at) = at {
                let key = self.tl.track(&path).and_then(|tr| tr.keys.iter().find(|k| (k.t - at).abs() < 1e-6)).map(|k| (k.value, k.easing));
                if let Some((mut value, mut easing)) = key {
                    // a row of several numbers (a folded position...): their values are edited unfolded
                    if paths.len() == 1 {
                        ui.horizontal(|ui| {
                            ui.label(t("timeline.value"));
                            let speed = (value.abs() * 0.01).max(0.01);
                            if ui.add(egui::DragValue::new(&mut value).speed(speed)).changed() {
                                self.tl.set_key(&path, at, value, easing);
                                self.dirty = true;
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.label(t("timeline.easing"));
                        if easing_picker(ui, "tl_key_easing", &mut easing) {
                            if self.selected_keys.is_empty() {
                                self.selected_keys.push((path.clone(), at));
                            }
                            self.set_selected_easing(easing);
                        }
                    });
                }
            }
            ui.horizontal_wrapped(|ui| {
                remove_key = at.is_some() && ui.button(t("timeline.remove_key_short")).clicked();
                remove_track = ui.button(t("timeline.remove_track")).clicked();
            });
        });
        if remove_key {
            if self.selected_keys.is_empty() {
                for p in &paths {
                    self.tl.remove_key(p, at.unwrap_or(time));
                }
                self.dirty = true;
            } else {
                self.delete_selected();
            }
        }
        if remove_track {
            for p in &paths {
                self.tl.remove_track(p);
            }
            self.selected_keys.retain(|(lead, _)| *lead != path);
            self.selected_track = None;
            self.dirty = true;
            return;
        }
        group(ui, "tl_sel_link", &t("timeline.linked"), true, None, |ui| self.pane_link(ui, &path));
        group(ui, "tl_sel_formula", &t("timeline.expression"), false, None, |ui| {
            match self.tl.formula_of(&path) {
                Some(f) => {
                    ui.monospace(f.to_string());
                }
                None => {
                    ui.weak(t("timeline.no_expression"));
                }
            }
            if ui.button(t("timeline.expression_edit")).clicked() {
                let existing = self.tl.formula_of(&path).map(str::to_string).unwrap_or_default();
                self.formula_text.entry(path.clone()).or_insert(existing);
                self.formula_open = Some(path.clone());
                self.formula_dialog = Some(path.clone());
            }
        });
        let _ = (stage, shots);
    }

    /// The property `path` follows, or the choice of one to follow.
    fn pane_link(&mut self, ui: &mut egui::Ui, path: &str) {
        if let Some(l) = self.tl.links.iter().find(|l| l.dest == path).cloned() {
            ui.label(ta("timeline.follows", &[&l.source, &format!("{:.2}", l.scale), &format!("{:+.2}", l.offset)]));
            if ui.button(t("timeline.unlink")).clicked() {
                self.tl.unlink(path);
                self.dirty = true;
            }
            return;
        }
        let others: Vec<String> = self.tl.tracks.iter().map(|tr| tr.path.clone()).filter(|p| p != path).collect();
        if others.is_empty() {
            ui.weak(t("timeline.link_none"));
            return;
        }
        let current = self.link_source.clone().filter(|s| others.contains(s)).unwrap_or_else(|| others[0].clone());
        ui.horizontal(|ui| {
            ui.label(t("timeline.link_to"));
            egui::ComboBox::from_id_salt("tl_link").selected_text(&current).width(ui.available_width() - 8.0).truncate().show_ui(ui, |ui| {
                for o in &others {
                    if ui.selectable_label(*o == current, o).clicked() {
                        self.link_source = Some(o.clone());
                    }
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label("\u{d7}");
            ui.add(egui::DragValue::new(&mut self.link_scale).speed(0.05).max_decimals(2));
            ui.label("+");
            ui.add(egui::DragValue::new(&mut self.link_offset).speed(0.05).max_decimals(2));
            if ui.button(t("timeline.link")).clicked() {
                let (scale, offset) = (self.link_scale, self.link_offset);
                self.status = match self.tl.link(path, &current, scale, offset) {
                    Ok(()) => {
                        self.dirty = true;
                        Msg::default()
                    }
                    Err(e) => Msg::new("timeline.failed", &[&e]),
                };
            }
        });
    }

    fn pane_sequence(&mut self, ui: &mut egui::Ui) {
        group(ui, "tl_sequence", &t("timeline.pane_sequence"), true, None, |ui| {
            ui.horizontal(|ui| {
                ui.label(t("timeline.duration"));
                let mut d = self.tl.duration;
                if ui.add(egui::DragValue::new(&mut d).speed(0.1).range(0.1..=3600.0).suffix(" s")).changed() {
                    self.tl.set_duration(d);
                }
            });
            ui.horizontal(|ui| {
                ui.label(t("timeline.fps"));
                ui.add(egui::DragValue::new(&mut self.tl.fps).speed(0.5).range(1.0..=120.0));
            });
        });
        group(ui, "tl_keys", &t("timeline.keys_playback"), true, None, |ui| {
            ui.horizontal(|ui| {
                ui.label(t("timeline.easing"));
                easing_picker(ui, "tl_easing", &mut self.easing);
            });
            ui.checkbox(&mut self.auto_key, t("timeline.autokey")).on_hover_text(t("timeline.autokey_tip"));
            ui.horizontal(|ui| {
                ui.label(t("timeline.pivot"));
                ui.add(egui::DragValue::new(&mut self.pivot_smooth).range(0.0..=2.0).speed(0.02).suffix(" s")).on_hover_text(t("timeline.pivot_tip"));
            });
            ui.checkbox(&mut self.follow_cuts, t("timeline.follow"));
        });
    }

    fn pane_tools(&mut self, ui: &mut egui::Ui, stage: &mut StageUi, shots: &mut ShotUi) {
        group(ui, "tl_spin_group", &t("timeline.rotation"), true, None, |ui| self.spin_block(ui, stage, shots));
        // what changes nothing, and what nothing plays (each asks before it destroys anything)
        group(ui, "tl_cleanup", &t("timeline.cleanup"), true, None, |ui| {
            if ui.button(t("timeline.clean")).on_hover_text(t("timeline.clean_tip")).clicked() {
                self.cleanup_confirm = Some(Cleanup::Keys);
                ui.close();
            }
            if ui.button(t("timeline.unused")).on_hover_text(t("timeline.unused_tip")).clicked() {
                self.cleanup_confirm = Some(Cleanup::Unused);
                ui.close();
            }
        });
    }

    /// A number of turns, a duration and what to turn: the two keys of a constant-speed rotation from the playhead.
    fn spin_block(&mut self, ui: &mut egui::Ui, stage: &mut StageUi, shots: &mut ShotUi) {
        let targets = self.spin_targets(stage, shots);
        if self.spin_path.as_ref().is_none_or(|p| !targets.contains(p)) {
            self.spin_path = targets.first().cloned();
        }
        ui.horizontal(|ui| {
            ui.label(t("timeline.spin_what"));
            egui::ComboBox::from_id_salt("tl_spin").selected_text(self.spin_path.clone().unwrap_or_default()).width(ui.available_width() - 8.0).truncate().show_ui(ui, |ui| {
                for p in &targets {
                    ui.selectable_value(&mut self.spin_path, Some(p.clone()), p);
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(t("timeline.spin_turns"));
            ui.add(egui::DragValue::new(&mut self.spin_turns).speed(0.05).range(-1000.0..=1000.0).max_decimals(3)).on_hover_text(t("timeline.spin_tip"));
            for (label, v) in [("\u{bd}", 0.5), ("1", 1.0), ("2", 2.0)] {
                if ui.small_button(label).clicked() {
                    self.spin_turns = if self.spin_turns < 0.0 { -v } else { v };
                }
            }
            if ui.small_button("\u{b1}").on_hover_text(t("timeline.spin_reverse")).clicked() {
                self.spin_turns = -self.spin_turns;
            }
        });
        ui.horizontal(|ui| {
            ui.label(t("timeline.spin_over"));
            ui.add(egui::DragValue::new(&mut self.spin_seconds).speed(0.1).range(0.1..=3600.0).suffix(" s"));
        });
        let ok = self.spin_path.is_some() && self.spin_turns != 0.0;
        if ui.add_enabled(ok, egui::Button::new(t("timeline.spin_make"))).clicked() {
            self.make_spin(stage, shots);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tab_lays_out_with_and_without_a_selected_key() {
        let ctx = egui::Context::default();
        let (mut stage, mut shots, mut tl) = (StageUi::default(), ShotUi::default(), TimelineUi::default());
        let view = tessera_render::Camera::fit(glam::Vec3::ZERO, 100.0);
        shots.add_from_view(&view, &tessera_stage::ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 });
        let path = "cameras/cam1/position/0";
        tl.tl.set_key(path, 0.0, 1.0, Easing::Linear);
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(PANE_W, 900.0))), ..Default::default() };
        for selected in [false, true] {
            if selected {
                tl.selected_keys.push((path.to_string(), 0.0));
                tl.selected_track = Some(path.to_string());
            }
            for tab in 0..3 {
                tl.pane_tab = tab;
                ctx.run_ui(input.clone(), |ui| {
                    tl.side_pane(ui, &mut stage, &mut shots);
                    motion_help(ui);
                })
                .drop_without_applying_deltas();
            }
        }
        // drawing changes no key
        assert_eq!(tl.tl.track(path).map(|t| t.keys.len()), Some(1));
    }
}
