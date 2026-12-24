//! The colour square, the same everywhere: a swatch (a see-through colour is laid over a checkerboard), a
//! tooltip « Name (code) », and, when it is large enough, the code and the name inside it.
//!
//! Three sizes: [`Size::Small`] and [`Size::Medium`] are plain squares; [`Size::Large`] is a tile of any
//! shape with the code at the top and the name at the bottom, in ink that reads on the colour.

use super::color32;
use egui::{Color32, Rect, Response, Sense, Stroke, Ui, Vec2};

const AMBER: Color32 = tessera_studio_ui::tokens::ACCENT;

/// Set on an RGB value that lets light through.
pub(crate) const TRANSLUCENT_RGB: u32 = 1 << 24;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Size {
    /// 14 points: a mark in a line of text.
    #[allow(dead_code)]
    Small,
    /// 20 points: a colour to pick in a row of them.
    Medium,
    /// A tile of this size, with the code and the name inside.
    Large(Vec2),
    /// A plain tile of this size (the small tiles of the palette): no text.
    Tile(Vec2),
}

impl Size {
    pub fn vec(self) -> Vec2 {
        match self {
            Size::Small => Vec2::splat(14.0),
            Size::Medium => Vec2::splat(20.0),
            Size::Large(v) | Size::Tile(v) => v,
        }
    }

    fn rounding(self) -> f32 {
        match self {
            Size::Small => 3.0,
            Size::Medium => 4.0,
            Size::Large(_) | Size::Tile(_) => 5.0,
        }
    }
}

/// What a chip shows.
pub(crate) struct Chip<'a> {
    pub code: i32,
    pub name: &'a str,
    /// 0xRRGGBB, with [`TRANSLUCENT_RGB`] when see-through.
    pub rgb: u32,
}

impl Chip<'_> {
    /// « Name (code) ».
    pub fn label(&self) -> String {
        if self.name.is_empty() {
            format!("({})", self.code)
        } else {
            format!("{} ({})", self.name.replace('_', " "), self.code)
        }
    }
}

/// A swatch; a see-through colour is laid over a plain light/dark checkerboard.
pub(crate) fn paint_swatch(painter: &egui::Painter, rect: Rect, rounding: f32, value: u32) {
    let fill = color32(value & 0xFFFFFF);
    if value & TRANSLUCENT_RGB == 0 {
        painter.rect_filled(rect, rounding, fill);
        return;
    }
    painter.rect_filled(rect, rounding, Color32::from_gray(0xE6));
    let step = (rect.width() / 4.0).clamp(3.0, 6.0);
    let clipped = painter.with_clip_rect(rect.shrink(rounding * 0.3));
    let (mut y, mut j) = (rect.top(), 0);
    while y < rect.bottom() {
        let (mut x, mut i) = (rect.left(), 0);
        while x < rect.right() {
            if (i + j) % 2 == 1 {
                clipped.rect_filled(Rect::from_min_size(egui::pos2(x, y), Vec2::splat(step)), 0.0, Color32::from_gray(0xB4));
            }
            x += step;
            i += 1;
        }
        y += step;
        j += 1;
    }
    painter.rect_filled(rect, rounding, Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), 165));
}

/// Draws the chip and says « Name (code) » (and `extra`, after a dot) when the pointer rests on it. `on`: the colour of
/// the selection (an amber ring). The caller adds what is its own (a star, a menu, a click).
pub(crate) fn chip(ui: &mut Ui, size: Size, c: &Chip, on: bool, extra: Option<&str>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size.vec(), Sense::click());
    paint(ui, rect, size, c, on, resp.hovered());
    let tip = match extra {
        Some(x) => format!("{} · {x}", c.label()),
        None => c.label(),
    };
    resp.on_hover_text(tip)
}

/// The same, into a rectangle the caller has placed.
pub(crate) fn paint(ui: &Ui, rect: Rect, size: Size, c: &Chip, on: bool, hovered: bool) {
    let rounding = size.rounding();
    paint_swatch(ui.painter(), rect, rounding, c.rgb);
    let edge = if on {
        Stroke::new(2.0, AMBER)
    } else if hovered {
        Stroke::new(1.5, ui.visuals().strong_text_color())
    } else {
        Stroke::new(1.0, ui.visuals().weak_text_color().gamma_multiply(0.7))
    };
    ui.painter().rect_stroke(rect, rounding, edge, egui::StrokeKind::Inside);
    if let Size::Large(_) = size {
        // ink that reads on the colour
        let fill = color32(c.rgb & 0xFFFFFF);
        let lum = (0.299 * f32::from(fill.r()) + 0.587 * f32::from(fill.g()) + 0.114 * f32::from(fill.b())) / 255.0;
        let ink = if lum > 0.55 || c.rgb & TRANSLUCENT_RGB != 0 { Color32::from_rgb(0x15, 0x15, 0x18) } else { Color32::WHITE };
        ui.painter().text(rect.left_top() + Vec2::new(6.0, 5.0), egui::Align2::LEFT_TOP, c.code.to_string(), egui::FontId::proportional(11.0), ink);
        ui.painter().with_clip_rect(rect.shrink(3.0)).text(rect.left_bottom() + Vec2::new(6.0, -5.0), egui::Align2::LEFT_BOTTOM, c.name.replace('_', " "), egui::FontId::proportional(10.5), ink);
    }
}
