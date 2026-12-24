//! What a click takes: the mode (keys 1 to 4) says which kinds of lines, the nearest one wins, and a
//! sub-file is taken by what it draws.

use super::*;
use std::collections::{HashMap, HashSet};
use tessera_core::math::{apply, from_ldraw, mul, Mat};
use tessera_core::{Command, Source};

/// What a sub-file draws, in the coordinates of the part.
#[derive(Debug, Default)]
pub struct Drawn {
    pub tris: Vec<[P3; 3]>,
    pub lines: Vec<[P3; 2]>,
}

/// Files nested deeper than this are a loop.
const DEPTH: usize = 16;

fn gather<S: Source>(resolver: &mut FileResolver<S>, file: &str, matrix: &Mat, depth: usize, out: &mut Drawn) {
    if depth >= DEPTH {
        return;
    }
    // a file that cannot be read draws nothing: it keeps its origin to be picked by
    let Ok(Some(found)) = resolver.resolve(file) else { return };
    for command in &found.commands {
        let at = |p: &[f32], i: usize| apply(matrix, p[3 * i] as f64, p[3 * i + 1] as f64, p[3 * i + 2] as f64);
        match command {
            Command::SubFile { matrix: m, file, .. } => {
                gather(resolver, file, &mul(matrix, &from_ldraw(m)), depth + 1, out);
            }
            Command::Line { points, .. } => out.lines.push([at(points, 0), at(points, 1)]),
            Command::Triangle { points, .. } => out.tris.push([at(points, 0), at(points, 1), at(points, 2)]),
            Command::Quad { points, .. } => {
                out.tris.push([at(points, 0), at(points, 1), at(points, 2)]);
                out.tris.push([at(points, 0), at(points, 2), at(points, 3)]);
            }
            _ => {}
        }
    }
}

/// What `file` draws, in its own coordinates; `text` stands for a file not written anywhere yet.
pub fn ghost<S: Source>(resolver: &mut FileResolver<S>, file: &str, text: Option<&str>) -> Drawn {
    const SAME: Mat = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
    let mut out = Drawn::default();
    let Some(text) = text else {
        gather(resolver, file, &SAME, 0, &mut out);
        return out;
    };
    for (_, prim) in PartDoc::from_text(text).prims() {
        match prim {
            Prim::Ref { matrix, file, .. } => gather(resolver, file, matrix, 1, &mut out),
            Prim::Line { p, .. } => out.lines.push(*p),
            Prim::Tri { p, .. } => out.tris.push(*p),
            Prim::Quad { p, .. } => out.tris.extend([[p[0], p[1], p[2]], [p[0], p[2], p[3]]]),
            Prim::Cond { .. } => {}
        }
    }
    out
}

/// What each sub-file line of the part draws.
pub fn drawn<S: Source>(doc: &PartDoc, resolver: &mut FileResolver<S>) -> HashMap<u64, Drawn> {
    let mut out = HashMap::new();
    for (id, prim) in doc.prims() {
        if let Prim::Ref { matrix, file, .. } = prim {
            let mut d = Drawn::default();
            gather(resolver, file, matrix, 0, &mut d);
            out.insert(id, d);
        }
    }
    out
}

/// A view and the cursor in it: where points land and how far they are.
struct Look {
    cam: Camera,
    rect: [f32; 4],
    cursor: [f32; 2],
    ray: (Vec3, Vec3),
}

impl Look {
    fn world(p: P3) -> Vec3 {
        Vec3::new(p[0] as f32, -p[1] as f32, -p[2] as f32)
    }

    fn depth(&self, p: P3) -> f32 {
        (Self::world(p) - self.cam.eye()).dot((self.cam.target - self.cam.eye()).normalize())
    }

    fn screen(&self, p: P3) -> Option<[f32; 2]> {
        project(&self.cam, self.rect, p)
    }

    /// How far along the cursor's ray the triangle is, `None` when the ray misses it.
    fn hit(&self, t: [P3; 3]) -> Option<f32> {
        let [a, b, c] = t.map(Self::world);
        let (o, d) = self.ray;
        let (e1, e2) = (b - a, c - a);
        let p = d.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-9 {
            return None;
        }
        let s = o - a;
        let u = s.dot(p) / det;
        let q = s.cross(e1);
        let v = d.dot(q) / det;
        let along = e2.dot(q) / det;
        (u >= -1e-5 && v >= -1e-5 && u + v <= 1.0 + 1e-5 && along > 0.0).then_some(along)
    }

    fn off(&self, a: [f32; 2]) -> f32 {
        (a[0] - self.cursor[0]).hypot(a[1] - self.cursor[1])
    }
}

/// Distances on screen closer than this are the same: the nearer one in depth wins.
const SAME_PIXEL: f32 = 0.5;
/// Surfaces this close in depth (LDraw units) lie on one another: the smaller one wins.
const SAME_DEPTH: f32 = 0.05;

/// The best candidate so far: `near` decides, and `then` when two are about as near.
fn keep<T>(best: &mut Option<(f32, f32, T)>, near: f32, then: f32, same: f32, value: T) {
    let better = match best {
        None => true,
        Some((n, t, _)) => near < *n - same || (near <= *n + same && then < *t),
    };
    if better {
        *best = Some((near, then, value));
    }
}

/// What is under the cursor. [`PickMode::Auto`] takes anything: a corner within [`VERTEX_RADIUS`]
/// (the selected line wins ties), else a line or a side of a face within [`EDGE_RADIUS`], else the
/// surface in front. `Vertex` does the same but takes whole lines only, never a side. The other modes take their own kind only. Hidden lines are not there. Unless `see_through`
/// (the wireframe), what the surfaces hide is not taken, except on the selected line.
#[allow(clippy::too_many_arguments)]
pub fn pick(doc: &PartDoc, cam: &Camera, rect: [f32; 4], cursor: [f32; 2], selected: Option<u64>, mode: PickMode, alone: bool, hidden: &HashSet<u64>, drawn: &HashMap<u64, Drawn>, see_through: bool) -> Option<Hit> {
    let ndc = ((cursor[0] - rect[0]) / rect[2] * 2.0 - 1.0, 1.0 - (cursor[1] - rect[1]) / rect[3] * 2.0);
    let look = Look { cam: *cam, rect, cursor, ray: cam.ray(ndc, rect[2] / rect[3]) };
    let (mut vertex, mut edge, mut face) = (None, None, None);
    let surfaces = if see_through { Vec::new() } else { occlude::surfaces(doc, hidden, drawn) };
    let seen = occlude::Occlusion::new(cam, rect, &surfaces);
    for (id, prim) in doc.prims().filter(|(id, _)| !hidden.contains(id)) {
        let wanted = match mode {
            PickMode::Auto | PickMode::Vertex => true,
            // a side of a face is an edge too
            PickMode::Edge => !matches!(prim, Prim::Ref { .. }),
            PickMode::Face => matches!(prim, Prim::Tri { .. } | Prim::Quad { .. }),
            PickMode::Sub => matches!(prim, Prim::Ref { .. }),
        };
        if !wanted {
            continue;
        }
        let points = prim.points();
        let screen: Vec<Option<[f32; 2]>> = points.iter().map(|p| look.screen(*p)).collect();
        if matches!(mode, PickMode::Auto | PickMode::Vertex) {
            for (i, s) in screen.iter().enumerate() {
                let Some(s) = s else { continue };
                let d = look.off(*s) - if Some(id) == selected { 2.0 } else { 0.0 };
                if look.off(*s) <= VERTEX_RADIUS && (Some(id) == selected || seen.shows(points[i])) {
                    keep(&mut vertex, d, look.depth(points[i]), SAME_PIXEL, Hit::Vertex(id, i));
                }
            }
        }
        let segment = |a: [f32; 2], b: [f32; 2]| dist_segment(cursor, a, b);
        match prim {
            Prim::Ref { .. } => {
                let Some(d) = drawn.get(&id) else { continue };
                for t in &d.tris {
                    if let Some(along) = look.hit(*t) {
                        keep(&mut face, along, 0.0, SAME_DEPTH, id);
                    }
                }
                // a sub-file of lines only (an edge primitive) is picked along them
                for [a, b] in &d.lines {
                    let (Some(sa), Some(sb)) = (look.screen(*a), look.screen(*b)) else { continue };
                    let near = segment(sa, sb);
                    if near <= EDGE_RADIUS && (Some(id) == selected || seen.shows_along(*a, *b, cursor)) {
                        keep(&mut edge, near, look.depth(*a).min(look.depth(*b)), SAME_PIXEL, Hit::Prim(id));
                    }
                }
                // asked for alone, its origin takes it too
                if mode == PickMode::Sub {
                    if let Some(s) = screen[0].filter(|s| look.off(*s) <= VERTEX_RADIUS) {
                        keep(&mut edge, look.off(s), look.depth(points[0]), SAME_PIXEL, Hit::Prim(id));
                    }
                }
            }
            _ => {
                let Some(poly) = screen.iter().copied().collect::<Option<Vec<_>>>() else { continue };
                let closed = matches!(prim, Prim::Tri { .. } | Prim::Quad { .. });
                // the control points of a conditional line are not drawn
                let n = if matches!(prim, Prim::Cond { .. }) { 2 } else { poly.len() };
                if mode != PickMode::Face {
                    for i in 0..if closed { n } else { n - 1 } {
                        let (a, b) = (i, (i + 1) % n);
                        let near = segment(poly[a], poly[b]);
                        if near <= EDGE_RADIUS && (Some(id) == selected || seen.shows_along(points[a], points[b], cursor)) {
                            let mut then = look.depth(points[a]).min(look.depth(points[b]));
                            let mut hit = Hit::Prim(id);
                            if matches!(mode, PickMode::Auto | PickMode::Edge) {
                                // A line often lies on a side. Linked, the line is taken (the faces follow
                                // it anyway); alone, the side, and of the two faces the one under the cursor.
                                if closed {
                                    hit = Hit::Side(id, i);
                                    then += if alone { 0.0 } else { 0.02 };
                                    let under = [[0, 1, 2], [0, 2, 3]].iter().take(points.len() - 2).any(|t| look.hit(t.map(|k| points[k])).is_some());
                                    then += if under { 0.0 } else { 0.01 };
                                    // the face already selected is resized by its sides, lines or not
                                    if mode == PickMode::Auto && Some(id) == selected {
                                        then -= 0.05;
                                    }
                                } else if alone {
                                    then += 0.02;
                                }
                            }
                            keep(&mut edge, near, then, SAME_PIXEL, hit);
                        }
                    }
                }
                if closed && mode != PickMode::Edge {
                    let area = polygon_area(&poly);
                    let corners = if points.len() == 4 { vec![[0, 1, 2], [0, 2, 3]] } else { vec![[0, 1, 2]] };
                    for t in corners {
                        if let Some(along) = look.hit(t.map(|i| points[i])) {
                            keep(&mut face, along, area, SAME_DEPTH, id);
                        }
                    }
                }
            }
        }
    }
    // a surface behind one this click cannot take is not taken through it
    let front = surfaces.iter().filter_map(|t| look.hit(*t)).fold(f32::INFINITY, f32::min);
    let face = face.filter(|f| f.0 <= front + SAME_DEPTH);
    vertex.map(|v| v.2).or(edge.map(|e| e.2)).or(face.map(|f| Hit::Prim(f.2)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_core::MemSource;

    const RECT: [f32; 4] = [0.0, 0.0, 800.0, 600.0];

    fn from_above() -> Camera {
        let mut c = Camera::fit(Vec3::ZERO, 40.0);
        c.pitch = 89f32.to_radians();
        c.yaw = 0.0;
        c
    }

    fn at(doc: &PartDoc, p: P3, mode: PickMode, hidden: &[u64], drawn: &HashMap<u64, Drawn>) -> Option<Hit> {
        let c = from_above();
        pick(doc, &c, RECT, project(&c, RECT, p).unwrap(), None, mode, false, &hidden.iter().copied().collect(), drawn, false)
    }

    #[test]
    fn auto_takes_a_corner_a_side_or_the_face() {
        let doc = PartDoc::from_text("4 16 -10 0 -10 10 0 -10 10 0 10 -10 0 10\n");
        let take = |p: P3| at(&doc, p, PickMode::Auto, &[], &Default::default());
        assert_eq!(take([10.0, 0.0, 10.0]), Some(Hit::Vertex(0, 2)));
        assert_eq!(take([10.0, 0.0, 0.0]), Some(Hit::Side(0, 1)));
        assert_eq!(take([0.0, 0.0, 0.0]), Some(Hit::Prim(0)));
    }

    #[test]
    fn the_surface_in_front_is_taken_even_when_it_is_the_larger_one() {
        // LDraw's Y points down: the large one at y = -10 is above the small one
        let doc = PartDoc::from_text("3 16 -2 0 -2 2 0 -2 0 0 2\n3 16 -20 -10 -20 20 -10 -20 0 -10 20\n");
        assert_eq!(at(&doc, [0.5, 0.0, 0.0], PickMode::Face, &[], &Default::default()), Some(Hit::Prim(1)));
        // hidden, it is not in the way
        assert_eq!(at(&doc, [0.5, 0.0, 0.0], PickMode::Face, &[1], &Default::default()), Some(Hit::Prim(0)));
    }

    #[test]
    fn what_a_surface_hides_is_not_taken_except_in_wireframe() {
        // a corner and a line under a large face, and a sub-file over a face
        let doc = PartDoc::from_text("3 16 -20 -10 -20 20 -10 -20 0 -10 20\n2 24 -2 0 0 2 0 0\n");
        let c = from_above();
        let none = Default::default();
        let take = |p, mode, selected, see_through| pick(&doc, &c, RECT, project(&c, RECT, p).unwrap(), selected, mode, false, &Default::default(), &none, see_through);
        for p in [[2.0, 0.0, 0.0], [0.0, 0.0, 0.0]] {
            assert_eq!(take(p, PickMode::Vertex, None, false), Some(Hit::Prim(0)));
        }
        assert_eq!(take([0.0, 0.0, 0.0], PickMode::Edge, None, false), None);
        assert_eq!(take([2.0, 0.0, 0.0], PickMode::Vertex, None, true), Some(Hit::Vertex(1, 1)));
        // the corners of the selected line stay at hand
        assert_eq!(take([2.0, 0.0, 0.0], PickMode::Vertex, Some(1), false), Some(Hit::Vertex(1, 1)));

        let mem = MemSource::new();
        mem.add("p/square.dat", "4 16 -1 0 -1 1 0 -1 1 0 1 -1 0 1\n");
        let covered = PartDoc::from_text("1 16 0 -10 0 10 0 0 0 10 0 0 0 10 square.dat\n3 16 -2 0 -2 2 0 -2 0 0 2\n");
        let d = drawn(&covered, &mut FileResolver::new(mem));
        assert_eq!(at(&covered, [0.0, 0.0, 0.0], PickMode::Face, &[], &d), None);
    }

    #[test]
    fn each_mode_takes_its_own_kind() {
        let doc = PartDoc::from_text("3 16 -10 0 -10 10 0 -10 0 0 10\n2 24 -10 0 -10 10 0 -10\n");
        let none = Default::default();
        assert_eq!(at(&doc, [-10.0, 0.0, -10.0], PickMode::Vertex, &[], &none), Some(Hit::Vertex(0, 0)));
        assert_eq!(at(&doc, [0.0, 0.0, -10.0], PickMode::Edge, &[], &none), Some(Hit::Prim(1)));
        assert_eq!(at(&doc, [0.0, 0.0, 0.0], PickMode::Edge, &[], &none), None);
        assert_eq!(at(&doc, [0.0, 0.0, -9.0], PickMode::Face, &[], &none), Some(Hit::Prim(0)));
        assert_eq!(at(&doc, [0.0, 0.0, 0.0], PickMode::Sub, &[], &none), None);
    }

    #[test]
    fn a_side_of_a_face_is_an_edge_too() {
        let doc = PartDoc::from_text("4 16 -10 0 -10 10 0 -10 10 0 10 -10 0 10\n2 24 -10 0 -10 10 0 -10\n");
        let none = Default::default();
        // a side with no line on it
        assert_eq!(at(&doc, [10.0, 0.0, 0.0], PickMode::Edge, &[], &none), Some(Hit::Side(0, 1)));
        // under a line: linked takes the line, alone the side
        let c = from_above();
        let on = project(&c, RECT, [0.0, 0.0, -10.0]).unwrap();
        let hit = |alone| pick(&doc, &c, RECT, on, None, PickMode::Edge, alone, &Default::default(), &none, false);
        assert_eq!((hit(false), hit(true)), (Some(Hit::Prim(1)), Some(Hit::Side(0, 0))));
    }

    #[test]
    fn a_sub_file_is_taken_by_what_it_draws() {
        let mem = MemSource::new();
        mem.add("p/square.dat", "4 16 -1 0 -1 1 0 -1 1 0 1 -1 0 1\n");
        let mut resolver = FileResolver::new(mem);
        // ten times the size, away from the origin of the part
        let doc = PartDoc::from_text("1 16 15 0 0 10 0 0 0 10 0 0 0 10 square.dat\n");
        let d = drawn(&doc, &mut resolver);
        assert_eq!(d[&0].tris.len(), 2);
        // far from its origin, inside what it draws
        assert_eq!(at(&doc, [8.0, 0.0, 6.0], PickMode::Sub, &[], &d), Some(Hit::Prim(0)));
        assert_eq!(at(&doc, [8.0, 0.0, 6.0], PickMode::Vertex, &[], &d), Some(Hit::Prim(0)));
        assert_eq!(at(&doc, [-8.0, 0.0, 0.0], PickMode::Sub, &[], &d), None);
    }
}
