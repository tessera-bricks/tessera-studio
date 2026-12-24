//! The gizmo of a part in the model editor: three arrows (slide along X, up, Z) or three rings (turn
//! about X, up, Z), drawn on the selected part and grabbed with the mouse.
//!
//! Like the gizmos of lights and cameras it works on plain coordinates (the world as drawn: Y up),
//! so the tests need no window. It only *measures* the drag: how far along the axis, how many quarter
//! turns. The editor applies that to the part as it was when the drag began, which keeps a drag
//! exact (the part follows the cursor, not the sum of rounded steps) and one undo step.

use crate::gizmo::{arr, arrow_len, axis_param, cursor_ray, dist_to_segment, ring_points, ring_vec, Axis, Mode};
use crate::i18n::t;
use crate::light_gizmos::{self as lg, GizmoView};
use glam::Vec3;

/// Pixels the cursor may be from a ring to grab it.
const GRAB: f32 = 14.0;
/// Pixels the cursor may be from the tip of an arrow to grab it: the tip, never the shaft, which lies over the
/// part. Over the body of the part it must be right on it: the part comes first.
const TIP: f32 = 12.0;
const TIP_OVER_BODY: f32 = 7.0;

/// What a drag asks of the part, measured from where it began.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PartMove {
    /// Slide along a world axis (0 = X, 1 = up, 2 = Z) by this many world units.
    Slide { axis: usize, delta: f64 },
    /// Turn about a world axis by this many degrees, a multiple of [`PartGizmo::step`] (positive:
    /// counter-clockwise seen from the positive end of the axis).
    Turn { axis: usize, degrees: f64 },
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    /// Where on the axis the arrow was grabbed.
    Arrow(f32),
    /// The direction, from the centre, of the grab.
    Ring(Vec3),
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    axis: Axis,
    kind: Kind,
    start: Vec3,
}

/// The state of the gizmo of the selected part: arrows or rings, and the drag in progress.
#[derive(Debug, Default)]
pub struct PartGizmo {
    pub mode: Mode,
    /// The angle a ring snaps to, in degrees (0: 90).
    pub step: f64,
    drag: Option<Drag>,
    /// The arrow or ring under the cursor: drawn thicker, to show it can be grabbed.
    hover: Option<Axis>,
    /// How long the arrows and rings are, as a part of their usual length: a small part gets small handles.
    /// Zero: not set yet, the usual length.
    pub scale: f32,
    /// The cursor is over the body of the selected part (the caller says it before a hover or a press).
    pub over_body: bool,
}

fn index(axis: Axis) -> usize {
    match axis {
        Axis::X => 0,
        Axis::Y => 1,
        Axis::Z => 2,
    }
}

/// How far the rings and arrows reach from the part's centre, in world units.
fn reach(view: &GizmoView, centre: Vec3, scale: f32) -> f32 {
    arrow_len(view, centre) * if scale > 0.0 { scale } else { 1.0 }
}

impl PartGizmo {
    /// Sizes the handles to the part: about its own size, never longer than usual nor shorter than a third of it.
    /// `extent` is the part's diagonal, in world units.
    pub fn size_for(&mut self, view: &GizmoView, centre: Vec3, extent: f32) {
        self.scale = (extent * 0.6 / arrow_len(view, centre).max(1e-3)).clamp(0.35, 1.0);
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Switches between arrows and rings.
    pub fn toggle(&mut self) {
        self.mode = if self.mode == Mode::Move { Mode::Rotate } else { Mode::Move };
    }

    /// The cursor moved with no button down; returns whether what it is over changed.
    pub fn hover(&mut self, view: &GizmoView, centre: Option<Vec3>, cursor: [f32; 2]) -> bool {
        let now = centre.and_then(|c| self.pick(view, c, cursor));
        std::mem::replace(&mut self.hover, now) != now
    }

    /// The arrow or ring under `cursor`.
    fn pick(&self, view: &GizmoView, centre: Vec3, cursor: [f32; 2]) -> Option<Axis> {
        let screen = |p: Vec3| lg::project(&view.camera, view.rect, arr(p));
        let mut best: Option<(Axis, f32)> = None;
        for axis in Axis::ALL {
            let d = match self.mode {
                // by the tip only: the shaft lies over the part, a press there is for the part itself
                Mode::Move => match screen(centre + axis.vec() * reach(view, centre, self.scale)) {
                    Some(tip) => {
                        let d = (tip[0] - cursor[0]).hypot(tip[1] - cursor[1]);
                        if d <= if self.over_body { TIP_OVER_BODY } else { TIP } { d } else { f32::MAX }
                    }
                    None => continue,
                },
                Mode::Rotate => {
                    let pts: Vec<Option<[f32; 2]>> = ring_points(centre, axis_of(axis), reach(view, centre, self.scale)).into_iter().map(screen).collect();
                    pts.windows(2).filter_map(|w| Some(dist_to_segment(cursor, w[0]?, w[1]?))).fold(f32::MAX, f32::min)
                }
            };
            if d < f32::MAX && (self.mode == Mode::Move || d <= GRAB) && best.is_none_or(|(_, b)| d < b) {
                best = Some((axis, d));
            }
        }
        best.map(|(a, _)| a)
    }

    /// A press at `cursor` with the part's centre at `centre` (world). Returns whether an arrow or a
    /// ring took it; otherwise the caller handles the click as usual.
    pub fn press(&mut self, view: &GizmoView, centre: Vec3, cursor: [f32; 2]) -> bool {
        let Some(axis) = self.pick(view, centre, cursor) else { return false };
        let (o, d) = cursor_ray(view, cursor);
        let kind = match self.mode {
            Mode::Move => axis_param(o, d, centre, axis.vec()).map(Kind::Arrow),
            Mode::Rotate => ring_vec(o, d, centre, axis.vec()).map(Kind::Ring),
        };
        match kind {
            Some(kind) => {
                self.drag = Some(Drag { axis, kind, start: centre });
                true
            }
            None => false,
        }
    }

    /// The cursor moved during a drag: what the part should be, measured from where the drag began.
    pub fn drag_to(&mut self, view: &GizmoView, cursor: [f32; 2]) -> Option<PartMove> {
        let drag = self.drag?;
        let (o, d) = cursor_ray(view, cursor);
        match drag.kind {
            Kind::Arrow(t0) => {
                let t = axis_param(o, d, drag.start, drag.axis.vec())?;
                Some(PartMove::Slide { axis: index(drag.axis), delta: (t - t0) as f64 })
            }
            Kind::Ring(v0) => {
                let v = ring_vec(o, d, drag.start, drag.axis.vec())?;
                let angle = drag.axis.vec().dot(v0.cross(v)).atan2(v0.dot(v));
                let step = if self.step > 0.0 { self.step } else { 90.0 };
                Some(PartMove::Turn { axis: index(drag.axis), degrees: (angle.to_degrees() as f64 / step).round() * step })
            }
        }
    }

    pub fn release(&mut self) {
        self.drag = None;
    }
}

fn axis_of(a: Axis) -> Axis {
    a
}

/// Draws the arrows or the rings on the part at `centre`.
pub fn draw(painter: &egui::Painter, ppp: f32, view: &GizmoView, centre: Vec3, gizmo: &PartGizmo) {
    let pt = |p: Vec3| lg::project(&view.camera, view.rect, arr(p)).map(|s| egui::pos2(s[0] / ppp, s[1] / ppp));
    let active = gizmo.drag.map(|d| d.axis).or(gizmo.hover);
    for axis in Axis::ALL {
        let stroke = egui::Stroke::new(if active == Some(axis) { 4.5 } else { 2.2 }, axis.color());
        match gizmo.mode {
            Mode::Move => {
                let tip = centre + axis.vec() * reach(view, centre, gizmo.scale);
                let (Some(s), Some(t)) = (pt(centre), pt(tip)) else { continue };
                painter.line_segment([s, t], stroke);
                let dir = (t - s).normalized();
                let side = egui::vec2(-dir.y, dir.x) * 5.0;
                painter.add(egui::Shape::convex_polygon(vec![t + dir * 9.0, t + side, t - side], axis.color(), egui::Stroke::NONE));
                painter.text(t + dir * 18.0, egui::Align2::CENTER_CENTER, axis.name(), egui::FontId::proportional(12.0), axis.color());
            }
            Mode::Rotate => {
                let pts: Vec<egui::Pos2> = ring_points(centre, axis, reach(view, centre, gizmo.scale)).into_iter().filter_map(pt).collect();
                if pts.len() > 2 {
                    painter.add(egui::Shape::line(pts, stroke));
                }
            }
        }
    }
    if let Some(s) = pt(centre) {
        let text = t(match gizmo.mode {
            Mode::Move => "gizmo.move",
            Mode::Rotate => "gizmo.rotate",
        });
        painter.text(s + egui::vec2(12.0, -14.0), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(12.0), egui::Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_render::Camera;
    use tessera_stage::ModelContext;

    fn view() -> GizmoView {
        let mut cam = Camera::fit(Vec3::new(0.0, 0.0, 0.0), 100.0);
        cam.yaw = 0.6;
        cam.pitch = 0.4;
        cam.distance = 3000.0;
        GizmoView { camera: cam, rect: [0.0, 0.0, 1000.0, 700.0], ctx: ModelContext { center: [0.0, 0.0, 0.0], radius: 100.0, ground_y: 0.0 } }
    }

    fn at(v: &GizmoView, p: Vec3) -> [f32; 2] {
        lg::project(&v.camera, v.rect, arr(p)).unwrap()
    }

    #[test]
    fn grabbing_an_arrow_and_dragging_along_its_axis_slides_by_the_distance_moved() {
        let v = view();
        let centre = Vec3::ZERO;
        let mut g = PartGizmo::default();
        let len = reach(&v, centre, 0.0);
        // Grab the X arrow by its tip (not by the shaft), drag further along.
        let grab = at(&v, Vec3::X * len);
        assert!(g.press(&v, centre, grab));
        assert!(g.is_dragging());
        let moved = g.drag_to(&v, at(&v, Vec3::X * (len + 40.0))).unwrap();
        match moved {
            PartMove::Slide { axis, delta } => {
                assert_eq!(axis, 0);
                assert!((delta - 40.0).abs() < 0.5, "{delta}");
            }
            other => panic!("{other:?}"),
        }
        g.release();
        assert!(!g.is_dragging());
        // The shaft lies over the part: a press there is the part's.
        assert!(!g.press(&v, centre, at(&v, Vec3::X * (len * 0.5))));
        // Nothing near the arrows: not taken.
        assert!(!g.press(&v, centre, [3.0, 3.0]));
    }

    #[test]
    fn dragging_a_ring_turns_in_quarters_and_sign_follows_the_direction() {
        let v = view();
        let centre = Vec3::ZERO;
        let mut g = PartGizmo { mode: Mode::Rotate, ..Default::default() };
        let r = reach(&v, centre, 0.0);
        // The up ring: points on the circle about Y are (cos, 0, sin) * r.
        let on = |a: f32| Vec3::new(a.cos(), 0.0, a.sin()) * r;
        assert!(g.press(&v, centre, at(&v, on(0.0))));
        // A small movement is no quarter turn yet.
        let small = g.drag_to(&v, at(&v, on(0.3))).unwrap();
        assert_eq!(small, PartMove::Turn { axis: 1, degrees: 0.0 });
        // About a quarter further: one turn, in the sense of the angle about +Y (x toward -z for +).
        let q = g.drag_to(&v, at(&v, on(-std::f32::consts::FRAC_PI_2))).unwrap();
        assert_eq!(q, PartMove::Turn { axis: 1, degrees: 90.0 });
        let back = g.drag_to(&v, at(&v, on(std::f32::consts::FRAC_PI_2))).unwrap();
        assert_eq!(back, PartMove::Turn { axis: 1, degrees: -90.0 });
    }

    #[test]
    fn the_mode_toggles_and_the_gizmo_draws() {
        let mut g = PartGizmo::default();
        assert_eq!(g.mode, Mode::Move);
        g.toggle();
        assert_eq!(g.mode, Mode::Rotate);
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0))), ..Default::default() };
        let v = view();
        for mode in [Mode::Move, Mode::Rotate] {
            g.mode = mode;
            let out = ctx.run_ui(input.clone(), |ui| draw(&ui.painter().clone(), 1.0, &v, Vec3::ZERO, &g));
            out.drop_without_applying_deltas();
        }
    }
}
