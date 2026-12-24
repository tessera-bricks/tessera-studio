//! The plate under the part: one square per stud on the ground, one line per plate of height in the
//! side views, and the size of the part in studs and plates. Only drawn: never picked nor saved.

use super::occlude::Occlusion;
use super::*;
use tessera_core::math::{apply, from_ldraw, mul, Mat};
use tessera_core::{Command, Source};

/// A stud, and the height of a plate and of a brick, in LDraw units.
const STUD: f64 = 20.0;
const PLATE: f64 = 8.0;
/// The pitch of Technic holes and beams, half a stud.
const TECHNIC: f64 = 10.0;
const BRICK_PLATES: usize = 3;
/// Cells shown around the part.
const MARGIN: usize = 2;
/// A part wider than this has no plate, and one with more cells than the other has no stud circles.
const MAX_SIDE: usize = 100;
const MAX_ROUND: usize = 1600;

/// Where the lines of the grid stand about the origin: through 0/0/0 (a corner of the cells, false), or
/// half a stud off (0/0/0 at the middle of a cell, true). A preference of the view, the same for X and Z.
static CENTRED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(super) fn centred() -> bool {
    CENTRED.load(std::sync::atomic::Ordering::Relaxed)
}

pub(super) fn set_centred(on: bool) {
    CENTRED.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The box of the part without its studs, in LDraw coordinates (Y runs down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Extent {
    pub lo: P3,
    pub hi: P3,
}

impl Extent {
    /// Width and depth in studs, height in plates.
    pub(super) fn size(&self) -> [f64; 3] {
        [(self.hi[0] - self.lo[0]) / STUD, (self.hi[2] - self.lo[2]) / STUD, (self.hi[1] - self.lo[1]) / PLATE]
    }

    /// The cells the part stands on along axis `k` (0: X, 2: Z): where the first one starts, and how
    /// many. The grid is fixed to the origin of the part, a crossing of its lines at 0/0/0, whatever
    /// the part holds; the cells only reach as far as the part does.
    fn cells(&self, k: usize) -> (f64, usize) {
        let phase = if centred() { STUD * 0.5 } else { 0.0 };
        let start = ((self.lo[k] - phase) / STUD + 1e-6).floor() * STUD + phase;
        let count = ((self.hi[k] - start) / STUD - 1e-3).ceil().max(1.0) as usize;
        (start, count)
    }
}

/// An empty part: a 2 x 4 about the origin, on the ground.
const EMPTY: Extent = Extent { lo: [-40.0, 0.0, -20.0], hi: [40.0, 0.0, 20.0] };

fn is_stud(file: &str) -> bool {
    let name = file.rsplit(['/', '\\']).next().unwrap_or(file).to_ascii_lowercase();
    name.starts_with("stud") || name.starts_with("stug")
}

struct Grow(Option<Extent>);

impl Grow {
    fn take(&mut self, p: P3) {
        let e = self.0.get_or_insert(Extent { lo: p, hi: p });
        for k in 0..3 {
            e.lo[k] = e.lo[k].min(p[k]);
            e.hi[k] = e.hi[k].max(p[k]);
        }
    }

    fn file<S: Source>(&mut self, resolver: &mut FileResolver<S>, file: &str, matrix: &Mat, depth: usize) {
        if depth >= 16 || is_stud(file) {
            return;
        }
        let Ok(Some(found)) = resolver.resolve(file) else { return };
        for command in &found.commands {
            let points: &[f32] = match command {
                Command::SubFile { matrix: m, file, .. } => {
                    self.file(resolver, file, &mul(matrix, &from_ldraw(m)), depth + 1);
                    continue;
                }
                Command::Line { points, .. } => &points[..6],
                Command::Triangle { points, .. } => &points[..9],
                Command::Quad { points, .. } => &points[..12],
                _ => continue,
            };
            for p in points.chunks_exact(3) {
                self.take(apply(matrix, p[0] as f64, p[1] as f64, p[2] as f64));
            }
        }
    }
}

/// The extent of the part, studs left out; `None` when nothing is drawn.
pub(super) fn extent<S: Source>(doc: &PartDoc, resolver: &mut FileResolver<S>) -> Option<Extent> {
    let mut out = Grow(None);
    for (_, prim) in doc.prims() {
        match prim {
            Prim::Ref { matrix, file, .. } => out.file(resolver, file, matrix, 0),
            // the control points of a conditional line are not on the part
            Prim::Cond { p, .. } => p[..2].iter().for_each(|q| out.take(*q)),
            _ => prim.points().into_iter().for_each(|q| out.take(q)),
        }
    }
    out.0
}

/// A figure in studs or plates: whole, else with what is left.
pub(super) fn figure(v: f64) -> String {
    let v = (v * 100.0).round() / 100.0;
    let text = format!("{}", v + 0.0);
    text.replace('.', &t("plate.decimal"))
}

/// "2 × 4 studs · 3 plates", the smaller side first as parts are named.
fn words(e: &Extent) -> String {
    let [w, d, h] = e.size();
    let plates = if (h - 1.0).abs() < 1e-3 { "plate.one_plate" } else { "plate.plates" };
    format!("{} · {}", ta("plate.studs", &[&figure(w.min(d)), &figure(w.max(d))]), ta(plates, &[&figure(h)]))
}

struct Pen<'a> {
    painter: egui::Painter,
    cam: &'a Camera,
    px: [f32; 4],
    ppp: f32,
    seen: Option<&'a Occlusion>,
}

impl Pen<'_> {
    fn at(&self, p: P3) -> Option<egui::Pos2> {
        project(self.cam, self.px, p).map(|s| egui::pos2(s[0] / self.ppp, s[1] / self.ppp))
    }

    /// A segment, in `pieces` so that what the part hides can be left out.
    fn line(&self, a: P3, b: P3, pieces: usize, stroke: egui::Stroke) {
        let along = |i: f64| -> P3 { std::array::from_fn(|k| a[k] + (b[k] - a[k]) * i / pieces as f64) };
        for i in 0..pieces {
            if self.seen.is_some_and(|s| !s.shows(along(i as f64 + 0.5))) {
                continue;
            }
            if let (Some(p), Some(q)) = (self.at(along(i as f64)), self.at(along(i as f64 + 1.0))) {
                self.painter.line_segment([p, q], stroke);
            }
        }
    }

    /// A segment cut every few pixels on the screen, where it passes behind the part the cut is then
    /// no more than those few pixels off (the pieces of `line` are as long as the segment is).
    fn line_fine(&self, a: P3, b: P3, stroke: egui::Stroke) {
        let pixels = match (self.at(a), self.at(b)) {
            (Some(p), Some(q)) => (p - q).length(),
            _ => 100.0,
        };
        self.line(a, b, (pixels / 3.0).ceil().clamp(8.0, 400.0) as usize, stroke);
    }

    fn number(&self, at: egui::Pos2, text: String, colour: egui::Color32) {
        self.painter.text(at, egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(11.0), colour);
    }
}

/// The view behind is a light blue: the plate is inked dark.
const INK: egui::Color32 = egui::Color32::from_rgb(20, 32, 66);

/// The plate of one view. `seen` hides what stands behind the part (none seen from above or below).
pub(super) fn paint(ui: &egui::Ui, rect: egui::Rect, part: Option<Extent>, cam: &Camera, ppp: f32, kind: ViewKind, seen: &Occlusion) {
    let e = part.unwrap_or(EMPTY);
    let ((x0, nx), (z0, nz)) = (e.cells(0), e.cells(2));
    if nx > MAX_SIDE || nz > MAX_SIDE {
        return;
    }
    let ground = matches!(kind, ViewKind::Persp | ViewKind::Top | ViewKind::Bottom);
    let pen = Pen {
        painter: ui.painter_at(rect),
        cam,
        px: [rect.min.x * ppp, rect.min.y * ppp, rect.width() * ppp, rect.height() * ppp],
        ppp,
        seen: (!matches!(kind, ViewKind::Top | ViewKind::Bottom)).then_some(seen),
    };
    let faint = egui::Stroke::new(1.0, egui::Color32::from_black_alpha(55));
    let y = e.hi[1];
    let (m, margin) = (MARGIN, MARGIN as f64 * STUD);
    if !ground {
        // seen from a side: a line per plate, a stronger one per brick
        let k = if matches!(kind, ViewKind::Front | ViewKind::Back) { 0 } else { 2 };
        let (start, n) = if k == 0 { (x0, nx) } else { (z0, nz) };
        let point = |along: f64, up: f64| -> P3 {
            let mut p = [(e.lo[0] + e.hi[0]) * 0.5, y - up, (e.lo[2] + e.hi[2]) * 0.5];
            p[k] = along;
            p
        };
        let height = part.map_or(0.0, |p| p.size()[2]);
        let lines = (height.ceil() as usize + 2).clamp(5, 120);
        let (from, to) = (start - margin, start + n as f64 * STUD + margin);
        for i in 0..=lines {
            let up = i as f64 * PLATE;
            let brick = i % BRICK_PLATES == 0;
            let stroke = if brick { egui::Stroke::new(1.2, egui::Color32::from_black_alpha(110)) } else { faint };
            // one piece in two left out draws the dashes of a plate line
            let pieces = (n + 2 * m) * 8;
            if brick {
                pen.line(point(from, up), point(to, up), pieces, stroke);
            } else {
                let step = (to - from) / pieces as f64;
                for j in (0..pieces).step_by(2) {
                    pen.line(point(from + j as f64 * step, up), point(from + (j + 1) as f64 * step, up), 1, stroke);
                }
            }
            if i > 0 {
                if let (Some(a), Some(b)) = (pen.at(point(from, up)), pen.at(point(to, up))) {
                    let left = if a.x < b.x { a } else { b };
                    let colour = if i as f64 <= height + 1e-3 { INK } else { egui::Color32::from_black_alpha(100) };
                    let x = (left.x - 10.0).max(rect.left() + 42.0);
                    pen.number(egui::pos2(x, left.y), i.to_string(), colour);
                }
            }
        }
        for i in 0..=n + 2 * m {
            let along = from + i as f64 * STUD;
            pen.line(point(along, 0.0), point(along, -3.0), 1, egui::Stroke::new(1.0, egui::Color32::from_black_alpha(110)));
        }
        return;
    }

    let (cx, cz) = (nx + 2 * m, nz + 2 * m);
    let (left, back) = (x0 - margin, z0 - margin);
    let (right, front) = (left + cx as f64 * STUD, back + cz as f64 * STUD);
    for i in 0..=cx {
        let x = left + i as f64 * STUD;
        pen.line([x, y, back], [x, y, front], cz * 4, faint);
    }
    for j in 0..=cz {
        let z = back + j as f64 * STUD;
        pen.line([left, y, z], [right, y, z], cx * 4, faint);
    }
    if cx * cz <= MAX_ROUND {
        let stud = egui::Stroke::new(1.0, egui::Color32::from_black_alpha(50));
        let round: [(f64, f64); 17] = std::array::from_fn(|i| {
            let a = i as f64 / 16.0 * std::f64::consts::TAU;
            (6.0 * a.cos(), 6.0 * a.sin())
        });
        for i in 0..cx {
            for j in 0..cz {
                let (x, z) = (left + (i as f64 + 0.5) * STUD, back + (j as f64 + 0.5) * STUD);
                for w in round.windows(2) {
                    pen.line([x + w[0].0, y, z + w[0].1], [x + w[1].0, y, z + w[1].1], 1, stud);
                }
            }
        }
    }
    // the cells of the part stand out, and are counted along the two edges nearest the eye
    let (x1, z1) = (x0 + nx as f64 * STUD, z0 + nz as f64 * STUD);
    // the cells it touches in a light line
    let touched = egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(INK.r(), INK.g(), INK.b(), 110));
    for (a, b) in [([x0, y, z0], [x1, y, z0]), ([x0, y, z1], [x1, y, z1]), ([x0, y, z0], [x0, y, z1]), ([x1, y, z0], [x1, y, z1])] {
        pen.line_fine(a, b, touched);
    }
    // the footprint of the envelope of the part, exact: it covers every bit of the part, a bit that
    // hangs over a cell as well
    let lit = egui::Stroke::new(1.8, INK);
    let (fx0, fx1, fz0, fz1) = (e.lo[0], e.hi[0], e.lo[2], e.hi[2]);
    for (a, b) in [([fx0, y, fz0], [fx1, y, fz0]), ([fx0, y, fz1], [fx1, y, fz1]), ([fx0, y, fz0], [fx0, y, fz1]), ([fx1, y, fz0], [fx1, y, fz1])] {
        pen.line_fine(a, b, lit);
    }
    // nothing to count yet
    if part.is_none() {
        return;
    }
    let lowest = |a: P3, b: P3| {
        let key = |p: P3| pen.at(p).map_or((f32::MIN, f32::MIN), |s| (s.y.round(), s.x));
        if key(a) >= key(b) { a } else { b }
    };
    let mid_x = (x0 + x1) * 0.5;
    let mid_z = (z0 + z1) * 0.5;
    let edge_z = lowest([mid_x, y, z0 - 10.0], [mid_x, y, z1 + 10.0])[2];
    let edge_x = lowest([x0 - 10.0, y, mid_z], [x1 + 10.0, y, mid_z])[0];
    for i in 0..nx {
        if let Some(at) = pen.at([x0 + (i as f64 + 0.5) * STUD, y, edge_z]) {
            pen.number(at, (i + 1).to_string(), INK);
        }
    }
    for j in 0..nz {
        if let Some(at) = pen.at([edge_x, y, z0 + (j as f64 + 0.5) * STUD]) {
            pen.number(at, (j + 1).to_string(), INK);
        }
    }
}

/// The size of the part, written in the free view.
pub(super) fn badge(ui: &egui::Ui, rect: egui::Rect, part: Option<Extent>) {
    let Some(e) = part else { return };
    let painter = ui.painter_at(rect);
    let galley = painter.layout_no_wrap(words(&e), egui::FontId::proportional(13.0), egui::Color32::WHITE);
    let size = galley.size() + egui::vec2(20.0, 12.0);
    // bottom right: the name of the view is bottom left
    let r = egui::Rect::from_min_size(rect.right_bottom() - size - egui::vec2(8.0, 8.0), size);
    painter.rect_filled(r, 7.0, egui::Color32::from_black_alpha(190));
    painter.galley(r.min + egui::vec2(10.0, 6.0), galley, egui::Color32::WHITE);
}

/// The units the size is told in.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Unit {
    #[default]
    Studs,
    Ldu,
    Mm,
}

/// One dimension in a unit: `stud` is true along X and Z, false for the height, counted in plates.
fn told(unit: Unit, ldu: f64, stud: bool) -> String {
    match unit {
        Unit::Studs if stud => ta("plate.unit_studs", &[&figure(ldu / STUD)]),
        Unit::Studs => ta("plate.unit_plates", &[&figure(ldu / PLATE)]),
        Unit::Ldu => format!("{} LDU", figure(ldu)),
        // one LDraw unit is 0.4 mm
        Unit::Mm => format!("{} mm", figure(ldu * 0.4)),
    }
}

/// A box of the part's proportions, seen from a corner, with its studs.
fn draw_box(painter: &egui::Painter, room: egui::Rect, [w, d, h]: [f64; 3], color: egui::Color32, labels: [String; 3]) {
    let (w, d, h) = (w.max(1.0) as f32, d.max(1.0) as f32, (h as f32).max(1.0));
    let iso = |x: f32, y: f32, z: f32| egui::vec2((x - z) * 0.866, (x + z) * 0.5 - y);
    let corners = [iso(0.0, 0.0, 0.0), iso(w, 0.0, 0.0), iso(w, 0.0, d), iso(0.0, 0.0, d), iso(0.0, h, 0.0), iso(w, h, 0.0), iso(w, h, d), iso(0.0, h, d)];
    let (mut lo, mut hi) = (corners[0], corners[0]);
    for c in corners {
        (lo, hi) = (lo.min(c), hi.max(c));
    }
    let size = (hi - lo).max(egui::Vec2::splat(1.0));
    let scale = (room.width() / size.x).min(room.height() / size.y);
    let at = |v: egui::Vec2| room.center() + (v - (lo + hi) / 2.0) * scale;
    let line = egui::Stroke::new(1.3, color);
    for (a, b) in [(4, 5), (5, 6), (6, 7), (7, 4), (1, 5), (2, 6), (3, 7), (1, 2), (2, 3)] {
        painter.line_segment([at(corners[a]), at(corners[b])], line);
    }
    // the dimensions, told along the three edges
    let amber = egui::Color32::from_rgb(0xFF, 0xB3, 0x00);
    let font = egui::FontId::proportional(10.0);
    let along = |a: egui::Vec2, b: egui::Vec2, by: egui::Vec2, align: egui::Align2, text: &str| {
        let mid = at((a + b) / 2.0) + by;
        painter.line_segment([at(a) + by * 0.5, at(b) + by * 0.5], egui::Stroke::new(1.0, amber));
        painter.text(mid + by * 0.6, align, text, font.clone(), amber);
    };
    along(iso(0.0, 0.0, d), iso(w, 0.0, d), egui::vec2(0.0, 8.0), egui::Align2::CENTER_TOP, &labels[0]);
    along(iso(w, 0.0, d), iso(w, 0.0, 0.0), egui::vec2(8.0, 4.0), egui::Align2::LEFT_TOP, &labels[1]);
    along(iso(0.0, 0.0, d), iso(0.0, h, d), egui::vec2(-8.0, 0.0), egui::Align2::RIGHT_CENTER, &labels[2]);
    // the studs, while they can still be told apart
    let (nx, nz) = ((w / STUD as f32).round() as usize, (d / STUD as f32).round() as usize);
    if nx >= 1 && nz >= 1 && nx * nz <= 64 {
        for ix in 0..nx {
            for iz in 0..nz {
                let c = at(iso((ix as f32 + 0.5) * w / nx as f32, h + 2.0, (iz as f32 + 0.5) * d / nz as f32));
                let r = 6.0 * scale;
                painter.add(egui::Shape::ellipse_stroke(c, egui::vec2(r * 1.2, r * 0.7), egui::Stroke::new(1.0, color)));
            }
        }
    }
}

/// The panel: the three sizes in studs or plates, and in LDraw units.
pub(super) fn panel(ui: &mut egui::Ui, part: Option<Extent>) {
    let Some(e) = part else {
        ui.weak(t("plate.empty"));
        return;
    };
    ui.set_max_width(ui.available_width().min(296.0));
    let id = egui::Id::NULL.with("part_size_unit");
    let mut unit: Unit = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    ui.horizontal(|ui| {
        for (u, label) in [(Unit::Studs, t("plate.studs_plates")), (Unit::Ldu, "LDU".to_string()), (Unit::Mm, "mm".to_string())] {
            if ui.selectable_label(unit == u, label).clicked() {
                unit = u;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, unit));
    let sizes = [e.hi[0] - e.lo[0], e.hi[2] - e.lo[2], e.hi[1] - e.lo[1]];
    let (room, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 130.0), egui::Sense::hover());
    let named = [told(unit, sizes[0], true), told(unit, sizes[1], true), told(unit, sizes[2], false)];
    draw_box(ui.painter(), room.shrink2(egui::vec2(46.0, 20.0)), sizes, ui.visuals().text_color(), named);
    let rows = [("plate.width", sizes[0], true), ("plate.depth", sizes[1], true), ("plate.height", sizes[2], false)];
    egui::Grid::new("part_size").num_columns(3).spacing([14.0, 6.0]).show(ui, |ui| {
        for (key, ldu, stud) in rows {
            ui.label(t(key));
            ui.strong(told(unit, ldu, stud));
            // beside it, the other way to say it
            ui.weak(told(if unit == Unit::Ldu { Unit::Studs } else { Unit::Ldu }, ldu, stud));
            ui.end_row();
        }
    });
    let off = |v: f64| (v - v.round()).abs() > 0.01;
    if off(sizes[2] / PLATE) && !off(sizes[2] / TECHNIC) {
        // Technic parts stand on a pitch of half a stud: a beam is 20 LDU high, 2.5 plates
        ui.weak(ta("plate.technic_grid", &[&figure(sizes[2] / TECHNIC)]));
    } else if off(sizes[2] / PLATE) {
        ui.colored_label(tessera_studio_ui::tokens::state::WARN, t("plate.not_whole"));
    } else if sizes[2] / PLATE > 2.5 && !off(sizes[2] / PLATE / 3.0) {
        // three plates make a brick
        ui.weak(tessera_studio_ui::i18n::tn("plate.bricks", (sizes[2] / PLATE / 3.0).round() as usize, &[]));
    }
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.link(t("part.copy_problems")).clicked() {
                ui.ctx().copy_text(rows.map(|(key, ldu, stud)| format!("{}: {}", t(key), told(unit, ldu, stud))).join("\n"));
            }
        });
    });
    ui.weak(t("plate.no_studs"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_stays_on_the_origin_whatever_the_part_holds() {
        let e = |x: f64, w: f64| Extent { lo: [x, 0.0, 0.0], hi: [x + w, 24.0, 40.0] };
        assert_eq!(e(-40.0, 80.0).cells(0), (-40.0, 4));
        assert_eq!(e(0.0, 80.0).cells(0), (0.0, 4));
        // off the lines: the cells reach to cover it, the lines stay where they were
        assert_eq!(e(10.0, 80.0).cells(0), (0.0, 5));
        // an odd part about the origin has the same lines as an even one
        assert_eq!(e(-30.0, 60.0).cells(0), (-40.0, 4));
    }

    #[test]
    fn the_cells_start_on_the_lines_of_the_origin() {
        let e = |w: f64, d: f64| Extent { lo: [-w / 2.0, 0.0, -d / 2.0], hi: [w / 2.0, 24.0, d / 2.0] };
        assert_eq!(e(80.0, 40.0).cells(0), (-40.0, 4));
        assert_eq!(e(60.0, 20.0).cells(0), (-40.0, 4));
        assert_eq!(e(50.0, 20.0).cells(0), (-40.0, 4));
        assert_eq!(e(80.0, 40.0).size(), [4.0, 2.0, 3.0]);
    }

    #[test]
    fn studs_are_not_part_of_the_size() {
        assert!(is_stud("stud.dat") && is_stud("8\\stud4.dat") && is_stud("stug-2x2.dat"));
        assert!(!is_stud("box5.dat"));
    }
}
