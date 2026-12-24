//! The header of the timeline: transport, history, key, export and layers.

use super::*;

impl TimelineUi {
    pub(super) fn header(&mut self, ui: &mut egui::Ui, stage: &mut StageUi, shots: &mut ShotUi, st: &CardStyle) {
        let wide = ui.available_width() >= super::pane::PANE_FROM;
        egui::Frame::NONE.fill(st.card).inner_margin(egui::Margin::symmetric(10, 5)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(egui::RichText::new(t("timeline.header")).size(11.0).strong().color(st.grip));
                let (a, b) = self.work_zone();
                // |◀  ▶/⏸  ▶|
                if icon_button(ui, st, Glyph::Start, false, "timeline.rewind").clicked() {
                    self.time = a;
                    self.dirty = true;
                }
                if icon_button(ui, st, if self.playing { Glyph::Pause } else { Glyph::Play }, true, if self.playing { "timeline.pause" } else { "timeline.play" }).clicked() {
                    self.playing = !self.playing;
                    self.last = None;
                    if self.playing && self.time >= b {
                        self.time = a;
                    }
                    self.dirty = true;
                }
                if icon_button(ui, st, Glyph::End, false, "timeline.to_end").clicked() {
                    self.time = b;
                    self.dirty = true;
                }
                pill(ui, st, &time_code(self.time, self.tl.fps), true);
                // fixed width: the digits change width as the time runs, which would shake what is to the right
                let clock = |time: f64| format!("{:.2} s / {:.2} s  ·  {:.0} {}", time, self.tl.duration, self.tl.fps, t("timeline.fps_unit"));
                let font = egui::FontId::proportional(12.0);
                let widest_digit = ('0'..='9').max_by(|a, b| ui.fonts_mut(|f| f.glyph_width(&font, *a).total_cmp(&f.glyph_width(&font, *b)))).unwrap_or('0');
                // the longest the text gets: the playhead at the end, every digit as wide as the widest
                let widest = clock(self.tl.duration).chars().map(|c| if c.is_ascii_digit() { widest_digit } else { c }).collect::<String>();
                let width = ui.painter().layout_no_wrap(widest, font.clone(), st.icon).size().x + 6.0;
                let text = clock(self.time);
                let (rect, _) = ui.allocate_exact_size(vec2(width, 16.0), egui::Sense::hover());
                ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, text, font, st.icon);
                // loop
                let on = self.looping;
                if ui.add(egui::Button::new(egui::RichText::new(t("timeline.loop_short")).size(12.0).strong().color(if on { st.title } else { st.icon })).stroke(Stroke::new(1.0, if on { ORANGE } else { st.border })).fill(if on { ORANGE.gamma_multiply(0.14) } else { st.header })).on_hover_text(t("timeline.loop")).clicked() {
                    self.looping = !self.looping;
                }
                // work zone: a click clears it or takes the first three quarters of the timeline
                let zone = match self.work {
                    Some((a, b)) => format!("{} {:.1} – {:.1} s", t("timeline.zone"), a, b),
                    None => format!("{} 0 – {:.1} s", t("timeline.zone"), self.tl.duration),
                };
                if ui.add(egui::Button::new(egui::RichText::new(zone).size(12.0).color(if self.work.is_some() { st.title } else { st.icon })).fill(st.header)).on_hover_text(t("timeline.zone_tip")).clicked() {
                    self.work = if self.work.is_some() { None } else { Some((0.0, self.tl.duration * 0.75)) };
                }
                // undo and redo of the timeline
                if history_button(ui, st, false, self.can_undo(), "timeline.undo_tip").clicked() {
                    self.undo();
                }
                if history_button(ui, st, true, self.can_redo(), "timeline.redo_tip").clicked() {
                    self.redo();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // fold
                    if ui.add(egui::Button::new(egui::RichText::new("–").size(15.0).color(st.icon)).frame(false)).on_hover_text(t("timeline.fold")).clicked() {
                        self.panel_open = !self.panel_open;
                    }
                    // zoom: − slider +
                    if ui.add(egui::Button::new("+").small().frame(false)).clicked() {
                        self.zoom = (self.zoom * 1.4).min(40.0);
                    }
                    crate::widgets::slider(ui, egui::Slider::new(&mut self.zoom, 1.0..=40.0).logarithmic(true).show_value(false).trailing_fill(true));
                    if ui.add(egui::Button::new("−").small().frame(false)).clicked() {
                        self.zoom = (self.zoom / 1.4).max(1.0);
                    }
                    // the key, the export, the new layers
                    if ui.button(t("timeline.key_k")).on_hover_text(t("timeline.key_k_tip")).clicked() {
                        self.add_key(stage, shots);
                    }
                    let export = egui::Button::new(egui::RichText::new(t("timeline.export")).strong().color(crate::widgets::ON_ACCENT)).fill(ORANGE);
                    if ui.add_enabled(!shots.cameras.is_empty(), export).on_hover_text(t("timeline.render_tip")).clicked() {
                        self.open_export();
                        self.export.video &= self.export.ffmpeg;
                    }
                    ui.menu_button(t("timeline.add_layer"), |ui| {
                        if ui.button(t("timeline.add_camera")).clicked() {
                            shots.request_add();
                            ui.close();
                        }
                        // the composition looked at, else the camera selected
                        let cam = cut_target(shots);
                        if ui.add_enabled(cam.is_some(), egui::Button::new(t("timeline.cut"))).on_hover_text(t("timeline.cut_tip")).clicked() {
                            let time = self.time;
                            self.tl.set_cut(time, cam.as_deref().unwrap_or_default());
                            ui.close();
                        }
                    });
                    // a window too narrow for the side pane has it in a menu
                    if !wide {
                        egui::containers::menu::MenuButton::new(t("timeline.more")).config(egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)).ui(ui, |ui| {
                            ui.set_width(super::pane::PANE_W);
                            self.side_pane(ui, stage, shots);
                        });
                    }
                    // the legend only when there is room: in a narrow window it would run over the work zone
                    if ui.available_width() > 270.0 {
                        legend(ui, st);
                    }
                });
            });
        });
    }
}

pub(in crate::timeline_ui) fn icon_button(ui: &mut egui::Ui, st: &CardStyle, glyph: Glyph, primary: bool, tip: &str) -> egui::Response {
    let size = if primary { vec2(34.0, 26.0) } else { vec2(26.0, 26.0) };
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter();
    let fill = if primary { ORANGE } else if resp.hovered() { st.border } else { st.header };
    p.rect_filled(rect, 6.0, fill);
    let c = rect.center();
    let ink = if primary { crate::tokens::bg::BAR } else { st.title };
    match glyph {
        Glyph::Play => {
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-4.0, -6.0), c + vec2(-4.0, 6.0), c + vec2(6.0, 0.0)], ink, Stroke::NONE));
        }
        Glyph::Pause => {
            p.rect_filled(Rect::from_center_size(c + vec2(-3.5, 0.0), vec2(3.5, 11.0)), 1.0, ink);
            p.rect_filled(Rect::from_center_size(c + vec2(3.5, 0.0), vec2(3.5, 11.0)), 1.0, ink);
        }
        Glyph::Start => {
            p.add(egui::Shape::convex_polygon(vec![c + vec2(5.0, -6.0), c + vec2(5.0, 6.0), c + vec2(-3.0, 0.0)], ink, Stroke::NONE));
            p.rect_filled(Rect::from_center_size(c + vec2(-5.0, 0.0), vec2(2.0, 12.0)), 0.0, ink);
        }
        Glyph::End => {
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-5.0, -6.0), c + vec2(-5.0, 6.0), c + vec2(3.0, 0.0)], ink, Stroke::NONE));
            p.rect_filled(Rect::from_center_size(c + vec2(5.0, 0.0), vec2(2.0, 12.0)), 0.0, ink);
        }
    }
    resp.on_hover_text(t(tip))
}

/// Undo (a curved arrow turning back) or redo (its mirror); greyed when there is nothing to do.
pub(super) fn history_button(ui: &mut egui::Ui, st: &CardStyle, redo: bool, enabled: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let p = ui.painter();
    p.rect_filled(rect, 6.0, if enabled && resp.hovered() { st.border } else { st.header });
    let ink = if enabled { st.title } else { st.grip.gamma_multiply(0.5) };
    let c = rect.center();
    let s = if redo { -1.0 } else { 1.0 }; // mirrored for redo
    let at = |dx: f32, dy: f32| c + vec2(dx * s, dy);
    // an arc open to the left-bottom, ending in an arrow head at its left end
    let points: Vec<egui::Pos2> = (0..=10).map(|k| {
        let a = (-30.0 + 210.0 * k as f32 / 10.0).to_radians(); // from the lower right, over the top, to the left
        at(a.cos() * 6.0, -a.sin() * 6.0 + 1.0)
    }).collect();
    p.add(egui::Shape::line(points, Stroke::new(1.8, ink)));
    p.add(egui::Shape::convex_polygon(vec![at(-8.5, 2.5), at(-3.5, 2.5), at(-6.0, -1.5)], ink, Stroke::NONE));
    resp.on_hover_text(t(tip))
}
