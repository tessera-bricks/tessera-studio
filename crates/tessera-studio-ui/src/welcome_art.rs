//! The background of the first-run window: a dark gradient with three halos of the brand's colours, a lattice of studs in
//! isometric view fading away from a wall of bricks (solid) with three outlined ones floating above it, as in the assembly
//! animation. Drawn with egui shapes, so it follows the size of the window.

use crate::brandart::{brick, Iso, Look, BLUE, GREEN, ORANGE, VIOLET};
use egui::epaint::{Mesh, Vertex};
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke};

const AMBER: Color32 = Color32::from_rgb(0xFF, 0xB3, 0x00);

/// A soft round light: `colour` at its centre, nothing at its edge.
fn halo(painter: &Painter, centre: Pos2, radius: f32, colour: Color32, alpha: f32) {
    let mut mesh = Mesh::default();
    let n = 48;
    let inner = Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), (alpha * 255.0) as u8);
    mesh.vertices.push(Vertex { pos: centre, uv: egui::epaint::WHITE_UV, color: inner });
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        mesh.vertices.push(Vertex { pos: centre + egui::vec2(a.cos(), a.sin()) * radius, uv: egui::epaint::WHITE_UV, color: Color32::TRANSPARENT });
    }
    for i in 0..n {
        mesh.indices.extend([0, i as u32 + 1, i as u32 + 2]);
    }
    painter.add(Shape::mesh(mesh));
}

pub fn paint(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, 0.0, Color32::from_rgb(0x0C, 0x0E, 0x14));
    let (w, h) = (rect.width(), rect.height());
    halo(painter, rect.min + egui::vec2(w * 0.10, h * 0.05), w.max(h) * 0.55, AMBER, 0.16);
    halo(painter, rect.min + egui::vec2(w * 0.80, h * 0.22), w.max(h) * 0.45, BLUE, 0.14);
    halo(painter, rect.min + egui::vec2(w * 0.90, h * 0.95), w.max(h) * 0.60, VIOLET, 0.24);
    let u = (h / 1000.0 * 30.0).clamp(16.0, 42.0);
    let iso = Iso { origin: rect.min + egui::vec2(w * 0.86, h * 0.90), u };
    // the studs of the plan, brightest near the wall
    let reach = ((w.max(h) / (u * 0.9)) as i32).min(40);
    for ix in -reach..=reach {
        for iz in -reach..=reach {
            let at = iso.at(ix as f32, 0.0, iz as f32);
            if !rect.contains(at) {
                continue;
            }
            let d = ((at.x - iso.origin.x).powi(2) + ((at.y - iso.origin.y) * 1.6).powi(2)).sqrt() / (w * 0.8);
            let alpha = (0.17 - d * 0.20).max(0.0);
            if alpha > 0.015 {
                painter.circle_filled(at, u * 0.12, Color32::from_white_alpha((alpha * 255.0) as u8));
            }
        }
    }
    // the wall: built bricks
    for (x0, x1, y, c) in [(-4.0, 0.0, 0.0, VIOLET), (0.0, 4.0, 0.0, ORANGE), (-4.0, -2.0, 1.0, ORANGE), (-2.0, 0.0, 1.0, BLUE), (0.0, 2.0, 1.0, GREEN), (2.0, 4.0, 1.0, VIOLET), (0.0, 4.0, 2.0, BLUE)] {
        brick(painter, &iso, x0, x1, y, c, 2.0, true, Look::Solid);
    }
    // outlined bricks above it, with the guide lines of an assembly
    for (x0, y, c) in [(0.0, 3.8, GREEN), (2.0, 4.6, ORANGE), (-3.0, 4.4, AMBER)] {
        for dx in [0.0, 2.0] {
            let (a, b) = (iso.at(x0 + dx, 3.0, 1.0), iso.at(x0 + dx, y, 1.0));
            painter.line_segment([a, b], Stroke::new(1.0, c.gamma_multiply(0.30)));
        }
        brick(painter, &iso, x0, x0 + 2.0, y, c, 2.0, true, Look::Ghost);
    }
    for (x0, y, z, c) in [(-8.0, 4.0, -3.0, VIOLET), (5.0, 5.0, -2.0, BLUE)] {
        let free = Iso { origin: iso.at(0.0, 0.0, z), u };
        brick(painter, &free, x0, x0 + 2.0, y, c, 1.0, true, Look::Ghost);
    }
}
