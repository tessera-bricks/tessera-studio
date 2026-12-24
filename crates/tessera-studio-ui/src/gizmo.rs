//! One control scheme for everything that can be moved in the 3D view (lights, shooting cameras):
//!
//! * a click on an icon **selects** it and shows its gizmo;
//! * a click on the icon of the *already selected* one **cycles** the gizmo: arrows (move along X, Y,
//!   Z) ↔ rings (turn about X, Y, Z);
//! * **dragging** the icon moves it in the screen plane; dragging an arrow moves it along its axis;
//!   dragging a ring turns it about its axis;
//! * the **mouse wheel** over the selected icon turns it (rotate mode, about the last axis used) or
//!   pushes it along the view (move mode). Anywhere else the wheel zooms as usual.
//!
//! Turning is always an orbit: a light or camera turns about its target (and a target about its
//! position, the sun about the model), so a ring is a great circle of that orbit.
//!
//! Everything here works on plain coordinates, so the viewer, the editor and the web build share it
//! and the tests need no window.

use crate::light_gizmos::{self as lg, CamHandle, GizmoView, Handle};
use tessera_stage::{LightKind, ShotCamera, StageState};
use glam::{Quat, Vec3};

/// Pixels the cursor may be from an arrow or a ring to grab it.
const PART_RADIUS: f32 = 8.0;
/// How far the cursor must move before a press counts as a drag rather than a click.
const CLICK_SLOP: f32 = 4.0;
/// Degrees turned by one notch of the wheel.
const WHEEL_DEGREES: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Move,
    Rotate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    pub fn vec(self) -> Vec3 {
        match self {
            Axis::X => Vec3::X,
            Axis::Y => Vec3::Y,
            Axis::Z => Vec3::Z,
        }
    }

    /// The conventional colours: X red, Y green, Z blue.
    pub(crate) fn color(self) -> egui::Color32 {
        match self {
            Axis::X => egui::Color32::from_rgb(235, 80, 80),
            Axis::Y => egui::Color32::from_rgb(100, 210, 100),
            Axis::Z => egui::Color32::from_rgb(90, 140, 250),
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Axis::X => "X",
            Axis::Y => "Y",
            Axis::Z => "Z",
        }
    }
}

/// What is selected: a handle of a light or of a shooting camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Light(Handle),
    Camera(CamHandle),
    /// A point of interest (index in `StageState::pois`).
    Poi(usize),
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    /// Slides in the plane facing the view.
    Free,
    /// Slides along an axis; the parameter of the grab on the axis.
    Arrow(Axis, f32),
    /// Turns about an axis; the grab's direction round the pivot.
    Ring(Axis, Vec3),
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    kind: Kind,
    /// Where the handle was when grabbed, and what it turns about.
    start: Vec3,
    pivot: Vec3,
    cursor0: [f32; 2],
    moved: bool,
}

/// The state of the gizmo of a window: what is selected, which gizmo it shows, the drag in progress.
#[derive(Debug, Default)]
pub struct GizmoCtl {
    pub mode: Mode,
    pub selected: Option<Anchor>,
    /// The axis last grabbed or typed (Y until then): what the wheel turns about.
    pub axis: Option<Axis>,
    drag: Option<Drag>,
    /// The press that is going on hit the handle that was already selected: a click cycles the mode.
    reselect: bool,
}

pub(crate) fn v3(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
}

pub(crate) fn arr(v: Vec3) -> [f64; 3] {
    [v.x as f64, v.y as f64, v.z as f64]
}

/// The screen distance from `p` to the segment `a`-`b`.
pub fn dist_to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (abx, aby) = (b[0] - a[0], b[1] - a[1]);
    let len2 = abx * abx + aby * aby;
    let t = if len2 < 1e-6 { 0.0 } else { (((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / len2).clamp(0.0, 1.0) };
    ((p[0] - a[0] - abx * t).powi(2) + (p[1] - a[1] - aby * t).powi(2)).sqrt()
}

/// The parameter `t` of the point of the line `p0 + t * axis` nearest to the ray (`o`, `d`).
pub(crate) fn axis_param(o: Vec3, d: Vec3, p0: Vec3, axis: Vec3) -> Option<f32> {
    let w = p0 - o;
    let b = axis.dot(d);
    let denom = 1.0 - b * b;
    if denom < 1e-5 {
        return None; // the ray runs along the axis: no way to tell where on it
    }
    Some((b * d.dot(w) - axis.dot(w)) / denom)
}

/// The direction, from `pivot`, of where the ray meets the plane through `pivot` normal to `axis`.
pub(crate) fn ring_vec(o: Vec3, d: Vec3, pivot: Vec3, axis: Vec3) -> Option<Vec3> {
    let denom = d.dot(axis);
    if denom.abs() < 1e-4 {
        return None; // the ring is seen edge-on
    }
    let hit = o + d * ((pivot - o).dot(axis) / denom);
    let v = hit - pivot;
    let v = v - axis * v.dot(axis);
    (v.length() > 1e-6).then(|| v.normalize())
}

fn rotate_about(p: Vec3, pivot: Vec3, axis: Vec3, radians: f32) -> Vec3 {
    pivot + Quat::from_axis_angle(axis, radians) * (p - pivot)
}

/// World length that spans about an eighth of the view's height on screen at `origin`.
pub(crate) fn arrow_len(view: &GizmoView, origin: Vec3) -> f32 {
    let forward = (view.camera.target - view.camera.eye()).normalize_or_zero();
    let right = forward.cross(Vec3::Y).normalize_or_zero();
    let right = if right == Vec3::ZERO { Vec3::X } else { right };
    let (Some(a), Some(b)) = (lg::project(&view.camera, view.rect, arr(origin)), lg::project(&view.camera, view.rect, arr(origin + right))) else { return 1.0 };
    let per_unit = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt().max(1e-4);
    view.rect[3] * 0.12 / per_unit
}

/// The orbit sphere's radius: the handle's distance from its pivot, never degenerate.
fn orbit_radius(view: &GizmoView, origin: Vec3, pivot: Vec3) -> f32 {
    (origin - pivot).length().max(view.ctx.radius as f32 * 0.15)
}

/// A great circle of the orbit sphere about `axis`, as points in the world.
pub(crate) fn ring_points(pivot: Vec3, axis: Axis, radius: f32) -> Vec<Vec3> {
    let (u, w) = match axis {
        Axis::X => (Vec3::Y, Vec3::Z),
        Axis::Y => (Vec3::Z, Vec3::X),
        Axis::Z => (Vec3::X, Vec3::Y),
    };
    (0..=64)
        .map(|k| {
            let a = std::f32::consts::TAU * k as f32 / 64.0;
            pivot + (u * a.cos() + w * a.sin()) * radius
        })
        .collect()
}

pub(crate) fn cursor_ray(view: &GizmoView, cursor: [f32; 2]) -> (Vec3, Vec3) {
    let r = view.rect;
    let ndc = ((cursor[0] - r[0]) / r[2] * 2.0 - 1.0, 1.0 - (cursor[1] - r[1]) / r[3] * 2.0);
    view.camera.ray(ndc, r[2] / r[3])
}

/// Where an anchor is, in the world.
pub fn point(state: &StageState, cams: &[ShotCamera], view: &GizmoView, a: Anchor) -> Option<Vec3> {
    match a {
        Anchor::Light(h) => lg::handles(state, &view.ctx).into_iter().find(|(x, _)| *x == h).map(|(_, p)| v3(p)),
        Anchor::Camera(h) => lg::camera_points(cams, &view.ctx, None).into_iter().find(|(x, _)| *x == h).map(|(_, p)| v3(p)),
        Anchor::Poi(i) => state.pois.get(i).map(|p| v3(p.world(&view.ctx))),
    }
}

/// The point of interest under `cursor` (physical pixels), if any.
pub fn pick_poi(state: &StageState, view: &GizmoView, cursor: [f32; 2]) -> Option<usize> {
    state
        .pois
        .iter()
        .enumerate()
        .filter_map(|(i, p)| lg::project(&view.camera, view.rect, p.world(&view.ctx)).map(|s| (i, ((s[0] - cursor[0]).powi(2) + (s[1] - cursor[1]).powi(2)).sqrt())))
        .filter(|(_, d)| *d <= lg::GRAB_RADIUS)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Slides a point of interest in the plane facing the view, through where it is. A locked one stays.
fn drag_poi(state: &mut StageState, view: &GizmoView, i: usize, cursor: [f32; 2]) -> bool {
    let Some(p) = state.pois.get_mut(i) else { return false };
    if p.locked {
        return false;
    }
    let (o, d) = cursor_ray(view, cursor);
    let n = (view.camera.target - view.camera.eye()).normalize_or_zero();
    let denom = d.dot(n);
    if denom.abs() < 1e-6 {
        return false;
    }
    let at = v3(p.world(&view.ctx));
    let hit = o + d * ((at - o).dot(n) / denom);
    p.set_world(arr(hit), &view.ctx);
    p.position = p.position.map(|v| (v * 100.0).round() / 100.0);
    true
}

/// What an anchor turns about, in the world.
pub fn pivot(state: &StageState, cams: &[ShotCamera], view: &GizmoView, a: Anchor) -> Vec3 {
    let centre = v3(view.ctx.center);
    match a {
        Anchor::Light(h) => {
            let Some(l) = state.lighting.get(h.light()) else { return centre };
            let (position, target) = match l.kind {
                LightKind::Point { position } => (Some(position), None),
                LightKind::Spot { position, target, .. } | LightKind::Area { position, target, .. } | LightKind::Ring { position, target, .. } => (Some(position), Some(target)),
                _ => (None, None),
            };
            match h {
                Handle::Position(_) => target.map_or(centre, |t| v3(lg::to_world(t, l.space, &view.ctx))),
                Handle::Target(_) => position.map_or(centre, |p| v3(lg::to_world(p, l.space, &view.ctx))),
                Handle::Sun(_) => centre,
            }
        }
        Anchor::Camera(h) => {
            let Some(c) = cams.get(h.camera()) else { return centre };
            let (eye, target) = c.world_pose(&view.ctx);
            v3(if matches!(h, CamHandle::Position(_)) { target } else { eye })
        }
        Anchor::Poi(_) => centre,
    }
}

/// Puts an anchor at a world point. Returns whether it exists.
pub fn set_point(state: &mut StageState, cams: &mut [ShotCamera], view: &GizmoView, a: Anchor, w: Vec3) -> bool {
    let ctx = view.ctx;
    match a {
        Anchor::Poi(i) => {
            let Some(p) = state.pois.get_mut(i) else { return false };
            if p.locked {
                return false;
            }
            p.set_world(arr(w), &ctx);
            p.position = p.position.map(|v| (v * 100.0).round() / 100.0);
            true
        }
        Anchor::Camera(h) => {
            let Some(c) = cams.get_mut(h.camera()) else { return false };
            let new = lg::from_world(arr(w), c.space, &ctx).map(|v| (v * 100.0).round() / 100.0);
            match h {
                CamHandle::Position(_) => c.position = new,
                CamHandle::Target(_) => c.target = new,
            }
            true
        }
        Anchor::Light(h) => {
            let Some(l) = state.lighting.get_mut(h.light()) else { return false };
            let new = lg::from_world(arr(w), l.space, &ctx).map(|v| (v * 100.0).round() / 100.0);
            match (h, &mut l.kind) {
                (Handle::Sun(_), LightKind::Directional { azimuth, elevation }) => {
                    let dir = (w - v3(ctx.center)).normalize_or_zero();
                    if dir == Vec3::ZERO {
                        return false;
                    }
                    *elevation = (dir.y as f64).clamp(-1.0, 1.0).asin().to_degrees().clamp(-10.0, 90.0);
                    *azimuth = (dir.x as f64).atan2(dir.z as f64).to_degrees();
                    true
                }
                (Handle::Position(_), LightKind::Point { position }) | (Handle::Position(_), LightKind::Spot { position, .. }) | (Handle::Position(_), LightKind::Area { position, .. }) | (Handle::Position(_), LightKind::Ring { position, .. }) => {
                    *position = new;
                    true
                }
                (Handle::Target(_), LightKind::Spot { target, .. }) | (Handle::Target(_), LightKind::Area { target, .. }) | (Handle::Target(_), LightKind::Ring { target, .. }) => {
                    *target = new;
                    true
                }
                _ => false,
            }
        }
    }
}

impl GizmoCtl {
    /// The mode that applies: the sun has no position to slide, only a direction to turn.
    pub fn effective_mode(&self) -> Mode {
        if matches!(self.selected, Some(Anchor::Light(Handle::Sun(_)))) {
            Mode::Rotate
        } else if matches!(self.selected, Some(Anchor::Poi(_))) {
            // a point has no direction to turn: only to place
            Mode::Move
        } else {
            self.mode
        }
    }

    pub fn selected_light(&self) -> Option<Handle> {
        match self.selected {
            Some(Anchor::Light(h)) => Some(h),
            _ => None,
        }
    }

    pub fn selected_camera(&self) -> Option<CamHandle> {
        match self.selected {
            Some(Anchor::Camera(h)) => Some(h),
            _ => None,
        }
    }

    /// A point of interest was deleted: the selection follows the ones that moved up.
    pub fn poi_removed(&mut self, removed: usize) {
        match self.selected {
            Some(Anchor::Poi(i)) if i == removed => self.clear(),
            Some(Anchor::Poi(i)) if i > removed => self.selected = Some(Anchor::Poi(i - 1)),
            _ => {}
        }
    }

    pub fn selected_poi(&self) -> Option<usize> {
        match self.selected {
            Some(Anchor::Poi(i)) => Some(i),
            _ => None,
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Forgets the selection (an anchor whose light or camera went away, or a click on nothing).
    pub fn clear(&mut self) {
        self.selected = None;
        self.drag = None;
        self.reselect = false;
    }

    /// The axis part (arrow or ring, by the mode) under `cursor`.
    fn pick_part(&self, state: &StageState, cams: &[ShotCamera], view: &GizmoView, cursor: [f32; 2]) -> Option<Axis> {
        let a = self.selected?;
        if matches!(a, Anchor::Poi(i) if state.pois.get(i).is_none_or(|p| p.locked)) {
            return None;
        }
        let origin = point(state, cams, view, a)?;
        let pivot_p = pivot(state, cams, view, a);
        let screen = |p: Vec3| lg::project(&view.camera, view.rect, arr(p));
        let mut best: Option<(Axis, f32)> = None;
        for axis in Axis::ALL {
            let d = match self.effective_mode() {
                Mode::Move => {
                    let tip = origin + axis.vec() * arrow_len(view, origin);
                    match (screen(origin), screen(tip)) {
                        (Some(s), Some(t)) => dist_to_segment(cursor, s, t),
                        _ => continue,
                    }
                }
                Mode::Rotate => {
                    let pts: Vec<Option<[f32; 2]>> = ring_points(pivot_p, axis, orbit_radius(view, origin, pivot_p)).into_iter().map(screen).collect();
                    pts.windows(2).filter_map(|w| Some(dist_to_segment(cursor, w[0]?, w[1]?))).fold(f32::MAX, f32::min)
                }
            };
            if d <= PART_RADIUS && best.is_none_or(|(_, b)| d < b) {
                best = Some((axis, d));
            }
        }
        best.map(|(a, _)| a)
    }

    /// A left press at `cursor`. Returns whether the gizmo took it (otherwise the caller orbits).
    /// `lights_on` is false when the lights are not shown; cameras are shown unless looking through one.
    pub fn press(&mut self, state: &mut StageState, cams: &mut [ShotCamera], view: &GizmoView, cursor: [f32; 2], lights_on: bool, looking: Option<usize>) -> bool {
        self.reselect = false;
        // The selected icon itself comes first: all the arrows start from it, so a click right on
        // it would otherwise always grab an arrow and never reach the mode cycle.
        let on_icon = self.selected.and_then(|a| point(state, cams, view, a)).and_then(|p| lg::project(&view.camera, view.rect, arr(p))).is_some_and(|s| (s[0] - cursor[0]).hypot(s[1] - cursor[1]) <= lg::GRAB_RADIUS);
        // An arrow or a ring of the selected one.
        if let (Some(a), Some(axis), false) = (self.selected, self.pick_part(state, cams, view, cursor), on_icon) {
            let (Some(start), pivot_p) = (point(state, cams, view, a), pivot(state, cams, view, a)) else { return false };
            let (o, d) = cursor_ray(view, cursor);
            let kind = match self.effective_mode() {
                Mode::Move => axis_param(o, d, start, axis.vec()).map(|t| Kind::Arrow(axis, t)),
                Mode::Rotate => ring_vec(o, d, pivot_p, axis.vec()).map(|v| Kind::Ring(axis, v)),
            };
            if let Some(kind) = kind {
                self.axis = Some(axis);
                self.drag = Some(Drag { kind, start, pivot: pivot_p, cursor0: cursor, moved: false });
                return true;
            }
        }
        // An icon: select it (a second click on the selected one will cycle the gizmo).
        let hit = if lights_on { lg::pick(state, view, cursor).map(Anchor::Light) } else { None }.or_else(|| lg::pick_camera(cams, looking, view, cursor).map(Anchor::Camera)).or_else(|| pick_poi(state, view, cursor).map(Anchor::Poi));
        if let Some(a) = hit {
            self.reselect = self.selected == Some(a);
            self.selected = Some(a);
            let start = point(state, cams, view, a).unwrap_or(Vec3::ZERO);
            self.drag = Some(Drag { kind: Kind::Free, start, pivot: pivot(state, cams, view, a), cursor0: cursor, moved: false });
            return true;
        }
        self.clear();
        false
    }

    /// The cursor moved during a drag. Returns the anchor that changed, if any.
    pub fn drag_to(&mut self, state: &mut StageState, cams: &mut [ShotCamera], view: &GizmoView, cursor: [f32; 2]) -> Option<Anchor> {
        let a = self.selected?;
        let mut drag = self.drag?;
        if (cursor[0] - drag.cursor0[0]).hypot(cursor[1] - drag.cursor0[1]) > CLICK_SLOP {
            drag.moved = true;
        }
        self.drag = Some(drag);
        if !drag.moved {
            return None;
        }
        let (o, d) = cursor_ray(view, cursor);
        let changed = match drag.kind {
            Kind::Free => match a {
                Anchor::Light(h) => lg::drag_to(state, view, h, cursor),
                Anchor::Camera(h) => lg::drag_camera(cams, view, h, cursor),
                Anchor::Poi(i) => drag_poi(state, view, i, cursor),
            },
            Kind::Arrow(axis, t0) => match axis_param(o, d, drag.start, axis.vec()) {
                Some(t) => set_point(state, cams, view, a, drag.start + axis.vec() * (t - t0)),
                None => false,
            },
            Kind::Ring(axis, v0) => match ring_vec(o, d, drag.pivot, axis.vec()) {
                Some(v) => {
                    let angle = axis.vec().dot(v0.cross(v)).atan2(v0.dot(v));
                    set_point(state, cams, view, a, rotate_about(drag.start, drag.pivot, axis.vec(), angle))
                }
                None => false,
            },
        };
        changed.then_some(a)
    }

    /// The button went up. A click (no movement) on the already selected icon cycles the gizmo.
    pub fn release(&mut self) {
        if let Some(d) = self.drag.take() {
            if !d.moved && matches!(d.kind, Kind::Free) && self.reselect {
                self.mode = if self.mode == Mode::Move { Mode::Rotate } else { Mode::Move };
            }
        }
        self.reselect = false;
    }

    /// The wheel over the selected icon (or its gizmo): turns it, or pushes it along the view.
    /// Returns the anchor that changed when the wheel was used here (so the caller does not zoom).
    pub fn wheel(&mut self, state: &mut StageState, cams: &mut [ShotCamera], view: &GizmoView, cursor: [f32; 2], lines: f32) -> Option<Anchor> {
        let a = self.selected?;
        let p = point(state, cams, view, a)?;
        let s = lg::project(&view.camera, view.rect, arr(p))?;
        let near = (s[0] - cursor[0]).hypot(s[1] - cursor[1]) <= 2.0 * lg::GRAB_RADIUS || self.pick_part(state, cams, view, cursor).is_some();
        if !near {
            return None;
        }
        let pivot_p = pivot(state, cams, view, a);
        let new = match self.effective_mode() {
            Mode::Rotate => rotate_about(p, pivot_p, self.axis.unwrap_or(Axis::Y).vec(), (lines * WHEEL_DEGREES).to_radians()),
            Mode::Move => {
                let forward = (view.camera.target - view.camera.eye()).normalize_or_zero();
                p + forward * lines * 0.06 * (p - view.camera.eye()).length()
            }
        };
        set_point(state, cams, view, a, new).then_some(a)
    }

    /// Sets the axis the wheel turns about (the keys X, Y, Z).
    pub fn set_axis(&mut self, axis: Axis) {
        self.axis = Some(axis);
    }
}

/// Draws the gizmo of the selected anchor: arrows (move) or rings (turn).
pub fn draw(painter: &egui::Painter, ppp: f32, view: &GizmoView, state: &StageState, cams: &[ShotCamera], ctl: &GizmoCtl) {
    let Some(a) = ctl.selected else { return };
    let Some(origin) = point(state, cams, view, a) else { return };
    let pivot_p = pivot(state, cams, view, a);
    let pt = |p: Vec3| lg::project(&view.camera, view.rect, arr(p)).map(|s| egui::pos2(s[0] / ppp, s[1] / ppp));
    // a locked point of interest has no arrows: only its padlock
    if matches!(a, Anchor::Poi(i) if state.pois.get(i).is_some_and(|p| p.locked)) {
        if let Some(s) = pt(origin) {
            crate::widgets::padlock(painter, s + egui::vec2(16.0, -16.0), true, egui::Color32::from_rgb(255, 190, 60));
        }
        return;
    }
    let active = ctl.drag.and_then(|d| match d.kind {
        Kind::Arrow(x, _) | Kind::Ring(x, _) => Some(x),
        Kind::Free => None,
    });
    for axis in Axis::ALL {
        let on = active == Some(axis);
        let stroke = egui::Stroke::new(if on { 3.4 } else { 2.2 }, axis.color());
        match ctl.effective_mode() {
            Mode::Move => {
                let tip = origin + axis.vec() * arrow_len(view, origin);
                let (Some(s), Some(t)) = (pt(origin), pt(tip)) else { continue };
                painter.line_segment([s, t], stroke);
                // The head: a small triangle pointing along the arrow.
                let dir = (t - s).normalized();
                let side = egui::vec2(-dir.y, dir.x) * 5.0;
                painter.add(egui::Shape::convex_polygon(vec![t + dir * 9.0, t + side, t - side], axis.color(), egui::Stroke::NONE));
                painter.text(t + dir * 18.0, egui::Align2::CENTER_CENTER, axis.name(), egui::FontId::proportional(12.0), axis.color());
            }
            Mode::Rotate => {
                let pts: Vec<egui::Pos2> = ring_points(pivot_p, axis, orbit_radius(view, origin, pivot_p)).into_iter().filter_map(pt).collect();
                if pts.len() > 2 {
                    painter.add(egui::Shape::line(pts, stroke));
                }
            }
        }
    }
    // The mode, next to the handle.
    if let Some(s) = pt(origin) {
        let text = crate::i18n::t(match ctl.effective_mode() {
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
    use tessera_stage::{preset, ModelContext};

    fn view() -> GizmoView {
        let mut cam = Camera::fit(Vec3::new(0.0, 50.0, 0.0), 100.0);
        cam.yaw = 0.6;
        cam.pitch = 0.4;
        cam.distance = 3000.0;
        GizmoView { camera: cam, rect: [0.0, 0.0, 1000.0, 700.0], ctx: ModelContext { center: [0.0, 50.0, 0.0], radius: 100.0, ground_y: 0.0 } }
    }

    fn scene() -> (StageState, Vec<ShotCamera>) {
        (preset("plateau").unwrap(), Vec::new())
    }

    fn spot_index(s: &StageState, id: &str) -> usize {
        s.lighting.iter().position(|l| l.id == id).unwrap()
    }

    fn at(v: &GizmoView, p: Vec3) -> [f32; 2] {
        lg::project(&v.camera, v.rect, arr(p)).unwrap()
    }

    #[test]
    fn a_click_selects_and_a_second_click_cycles_the_gizmo() {
        let (mut s, mut cams) = scene();
        let v = view();
        let key = Anchor::Light(Handle::Position(spot_index(&s, "key")));
        let p = point(&s, &cams, &v, key).unwrap();
        let c = at(&v, p);
        let mut ctl = GizmoCtl::default();
        assert!(ctl.press(&mut s, &mut cams, &v, c, true, None));
        ctl.release();
        assert_eq!((ctl.selected, ctl.mode), (Some(key), Mode::Move), "first click selects, does not cycle");
        assert!(ctl.press(&mut s, &mut cams, &v, c, true, None));
        ctl.release();
        assert_eq!(ctl.mode, Mode::Rotate);
        ctl.press(&mut s, &mut cams, &v, c, true, None);
        ctl.release();
        assert_eq!(ctl.mode, Mode::Move);
        // A click on nothing deselects and is left to the camera.
        assert!(!ctl.press(&mut s, &mut cams, &v, [3.0, 3.0], true, None));
        assert_eq!(ctl.selected, None);
    }

    #[test]
    fn a_point_of_interest_is_grabbed_and_dragged_in_the_view_and_a_locked_one_stays() {
        let (mut s, mut cams) = scene();
        s.pois.push(tessera_stage::PoiSpec::new("poi1", "Porte", [0.5, 0.0, 0.0]));
        let v = view();
        let a = Anchor::Poi(0);
        let mut ctl = GizmoCtl::default();
        let p = point(&s, &cams, &v, a).unwrap();
        assert!(ctl.press(&mut s, &mut cams, &v, at(&v, p), false, None), "the diamond takes the press");
        assert_eq!(ctl.selected_poi(), Some(0));
        // dragged 80 px to the right on screen, it follows (in the plane facing the view)
        let target = [at(&v, p)[0] + 80.0, at(&v, p)[1]];
        assert_eq!(ctl.drag_to(&mut s, &mut cams, &v, target), Some(a));
        let moved = point(&s, &cams, &v, a).unwrap();
        assert!((moved - p).length() > 1.0, "it moved");
        let s2 = at(&v, moved);
        assert!((s2[0] - target[0]).abs() < 2.0 && (s2[1] - target[1]).abs() < 2.0, "it is under the cursor: {s2:?} vs {target:?}");
        ctl.release();
        // locked: the same drag changes nothing
        s.pois[0].locked = true;
        let before = s.pois[0].position;
        let p = point(&s, &cams, &v, a).unwrap();
        assert!(ctl.press(&mut s, &mut cams, &v, at(&v, p), false, None));
        assert_eq!(ctl.drag_to(&mut s, &mut cams, &v, [at(&v, p)[0] + 60.0, at(&v, p)[1]]), None);
        assert_eq!(s.pois[0].position, before);
        // a point deleted before the selected one: the selection follows
        s.pois.push(tessera_stage::PoiSpec::new("poi2", "B", [0.0; 3]));
        ctl.selected = Some(Anchor::Poi(1));
        ctl.poi_removed(0);
        assert_eq!(ctl.selected_poi(), Some(0));
    }

    #[test]
    fn dragging_an_arrow_moves_along_its_axis_only() {
        let (mut s, mut cams) = scene();
        let v = view();
        let i = spot_index(&s, "key");
        let a = Anchor::Light(Handle::Position(i));
        let mut ctl = GizmoCtl::default();
        let p = point(&s, &cams, &v, a).unwrap();
        ctl.press(&mut s, &mut cams, &v, at(&v, p), true, None);
        ctl.release(); // selected, Move
        // Grab the middle of the X arrow, and pull it 40 px along the X arrow's direction on screen.
        let len = arrow_len(&v, p);
        let grab = at(&v, p + Vec3::X * len * 0.5);
        let ahead = at(&v, p + Vec3::X * len * 0.9);
        assert!(ctl.press(&mut s, &mut cams, &v, grab, true, None));
        let before = point(&s, &cams, &v, a).unwrap();
        let changed = ctl.drag_to(&mut s, &mut cams, &v, ahead);
        assert_eq!(changed, Some(a));
        let after = point(&s, &cams, &v, a).unwrap();
        // 0.4 of the arrow further along +X; Y and Z unchanged (to the 0.01-radius rounding).
        assert!((after.x - before.x - len * 0.4).abs() < 1.0 + 0.01 * 100.0, "{} vs {}", after.x - before.x, len * 0.4);
        assert!((after.y - before.y).abs() <= 1.0 && (after.z - before.z).abs() <= 1.0);
    }

    #[test]
    fn dragging_a_ring_orbits_the_handle_about_its_pivot_keeping_the_distance() {
        let (mut s, mut cams) = scene();
        let v = view();
        let i = spot_index(&s, "key");
        let a = Anchor::Light(Handle::Position(i));
        let mut ctl = GizmoCtl::default();
        let p = point(&s, &cams, &v, a).unwrap();
        ctl.press(&mut s, &mut cams, &v, at(&v, p), true, None);
        ctl.release();
        ctl.mode = Mode::Rotate;
        let pivot_p = pivot(&s, &cams, &v, a);
        let r = orbit_radius(&v, p, pivot_p);
        // A point of the Y ring a quarter of a turn on from the key's own azimuth.
        let ring = ring_points(pivot_p, Axis::Y, r);
        let grab = at(&v, ring[8]);
        let moved = at(&v, ring[24]);
        assert!(ctl.press(&mut s, &mut cams, &v, grab, true, None));
        assert_eq!(ctl.axis, Some(Axis::Y));
        let changed = ctl.drag_to(&mut s, &mut cams, &v, moved);
        assert_eq!(changed, Some(a));
        let q = point(&s, &cams, &v, a).unwrap();
        // The height and the distance to the pivot are kept (the light went round).
        assert!((q.y - p.y).abs() < 1.5, "height kept: {} -> {}", p.y, q.y);
        assert!(((q - pivot_p).length() - (p - pivot_p).length()).abs() < 3.0);
        assert!((q.x - p.x).abs() + (q.z - p.z).abs() > 50.0, "it moved round");
    }

    #[test]
    fn the_wheel_turns_the_selected_handle_and_only_near_it() {
        let (mut s, mut cams) = scene();
        let v = view();
        let a = Anchor::Light(Handle::Position(spot_index(&s, "key")));
        let mut ctl = GizmoCtl::default();
        let p = point(&s, &cams, &v, a).unwrap();
        let c = at(&v, p);
        ctl.press(&mut s, &mut cams, &v, c, true, None);
        ctl.release();
        ctl.mode = Mode::Rotate;
        ctl.set_axis(Axis::Y);
        // Far from the icon the wheel is not ours.
        assert_eq!(ctl.wheel(&mut s, &mut cams, &v, [c[0] + 300.0, c[1] + 300.0], 1.0), None);
        let pivot_p = pivot(&s, &cams, &v, a);
        let before = (p - pivot_p).length();
        for _ in 0..6 {
            assert_eq!(ctl.wheel(&mut s, &mut cams, &v, c, 1.0), Some(a));
        }
        let q = point(&s, &cams, &v, a).unwrap();
        // Six notches of 5° round Y: the radius is kept and it went round by about 30°.
        assert!(((q - pivot_p).length() - before).abs() < 3.0);
        let flat = |w: Vec3| Vec3::new(w.x, 0.0, w.z).normalize();
        let turned = flat(p - pivot_p).angle_between(flat(q - pivot_p)).to_degrees();
        assert!((turned - 30.0).abs() < 3.0, "{turned}");
        // In move mode the wheel pushes it along the view instead.
        ctl.mode = Mode::Move;
        let c2 = at(&v, q);
        let d0 = (q - v.camera.eye()).length();
        ctl.wheel(&mut s, &mut cams, &v, c2, 1.0);
        let d1 = (point(&s, &cams, &v, a).unwrap() - v.camera.eye()).length();
        assert!(d1 > d0);
    }

    #[test]
    fn the_sun_only_turns_and_a_camera_target_orbits_its_position() {
        let (mut s, mut cams) = (preset("studio").unwrap(), vec![ShotCamera::new("c", "cam")]);
        let v = view();
        let sun = s.lighting.iter().position(|l| matches!(l.kind, LightKind::Directional { .. }));
        if let Some(i) = sun {
            let mut ctl = GizmoCtl { selected: Some(Anchor::Light(Handle::Sun(i))), mode: Mode::Move, ..Default::default() };
            assert_eq!(ctl.effective_mode(), Mode::Rotate, "the sun has no position to slide");
            ctl.clear();
        }
        cams[0].position = [2.0, 1.0, 2.0];
        cams[0].target = [0.0, 0.0, 0.0];
        let t = Anchor::Camera(CamHandle::Target(0));
        let eye = v3(cams[0].world_pose(&v.ctx).0);
        assert_eq!(pivot(&s, &cams, &v, t), eye, "a target turns about the camera: looking around");
        let p = Anchor::Camera(CamHandle::Position(0));
        assert_eq!(pivot(&s, &cams, &v, p), v3(cams[0].world_pose(&v.ctx).1), "a camera turns about what it looks at");
        // Setting a point writes it in the camera's own space (model radii).
        assert!(set_point(&mut s, &mut cams, &v, p, Vec3::new(300.0, 150.0, 0.0)));
        assert_eq!(cams[0].position, [3.0, 1.0, 0.0]);
    }

    #[test]
    fn line_and_ray_helpers() {
        assert!((dist_to_segment([5.0, 3.0], [0.0, 0.0], [10.0, 0.0]) - 3.0).abs() < 1e-6);
        assert!((dist_to_segment([-4.0, 3.0], [0.0, 0.0], [10.0, 0.0]) - 5.0).abs() < 1e-6, "beyond the end: distance to the end");
        // A ray along Z passing 5 above the X axis meets it at x = 2.
        let t = axis_param(Vec3::new(2.0, 5.0, -10.0), Vec3::Z, Vec3::ZERO, Vec3::X).unwrap();
        assert!((t - 2.0).abs() < 1e-5);
        assert!(axis_param(Vec3::new(0.0, 5.0, 0.0), Vec3::X, Vec3::ZERO, Vec3::X).is_none(), "a ray along the axis");
        let v = ring_vec(Vec3::new(3.0, 10.0, 0.0), -Vec3::Y, Vec3::ZERO, Vec3::Y).unwrap();
        assert!((v - Vec3::X).length() < 1e-5);
        let q = rotate_about(Vec3::X, Vec3::ZERO, Vec3::Y, std::f32::consts::FRAC_PI_2);
        assert!((q - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-5);
    }
}
