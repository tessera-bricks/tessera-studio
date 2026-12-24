//! The top bar's second and third tiers (the first, menus and mode selector, is [`crate::shell::bar`]).
//! Tier 2 holds the document's name and general actions (26 px), tier 3 the options of the active
//! tool (26 px, the editors only). A tier that has nothing to say is simply not drawn, so the bar is
//! 58 px high in the viewer and the notice and 84 px in the editors. Colours and heights are the
//! mock-up's tokens.

use crate::tokens::{bg, border, height, radius, text, ACCENT};
use egui::{Align, Color32, Frame, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};

fn tier(ui: &mut Ui, id: &'static str, h: f32, add: impl FnOnce(&mut Ui)) {
    let frame = Frame::new().fill(bg::BAR).inner_margin(Margin::symmetric(12, 0)).stroke(Stroke::NONE);
    egui::Panel::top(id).exact_size(h).frame(frame).show_separator_line(false).show(ui, |ui| {
        let r = ui.max_rect();
        ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, border::BAR));
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.horizontal_centered(add);
    });
}

/// Tier 2: the name of the document and its general actions.
pub fn actions(ui: &mut Ui, id: &'static str, add: impl FnOnce(&mut Ui)) {
    tier(ui, id, height::ACTION_TIER, add);
}

/// Tier 3: the options of the active tool.
pub fn options(ui: &mut Ui, id: &'static str, add: impl FnOnce(&mut Ui)) {
    tier(ui, id, height::OPTION_TIER, add);
}

/// The name of the document (bold).
pub fn title(ui: &mut Ui, name: &str) {
    ui.label(RichText::new(name).size(12.5).strong().color(text::MAIN));
}

/// A grey remark (a count, a state).
pub fn muted(ui: &mut Ui, s: impl Into<String>) {
    ui.label(RichText::new(s.into()).size(11.5).color(text::SECONDARY));
}

/// A thin vertical separator between groups.
pub fn separator(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 14.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, border::PANEL);
}

/// The little buttons of the bars. `strong` is the one that does the job (Save); disabled ones are dim.
pub fn button(ui: &mut Ui, label: &str, enabled: bool, strong: bool) -> bool {
    bar_button(ui, label, enabled, strong, false)
}

/// A bar button that stays lit while its option is on (the accent outline of the tool options).
pub fn toggle(ui: &mut Ui, label: &str, on: bool) -> bool {
    bar_button(ui, label, true, false, on)
}

fn bar_button(ui: &mut Ui, label: &str, enabled: bool, strong: bool, on: bool) -> bool {
    let font = egui::FontId::proportional(11.5);
    let color = if !enabled { text::DIM } else if on { ACCENT } else { text::MAIN };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let size = Vec2::new(galley.size().x + 20.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let fill = if on {
        crate::tokens::ACCENT_VEIL
    } else if !enabled {
        Color32::TRANSPARENT
    } else if resp.hovered() {
        bg::HOVER
    } else if strong {
        bg::BUTTON_STRONG
    } else {
        bg::BUTTON
    };
    ui.painter().rect_filled(rect, radius::FIELD - 1, fill);
    if on {
        ui.painter().rect_stroke(rect, radius::FIELD - 1, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    enabled && resp.clicked()
}

/// A text label for the left of an option group ("Grid", "Angle").
pub fn caption(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).size(11.5).color(text::SECONDARY));
}

/// What sits at the right end of a tier.
pub fn right(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.with_layout(Layout::right_to_left(Align::Center), add);
}
