//! What the surfaces hide. A corner or a line behind them is neither shown nor taken by a click.

use super::*;
use std::collections::{HashMap, HashSet};

/// Side, in pixels, of the screen squares that sort the triangles.
const CELL: f32 = 24.0;
/// A point this close behind a surface (LDraw units) lies on it.
const ON_IT: f32 = 0.1;

/// The triangles of the part and of what its sub-files draw.
pub(super) fn surfaces(doc: &PartDoc, hidden: &HashSet<u64>, drawn: &HashMap<u64, picking::Drawn>) -> Vec<[P3; 3]> {
    let mut out = Vec::new();
    for (id, prim) in doc.prims().filter(|(id, _)| !hidden.contains(id)) {
        match prim {
            Prim::Tri { p, .. } => out.push(*p),
            Prim::Quad { p, .. } => out.extend([[p[0], p[1], p[2]], [p[0], p[2], p[3]]]),
            Prim::Ref { .. } => out.extend(drawn.get(&id).iter().flat_map(|d| d.tris.iter().copied())),
            Prim::Line { .. } | Prim::Cond { .. } => {}
        }
    }
    out
}

/// A view of the surfaces. Without any (a wireframe), everything shows.
pub(super) struct Occlusion {
    view: Mat4,
    rect: [f32; 4],
    columns: usize,
    /// Each corner as (x, y on screen, 1 / depth).
    tris: Vec<[[f32; 3]; 3]>,
    cells: Vec<Vec<u32>>,
}

impl Occlusion {
    pub(super) fn new(cam: &Camera, rect: [f32; 4], surfaces: &[[P3; 3]]) -> Occlusion {
        let columns = (rect[2] / CELL).ceil().max(1.0) as usize;
        let rows = (rect[3] / CELL).ceil().max(1.0) as usize;
        let mut out = Occlusion { view: cam.view_proj(rect[2] / rect[3]), rect, columns, tris: Vec::new(), cells: vec![Vec::new(); columns * rows] };
        for t in surfaces {
            // one that passes behind the eye is left out
            let [Some(a), Some(b), Some(c)] = t.map(|p| out.corner(p)) else { continue };
            let span = |axis: usize, count: usize| {
                let (low, high) = (a[axis].min(b[axis]).min(c[axis]), a[axis].max(b[axis]).max(c[axis]));
                let at = |v: f32| ((v - rect[axis]) / CELL).floor();
                (at(high) >= 0.0 && at(low) < count as f32).then(|| at(low).max(0.0) as usize..=(at(high) as usize).min(count - 1))
            };
            let (Some(xs), Some(ys)) = (span(0, columns), span(1, rows)) else { continue };
            let index = out.tris.len() as u32;
            out.tris.push([a, b, c]);
            for y in ys {
                for x in xs.clone() {
                    out.cells[y * columns + x].push(index);
                }
            }
        }
        out
    }

    fn corner(&self, p: P3) -> Option<[f32; 3]> {
        let v = self.view * Vec4::new(p[0] as f32, -p[1] as f32, -p[2] as f32, 1.0);
        let r = self.rect;
        (v.w > 1e-6).then(|| [r[0] + (v.x / v.w * 0.5 + 0.5) * r[2], r[1] + (0.5 - v.y / v.w * 0.5) * r[3], 1.0 / v.w])
    }

    /// No surface stands between the eye and `p`.
    pub(super) fn shows(&self, p: P3) -> bool {
        let Some([x, y, near]) = self.corner(p) else { return true };
        let (column, row) = (((x - self.rect[0]) / CELL).floor(), ((y - self.rect[1]) / CELL).floor());
        if column < 0.0 || row < 0.0 || column >= self.columns as f32 {
            return true;
        }
        let Some(cell) = self.cells.get(row as usize * self.columns + column as usize) else { return true };
        let depth = 1.0 / near;
        !cell.iter().any(|i| {
            let [a, b, c] = self.tris[*i as usize];
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            // seen edge-on, it hides nothing
            if area.abs() < 1e-3 {
                return false;
            }
            let v = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / area;
            let w = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / area;
            let u = 1.0 - v - w;
            u >= -1e-4 && v >= -1e-4 && w >= -1e-4 && 1.0 / (u * a[2] + v * b[2] + w * c[2]) < depth - ON_IT
        })
    }

    /// Whether what is seen at screen point `at` of the segment `a`-`b` shows.
    pub(super) fn shows_along(&self, a: P3, b: P3, at: [f32; 2]) -> bool {
        let (Some(sa), Some(sb)) = (self.corner(a), self.corner(b)) else { return true };
        let (along, ap) = ([sb[0] - sa[0], sb[1] - sa[1]], [at[0] - sa[0], at[1] - sa[1]]);
        let length = along[0] * along[0] + along[1] * along[1];
        let s = if length < 1e-9 { 0.0 } else { ((ap[0] * along[0] + ap[1] * along[1]) / length).clamp(0.0, 1.0) };
        // a share of the screen is not the same share of the segment
        let t = f64::from(s * sb[2] / ((1.0 - s) * sa[2] + s * sb[2]));
        self.shows(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
    }
}
