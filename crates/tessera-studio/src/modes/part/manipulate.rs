//! Moving, turning, scaling and mirroring the selection. Arrows and rings are the gizmo of the model
//! editor (rings step by 15 degrees, Shift: freely); the scale handles are squares of their own.

use super::*;
use tessera_core::partedit::drag::{self, Held};
use crate::light_gizmos::GizmoView;
use crate::part_gizmo::PartMove;
use glam::Vec3;
use tessera_core::partedit::edit::Edit;

/// A point of the part in the world as drawn (Y up).
pub(super) fn world(p: P3) -> Vec3 {
    Vec3::new(p[0] as f32, -p[1] as f32, -p[2] as f32)
}

pub(super) fn gizmo_view(camera: Camera, rect: [f32; 4]) -> GizmoView {
    // the arrows and rings are sized on screen: the model's own measures play no part
    GizmoView { camera, rect, ctx: tessera_stage::ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 } }
}

/// Where the gizmo stands: the corner picked, else the middle of the box of what is selected.
pub(super) fn pivot(doc: &PartDoc, ids: &[u64], vertex: Option<usize>) -> Option<P3> {
    if let (Some(i), [id]) = (vertex, ids) {
        return doc.get(*id).and_then(|p| p.points().get(i).copied());
    }
    let mut points = ids.iter().filter_map(|&id| doc.get(id)).flat_map(|p| p.points());
    let first = points.next()?;
    let (lo, hi) = points.fold((first, first), |(lo, hi), p| (std::array::from_fn(|k| lo[k].min(p[k])), std::array::from_fn(|k| hi[k].max(p[k]))));
    Some(std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0))
}

/// The matrix of a drag of the gizmo, in the part: `grid` snaps the slides, `at` is where turns turn.
pub(super) fn matrix(drag: PartMove, at: P3, grid: f64) -> tessera_core::math::Mat {
    match drag {
        PartMove::Slide { axis, delta } => {
            // the world's up and depth point the other way in LDraw
            let along = snap_point([delta, 0.0, 0.0], grid)[0];
            let mut by = [0.0; 3];
            by[axis] = if axis == 0 { along } else { -along };
            drawing::translation(by)
        }
        PartMove::Turn { axis, degrees } => {
            let angle = if axis == 0 { degrees } else { -degrees }.to_radians();
            let (s, c) = angle.sin_cos();
            let r = match axis {
                0 => [[1., 0., 0.], [0., c, -s], [0., s, c]],
                1 => [[c, 0., s], [0., 1., 0.], [-s, 0., c]],
                _ => [[c, -s, 0.], [s, c, 0.], [0., 0., 1.]],
            };
            // about `at`: turn, then put the centre back where it was
            let t: P3 = std::array::from_fn(|i| at[i] - (0..3).map(|k| r[i][k] * at[k]).sum::<f64>());
            [r[0][0], r[0][1], r[0][2], t[0], r[1][0], r[1][1], r[1][2], t[1], r[2][0], r[2][1], r[2][2], t[2]]
        }
    }
}

/// Without the dust of the sines: the decimals LDraw files carry.
fn tidy(v: f64) -> f64 {
    (v * 1e4).round() / 1e4 + 0.0
}

fn moved(prim: &Prim, m: &tessera_core::math::Mat, only: Option<usize>) -> Prim {
    let mut out = prim.clone();
    let to = |q: P3| tessera_core::math::apply(m, q[0], q[1], q[2]).map(tidy);
    match &mut out {
        Prim::Ref { matrix, .. } => *matrix = tessera_core::math::mul(m, matrix).map(tidy),
        Prim::Line { p, .. } => points(p, to, only),
        Prim::Tri { p, .. } => points(p, to, only),
        Prim::Quad { p, .. } => points(p, to, only),
        Prim::Cond { p, .. } => points(p, to, only),
    }
    out
}

fn points(p: &mut [P3], to: impl Fn(P3) -> P3, only: Option<usize>) {
    for (i, q) in p.iter_mut().enumerate() {
        if only.is_none_or(|o| o == i) {
            *q = to(*q);
        }
    }
}

/// What is held, as it was when the drag began, moved by `m`.
pub(super) fn edit(held: &[Held], m: &tessera_core::math::Mat) -> Edit {
    drag::edit(held, |q| tessera_core::math::apply(m, q[0], q[1], q[2]).map(tidy), |r| tessera_core::math::mul(m, r).map(tidy))
}

/// What the status bar says of the drag.
pub(super) fn readout(drag: PartMove, grid: f64) -> String {
    let name = |axis: usize| ["X", "Y", "Z"][axis];
    match drag {
        PartMove::Slide { axis, delta } => format!("{} {:+}", name(axis), snap_point([delta, 0.0, 0.0], grid)[0]),
        PartMove::Turn { axis, degrees } => format!("{} {degrees:+}°", name(axis)),
    }
}

/// Which manipulating tool is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Manip {
    Move,
    Rotate,
    Scale,
}

/// How far from the centre the scale handles stand, in pixels.
const REACH: f32 = 90.0;

/// The squares of the scale gizmo on screen: one per axis the view can show, then the uniform one
/// (`None`) on the diagonal.
pub(super) fn handles(cam: &Camera, rect: [f32; 4], at: P3) -> Vec<(Option<usize>, [f32; 2])> {
    let Some(c) = project(cam, rect, at) else { return Vec::new() };
    // a step small against the distance, so that the direction is the one seen at the centre
    let step = (cam.distance * (cam.fov * 0.5).tan() * 0.1) as f64;
    let mut out: Vec<(Option<usize>, [f32; 2])> = (0..3)
        .filter_map(|axis| {
            let mut to = at;
            to[axis] += if axis == 0 { step } else { -step };
            let p = project(cam, rect, to)?;
            let (dx, dy) = (p[0] - c[0], p[1] - c[1]);
            let len = dx.hypot(dy);
            // pointing at the viewer: nothing to pull
            (len > rect[3] * 0.012).then(|| (Some(axis), [c[0] + dx / len * REACH, c[1] + dy / len * REACH]))
        })
        .collect();
    out.push((None, [c[0] + REACH * 0.6, c[1] - REACH * 0.6]));
    out
}

/// The factors a drag of a handle stands for: from the centre, how much further than at the press.
/// By tenths (`fine`: hundredths), never below a tenth.
pub(super) fn factors(axis: Option<usize>, centre: [f32; 2], press: [f32; 2], cursor: [f32; 2], fine: bool) -> [f64; 3] {
    let from = [press[0] - centre[0], press[1] - centre[1]];
    let to = [cursor[0] - centre[0], cursor[1] - centre[1]];
    let len = from[0].hypot(from[1]).max(1.0);
    let ratio = match axis {
        // along the handle only
        Some(_) => (to[0] * from[0] + to[1] * from[1]) / (len * len),
        None => to[0].hypot(to[1]) / len,
    };
    let step = if fine { 100.0 } else { 10.0 };
    let f = ((ratio as f64 * step).round() / step).max(0.1);
    std::array::from_fn(|k| if axis.is_none_or(|a| a == k) { f } else { 1.0 })
}

/// Scaling by `f` about `at` (a factor of -1 mirrors).
pub(super) fn scaling(f: [f64; 3], at: P3) -> tessera_core::math::Mat {
    [f[0], 0., 0., at[0] * (1. - f[0]), 0., f[1], 0., at[1] * (1. - f[1]), 0., 0., f[2], at[2] * (1. - f[2])]
}

/// `prim` seen in a mirror across the plane through `at` that faces `axis`. A face has its corners
/// taken the other way round, so that its front stays outside.
pub(super) fn mirrored(prim: &Prim, axis: usize, at: P3) -> Prim {
    let f = std::array::from_fn(|k| if k == axis { -1.0 } else { 1.0 });
    let mut out = moved(prim, &scaling(f, at), None);
    match &mut out {
        Prim::Tri { p, .. } => p.swap(1, 2),
        Prim::Quad { p, .. } => p.swap(1, 3),
        _ => {}
    }
    out
}

/// The squares and their stems.
pub(super) fn draw_handles(painter: &egui::Painter, ppp: f32, cam: &Camera, rect: [f32; 4], at: P3) {
    let pt = |s: [f32; 2]| egui::pos2(s[0] / ppp, s[1] / ppp);
    let Some(c) = project(cam, rect, at).map(pt) else { return };
    let colours = [egui::Color32::from_rgb(235, 80, 80), egui::Color32::from_rgb(90, 210, 100), egui::Color32::from_rgb(80, 130, 240)];
    for (axis, s) in handles(cam, rect, at) {
        let (s, colour) = (pt(s), axis.map_or(egui::Color32::WHITE, |a| colours[a]));
        painter.line_segment([c, s], egui::Stroke::new(if axis.is_some() { 2.2 } else { 1.0 }, colour));
        painter.rect_filled(egui::Rect::from_center_size(s, egui::vec2(11.0, 11.0)), 2.0, colour);
        if let Some(a) = axis {
            painter.text(s + (s - c).normalized() * 14.0, egui::Align2::CENTER_CENTER, ["X", "Y", "Z"][a], egui::FontId::proportional(12.0), colour);
        }
    }
    painter.text(c + egui::vec2(12.0, 14.0), egui::Align2::LEFT_CENTER, t("part.scale"), egui::FontId::proportional(12.0), egui::Color32::WHITE);
}
