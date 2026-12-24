//! The transition of a cut: the card that sets how the picture of the cut before gives way to it.

use super::TimelineUi;
use crate::i18n::{t, ta};
use crate::shots::ShotUi;
use crate::stage_panel::StageUi;
use crate::widgets::{self, TEXT2};
use tessera_timeline::{Transition, TransitionKind, TransitionPlace};

/// The key of a transition kind's name; `None` is the straight cut.
pub(super) fn kind_key(kind: Option<TransitionKind>) -> &'static str {
    match kind {
        None => "transition.cut",
        Some(TransitionKind::Fade) => "transition.fade",
        Some(TransitionKind::Wipe) => "transition.wipe",
        Some(TransitionKind::Iris) => "transition.iris",
        Some(TransitionKind::Push) => "transition.push",
        Some(TransitionKind::Bands) => "transition.bands",
        Some(TransitionKind::Clock) => "transition.clock",
        Some(TransitionKind::Image) => "transition.image",
    }
}

/// The name of what a cut looks through: a camera or a composition.
pub(super) fn source_name(id: &str, shots: &ShotUi, stage: &StageUi) -> String {
    shots
        .cameras
        .iter()
        .find(|c| c.id == id)
        .map(|c| c.name.clone())
        .or_else(|| {
            stage.state.compositions.iter().find(|c| c.id == id).map(|c| {
                // "Composition · Duel", but not "Composition · Composition 1"
                if c.name.starts_with(&t("tab.composition")) { c.name.clone() } else { ta("compose.in_list", &[&c.name]) }
            })
        })
        .unwrap_or_else(|| id.to_string())
}

impl TimelineUi {
    pub(super) fn transition_window(&mut self, ctx: &egui::Context, stage: &mut StageUi, shots: &mut ShotUi) {
        let Some(at) = self.transition_open else { return };
        // the first cut has nothing to come from
        let Some(i) = self.tl.cuts.iter().position(|c| (c.t - at).abs() < 1e-6).filter(|i| *i > 0) else {
            self.transition_open = None;
            return;
        };
        let names = format!("{}  >  {}", source_name(&self.tl.cuts[i - 1].camera, shots, stage), source_name(&self.tl.cuts[i].camera, shots, stage));
        let before = self.tl.cuts[i].transition.clone();
        let mut value = before.clone();
        let (mut open, mut see, mut all, mut close_now) = (true, false, false, false);
        let title = ta("transition.title", &[&format!("{at:.2}")]);
        crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "transition", title: &title, width: 400.0 }, &mut open, |ui| {
            use crate::window_frame as frame;
            // the two shots the transition joins
            frame::banner_text(ui, frame::Tone::Info, &names, None);
            frame::body(ui, |ui| {
                widgets::caption(ui, &t("transition.type"));
                ui.horizontal_wrapped(|ui| {
                    for kind in std::iter::once(None).chain(TransitionKind::ALL.into_iter().map(Some)) {
                        if ui.selectable_label(value.as_ref().map(|v| v.kind) == kind, t(kind_key(kind))).clicked() {
                            match (kind, &mut value) {
                                (None, v) => *v = None,
                                (Some(k), Some(v)) => v.kind = k,
                                (Some(k), v) => *v = Some(Transition { kind: k, ..Transition::default() }),
                            }
                        }
                    }
                });
                let Some(tr) = value.as_mut() else { return };
                widgets::labeled_slider(ui, &t("transition.duration"), egui::Slider::new(&mut tr.duration, 0.1..=5.0).suffix(" s").max_decimals(2));
                if matches!(tr.kind, TransitionKind::Wipe | TransitionKind::Push | TransitionKind::Bands) {
                    widgets::labeled_slider(ui, &t("transition.angle"), egui::Slider::new(&mut tr.angle, 0.0..=360.0).suffix("°").max_decimals(0));
                }
                if tr.kind == TransitionKind::Image {
                    crate::compose_ui::mask_controls(ui, "transition_mask", &mut tr.mask, &mut tr.mask_image);
                    widgets::switch_row(ui, &t("compose.invert"), &mut tr.invert);
                }
                if tr.kind != TransitionKind::Fade {
                    if tr.kind != TransitionKind::Push {
                        widgets::labeled_slider(ui, &t("transition.softness"), egui::Slider::new(&mut tr.softness, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)).custom_parser(|s| s.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0)));
                    }
                    widgets::labeled_slider(ui, &t("transition.edge"), egui::Slider::new(&mut tr.edge, 0.0..=40.0).suffix(" px").max_decimals(0));
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(t("transition.edge_color")).color(TEXT2));
                        let c = tr.edge_color;
                        let mut rgb = [(c >> 16) as u8, (c >> 8) as u8, c as u8];
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            tr.edge_color = u32::from(rgb[0]) << 16 | u32::from(rgb[1]) << 8 | u32::from(rgb[2]);
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(t("transition.easing")).color(TEXT2));
                    super::easing_picker(ui, "transition_easing", &mut tr.easing);
                });
                let places = [t("transition.before"), t("transition.center"), t("transition.after")];
                const PLACES: [TransitionPlace; 3] = [TransitionPlace::Before, TransitionPlace::Center, TransitionPlace::After];
                if let Some(k) = widgets::segmented(ui, &[(&places[0], true), (&places[1], true), (&places[2], true)], PLACES.iter().position(|p| *p == tr.place).unwrap_or(1)) {
                    tr.place = PLACES[k];
                }
            });
            let (close, apply_all) = (t("win.close"), t("transition.all"));
            match frame::actions_plain(ui, &[&close, &apply_all], &t("transition.see"), value.is_some()) {
                crate::widgets::Footer::Main => see = true,
                crate::widgets::Footer::Cancel => close_now = true,
                crate::widgets::Footer::Other(_) => all = true,
                _ => {}
            }
        });
        if close_now {
            open = false;
        }
        if value != before {
            self.tl.set_transition(at, value.clone());
            self.dirty = true;
        }
        if all {
            let times: Vec<f64> = self.tl.cuts.iter().skip(1).map(|c| c.t).collect();
            for t in times {
                self.tl.set_transition(t, value.clone());
            }
            self.dirty = true;
        }
        if see {
            if let Some(tr) = &value {
                // from a little before it, with the cuts driving the view
                self.time = (tr.window(at).0 - 0.5).max(0.0);
                self.follow_cuts = true;
                self.playing = true;
                self.dirty = true;
            }
        }
        if !open {
            self.transition_open = None;
        }
    }
}
