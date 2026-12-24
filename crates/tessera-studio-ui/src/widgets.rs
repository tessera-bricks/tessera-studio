//! Small widgets drawn like the mock-up (figcraft): a card with a title band, a switch, a segmented
//! control, a caption, the three kinds of button. The colours are the mock-up's, the same as
//! [`crate::theme`] sets for egui's own widgets.

use crate::theme::ACCENT;
use egui::{Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense, Stroke, Ui, Vec2};

/// Main text.
pub const TEXT: Color32 = crate::tokens::text::MAIN;
/// Secondary text (values, list entries).
pub const TEXT2: Color32 = crate::tokens::text::SOFT;
/// Muted text (descriptions, details).
pub const MUTED: Color32 = crate::tokens::text::SECONDARY;
/// Section captions.
pub const LABEL: Color32 = crate::tokens::text::DIM;
/// Borders and separators.
pub const LINE: Color32 = crate::tokens::border::PANEL;
/// A card's body, and its title band.
pub const CARD: Color32 = crate::tokens::bg::PANEL;
pub const CARD_HEAD: Color32 = crate::tokens::bg::HEADER;
/// The inside of a field or of a segmented control.
pub const FIELD: Color32 = crate::tokens::bg::FIELD;
/// A switch that is off, a slider's rail.
pub const OFF: Color32 = crate::tokens::bg::HOVER;
/// Text on the accent colour.
pub const ON_ACCENT: Color32 = crate::tokens::text::ON_ACCENT;

/// A chevron drawn with two lines (the default font has no glyph for it): pointing down when `open`, right when not.
pub fn chevron(p: &egui::Painter, c: egui::Pos2, open: bool, color: Color32) {
    let s = Stroke::new(1.6, color);
    let d = Vec2::new;
    if open {
        p.line_segment([c + d(-4.0, -2.0), c + d(0.0, 3.0)], s);
        p.line_segment([c + d(0.0, 3.0), c + d(4.0, -2.0)], s);
    } else {
        p.line_segment([c + d(-2.0, -4.0), c + d(3.0, 0.0)], s);
        p.line_segment([c + d(3.0, 0.0), c + d(-2.0, 4.0)], s);
    }
}

/// A one-line text field that takes the width of its panel. A bare `text_edit_singleline` asks for 280 points: in a
/// narrower column it overflows, and the panel widens to fit it and cannot be narrowed again.
pub fn text_field(ui: &mut Ui, text: &mut String) -> egui::Response {
    ui.add(egui::TextEdit::singleline(text).desired_width(ui.available_width()))
}

/// Three numbers (x y z) on one line sharing the width of the panel, whatever it is.
pub fn vec3_row(ui: &mut Ui, v: &mut [f64; 3], speed: f64) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let gap = ui.spacing().item_spacing.x;
        let w = ((ui.available_width() - 2.0 * gap) / 3.0).floor().max(30.0);
        let colors = [crate::tokens::axis::X, crate::tokens::axis::Y, crate::tokens::axis::Z];
        for ((axis, x), color) in ["x", "y", "z"].iter().zip(v.iter_mut()).zip(colors) {
            let r = ui.add_sized([w, 20.0], egui::DragValue::new(x).speed(speed).max_decimals(2).prefix(format!("{axis} ")));
            // a thin bar in the colour of the axis, on the left edge of the cell
            let bar = egui::Rect::from_min_max(r.rect.left_top() + egui::vec2(0.0, 3.0), r.rect.left_bottom() + egui::vec2(2.0, -3.0));
            ui.painter().rect_filled(bar, 1.0, color);
            changed |= r.changed();
        }
    });
    changed
}

/// A padlock, closed or open, centred on `c`.
pub fn padlock(p: &egui::Painter, c: egui::Pos2, closed: bool, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.6, color);
    let body = egui::Rect::from_center_size(c + egui::vec2(0.0, 3.5), egui::vec2(13.0, 9.0));
    p.rect_filled(body, 2.0, color.gamma_multiply(0.25));
    p.rect_stroke(body, 2.0, stroke, egui::StrokeKind::Inside);
    // the shackle: a half circle on two legs; open, it is lifted and its right leg is free
    let lift = if closed { 0.0 } else { 3.0 };
    let top = body.top() - lift;
    let mut pts = vec![egui::pos2(c.x - 3.5, body.top())];
    pts.push(egui::pos2(c.x - 3.5, top - 2.0));
    for k in 0..=8 {
        let a = std::f32::consts::PI * (1.0 + k as f32 / 8.0);
        pts.push(egui::pos2(c.x + 3.5 * a.cos(), top - 2.0 + 3.5 * a.sin()));
    }
    pts.push(egui::pos2(c.x + 3.5, if closed { body.top() } else { top - 0.5 }));
    p.add(egui::Shape::line(pts, stroke));
}

/// An eye, open or struck through (hidden), centred on `c`.
pub fn eye(p: &egui::Painter, c: egui::Pos2, open: bool, color: Color32) {
    let s = Stroke::new(1.4, color);
    let curve = |sign: f32| -> Vec<egui::Pos2> { (0..=12).map(|k| c + Vec2::new(-7.0 + 14.0 * k as f32 / 12.0, sign * 4.0 * (std::f32::consts::PI * k as f32 / 12.0).sin())).collect() };
    p.add(egui::Shape::line(curve(-1.0), s));
    p.add(egui::Shape::line(curve(1.0), s));
    if open {
        p.circle_filled(c, 2.4, color);
    } else {
        p.line_segment([c + Vec2::new(-7.0, 6.0), c + Vec2::new(7.0, -6.0)], s);
    }
}

/// A bin, centred on `c`: the "remove" icon.
pub fn trash(p: &egui::Painter, c: egui::Pos2, color: Color32) {
    let s = Stroke::new(1.4, color);
    p.line_segment([c + Vec2::new(-6.0, -4.5), c + Vec2::new(6.0, -4.5)], s);
    p.line_segment([c + Vec2::new(-2.0, -4.5), c + Vec2::new(-2.0, -7.0)], s);
    p.line_segment([c + Vec2::new(2.0, -4.5), c + Vec2::new(2.0, -7.0)], s);
    p.line_segment([c + Vec2::new(-2.0, -7.0), c + Vec2::new(2.0, -7.0)], s);
    p.add(egui::Shape::line(vec![c + Vec2::new(-4.5, -4.5), c + Vec2::new(-3.8, 6.5), c + Vec2::new(3.8, 6.5), c + Vec2::new(4.5, -4.5)], s));
    p.line_segment([c + Vec2::new(-1.2, -1.5), c + Vec2::new(-1.2, 3.5)], s);
    p.line_segment([c + Vec2::new(1.2, -1.5), c + Vec2::new(1.2, 3.5)], s);
}

/// A target (crosshair), centred on `c`: the "pick a point in the scene" icon.
pub fn crosshair(p: &egui::Painter, c: egui::Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    p.circle_stroke(c, 4.5, stroke);
    p.circle_filled(c, 1.3, color);
    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        p.line_segment([c + Vec2::new(dx * 6.5, dy * 6.5), c + Vec2::new(dx * 9.0, dy * 9.0)], stroke);
    }
}

/// A small square toggle with an icon drawn by `paint` (centre, colour): the accent colour when `on`. Returns the response.
pub fn icon_toggle(ui: &mut Ui, size: f32, on: bool, paint: impl FnOnce(&egui::Painter, egui::Pos2, Color32)) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let (fill, edge, glyph) = if on {
        (ACCENT.gamma_multiply(0.18), ACCENT, ACCENT)
    } else {
        (Color32::TRANSPARENT, if resp.hovered() { LABEL } else { Color32::TRANSPARENT }, if resp.hovered() { TEXT } else { MUTED })
    };
    ui.painter().rect_filled(rect, 6.0, fill);
    ui.painter().rect_stroke(rect, 6.0, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    paint(ui.painter(), rect.center(), glyph);
    resp
}

/// A padlock toggle (closed = locked). True when it was clicked.
pub fn lock_toggle(ui: &mut Ui, locked: &mut bool, tip_locked: &str, tip_unlocked: &str) -> bool {
    let resp = icon_toggle(ui, 22.0, *locked, |p, c, color| padlock(p, c, *locked, color)).on_hover_text(if *locked { tip_locked } else { tip_unlocked });
    if resp.clicked() {
        *locked = !*locked;
        return true;
    }
    false
}

/// Three numbers (x y z) under a caption, sharing the width of the panel, with a target button on the caption line when the
/// viewer can pick: it waits for a click in the scene, and that point (turned into this field's units by `to_local`) is put in
/// the numbers. `field` names the field for the pick (it has to be unique in the window). True when the numbers changed.
pub fn vec3_pick(ui: &mut Ui, field: &str, label: &str, v: &mut [f64; 3], speed: f64, to_local: impl Fn([f64; 3], &tessera_stage::ModelContext) -> [f64; 3]) -> bool {
    let mut changed = false;
    let model = crate::pick::model_context(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(label);
        let Some(model) = model else { return };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let waiting = crate::pick::pending(ui.ctx()).as_deref() == Some(field);
            let on_it = icon_toggle(ui, 22.0, waiting, crosshair).on_hover_text(crate::i18n::t(if waiting { "pick.cancel_tip" } else { "pick.tip" }));
            if on_it.clicked() {
                if waiting {
                    crate::pick::cancel(ui.ctx());
                } else {
                    crate::pick::begin(ui.ctx(), field);
                }
            }
            if waiting && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                crate::pick::cancel(ui.ctx());
            }
            if let Some(world) = crate::pick::take(ui.ctx(), field) {
                let new = to_local(world, &model).map(|x| (x * 100.0).round() / 100.0);
                if new != *v {
                    *v = new;
                    changed = true;
                }
            }
        });
    });
    changed |= vec3_row(ui, v, speed);
    changed
}

/// A section caption: small, upper case, dim (`PAGES ET ÉTAPES`).
pub fn caption(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).size(10.0).color(LABEL));
}

/// A card: a title band over a body, rounded and framed. `add` draws the body.
pub fn card<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            egui::Frame::new().fill(CARD_HEAD).corner_radius(CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }).inner_margin(egui::Margin::symmetric(12, 7)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(title).size(12.0).color(TEXT));
            });
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    add(ui)
                })
                .inner
        })
        .inner
}

/// A switch, 30 x 16: the knob slides, the track turns to the accent colour. True when it was clicked.
pub fn switch(ui: &mut Ui, on: &mut bool) -> bool {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(30.0, 16.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(response.id, *on);
    ui.painter().rect_filled(rect, 8.0, OFF.lerp_to_gamma(ACCENT, t));
    let x = egui::lerp((rect.left() + 8.0)..=(rect.right() - 8.0), t);
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), 6.0, TEXT.lerp_to_gamma(ON_ACCENT, t));
    response.changed()
}

/// A label with a switch on the right. True when it changed.
pub fn switch_row(ui: &mut Ui, label: &str, on: &mut bool) -> bool {
    let mut changed = false;
    // The switch is placed first, on the right; the label gets what is left and is cut with an
    // ellipsis (a long translation would otherwise push the switch out of the panel).
    let width = ui.available_width();
    ui.allocate_ui_with_layout(Vec2::new(width, 18.0), Layout::right_to_left(Align::Center), |ui| {
        changed = switch(ui, on);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(sentence(label)).size(12.0).color(TEXT)).truncate()).on_hover_text(label);
        });
    });
    changed
}

/// Exclusive choices drawn as one pill; the chosen one is on the accent colour. Each choice is its
/// label and whether it can be chosen. Returns the choice that was clicked, if any.
pub fn segmented(ui: &mut Ui, choices: &[(&str, bool)], selected: usize) -> Option<usize> {
    let width = ui.available_width();
    segmented_sized(ui, Vec2::new(width, 30.0), choices, selected)
}

/// [`segmented`] with a size of its own, for toolbars (the cells share the width equally).
pub fn segmented_sized(ui: &mut Ui, size: Vec2, choices: &[(&str, bool)], selected: usize) -> Option<usize> {
    segmented_tips(ui, size, choices, &[], selected)
}

/// [`segmented_sized`] with a tooltip for each cell (`tips` may be shorter than the cells; an empty one says nothing).
pub fn segmented_tips(ui: &mut Ui, size: Vec2, choices: &[(&str, bool)], tips: &[String], selected: usize) -> Option<usize> {
    let mut clicked = None;
    let width = size.x;
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 7.0, FIELD);
    let cell = (width - 4.0) / choices.len().max(1) as f32;
    for (i, (label, enabled)) in choices.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + Vec2::new(2.0 + cell * i as f32, 2.0), Vec2::new(cell, size.y - 4.0));
        // the place is part of the id: two pills in the same panel would otherwise share their ids and only one would answer
        let response = ui.interact(r, ui.scope_id().with(("segment", i, rect.min.x as i32, rect.min.y as i32)), if *enabled { Sense::click() } else { Sense::hover() });
        let response = match tips.get(i).filter(|t| !t.is_empty()) {
            Some(tip) => response.on_hover_text(tip),
            None => response,
        };
        let on = i == selected;
        if on {
            ui.painter().rect_filled(r, 5.0, ACCENT);
        } else if response.hovered() && *enabled {
            ui.painter().rect_filled(r, 5.0, CARD_HEAD);
        }
        let color = if on { ON_ACCENT } else if *enabled { MUTED } else { LABEL };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(12.0), color);
        if response.clicked() && !on {
            clicked = Some(i);
        }
    }
    clicked
}

fn button(ui: &mut Ui, label: &str, fill: Color32, text: Color32, width: f32, bold: bool) -> bool {
    let mut rich = RichText::new(label).size(12.0).color(text);
    if bold {
        rich = rich.strong();
    }
    ui.add(egui::Button::new(rich).fill(fill).corner_radius(6).min_size(Vec2::new(width, 30.0))).clicked()
}

/// The main action: the accent colour.
pub fn primary_button(ui: &mut Ui, label: &str, width: f32) -> bool {
    button(ui, label, ACCENT, ON_ACCENT, width, true)
}

/// A second action.
pub fn secondary_button(ui: &mut Ui, label: &str, width: f32) -> bool {
    button(ui, label, LINE, TEXT, width, false)
}

/// What the footer of a window was used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Footer {
    None,
    Main,
    /// The first of the other buttons (the cancel button, when there is only one).
    Cancel,
    /// The other buttons, by position from the left (`Other(0)` is `Cancel`).
    Other(usize),
}

/// The buttons at the bottom of a window: the main action in the accent colour on the right, the cancel button (when there
/// is one) just left of it. Both are the same width. `enabled` greys the main action only.
pub fn footer(ui: &mut Ui, cancel: Option<&str>, main: &str, enabled: bool) -> Footer {
    let others: Vec<&str> = cancel.into_iter().collect();
    footer_with(ui, &others, main, enabled)
}

/// [`footer`] with several secondary buttons, listed from the left; the first answers `Cancel`.
pub fn footer_with(ui: &mut Ui, others: &[&str], main: &str, enabled: bool) -> Footer {
    let mut out = Footer::None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.add_enabled_ui(enabled, |ui| primary_button(ui, main, 96.0)).inner {
            out = Footer::Main;
        }
        for (i, c) in others.iter().enumerate().rev() {
            if secondary_button(ui, c, 96.0) {
                out = if i == 0 { Footer::Cancel } else { Footer::Other(i) };
            }
        }
    });
    out
}

/// A main action across the whole width of the window.
pub fn wide_main(ui: &mut Ui, main: &str, enabled: bool) -> bool {
    let w = ui.available_width();
    ui.add_enabled_ui(enabled, |ui| primary_button(ui, main, w)).inner
}

/// A quiet action.
pub fn tertiary_button(ui: &mut Ui, label: &str, width: f32) -> bool {
    button(ui, label, crate::tokens::bg::BUTTON, TEXT2, width, false)
}

/// The text with its first letter in capitals (the catalogues write labels in lower case, the mock-up in sentence case).
pub fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// A draggable gauge (mockup « jauge glissable »): a dark bar filled with the accent up to the value, the label on the
/// left, the value on the right. A click or a drag sets the value; true when it changed.
pub fn gauge(ui: &mut Ui, width: f32, label: &str, value: &mut f64, range: (f64, f64), decimals: usize, suffix: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click_and_drag());
    let (lo, hi) = range;
    let mut changed = false;
    if response.clicked() || response.dragged() {
        if let Some(pos) = response.interact_pointer_pos() {
            let f = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64;
            let step = 10f64.powi(-(decimals as i32));
            let v = ((lo + f * (hi - lo)) / step).round() * step;
            if (v - *value).abs() > f64::EPSILON {
                *value = v;
                changed = true;
            }
        }
    }
    let p = ui.painter();
    p.rect_filled(rect, 6.0, ui.visuals().extreme_bg_color);
    let f = if hi > lo { ((*value - lo) / (hi - lo)).clamp(0.0, 1.0) as f32 } else { 0.0 };
    if f > 0.0 {
        let fill = Rect::from_min_size(rect.min, Vec2::new(rect.width() * f, rect.height()));
        p.rect_filled(fill, 6.0, ACCENT.gamma_multiply(if response.hovered() || response.dragged() { 0.45 } else { 0.32 }));
    }
    p.text(rect.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, sentence(label), FontId::proportional(11.5), TEXT2);
    p.text(rect.right_center() - Vec2::new(8.0, 0.0), Align2::RIGHT_CENTER, format!("{:.*}{suffix}", decimals, *value), FontId::proportional(12.0), TEXT);
    changed
}

/// A row like the mock-up: the label on the left, then the rail, then the value on the right.
pub fn labeled_slider(ui: &mut Ui, label: &str, slider_widget: egui::Slider<'_>) -> egui::Response {
    ui.horizontal(|ui| {
        let total = ui.available_width();
        let label_width = (total * 0.46).round();
        ui.allocate_ui_with_layout(Vec2::new(label_width, 20.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_width(label_width);
            ui.add(egui::Label::new(RichText::new(sentence(label)).color(TEXT2)).truncate()).on_hover_text(label);
        });
        // the value box takes about 60 px after the rail
        ui.spacing_mut().slider_width = (total - label_width - 70.0).max(40.0);
        slider(ui, slider_widget)
    })
    .inner
}

/// A slider drawn like the mock-up: a 4 px rail (`OFF`), the part before the knob in the accent colour, a 12 px light knob with an
/// accent ring. egui paints a slider's rail and knob with the same colour and takes the fill from the text selection's, so the
/// shapes it just painted are recoloured (the rail is the 4 px high rectangle, the knob the circle). Always filled from the left.
pub fn slider(ui: &mut Ui, slider: egui::Slider<'_>) -> egui::Response {
    use egui::Shape;
    const RAIL: f32 = 4.0;
    let painter = ui.painter().clone();
    let start = painter.add(Shape::Noop).0;
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().slider_rail_height = RAIL;
            ui.add(slider.trailing_fill(true).handle_shape(egui::style::HandleShape::Circle))
        })
        .inner;
    let mut patches = Vec::new();
    let mut rails = 0;
    let mut index = 0;
    painter.for_each_shape(|clipped| {
        let i = index;
        index += 1;
        if i < start {
            return;
        }
        match &clipped.shape {
            Shape::Rect(r) if (r.rect.height() - RAIL).abs() < 0.01 => {
                let mut r = r.clone();
                r.fill = if rails == 0 { OFF } else { ACCENT };
                r.corner_radius = CornerRadius::same(2);
                rails += 1;
                patches.push((i, Shape::Rect(r)));
            }
            Shape::Circle(c) => {
                let mut c = *c;
                c.radius = 5.0;
                c.fill = TEXT;
                c.stroke = Stroke::new(2.0, ACCENT);
                patches.push((i, Shape::Circle(c)));
            }
            _ => {}
        }
    });
    for (i, shape) in patches {
        painter.set(egui::layers::ShapeIdx(i), shape);
    }
    response
}

#[cfg(test)]
mod slider_tests {
    use super::*;

    #[test]
    fn the_slider_is_drawn_like_the_mockup() {
        let ctx = egui::Context::default();
        let mut value = 0.5_f64;
        let mut fills = vec![];
        let mut knob = None;
        let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 300.0))), ..Default::default() }, |ui| {
            slider(ui, egui::Slider::new(&mut value, 0.0..=1.0).show_value(false));
            ui.painter().for_each_shape(|c| match &c.shape {
                egui::Shape::Rect(r) if (r.rect.height() - 4.0).abs() < 0.01 => fills.push(r.fill),
                egui::Shape::Circle(c) => knob = Some((c.fill, c.stroke.color)),
                _ => {}
            });
        });
        out.textures_delta.clear();
        assert_eq!(fills, vec![OFF, ACCENT]);
        assert_eq!(knob, Some((TEXT, ACCENT)));
    }
}

/// What a header row of a list item (wall, solid) tells the caller.
#[derive(Default)]
pub struct ItemHeader {
    /// The name was committed (Enter or focus lost): the new text.
    pub renamed: Option<String>,
    /// The eye was clicked.
    pub toggled: bool,
    /// The bin was clicked.
    pub removed: bool,
    /// The row of the body was drawn and something in it changed.
    pub changed: bool,
}

/// A list item with a foldable body: the header is an editable name (`hint` while it has none), an eye (shown / hidden) and a bin
/// (remove). The name is committed on Enter or when the field loses focus, not at every key, since a change rebuilds the staging.
pub fn item_header(ui: &mut Ui, salt: impl std::hash::Hash + std::fmt::Debug, default_open: bool, name: &str, hint: &str, visible: bool, body: impl FnOnce(&mut Ui) -> bool) -> ItemHeader {
    let id = ui.make_persistent_id(salt);
    let mut out = ItemHeader::default();
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
    let buffer_id = id.with("name_buffer");
    let header = state.show_header(ui, |ui| {
        // a fixed share of the width: icons on the right, the name taking what is left (never wider than the panel)
        let width = (ui.available_width() - 4.0).max(60.0);
        ui.allocate_ui_with_layout(Vec2::new(width, 24.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_toggle(ui, 22.0, false, trash).on_hover_text(crate::i18n::t("stage.light_remove")).clicked() {
                out.removed = true;
            }
            if icon_toggle(ui, 22.0, !visible, |p, c, color| eye(p, c, visible, color)).on_hover_text(crate::i18n::t(if visible { "stage.hide_tip" } else { "stage.show_tip" })).clicked() {
                out.toggled = true;
            }
            // the name: plain text (a text cursor on hover); a click turns it into an input, Enter or leaving the field turns it back
            let editing_id = id.with("editing");
            let edit_id = id.with("name_edit");
            let editing = ui.data(|d| d.get_temp::<bool>(editing_id)).unwrap_or(false);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new((ui.available_width() - 4.0).max(40.0), 22.0), Sense::click());
            if !editing {
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                    ui.painter().rect_filled(rect, 5.0, Color32::from_white_alpha(8));
                }
                let (text, color) = if name.is_empty() { (hint, MUTED) } else { (name, TEXT) };
                ui.painter().with_clip_rect(rect).text(rect.left_center() + Vec2::new(4.0, 0.0), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(13.0), color);
                if resp.clicked() {
                    ui.data_mut(|d| {
                        d.insert_temp(editing_id, true);
                        d.insert_temp(buffer_id, name.to_string());
                        d.insert_temp(id.with("focus_pending"), true);
                    });
                }
            } else {
                let mut text = ui.data(|d| d.get_temp::<String>(buffer_id)).unwrap_or_else(|| name.to_string());
                let edit = ui.put(rect, egui::TextEdit::singleline(&mut text).id(edit_id).hint_text(hint).desired_width(rect.width()));
                if ui.data_mut(|d| d.remove_temp::<bool>(id.with("focus_pending"))).unwrap_or(false) {
                    edit.request_focus();
                }
                ui.data_mut(|d| d.insert_temp(buffer_id, text.clone()));
                let cancelled = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if edit.lost_focus() || cancelled {
                    ui.data_mut(|d| {
                        d.insert_temp(editing_id, false);
                        d.remove::<String>(buffer_id);
                    });
                    if !cancelled && text != name {
                        out.renamed = Some(text);
                    }
                }
            }
        });
    });
    header.body(|ui| out.changed = body(ui));
    out
}

#[cfg(test)]
mod item_header_tests {
    use super::*;

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, name: &str) -> ItemHeader {
        let mut out = ItemHeader::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), events, ..Default::default() };
        let mut full = ctx.run_ui(input, |ui| {
            out = item_header(ui, "wall", false, name, "Fond 1", true, |_| false);
        });
        full.textures_delta.clear();
        out
    }

    #[test]
    fn a_click_on_the_name_turns_it_into_an_input_and_enter_turns_it_back() {
        let ctx = egui::Context::default();
        frame(&ctx, vec![], "Fond");
        // the name sits to the left of the header, right of the arrow
        let at = egui::pos2(80.0, 20.0);
        let click = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&ctx, vec![egui::Event::PointerMoved(at)], "Fond");
        frame(&ctx, vec![click(true)], "Fond");
        frame(&ctx, vec![click(false)], "Fond");
        frame(&ctx, vec![], "Fond");
        // typing now goes into the field: a text event changes the buffer, Enter commits it
        frame(&ctx, vec![egui::Event::Text("X".into())], "Fond");
        let out = frame(&ctx, vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }], "Fond");
        assert_eq!(out.renamed.as_deref(), Some("FondX"), "the typed name is committed on Enter");
    }
}
