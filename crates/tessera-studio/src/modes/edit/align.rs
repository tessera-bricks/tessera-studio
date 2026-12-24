//! The align tool (click a place of what moves, then where it goes) and the helpers drawn over the
//! view: the axes at the origin and the line to the part taken as a reference.

use super::*;
use crate::workspace::{along, Base};
use tessera_core::anchor::{Anchor, AnchorKind};

/// How close (points) the cursor must be to a corner or an edge to take it rather than a face.
const NEAR_POINT: f32 = 12.0;
const NEAR_LINE: f32 = 8.0;
/// Colours of the marks: the three axes, then where the move starts and what is under the cursor.
pub(super) const AXIS_X: u8 = 0;
pub(super) const AXIS_Y: u8 = 1;
pub(super) const AXIS_Z: u8 = 2;
pub(super) const FROM: u8 = 3;
pub(super) const UNDER: u8 = 4;
/// Added to an axis colour: chosen for the move, or left out of it.
pub(super) const BOLD: u8 = 8;
pub(super) const FADED: u8 = 16;

#[derive(Default)]
pub(super) struct AlignState {
    /// The line and the place the move starts from, once chosen.
    pub from: Option<(u64, Anchor)>,
    /// What is under the cursor.
    pub hover: Option<(u64, Anchor)>,
    /// The axes the move is held to, set by X, Y, Z; none: all three. Kept from one move to the
    /// next, until another tool is taken.
    pub axes: [bool; 3],
    /// The anchors of the line last looked at, kept while the model does not change.
    seen: Option<((u64, u64), std::rc::Rc<Vec<Anchor>>)>,
}

impl AlignState {
    pub fn reset(&mut self) {
        *self = AlignState::default();
    }
}

fn screen(d: &Data, gv: &crate::light_gizmos::GizmoView, p: [f64; 3]) -> Option<[f32; 2]> {
    let drawn = d.ws.drawn(p);
    crate::light_gizmos::project(&gv.camera, gv.rect, drawn.to_array().map(f64::from))
}

/// Looks for the place under the cursor. True when it changed.
pub(super) fn hover(d: &mut Data, l: &mut Live, ppp: f32) -> bool {
    let before = d.align.hover;
    d.align.hover = find(d, l, ppp);
    before != d.align.hover
}

fn find(d: &mut Data, l: &mut Live, ppp: f32) -> Option<(u64, Anchor)> {
    let gv = l.gizmo_view?;
    if !inside(l.view_rect, l.cursor) {
        return None;
    }
    let (o, dir) = cursor_ray(l);
    // off the part: its corners and edges can still be reached from just outside
    let id = d.ws.pick(o, dir).map(|(id, _)| id).or_else(|| d.align.hover.map(|h| h.0))?;
    let key = (id, d.ws.ed.doc.revision());
    let anchors = match &d.align.seen {
        Some((seen, anchors)) if *seen == key => anchors.clone(),
        _ => {
            let anchors = std::rc::Rc::new(d.ws.line_anchors(id));
            d.align.seen = Some((key, anchors.clone()));
            anchors
        }
    };
    let cursor = [l.cursor.x as f32, l.cursor.y as f32];
    let frame = d.ws.frame();
    let depth = |p: [f64; 3]| {
        let w = tessera_core::math::apply(&frame, p[0], p[1], p[2]);
        (0..3).map(|i| (w[i] - o[i]) * dir[i]).sum::<f64>()
    };
    // (kind of place: point, line, face), distance on screen, depth
    let mut best: Option<((u8, i32, f64), Anchor)> = None;
    for a in anchors.iter() {
        // what faces away is hidden by its own part
        let towards = (0..3).map(|i| a.dir[i] * dir[i]).sum::<f64>() < 0.05;
        let found = match a.kind {
            AnchorKind::Edge | AnchorKind::BoxEdge => {
                let [p, q] = a.ends();
                screen(d, &gv, p).zip(screen(d, &gv, q)).map(|(p, q)| (1, crate::gizmo::dist_to_segment(cursor, p, q), NEAR_LINE))
            }
            AnchorKind::Face if towards => screen(d, &gv, a.at).map(|p| (2, (p[0] - cursor[0]).hypot(p[1] - cursor[1]), f32::MAX)),
            AnchorKind::Face => None,
            AnchorKind::Stud | AnchorKind::Socket if !towards => None,
            _ => screen(d, &gv, a.at).map(|p| (0, (p[0] - cursor[0]).hypot(p[1] - cursor[1]), NEAR_POINT)),
        };
        let Some((rank, away, reach)) = found else { continue };
        if away > reach * ppp {
            continue;
        }
        let order = (rank, (away / (4.0 * ppp)) as i32, depth(a.at));
        if best.is_none_or(|(b, _)| order.0 < b.0 || (order.0 == b.0 && (order.1 < b.1 || (order.1 == b.1 && order.2 < b.2)))) {
            best = Some((order, *a));
        }
    }
    best.map(|(_, a)| (id, a))
}

/// A left click with the align tool on a place. `orient`: Alt, to turn as well.
pub(super) fn click(d: &mut Data, l: &mut Live, orient: bool) {
    let Some((id, anchor)) = d.align.hover else { return };
    match d.align.from {
        // the second click: on something that stays
        Some((_, from)) if !d.ws.is_selected(id) => {
            if d.ws.align(from, anchor, d.align.axes, orient) {
                d.status = t("me.aligned");
            } else {
                d.status = t("me.align_nothing");
            }
            (d.align.from, d.align.hover) = (None, None);
        }
        // the first, or another start on what moves
        _ => {
            if !d.ws.is_selected(id) {
                d.ws.select_only(Some(id));
            }
            d.align.from = Some((id, anchor));
            d.status = t("me.align_target");
        }
    }
    l.stale_all = true;
}

/// X, Y or Z: chooses or leaves that axis.
pub(super) fn lock(d: &mut Data, axis: usize) {
    d.align.axes[axis] = !d.align.axes[axis];
    let chosen: Vec<&str> = ["X", "Y", "Z"].into_iter().zip(d.align.axes).filter_map(|(name, on)| on.then_some(name)).collect();
    d.status = match chosen.len() {
        1 | 2 => ta("me.align_axis", &[&chosen.join(" + ")]),
        _ => t("me.align_free"),
    };
}

/// The world's axes where the move starts (at the origin before there is a start), the chosen ones
/// in bold.
fn axes_of_the_move(d: &Data, l: &Live, out: &mut ThreadOverlay, gv: &crate::light_gizmos::GizmoView) {
    let from = d.align.from.map_or([0.0; 3], |(_, a)| a.at);
    let free = d.align.axes == [false; 3];
    for (i, (end, colour, name)) in [([200.0, 0.0, 0.0], AXIS_X, "X"), ([0.0, -200.0, 0.0], AXIS_Y, "Y"), ([0.0, 0.0, 200.0], AXIS_Z, "Z")].into_iter().enumerate() {
        let to = screen(d, gv, [0, 1, 2].map(|k| from[k] + end[k]));
        let colour = if free || d.align.axes[i] { colour + if free { 0 } else { BOLD } } else { colour + FADED };
        mark(out, vec![screen(d, gv, from), to], colour);
        if let Some(p) = to {
            out.labels.push((p, name.to_string()));
        }
    }
    // which axes the move is held to, in the corner of the view
    let chosen: Vec<&str> = ["X", "Y", "Z"].into_iter().zip(d.align.axes).filter_map(|(n, on)| on.then_some(n)).collect();
    let text = if chosen.is_empty() { t("me.align_hint_free") } else { ta("me.align_hint_axes", &[&chosen.join(" ")]) };
    out.labels.push(([l.view_rect[0] + 24.0, l.view_rect[1] + 96.0], text));
}

fn mark(out: &mut ThreadOverlay, points: Vec<Option<[f32; 2]>>, colour: u8) {
    let points: Option<Vec<[f32; 2]>> = points.into_iter().collect();
    if let Some(points) = points {
        out.marks.push((points, colour));
    }
}

/// The marks of the align tool, of the origin axes and of the reference, in physical pixels.
pub(super) fn overlay(d: &Data, l: &Live, out: &mut ThreadOverlay) {
    let Some(gv) = l.gizmo_view else { return };
    let at = |p: [f64; 3]| screen(d, &gv, p);
    // the axes of the file being edited: Y is drawn upwards
    if d.axes {
        for (end, colour, name) in [([160.0, 0.0, 0.0], AXIS_X, "X"), ([0.0, -160.0, 0.0], AXIS_Y, "Y"), ([0.0, 0.0, 160.0], AXIS_Z, "Z")] {
            mark(out, vec![at([0.0; 3]), at(end)], colour);
            if let Some(p) = at(end) {
                out.labels.push((p, name.to_string()));
            }
        }
        if let Some(p) = at([0.0; 3]) {
            out.labels.push((p, "0".to_string()));
        }
    }
    if let Some(reference) = d.ws.reference_line() {
        let frame = d.ws.base(Base::Reference);
        let here = |x: f64, y: f64, z: f64| at(tessera_core::math::apply(&frame, x, y, z));
        for (end, colour) in [([40.0, 0.0, 0.0], AXIS_X), ([0.0, -40.0, 0.0], AXIS_Y), ([0.0, 0.0, 40.0], AXIS_Z)] {
            mark(out, vec![here(0.0, 0.0, 0.0), here(end[0], end[1], end[2])], colour);
        }
        // how far the selected part is from it
        let other = d.ws.primary().filter(|&id| id != reference.id).and_then(|id| d.ws.ed.doc.get(id));
        if let (Some(p), Some([x, y, z])) = (other, d.ws.position_from(Base::Reference)) {
            let (a, b) = (here(0.0, 0.0, 0.0), at([p.matrix[3], p.matrix[7], p.matrix[11]]));
            mark(out, vec![a, b], UNDER);
            if let Some((a, b)) = a.zip(b) {
                out.labels.push(([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], format!("X {x} · Y {y} · Z {z}")));
            }
        }
    }
    if d.tool != Tool::Align {
        return;
    }
    axes_of_the_move(d, l, out, &gv);
    let place = |out: &mut ThreadOverlay, a: &Anchor, colour: u8| match a.kind {
        AnchorKind::Edge | AnchorKind::BoxEdge => {
            let [p, q] = a.ends();
            mark(out, vec![at(p), at(q)], colour);
        }
        _ => mark(out, vec![at(a.at)], colour),
    };
    if let Some((_, from)) = &d.align.from {
        place(out, from, FROM);
    }
    if let Some((_, under)) = &d.align.hover {
        place(out, under, UNDER);
    }
    // where the click would take the start
    if let (Some((_, from)), Some((id, under))) = (&d.align.from, &d.align.hover) {
        if !d.ws.is_selected(*id) {
            let delta = along(tessera_core::anchor::bring(from, under), d.align.axes);
            let end = [0, 1, 2].map(|i| from.at[i] + delta[i]);
            mark(out, vec![at(from.at), at(end)], UNDER);
            if let Some(p) = at(end) {
                let n = delta.map(|v| (v * 10.0).round() / 10.0 + 0.0);
                out.labels.push((p, format!("ΔX {} · ΔY {} · ΔZ {}", n[0], n[1], n[2])));
            }
        }
    }
}
