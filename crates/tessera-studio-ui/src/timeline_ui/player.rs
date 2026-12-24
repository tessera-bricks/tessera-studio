//! The playback bar that stays when the Animation panel is folded or closed, and the blocks of the cuts it shares with the
//! Coupes row of the panel: one block per shot, with the icon of what it looks through.

use super::panel::{icon_button, pill, time_code, Glyph, ORANGE};
use super::TimelineUi;
use crate::i18n::t;
use crate::rail::{draw_icon, Icon};
use crate::shots::ShotUi;
use crate::stage_panel::StageUi;
use crate::dock::CardStyle;
use egui::{pos2, vec2, Color32, Rect, Stroke};

const BAR_H: f32 = 44.0;
const CAMERA: Color32 = Color32::from_rgb(0x6C, 0x86, 0xC4);

/// One shot of the montage: from its cut to the next one.
pub(super) struct Shot {
    pub start: f64,
    pub end: f64,
    pub name: String,
    pub composition: bool,
}

impl TimelineUi {
    /// Is there anything to play: cuts, keys, formulas or a generated motion?
    pub fn has_animation(&self) -> bool {
        !self.tl.cuts.is_empty() || !self.tl.tracks.is_empty() || !self.tl.formulas.is_empty() || !self.tl.motion.is_empty()
    }

    /// Neither the panel nor the bar is on screen.
    pub fn not_shown(&mut self) {
        self.panel_rect = None;
    }

    pub(super) fn shots_of_the_montage(&self, shots: &ShotUi, stage: &StageUi) -> Vec<Shot> {
        let cuts = &self.tl.cuts;
        cuts.iter()
            .enumerate()
            .map(|(i, c)| Shot {
                start: c.t,
                end: cuts.get(i + 1).map_or(self.tl.duration.max(c.t), |n| n.t),
                // the icon says it is a composition: its own name, without the prefix
                name: stage.state.compositions.iter().find(|k| k.id == c.camera).map_or_else(|| super::transition::source_name(&c.camera, shots, stage), |k| k.name.clone()),
                composition: stage.state.compositions.iter().any(|k| k.id == c.camera),
            })
            .collect()
    }

    /// The bar along the bottom while the panel is not there. Returns true when the panel is asked back.
    /// Nothing in it changes the montage: it plays and it moves the playhead.
    pub fn player_bar(&mut self, ui: &mut egui::Ui, stage: &StageUi, shots: &ShotUi) -> bool {
        self.transport_keys(ui.ctx());
        let st = CardStyle::of(ui.visuals());
        let mut open = false;
        let frame = egui::Frame::NONE.fill(st.card).inner_margin(egui::Margin::symmetric(10, 9));
        let shown = egui::Panel::bottom("timeline_player").frame(frame).exact_size(BAR_H).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (a, b) = self.work_zone();
                if icon_button(ui, &st, Glyph::Start, false, "timeline.rewind").clicked() {
                    self.time = a;
                    self.dirty = true;
                }
                if icon_button(ui, &st, if self.playing { Glyph::Pause } else { Glyph::Play }, true, if self.playing { "timeline.pause" } else { "timeline.play" }).clicked() {
                    self.playing = !self.playing;
                    self.last = None;
                    if self.playing && self.time >= b {
                        self.time = a;
                    }
                    self.dirty = true;
                }
                if icon_button(ui, &st, Glyph::End, false, "timeline.to_end").clicked() {
                    self.time = b;
                    self.dirty = true;
                }
                pill(ui, &st, &time_code(self.time, self.tl.fps), true);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // the chevron that brings the panel back
                    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::click());
                    ui.painter().rect_filled(r, 6.0, if resp.hovered() { st.border } else { st.header });
                    let c = r.center();
                    ui.painter().add(egui::Shape::line(vec![c + vec2(-6.0, 3.0), c + vec2(0.0, -3.0), c + vec2(6.0, 3.0)], Stroke::new(1.8, st.title)));
                    if resp.on_hover_text(t("timeline.player_open")).clicked() {
                        open = true;
                    }
                    let on = self.looping;
                    if ui.add(egui::Button::new(egui::RichText::new(t("timeline.loop_short")).size(12.0).strong().color(if on { st.title } else { st.icon })).stroke(Stroke::new(1.0, if on { ORANGE } else { st.border })).fill(if on { ORANGE.gamma_multiply(0.14) } else { st.header })).on_hover_text(t("timeline.loop")).clicked() {
                        self.looping = !self.looping;
                    }
                    ui.label(egui::RichText::new(format!("{:.2} / {:.2} s", self.time, self.tl.duration)).monospace().size(12.0).color(st.icon));
                    let width = ui.available_width().max(40.0);
                    let (rect, resp) = ui.allocate_exact_size(vec2(width, 26.0), egui::Sense::click_and_drag());
                    self.player_strip(ui, rect, resp, stage, shots, &st);
                });
            });
        });
        self.panel_rect = Some(shown.response.rect);
        if open {
            self.panel_open = true;
        }
        open
    }

    /// The whole duration across `rect`: the shots (or a plain rule when there is no cut), the work zone, the playhead.
    fn player_strip(&mut self, ui: &mut egui::Ui, rect: Rect, resp: egui::Response, stage: &StageUi, shots: &ShotUi, st: &CardStyle) {
        let duration = self.tl.duration.max(0.1);
        let x_of = |time: f64| rect.left() + rect.width() * (time / duration).clamp(0.0, 1.0) as f32;
        let t_of = |x: f32| f64::from((x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0) * duration;
        let list = self.shots_of_the_montage(shots, stage);
        let p = ui.painter().with_clip_rect(rect.expand(8.0));
        if list.is_empty() {
            let rule = Rect::from_center_size(rect.center(), vec2(rect.width(), 6.0));
            p.rect_filled(rule, 3.0, st.header);
            p.rect_filled(Rect::from_min_max(rule.left_top(), pos2(x_of(self.time), rule.bottom())), 3.0, ORANGE.gamma_multiply(0.55));
        } else {
            p.rect_filled(rect, 4.0, st.header);
            let current = list.iter().rposition(|s| s.start <= self.time + 1e-6);
            for (i, shot) in list.iter().enumerate() {
                let r = Rect::from_min_max(pos2(x_of(shot.start) + 1.0, rect.top()), pos2(x_of(shot.end) - 1.0, rect.bottom()));
                let join = self.tl.cuts.get(i).and_then(|c| c.transition.as_ref()).filter(|_| i > 0);
                draw_shot(&p, r, shot, current == Some(i), false, if join.is_some() { 8.0 } else { 0.0 }, st);
            }
            for c in self.tl.cuts.iter().skip(1).filter(|c| c.transition.is_some()) {
                let mark = Rect::from_center_size(pos2(x_of(c.t), rect.center().y), vec2(12.0, rect.height() - 6.0));
                p.rect_filled(mark, 3.0, st.border);
                p.line_segment([mark.left_bottom() + vec2(2.0, -2.0), mark.right_top() + vec2(-2.0, 2.0)], Stroke::new(1.2, st.title));
            }
        }
        // outside the work zone: dimmed
        let (a, b) = self.work_zone();
        for (from, to) in [(0.0, a), (b, duration)] {
            if to - from > 1e-6 {
                p.rect_filled(Rect::from_min_max(pos2(x_of(from), rect.top()), pos2(x_of(to), rect.bottom())), 0.0, Color32::from_black_alpha(90));
            }
        }
        let x = x_of(self.time);
        let red = Color32::from_rgb(0xFF, 0x5A, 0x52);
        p.line_segment([pos2(x, rect.top() - 5.0), pos2(x, rect.bottom() + 5.0)], Stroke::new(2.0, red));
        p.add(egui::Shape::convex_polygon(vec![pos2(x - 5.0, rect.top() - 6.0), pos2(x + 5.0, rect.top() - 6.0), pos2(x, rect.top())], red, Stroke::NONE));

        let hovered = |x: f32| list.iter().find(|s| s.start <= t_of(x) + 1e-6 && t_of(x) < s.end);
        if resp.double_clicked() {
            if let Some(s) = resp.interact_pointer_pos().and_then(|pos| hovered(pos.x)) {
                self.time = s.start;
                self.last = None;
                self.dirty = true;
            }
        } else if resp.clicked() || resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                self.time = t_of(pos.x);
                self.last = None;
                self.dirty = true;
            }
        }
        if let Some(s) = resp.hover_pos().and_then(|pos| hovered(pos.x)) {
            let text = format!("{} · {:.1} – {:.1} s", s.name, s.start, s.end);
            resp.on_hover_text_at_pointer(text);
        }
    }
}

/// The block of one shot: its fill says camera or composition, `live` lights the one playing, `chosen` outlines it, and its
/// content (icon, then the name when there is room) starts `inset` points in, clear of a transition.
pub(super) fn draw_shot(p: &egui::Painter, r: Rect, shot: &Shot, live: bool, chosen: bool, inset: f32, st: &CardStyle) {
    if r.width() <= 0.0 {
        return;
    }
    let base = if shot.composition { crate::theme::ACCENT } else { CAMERA };
    p.rect_filled(r, 4.0, base.gamma_multiply(if live { 0.55 } else { 0.24 }));
    if chosen || live {
        p.rect_stroke(r, 4.0, Stroke::new(1.0, if chosen { ORANGE } else { base }), egui::StrokeKind::Inside);
    }
    let inner = p.with_clip_rect(r.shrink2(vec2(2.0, 0.0)).intersect(p.clip_rect()));
    let ink = if live || chosen { st.title } else { st.icon };
    let left = r.left() + inset + 5.0;
    draw_icon(&inner, Rect::from_min_size(pos2(left, r.center().y - 6.5), vec2(13.0, 13.0)), if shot.composition { Icon::Compose } else { Icon::Camera }, ink);
    if r.right() - left > 56.0 {
        inner.text(pos2(left + 17.0, r.center().y), egui::Align2::LEFT_CENTER, &shot.name, egui::FontId::proportional(11.0), ink);
    }
}
