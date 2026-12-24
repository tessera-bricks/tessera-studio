//! Input hints: what the mouse and the keys do on the control under the pointer.
//!
//! One declaration per control, a list of [`Row`]s, feeds every place that teaches a gesture: the
//! tooltip of modifiers ([`hint_tooltip`]), and later the context bar and the Help panel. The
//! glyphs are drawn (egui's default font has none of ⇧ ⌘ ⌥), the keys are short words in a keycap.
//!
//! Colour code, the same everywhere: amber = possible now / key held, grey = exists but not now.

use crate::i18n::t;
use crate::theme::ACCENT;
use crate::widgets::{FIELD, LINE, MUTED, OFF, ON_ACCENT, TEXT, TEXT2};
use egui::{pos2, vec2, Align2, Color32, FontId, Modifiers, Painter, Pos2, Rect, Stroke};

/// How long the pointer rests on a control before its tooltip comes (seconds).
pub const TOOLTIP_DELAY: f64 = 0.4;

const POPUP_FILL: Color32 = Color32::from_rgb(0x2B, 0x2D, 0x35);
const POPUP_LINE: Color32 = Color32::from_rgb(0x4A, 0x4D, 0x58);
const ROW_ON: Color32 = Color32::from_rgb(0x3A, 0x2E, 0x0E);

/// A pointer gesture, drawn as a 16 px glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Click,
    RightClick,
    Wheel,
    /// The wheel pressed (the middle button).
    MiddleClick,
    DoubleClick,
    DragH,
    DragV,
    DragFree,
    Orbit,
}

/// What triggers a row: a glyph, or a key (or two arrows) in a keycap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Glyph(Glyph),
    Key(&'static str),
    UpDown,
    LeftRight,
}

/// A modifier a row needs. `Cmd` is the platform's command key (Ctrl elsewhere than macOS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mod {
    Shift,
    Alt,
    Cmd,
}

impl Mod {
    fn word(self) -> &'static str {
        match self {
            Mod::Shift => "Maj",
            Mod::Alt => "Alt",
            Mod::Cmd => "Cmd",
        }
    }

    fn held(self, m: Modifiers) -> bool {
        match self {
            Mod::Shift => m.shift,
            Mod::Alt => m.alt,
            Mod::Cmd => m.command,
        }
    }
}

/// One line of a hint: `mods` + `trigger` does `label`, with `effect` as its short result.
#[derive(Clone, Debug)]
pub struct Row {
    pub mods: Vec<Mod>,
    pub trigger: Trigger,
    pub label: String,
    pub effect: String,
}

impl Row {
    pub fn new(mods: &[Mod], trigger: Trigger, label: impl Into<String>, effect: impl Into<String>) -> Self {
        Self { mods: mods.to_vec(), trigger, label: label.into(), effect: effect.into() }
    }

    /// Lit when exactly its modifiers are held (a row without modifier is lit when none is held).
    pub fn active(&self, m: Modifiers) -> bool {
        [Mod::Shift, Mod::Alt, Mod::Cmd].iter().all(|k| k.held(m) == self.mods.contains(k))
    }
}

/// The hint of a numeric field (see `number_field`).
pub fn number_field_rows(step: f64) -> Vec<Row> {
    let _ = step;
    vec![
        Row::new(&[], Trigger::Glyph(Glyph::DragH), t("hint.num.drag"), t("hint.num.step")),
        Row::new(&[Mod::Shift], Trigger::Glyph(Glyph::DragH), t("hint.num.fast"), "× 10"),
        Row::new(&[Mod::Alt], Trigger::Glyph(Glyph::DragH), t("hint.num.fine"), "/ 10"),
        Row::new(&[], Trigger::UpDown, t("hint.num.keys"), t("hint.num.step_pm")),
        Row::new(&[], Trigger::Glyph(Glyph::Wheel), t("hint.num.wheel"), t("hint.num.step_pm")),
        Row::new(&[], Trigger::Glyph(Glyph::MiddleClick), t("hint.num.zero"), "0"),
        Row::new(&[], Trigger::Key("Tab"), t("hint.num.tab"), t("hint.num.tab_value")),
    ]
}

// ------------------------------------------------------------------------------------ drawing

fn stroke(c: Color32, w: f32) -> Stroke {
    Stroke::new(w, c)
}

/// A glyph in the 16 px box whose centre is `c`. `hi`: the amber accent when possible now.
pub fn paint_glyph(p: &Painter, c: Pos2, g: Glyph, base: Color32, hi: Color32) {
    let o = c - vec2(8.0, 8.0);
    let pt = |x: f32, y: f32| o + vec2(x, y);
    let line = |a: Pos2, b: Pos2, col: Color32, w: f32| p.line_segment([a, b], stroke(col, w));
    let mouse = |part: Option<&str>| {
        let body = Rect::from_min_max(pt(2.0, 1.0), pt(14.0, 16.0));
        let _ = match part {
            Some("left") => p.rect_filled(Rect::from_min_max(pt(2.0, 1.0), pt(8.0, 7.0)), egui::CornerRadius { nw: 6, ne: 0, sw: 0, se: 0 }, hi),
            Some("right") => p.rect_filled(Rect::from_min_max(pt(8.0, 1.0), pt(14.0, 7.0)), egui::CornerRadius { nw: 0, ne: 6, sw: 0, se: 0 }, hi),
            Some("wheel") => p.rect_filled(Rect::from_min_max(pt(7.1, 2.6), pt(8.9, 6.2)), 0.9, hi),
            _ => p.add(egui::Shape::Noop),
        };
        p.rect_stroke(body, 6.0, stroke(base, 1.2), egui::StrokeKind::Inside);
        line(pt(2.0, 7.0), pt(14.0, 7.0), base, 1.0);
        if matches!(part, Some("left" | "right")) {
            line(pt(8.0, 1.5), pt(8.0, 7.0), base, 1.0);
        }
    };
    let arrow = |a: Pos2, tip: Pos2, b: Pos2| {
        p.line_segment([a, tip], stroke(hi, 1.5));
        p.line_segment([tip, b], stroke(hi, 1.5));
    };
    match g {
        Glyph::Click => mouse(Some("left")),
        Glyph::RightClick => mouse(Some("right")),
        Glyph::Wheel | Glyph::MiddleClick => mouse(Some("wheel")),
        Glyph::DoubleClick => {
            mouse(Some("left"));
            p.circle_filled(pt(14.0, 2.5), 1.5, hi);
            p.circle_filled(pt(14.0, 7.0), 1.5, hi.gamma_multiply(0.6));
        }
        Glyph::DragH => {
            line(pt(1.0, 8.0), pt(15.0, 8.0), hi, 1.5);
            arrow(pt(4.0, 5.0), pt(1.0, 8.0), pt(4.0, 11.0));
            arrow(pt(12.0, 5.0), pt(15.0, 8.0), pt(12.0, 11.0));
        }
        Glyph::DragV => {
            line(pt(8.0, 1.0), pt(8.0, 15.0), hi, 1.5);
            arrow(pt(5.0, 4.0), pt(8.0, 1.0), pt(11.0, 4.0));
            arrow(pt(5.0, 12.0), pt(8.0, 15.0), pt(11.0, 12.0));
        }
        Glyph::DragFree => {
            line(pt(8.0, 1.0), pt(8.0, 15.0), hi, 1.3);
            line(pt(1.0, 8.0), pt(15.0, 8.0), hi, 1.3);
            arrow(pt(6.0, 3.0), pt(8.0, 1.0), pt(10.0, 3.0));
            arrow(pt(6.0, 13.0), pt(8.0, 15.0), pt(10.0, 13.0));
            arrow(pt(3.0, 6.0), pt(1.0, 8.0), pt(3.0, 10.0));
            arrow(pt(13.0, 6.0), pt(15.0, 8.0), pt(13.0, 10.0));
        }
        Glyph::Orbit => {
            let pts: Vec<Pos2> = (0..=40)
                .map(|i| {
                    let a = i as f32 / 40.0 * std::f32::consts::TAU;
                    pt(8.0 + 6.0 * a.cos(), 9.0 + 3.2 * a.sin())
                })
                .collect();
            p.add(egui::Shape::line(pts, stroke(hi, 1.3)));
            arrow(pt(12.0, 3.0), pt(13.5, 5.5), pt(10.5, 5.8));
        }
    }
}

fn paint_arrow_head(p: &Painter, c: Pos2, up: bool, col: Color32) {
    let s = if up { -1.0 } else { 1.0 };
    p.add(egui::Shape::convex_polygon(vec![c + vec2(0.0, 3.5 * s), c + vec2(3.5, -2.5 * s), c + vec2(-3.5, -2.5 * s)], col, Stroke::NONE));
}

/// Width of a keycap showing `label` (word) at 10.5 px.
fn word_width(p: &Painter, label: &str) -> f32 {
    p.layout_no_wrap(label.to_owned(), FontId::proportional(10.5), TEXT2).size().x
}

/// A keycap at `pos` (top-left, 18 px high); returns its width. `lit`: the key is held.
pub fn paint_keycap(p: &Painter, pos: Pos2, trigger: Trigger, lit: bool) -> f32 {
    let (fill, line, ink) = if lit { (ACCENT, ACCENT, ON_ACCENT) } else { (FIELD, OFF, TEXT2) };
    let (word, w) = match trigger {
        Trigger::Key(k) => (Some(k), (word_width(p, k) + 14.0).max(20.0)),
        Trigger::UpDown | Trigger::LeftRight => (None, 30.0),
        Trigger::Glyph(_) => return 0.0,
    };
    let r = Rect::from_min_size(pos, vec2(w, 18.0));
    p.rect(r, 4.0, fill, stroke(line, 1.0), egui::StrokeKind::Inside);
    match (word, trigger) {
        (Some(k), _) => {
            p.text(r.center(), Align2::CENTER_CENTER, k, FontId::proportional(10.5), ink);
        }
        (None, Trigger::UpDown) => {
            paint_arrow_head(p, r.center() + vec2(-6.0, 0.0), true, ink);
            paint_arrow_head(p, r.center() + vec2(6.0, 0.0), false, ink);
        }
        _ => {
            for (dx, left) in [(-6.0, true), (6.0, false)] {
                let c = r.center() + vec2(dx, 0.0);
                let s = if left { -1.0 } else { 1.0 };
                p.add(egui::Shape::convex_polygon(vec![c + vec2(3.5 * s, 0.0), c + vec2(-2.5 * s, -3.5), c + vec2(-2.5 * s, 3.5)], ink, Stroke::NONE));
            }
        }
    }
    w
}

/// The width a trigger takes in a row (glyph 16 px, keycaps their own width).
fn trigger_width(p: &Painter, t: Trigger) -> f32 {
    match t {
        Trigger::Glyph(_) => 16.0,
        Trigger::Key(k) => (word_width(p, k) + 14.0).max(20.0),
        Trigger::UpDown | Trigger::LeftRight => 30.0,
    }
}

// ------------------------------------------------------------------------------------ tooltip

/// Paint the popup of `rows` with its top-left at `pos`; the rows of the modifiers held are lit.
/// Returns its size.
pub fn paint_rows(ui: &egui::Ui, pos: Pos2, rows: &[Row], held: Modifiers) -> egui::Vec2 {
    let p = ui.painter();
    let font = FontId::proportional(11.5);
    // column widths: triggers (with modifier keycaps), labels, effects
    let lead = |r: &Row| r.mods.iter().map(|m| word_width(p, m.word()).max(6.0) + 14.0 + 4.0).sum::<f32>() + trigger_width(p, r.trigger);
    let lead_w = rows.iter().map(lead).fold(0.0, f32::max);
    let label_w = rows.iter().map(|r| p.layout_no_wrap(r.label.clone(), font.clone(), TEXT).size().x).fold(0.0, f32::max);
    let effect_w = rows.iter().map(|r| p.layout_no_wrap(r.effect.clone(), font.clone(), TEXT).size().x).fold(0.0, f32::max);
    let size = vec2(12.0 + lead_w + 12.0 + label_w + 16.0 + effect_w + 12.0, 8.0 + 26.0 * rows.len() as f32);
    let frame = Rect::from_min_size(pos, size);
    p.rect_filled(frame.translate(vec2(1.0, 2.0)), 8.0, Color32::from_black_alpha(90));
    p.rect(frame, 8.0, POPUP_FILL, stroke(POPUP_LINE, 1.0), egui::StrokeKind::Inside);
    for (i, r) in rows.iter().enumerate() {
        let lit = r.active(held);
        let y = frame.top() + 4.0 + 26.0 * i as f32;
        if lit {
            p.rect_filled(Rect::from_min_size(pos2(frame.left() + 4.0, y), vec2(size.x - 8.0, 24.0)), 5.0, ROW_ON);
        }
        let mut x = frame.left() + 12.0;
        for m in &r.mods {
            let down = m.held(held);
            x += paint_keycap(p, pos2(x, y + 3.0), Trigger::Key(m.word()), down) + 4.0;
        }
        match r.trigger {
            Trigger::Glyph(g) => paint_glyph(p, pos2(x + 8.0, y + 12.0), g, if lit { TEXT } else { TEXT2 }, if lit { ACCENT } else { MUTED }),
            other => {
                paint_keycap(p, pos2(x, y + 3.0), other, false);
            }
        }
        let lx = frame.left() + 12.0 + lead_w + 12.0;
        p.text(pos2(lx, y + 12.0), Align2::LEFT_CENTER, &r.label, font.clone(), if lit { TEXT } else { TEXT2 });
        p.text(pos2(frame.right() - 12.0, y + 12.0), Align2::RIGHT_CENTER, &r.effect, font.clone(), if lit { ACCENT } else { MUTED });
    }
    let _ = LINE;
    size
}

/// Show the tooltip of `rows` once the pointer has rested on `resp` for [`TOOLTIP_DELAY`]. The
/// rows of the modifiers held light up as the keys go down.
pub fn hint_tooltip(ui: &egui::Ui, resp: &egui::Response, rows: impl FnOnce() -> Vec<Row>) {
    let ctx = ui.ctx();
    let key = resp.id.with("hint-since");
    let now = ctx.input(|i| i.time);
    if !resp.hovered() || resp.dragged() {
        ctx.data_mut(|d| d.remove::<f64>(key));
        return;
    }
    let since = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(key, || now));
    // a pointer that moves restarts nothing: the delay counts from the entry
    if now - since < TOOLTIP_DELAY {
        ctx.request_repaint_after(std::time::Duration::from_millis(((TOOLTIP_DELAY - (now - since)) * 1000.0) as u64 + 20));
        return;
    }
    let Some(pointer) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let rows = rows();
    let held = ctx.input(|i| i.modifiers);
    let area = egui::Area::new(resp.id.with("hint-area")).order(egui::Order::Tooltip).fixed_pos(pointer + vec2(14.0, 20.0)).interactable(false);
    area.show(ctx, |ui| {
        // measure first, then paint at the right place (the popup flips at the window's edges)
        let (_, rect) = ui.allocate_space(vec2(0.0, 0.0));
        let size = measure(ui, &rows);
        let screen = ctx.content_rect();
        let mut pos = pointer + vec2(14.0, 20.0);
        if pos.x + size.x > screen.right() - 4.0 {
            pos.x = pointer.x - 14.0 - size.x;
        }
        if pos.y + size.y > screen.bottom() - 4.0 {
            pos.y = pointer.y - 12.0 - size.y;
        }
        let _ = rect;
        paint_rows(ui, pos, &rows, held);
    });
    ctx.request_repaint();
}

fn measure(ui: &egui::Ui, rows: &[Row]) -> egui::Vec2 {
    let p = ui.painter();
    let font = FontId::proportional(11.5);
    let lead = |r: &Row| r.mods.iter().map(|m| word_width(p, m.word()).max(6.0) + 14.0 + 4.0).sum::<f32>() + trigger_width(p, r.trigger);
    let lead_w = rows.iter().map(lead).fold(0.0, f32::max);
    let label_w = rows.iter().map(|r| p.layout_no_wrap(r.label.clone(), font.clone(), TEXT).size().x).fold(0.0, f32::max);
    let effect_w = rows.iter().map(|r| p.layout_no_wrap(r.effect.clone(), font.clone(), TEXT).size().x).fold(0.0, f32::max);
    vec2(12.0 + lead_w + 12.0 + label_w + 16.0 + effect_w + 12.0, 8.0 + 26.0 * rows.len() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_lit_for_exactly_its_modifiers() {
        let plain = Row::new(&[], Trigger::UpDown, "a", "b");
        let fast = Row::new(&[Mod::Shift], Trigger::UpDown, "a", "b");
        let none = Modifiers::NONE;
        let shift = Modifiers { shift: true, ..Modifiers::NONE };
        assert!(plain.active(none) && !plain.active(shift));
        assert!(fast.active(shift) && !fast.active(none));
        assert!(!fast.active(Modifiers { shift: true, alt: true, ..Modifiers::NONE }));
    }
}
