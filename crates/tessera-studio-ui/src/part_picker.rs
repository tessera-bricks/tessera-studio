//! « Quelle pièce éditer ? » : what the part editor opens when it is reached from a model.
//! Three origins, three colours: a part the model uses (violet), a file of the user (cyan), the LDraw library (blue).
//! The window is drawn here; the host fills the lists and does what the choice says.

use crate::i18n::{t, tn};
use crate::tokens::{bg, text, ACCENT};
use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, Vec2};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// A part the model places.
    Model,
    /// A `.dat` file of the user.
    File,
    /// The LDraw library: opened as a copy.
    Lib,
}

impl Origin {
    pub const ALL: [Origin; 3] = [Origin::Model, Origin::File, Origin::Lib];

    pub fn colour(self) -> Color32 {
        match self {
            Origin::Model => crate::brandart::VIOLET,
            Origin::File => Color32::from_rgb(0x35, 0xC7, 0xD0),
            Origin::Lib => crate::brandart::BLUE,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Origin::Model => "partpick.model",
            Origin::File => "partpick.file",
            Origin::Lib => "partpick.lib",
        }
    }

    /// The short name written in the tag.
    pub fn tag_key(self) -> &'static str {
        match self {
            Origin::Model => "partpick.tag_model",
            Origin::File => "partpick.tag_file",
            Origin::Lib => "partpick.tag_lib",
        }
    }
}

/// One line of the list.
#[derive(Clone, Debug)]
pub struct Choice {
    pub origin: Origin,
    /// The name as the model or the library writes it (`3001.dat`, `s/aile.dat`).
    pub name: String,
    pub description: String,
    /// How many times the model places it (the model's parts only).
    pub count: usize,
    /// The file when there is one on disk.
    pub path: Option<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct PartPicker {
    /// What the model uses, then the user's files; the library is searched on what is typed.
    pub model: Vec<Choice>,
    pub files: Vec<Choice>,
    pub lib: Vec<Choice>,
    pub filter: String,
    /// The filter the library list was made for: the host searches again when it differs from `filter`.
    pub lib_for: Option<String>,
    pub model_name: String,
    /// Which origins are shown (all by default).
    pub hidden: [bool; 3],
    pub selected: Option<(Origin, usize)>,
}

/// What the window decided.
#[derive(Clone, Debug)]
pub enum Decision {
    Open(Choice),
    New,
    Cancel,
}

impl PartPicker {
    pub fn new(model_name: String, model: Vec<Choice>, files: Vec<Choice>) -> PartPicker {
        let selected = (!model.is_empty()).then_some((Origin::Model, 0));
        PartPicker { model, files, model_name, selected, ..Default::default() }
    }

    fn list(&self, origin: Origin) -> &[Choice] {
        match origin {
            Origin::Model => &self.model,
            Origin::File => &self.files,
            Origin::Lib => &self.lib,
        }
    }

    fn matches(&self, c: &Choice) -> bool {
        let f = self.filter.trim().to_lowercase();
        f.is_empty() || c.name.to_lowercase().contains(&f) || c.description.to_lowercase().contains(&f)
    }

    pub fn chosen(&self) -> Option<&Choice> {
        let (o, i) = self.selected?;
        self.list(o).get(i)
    }
}

/// Draws the tag with its right edge at `right_top.x`.
fn tag(painter: &egui::Painter, right_top: egui::Pos2, origin: Origin) -> f32 {
    let col = origin.colour();
    let label = t(origin.tag_key());
    let galley = painter.layout_no_wrap(label, FontId::proportional(10.5), col);
    let w = galley.size().x + 26.0;
    let at = right_top - Vec2::new(w, 0.0);
    let r = Rect::from_min_size(at, Vec2::new(w, 20.0));
    painter.rect_filled(r, 10.0, col.gamma_multiply(0.19));
    painter.circle_filled(at + Vec2::new(11.0, 10.0), 4.0, col);
    painter.galley(at + Vec2::new(20.0, 10.0 - galley.size().y / 2.0), galley, col);
    w
}

/// Draws the window. `None` while it is open and undecided.
pub fn show(ctx: &egui::Context, picker: &mut PartPicker) -> Option<Decision> {
    let screen = ctx.content_rect();
    let mut decision = None;
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        decision = Some(Decision::Cancel);
    }
    // One layer holds the dimming and the window (see the About window).
    egui::Area::new(egui::Id::NULL.with("part_picker")).order(egui::Order::Tooltip).fixed_pos(screen.min).show(ctx, |ui| {
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(150));
        let outside = ui.interact(screen, egui::Id::NULL.with("part_picker_veil"), Sense::click());
        let size = Vec2::new(760.0f32.min(screen.width() - 40.0), 640.0f32.min(screen.height() - 40.0));
        let card = Rect::from_center_size(screen.center(), size);
        if outside.clicked() && !outside.interact_pointer_pos().is_some_and(|p| card.contains(p)) {
            decision = Some(Decision::Cancel);
        }
        ui.painter().rect_filled(card, 14.0, bg::MENU);
        ui.painter().rect_stroke(card, 14.0, Stroke::new(1.0, Color32::from_white_alpha(24)), egui::StrokeKind::Inside);
        let inner = card.shrink2(Vec2::new(28.0, 24.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.set_clip_rect(card);
            ui.label(egui::RichText::new(t("partpick.title")).size(20.0).strong());
            ui.label(egui::RichText::new(crate::i18n::ta("partpick.sub", &[&picker.model_name])).color(text::SECONDARY));
            ui.add_space(8.0);
            let filter = ui.add(egui::TextEdit::singleline(&mut picker.filter).hint_text(t("partpick.filter")).desired_width(f32::INFINITY));
            if !filter.has_focus() && picker.filter.is_empty() && !ctx.memory(|m| m.focused().is_some()) {
                filter.request_focus();
            }
            ui.add_space(6.0);
            // the three origins: legend and filter at once
            ui.horizontal(|ui| {
                for (i, o) in Origin::ALL.iter().enumerate() {
                    let n = picker.list(*o).iter().filter(|c| picker.matches(c)).count();
                    let col = o.colour();
                    let on = !picker.hidden[i];
                    let label = format!("{}   {}", t(o.key()), n);
                    let r = ui.add(egui::Button::new(egui::RichText::new(label).color(if on { col } else { text::DIM }).size(12.0)).fill(if on { col.gamma_multiply(0.15) } else { Color32::TRANSPARENT }).stroke(Stroke::new(1.0, if on { col } else { Color32::from_white_alpha(30) })).corner_radius(13.0));
                    let dot = r.rect.left_center() + Vec2::new(-9.0, 0.0);
                    let _ = dot;
                    if r.clicked() {
                        picker.hidden[i] = !picker.hidden[i];
                    }
                }
            });
            ui.add_space(6.0);
            let footer = 56.0;
            let list_h = (ui.available_height() - footer).max(120.0);
            egui::ScrollArea::vertical().max_height(list_h).auto_shrink([false, false]).show(ui, |ui| {
                for (i, origin) in Origin::ALL.iter().enumerate() {
                    if picker.hidden[i] {
                        continue;
                    }
                    let rows: Vec<usize> = (0..picker.list(*origin).len()).filter(|&k| picker.matches(&picker.list(*origin)[k])).collect();
                    let col = origin.colour();
                    // a title with the colour of the origin
                    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
                    ui.painter().rect_filled(Rect::from_min_size(r.min + Vec2::new(0.0, 3.0), Vec2::new(4.0, 16.0)), 2.0, col);
                    ui.painter().text(r.min + Vec2::new(12.0, 11.0), Align2::LEFT_CENTER, t(&format!("{}_group", origin.key())), FontId::proportional(12.0), col);
                    if rows.is_empty() {
                        let hint = match origin {
                            Origin::Lib if picker.filter.trim().is_empty() => t("partpick.lib_hint"),
                            _ => t("partpick.none"),
                        };
                        ui.label(egui::RichText::new(hint).size(11.5).color(text::DIM));
                    }
                    for k in rows {
                        let choice = picker.list(*origin)[k].clone();
                        let selected = picker.selected == Some((*origin, k));
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 50.0), Sense::click());
                        let p = ui.painter();
                        if selected {
                            p.rect_filled(r, 8.0, col.gamma_multiply(0.13));
                            p.rect_stroke(r, 8.0, Stroke::new(1.4, col), egui::StrokeKind::Inside);
                        } else if resp.hovered() {
                            p.rect_filled(r, 8.0, Color32::from_white_alpha(10));
                        }
                        // a small brick in the colour of the origin
                        let thumb = Rect::from_min_size(r.min + Vec2::new(8.0, 6.0), Vec2::splat(38.0));
                        p.rect_filled(thumb, 7.0, Color32::from_rgb(0x23, 0x25, 0x2B));
                        p.rect_stroke(thumb, 7.0, Stroke::new(1.2, col), egui::StrokeKind::Inside);
                        crate::brandart::mini_brick(p, thumb.center() + Vec2::new(0.0, 2.0), 6.0, col);
                        p.text(r.min + Vec2::new(58.0, 17.0), Align2::LEFT_CENTER, &choice.name, FontId::proportional(13.0), text::MAIN);
                        p.text(r.min + Vec2::new(58.0, 35.0), Align2::LEFT_CENTER, &choice.description, FontId::proportional(11.5), text::SECONDARY);
                        let tag_w = tag(p, egui::pos2(r.max.x - 12.0, r.min.y + 15.0), *origin);
                        let _ = tag_w;
                        if choice.count > 0 {
                            p.text(egui::pos2(r.max.x - 108.0, r.center().y), Align2::RIGHT_CENTER, format!("×{}", choice.count), FontId::proportional(12.0), text::DIM);
                        }
                        if resp.clicked() {
                            picker.selected = Some((*origin, k));
                        }
                        if resp.double_clicked() {
                            decision = Some(Decision::Open(choice));
                        }
                    }
                    ui.add_space(8.0);
                }
                ui.label(egui::RichText::new(t("partpick.lib_note")).size(11.0).color(text::DIM));
            });
            ui.add_space(6.0);
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(t("partpick.new")).clicked() {
                    decision = Some(Decision::New);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let chosen = picker.chosen().cloned();
                    if ui.add_enabled(chosen.is_some(), egui::Button::new(egui::RichText::new(t("partpick.open")).color(Color32::BLACK).strong()).fill(ACCENT)).clicked() {
                        decision = chosen.map(Decision::Open);
                    }
                    if ui.button(t("partpick.cancel")).clicked() {
                        decision = Some(Decision::Cancel);
                    }
                    let _ = tn;
                });
            });
        });
    });
    decision
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(origin: Origin, name: &str, description: &str) -> Choice {
        Choice { origin, name: name.into(), description: description.into(), count: 0, path: None }
    }

    #[test]
    fn the_filter_looks_in_names_and_descriptions() {
        let mut p = PartPicker::new("m.mpd".into(), vec![choice(Origin::Model, "3001.dat", "Brick 2 x 4")], vec![]);
        p.filter = "brick".into();
        assert!(p.matches(&p.model[0]));
        p.filter = "3001".into();
        assert!(p.matches(&p.model[0]));
        p.filter = "plate".into();
        assert!(!p.matches(&p.model[0]));
    }

    #[test]
    fn the_first_part_of_the_model_is_taken_and_the_window_draws() {
        let mut p = PartPicker::new("m.mpd".into(), vec![choice(Origin::Model, "3001.dat", "Brick 2 x 4")], vec![choice(Origin::File, "corps.dat", "")]);
        assert_eq!(p.chosen().map(|c| c.name.as_str()), Some("3001.dat"));
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1200.0, 800.0))), ..Default::default() };
        let mut out = None;
        let mut full = ctx.run_ui(input, |ui| out = show(ui.ctx(), &mut p));
        full.textures_delta.clear();
        assert!(out.is_none());
    }
}
