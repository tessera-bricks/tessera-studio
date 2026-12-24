//! The number field of every panel: bounds, precision, keyboard, drag, wheel and expressions.
//!
//! The pure part (what a text means, how a step is chosen, where a value is held) is at the top and
//! tested; the egui widget under it only reads the keyboard and the pointer. A change is written once
//! per gesture (a burst of arrows, a drag, a typed value), so one gesture is one undo step.

use crate::theme::ACCENT;
use crate::widgets::{FIELD, LINE, MUTED, TEXT};
use egui::{Color32, Event, Key, Modifiers, Sense, Ui};

/// What a field accepts and how it shows it.
#[derive(Debug, Clone, Copy)]
pub struct Spec {
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// Decimals shown and written (2, 3 or 4 mostly).
    pub decimals: usize,
    /// One arrow press; Shift makes it ×10, Alt ÷10.
    pub step: f64,
    /// An angle: past the bound it comes round to the other (`359 + 1 = 0`).
    pub wrap: bool,
    pub unit: &'static str,
    /// Dragging moves the value by this much per point.
    pub drag: f64,
}

impl Default for Spec {
    fn default() -> Self {
        Spec { min: None, max: None, decimals: 3, step: 1.0, wrap: false, unit: "", drag: 0.25 }
    }
}

impl Spec {
    pub fn new(step: f64) -> Self {
        Spec { step, drag: step * 0.25, ..Spec::default() }
    }
    pub fn range(mut self, min: f64, max: f64) -> Self {
        (self.min, self.max) = (Some(min), Some(max));
        self
    }
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self
    }
    pub fn unit(mut self, unit: &'static str) -> Self {
        self.unit = unit;
        self
    }
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    /// The value rounded and held inside the bounds, and the bound that held it.
    pub fn settle(&self, v: f64) -> (f64, Option<Bound>) {
        let mut v = round(v, self.decimals);
        if let (true, Some(lo), Some(hi)) = (self.wrap, self.min, self.max) {
            let span = hi - lo;
            if span > 0.0 && (v < lo || v >= hi) {
                v = round(lo + (v - lo).rem_euclid(span), self.decimals);
            }
            return (v, None);
        }
        match (self.min, self.max) {
            (Some(lo), _) if v < lo => (lo, Some(Bound::Min(lo))),
            (_, Some(hi)) if v > hi => (hi, Some(Bound::Max(hi))),
            (Some(lo), _) if v == lo => (v, Some(Bound::Min(lo))),
            (_, Some(hi)) if v == hi => (v, Some(Bound::Max(hi))),
            _ => (v, None),
        }
    }
}

/// A bound a value is held at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bound {
    Min(f64),
    Max(f64),
}

pub fn round(v: f64, decimals: usize) -> f64 {
    let k = 10f64.powi(decimals as i32);
    (v * k).round() / k + 0.0
}

/// A value as written in the field: no trailing zeros (`12.5`, not `12.500`).
pub fn show(v: f64, decimals: usize) -> String {
    let mut s = format!("{:.*}", decimals, round(v, decimals));
    if s.contains('.') {
        s.truncate(s.trim_end_matches('0').trim_end_matches('.').len());
    }
    if s == "-0" { "0".into() } else { s }
}

/// What was typed: a number, or a change to the number there was.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Entry {
    Value(f64),
    Add(f64),
    Mul(f64),
}

impl Entry {
    /// The value it gives when the one before was `now`.
    pub fn on(self, now: f64) -> f64 {
        match self {
            Entry::Value(v) => v,
            Entry::Add(d) => now + d,
            Entry::Mul(k) => now * k,
        }
    }
}

/// Reads what was typed: `12.5`, `12,5`, `12+3`, `2*(4+1)`, `50%` (half of what is there),
/// `+=5` and `-=5` (add and take away), `*=2` and `/=2`. `None` when it is not a number.
pub fn parse(text: &str, now: f64) -> Option<Entry> {
    let text = text.trim();
    for (op, make) in [("+=", 1.0), ("-=", -1.0)] {
        if let Some(rest) = text.strip_prefix(op) {
            return Some(Entry::Add(make * calc(rest, now)?));
        }
    }
    if let Some(rest) = text.strip_prefix("*=") {
        return Some(Entry::Mul(calc(rest, now)?));
    }
    if let Some(rest) = text.strip_prefix("/=") {
        let k = calc(rest, now)?;
        return (k != 0.0).then(|| Entry::Mul(1.0 / k));
    }
    calc(text, now).map(Entry::Value)
}

/// The value of an expression: `+ - * /`, brackets, `%`, `pi`.
pub fn calc(text: &str, now: f64) -> Option<f64> {
    let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut at = 0;
    let v = sum(&chars, &mut at, now)?;
    (at == chars.len() && v.is_finite()).then_some(v)
}

fn sum(c: &[char], at: &mut usize, now: f64) -> Option<f64> {
    let mut v = product(c, at, now)?;
    while let Some(&op @ ('+' | '-')) = c.get(*at) {
        *at += 1;
        let w = product(c, at, now)?;
        v = if op == '+' { v + w } else { v - w };
    }
    Some(v)
}

fn product(c: &[char], at: &mut usize, now: f64) -> Option<f64> {
    let mut v = unary(c, at, now)?;
    while let Some(&op @ ('*' | '/' | '×' | '÷')) = c.get(*at) {
        *at += 1;
        let w = unary(c, at, now)?;
        if matches!(op, '/' | '÷') {
            if w == 0.0 {
                return None;
            }
            v /= w;
        } else {
            v *= w;
        }
    }
    Some(v)
}

fn unary(c: &[char], at: &mut usize, now: f64) -> Option<f64> {
    match c.get(*at)? {
        '-' | '−' => {
            *at += 1;
            unary(c, at, now).map(|v| -v)
        }
        '+' => {
            *at += 1;
            unary(c, at, now)
        }
        _ => {
            let mut v = atom(c, at, now)?;
            while c.get(*at) == Some(&'%') {
                *at += 1;
                v = now * v / 100.0;
            }
            Some(v)
        }
    }
}

fn atom(c: &[char], at: &mut usize, now: f64) -> Option<f64> {
    if c.get(*at) == Some(&'(') {
        *at += 1;
        let v = sum(c, at, now)?;
        (c.get(*at) == Some(&')')).then(|| *at += 1)?;
        return Some(v);
    }
    let start = *at;
    while c.get(*at).is_some_and(|ch| ch.is_ascii_digit() || matches!(ch, '.' | ',')) {
        *at += 1;
    }
    if start == *at {
        let rest: String = c[start..].iter().collect();
        return rest.starts_with("pi").then(|| {
            *at += 2;
            std::f64::consts::PI
        });
    }
    c[start..*at].iter().map(|&ch| if ch == ',' { '.' } else { ch }).collect::<String>().parse().ok()
}

/// What one arrow press moves while the caret is in the text: the digit before the caret says how
/// much (`12|.345` → 1, `12.3|45` → 0.1, `1|2.345` → 10). `None`: the caret is at the start or
/// after a sign, so the field's own step is used.
pub fn caret_step(text: &str, caret: usize) -> Option<f64> {
    let chars: Vec<char> = text.chars().collect();
    let point = chars.iter().position(|&c| c == '.' || c == ',').unwrap_or(chars.len());
    let before = *chars.get(caret.checked_sub(1)?)?;
    if !before.is_ascii_digit() {
        return (before == '.' || before == ',').then_some(1.0);
    }
    let i = caret - 1;
    let exponent = if i < point { (point - 1 - i) as i32 } else { -((i - point) as i32) };
    Some(10f64.powi(exponent))
}

/// The ×1…×10 a key held down gives, from how long it has been down.
pub fn speed_up(held: f64) -> f64 {
    match held {
        h if h < 0.5 => 1.0,
        h if h < 1.5 => 2.0,
        h if h < 3.0 => 5.0,
        _ => 10.0,
    }
}

/// The multiplier of the modifiers: Shift ×10, Alt ÷10.
pub fn modified(m: Modifiers) -> f64 {
    match (m.shift, m.alt) {
        (true, false) => 10.0,
        (false, true) => 0.1,
        _ => 1.0,
    }
}

// ----------------------------------------------------------------------------------- widget

#[derive(Clone, Default)]
struct State {
    /// The text being typed, while there is one.
    text: Option<String>,
    /// A change not written yet: shown now, handed back after a pause or at the end of the gesture.
    pending: Option<f64>,
    /// When the last arrow, wheel turn or drag came (seconds).
    last: f64,
    /// When the arrow now held went down.
    held_since: Option<f64>,
    scroll: f32,
    /// The text edit was just made and has to take the focus.
    fresh: bool,
    /// The bound the shown value sits on.
    bound: Option<Bound>,
    /// A `Live` was handed back and no `Done` or `Cancel` since.
    live_sent: bool,
}

/// What a field hands back. `Live`: the value to show now (not final: no undo step yet); `Done`: the
/// final value, the gesture is over; `Cancel`: Escape, give back what there was before the gesture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    Live(f64),
    Done(f64),
    Cancel,
}

/// The pause after which a burst of arrows or wheel turns counts as done.
const BURST: f64 = 0.45;

/// The field. `shown` is the value to draw; `mixed` shows « — » until something is typed.
/// Arrows, wheel and drag hand back `Live` values at once, so the view follows; the gesture ends
/// with `Done` (after a pause, at the release, at Enter) or `Cancel` (Escape).
pub fn number_field(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, shown: f64, mixed: bool, spec: &Spec, width: f32) -> Option<Change> {
    let id = ui.make_persistent_id(id);
    let now = ui.input(|i| i.time);
    let mut st: State = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let editing = st.text.is_some();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 22.0), Sense::click_and_drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    let ctx = ui.ctx().clone();
    let focused = ctx.memory(|m| m.has_focus(id));
    let mut out = None;
    let (mut moved, mut cancel) = (false, false);
    let bad = st.text.as_ref().is_some_and(|t| parse(t, shown).is_none());
    let current = st.pending.unwrap_or(shown);

    // ---- pointer: a click types, a drag turns the value
    if resp.drag_started() {
        st.held_since = None;
    }
    if resp.dragged() && !editing {
        let by = ui.input(|i| i.pointer.delta().x) as f64 * spec.drag * modified(ui.input(|i| i.modifiers));
        if by != 0.0 {
            let (v, bound) = spec.settle(current + by);
            (st.pending, st.bound, st.last) = (Some(v), bound, now);
            moved = true;
        }
    }
    if resp.drag_stopped() {
        out = st.pending.take();
    }
    // the wheel pressed: the value goes to 0 (held inside the bounds), in one step
    if resp.clicked_by(egui::PointerButton::Middle) {
        (st.text, st.bound) = (None, None);
        st.pending = None;
        out = Some(spec.settle(0.0).0);
        ctx.memory_mut(|m| m.surrender_focus(id.with("text")));
    }
    if (resp.clicked() || resp.gained_focus()) && !editing && !resp.dragged() {
        // start typing, everything selected
        let text = if mixed && st.pending.is_none() { String::new() } else { show(current, spec.decimals) };
        let mut edit = egui::text_edit::TextEditState::default();
        edit.cursor.set_char_range(Some(egui::text::CCursorRange::select_all_str(&text)));
        edit.store(&ctx, id.with("text"));
        st.text = Some(text);
        st.fresh = true;
    }

    // ---- wheel, with the pointer over the field
    if resp.hovered() || focused {
        let (delta, m) = ui.input(|i| (if i.smooth_scroll_delta.y != 0.0 { i.smooth_scroll_delta.y } else { i.smooth_scroll_delta.x }, i.modifiers));
        if delta != 0.0 {
            st.scroll += delta;
            let notches = (st.scroll / 14.0).trunc();
            if notches != 0.0 {
                st.scroll -= notches * 14.0;
                let (v, bound) = spec.settle(current + notches as f64 * spec.step * modified(m));
                (st.pending, st.bound, st.last) = (Some(v), bound, now);
                moved = true;
            }
        }
    }

    // ---- keyboard, while the field has the focus (the text edit does)
    let typing_focus = ctx.memory(|m| m.has_focus(id.with("text")));
    if typing_focus {
        // the arrows are ours, egui must not take them to move the focus
        let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, tab: false, escape: false };
        ctx.memory_mut(|m| m.set_focus_lock_filter(id.with("text"), filter));
    }
    if st.text.is_some() && typing_focus {
        let text = st.text.clone().unwrap_or_default();
        let caret = egui::text_edit::TextEditState::load(&ctx, id.with("text")).and_then(|s| s.cursor.char_range()).map(|r| usize::from(r.primary.index));
        let mut presses = Vec::new();
        ui.input_mut(|i| {
            i.events.retain(|e| match e {
                Event::Key { key: key @ (Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown), pressed: true, repeat, modifiers, .. } => {
                    presses.push((*key, *repeat, *modifiers));
                    false
                }
                _ => true,
            });
            for (key, hold) in [(Key::ArrowUp, 1.0), (Key::ArrowDown, 1.0)] {
                let _ = hold;
                if i.key_released(key) {
                    st.held_since = None;
                }
            }
        });
        for (key, repeat, m) in presses {
            if !repeat || st.held_since.is_none() {
                st.held_since = Some(now);
            }
            let up = matches!(key, Key::ArrowUp | Key::PageUp);
            let page = matches!(key, Key::PageUp | Key::PageDown);
            let accel = speed_up(now - st.held_since.unwrap_or(now));
            let base = caret.and_then(|c| caret_step(&text, c)).filter(|_| !page).unwrap_or(spec.step);
            let by = base * modified(m) * if page { 10.0 } else { 1.0 } * accel * if up { 1.0 } else { -1.0 };
            let now_value = st.text.as_ref().and_then(|t| parse(t, shown)).map_or(current, |e| e.on(shown));
            let (v, bound) = spec.settle(now_value + by);
            // keep the decimals that were typed, and the caret where it was counted from the right
            let typed = text.split(['.', ',']).nth(1).map_or(0, str::len).min(spec.decimals);
            let new_text = if typed > 0 { format!("{:.*}", typed, v) } else { show(v, 0) };
            let tail = text.chars().count().saturating_sub(caret.unwrap_or(0));
            let mut edit = egui::text_edit::TextEditState::load(&ctx, id.with("text")).unwrap_or_default();
            let at = new_text.chars().count().saturating_sub(tail);
            edit.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at))));
            edit.store(&ctx, id.with("text"));
            st.text = Some(new_text);
            (st.pending, st.bound, st.last) = (Some(v), bound, now);
            moved = true;
        }
    } else if focused && !editing {
        // no text yet (just tabbed in): arrows move the value by the step
    }

    // ---- an open burst ends after a pause
    if st.pending.is_some() && !resp.dragged() && st.text.is_none() {
        if now - st.last >= BURST {
            out = st.pending.take();
            st.bound = None;
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
    }

    // ---- draw
    let painter = ui.painter();
    let hovered = resp.hovered() || resp.dragged();
    let clamped = st.bound.is_some() && st.pending.is_some();
    let fill = if clamped { Color32::from_rgb(0x3A, 0x2F, 0x10) } else { FIELD };
    let stroke = if bad {
        egui::Stroke::new(2.0, Color32::from_rgb(0xE5, 0x48, 0x4D))
    } else if st.text.is_some() || clamped {
        egui::Stroke::new(2.0, ACCENT)
    } else if hovered {
        egui::Stroke::new(1.0, Color32::from_rgb(0x5A, 0x60, 0x70))
    } else {
        egui::Stroke::new(1.0, LINE)
    };
    painter.rect(rect, 6.0, fill, stroke, egui::StrokeKind::Inside);
    if hovered && st.text.is_none() {
        // the glyph lives in the free space left of the value; no room, no glyph (the ↔ cursor and
        // the tooltip still say it)
        let value = if mixed && st.pending.is_none() { "—".to_string() } else { show(st.pending.unwrap_or(shown), spec.decimals) };
        let unit_width = if spec.unit.is_empty() { 0.0 } else { 6.0 + 7.0 * spec.unit.chars().count() as f32 };
        let text_width = painter.layout_no_wrap(value, egui::FontId::proportional(13.0), TEXT).size().x;
        let text_left = rect.right() - 9.0 - unit_width - text_width;
        if text_left - rect.left() >= 34.0 {
            crate::hints::paint_glyph(painter, egui::pos2(rect.left() + 14.0, rect.center().y), crate::hints::Glyph::DragH, MUTED, ACCENT);
        }
    }
    if let Some(bound) = st.bound.filter(|_| clamped) {
        let label = match bound {
            Bound::Min(v) => format!("min {}", show(v, spec.decimals)),
            Bound::Max(v) => format!("max {}", show(v, spec.decimals)),
        };
        let galley = painter.layout_no_wrap(label, egui::FontId::proportional(10.0), crate::widgets::ON_ACCENT);
        let tag = egui::Rect::from_min_size(egui::pos2(rect.right() - galley.size().x - 10.0, rect.top() - 8.0), galley.size() + egui::vec2(6.0, 2.0));
        painter.rect_filled(tag, 3.0, ACCENT);
        painter.galley(tag.min + egui::vec2(3.0, 1.0), galley, crate::widgets::ON_ACCENT);
    }
    if let Some(text) = st.text.clone() {
        let mut text = text;
        let edit = egui::TextEdit::singleline(&mut text)
            .id(id.with("text"))
            .frame(egui::Frame::NONE)
            .align(egui::Align2::RIGHT_CENTER)
            .margin(egui::Margin::symmetric(8, 3))
            .text_color(TEXT);
        let inner = egui::Rect::from_min_max(rect.min, rect.max - egui::vec2(if spec.unit.is_empty() { 0.0 } else { 6.0 + 7.0 * spec.unit.chars().count() as f32 }, 0.0));
        let r = ui.put(inner, edit);
        if std::mem::take(&mut st.fresh) {
            r.request_focus();
            // taking the focus puts the caret at the end: everything selected again, so that typing replaces the value
            let mut edit = egui::text_edit::TextEditState::load(&ctx, id.with("text")).unwrap_or_default();
            edit.cursor.set_char_range(Some(egui::text::CCursorRange::select_all_str(&text)));
            edit.store(&ctx, id.with("text"));
        }
        if r.changed() {
            let live = parse(&text, shown).map(|e| e.on(shown));
            st.pending = live.map(|v| spec.settle(v).0).or(st.pending);
            st.text = Some(text.clone());
        }
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        if escape {
            // the value before comes back
            (st.text, st.pending, st.bound) = (None, None, None);
            cancel = true;
            ctx.memory_mut(|m| m.surrender_focus(id.with("text")));
        } else if enter || r.lost_focus() {
            let done = parse(&text, shown).map(|e| e.on(shown)).map(|v| spec.settle(v).0);
            if let Some(v) = done {
                out = Some(v);
            }
            (st.text, st.pending, st.bound) = (None, None, None);
        }
    } else {
        let value = st.pending.unwrap_or(shown);
        let (text, color) = if mixed && st.pending.is_none() { ("—".to_string(), MUTED) } else { (show(value, spec.decimals), TEXT) };
        let right = rect.right() - 9.0;
        let unit_width = if spec.unit.is_empty() { 0.0 } else { 6.0 + 7.0 * spec.unit.chars().count() as f32 };
        if !spec.unit.is_empty() {
            painter.text(egui::pos2(right, rect.center().y), egui::Align2::RIGHT_CENTER, spec.unit, egui::FontId::proportional(11.0), MUTED);
        }
        painter.text(egui::pos2(right - unit_width, rect.center().y), egui::Align2::RIGHT_CENTER, text, egui::FontId::proportional(13.0), color);
    }
    if st.text.is_some() && !spec.unit.is_empty() {
        ui.painter().text(egui::pos2(rect.right() - 9.0, rect.center().y), egui::Align2::RIGHT_CENTER, spec.unit, egui::FontId::proportional(11.0), MUTED);
    }
    if st.text.is_none() {
        crate::hints::hint_tooltip(ui, &resp, || crate::hints::number_field_rows(spec.step));
    }
    let change = if cancel {
        std::mem::take(&mut st.live_sent).then_some(Change::Cancel)
    } else if let Some(v) = out {
        st.live_sent = false;
        Some(Change::Done(v))
    } else if moved {
        st.live_sent = true;
        st.pending.map(Change::Live)
    } else {
        None
    };
    ui.data_mut(|d| d.insert_temp(id, st));
    change
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_is_read_as_an_expression() {
        assert_eq!(parse("12.5", 0.0), Some(Entry::Value(12.5)));
        assert_eq!(parse("12,5", 0.0), Some(Entry::Value(12.5)));
        assert_eq!(parse("12+3", 0.0), Some(Entry::Value(15.0)));
        assert_eq!(parse("2*(4+1)", 0.0), Some(Entry::Value(10.0)));
        assert_eq!(parse("-5+2", 0.0), Some(Entry::Value(-3.0)));
        assert_eq!(parse("50%", 80.0), Some(Entry::Value(40.0)));
        assert_eq!(parse("pi", 0.0).map(|e| e.on(0.0).round()), Some(3.0));
        assert_eq!(parse("1/0", 0.0), None);
        assert_eq!(parse("2x", 0.0), None);
        assert_eq!(parse("", 0.0), None);
        assert_eq!(parse("(1+2", 0.0), None);
    }

    #[test]
    fn a_change_is_counted_from_the_value_there_was() {
        assert_eq!(parse("+=5", 0.0).map(|e| e.on(20.0)), Some(25.0));
        assert_eq!(parse("-=5", 0.0).map(|e| e.on(20.0)), Some(15.0));
        assert_eq!(parse("*=2", 0.0).map(|e| e.on(20.0)), Some(40.0));
        assert_eq!(parse("/=4", 0.0).map(|e| e.on(20.0)), Some(5.0));
        assert_eq!(parse("/=0", 0.0), None);
    }

    #[test]
    fn the_caret_chooses_the_digit_that_moves() {
        assert_eq!(caret_step("12.345", 2), Some(1.0));
        assert_eq!(caret_step("12.345", 4), Some(0.1));
        assert_eq!(caret_step("12.345", 5), Some(0.01));
        assert_eq!(caret_step("12.345", 1), Some(10.0));
        assert_eq!(caret_step("12.345", 3), Some(1.0));
        assert_eq!(caret_step("12.345", 0), None);
        assert_eq!(caret_step("-12", 1), None);
        assert_eq!(caret_step("12", 2), Some(1.0));
    }

    #[test]
    fn a_value_is_held_inside_its_bounds_and_rounded() {
        let s = Spec::new(1.0).range(0.0, 100.0).decimals(2);
        assert_eq!(s.settle(120.0), (100.0, Some(Bound::Max(100.0))));
        assert_eq!(s.settle(-3.0), (0.0, Some(Bound::Min(0.0))));
        assert_eq!(s.settle(12.3456), (12.35, None));
        assert_eq!(Spec::default().settle(1e6).1, None);
        let angle = Spec::new(15.0).range(0.0, 360.0).wrap();
        assert_eq!(angle.settle(375.0).0, 15.0);
        assert_eq!(angle.settle(-15.0).0, 345.0);
    }

    #[test]
    fn a_value_is_shown_without_trailing_zeros() {
        assert_eq!(show(12.5, 3), "12.5");
        assert_eq!(show(20.0, 3), "20");
        assert_eq!(show(-0.0000001, 3), "0");
        assert_eq!(show(12.34567, 4), "12.3457");
    }

    #[test]
    fn a_held_key_goes_faster_and_modifiers_scale_the_step() {
        assert_eq!([0.1, 0.6, 2.0, 4.0].map(speed_up), [1.0, 2.0, 5.0, 10.0]);
        assert_eq!(modified(Modifiers::SHIFT), 10.0);
        assert_eq!(modified(Modifiers::ALT), 0.1);
        assert_eq!(modified(Modifiers::NONE), 1.0);
    }

    /// Runs the field through egui frames, as the app would: returns what each frame handed back.
    struct Rig {
        ctx: egui::Context,
        time: f64,
    }

    impl Rig {
        fn new() -> Self {
            Rig { ctx: egui::Context::default(), time: 0.0 }
        }
        fn frame(&mut self, events: Vec<Event>, shown: f64, spec: &Spec) -> Option<Change> {
            self.time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 100.0))),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let mut out = None;
            let mut full = self.ctx.run_ui(input, |ui| {
                out = number_field(ui, "t", shown, false, spec, 80.0);
            });
            full.textures_delta.clear();
            out
        }
        fn key(&mut self, key: Key, m: Modifiers, shown: f64, spec: &Spec) -> Option<Change> {
            let ev = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: m };
            let a = self.frame(vec![ev(true)], shown, spec);
            a.or(self.frame(vec![ev(false)], shown, spec))
        }
        fn click(&mut self, shown: f64, spec: &Spec) {
            let at = egui::pos2(40.0, 12.0);
            let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            self.frame(vec![Event::PointerMoved(at)], shown, spec);
            self.frame(vec![button(true)], shown, spec);
            self.frame(vec![button(false)], shown, spec);
            self.frame(vec![], shown, spec);
        }
    }

    #[test]
    fn arrows_step_the_value_and_enter_writes_it_once() {
        let spec = Spec::new(1.0).range(0.0, 100.0).decimals(2);
        let mut rig = Rig::new();
        rig.click(20.0, &spec);
        assert_eq!(rig.key(Key::ArrowUp, Modifiers::NONE, 20.0, &spec), Some(Change::Live(21.0)), "the view follows at once");
        assert_eq!(rig.key(Key::ArrowUp, Modifiers::SHIFT, 21.0, &spec), Some(Change::Live(31.0)));
        assert_eq!(rig.key(Key::Enter, Modifiers::NONE, 31.0, &spec), Some(Change::Done(31.0)), "one end for the whole gesture");
    }

    #[test]
    fn a_value_past_the_bound_is_held_at_it() {
        let spec = Spec::new(1.0).range(0.0, 25.0);
        let mut rig = Rig::new();
        rig.click(20.0, &spec);
        for _ in 0..3 {
            rig.key(Key::ArrowUp, Modifiers::SHIFT, 20.0, &spec);
        }
        assert_eq!(rig.key(Key::Enter, Modifiers::NONE, 25.0, &spec), Some(Change::Done(25.0)));
    }

    #[test]
    fn escape_gives_back_the_value_before() {
        let spec = Spec::new(1.0);
        let mut rig = Rig::new();
        rig.click(20.0, &spec);
        assert_eq!(rig.key(Key::ArrowUp, Modifiers::NONE, 20.0, &spec), Some(Change::Live(21.0)));
        assert_eq!(rig.key(Key::Escape, Modifiers::NONE, 21.0, &spec), Some(Change::Cancel));
        assert_eq!(rig.key(Key::Enter, Modifiers::NONE, 20.0, &spec), None);
    }

    /// Two fields side by side: what each one hands back in a frame, in order.
    fn two_frames(ctx: &egui::Context, time: &mut f64, events: Vec<Event>, spec: &Spec) -> (Option<Change>, Option<Change>) {
        *time += 0.05;
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 100.0))), time: Some(*time), events, ..Default::default() };
        let mut out = (None, None);
        let mut full = ctx.run_ui(input, |ui| {
            ui.horizontal(|ui| {
                out.0 = number_field(ui, "a", 10.0, false, spec, 80.0);
                out.1 = number_field(ui, "b", 20.0, false, spec, 80.0);
            });
        });
        full.textures_delta.clear();
        out
    }

    #[test]
    fn tab_goes_to_the_next_field_with_its_whole_value_selected() {
        let spec = Spec::new(1.0);
        let ctx = egui::Context::default();
        let mut time = 0.0;
        // click the first field
        let at = egui::pos2(40.0, 12.0);
        let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        two_frames(&ctx, &mut time, vec![Event::PointerMoved(at)], &spec);
        two_frames(&ctx, &mut time, vec![button(true)], &spec);
        two_frames(&ctx, &mut time, vec![button(false)], &spec);
        two_frames(&ctx, &mut time, vec![], &spec);
        // Tab, then a digit: it replaces the second value, it is not added to it
        let tab = |pressed| Event::Key { key: Key::Tab, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        two_frames(&ctx, &mut time, vec![tab(true)], &spec);
        two_frames(&ctx, &mut time, vec![tab(false)], &spec);
        two_frames(&ctx, &mut time, vec![], &spec);
        two_frames(&ctx, &mut time, vec![Event::Text("5".into())], &spec);
        let enter = |pressed| Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        let (a, b) = two_frames(&ctx, &mut time, vec![enter(true)], &spec);
        let (a2, b2) = two_frames(&ctx, &mut time, vec![enter(false)], &spec);
        assert_eq!((a.or(a2), b.or(b2)), (None, Some(Change::Done(5.0))), "the typed 5 replaced the 20");
    }

    #[test]
    fn the_middle_button_puts_the_value_to_zero_inside_its_bounds() {
        let at = egui::pos2(40.0, 12.0);
        let middle = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Middle, pressed, modifiers: Modifiers::NONE };
        for (spec, want) in [(Spec::new(1.0), 0.0), (Spec::new(1.0).range(5.0, 50.0), 5.0)] {
            let mut rig = Rig::new();
            rig.frame(vec![Event::PointerMoved(at)], 20.0, &spec);
            let a = rig.frame(vec![middle(true)], 20.0, &spec);
            let b = rig.frame(vec![middle(false)], 20.0, &spec);
            assert_eq!(a.or(b), Some(Change::Done(want)));
        }
    }
}
