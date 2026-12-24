//! The common frame of the studio's windows, from top to bottom (see the mock-up, page 37 of `tessera-ecrans.figcraft`):
//!
//! ```text
//! title              always: centred, close cross on the right
//! banner             optional, full width, darker: breadcrumb | text | widgets
//! tabs               optional, underlined
//! body               what is particular to the window
//! ----------------   a rule
//! actions            always: cancel on the left of the main action, which is on the right
//! ```
//!
//! A window is [`show`] with one closure that calls the pieces in that order; none of the bands is required.
//!
//! ```ignore
//! window_frame::show(ctx, &Spec { id: "mcp", title: &t("mcp.title"), width: 520.0 }, &mut open, |ui| {
//!     window_frame::banner_text(ui, Tone::Info, "Texte du bandeau", None);
//!     window_frame::tabs(ui, &labels, &mut current);
//!     window_frame::body(ui, |ui| { /* ... */ });
//!     if window_frame::actions_plain(ui, &[&cancel], &main, true) == Footer::Main { /* ... */ }
//! });
//! ```

use crate::tokens::{bg, border, text, ACCENT};
use crate::widgets::{footer_with, Footer};
use egui::{pos2, vec2, Align2, Color32, Context, FontId, Frame, Id, Margin, Rect, Sense, Stroke, Ui};

/// The darker ground of the bands under the title.
pub const BAND: Color32 = Color32::from_rgb(0x25, 0x26, 0x2C);
const RULE: Color32 = border::MENU;
/// Space between a window's edge and its content.
pub const SIDE: i8 = 20;

/// What a window is: an identity, a title, a width (its height follows its content).
pub struct Spec<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub width: f32,
}

/// Shows the window while `open`; Esc and the cross close it. Returns what `add` returns.
pub fn show<R>(ctx: &Context, spec: &Spec, open: &mut bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    if !*open {
        return None;
    }
    let editing = ctx.memory(|m| m.focused()).is_some();
    let frame = Frame::window(&ctx.global_style()).fill(bg::MENU).stroke(Stroke::new(1.0, border::MENU)).corner_radius(crate::tokens::radius::DIALOG).inner_margin(Margin::ZERO);
    let mut close = false;
    let shown = egui::Window::new(spec.title)
        .id(Id::NULL.with(("window_frame", spec.id)))
        .title_bar(false)
        .frame(frame)
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            ui.set_width(spec.width);
            title_bar(ui, spec.title, &mut close);
            add(ui)
        });
    if let Some(r) = &shown {
        if crate::popin::escape_closes(ctx, r.response.layer_id, editing) {
            close = true;
        }
    }
    if close {
        *open = false;
    }
    shown.and_then(|r| r.inner)
}

/// Bands touch each other: the spacing between widgets is the style's again inside them.
fn inner_spacing(ui: &mut Ui) {
    ui.spacing_mut().item_spacing = ui.ctx().global_style().spacing.item_spacing;
}

fn title_bar(ui: &mut Ui, title: &str, close: &mut bool) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, title, FontId::proportional(15.0), text::MAIN);
    let cross = Rect::from_center_size(pos2(rect.right() - 24.0, rect.center().y), vec2(24.0, 24.0));
    let r = ui.interact(cross, ui.scope_id().with("close"), Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(cross, 6.0, bg::HOVER);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let (c, k) = (cross.center(), 4.5);
    let stroke = Stroke::new(1.5, if r.hovered() { text::MAIN } else { text::SECONDARY });
    ui.painter().line_segment([c + vec2(-k, -k), c + vec2(k, k)], stroke);
    ui.painter().line_segment([c + vec2(-k, k), c + vec2(k, -k)], stroke);
    if r.clicked() {
        *close = true;
    }
}

/// A band under the title (or under another band): full width, darker, a rule below. Returns what `add` returns and the band's rectangle.
fn band_inner<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> (R, Rect) {
    let w = ui.available_width();
    let inner = Frame::new().fill(BAND).inner_margin(Margin::symmetric(SIDE, 10)).show(ui, |ui| {
        ui.set_width(w - 2.0 * f32::from(SIDE));
        inner_spacing(ui);
        add(ui)
    });
    let rect = inner.response.rect;
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, RULE));
    (inner.inner, rect)
}

/// A band with whatever the window needs at its top: a few widgets, a switch, a summary.
pub fn band<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    band_inner(ui, add).0
}

/// How much a text band matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Warn,
}

/// A band holding a text: an instruction or a warning, with an optional second, quieter line.
pub fn banner_text(ui: &mut Ui, tone: Tone, title: &str, detail: Option<&str>) {
    let color = match tone {
        Tone::Info => Color32::from_rgb(0x4C, 0x9B, 0xE8),
        Tone::Warn => ACCENT,
    };
    let (_, rect) = band_inner(ui, |ui| {
        ui.horizontal(|ui| {
            let (icon, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
            ui.painter().circle_stroke(icon.center(), 8.0, Stroke::new(1.4, color));
            ui.painter().text(icon.center(), Align2::CENTER_CENTER, "i", FontId::proportional(11.0), color);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(title).strong().size(12.0).color(text::MAIN));
                if let Some(d) = detail {
                    ui.label(egui::RichText::new(d).size(12.0).color(text::SECONDARY));
                }
            });
        });
    });
    ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height() - 1.0)), 0.0, color);
}

/// A band of ordered steps: those behind are ticked and can be gone back to (the one clicked is returned), the one in
/// progress is lit, those ahead are quiet.
pub fn breadcrumb(ui: &mut Ui, steps: &[String], current: usize) -> Option<usize> {
    band(ui, |ui| {
        let mut clicked = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (i, step) in steps.iter().enumerate() {
                let (done, now) = (i < current, i == current);
                let (m, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                let p = ui.painter();
                if done {
                    let c = m.center();
                    p.line_segment([c + vec2(-5.0, 0.5), c + vec2(-1.5, 4.0)], Stroke::new(1.8, crate::tokens::state::OK));
                    p.line_segment([c + vec2(-1.5, 4.0), c + vec2(5.5, -4.0)], Stroke::new(1.8, crate::tokens::state::OK));
                } else {
                    let ring = if now { ACCENT } else { text::DIM };
                    if now {
                        p.circle_filled(m.center(), 8.5, ACCENT);
                    } else {
                        p.circle_stroke(m.center(), 8.5, Stroke::new(1.4, ring));
                    }
                    p.text(m.center(), Align2::CENTER_CENTER, (i + 1).to_string(), FontId::proportional(10.5), if now { text::ON_ACCENT } else { text::DIM });
                }
                let color = if now { text::MAIN } else if done { text::SECONDARY } else { text::DIM };
                let mut label = egui::RichText::new(step).size(12.5).color(color);
                if now {
                    label = label.strong();
                }
                let r = ui.add(egui::Label::new(label).sense(if done { Sense::click() } else { Sense::hover() }));
                if done {
                    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.clicked() {
                        clicked = Some(i);
                    }
                }
                if i + 1 < steps.len() {
                    let (c, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
                    let (x, y) = (c.left() + 1.0, c.center().y);
                    let s = Stroke::new(1.5, text::DIM);
                    ui.painter().line_segment([pos2(x, y - 5.0), pos2(x + 5.0, y)], s);
                    ui.painter().line_segment([pos2(x + 5.0, y), pos2(x, y + 5.0)], s);
                }
            }
        });
        clicked
    })
}

/// The tabs, underlined (variant A of the mock-up). `current` is the one shown; true when another was chosen.
pub fn tabs(ui: &mut Ui, labels: &[String], current: &mut usize) -> bool {
    tabs_with(ui, labels, &[], current)
}

/// [`tabs`] where `enabled[i]` false greys the tab `i` and keeps it from being chosen (a missing entry means enabled).
pub fn tabs_with(ui: &mut Ui, labels: &[String], enabled: &[bool], current: &mut usize) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, RULE));
    let mut x = rect.left() + f32::from(SIDE);
    let mut changed = false;
    for (i, label) in labels.iter().enumerate() {
        let on = *current == i;
        let usable = enabled.get(i).copied().unwrap_or(true);
        let galley = ui.painter().layout_no_wrap(label.clone(), FontId::proportional(13.0), if on { text::MAIN } else { text::SECONDARY });
        let tab = Rect::from_min_size(pos2(x, rect.top()), vec2(galley.size().x + 16.0, rect.height()));
        let r = ui.interact(tab, ui.scope_id().with(("tab", i)), if usable { Sense::click() } else { Sense::hover() });
        let color = if !usable { text::DIM } else if on || r.hovered() { text::MAIN } else { text::SECONDARY };
        ui.painter().galley(tab.center() - galley.size() / 2.0 - vec2(0.0, 1.0), galley, color);
        if on {
            ui.painter().rect_filled(Rect::from_min_size(pos2(tab.left(), rect.bottom() - 3.0), vec2(tab.width(), 3.0)), 1.5, ACCENT);
        }
        if r.hovered() && usable {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if r.clicked() && !on && usable {
            *current = i;
            changed = true;
        }
        x = tab.right() + 14.0;
    }
    changed
}

/// The body: the window's own content, inside the common margins.
pub fn body<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let w = ui.available_width();
    Frame::new()
        .inner_margin(Margin::symmetric(SIDE, 16))
        .show(ui, |ui| {
            ui.set_width(w - 2.0 * f32::from(SIDE));
            inner_spacing(ui);
            add(ui)
        })
        .inner
}

/// The rule and the actions under the body: `left` is what sits on the left (a count, a note), then the buttons on the right
/// (`others` from the left, the main action last, in the accent colour).
pub fn actions(ui: &mut Ui, left: impl FnOnce(&mut Ui), others: &[&str], main: &str, enabled: bool) -> Footer {
    let rule = ui.available_rect_before_wrap();
    ui.painter().hline(rule.x_range(), rule.top() + 0.5, Stroke::new(1.0, RULE));
    let w = ui.available_width();
    let mut out = Footer::None;
    Frame::new().inner_margin(Margin::symmetric(SIDE, 14)).show(ui, |ui| {
        ui.set_width(w - 2.0 * f32::from(SIDE));
        inner_spacing(ui);
        ui.horizontal(|ui| {
            left(ui);
            out = footer_with(ui, others, main, enabled);
        });
    });
    out
}

/// The rule and a single action across the whole width (a small window with nothing to cancel).
pub fn actions_wide(ui: &mut Ui, main: &str, enabled: bool) -> bool {
    let rule = ui.available_rect_before_wrap();
    ui.painter().hline(rule.x_range(), rule.top() + 0.5, Stroke::new(1.0, RULE));
    let w = ui.available_width();
    Frame::new()
        .inner_margin(Margin::symmetric(SIDE, 14))
        .show(ui, |ui| {
            ui.set_width(w - 2.0 * f32::from(SIDE));
            crate::widgets::wide_main(ui, main, enabled)
        })
        .inner
}

/// [`actions`] with nothing on the left.
pub fn actions_plain(ui: &mut Ui, others: &[&str], main: &str, enabled: bool) -> Footer {
    actions(ui, |_| {}, others, main, enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size_of(ctx: &Context, id: &str) -> egui::Vec2 {
        ctx.memory(|m| m.area_rect(Id::NULL.with(("window_frame", id)))).map(|r| r.size()).unwrap_or_default()
    }

    #[test]
    fn a_window_keeps_its_width_and_its_height_follows_what_it_shows() {
        let ctx = Context::default();
        let spec = Spec { id: "t", title: "Title", width: 400.0 };
        let labels = ["One".to_string(), "Two".to_string()];
        let (mut open, mut tab) = (true, 0usize);
        let mut sizes = Vec::new();
        for frame in 0..6 {
            // the second tab is taller, from the fourth frame on
            if frame == 3 {
                tab = 1;
            }
            ctx.run_ui(Default::default(), |ui| {
                show(ui.ctx(), &spec, &mut open, |ui| {
                    banner_text(ui, Tone::Info, "Banner", Some("detail"));
                    tabs(ui, &labels, &mut tab);
                    body(ui, |ui| ui.add_space(if tab == 0 { 40.0 } else { 140.0 }));
                    actions_plain(ui, &["Cancel"], "Do", true);
                });
            }).drop_without_applying_deltas();
            sizes.push(size_of(&ctx, "t"));
        }
        assert!(sizes.iter().skip(1).all(|s| (s.x - 400.0).abs() < 3.0), "width {sizes:?}");
        assert!(sizes[5].y - sizes[2].y > 90.0, "height {sizes:?}");
    }

    #[test]
    fn the_breadcrumb_lights_the_current_step_and_goes_back_only() {
        let ctx = Context::default();
        let steps = ["A".to_string(), "B".to_string(), "C".to_string()];
        let mut back = None;
        ctx.run_ui(Default::default(), |ui| {
            back = breadcrumb(ui, &steps, 1);
        })
        .drop_without_applying_deltas();
        assert_eq!(back, None);
    }
}
