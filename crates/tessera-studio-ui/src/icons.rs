//! The pictograms of the mock-ups' `Icône` set that the panels and bars need, drawn with the
//! painter (the default font has none of these glyphs). The rail's own icons stay in
//! [`crate::rail::Icon`]; the eye, the padlock and the bin are in [`crate::widgets`]; this module
//! holds the rest and is the one entry point: [`paint`].

use egui::{Color32, Painter, Pos2, Shape, Stroke, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Eye,
    EyeOff,
    Trash,
    Lock,
    Unlock,
    Plus,
    Minus,
    Close,
    Check,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    Search,
    Cursor,
    Move,
    Rotate,
    Scale,
    Copy,
    Play,
    Pause,
    SkipBack,
    SkipForward,
    Undo,
    Redo,
    Pen,
    Line,
    Face,
    Grid,
    Link,
    Download,
    Folder,
    Info,
    Warn,
    Page,
    Gear,
    /// An arrow leaving a base: extrude.
    Extrude,
    /// Two branches into one: merge.
    Merge,
    /// A part not yet published.
    Flask,
    Bulb,
    /// A page with its margins drawn inside.
    Margins,
    /// Two guide lines crossing.
    Guides,
}

/// Paints `glyph` centred on `c`, in a square of side `size` (14 is the usual size).
pub fn paint(p: &Painter, c: Pos2, size: f32, glyph: Glyph, color: Color32) {
    let s = size * 0.5;
    let stroke = Stroke::new((size / 9.0).clamp(1.2, 1.8), color);
    let q = |x: f32, y: f32| c + Vec2::new(x * s, y * s);
    let line = |a: Pos2, b: Pos2| {
        p.line_segment([a, b], stroke);
    };
    let poly = |pts: Vec<Pos2>| {
        p.add(Shape::line(pts, stroke));
    };
    let closed = |pts: Vec<Pos2>| {
        p.add(Shape::closed_line(pts, stroke));
    };
    let filled = |pts: Vec<Pos2>| {
        p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
    };
    match glyph {
        Glyph::Eye => crate::widgets::eye(p, c, true, color),
        Glyph::EyeOff => crate::widgets::eye(p, c, false, color),
        Glyph::Trash => crate::widgets::trash(p, c, color),
        Glyph::Lock => crate::widgets::padlock(p, c, true, color),
        Glyph::Unlock => crate::widgets::padlock(p, c, false, color),
        Glyph::Plus => {
            line(q(-0.7, 0.0), q(0.7, 0.0));
            line(q(0.0, -0.7), q(0.0, 0.7));
        }
        Glyph::Minus => line(q(-0.7, 0.0), q(0.7, 0.0)),
        Glyph::Close => {
            line(q(-0.6, -0.6), q(0.6, 0.6));
            line(q(-0.6, 0.6), q(0.6, -0.6));
        }
        Glyph::Check => {
            poly(vec![q(-0.7, 0.05), q(-0.2, 0.55), q(0.75, -0.55)]);
        }
        Glyph::ChevronRight => {
            poly(vec![q(-0.3, -0.6), q(0.35, 0.0), q(-0.3, 0.6)]);
        }
        Glyph::ChevronDown => {
            poly(vec![q(-0.6, -0.3), q(0.0, 0.35), q(0.6, -0.3)]);
        }
        Glyph::ChevronUp => {
            poly(vec![q(-0.6, 0.3), q(0.0, -0.35), q(0.6, 0.3)]);
        }
        Glyph::Search => {
            p.circle_stroke(q(-0.15, -0.15), 0.5 * s, stroke);
            line(q(0.2, 0.2), q(0.75, 0.75));
        }
        Glyph::Cursor => {
            closed(vec![q(-0.5, -0.7), q(-0.5, 0.6), q(-0.15, 0.25), q(0.15, 0.8), q(0.35, 0.7), q(0.05, 0.15), q(0.55, 0.1)]);
        }
        Glyph::Move => {
            for (dx, dy) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                line(q(0.0, 0.0), q(dx * 0.8, dy * 0.8));
                poly(vec![q(dx * 0.55 - dy * 0.2, dy * 0.55 + dx * 0.2), q(dx * 0.8, dy * 0.8), q(dx * 0.55 + dy * 0.2, dy * 0.55 - dx * 0.2)]);
            }
        }
        Glyph::Rotate => {
            let pts: Vec<Pos2> = (0..=14).map(|k| {
                let a = (-30.0 + 300.0 * k as f32 / 14.0).to_radians();
                q(a.cos() * 0.65, a.sin() * 0.65)
            }).collect();
            let end = *pts.last().unwrap();
            poly(pts);
            filled(vec![end + Vec2::new(-0.35 * s, -0.1 * s), end + Vec2::new(0.25 * s, -0.25 * s), end + Vec2::new(0.1 * s, 0.35 * s)]);
        }
        Glyph::Scale => {
            closed(vec![q(-0.7, 0.0), q(0.0, 0.0), q(0.0, 0.7), q(-0.7, 0.7)]);
            poly(vec![q(-0.7, -0.15), q(-0.7, -0.7), q(0.7, -0.7), q(0.7, 0.7), q(0.15, 0.7)]);
            line(q(0.0, 0.0), q(0.45, -0.45));
            poly(vec![q(0.15, -0.45), q(0.45, -0.45), q(0.45, -0.15)]);
        }
        Glyph::Copy => {
            p.rect_stroke(egui::Rect::from_min_max(q(-0.3, -0.3), q(0.7, 0.7)), 1.5, stroke, egui::StrokeKind::Middle);
            poly(vec![q(-0.6, 0.3), q(-0.6, -0.7), q(0.3, -0.7)]);
        }
        Glyph::Play => {
            filled(vec![q(-0.4, -0.65), q(-0.4, 0.65), q(0.65, 0.0)]);
        }
        Glyph::Pause => {
            p.rect_filled(egui::Rect::from_min_max(q(-0.55, -0.6), q(-0.15, 0.6)), 1.0, color);
            p.rect_filled(egui::Rect::from_min_max(q(0.15, -0.6), q(0.55, 0.6)), 1.0, color);
        }
        Glyph::SkipBack => {
            line(q(-0.6, -0.6), q(-0.6, 0.6));
            filled(vec![q(0.6, -0.6), q(0.6, 0.6), q(-0.35, 0.0)]);
        }
        Glyph::SkipForward => {
            line(q(0.6, -0.6), q(0.6, 0.6));
            filled(vec![q(-0.6, -0.6), q(-0.6, 0.6), q(0.35, 0.0)]);
        }
        Glyph::Undo | Glyph::Redo => {
            let m = if glyph == Glyph::Undo { 1.0 } else { -1.0 };
            let pts: Vec<Pos2> = (0..=10).map(|k| {
                let a = (-90.0 + 190.0 * k as f32 / 10.0).to_radians();
                q(m * (-0.1 + a.cos() * 0.5) * -1.0 * -1.0, 0.1 + a.sin() * 0.5)
            }).collect();
            let start = pts[0];
            poly(pts);
            filled(vec![start + Vec2::new(m * -0.1 * s, -0.4 * s), start + Vec2::new(m * -0.1 * s, 0.4 * s), start + Vec2::new(m * -0.6 * s, 0.0)]);
        }
        Glyph::Pen => {
            closed(vec![q(-0.7, 0.7), q(-0.6, 0.25), q(0.35, -0.7), q(0.7, -0.35), q(-0.25, 0.6)]);
            line(q(0.1, -0.45), q(0.45, -0.1));
        }
        Glyph::Line => {
            line(q(-0.65, 0.65), q(0.65, -0.65));
            p.circle_filled(q(-0.65, 0.65), 0.17 * s, color);
            p.circle_filled(q(0.65, -0.65), 0.17 * s, color);
        }
        Glyph::Face => {
            closed(vec![q(-0.7, 0.5), q(-0.35, -0.6), q(0.7, -0.35), q(0.55, 0.6)]);
        }
        Glyph::Grid => {
            p.rect_stroke(egui::Rect::from_min_max(q(-0.7, -0.7), q(0.7, 0.7)), 1.5, stroke, egui::StrokeKind::Middle);
            line(q(-0.23, -0.7), q(-0.23, 0.7));
            line(q(0.23, -0.7), q(0.23, 0.7));
            line(q(-0.7, -0.23), q(0.7, -0.23));
            line(q(-0.7, 0.23), q(0.7, 0.23));
        }
        Glyph::Margins => {
            p.rect_stroke(egui::Rect::from_min_max(q(-0.6, -0.8), q(0.6, 0.8)), 1.5, stroke, egui::StrokeKind::Middle);
            p.rect_stroke(egui::Rect::from_min_max(q(-0.32, -0.5), q(0.32, 0.5)), 0.5, Stroke::new(1.0, color.gamma_multiply(0.7)), egui::StrokeKind::Middle);
        }
        Glyph::Guides => {
            line(q(-0.8, -0.25), q(0.8, -0.25));
            line(q(0.25, -0.8), q(0.25, 0.8));
            p.rect_filled(egui::Rect::from_center_size(q(0.25, -0.25), Vec2::splat(0.28 * s)), 1.0, color);
        }
        Glyph::Link => {
            p.rect_stroke(egui::Rect::from_min_max(q(-0.8, -0.3), q(0.1, 0.3)), 0.3 * s, stroke, egui::StrokeKind::Middle);
            p.rect_stroke(egui::Rect::from_min_max(q(-0.1, -0.3), q(0.8, 0.3)), 0.3 * s, stroke, egui::StrokeKind::Middle);
        }
        Glyph::Download => {
            line(q(0.0, -0.7), q(0.0, 0.3));
            poly(vec![q(-0.4, -0.1), q(0.0, 0.3), q(0.4, -0.1)]);
            line(q(-0.65, 0.7), q(0.65, 0.7));
        }
        Glyph::Extrude => {
            line(q(0.0, 0.2), q(0.0, -0.75));
            poly(vec![q(-0.4, -0.35), q(0.0, -0.75), q(0.4, -0.35)]);
            line(q(-0.65, 0.65), q(0.65, 0.65));
        }
        Glyph::Merge => {
            line(q(-0.6, -0.7), q(0.0, 0.0));
            line(q(0.6, -0.7), q(0.0, 0.0));
            line(q(0.0, 0.0), q(0.0, 0.7));
        }
        Glyph::Folder => {
            closed(vec![q(-0.75, -0.5), q(-0.2, -0.5), q(0.0, -0.3), q(0.75, -0.3), q(0.75, 0.55), q(-0.75, 0.55)]);
        }
        Glyph::Info => {
            p.circle_stroke(c, 0.8 * s, stroke);
            line(q(0.0, -0.05), q(0.0, 0.4));
            p.circle_filled(q(0.0, -0.35), 0.08 * s + 0.6, color);
        }
        Glyph::Warn => {
            closed(vec![q(0.0, -0.75), q(0.8, 0.65), q(-0.8, 0.65)]);
            line(q(0.0, -0.2), q(0.0, 0.25));
            p.circle_filled(q(0.0, 0.45), 0.08 * s + 0.5, color);
        }
        Glyph::Flask => {
            line(q(-0.35, -0.75), q(0.35, -0.75));
            poly(vec![q(-0.22, -0.75), q(-0.22, -0.15), q(-0.65, 0.62), q(-0.52, 0.78), q(0.52, 0.78), q(0.65, 0.62), q(0.22, -0.15), q(0.22, -0.75)]);
            line(q(-0.4, 0.3), q(0.4, 0.3));
        }
        Glyph::Bulb => {
            p.circle_stroke(q(0.0, -0.22), 0.5 * s, stroke);
            line(q(-0.25, 0.48), q(0.25, 0.48));
            line(q(-0.18, 0.76), q(0.18, 0.76));
        }
        Glyph::Page => {
            closed(vec![q(-0.5, -0.75), q(0.2, -0.75), q(0.5, -0.45), q(0.5, 0.75), q(-0.5, 0.75)]);
            poly(vec![q(0.2, -0.75), q(0.2, -0.45), q(0.5, -0.45)]);
        }
        Glyph::Gear => {
            p.circle_stroke(c, 0.4 * s, stroke);
            for k in 0..8 {
                let a = (k as f32 * 45.0).to_radians();
                line(q(a.cos() * 0.62, a.sin() * 0.62), q(a.cos() * 0.88, a.sin() * 0.88));
            }
            p.circle_stroke(c, 0.65 * s, stroke);
        }
    }
}

/// A square button with a glyph (a hover veil, the accent when `on`): the small icon buttons of the bars and rows.
pub fn button(ui: &mut egui::Ui, glyph: Glyph, on: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::click());
    let (fill, color) = if on {
        (crate::tokens::ACCENT_VEIL, crate::tokens::ACCENT)
    } else if resp.hovered() {
        (crate::tokens::bg::HOVER, crate::tokens::text::MAIN)
    } else {
        (Color32::TRANSPARENT, crate::tokens::text::ICON_OFF)
    };
    ui.painter().rect_filled(rect, crate::tokens::radius::BUTTON, fill);
    paint(ui.painter(), rect.center(), 14.0, glyph, color);
    resp.on_hover_text(tip)
}
