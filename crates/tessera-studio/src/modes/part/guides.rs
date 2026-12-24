//! Helps for tracing a part to scale: the six flat views, their rulers, the things the pointer can
//! catch, the reference pictures laid on a view, and lining up what is selected.

use super::*;
use std::collections::BTreeSet;
use std::f32::consts::{FRAC_PI_2, PI};

/// What a view shows: the free camera, or one of the six flat faces.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum ViewKind {
    Persp,
    Top,
    Bottom,
    Front,
    Back,
    Right,
    Left,
}

impl ViewKind {
    /// The four views of the 2 x 2 layout until others are chosen.
    pub const DEFAULT: [ViewKind; 4] = [ViewKind::Persp, ViewKind::Top, ViewKind::Front, ViewKind::Right];
    pub const ALL: [ViewKind; 7] = [ViewKind::Persp, ViewKind::Top, ViewKind::Bottom, ViewKind::Front, ViewKind::Back, ViewKind::Right, ViewKind::Left];

    pub fn label(self) -> &'static str {
        match self {
            ViewKind::Persp => "view.persp",
            ViewKind::Top => "view.top",
            ViewKind::Bottom => "view.bottom",
            ViewKind::Front => "view.front",
            ViewKind::Back => "view.back",
            ViewKind::Right => "view.right",
            ViewKind::Left => "view.left",
        }
    }

    /// The name a tutorial pack uses.
    pub fn parse(name: &str) -> Option<ViewKind> {
        ViewKind::ALL.into_iter().find(|v| v.label().strip_prefix("view.") == Some(name))
    }

    /// Yaw and pitch of the camera; `None` for the free view.
    pub fn angles(self) -> Option<(f32, f32)> {
        let up = 89f32.to_radians();
        Some(match self {
            ViewKind::Persp => return None,
            ViewKind::Top => (0.0, up),
            ViewKind::Bottom => (0.0, -up),
            ViewKind::Front => (0.0, 0.0),
            ViewKind::Back => (PI, 0.0),
            ViewKind::Right => (FRAC_PI_2, 0.0),
            ViewKind::Left => (-FRAC_PI_2, 0.0),
        })
    }
}

/// Whether the camera is one of the flat views (a near-zero field of view).
pub fn is_flat(cam: &Camera) -> bool {
    cam.fov < 2f32.to_radians()
}

/// The two directions of a flat view: which LDraw axis runs across the screen and which down it,
/// with the pixels a unit takes (negative when the axis runs leftwards or upwards).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axes {
    pub h: usize,
    pub v: usize,
    pub per_h: f32,
    pub per_v: f32,
    /// Where the point `at` stands on screen.
    pub at: P3,
    pub origin: [f32; 2],
}

impl Axes {
    pub fn of(cam: &Camera, rect: [f32; 4]) -> Option<Axes> {
        let t = cam.target;
        let at = [t.x as f64, -t.y as f64, -t.z as f64];
        let origin = project(cam, rect, at)?;
        let mut step = [[0.0f32; 2]; 3];
        for (axis, s) in step.iter_mut().enumerate() {
            let mut p = at;
            p[axis] += 10.0;
            let q = project(cam, rect, p)?;
            *s = [(q[0] - origin[0]) / 10.0, (q[1] - origin[1]) / 10.0];
        }
        let most = |i: usize| (0..3).max_by(|a, b| step[*a][i].abs().total_cmp(&step[*b][i].abs())).unwrap_or(0);
        let (h, v) = (most(0), most(1));
        Some(Axes { h, v, per_h: step[h][0], per_v: step[v][1], at, origin })
    }

    /// The value of the horizontal axis at the screen column `x`, and of the vertical one at `y`.
    pub fn value(&self, x: f32, y: f32) -> (f64, f64) {
        (self.at[self.h] + ((x - self.origin[0]) / self.per_h) as f64, self.at[self.v] + ((y - self.origin[1]) / self.per_v) as f64)
    }

    pub fn screen(&self, h: f64, v: f64) -> [f32; 2] {
        [self.origin[0] + (h - self.at[self.h]) as f32 * self.per_h, self.origin[1] + (v - self.at[self.v]) as f32 * self.per_v]
    }
}

pub const AXIS_NAMES: [&str; 3] = ["X", "Y", "Z"];

/// What the pointer catches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Magnets {
    pub corner: bool,
    /// The middle of an edge.
    pub middle: bool,
    /// The middle of a face.
    pub face: bool,
    /// The origin of a sub-file (the middle of a stud).
    pub piece: bool,
    pub edge: bool,
    /// Level with a point already there, in the flat views.
    pub guides: bool,
}

impl Magnets {
    pub const OFF: Magnets = Magnets { corner: false, middle: false, face: false, piece: false, edge: false, guides: false };
    /// Corners and edges only.
    #[cfg(test)]
    pub const BASIC: Magnets = Magnets { corner: true, edge: true, ..Magnets::OFF };
}

impl Default for Magnets {
    fn default() -> Magnets {
        Magnets { corner: true, middle: true, face: true, piece: true, edge: true, guides: true }
    }
}

/// The points a pointer may stand level with: corners of the lines and origins of the sub-files.
pub fn anchors(doc: &PartDoc, hidden: &std::collections::HashSet<u64>) -> Vec<P3> {
    doc.prims()
        .filter(|(id, _)| !hidden.contains(id))
        .flat_map(|(_, p)| {
            let mut pts = p.points();
            if matches!(p, Prim::Cond { .. }) {
                pts.truncate(2);
            }
            pts
        })
        .collect()
}

/// `free` brought level with the anchors that are within a few pixels, across and down separately.
pub fn level_with(cam: &Camera, rect: [f32; 4], cursor: [f32; 2], free: P3, anchors: &[P3]) -> (P3, bool) {
    const REACH: f32 = 7.0;
    let Some(axes) = Axes::of(cam, rect).filter(|_| is_flat(cam)) else { return (free, false) };
    let mut out = free;
    let mut caught = false;
    for (axis, screen) in [(axes.h, 0), (axes.v, 1)] {
        let near = anchors
            .iter()
            .filter_map(|a| project(cam, rect, *a).map(|s| ((s[screen] - cursor[screen]).abs(), a[axis])))
            .filter(|(d, _)| *d <= REACH)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, value)) = near {
            out[axis] = value;
            caught = true;
        }
    }
    (out, caught)
}

/// A picture laid on a flat view, to trace over.
#[derive(Clone)]
pub struct RefImage {
    pub name: String,
    pub pixels: std::sync::Arc<egui::ColorImage>,
    pub texture: Option<egui::TextureHandle>,
    pub opacity: f32,
    /// How wide the picture is, in LDraw units.
    pub width: f64,
    /// Where its middle stands, along the two axes of the view.
    pub centre: [f64; 2],
    pub locked: bool,
    /// Put aside without being taken off.
    pub hidden: bool,
    /// Quarter turns clockwise and mirroring already applied to the pixels.
    pub turns: u8,
    pub mirrored: bool,
}

impl RefImage {
    /// Reads a PNG or JPEG. `width` is in LDraw units.
    pub fn read(name: &str, bytes: &[u8], width: f64, centre: [f64; 2]) -> Result<RefImage, String> {
        let img = image::load_from_memory(bytes).map_err(|e| format!("{name}: {e}"))?;
        // larger than a texture may be
        let img = if img.width().max(img.height()) > 4096 { img.thumbnail(4096, 4096) } else { img };
        let rgba = img.to_rgba8();
        let pixels = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
        Ok(RefImage { name: name.to_string(), pixels: std::sync::Arc::new(pixels), texture: None, opacity: 0.5, width, centre, locked: true, hidden: false, turns: 0, mirrored: false })
    }

    pub fn height(&self) -> f64 {
        self.width * self.pixels.size[1] as f64 / self.pixels.size[0].max(1) as f64
    }

    /// A quarter turn clockwise, the picture keeping its scale.
    pub fn rotate(&mut self) {
        let [w, h] = self.pixels.size;
        let mut out = Vec::with_capacity(w * h);
        for y in 0..w {
            for x in 0..h {
                out.push(self.pixels.pixels[(h - 1 - x) * w + y]);
            }
        }
        self.width *= h as f64 / w.max(1) as f64;
        self.pixels = std::sync::Arc::new(egui::ColorImage::new([h, w], out));
        self.turns = (self.turns + if self.mirrored { 3 } else { 1 }) % 4;
        self.texture = None;
    }

    /// Left for right.
    pub fn mirror(&mut self) {
        let w = self.pixels.size[0].max(1);
        let mut out = self.pixels.pixels.clone();
        out.chunks_mut(w).for_each(|row| row.reverse());
        self.pixels = std::sync::Arc::new(egui::ColorImage::new(self.pixels.size, out));
        self.mirrored = !self.mirrored;
        self.texture = None;
    }

    /// Resizes so that two points picked on the picture are `wanted` units apart, the first staying put.
    pub fn calibrate(&mut self, a: [f64; 2], b: [f64; 2], wanted: f64) -> bool {
        let now = (b[0] - a[0]).hypot(b[1] - a[1]);
        if now < 1e-6 || wanted <= 0.0 {
            return false;
        }
        let f = wanted / now;
        self.width *= f;
        self.centre = std::array::from_fn(|k| a[k] + (self.centre[k] - a[k]) * f);
        true
    }
}

/// Centres the flat views on the part and its pictures, with room around: the free view's framing
/// is off centre and too tight for the narrow cells of a 2 x 2 layout.
pub fn frame<'a>(cam: &mut Camera, points: &[Vec3], refs: impl Iterator<Item = (ViewKind, &'a RefImage)>, aspect: f32) {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let mut take = |p: Vec3| {
        lo = lo.min(p);
        hi = hi.max(p);
    };
    points.iter().for_each(|p| take(*p));
    for (kind, r) in refs {
        // the picture's box, in the two directions its view shows (world space: Y and Z are turned)
        let (h, v) = match kind {
            ViewKind::Top | ViewKind::Bottom => (0, 2),
            ViewKind::Right | ViewKind::Left => (2, 1),
            _ => (0, 1),
        };
        for side in [-0.5, 0.5] {
            let mut at = [0.0f64; 3];
            at[h] = r.centre[0] + side * r.width;
            at[v] = r.centre[1] + side * r.height();
            take(Vec3::new(at[0] as f32, -at[1] as f32, -at[2] as f32));
        }
    }
    // an empty part with no picture: room for a small brick
    if lo.x > hi.x {
        (lo, hi) = (Vec3::splat(-30.0), Vec3::splat(30.0));
    }
    cam.target = (lo + hi) * 0.5;
    // the sphere is fitted to the height of a cell: step back when it is narrower than that
    cam.distance = Camera::fit(cam.target, ((hi - lo).length() * 0.5).max(40.0)).distance * 1.45 / aspect.clamp(0.3, 1.0); // 1.45: room for the rulers
}

// ------------------------------------------------------------ lining up

/// Which end of the selection the others are brought to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To {
    Min,
    Middle,
    Max,
}

/// The middle of a line: that of its box (of a sub-file, its origin).
pub fn middle(p: &Prim) -> P3 {
    let (lo, hi) = bounds([p]);
    std::array::from_fn(|k| (lo[k] + hi[k]) * 0.5)
}

fn bounds<'a>(prims: impl IntoIterator<Item = &'a Prim>) -> (P3, P3) {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in prims {
        for q in p.points() {
            for k in 0..3 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
    }
    (lo, hi)
}

pub fn moved(p: &Prim, by: P3) -> Prim {
    let mut p = p.clone();
    match &mut p {
        Prim::Ref { matrix, .. } => {
            matrix[3] += by[0];
            matrix[7] += by[1];
            matrix[11] += by[2];
        }
        other => other.points_mut().into_iter().for_each(|q| *q = std::array::from_fn(|k| q[k] + by[k])),
    }
    p
}

fn chosen(doc: &PartDoc, ids: &[u64]) -> Vec<(u64, Prim)> {
    ids.iter().filter_map(|id| doc.get(*id).map(|p| (*id, p.clone()))).collect()
}

/// The lines of the selection brought level along `axis`.
pub fn align(doc: &PartDoc, ids: &[u64], axis: usize, to: To) -> Vec<(u64, Prim)> {
    let lines = chosen(doc, ids);
    let (lo, hi) = bounds(lines.iter().map(|l| &l.1));
    lines
        .iter()
        .map(|(id, p)| {
            let (a, b) = bounds([p]);
            let by = match to {
                To::Min => lo[axis] - a[axis],
                To::Max => hi[axis] - b[axis],
                To::Middle => (lo[axis] + hi[axis] - a[axis] - b[axis]) * 0.5,
            };
            let mut step = [0.0; 3];
            step[axis] = by;
            (*id, moved(p, step))
        })
        .collect()
}

/// The whole selection moved, across (X and Z), onto the middle of the rest of the part.
pub fn centre_on_rest(doc: &PartDoc, ids: &[u64]) -> Vec<(u64, Prim)> {
    let lines = chosen(doc, ids);
    let held: BTreeSet<u64> = ids.iter().copied().collect();
    let rest: Vec<&Prim> = doc.prims().filter(|(id, p)| !held.contains(id) && !matches!(p, Prim::Ref { .. })).map(|(_, p)| p).collect();
    if lines.is_empty() || rest.is_empty() {
        return Vec::new();
    }
    let ((a, b), (c, d)) = (bounds(lines.iter().map(|l| &l.1)), bounds(rest));
    let by = [(c[0] + d[0] - a[0] - b[0]) * 0.5, 0.0, (c[2] + d[2] - a[2] - b[2]) * 0.5];
    lines.iter().map(|(id, p)| (*id, moved(p, by))).collect()
}

/// The selection laid out in rows and columns `step` apart (X then Z) about its middle, keeping as
/// many columns as it has now.
pub fn distribute(doc: &PartDoc, ids: &[u64], step: [f64; 2]) -> Vec<(u64, Prim)> {
    let mut lines = chosen(doc, ids);
    if lines.len() < 2 {
        return Vec::new();
    }
    let (lo, hi) = bounds(lines.iter().map(|l| &l.1));
    // columns: the places along X that are apart by more than half a step
    let mut xs: Vec<f64> = lines.iter().map(|l| middle(&l.1)[0]).collect();
    xs.sort_by(f64::total_cmp);
    let columns = 1 + xs.windows(2).filter(|w| w[1] - w[0] > step[0].abs() * 0.5).count();
    let rows = lines.len().div_ceil(columns);
    lines.sort_by(|a, b| middle(&a.1)[2].total_cmp(&middle(&b.1)[2]));
    for row in lines.chunks_mut(columns) {
        row.sort_by(|a, b| middle(&a.1)[0].total_cmp(&middle(&b.1)[0]));
    }
    let centre = [(lo[0] + hi[0]) * 0.5, (lo[2] + hi[2]) * 0.5];
    lines
        .iter()
        .enumerate()
        .map(|(i, (id, p))| {
            let (c, r) = ((i % columns) as f64, (i / columns) as f64);
            let want = [centre[0] + (c - (columns - 1) as f64 * 0.5) * step[0], centre[1] + (r - (rows - 1) as f64 * 0.5) * step[1]];
            let m = middle(p);
            (*id, moved(p, [want[0] - m[0], 0.0, want[1] - m[2]]))
        })
        .collect()
}

/// The sizes of a sub-file along its three axes, negative where the matrix mirrors a straight one.
pub fn scales(m: &tessera_core::math::Mat) -> [f64; 3] {
    std::array::from_fn(|i| {
        let length = (0..3).map(|r| m[r * 4 + i] * m[r * 4 + i]).sum::<f64>().sqrt();
        if m[i * 4 + i] < 0.0 { -length } else { length }
    })
}

/// The matrix (3 x 3, by rows) with its axes brought to the sizes `to`.
pub fn scaled(m: &tessera_core::math::Mat, to: [f64; 3]) -> Option<[f64; 9]> {
    let now = scales(m);
    if now.iter().any(|v| v.abs() < 1e-9) || to.iter().any(|v| v.abs() < 1e-9) {
        return None;
    }
    Some(std::array::from_fn(|k| m[(k / 3) * 4 + k % 3] * to[k % 3] / now[k % 3]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: [f32; 4] = [0.0, 0.0, 800.0, 600.0];

    fn flat(kind: ViewKind) -> Camera {
        let mut main = Camera::fit(Vec3::ZERO, 60.0);
        main.pitch = 0.4;
        view_slots(ViewLayout::One, [kind; 4], &main, RECT)[0].camera
    }

    #[test]
    fn a_picture_turns_and_mirrors_without_changing_its_scale() {
        let pixel = |n: u8| egui::Color32::from_gray(n);
        let mut r = RefImage { name: String::new(), pixels: std::sync::Arc::new(egui::ColorImage::new([2, 1], vec![pixel(1), pixel(2)])), texture: None, opacity: 1.0, width: 40.0, centre: [0.0; 2], locked: true, hidden: false, turns: 0, mirrored: false };
        r.rotate();
        assert_eq!((r.pixels.size, r.width, r.height()), ([1, 2], 20.0, 40.0));
        assert_eq!(r.pixels.pixels, vec![pixel(1), pixel(2)]);
        r.rotate();
        assert_eq!(r.pixels.pixels, vec![pixel(2), pixel(1)]);
        r.mirror();
        assert_eq!((r.pixels.pixels.clone(), r.turns, r.mirrored), (vec![pixel(1), pixel(2)], 2, true));
    }

    #[test]
    fn each_flat_view_shows_two_axes() {
        for (kind, h, right, v, down) in [(ViewKind::Top, 0, true, 2, false), (ViewKind::Front, 0, true, 1, true), (ViewKind::Back, 0, false, 1, true), (ViewKind::Right, 2, true, 1, true), (ViewKind::Left, 2, false, 1, true), (ViewKind::Bottom, 0, true, 2, true)] {
            let a = Axes::of(&flat(kind), RECT).unwrap();
            assert_eq!((a.h, a.per_h > 0.0, a.v, a.per_v > 0.0), (h, right, v, down), "{kind:?}");
            let s = a.screen(a.at[a.h] + 10.0, a.at[a.v]);
            assert!((a.value(s[0], s[1]).0 - a.at[a.h] - 10.0).abs() < 1e-3);
        }
    }

    #[test]
    fn the_pointer_comes_level_with_a_point_near_across_or_down() {
        let cam = flat(ViewKind::Top);
        let a = Axes::of(&cam, RECT).unwrap();
        let s = a.screen(10.0, 30.0);
        let (at, caught) = level_with(&cam, RECT, [s[0] + 3.0, s[1]], [10.6, 0.0, 30.0], &[[10.0, 0.0, -10.0]]);
        assert!(caught && at[0] == 10.0 && at[2] == 30.0);
    }

    #[test]
    fn a_selection_lines_up_spreads_and_centres() {
        let doc = PartDoc::from_text("4 16 -40 0 -20 40 0 -20 40 0 20 -40 0 20\n1 16 -5 0 1 1 0 0 0 1 0 0 0 1 stud.dat\n1 16 9 0 3 1 0 0 0 1 0 0 0 1 stud.dat\n");
        let ids: Vec<u64> = doc.prims().map(|(i, _)| i).skip(1).collect();
        let level = align(&doc, &ids, 2, To::Middle);
        assert!(level.iter().all(|(_, p)| middle(p)[2] == 2.0));
        let spread = distribute(&doc, &ids, [20.0, 20.0]);
        assert_eq!(spread.iter().map(|(_, p)| middle(p)[0]).collect::<Vec<_>>(), [-8.0, 12.0]);
        let centred = centre_on_rest(&doc, &ids);
        assert_eq!(centred.iter().map(|(_, p)| middle(p)[0]).collect::<Vec<_>>(), [-7.0, 7.0]);
    }

    #[test]
    fn a_picture_is_calibrated_on_two_points() {
        let mut png = Vec::new();
        image::RgbaImage::new(4, 2).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let mut r = RefImage::read("a.png", &png, 40.0, [0.0, 0.0]).unwrap();
        assert_eq!(r.height(), 20.0);
        assert!(r.calibrate([-20.0, 0.0], [0.0, 0.0], 40.0));
        assert_eq!((r.width, r.centre), (80.0, [20.0, 0.0]));
    }

    #[test]
    fn the_sizes_of_a_sub_file_keep_their_sign() {
        let m = [1., 0., 0., 0., 0., -5., 0., 4., 0., 0., 1., 0.];
        assert_eq!(scales(&m), [1.0, -5.0, 1.0]);
        assert_eq!(scaled(&m, [1.0, -10.0, 1.0]).unwrap()[4], -10.0);
    }
}
