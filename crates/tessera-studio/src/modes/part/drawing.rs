//! Drawing a line, a triangle, a quad or a conditional line point by point, and moving what is
//! selected. A point snaps to a corner under the cursor, else to an edge, else to the grid on the
//! horizontal plane of the point before it.

use super::*;
use tessera_core::partedit::drag::Held;
use glam::Vec3;

/// The drawing tool being used.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Draw {
    /// The type of the line being drawn: 2, 3, 4 or 5.
    pub code: u8,
    pub points: Vec<P3>,
    /// Where the next point would go, and what it caught.
    pub hover: Option<(P3, Snap)>,
    /// The length typed for the stretch to the next point.
    pub typed: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Snap {
    Corner,
    Middle,
    Centre,
    Edge,
    Guide,
    Grid,
}

impl Draw {
    pub fn new(code: u8) -> Draw {
        Draw { code, points: Vec::new(), hover: None, typed: String::new() }
    }

    /// The typed length, once it makes a distance.
    pub fn length(&self) -> Option<f64> {
        self.typed.replace(',', ".").parse().ok().filter(|l: &f64| *l > 0.0 && l.is_finite())
    }

    pub fn needed(&self) -> usize {
        match self.code {
            2 => 2,
            3 => 3,
            _ => 4,
        }
    }

    pub fn name(&self) -> &'static str {
        match self.code {
            2 => "part.tool_line",
            3 => "part.tool_tri",
            4 => "part.tool_quad",
            _ => "part.tool_cond",
        }
    }

    /// The finished line, once every point is there.
    pub fn prim(&self, color: i32) -> Option<Prim> {
        Some(match (self.code, &self.points[..]) {
            (2, &[a, b]) => Prim::Line { color, p: [a, b] },
            (3, &[a, b, c]) => Prim::Tri { color, p: [a, b, c] },
            (4, &[a, b, c, d]) => Prim::Quad { color, p: [a, b, c, d] },
            (5, &[a, b, c, d]) => Prim::Cond { color, p: [a, b, c, d] },
            _ => return None,
        })
    }
}

/// The point the cursor stands for. `level` is the height (LDraw Y) of the plane used when nothing
/// is caught: the horizontal one when the view looks down at it, else the plane facing the camera.
pub(super) fn snap_cursor(doc: &PartDoc, hidden: &std::collections::HashSet<u64>, moving: &[Held], cam: &Camera, rect: [f32; 4], cursor: [f32; 2], level: P3, grid: f64, catch: Magnets) -> Option<(P3, Snap)> {
    let near = |s: [f32; 2]| (s[0] - cursor[0]).hypot(s[1] - cursor[1]);
    // of two points under one another (the far and near corners of a flat view) the nearer one
    let eye = cam.eye();
    let far = |p: P3| Vec3::new(p[0] as f32, -p[1] as f32, -p[2] as f32).distance(eye);
    let better = |d: f32, p: P3, best: Option<(f32, P3)>| best.is_none_or(|(b, q)| d < b - 0.75 || (d <= b + 0.75 && far(p) < far(q) - 0.01));
    let mut corner: Option<(f32, P3)> = None;
    let mut middle: Option<(f32, P3)> = None;
    let mut centre: Option<(f32, P3)> = None;
    let mut edge: Option<(f32, P3)> = None;
    let offer = |slot: &mut Option<(f32, P3)>, p: P3| {
        if let Some(s) = project(cam, rect, p) {
            if near(s) <= VERTEX_RADIUS && better(near(s), p, *slot) {
                *slot = Some((near(s), p));
            }
        }
    };
    for (id, prim) in doc.prims() {
        if hidden.contains(&id) {
            continue;
        }
        if let Prim::Ref { matrix, .. } = prim {
            if catch.piece {
                offer(&mut centre, [matrix[3], matrix[7], matrix[11]]);
            }
            continue;
        }
        let mut pts = prim.points();
        // the control points of a conditional line are not corners of the part
        if matches!(prim, Prim::Cond { .. }) {
            pts.truncate(2);
        }
        // what is being dragged would catch itself
        let held = moving.iter().find(|h| h.id == id).map_or(0, |h| h.corners);
        let screen: Vec<Option<[f32; 2]>> = pts.iter().enumerate().map(|(i, p)| project(cam, rect, *p).filter(|_| held & (1 << i) == 0)).collect();
        for (p, s) in pts.iter().zip(&screen) {
            let Some(s) = s else { continue };
            if catch.corner && near(*s) <= VERTEX_RADIUS && better(near(*s), *p, corner) {
                corner = Some((near(*s), *p));
            }
        }
        let sides = if pts.len() == 2 { 1 } else { pts.len() };
        if held == 0 {
            if catch.face && pts.len() > 2 {
                offer(&mut centre, std::array::from_fn(|k| pts.iter().map(|p| p[k]).sum::<f64>() / pts.len() as f64));
            }
            if catch.middle {
                for i in 0..sides {
                    let j = (i + 1) % pts.len();
                    offer(&mut middle, std::array::from_fn(|k| (pts[i][k] + pts[j][k]) * 0.5));
                }
            }
        }
        for i in 0..sides {
            let j = (i + 1) % pts.len();
            let (Some(a), Some(b)) = (screen[i], screen[j]) else { continue };
            let (ab, ac) = ([b[0] - a[0], b[1] - a[1]], [cursor[0] - a[0], cursor[1] - a[1]]);
            let len = ab[0] * ab[0] + ab[1] * ab[1];
            if len < 1e-6 {
                continue;
            }
            // as seen on screen: close enough for a point to be placed
            let t = ((ac[0] * ab[0] + ac[1] * ab[1]) / len).clamp(0.0, 1.0);
            let d = near([a[0] + ab[0] * t, a[1] + ab[1] * t]);
            if catch.edge && d <= EDGE_RADIUS && edge.is_none_or(|(best, _)| d < best) {
                edge = Some((d, on_edge(cam, rect, cursor, pts[i], pts[j])));
            }
        }
    }
    if let Some((_, p)) = corner {
        return Some((p, Snap::Corner));
    }
    if let Some((_, p)) = middle {
        return Some((p, Snap::Middle));
    }
    if let Some((_, p)) = centre {
        return Some((p, Snap::Centre));
    }
    if let Some((_, p)) = edge {
        return Some((p, Snap::Edge));
    }
    let ndc = ((cursor[0] - rect[0]) / rect[2] * 2.0 - 1.0, 1.0 - (cursor[1] - rect[1]) / rect[3] * 2.0);
    let (o, d) = cam.ray(ndc, rect[2] / rect[3]);
    let height = -level[1] as f32;
    let free = if d.y.abs() > 0.2 && (height - o.y) / d.y > 0.0 {
        let hit = o + d * ((height - o.y) / d.y);
        [hit.x as f64, -hit.y as f64, -hit.z as f64]
    } else {
        drag_point(cam, rect, cursor, level)?
    };
    let on = snap_point(free, grid);
    if catch.guides {
        let (level, caught) = guides::level_with(cam, rect, cursor, on, &guides::anchors(doc, hidden));
        if caught {
            return Some((level, Snap::Guide));
        }
    }
    Some((on, Snap::Grid))
}

/// The next point once held to a direction and a distance from the one before. `straight` names
/// the two axes of the plane in which the direction goes by steps of 45°; `length` is a typed one.
pub(super) fn aimed(from: P3, to: P3, kind: Snap, straight: Option<(usize, usize)>, length: Option<f64>, grid: f64) -> (P3, Snap) {
    if straight.is_none() && length.is_none() {
        return (to, kind);
    }
    let gap: P3 = std::array::from_fn(|k| to[k] - from[k]);
    let size = |v: P3| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let dir: P3 = match straight {
        Some((h, v)) => {
            let step = std::f64::consts::FRAC_PI_4;
            let angle = (gap[v].atan2(gap[h]) / step).round() * step;
            let mut d = [0.0; 3];
            (d[h], d[v]) = (angle.cos(), angle.sin());
            d.map(|x| if x.abs() < 1e-9 { 0.0 } else { x })
        }
        // no cursor to aim with: along X
        None if size(gap) < 1e-9 => [1.0, 0.0, 0.0],
        None => gap.map(|x| x / size(gap)),
    };
    let run = length.unwrap_or_else(|| (0..3).map(|k| gap[k] * dir[k]).sum::<f64>().max(0.0));
    let mut by = dir.map(|x| x * run);
    if length.is_none() && kind == Snap::Grid {
        by = snap_point(by, grid);
    }
    let at: P3 = std::array::from_fn(|k| ((from[k] + by[k]) * 1e4).round() / 1e4 + 0.0);
    // a caught point left behind is only a line to stop level with
    let caught = if size(std::array::from_fn(|k| at[k] - to[k])) < 1e-3 || length.is_some() || kind == Snap::Grid { kind } else { Snap::Guide };
    (at, if length.is_some() { Snap::Grid } else { caught })
}

/// The point of the edge `a`–`b` nearest to the ray under the cursor: found in space, as the
/// middle of an edge is not at the middle of its picture in perspective.
fn on_edge(cam: &Camera, rect: [f32; 4], cursor: [f32; 2], a: P3, b: P3) -> P3 {
    let ndc = ((cursor[0] - rect[0]) / rect[2] * 2.0 - 1.0, 1.0 - (cursor[1] - rect[1]) / rect[3] * 2.0);
    let (o, d) = cam.ray(ndc, rect[2] / rect[3]);
    let world = |p: P3| Vec3::new(p[0] as f32, -p[1] as f32, -p[2] as f32);
    let (from, along, d) = (world(a), world(b) - world(a), d.normalize());
    // the part of the edge's direction that is not along the ray
    let across = along - d * along.dot(d);
    let len = across.length_squared();
    let t = if len < 1e-9 { 0.0 } else { ((o - from).dot(across) / len).clamp(0.0, 1.0) as f64 };
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// The step of an arrow key, in the part: along the axis closest to that direction of the screen.
pub(super) fn nudge(cam: &Camera, right: i32, up: i32, step: f64) -> P3 {
    let forward = (cam.target - cam.eye()).normalize();
    let side = forward.cross(Vec3::Y).normalize();
    // looking down, "up" on screen is away from the viewer along the ground
    let away = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::Y.cross(side));
    let axis = |v: Vec3| {
        let a = v.abs();
        if a.x >= a.y && a.x >= a.z {
            Vec3::X * v.x.signum()
        } else if a.y >= a.z {
            Vec3::Y * v.y.signum()
        } else {
            Vec3::Z * v.z.signum()
        }
    };
    let screen_up = if forward.y.abs() > 0.5 { away } else { Vec3::Y };
    let world = axis(side) * right as f32 + axis(screen_up) * up as f32;
    // from the view to LDraw: Y and Z point the other way
    [world.x as f64 * step, -world.y as f64 * step + 0.0, -world.z as f64 * step + 0.0].map(|v| v + 0.0)
}

pub(super) fn translation(by: P3) -> tessera_core::math::Mat {
    [1., 0., 0., by[0], 0., 1., 0., by[1], 0., 0., 1., by[2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stretch_holds_to_a_direction_and_a_typed_length() {
        let from = [-40.0, 0.0, -20.0];
        // a cursor roughly to the right: straight along X, then 80 of it
        assert_eq!(aimed(from, [11.0, 0.0, -17.0], Snap::Grid, Some((0, 2)), None, 1.0).0, [11.0, 0.0, -20.0]);
        assert_eq!(aimed(from, [11.0, 0.0, -17.0], Snap::Grid, Some((0, 2)), Some(80.0), 1.0).0, [40.0, 0.0, -20.0]);
        // 45 degrees, and a length without holding the direction
        assert_eq!(aimed(from, [-30.0, 0.0, -11.0], Snap::Grid, Some((0, 2)), None, 1.0).0, [-30.0, 0.0, -10.0]);
        assert_eq!(aimed(from, [-37.0, 0.0, -16.0], Snap::Corner, None, Some(10.0), 1.0).0, [-34.0, 0.0, -12.0]);
    }
}
