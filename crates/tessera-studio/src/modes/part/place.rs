//! Putting a sub-file where the pointer is: its ghost follows, stands on the surface under the
//! cursor with its top along the surface's front, and a click writes the line of type 1.

use super::picking::Drawn;
use super::*;
use std::collections::{HashMap, HashSet};
use tessera_core::math::{apply, mul, Mat};

/// Which way the top of what is placed points: out of the surface under the pointer, or along an axis.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Axis {
    #[default]
    Face,
    X,
    Y,
    Z,
}

pub const AXES: [Axis; 4] = [Axis::Face, Axis::X, Axis::Y, Axis::Z];

/// Where the pointer puts the origin, and the front of the surface there (towards the viewer).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: P3,
    pub normal: P3,
}

/// Up in LDraw: Y points down.
const UP: P3 = [0.0, -1.0, 0.0];

/// What is being placed.
#[derive(Debug, Default)]
pub struct Placing {
    pub file: String,
    /// What the file draws, in its own coordinates.
    pub ghost: Drawn,
    /// What the sub-files of the part draw: they are surfaces to stand on too.
    pub surfaces: HashMap<u64, Drawn>,
    pub axis: Axis,
    /// Degrees about the top.
    pub turn: f64,
    /// Scale across and along the top, in whole numbers: LDraw units for a primitive of radius 1.
    pub radius: u32,
    pub height: u32,
    pub spot: Option<Spot>,
    /// Wheel travel not yet worth a step.
    rest: f32,
}

impl Placing {
    pub fn new(file: String, ghost: Drawn, surfaces: HashMap<u64, Drawn>) -> Placing {
        Placing { file, ghost, surfaces, radius: 1, height: 1, ..Placing::default() }
    }

    pub fn up(&self) -> P3 {
        match self.axis {
            Axis::Face => self.spot.map_or(UP, |s| s.normal),
            Axis::X => [1.0, 0.0, 0.0],
            Axis::Y => UP,
            Axis::Z => [0.0, 0.0, -1.0],
        }
    }

    /// The matrix of the line to write, once the pointer is somewhere.
    pub fn matrix(&self) -> Option<Mat> {
        let at = self.spot?.at;
        let (r, h) = (self.radius as f64, self.height as f64);
        let (s, c) = self.turn.to_radians().sin_cos();
        // sized in its own axes, then turned about its top, then stood up
        let local = [c * r, 0.0, s * r, 0.0, 0.0, h, 0.0, 0.0, -s * r, 0.0, c * r, 0.0];
        let mut m = mul(&stand(self.up()), &local).map(tidy);
        (m[3], m[7], m[11]) = (at[0], at[1], at[2]);
        Some(m)
    }

    /// `lines` of wheel: one step each, on the height or across.
    pub fn wheel(&mut self, lines: f32, height: bool) {
        self.rest += lines;
        let steps = self.rest.trunc() as i64;
        self.rest -= steps as f32;
        let value = if height { &mut self.height } else { &mut self.radius };
        *value = (*value as i64 + steps).clamp(1, 1000) as u32;
    }

    pub fn turn_by(&mut self, degrees: f64) {
        self.turn = (self.turn + degrees).rem_euclid(360.0);
    }

    /// An axis asked again goes back to the surface.
    pub fn toggle(&mut self, axis: Axis) {
        self.axis = if self.axis == axis { Axis::Face } else { axis };
    }
}

fn tidy(v: f64) -> f64 {
    (v * 1e4).round() / 1e4 + 0.0
}

fn sub(a: P3, b: P3) -> P3 {
    std::array::from_fn(|k| a[k] - b[k])
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: P3) -> Option<P3> {
    let len = dot(a, a).sqrt();
    (len > 1e-9).then(|| a.map(|v| v / len))
}

/// The shortest rotation taking the top of a primitive (`-Y`) to `up`.
fn stand(up: P3) -> Mat {
    let cos = dot(UP, up);
    if cos < -1.0 + 1e-9 {
        // upside down: half a turn about X
        return [1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0];
    }
    let v = cross(UP, up);
    let k = 1.0 / (1.0 + cos);
    let [x, y, z] = v;
    [
        cos + k * x * x, k * x * y - z, k * x * z + y, 0.0,
        k * x * y + z, cos + k * y * y, k * y * z - x, 0.0,
        k * x * z - y, k * y * z + x, cos + k * z * z, 0.0,
    ]
}

/// The nearest surface of the part under the cursor: where the ray meets it, and its front.
fn surface(doc: &PartDoc, hidden: &HashSet<u64>, surfaces: &HashMap<u64, Drawn>, cam: &Camera, rect: [f32; 4], cursor: [f32; 2]) -> Option<Spot> {
    let ndc = ((cursor[0] - rect[0]) / rect[2] * 2.0 - 1.0, 1.0 - (cursor[1] - rect[1]) / rect[3] * 2.0);
    let (o, d) = cam.ray(ndc, rect[2] / rect[3]);
    let o: P3 = [o.x as f64, -o.y as f64, -o.z as f64];
    let d: P3 = [d.x as f64, -d.y as f64, -d.z as f64];
    let mut best: Option<(f64, Spot)> = None;
    let mut meet = |t: [P3; 3]| {
        let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
        let p = cross(d, e2);
        let det = dot(e1, p);
        if det.abs() < 1e-12 {
            return;
        }
        let s = sub(o, t[0]);
        let u = dot(s, p) / det;
        let q = cross(s, e1);
        let v = dot(d, q) / det;
        let along = dot(e2, q) / det;
        if u < -1e-6 || v < -1e-6 || u + v > 1.0 + 1e-6 || along <= 0.0 || best.is_some_and(|(b, _)| along >= b) {
            return;
        }
        let Some(mut normal) = unit(cross(e1, e2)) else { return };
        if dot(normal, d) > 0.0 {
            normal = normal.map(|v| -v);
        }
        best = Some((along, Spot { at: std::array::from_fn(|k| o[k] + d[k] * along), normal }));
    };
    for (id, prim) in doc.prims().filter(|(id, _)| !hidden.contains(id)) {
        match prim {
            Prim::Tri { p, .. } => meet(*p),
            Prim::Quad { p, .. } => {
                meet([p[0], p[1], p[2]]);
                meet([p[0], p[2], p[3]]);
            }
            Prim::Ref { .. } => surfaces.get(&id).into_iter().flat_map(|s| &s.tris).for_each(|t| meet(*t)),
            _ => {}
        }
    }
    best.map(|(_, s)| s)
}

/// The place the cursor stands for: a corner of the part under it, else the surface in front on the
/// grid, else the grid on the horizontal plane at `level`.
#[allow(clippy::too_many_arguments)]
pub fn spot(doc: &PartDoc, hidden: &HashSet<u64>, surfaces: &HashMap<u64, Drawn>, cam: &Camera, rect: [f32; 4], cursor: [f32; 2], level: P3, grid: f64, catch: Magnets) -> Option<Spot> {
    let under = surface(doc, hidden, surfaces, cam, rect, cursor);
    let caught = drawing::snap_cursor(doc, hidden, &[], cam, rect, cursor, level, grid, catch);
    if let Some((at, drawing::Snap::Corner | drawing::Snap::Middle | drawing::Snap::Centre)) = caught {
        return Some(Spot { at, normal: under.map_or(UP, |s| s.normal) });
    }
    match under {
        Some(Spot { at, normal }) => {
            // on the grid, and back onto the surface
            let on = snap_point(at, grid);
            let on = if catch.guides { guides::level_with(cam, rect, cursor, on, &guides::anchors(doc, hidden)).0 } else { on };
            let off = dot(sub(on, at), normal);
            Some(Spot { at: std::array::from_fn(|k| tidy(on[k] - normal[k] * off)), normal })
        }
        None => drawing::snap_cursor(doc, hidden, &[], cam, rect, cursor, level, grid, Magnets::OFF).map(|(at, _)| Spot { at, normal: UP }),
    }
}

/// A note beside a point of the view, on the side where there is room.
pub fn note(painter: &egui::Painter, at: egui::Pos2, text: String, edge: egui::Color32) {
    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(11.5), egui::Color32::WHITE);
    let size = galley.size() + egui::vec2(16.0, 10.0);
    let clip = painter.clip_rect();
    let x = if at.x + 20.0 + size.x > clip.right() { at.x - 20.0 - size.x } else { at.x + 20.0 };
    let place = egui::Rect::from_min_size(egui::pos2(x, (at.y - 34.0).max(clip.top() + 2.0)), size);
    painter.rect(place, 6.0, egui::Color32::from_rgb(43, 45, 53), egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    painter.galley(place.min + egui::vec2(8.0, 5.0), galley, egui::Color32::WHITE);
}

/// The ghost in one view: its surfaces and lines, a dot at the origin and a stem along the top.
pub fn draw(painter: &egui::Painter, ppp: f32, cam: &Camera, rect: [f32; 4], placing: &Placing) {
    let Some(m) = placing.matrix() else { return };
    let amber = egui::Color32::from_rgb(255, 179, 0);
    let at = |q: P3| project(cam, rect, apply(&m, q[0], q[1], q[2])).map(|s| egui::pos2(s[0] / ppp, s[1] / ppp));
    let fill = amber.gamma_multiply(0.35);
    let mut mesh = egui::Mesh::default();
    for t in &placing.ghost.tris {
        let (Some(a), Some(b), Some(c)) = (at(t[0]), at(t[1]), at(t[2])) else { continue };
        let base = mesh.vertices.len() as u32;
        for p in [a, b, c] {
            mesh.colored_vertex(p, fill);
        }
        mesh.add_triangle(base, base + 1, base + 2);
    }
    painter.add(mesh);
    for [a, b] in &placing.ghost.lines {
        if let (Some(a), Some(b)) = (at(*a), at(*b)) {
            painter.line_segment([a, b], egui::Stroke::new(1.5, amber));
        }
    }
    let Some(spot) = placing.spot else { return };
    let screen = |p: P3| project(cam, rect, p).map(|s| egui::pos2(s[0] / ppp, s[1] / ppp));
    let Some(centre) = screen(spot.at) else { return };
    // as long on screen whatever the zoom
    let reach = (cam.distance * (cam.fov * 0.5).tan() * 0.2) as f64;
    let up = placing.up();
    if let Some(tip) = screen(std::array::from_fn(|k| spot.at[k] + up[k] * reach)) {
        painter.add(egui::Shape::dashed_line(&[centre, tip], egui::Stroke::new(2.0, egui::Color32::from_rgb(95, 208, 104)), 5.0, 4.0));
    }
    painter.circle(centre, 4.0, amber, egui::Stroke::new(1.5, egui::Color32::from_gray(30)));
    note(painter, centre, ta("place.label", &[&placing.file, &placing.radius.to_string(), &placing.height.to_string()]), amber);
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: [f32; 4] = [0.0, 0.0, 800.0, 600.0];

    fn from_above() -> Camera {
        let mut c = Camera::fit(Vec3::ZERO, 40.0);
        c.pitch = 89f32.to_radians();
        c.yaw = 0.0;
        c
    }

    fn placing(spot: Spot) -> Placing {
        let mut p = Placing::new("stud.dat".into(), Drawn::default(), Default::default());
        p.spot = Some(spot);
        p
    }

    /// Where the top of a primitive ends up.
    fn top(m: &Mat) -> P3 {
        let o = [m[3], m[7], m[11]];
        sub(apply(m, 0.0, -1.0, 0.0), o)
    }

    #[test]
    fn the_top_follows_the_front_of_the_surface() {
        for normal in [UP, [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [-0.6, -0.8, 0.0]] {
            let m = placing(Spot { at: [10.0, 0.0, 20.0], normal }).matrix().unwrap();
            let up = top(&m);
            assert!((0..3).all(|k| (up[k] - normal[k]).abs() < 1e-3), "{normal:?} -> {up:?}");
            assert!(tessera_core::math::det(&m) > 0.0, "mirrored for {normal:?}");
        }
        // standing the usual way, nothing but the place
        assert_eq!(placing(Spot { at: [10.0, 0.0, 20.0], normal: UP }).matrix(), Some([1., 0., 0., 10., 0., 1., 0., 0., 0., 0., 1., 20.]));
    }

    #[test]
    fn the_wheel_sizes_by_whole_steps_and_the_axis_can_be_forced() {
        let mut p = placing(Spot { at: [0.0; 3], normal: [1.0, 0.0, 0.0] });
        p.wheel(0.4, false);
        assert_eq!(p.radius, 1);
        p.wheel(2.0, false);
        p.wheel(1.0, true);
        p.wheel(-10.0, true);
        assert_eq!((p.radius, p.height), (3, 1));
        let m = p.matrix().unwrap();
        // across is 3, along the top 1
        assert!((dot(sub(apply(&m, 1.0, 0.0, 0.0), [0.0; 3]), sub(apply(&m, 1.0, 0.0, 0.0), [0.0; 3])).sqrt() - 3.0).abs() < 1e-3);
        p.toggle(Axis::Y);
        assert_eq!(p.up(), UP);
        p.toggle(Axis::Y);
        assert_eq!(p.up(), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn the_pointer_stands_on_the_surface_in_front_on_the_grid() {
        // a floor at y = 0 and a smaller shelf above it at y = -10
        let doc = PartDoc::from_text("4 16 -30 0 -30 30 0 -30 30 0 30 -30 0 30\n4 16 -8 -10 -8 8 -10 -8 8 -10 8 -8 -10 8\n");
        let c = from_above();
        let at = |p: P3| spot(&doc, &Default::default(), &Default::default(), &c, RECT, project(&c, RECT, p).unwrap(), [0.0; 3], 1.0, Magnets::OFF).unwrap();
        let on_shelf = at([3.2, -10.0, 2.9]);
        assert_eq!(on_shelf.at, [3.0, -10.0, 3.0]);
        assert_eq!(on_shelf.normal, UP);
        assert_eq!(at([20.0, 0.0, 12.0]).at, [20.0, 0.0, 12.0]);
        // off the part: the plane at that height
        assert_eq!(at([35.0, 0.0, 0.0]).at, [35.0, 0.0, 0.0]);
    }
}
