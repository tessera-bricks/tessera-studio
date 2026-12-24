//! The background of the start screen: an isometric plan, the grid of the logo's view, fading towards the edges,
//! with a few bricks in outline. It stays faint so that the cards on it read first.

use crate::brandart::{brick, Iso, Look, BLUE, GREEN, ORANGE, VIOLET};
use egui::{Color32, Painter, Pos2, Rect, Stroke};

const UNIT: f32 = 46.0;

/// 0 at the edge of the ellipse, 1 at its centre.
fn fade(p: Pos2, centre: Pos2, radius: egui::Vec2) -> f32 {
    let d = (((p.x - centre.x) / radius.x).powi(2) + ((p.y - centre.y) / radius.y).powi(2)).sqrt();
    (1.0 - d).max(0.0).powf(1.2)
}

pub fn draw(painter: &Painter, rect: Rect) {
    let iso = Iso { origin: egui::pos2(rect.center().x, rect.top() + 120.0), u: UNIT };
    let centre = egui::pos2(rect.center().x, rect.top() + rect.height() * 0.45);
    let radius = egui::vec2(rect.width() * 0.62, rect.height() * 0.75);
    let range = (rect.width().max(rect.height()) / (UNIT * 0.5)).ceil() as i32 + 2;
    let inside = |p: Pos2| rect.expand(UNIT).contains(p);
    let white = |alpha: f32| Color32::from_white_alpha((alpha * 255.0).round() as u8);
    for k in -range..=range {
        for i in -range..range {
            // the lines of both directions: along z at x = k, along x at z = k
            for (a, b) in [((k, i), (k, i + 1)), ((i, k), (i + 1, k))] {
                let (p, q) = (iso.at(a.0 as f32, 0.0, a.1 as f32), iso.at(b.0 as f32, 0.0, b.1 as f32));
                if !inside(p) && !inside(q) {
                    continue;
                }
                let alpha = 0.07 * fade(p.lerp(q, 0.5), centre, radius);
                if alpha > 0.004 {
                    painter.line_segment([p, q], Stroke::new(1.0, white(alpha)));
                }
            }
            let at = iso.at(k as f32, 0.0, i as f32);
            if rect.contains(at) {
                let alpha = 0.16 * fade(at, centre, radius);
                if alpha > 0.006 {
                    painter.circle_filled(at, 1.5, white(alpha));
                }
            }
        }
    }
    // bricks standing on the plan, in outline, in the free band between the cards and the foot
    let left = Iso { origin: egui::pos2(rect.left() + 130.0, rect.bottom() - 240.0), u: UNIT };
    brick(painter, &left, 0.0, 2.0, 0.0, BLUE, 1.0, true, Look::Ghost);
    brick(painter, &left, 0.5, 2.5, 1.0, ORANGE, 1.0, true, Look::Ghost);
    let right = Iso { origin: egui::pos2(rect.right() - 260.0, rect.bottom() - 280.0), u: UNIT };
    brick(painter, &right, 0.0, 3.0, 0.0, VIOLET, 1.0, true, Look::Ghost);
    brick(painter, &right, 0.0, 1.0, 1.0, GREEN, 1.0, true, Look::Ghost);
}
