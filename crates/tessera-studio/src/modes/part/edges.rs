//! Several edges picked at once, sides of faces or edge lines, and the arrow of their extrusion.

use super::*;
use std::collections::HashSet;

fn same(a: P3, b: P3) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 1e-3)
}

fn matches(a: Edge, b: Edge) -> bool {
    (same(a[0], b[0]) && same(a[1], b[1])) || (same(a[0], b[1]) && same(a[1], b[0]))
}

pub(super) fn has(edges: &[Edge], edge: Edge) -> bool {
    edges.iter().any(|e| matches(*e, edge))
}

pub(super) fn add(edges: &mut Vec<Edge>, more: impl IntoIterator<Item = Edge>) {
    for e in more {
        if !has(edges, e) {
            edges.push(e);
        }
    }
}

pub(super) fn toggle(edges: &mut Vec<Edge>, edge: Edge) {
    match edges.iter().position(|e| matches(*e, edge)) {
        Some(i) => {
            edges.remove(i);
        }
        None => edges.push(edge),
    }
}

/// The edge a click took: a side of a face, or an edge line.
pub(super) fn of_hit(doc: &PartDoc, hit: Hit) -> Option<Edge> {
    match hit {
        Hit::Side(id, i) => {
            let p = doc.get(id)?.points();
            Some([p[i % p.len()], p[(i + 1) % p.len()]])
        }
        Hit::Prim(id) => match doc.get(id)? {
            Prim::Line { p, .. } => Some(*p),
            Prim::Cond { p, .. } => Some([p[0], p[1]]),
            _ => None,
        },
        Hit::Vertex(..) => None,
    }
}

/// The sides and edge lines of a line, with the bits of the corners at their ends.
fn sides(prim: &Prim) -> Vec<(Edge, usize, usize)> {
    let p = prim.points();
    match prim {
        Prim::Line { .. } | Prim::Cond { .. } => vec![([p[0], p[1]], 0, 1)],
        Prim::Tri { .. } | Prim::Quad { .. } => (0..p.len()).map(|i| ([p[i], p[(i + 1) % p.len()]], i, (i + 1) % p.len())).collect(),
        Prim::Ref { .. } => Vec::new(),
    }
}

/// The edges wholly inside a screen rectangle.
pub(super) fn inside(doc: &PartDoc, cam: &Camera, rect: [f32; 4], r: [f32; 4], hidden: &HashSet<u64>) -> Vec<Edge> {
    let (x0, x1, y0, y1) = (r[0].min(r[2]), r[0].max(r[2]), r[1].min(r[3]), r[1].max(r[3]));
    let within = |q: P3| project(cam, rect, q).is_some_and(|s| s[0] >= x0 && s[0] <= x1 && s[1] >= y0 && s[1] <= y1);
    let mut out = Vec::new();
    for (_, prim) in doc.prims().filter(|(id, _)| !hidden.contains(id)) {
        add(&mut out, sides(prim).into_iter().map(|s| s.0).filter(|e| within(e[0]) && within(e[1])));
    }
    out
}

/// The corners that carry the edges, one line for each: what a drag takes (linked corners follow).
pub(super) fn corners_of(doc: &PartDoc, edges: &[Edge]) -> Vec<(u64, Corners)> {
    let mut out: Vec<(u64, Corners)> = Vec::new();
    for edge in edges {
        let found = doc.prims().find_map(|(id, prim)| sides(prim).into_iter().find(|s| matches(s.0, *edge)).map(|s| (id, 1 << s.1 | 1 << s.2)));
        if let Some((id, bits)) = found {
            match out.iter_mut().find(|(i, _)| *i == id) {
                Some((_, c)) => *c |= bits,
                None => out.push((id, bits)),
            }
        }
    }
    out
}

/// Whether the part still has this edge.
fn exists(doc: &PartDoc, edge: Edge) -> bool {
    doc.prims().any(|(_, prim)| sides(prim).iter().any(|s| matches(s.0, edge)))
}

fn middle(e: Edge) -> P3 {
    std::array::from_fn(|k| (e[0][k] + e[1][k]) / 2.0)
}

impl Data {
    /// The edges gone from the part are forgotten, and the extrusion tool works on those picked;
    /// with none, on the side or the edge lines of the selection.
    pub(super) fn sync_extrusion(&mut self) {
        let doc = &self.ed.doc;
        self.edges.retain(|e| exists(doc, *e));
        if !matches!(self.tool.as_ref().map(|t| &t.op), Some(ops::Op::Extrude(_))) {
            return;
        }
        if self.edges.is_empty() {
            let side = self.side.zip(self.selected).and_then(|(i, id)| of_hit(doc, Hit::Side(id, i)));
            let lines = self.selected.into_iter().chain(self.also.iter().copied()).filter_map(|id| match doc.get(id) {
                Some(Prim::Line { p, .. }) => Some(*p),
                _ => None,
            });
            let found: Vec<Edge> = side.into_iter().chain(lines).collect();
            if !found.is_empty() {
                self.edges = found;
                (self.selected, self.side, self.vertex) = (None, None, None);
                self.also.clear();
            }
        }
        if let Some(ops::Op::Extrude(x)) = self.tool.as_mut().map(|t| &mut t.op) {
            x.edges.clone_from(&self.edges);
        }
    }

    /// The arrow of the extrusion under way: from the middle of its first edge to where it goes,
    /// and the distance.
    pub(super) fn extrusion_arrow(&self) -> Option<(P3, P3, f64)> {
        match self.tool.as_ref().map(|t| &t.op) {
            Some(ops::Op::Extrude(x)) => arrow(&self.ed.doc, x),
            _ => None,
        }
    }
}

fn apart(a: P3, b: P3) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum()
}

fn arrow(doc: &PartDoc, x: &tessera_core::partedit::ops::ExtrudeParams) -> Option<(P3, P3, f64)> {
    // the first edge that sweeps something carries the arrow
    let end = *extruded_edges(doc, x).first()?;
    let from = x.edges.iter().min_by(|a, b| apart(middle(**a), middle(end)).total_cmp(&apart(middle(**b), middle(end))))?;
    Some((middle(*from), middle(end), x.distance))
}

const AMBER: egui::Color32 = egui::Color32::from_rgb(255, 179, 0);
const GREEN: egui::Color32 = egui::Color32::from_rgb(30, 130, 55);

/// The picked edges, and the arrow of the extrusion with its distance.
pub(super) fn paint(painter: &egui::Painter, p: &Panels, cam: &Camera, px: [f32; 4], ppp: f32) {
    let at = |q: P3| project(cam, px, q).map(|s| egui::pos2(s[0] / ppp, s[1] / ppp));
    for e in p.edges {
        if let (Some(a), Some(b)) = (at(e[0]), at(e[1])) {
            painter.line_segment([a, b], egui::Stroke::new(4.0, AMBER));
            painter.circle_filled(a, 4.0, AMBER);
            painter.circle_filled(b, 4.0, AMBER);
        }
    }
    let Some(ops::Op::Extrude(x)) = p.tool.as_ref().map(|t| &t.op) else { return };
    let Some((base, tip, distance)) = arrow(p.doc, x) else { return };
    let (Some(a), Some(b)) = (at(base), at(tip)) else { return };
    let stroke = egui::Stroke::new(2.6, GREEN);
    painter.line_segment([a, b], stroke);
    let back = (a - b).normalized();
    for turn in [0.5f32, -0.5] {
        let (sin, cos) = turn.sin_cos();
        painter.line_segment([b, b + egui::vec2(back.x * cos - back.y * sin, back.x * sin + back.y * cos) * 12.0], stroke);
    }
    painter.circle_filled(b, 5.0, GREEN);
    let text = painter.layout_no_wrap(format!("{} LDU", (distance.abs() * 100.0).round() / 100.0), egui::FontId::proportional(12.0), egui::Color32::WHITE);
    let r = egui::Rect::from_min_size(b + egui::vec2(10.0, -10.0), text.size() + egui::vec2(12.0, 6.0));
    painter.rect_filled(r, 5.0, egui::Color32::from_black_alpha(200));
    painter.galley(r.min + egui::vec2(6.0, 3.0), text, egui::Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_told_apart_whichever_way_round() {
        let e = [[0.0; 3], [10.0, 0.0, 0.0]];
        let mut picked = vec![e];
        add(&mut picked, [[e[1], e[0]]]);
        assert_eq!(picked.len(), 1);
        toggle(&mut picked, [e[1], e[0]]);
        assert!(picked.is_empty());
    }
}
