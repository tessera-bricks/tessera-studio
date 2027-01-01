//! Lights in the 3D view: icons you can see, pick and drag. Positions are in the renderer's Y-up
//! world space; a light's own numbers are in model radii (or world units, see its `space`).
//!
//! The pure parts (projection, picking, dragging) are tested; the drawing is egui painter calls.

use tessera_render::Camera;
use tessera_stage::{direction_from_angles, LightKind, ModelContext, ShotCamera, Space, StageState};
use glam::{Vec3, Vec4};

/// Distance of the sun's icon from the model's centre, in model radii.
const SUN_DISTANCE: f64 = 3.0;
/// How close (pixels) the cursor must be to grab a handle.
pub const GRAB_RADIUS: f32 = 14.0;

/// What can be grabbed: a light's position, what a spot or panel looks at, or the sun's direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    Position(usize),
    Target(usize),
    Sun(usize),
}

impl Handle {
    pub fn light(self) -> usize {
        match self {
            Handle::Position(i) | Handle::Target(i) | Handle::Sun(i) => i,
        }
    }
}

/// The camera, the 3D view's rectangle (physical pixels) and the model, as the gizmos see them.
#[derive(Clone, Copy)]
pub struct GizmoView {
    pub camera: Camera,
    pub rect: [f32; 4],
    pub ctx: ModelContext,
}

/// Pixel position of a world point in `rect` = `[x, y, w, h]`; `None` behind the camera.
pub fn project(cam: &Camera, rect: [f32; 4], p: [f64; 3]) -> Option<[f32; 2]> {
    let v = cam.view_proj(rect[2] / rect[3]) * Vec4::new(p[0] as f32, p[1] as f32, p[2] as f32, 1.0);
    if v.w <= 1e-6 {
        return None;
    }
    Some([rect[0] + (v.x / v.w * 0.5 + 0.5) * rect[2], rect[1] + (0.5 - v.y / v.w * 0.5) * rect[3]])
}

pub(crate) fn to_world(pos: [f64; 3], space: Space, ctx: &ModelContext) -> [f64; 3] {
    match space {
        Space::World => pos,
        Space::Model | Space::Attached => [ctx.center[0] + pos[0] * ctx.radius, ctx.center[1] + pos[1] * ctx.radius, ctx.center[2] + pos[2] * ctx.radius],
    }
}

pub(crate) fn from_world(p: [f64; 3], space: Space, ctx: &ModelContext) -> [f64; 3] {
    match space {
        Space::World => p,
        Space::Model | Space::Attached => [(p[0] - ctx.center[0]) / ctx.radius, (p[1] - ctx.center[1]) / ctx.radius, (p[2] - ctx.center[2]) / ctx.radius],
    }
}

/// World position of the sun's icon for a direction.
fn sun_point(azimuth: f64, elevation: f64, ctx: &ModelContext) -> [f64; 3] {
    let d = direction_from_angles(azimuth, elevation);
    [0, 1, 2].map(|k| ctx.center[k] + d[k] * ctx.radius * SUN_DISTANCE)
}

/// Every handle of the enabled lights, with its world position.
pub fn handles(state: &StageState, ctx: &ModelContext) -> Vec<(Handle, [f64; 3])> {
    // the lights stand in the setting's own frame (at the world origin, at its own size)
    let ctx = &state.placed(ctx);
    let mut out = Vec::new();
    for (i, l) in state.lighting.iter().enumerate().filter(|(_, l)| l.enabled) {
        match l.kind {
            LightKind::Directional { azimuth, elevation } => out.push((Handle::Sun(i), sun_point(azimuth, elevation, ctx))),
            LightKind::Point { position } => out.push((Handle::Position(i), to_world(position, l.space, ctx))),
            LightKind::Spot { position, target, .. } | LightKind::Area { position, target, .. } | LightKind::Ring { position, target, .. } => {
                out.push((Handle::Position(i), to_world(position, l.space, ctx)));
                out.push((Handle::Target(i), to_world(target, l.space, ctx)));
            }
            LightKind::Ambient | LightKind::Hemisphere { .. } => {}
        }
    }
    out
}

/// The handle under `cursor` (physical pixels), the nearest within [`GRAB_RADIUS`].
pub fn pick(state: &StageState, view: &GizmoView, cursor: [f32; 2]) -> Option<Handle> {
    handles(state, &view.ctx)
        .into_iter()
        .filter_map(|(h, p)| project(&view.camera, view.rect, p).map(|s| (h, ((s[0] - cursor[0]).powi(2) + (s[1] - cursor[1]).powi(2)).sqrt())))
        .filter(|(_, d)| *d <= GRAB_RADIUS)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h)
}

/// The ray under `cursor`: origin and unit direction in world space.
fn cursor_ray(view: &GizmoView, cursor: [f32; 2]) -> (Vec3, Vec3) {
    let r = view.rect;
    let ndc = ((cursor[0] - r[0]) / r[2] * 2.0 - 1.0, 1.0 - (cursor[1] - r[1]) / r[3] * 2.0);
    view.camera.ray(ndc, r[2] / r[3])
}

/// Moves a handle so it follows the cursor. A position or target slides in the plane facing the
/// camera through where it is; the sun slides over a sphere around the model. Returns whether
/// anything changed.
pub fn drag_to(state: &mut StageState, view: &GizmoView, handle: Handle, cursor: [f32; 2]) -> bool {
    let (o, d) = cursor_ray(view, cursor);
    let ctx = state.placed(&view.ctx);
    let Some(l) = state.lighting.get_mut(handle.light()) else { return false };
    let space = l.space;
    match (handle, &mut l.kind) {
        (Handle::Sun(_), LightKind::Directional { azimuth, elevation }) => {
            // Where the ray meets the sphere of the sun's icon (the near side facing us).
            let c = Vec3::new(ctx.center[0] as f32, ctx.center[1] as f32, ctx.center[2] as f32);
            let radius = (ctx.radius * SUN_DISTANCE) as f32;
            let oc = o - c;
            let b = oc.dot(d);
            let disc = b * b - (oc.dot(oc) - radius * radius);
            let hit = if disc >= 0.0 {
                o + d * (-b - disc.sqrt())
            } else {
                // Missed the sphere: take its closest point to the ray.
                c + (o + d * (-b) - c).normalize_or_zero() * radius
            };
            let dir = (hit - c).normalize_or_zero();
            if dir == Vec3::ZERO {
                return false;
            }
            *elevation = (dir.y as f64).clamp(-1.0, 1.0).asin().to_degrees().clamp(-10.0, 90.0);
            *azimuth = (dir.x as f64).atan2(dir.z as f64).to_degrees();
            true
        }
        (Handle::Position(_), kind) | (Handle::Target(_), kind) => {
            let current = match (handle, &*kind) {
                (Handle::Position(_), LightKind::Point { position }) | (Handle::Position(_), LightKind::Spot { position, .. }) | (Handle::Position(_), LightKind::Area { position, .. }) | (Handle::Position(_), LightKind::Ring { position, .. }) => *position,
                (Handle::Target(_), LightKind::Spot { target, .. }) | (Handle::Target(_), LightKind::Area { target, .. }) | (Handle::Target(_), LightKind::Ring { target, .. }) => *target,
                _ => return false,
            };
            let p = to_world(current, space, &ctx);
            let n = (view.camera.target - view.camera.eye()).normalize();
            let denom = d.dot(n);
            if denom.abs() < 1e-6 {
                return false;
            }
            let at = Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32);
            let hit = o + d * ((at - o).dot(n) / denom);
            let new = from_world([hit.x as f64, hit.y as f64, hit.z as f64], space, &ctx);
            // A tenth of a radius' precision is plenty for a light.
            let new = new.map(|v| (v * 100.0).round() / 100.0);
            match (handle, kind) {
                (Handle::Position(_), LightKind::Point { position }) | (Handle::Position(_), LightKind::Spot { position, .. }) | (Handle::Position(_), LightKind::Area { position, .. }) | (Handle::Position(_), LightKind::Ring { position, .. }) => *position = new,
                (Handle::Target(_), LightKind::Spot { target, .. }) | (Handle::Target(_), LightKind::Area { target, .. }) | (Handle::Target(_), LightKind::Ring { target, .. }) => *target = new,
                _ => return false,
            }
            true
        }
        _ => false,
    }
}

/// What can be grabbed on a shooting camera: where it stands, or what it looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CamHandle {
    Position(usize),
    Target(usize),
}

impl CamHandle {
    pub fn camera(self) -> usize {
        match self {
            CamHandle::Position(i) | CamHandle::Target(i) => i,
        }
    }
}

pub(crate) fn camera_points(cams: &[ShotCamera], ctx: &ModelContext, skip: Option<usize>) -> Vec<(CamHandle, [f64; 3])> {
    let mut out = Vec::new();
    for (i, c) in cams.iter().enumerate().filter(|(i, _)| Some(*i) != skip) {
        let (eye, target) = c.world_pose(ctx);
        out.push((CamHandle::Position(i), eye));
        out.push((CamHandle::Target(i), target));
    }
    out
}

/// The camera handle under `cursor` (physical pixels). The camera being looked through has none.
pub fn pick_camera(cams: &[ShotCamera], looking: Option<usize>, view: &GizmoView, cursor: [f32; 2]) -> Option<CamHandle> {
    camera_points(cams, &view.ctx, looking)
        .into_iter()
        .filter_map(|(h, p)| project(&view.camera, view.rect, p).map(|s| (h, ((s[0] - cursor[0]).powi(2) + (s[1] - cursor[1]).powi(2)).sqrt())))
        .filter(|(_, d)| *d <= GRAB_RADIUS)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h)
}

/// Moves a camera's position or target so it follows the cursor, in the plane facing the view camera.
pub fn drag_camera(cams: &mut [ShotCamera], view: &GizmoView, handle: CamHandle, cursor: [f32; 2]) -> bool {
    let (o, d) = cursor_ray(view, cursor);
    let Some(c) = cams.get_mut(handle.camera()) else { return false };
    let (eye, target) = c.world_pose(&view.ctx);
    let current = if matches!(handle, CamHandle::Position(_)) { eye } else { target };
    let n = (view.camera.target - view.camera.eye()).normalize();
    let denom = d.dot(n);
    if denom.abs() < 1e-6 {
        return false;
    }
    let at = Vec3::new(current[0] as f32, current[1] as f32, current[2] as f32);
    let hit = o + d * ((at - o).dot(n) / denom);
    let new = from_world([hit.x as f64, hit.y as f64, hit.z as f64], c.space, &view.ctx).map(|v| (v * 100.0).round() / 100.0);
    match handle {
        CamHandle::Position(_) => c.position = new,
        CamHandle::Target(_) => c.target = new,
    }
    true
}

/// Whether a camera standing at `eye` is too near the point of view `from` for its icon (`radius`: the model's) to be
/// drawn: the eye would be inside it, and its lines would fly across the picture as either moves.
fn on_the_point_of_view(eye: [f64; 3], from: Vec3, radius: f64) -> bool {
    let at = Vec3::new(eye[0] as f32, eye[1] as f32, eye[2] as f32);
    at.distance(from) <= (radius as f32 * 0.35).max(1e-3)
}

/// Draws the shooting cameras (a little pyramid showing where each looks and how wide) and, when the
/// view is looking through one, the frame of the picture it will take.
pub fn draw_cameras(painter: &egui::Painter, ppp: f32, cams: &[ShotCamera], view: &GizmoView, selected: Option<usize>, looking: Option<usize>, aspect: f32, grabbed: Option<CamHandle>) {
    let pt = |p: [f64; 3]| project(&view.camera, view.rect, p).map(|s| egui::pos2(s[0] / ppp, s[1] / ppp));
    for (i, c) in cams.iter().enumerate().filter(|(i, _)| Some(*i) != looking) {
        let on = selected == Some(i);
        let stroke = egui::Stroke::new(if on { 2.2 } else { 1.4 }, if on { egui::Color32::from_rgb(255, 150, 0) } else { egui::Color32::from_rgb(70, 160, 255) });
        let (eye, target) = c.world_pose(&view.ctx);
        if on_the_point_of_view(eye, view.camera.eye(), view.ctx.radius) {
            continue;
        }
        let (Some(e), Some(t)) = (pt(eye), pt(target)) else { continue };
        painter.line_segment([e, t], egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(110, 110, 110, 170)));
        let axis = Vec3::new((target[0] - eye[0]) as f32, (target[1] - eye[1]) as f32, (target[2] - eye[2]) as f32);
        let len = axis.length().max(1e-3);
        let axis = axis / len;
        let up = if axis.y.abs() > 0.98 { Vec3::Z } else { Vec3::Y };
        let right = axis.cross(up).normalize_or_zero();
        let up = right.cross(axis);
        // A small icon of a size that belongs to the scene, not to how far the aim is: a fixed share of the
        // model, never past the aim.
        let reach = (view.ctx.radius as f32 * 0.35).min(len * 0.6);
        let half_h = reach * (c.fov.to_radians() as f32 / 2.0).tan();
        let half_w = half_h * aspect;
        let centre = Vec3::new(eye[0] as f32, eye[1] as f32, eye[2] as f32) + axis * reach;
        let corners: Vec<Option<egui::Pos2>> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .iter()
            .map(|(a, b)| {
                let q = centre + right * (a * half_w) + up * (b * half_h);
                pt([q.x as f64, q.y as f64, q.z as f64])
            })
            .collect();
        if corners.iter().all(Option::is_some) {
            let ring: Vec<egui::Pos2> = corners.iter().flatten().copied().chain(std::iter::once(corners[0].unwrap())).collect();
            painter.add(egui::Shape::line(ring, stroke));
            for q in corners.iter().flatten() {
                painter.line_segment([e, *q], stroke);
            }
        }
        painter.circle_filled(e, 5.0, egui::Color32::from_gray(30));
        painter.circle_stroke(e, 5.0, egui::Stroke::new(if grabbed == Some(CamHandle::Position(i)) { 2.8 } else { 1.6 }, stroke.color));
        painter.rect_stroke(egui::Rect::from_center_size(t, egui::vec2(8.0, 8.0)), 1.0, egui::Stroke::new(if grabbed == Some(CamHandle::Target(i)) { 2.8 } else { 1.6 }, stroke.color), egui::StrokeKind::Middle);
        label(painter, e + egui::vec2(0.0, 12.0), &c.name);
    }
    // Looking through a camera: dim what falls outside the picture's frame.
    if looking.is_some() {
        let r = egui::Rect::from_min_size(egui::pos2(view.rect[0] / ppp, view.rect[1] / ppp), egui::vec2(view.rect[2] / ppp, view.rect[3] / ppp));
        let (vw, vh) = (r.width(), r.height());
        let frame = if vw / vh > aspect { egui::vec2(vh * aspect, vh) } else { egui::vec2(vw, vw / aspect) };
        let inner = egui::Rect::from_center_size(r.center(), frame);
        let shade = egui::Color32::from_black_alpha(150);
        painter.rect_filled(egui::Rect::from_min_max(r.min, egui::pos2(r.max.x, inner.min.y)), 0.0, shade);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(r.min.x, inner.max.y), r.max), 0.0, shade);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(r.min.x, inner.min.y), egui::pos2(inner.min.x, inner.max.y)), 0.0, shade);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(inner.max.x, inner.min.y), egui::pos2(r.max.x, inner.max.y)), 0.0, shade);
        painter.rect_stroke(inner, 0.0, egui::Stroke::new(1.5, egui::Color32::from_white_alpha(200)), egui::StrokeKind::Middle);
    }
}

/// Draws the lights' icons over the 3D view. `ppp` converts physical pixels to egui points.
pub fn draw(painter: &egui::Painter, ppp: f32, state: &StageState, view: &GizmoView, selected: Option<Handle>) {
    // the lights stand in the setting's own frame (see `StageState::placed`)
    let placed = state.placed(&view.ctx);
    let pt = |p: [f64; 3]| project(&view.camera, view.rect, p).map(|s| egui::pos2(s[0] / ppp, s[1] / ppp));
    let color_of = |hex: u32| egui::Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    let center = pt(placed.center);
    draw_origin(painter, &pt, view.ctx.radius);
    for (i, l) in state.lighting.iter().enumerate().filter(|(_, l)| l.enabled) {
        let tint = color_of(l.color);
        let sel = |h: Handle| selected == Some(h);
        // Dark outlines read on a white studio as well as on a dark showroom.
        let stroke = |on: bool| egui::Stroke::new(if on { 2.5 } else { 1.6 }, if on { egui::Color32::from_rgb(255, 150, 0) } else { egui::Color32::from_gray(45) });
        let dim = egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(110, 110, 110, 170));
        match l.kind {
            LightKind::Directional { azimuth, elevation } => {
                let Some(s) = pt(sun_point(azimuth, elevation, &placed)) else { continue };
                if let Some(c) = center {
                    painter.line_segment([s, c], dim);
                }
                painter.circle_filled(s, 8.0, tint);
                painter.circle_stroke(s, 8.0, stroke(sel(Handle::Sun(i))));
                for k in 0..8 {
                    let a = k as f32 * std::f32::consts::TAU / 8.0;
                    let dir = egui::vec2(a.cos(), a.sin());
                    painter.line_segment([s + dir * 11.0, s + dir * 16.0], stroke(sel(Handle::Sun(i))));
                }
                label(painter, s + egui::vec2(0.0, 22.0), &l.id);
            }
            LightKind::Point { position } => {
                let Some(s) = pt(to_world(position, l.space, &placed)) else { continue };
                painter.circle_filled(s, 7.0, tint);
                painter.circle_stroke(s, 7.0, stroke(sel(Handle::Position(i))));
                painter.circle_stroke(s, 12.0, dim);
                label(painter, s + egui::vec2(0.0, 16.0), &l.id);
            }
            LightKind::Spot { position, target, angle, .. } => {
                let (wp, wt) = (to_world(position, l.space, &placed), to_world(target, l.space, &placed));
                let (Some(s), Some(t)) = (pt(wp), pt(wt)) else { continue };
                painter.line_segment([s, t], dim);
                // The cone: a circle around the target, as seen from the light.
                let r = (dist(wp, wt) * angle.to_radians().tan()) as f32;
                let axis = Vec3::new((wt[0] - wp[0]) as f32, (wt[1] - wp[1]) as f32, (wt[2] - wp[2]) as f32).normalize_or_zero();
                let u = axis.cross(Vec3::Y).normalize_or_zero();
                let u = if u == Vec3::ZERO { Vec3::X } else { u };
                let w = axis.cross(u);
                let ring: Vec<egui::Pos2> = (0..=24)
                    .filter_map(|k| {
                        let a = k as f32 / 24.0 * std::f32::consts::TAU;
                        let q = Vec3::new(wt[0] as f32, wt[1] as f32, wt[2] as f32) + (u * a.cos() + w * a.sin()) * r;
                        pt([q.x as f64, q.y as f64, q.z as f64])
                    })
                    .collect();
                painter.add(egui::Shape::line(ring, dim));
                painter.circle_filled(s, 7.0, tint);
                painter.circle_stroke(s, 7.0, stroke(sel(Handle::Position(i))));
                painter.rect_filled(egui::Rect::from_center_size(t, egui::vec2(8.0, 8.0)), 1.0, egui::Color32::from_gray(40));
                painter.rect_stroke(egui::Rect::from_center_size(t, egui::vec2(8.0, 8.0)), 1.0, stroke(sel(Handle::Target(i))), egui::StrokeKind::Middle);
                label(painter, s + egui::vec2(0.0, 16.0), &l.id);
            }
            LightKind::Ring { position, target, radius } => {
                let (wp, wt) = (to_world(position, l.space, &placed), to_world(target, l.space, &placed));
                let (Some(s), Some(t)) = (pt(wp), pt(wt)) else { continue };
                painter.line_segment([s, t], dim);
                // The ring: a circle round the axis, facing the target.
                let axis = Vec3::new((wt[0] - wp[0]) as f32, (wt[1] - wp[1]) as f32, (wt[2] - wp[2]) as f32).normalize_or_zero();
                let u = axis.cross(Vec3::Y).normalize_or_zero();
                let u = if u == Vec3::ZERO { Vec3::X } else { u };
                let w = axis.cross(u);
                let c = Vec3::new(wp[0] as f32, wp[1] as f32, wp[2] as f32);
                let r = (radius * placed.radius) as f32;
                let ring: Vec<egui::Pos2> = (0..=48)
                    .filter_map(|k| {
                        let a = std::f32::consts::TAU * k as f32 / 48.0;
                        let q = c + (u * a.cos() + w * a.sin()) * r;
                        pt([q.x as f64, q.y as f64, q.z as f64])
                    })
                    .collect();
                painter.add(egui::Shape::line(ring, stroke(sel(Handle::Position(i)))));
                painter.circle_filled(s, 5.0, tint);
                painter.rect_stroke(egui::Rect::from_center_size(t, egui::vec2(8.0, 8.0)), 1.0, stroke(sel(Handle::Target(i))), egui::StrokeKind::Middle);
                label(painter, s + egui::vec2(0.0, 16.0), &l.id);
            }
            LightKind::Area { position, target, width, height } => {
                let (wp, wt) = (to_world(position, l.space, &placed), to_world(target, l.space, &placed));
                let (Some(s), Some(t)) = (pt(wp), pt(wt)) else { continue };
                painter.line_segment([s, t], dim);
                // The panel: a rectangle facing the target.
                let axis = Vec3::new((wt[0] - wp[0]) as f32, (wt[1] - wp[1]) as f32, (wt[2] - wp[2]) as f32).normalize_or_zero();
                let u = axis.cross(Vec3::Y).normalize_or_zero();
                let u = if u == Vec3::ZERO { Vec3::X } else { u };
                let w = axis.cross(u);
                let c = Vec3::new(wp[0] as f32, wp[1] as f32, wp[2] as f32);
                let (hw, hh) = ((width * placed.radius / 2.0) as f32, (height * placed.radius / 2.0) as f32);
                let corners: Vec<egui::Pos2> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)]
                    .iter()
                    .filter_map(|(a, b)| {
                        let q = c + u * (a * hw) + w * (b * hh);
                        pt([q.x as f64, q.y as f64, q.z as f64])
                    })
                    .collect();
                painter.add(egui::Shape::line(corners, stroke(sel(Handle::Position(i)))));
                painter.circle_filled(s, 6.0, tint);
                painter.rect_stroke(egui::Rect::from_center_size(t, egui::vec2(8.0, 8.0)), 1.0, stroke(sel(Handle::Target(i))), egui::StrokeKind::Middle);
                label(painter, s + egui::vec2(0.0, 16.0), &l.id);
            }
            LightKind::Ambient | LightKind::Hemisphere { .. } => {}
        }
    }
}

/// A name under an icon: white with a dark outline.
/// The world origin (0 / 0 / 0, where the setting stands): three short axes, X red, Y green, Z blue, and a dot.
fn draw_origin(painter: &egui::Painter, pt: &dyn Fn([f64; 3]) -> Option<egui::Pos2>, model_radius: f64) {
    let len = (model_radius * 0.25).clamp(10.0, 400.0);
    let Some(o) = pt([0.0; 3]) else { return };
    // Renderer space is Y up.
    for (axis, color) in [([len, 0.0, 0.0], [230, 70, 70]), ([0.0, len, 0.0], [90, 200, 90]), ([0.0, 0.0, len], [80, 130, 235])] {
        if let Some(e) = pt(axis) {
            painter.line_segment([o, e], egui::Stroke::new(1.8, egui::Color32::from_rgb(color[0], color[1], color[2])));
        }
    }
    painter.circle_filled(o, 3.0, egui::Color32::WHITE);
    painter.circle_stroke(o, 3.0, egui::Stroke::new(1.0, egui::Color32::from_gray(45)));
    label(painter, o + egui::vec2(8.0, 10.0), "0 / 0 / 0");
}

fn label(painter: &egui::Painter, at: egui::Pos2, text: &str) {
    let font = egui::FontId::proportional(11.0);
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        painter.text(at + egui::vec2(dx, dy), egui::Align2::CENTER_TOP, text, font.clone(), egui::Color32::from_black_alpha(200));
    }
    painter.text(at, egui::Align2::CENTER_TOP, text, font, egui::Color32::WHITE);
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_on_the_point_of_view_draws_no_icon() {
        let from = Vec3::new(1.0, 2.0, 3.0);
        assert!(on_the_point_of_view([1.0, 2.0, 3.0], from, 100.0));
        assert!(on_the_point_of_view([1.0, 2.0, 3.0], from, 0.0));
        assert!(!on_the_point_of_view([1.0, 2.0, 203.0], from, 100.0));
    }
    use tessera_stage::{preset, LightSpec};

    fn view() -> GizmoView {
        let ctx = ModelContext { center: [0.0, 100.0, 0.0], radius: 200.0, ground_y: 0.0 };
        let mut camera = Camera::fit(Vec3::new(0.0, 100.0, 0.0), 200.0);
        camera.distance = 2500.0;
        GizmoView { camera, rect: [0.0, 0.0, 1000.0, 700.0], ctx }
    }

    #[test]
    fn the_centre_projects_to_the_middle_of_the_view() {
        let v = view();
        let s = project(&v.camera, v.rect, [0.0, 100.0, 0.0]).unwrap();
        assert!((s[0] - 500.0).abs() < 1.0 && (s[1] - 350.0).abs() < 1.0, "{s:?}");
    }

    #[test]
    fn the_sun_handle_is_found_where_it_is_drawn_and_nowhere_else() {
        let v = view();
        let state = preset("desert").unwrap();
        let hs = handles(&state, &v.ctx);
        assert_eq!(hs.len(), 1, "only the sun has a handle (the hemisphere does not)");
        let (h, p) = hs[0];
        assert_eq!(h, Handle::Sun(1));
        let s = project(&v.camera, v.rect, p).unwrap();
        assert_eq!(pick(&state, &v, [s[0] + 4.0, s[1] - 3.0]), Some(h));
        assert_eq!(pick(&state, &v, [s[0] + 80.0, s[1]]), None);
    }

    #[test]
    fn dragging_the_sun_turns_it_to_where_the_cursor_is() {
        let v = view();
        let mut state = preset("desert").unwrap();
        // Where the sun would be at azimuth 90, elevation 30: the cursor goes there.
        let target = sun_point(90.0, 30.0, &v.ctx);
        let s = project(&v.camera, v.rect, target).unwrap();
        assert!(drag_to(&mut state, &v, Handle::Sun(1), s));
        let LightKind::Directional { azimuth, elevation } = state.lighting[1].kind else { panic!() };
        assert!((azimuth - 90.0).abs() < 1.5 && (elevation - 30.0).abs() < 1.5, "{azimuth} {elevation}");
    }

    #[test]
    fn dragging_a_point_light_follows_the_cursor_in_the_plane_facing_the_camera() {
        let v = view();
        let mut state = preset("desert").unwrap();
        state.lighting.push(LightSpec::default_of("lamp", "point").unwrap());
        let i = state.lighting.len() - 1;
        let want = [0.5, 1.0, 0.25]; // model radii from the centre
        let world = to_world(want, Space::Model, &v.ctx);
        let s = project(&v.camera, v.rect, world).unwrap();
        assert!(drag_to(&mut state, &v, Handle::Position(i), s));
        let LightKind::Point { position } = state.lighting[i].kind else { panic!() };
        // The depth is kept (the plane faces the camera), so the other two numbers land close.
        let back = to_world(position, Space::Model, &v.ctx);
        let (a, b) = (project(&v.camera, v.rect, back).unwrap(), s);
        assert!((a[0] - b[0]).abs() < 3.0 && (a[1] - b[1]).abs() < 3.0, "{a:?} vs {b:?}");
    }

    #[test]
    fn a_shooting_camera_can_be_picked_and_dragged_by_its_position_and_its_target() {
        let v = view();
        let mut cams = vec![ShotCamera::new("a", "A"), ShotCamera::new("b", "B")];
        cams[1].position = [-1.5, 0.5, 1.5];
        let (eye, target) = cams[0].world_pose(&v.ctx);
        let s = project(&v.camera, v.rect, eye).unwrap();
        assert_eq!(pick_camera(&cams, None, &v, [s[0] + 3.0, s[1] + 2.0]), Some(CamHandle::Position(0)));
        let st = project(&v.camera, v.rect, target).unwrap();
        // Both cameras look at the same point: the nearer index wins, and it is a target handle.
        assert!(matches!(pick_camera(&cams, None, &v, st), Some(CamHandle::Target(_))));
        // The camera being looked through has no handles.
        assert_ne!(pick_camera(&cams, Some(0), &v, [s[0], s[1]]), Some(CamHandle::Position(0)));
        // Dragging the position to where the target is puts the camera on the plane facing the view.
        assert!(drag_camera(&mut cams, &v, CamHandle::Position(0), st));
        let (moved, _) = cams[0].world_pose(&v.ctx);
        let back = project(&v.camera, v.rect, moved).unwrap();
        assert!((back[0] - st[0]).abs() < 3.0 && (back[1] - st[1]).abs() < 3.0);
        assert!(!drag_camera(&mut cams, &v, CamHandle::Position(9), st));
    }

    #[test]
    fn spots_and_panels_have_a_position_and_a_target_handle() {
        let v = view();
        let mut state = preset("desert").unwrap();
        state.lighting.push(LightSpec::default_of("beam", "spot").unwrap());
        state.lighting.push(LightSpec::default_of("box", "area").unwrap());
        state.lighting[0].enabled = false;
        let hs = handles(&state, &v.ctx);
        // The sun, then a position and a target for each of the two.
        assert_eq!(hs.iter().map(|h| h.0).collect::<Vec<_>>(), vec![Handle::Sun(1), Handle::Position(2), Handle::Target(2), Handle::Position(3), Handle::Target(3)]);
        // A disabled light has none.
        state.lighting[3].enabled = false;
        assert_eq!(handles(&state, &v.ctx).len(), 3);
    }
}
