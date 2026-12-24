//! The brand drawn with egui shapes: the wall of bricks of the logo, in isometric view. The start screen
//! shows it faint in its background, the splash screen in full.

use egui::epaint::EllipseShape;
use egui::{Color32, Painter, Pos2, Shape, Stroke, Vec2};

pub const VIOLET: Color32 = Color32::from_rgb(0x8B, 0x5C, 0xF6);
pub const GREEN: Color32 = Color32::from_rgb(0x1F, 0xB5, 0x7A);
pub const ORANGE: Color32 = Color32::from_rgb(0xF2, 0x8C, 0x1E);
pub const BLUE: Color32 = Color32::from_rgb(0x2F, 0x6F, 0xE0);

/// Isometric view: a stud is one unit along x or z, a brick one unit high (y up).
#[derive(Clone, Copy)]
pub struct Iso {
    pub origin: Pos2,
    /// Points per unit.
    pub u: f32,
}

impl Iso {
    pub fn at(&self, x: f32, y: f32, z: f32) -> Pos2 {
        egui::pos2(self.origin.x + (x - z) * 0.866 * self.u, self.origin.y + (x + z) * 0.5 * self.u - y * self.u)
    }
}

/// How a brick is drawn: solid, or as a faint ghost with an outline.
#[derive(Clone, Copy)]
pub enum Look {
    Solid,
    Ghost,
}

fn shade(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (f32::from(v) * k).round().min(255.0) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

fn faint(c: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (alpha * 255.0) as u8)
}

fn polygon(painter: &Painter, points: Vec<Pos2>, fill: Color32, stroke: Stroke) {
    painter.add(Shape::convex_polygon(points, fill, stroke));
}

fn stud(painter: &Painter, iso: &Iso, at: (f32, f32, f32), colour: Color32, look: Look) {
    let c = iso.at(at.0, at.1, at.2);
    // a circle of radius r on the ground is an ellipse of 1.2247 r by 0.7071 r in this view
    let radius = Vec2::new(1.2247 * 0.3 * iso.u, 0.7071 * 0.3 * iso.u);
    let height = 0.2 * iso.u;
    match look {
        Look::Solid => {
            painter.add(Shape::Ellipse(EllipseShape::filled(c, radius, shade(colour, 0.62))));
            let side = [c + Vec2::new(-radius.x, 0.0), c + Vec2::new(radius.x, 0.0), c + Vec2::new(radius.x, -height), c + Vec2::new(-radius.x, -height)];
            polygon(painter, side.to_vec(), shade(colour, 0.8), Stroke::NONE);
            painter.add(Shape::Ellipse(EllipseShape::filled(c - Vec2::new(0.0, height), radius, shade(colour, 1.12))));
        }
        Look::Ghost => {
            painter.add(Shape::Ellipse(EllipseShape::filled(c - Vec2::new(0.0, height), radius, faint(colour, 0.4))));
        }
    }
}

/// A brick from `x0` to `x1` along x, one deep (`depth`) along z, standing on height `y0`.
pub fn brick(painter: &Painter, iso: &Iso, x0: f32, x1: f32, y0: f32, colour: Color32, depth: f32, studs: bool, look: Look) {
    let y1 = y0 + 1.0;
    let top = vec![iso.at(x0, y1, 0.0), iso.at(x1, y1, 0.0), iso.at(x1, y1, depth), iso.at(x0, y1, depth)];
    let left = vec![iso.at(x0, y1, depth), iso.at(x1, y1, depth), iso.at(x1, y0, depth), iso.at(x0, y0, depth)];
    let right = vec![iso.at(x1, y1, 0.0), iso.at(x1, y1, depth), iso.at(x1, y0, depth), iso.at(x1, y0, 0.0)];
    let (fills, line) = match look {
        Look::Solid => ([shade(colour, 0.82), shade(colour, 0.62), shade(colour, 1.08)], Stroke::NONE),
        Look::Ghost => ([faint(colour, 0.13); 3], Stroke::new(1.0, faint(colour, 0.34))),
    };
    polygon(painter, left, fills[0], line);
    polygon(painter, right, fills[1], line);
    polygon(painter, top, fills[2], line);
    if studs {
        let mut k = x0;
        while k + 1.0 <= x1 + 1e-4 {
            for z in 0..depth as i32 {
                stud(painter, iso, (k + 0.5, y1, z as f32 + 0.5), colour, look);
            }
            k += 1.0;
        }
    }
}

/// The logo: three rows, blue, orange, then violet and green with their studs.
pub fn wall(painter: &Painter, iso: &Iso) {
    let rows: [(f32, Color32, &[(f32, f32)]); 4] = [
        (0.0, BLUE, &[(0.0, 2.0), (2.0, 4.0)]),
        (1.0, ORANGE, &[(0.0, 1.0), (1.0, 3.0), (3.0, 4.0)]),
        (2.0, VIOLET, &[(0.0, 2.0)]),
        (2.0, GREEN, &[(2.0, 4.0)]),
    ];
    for (layer, colour, spans) in rows {
        for &(a, b) in spans {
            brick(painter, iso, a, b, layer, colour, 1.0, layer >= 2.0, Look::Solid);
        }
    }
}

/// A small brick seen from a corner, in one colour: the picture of a part in a list.
pub fn mini_brick(painter: &egui::Painter, centre: egui::Pos2, u: f32, colour: Color32) {
    let p = |x: f32, y: f32, z: f32| egui::pos2(centre.x + (x - z) * 0.866 * u, centre.y + (x + z) * 0.5 * u - y * u);
    let (a, h, b) = (2.0, 1.2, 1.0);
    let (a, b) = (a - 1.0, b - 0.5);
    let top = vec![p(-a, h, -b), p(a, h, -b), p(a, h, b), p(-a, h, b)];
    let left = vec![p(-a, h, b), p(a, h, b), p(a, 0.0, b), p(-a, 0.0, b)];
    let right = vec![p(a, h, -b), p(a, h, b), p(a, 0.0, b), p(a, 0.0, -b)];
    let shape = |pts: Vec<egui::Pos2>, k: f32| egui::Shape::convex_polygon(pts, colour.gamma_multiply(k), egui::Stroke::NONE);
    painter.add(shape(left, 0.55));
    painter.add(shape(right, 0.35));
    painter.add(shape(top, 0.8));
}
