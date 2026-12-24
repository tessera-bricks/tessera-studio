//! Threading pins and axles into holes: which holes take the part being held, where it goes when a
//! hole catches it, and sliding, flipping and turning it once it is in. The other way round too: a
//! part with round holes held near a pin goes onto it, against the collar or behind what is there.
//!
//! A collar stops at the mouth of a hole: a pin is never pushed past it. Between the collar and the
//! end of the pin a part thinner than the side (a half beam) can sit at either stop.
//!
//! Everything here is in the frame of the file being edited (LDraw units, Y down). The connectors
//! come from [`tessera_core::connect`].

use super::{Visibility, Workspace};
use std::collections::HashMap;
use std::sync::Arc;
use tessera_core::connect::{connectors, pin_sides, Connector, ConnectorKind};
use tessera_core::edit::Placed;
use tessera_core::math::{apply, mul, Mat};
use tessera_core::parse::normalize_file_name;

/// How far a pin or an axle goes in when it is caught: up to the collar of a pin, a stud of axle.
const DEPTH: f64 = 20.0;

/// One end of a hole that takes the part being held; or, when the part held is the one with holes,
/// one side of a pin: `kind` is then [`ConnectorKind::Pin`], `at` the tip and `inward` runs from it
/// to the collar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mouth {
    /// The line of the part that has the hole.
    pub part: u64,
    pub kind: ConnectorKind,
    pub at: [f64; 3],
    /// Unit vector from the mouth into the hole.
    pub inward: [f64; 3],
    pub length: f64,
    /// One arm of a cross hole (zero for a round one).
    pub side: [f64; 3],
}

/// How far apart two balls (or sockets) may be from the distance between the two it holds, and still meet them.
const PAIR_TOLERANCE: f64 = 3.0;

/// What a held ball joint found to join: one pair of centres, two (the part turns about the first until the second
/// meets), or a second one of its own with nothing the right distance away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BallPair {
    #[default]
    One,
    Both,
    TooFar,
}

/// A part being swung about its pivot with the pointer (see [`Workspace::swing_start`]).
#[derive(Debug, Clone)]
pub struct Swing {
    pub at: [f64; 3],
    pub axis: [f64; 3],
    /// A ball in its socket: free about its centre. Otherwise the turn is about `axis`.
    pub ball: bool,
    /// In a cross hole: only quarters.
    pub cross: bool,
    /// The point of the part the pointer took.
    pub grab: [f64; 3],
    /// The lines that go with it and where each one began.
    pub starts: Vec<(u64, Mat)>,
}

/// A pin or axle that sits in a hole.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Threaded {
    /// The end of the hole on the side the part sticks out of.
    pub mouth: Mouth,
}

/// One way to put the held part in: which of its shafts, which end first.
#[derive(Debug, Clone, Copy)]
struct Way {
    shaft: Connector,
    tip: [f64; 3],
    /// Unit vector of the shaft, toward the tip.
    lead: [f64; 3],
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: [f64; 3]) -> [f64; 3] {
    scale(a, 1.0 / norm(a).max(1e-12))
}

/// `v` turned by `angle` radians about the unit vector `axis` (Rodrigues).
fn turned(v: [f64; 3], axis: [f64; 3], angle: f64) -> [f64; 3] {
    let (s, c) = angle.sin_cos();
    add(add(scale(v, c), scale(cross(axis, v), s)), scale(axis, dot(axis, v) * (1.0 - c)))
}

/// The shortest turn that brings the unit vector `from` onto `to`: its axis and angle.
fn between(from: [f64; 3], to: [f64; 3]) -> ([f64; 3], f64) {
    let axis = cross(from, to);
    let (s, c) = (norm(axis), dot(from, to));
    if s > 1e-9 {
        (unit(axis), s.atan2(c))
    } else if c > 0.0 {
        ([1.0, 0.0, 0.0], 0.0)
    } else {
        // opposite: half a turn about any axis across, upright if it can be
        let other = if from[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
        (unit(cross(from, other)), std::f64::consts::PI)
    }
}

fn male(kind: ConnectorKind) -> bool {
    matches!(kind, ConnectorKind::Pin | ConnectorKind::Axle)
}

/// How far `p` is from the segment of a shaft.
fn distance_to(p: [f64; 3], c: &Connector) -> f64 {
    let d = c.direction();
    let t = dot(sub(p, c.from), d).clamp(0.0, c.length());
    norm(sub(p, add(c.from, scale(d, t))))
}

/// The ways the shafts of a part can go into a hole of this kind, the most natural first. A part
/// held somewhere (`grab`) goes in by the shaft held, the nearer end first. Otherwise: pins before
/// axles in a round hole, then the least turning from how the part lies.
fn ways(shafts: &[Connector], hole: &Mouth, grab: Option<[f64; 3]>) -> Vec<Way> {
    let males: Vec<&Connector> = shafts.iter().filter(|c| male(c.kind)).collect();
    let mut out: Vec<(u8, f64, Way)> = Vec::new();
    for (i, s) in males.iter().enumerate() {
        if !s.kind.fits(hole.kind) {
            continue;
        }
        for (tip, tail) in [(s.to, s.from), (s.from, s.to)] {
            // an end that runs on into another shaft of the part cannot go in first
            let continued = males.iter().enumerate().any(|(j, o)| j != i && [o.from, o.to].iter().any(|p| norm(sub(*p, tip)) < 1.0));
            if continued {
                continue;
            }
            let lead = unit(sub(tip, tail));
            let rank = u8::from(s.kind == ConnectorKind::Axle && hole.kind == ConnectorKind::RoundHole);
            out.push((rank, between(lead, hole.inward).1, Way { shaft: **s, tip, lead }));
        }
    }
    // the sort keeps the order of equal ways, so that turning through them is stable
    out.sort_by_key(|(rank, angle, way)| {
        let held = grab.map_or((0, 0), |g| (distance_to(g, &way.shaft).round() as i64, norm(sub(g, way.tip)).round() as i64));
        (held, *rank, (angle * 1e3).round() as i64)
    });
    out.into_iter().map(|w| w.2).collect()
}

/// Whether `p` is inside a hole, or at one of its faces.
fn in_hole(p: [f64; 3], connectors: &[Connector]) -> bool {
    connectors.iter().any(|c| !male(c.kind) && distance_to(p, c) < 0.5)
}

/// Whether a pin or an axle among `connectors` fills some of this hole.
fn plugged(hole: &Connector, connectors: &[Connector]) -> bool {
    let d = hole.direction();
    let along = |p: [f64; 3]| dot(sub(p, hole.from), d);
    let on_line = |p: [f64; 3]| norm(sub(sub(p, hole.from), scale(d, along(p)))) < 0.5;
    connectors.iter().any(|c| {
        let (low, high) = (along(c.from).min(along(c.to)), along(c.from).max(along(c.to)));
        male(c.kind) && on_line(c.from) && on_line(c.to) && high.min(hole.length()) - low.max(0.0) > 0.5
    })
}

/// The ways to put what is held, part by part, into a hole: as [`ways`] of them all together,
/// without the ends already inside another of the held parts.
fn free_ways(held: &[Vec<Connector>], hole: &Mouth, grab: Option<[f64; 3]>) -> Vec<Way> {
    let all: Vec<Connector> = held.concat();
    let mut out = ways(&all, hole, grab);
    out.retain(|w| !held.iter().any(|part| !part.iter().any(|c| c.from == w.shaft.from && c.to == w.shaft.to) && in_hole(w.tip, part)));
    out
}

/// Without the ways that would lead with a collar: a stop bush or a collar at the end of a shaft
/// does not go into a hole.
fn no_collar_first(list: &mut Vec<Way>, collars: &[[f64; 3]]) {
    list.retain(|w| !collars.iter().any(|c| norm(sub(*c, w.tip)) < 0.5));
}

/// The holes, round or cross, of what is held that no other held part fills.
fn free_holes(held: &[Vec<Connector>]) -> Vec<Connector> {
    held.iter()
        .enumerate()
        .flat_map(|(i, part)| part.iter().filter(|c| !male(c.kind)).filter(move |h| !held.iter().enumerate().any(|(j, other)| i != j && plugged(h, other))))
        .copied()
        .collect()
}

/// `start` turned by `rotate`, then moved so that the point `from` (as placed by `start`) is at `to`.
/// The way a ball's stem or a socket's opening points: from its centre outward, and whether either way along that
/// line will do (a socket that opens on both sides: its `side` is the axis). A socket without any way opens away
/// from the middle of the connectors of its own part. Zero when unknown.
fn stem_of(c: &Connector, all: &[Connector]) -> ([f64; 3], bool) {
    let d = c.direction();
    if norm(d) > 0.5 {
        return (d, false);
    }
    if c.kind == ConnectorKind::BallSocket && norm(c.side) > 0.5 {
        return (scale(c.side, 1.0 / norm(c.side)), true);
    }
    if all.len() < 2 {
        return ([0.0; 3], false);
    }
    let mid = scale(all.iter().fold([0.0; 3], |a, o| add(a, scale(add(o.from, o.to), 0.5))), 1.0 / all.len() as f64);
    let out = sub(c.from, mid);
    (if norm(out) > 1.0 { scale(out, 1.0 / norm(out)) } else { [0.0; 3] }, false)
}

fn placed_by(start: &Mat, rotate: impl Fn([f64; 3]) -> [f64; 3], from: [f64; 3], to: [f64; 3]) -> Mat {
    let origin = add(to, rotate(sub(apply(start, 0.0, 0.0, 0.0), from)));
    let columns = [0, 1, 2].map(|c| rotate([start[c], start[4 + c], start[8 + c]]));
    let clean = |v: f64| (v * 1e6).round() / 1e6 + 0.0;
    let mut m = *start;
    for row in 0..3 {
        for (c, column) in columns.iter().enumerate() {
            m[4 * row + c] = clean(column[row]);
        }
        m[4 * row + 3] = clean(origin[row]);
    }
    m
}

/// See [`Workspace::leaves`].
pub(super) struct LeafCache {
    key: (u64, u64),
    index: HashMap<String, usize>,
    lists: HashMap<usize, Arc<Vec<Vec<Connector>>>>,
}

impl Workspace {
    /// A point of the file being edited, in the world as drawn (Y up).
    pub fn drawn(&self, p: [f64; 3]) -> glam::Vec3 {
        let frame = self.frame();
        let q = apply(&frame, p[0], p[1], p[2]);
        glam::Vec3::new(q[0] as f32, -q[1] as f32, -q[2] as f32)
    }

    /// The connectors of a part (cached), in its own coordinates.
    pub(super) fn connectors_of(&mut self, part: &str) -> Arc<Vec<Connector>> {
        let key = normalize_file_name(part);
        if let Some(found) = self.connectors.get(&key) {
            return found.clone();
        }
        let found = Arc::new(connectors(self.builder.resolver_mut(), &key).unwrap_or_default());
        self.connectors.insert(key, found.clone());
        found
    }

    /// The section of the model a part name stands for, if it is one.
    pub(super) fn section_of(&self, part: &str) -> Option<usize> {
        let key = normalize_file_name(part);
        self.ed.doc.file_names().iter().position(|n| !n.is_empty() && normalize_file_name(n) == key)
    }

    /// The connectors of a line placed by `m`, one list per part: those of a sub-model are the lists
    /// of the parts in it. A sub-model is read once for as long as the lines stay the same (a model made
    /// of hundreds of sub-models took half a minute to take hold of otherwise).
    fn leaves(&mut self, part: &str, m: &Mat, _depth: usize, out: &mut Vec<Vec<Connector>>) {
        self.fresh_leaf_cache();
        let found = self.leaf_cache.as_ref().and_then(|c| c.index.get(&normalize_file_name(part)).copied());
        match found {
            Some(file) => {
                let lists = self.section_leaves(file, &mut Vec::new());
                out.extend(lists.iter().map(|list| list.iter().map(|c| c.placed(m)).collect::<Vec<_>>()));
            }
            None => out.push(self.connectors_of(part).iter().map(|c| c.placed(m)).collect()),
        }
    }

    /// Forgets what was kept when the lines or the names of the sub-models are not those it was made from.
    fn fresh_leaf_cache(&mut self) {
        use std::hash::{Hash, Hasher};
        let names = self.ed.doc.file_names();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        names.hash(&mut hasher);
        let key = (self.ed.doc.revision(), hasher.finish());
        if self.leaf_cache.as_ref().is_some_and(|c| c.key == key) {
            return;
        }
        let mut index = HashMap::new();
        for (i, n) in names.iter().enumerate() {
            if !n.is_empty() {
                index.entry(normalize_file_name(n)).or_insert(i);
            }
        }
        self.leaf_cache = Some(LeafCache { key, index, lists: HashMap::new() });
    }

    /// The connectors of the parts of a sub-model, one list per part, in the coordinates of the sub-model.
    fn section_leaves(&mut self, file: usize, active: &mut Vec<usize>) -> Arc<Vec<Vec<Connector>>> {
        if let Some(found) = self.leaf_cache.as_ref().and_then(|c| c.lists.get(&file)) {
            return found.clone();
        }
        // a model that places itself ends somewhere
        if active.len() >= 16 || active.contains(&file) {
            return Arc::new(Vec::new());
        }
        active.push(file);
        let inside: Vec<(String, Mat)> = self.ed.doc.parts_of(file).map(|p| (p.part.clone(), p.matrix)).collect();
        let mut out: Vec<Vec<Connector>> = Vec::new();
        for (child, at) in inside {
            let sub = self.leaf_cache.as_ref().and_then(|c| c.index.get(&normalize_file_name(&child)).copied());
            match sub {
                Some(f) => {
                    let lists = self.section_leaves(f, active);
                    out.extend(lists.iter().map(|list| list.iter().map(|c| c.placed(&at)).collect::<Vec<_>>()));
                }
                None => out.push(self.connectors_of(&child).iter().map(|c| c.placed(&at)).collect()),
            }
        }
        active.pop();
        let out = Arc::new(out);
        if let Some(cache) = self.leaf_cache.as_mut() {
            cache.lists.insert(file, out.clone());
        }
        out
    }

    /// The move that lines up a round hole of `group` with a round hole of another part, hole to hole (not
    /// only a pin or an axle into a hole): axes parallel, the holes facing each other and close across.
    /// The one that lines up the most holes at once, then the nearest. `None` when no hole is near.
    pub(super) fn hole_magnet(&mut self, group: &[(tessera_core::edit::Placed, Mat)]) -> Option<[f64; 3]> {
        // how far across the axes may be for the magnet to take hold, and how closely they must be parallel
        const REACH: f64 = 14.0;
        const PARALLEL: f64 = 0.985;
        let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let held: Vec<(u64, Mat)> = group.iter().map(|(p, m)| (p.id, *m)).collect();
        let mine: Vec<Connector> = self.held_connectors(&held).concat().into_iter().filter(|c| c.kind == ConnectorKind::RoundHole).collect();
        if mine.is_empty() {
            return None;
        }
        let ids: Vec<u64> = group.iter().map(|g| g.0.id).collect();
        let others: Vec<(String, Mat)> = self.ed.doc.parts().filter(|p| !ids.contains(&p.id)).map(|p| (p.part.clone(), p.matrix)).collect();
        let mut theirs: Vec<Connector> = Vec::new();
        for (name, m) in others {
            theirs.extend(self.placed_connectors(&name, &m).into_iter().filter(|c| c.kind == ConnectorKind::RoundHole));
        }
        let unit = |c: &Connector| {
            let v = sub(c.to, c.from);
            let n = dot(v, v).sqrt();
            if n < 1e-9 { None } else { Some([v[0] / n, v[1] / n, v[2] / n]) }
        };
        // the move that brings the axis of `a` onto that of `b` (across it only), when they face each other
        let shift = |a: &Connector, b: &Connector| -> Option<[f64; 3]> {
            let (ua, ub) = (unit(a)?, unit(b)?);
            if dot(ua, ub).abs() < PARALLEL {
                return None;
            }
            let (lo_a, hi_a) = (dot(a.from, ub).min(dot(a.to, ub)), dot(a.from, ub).max(dot(a.to, ub)));
            let (lo_b, hi_b) = (dot(b.from, ub).min(dot(b.to, ub)), dot(b.from, ub).max(dot(b.to, ub)));
            // along the axis the holes must meet or overlap (one beside the other, not far apart)
            if hi_a < lo_b - 2.0 || hi_b < lo_a - 2.0 {
                return None;
            }
            let to_b = sub(b.from, a.from);
            let along = dot(to_b, ub);
            let across = [to_b[0] - ub[0] * along, to_b[1] - ub[1] * along, to_b[2] - ub[2] * along];
            (dot(across, across).sqrt() <= REACH).then_some(across)
        };
        let mut best: Option<(usize, f64, [f64; 3])> = None;
        for a in &mine {
            for b in &theirs {
                let Some(d) = shift(a, b) else { continue };
                let taken = mine.iter().filter(|m| theirs.iter().any(|t| shift(m, t).is_some_and(|e| (0..3).all(|i| (e[i] - d[i]).abs() < 0.5)))).count();
                let far = dot(d, d).sqrt();
                if best.is_none_or(|x| taken > x.0 || (taken == x.0 && far < x.1 - 1e-6)) {
                    best = Some((taken, far, d));
                }
            }
        }
        best.map(|x| x.2)
    }

    /// The connectors of a line, where it is placed by `m`.
    fn placed_connectors(&mut self, part: &str, m: &Mat) -> Vec<Connector> {
        let mut out = Vec::new();
        self.leaves(part, m, 0, &mut out);
        out.concat()
    }

    #[cfg(test)]
    pub(super) fn placed_connectors_of(&mut self, part: &str, m: &Mat) -> Vec<Connector> {
        self.placed_connectors(part, m)
    }

    /// The connectors of these lines, each placed as given, one list per part.
    fn held_connectors(&mut self, held: &[(u64, Mat)]) -> Vec<Vec<Connector>> {
        let mut out = Vec::new();
        for (id, m) in held {
            if let Some(part) = self.ed.doc.get(*id).map(|p| p.part.clone()) {
                self.leaves(&part, m, 0, &mut out);
            }
        }
        out
    }

    /// Where the collars of these lines are, each placed as given.
    fn held_collars(&mut self, held: &[(u64, Mat)]) -> Vec<[f64; 3]> {
        let mut out = Vec::new();
        for (id, m) in held {
            if let Some(part) = self.ed.doc.get(*id).map(|p| p.part.clone()) {
                out.extend(self.placed_sides(&part, m, 0).iter().map(|s| s.from));
            }
        }
        out
    }

    /// The ways to put these lines into a hole.
    fn held_ways(&mut self, held: &[(u64, Mat)], hole: &Mouth, grab: Option<[f64; 3]>) -> Vec<Way> {
        let mut out = free_ways(&self.held_connectors(held), hole, grab);
        no_collar_first(&mut out, &self.held_collars(held));
        out
    }

    /// The pin sides of a line, where it is placed by `m`.
    fn placed_sides(&mut self, part: &str, m: &Mat, depth: usize) -> Vec<Connector> {
        match self.section_of(part) {
            Some(file) => {
                let inside: Vec<(String, Mat)> = self.ed.doc.parts_of(file).map(|p| (p.part.clone(), p.matrix)).collect();
                if depth >= 16 {
                    return Vec::new();
                }
                inside.into_iter().flat_map(|(child, at)| self.placed_sides(&child, &mul(m, &at), depth + 1)).collect()
            }
            None => self.sides_of(part).iter().map(|s| s.placed(m)).collect(),
        }
    }

    /// The pin sides of a part (cached), in its own coordinates.
    fn sides_of(&mut self, part: &str) -> Arc<Vec<Connector>> {
        let key = normalize_file_name(part);
        if let Some(found) = self.sides.get(&key) {
            return found.clone();
        }
        let found = Arc::new(pin_sides(self.builder.resolver_mut(), &key).unwrap_or_default());
        self.sides.insert(key, found.clone());
        found
    }

    /// The lines of the file being edited that are shown, without those of `but`.
    fn shown_but(&mut self, but: &[u64]) -> Vec<(u64, String, Mat)> {
        let all: Vec<(u64, String, Mat)> = self.ed.doc.parts_of(self.ed.doc.active()).filter(|p| !but.contains(&p.id)).map(|p| (p.id, p.part.clone(), p.matrix)).collect();
        all.into_iter().filter(|p| self.visibility(p.0) == Visibility::Shown).collect()
    }

    /// The stretches of holes of the other lines along a line: from `origin` toward `d`, each as
    /// (start, end) distances.
    fn holes_along(&mut self, but: &[u64], origin: [f64; 3], d: [f64; 3]) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        for (_, part, m) in self.shown_but(but) {
            for h in self.placed_connectors(&part, &m) {
                let along = |p: [f64; 3]| dot(sub(p, origin), d);
                let on_line = |p: [f64; 3]| norm(sub(sub(p, origin), scale(d, along(p)))) < 0.5;
                if !male(h.kind) && on_line(h.from) && on_line(h.to) {
                    out.push((along(h.from).min(along(h.to)), along(h.from).max(along(h.to))));
                }
            }
        }
        out
    }

    /// [`Workspace::mouths_for_all`] of one line where it lies.
    pub fn mouths_for(&mut self, held: u64) -> Vec<Mouth> {
        let Some(m) = self.ed.doc.get(held).map(|p| p.matrix) else { return Vec::new() };
        self.mouths_for_all(&[(held, m)])
    }

    /// What can catch these lines, dragged together: both ends of every hole, of the other lines
    /// shown, that takes one of their free pins or axles; and, when they have free holes, the
    /// others' axles and (for round holes) the sides of their pins. One part with both only goes
    /// into holes: a pin is not threaded onto a pin.
    pub fn mouths_for_all(&mut self, held: &[(u64, Mat)]) -> Vec<Mouth> {
        let ids: Vec<u64> = held.iter().map(|h| h.0).collect();
        let parts = self.held_connectors(held);
        let shafts: Vec<ConnectorKind> = parts
            .iter()
            .enumerate()
            .flat_map(|(i, part)| {
                let others = &parts;
                // a pin or axle with an end that is not inside another held part
                part.iter().filter(move |c| male(c.kind) && [c.from, c.to].iter().any(|p| !others.iter().enumerate().any(|(j, o)| i != j && in_hole(*p, o))))
            })
            .map(|c| c.kind)
            .collect();
        let free = free_holes(&parts);
        let onto = !free.is_empty() && (shafts.is_empty() || parts.len() > 1);
        let round = free.iter().any(|h| h.kind == ConnectorKind::RoundHole);
        // a pin with an axle hole in its bush (32054) still takes an axle by that hole
        let axle_hole = free.iter().any(|h| h.kind == ConnectorKind::CrossHole);
        let others = self.shown_but(&ids);
        let mut out = Vec::new();
        if !shafts.is_empty() {
            for (id, part, m) in &others {
                for h in self.placed_connectors(part, m) {
                    if male(h.kind) || !shafts.iter().any(|s| s.fits(h.kind)) {
                        continue;
                    }
                    let d = h.direction();
                    for (at, inward) in [(h.from, d), (h.to, scale(d, -1.0))] {
                        out.push(Mouth { part: *id, kind: h.kind, at, inward, length: h.length(), side: h.side });
                    }
                }
            }
        }
        // after the holes, which come in pairs
        if onto || axle_hole {
            for (id, part, m) in &others {
                // a pin only goes into a round hole
                for side in if round && onto { self.placed_sides(part, m, 0) } else { Vec::new() } {
                    out.push(Mouth { part: *id, kind: ConnectorKind::Pin, at: side.to, inward: scale(side.direction(), -1.0), length: side.length(), side: [0.0; 3] });
                }
                // an axle goes into either, anywhere along it: from one end to the other
                for axle in self.placed_connectors(part, m).into_iter().filter(|c| c.kind == ConnectorKind::Axle) {
                    out.push(Mouth { part: *id, kind: ConnectorKind::Axle, at: axle.from, inward: axle.direction(), length: axle.length(), side: axle.side });
                }
            }
        }
        // a ball catches a socket and a socket a ball, at their centres
        let has = |k: ConnectorKind| parts.iter().flatten().any(|c| c.kind == k);
        let (balls, sockets) = (has(ConnectorKind::Ball), has(ConnectorKind::BallSocket));
        if balls || sockets {
            for (id, part, m) in &others {
                let all = self.placed_connectors(part, m);
                for c in &all {
                    let wanted = (c.kind == ConnectorKind::BallSocket && balls) || (c.kind == ConnectorKind::Ball && sockets);
                    if wanted {
                        let (d, either) = stem_of(c, &all);
                        // `side` is the way too when a ball may go in from either side
                        out.push(Mouth { part: *id, kind: c.kind, at: c.from, inward: d, length: 0.0, side: if either { d } else { [0.0; 3] } });
                    }
                }
            }
        }
        out
    }

    /// Where the lines of `held` go together when a ball or a socket `mouth` catches them: their socket (or ball)
    /// nearest to it comes onto its centre, and they turn about it so that the stem goes out by the opening
    /// (a ball in a socket, whatever the part is made of, does not run into it). `turn` then rolls them about that
    /// way, by steps of `degrees`: the ball joint is free to swivel.
    pub fn ball_poses(&mut self, held: &[(u64, Mat)], mouth: &Mouth, turn: i32, degrees: f64) -> Option<Vec<Mat>> {
        let want = if mouth.kind == ConnectorKind::BallSocket { ConnectorKind::Ball } else { ConnectorKind::BallSocket };
        let parts = self.held_connectors(held);
        let (all, mine) = parts
            .iter()
            .flat_map(|list| list.iter().filter(|c| c.kind == want).map(move |c| (list, c)))
            .min_by(|a, b| norm(sub(mouth.at, a.1.from)).total_cmp(&norm(sub(mouth.at, b.1.from))))?;
        let ((mut mine, mine_either), centre) = (stem_of(mine, all), mine.from);
        let mut way = mouth.inward;
        // a socket open on both sides takes the ball whichever way it comes: the one that turns the part least
        if dot(mine, way) < 0.0 {
            if mine_either {
                mine = scale(mine, -1.0);
            } else if norm(mouth.side) > 0.5 {
                way = scale(way, -1.0);
            }
        }
        let roll = (turn as f64 * if degrees > 0.0 { degrees } else { 90.0 }).to_radians();
        let aligned = norm(mine) >= 0.5 && norm(way) >= 0.5;
        let first = |v: [f64; 3]| {
            if !aligned {
                return v;
            }
            let (axis, angle) = between(mine, way);
            turned(v, axis, angle)
        };
        // a second ball (or socket) on the held lines, a second socket (or ball) of the others at the same distance:
        // the lines then turn about the first centre until the two meet, and only the roll about their line is left
        let spare: Vec<[f64; 3]> = parts.iter().flatten().filter(|c| c.kind == want && norm(sub(c.from, centre)) > 1.0).map(|c| c.from).collect();
        let mut pair = BallPair::One;
        let mut second: Option<([f64; 3], f64, [f64; 3], f64)> = None;
        if !spare.is_empty() {
            pair = BallPair::TooFar;
            let fixed: Vec<Mouth> = self.mouths_for_all(held).into_iter().filter(|m| m.kind == mouth.kind && norm(sub(m.at, mouth.at)) > 1.0).collect();
            for far in spare {
                let v = sub(far, centre);
                let u = first(v);
                let want_at = add(mouth.at, u);
                let best = fixed.iter().filter(|m| (norm(sub(m.at, mouth.at)) - norm(v)).abs() < PAIR_TOLERANCE).min_by(|a, b| norm(sub(a.at, want_at)).total_cmp(&norm(sub(b.at, want_at))));
                if let Some(m2) = best {
                    let w = unit(sub(m2.at, mouth.at));
                    let (axis, angle) = between(unit(u), w);
                    // the stem is then off its socket's way: the roll about the line brings it back as near as it goes
                    let stem = turned(if aligned { way } else { mine }, axis, angle);
                    let flat = |x: [f64; 3]| sub(x, scale(w, dot(w, x)));
                    let (p, q) = (flat(stem), flat(way));
                    let theta = if aligned && norm(p) > 1e-6 && norm(q) > 1e-6 { dot(w, cross(p, q)).atan2(dot(p, q)) } else { 0.0 };
                    second = Some((axis, angle, w, theta));
                    pair = BallPair::Both;
                    break;
                }
            }
        }
        self.ball_pair = pair;
        let rotate = |v: [f64; 3]| {
            let v1 = first(v);
            match second {
                Some((axis, angle, w, theta)) => turned(turned(v1, axis, angle), w, theta + roll),
                None if aligned => turned(v1, way, roll),
                None => v1,
            }
        };
        Some(held.iter().map(|(_, start)| placed_by(start, rotate, centre, mouth.at)).collect())
    }

    /// A point of the world (LDraw's axes) in the frame of the file being edited.
    pub fn to_file(&self, p: [f64; 3]) -> [f64; 3] {
        let f = self.frame();
        let v = sub(p, [f[3], f[7], f[11]]);
        // the frame only turns and moves: its inverse turn is the transpose
        [0, 1, 2].map(|c| f[c] * v[0] + f[4 + c] * v[1] + f[8 + c] * v[2])
    }

    /// The kinds of shaft that go in first, for this choice and for the one T would give next.
    pub fn thread_kinds(&mut self, held: &[(u64, Mat)], mouth: &Mouth, grab: Option<[f64; 3]>, choice: usize) -> Option<(ConnectorKind, ConnectorKind)> {
        let ways = self.held_ways(held, mouth, grab);
        let n = ways.len().max(1);
        Some((ways.get(choice % n)?.shaft.kind, ways.get((choice + 1) % n)?.shaft.kind))
    }

    /// [`Workspace::thread_poses`] of one line, as it was at `start`.
    #[allow(clippy::too_many_arguments)]
    pub fn thread_pose(&mut self, held: u64, start: &Mat, mouth: &Mouth, grab: Option<[f64; 3]>, choice: usize, turn: i32, degrees: f64) -> Option<Mat> {
        self.thread_poses(&[(held, *start)], mouth, grab, choice, turn, degrees)?.first().copied()
    }

    /// Where the lines of `held`, as they were, go together when `mouth` catches them, held at
    /// `grab` (a point of the file). `choice` runs through the ways of putting a pin or axle of
    /// theirs in (end for end), `turn` and `degrees` turn them about the hole's axis: quarter turns
    /// for a cross hole, steps of `degrees` for a round one.
    pub fn thread_poses(&mut self, held: &[(u64, Mat)], mouth: &Mouth, grab: Option<[f64; 3]>, choice: usize, turn: i32, degrees: f64) -> Option<Vec<Mat>> {
        self.thread_poses_deep(held, mouth, grab, choice, turn, degrees, 0.0)
    }

    /// [`Workspace::thread_poses`] with the shaft `deeper` LDU further in (negative: further out), between just
    /// touching the mouth and wholly inside.
    #[allow(clippy::too_many_arguments)]
    pub fn thread_poses_deep(&mut self, held: &[(u64, Mat)], mouth: &Mouth, grab: Option<[f64; 3]>, choice: usize, turn: i32, degrees: f64, deeper: f64) -> Option<Vec<Mat>> {
        debug_assert!(!male(mouth.kind), "a part with holes goes onto a pin with `onto_pose`");
        let ways = self.held_ways(held, mouth, grab);
        let way = *ways.get(choice % ways.len().max(1))?;
        let inward = mouth.inward;
        let (axis, angle) = between(way.lead, inward);
        // then the roll about the hole's axis
        let mut roll = 0.0;
        let step = if mouth.kind == ConnectorKind::CrossHole { 90.0 } else if degrees > 0.0 { degrees } else { 90.0 };
        if mouth.kind == ConnectorKind::CrossHole {
            let arm = turned(way.shaft.side, axis, angle);
            let to_hole = dot(inward, cross(arm, mouth.side)).atan2(dot(arm, mouth.side));
            // any arm will do: the nearest quarter
            let quarter = std::f64::consts::FRAC_PI_2;
            roll = to_hole - (to_hole / quarter).round() * quarter;
        }
        roll += (turn as f64 * step).to_radians();
        let rotate = |v: [f64; 3]| turned(turned(v, axis, angle), inward, roll);
        let depth = (DEPTH.min(way.shaft.length()) + deeper).clamp(0.0, way.shaft.length());
        let tip = add(mouth.at, scale(inward, depth));
        Some(held.iter().map(|(_, start)| placed_by(start, rotate, way.tip, tip)).collect())
    }

    /// The lines whose pins or axles already fill some of the hole of this mouth, `held` apart.
    pub fn occupants(&mut self, held: u64, hole: &Mouth) -> Vec<u64> {
        self.occupants_but(&[held], hole)
    }

    /// [`Workspace::occupants`], all of `held` apart.
    pub fn occupants_but(&mut self, held: &[u64], hole: &Mouth) -> Vec<u64> {
        self.occupants_of_each(held, &[hole]).pop().unwrap_or_default()
    }

    /// [`Workspace::occupants_but`] for several holes at once: the connectors of the other lines are worked out once,
    /// not once per hole (a group held by the mouse has thousands of holes, and the rest of the model thousands of
    /// connectors: one by one that was half a minute).
    pub fn occupants_of_each(&mut self, held: &[u64], holes: &[&Mouth]) -> Vec<Vec<u64>> {
        if holes.is_empty() {
            return Vec::new();
        }
        let others: Vec<(u64, String, Mat)> = self.ed.doc.parts_of(self.ed.doc.active()).filter(|p| !held.contains(&p.id)).map(|p| (p.id, p.part.clone(), p.matrix)).collect();
        // only the male ends matter
        let pins: Vec<(u64, Vec<Connector>)> = others
            .into_iter()
            .map(|(id, part, m)| (id, self.placed_connectors(&part, &m).into_iter().filter(|c| male(c.kind)).collect::<Vec<_>>()))
            .filter(|(_, c)| !c.is_empty())
            .collect();
        holes
            .iter()
            .map(|hole| {
                let along = |p: [f64; 3]| dot(sub(p, hole.at), hole.inward);
                let on_line = |p: [f64; 3]| norm(sub(sub(p, hole.at), scale(hole.inward, along(p)))) < 0.5;
                pins.iter()
                    .filter(|(_, cs)| {
                        cs.iter().any(|c| {
                            let (low, high) = (along(c.from).min(along(c.to)), along(c.from).max(along(c.to)));
                            on_line(c.from) && on_line(c.to) && high.min(hole.length) - low.max(0.0) > 0.5
                        })
                    })
                    .map(|(id, _)| *id)
                    .collect()
            })
            .collect()
    }

    /// Takes these lines out. Does not record history.
    pub fn remove_lines(&mut self, ids: &[u64]) {
        for &id in ids {
            self.ed.doc.remove(id);
        }
        self.fix_selection();
    }

    /// Takes out the lines that fill a hole and gives `held` (already placed there) the step of the
    /// first of them. Does not record history (checkpoint before).
    pub fn replace_occupants(&mut self, held: u64, occupants: &[u64]) {
        let step = occupants.first().and_then(|&id| self.ed.doc.step_of(id));
        for &id in occupants {
            self.ed.doc.remove(id);
        }
        if let Some(step) = step {
            // taking lines out may have left fewer steps
            self.ed.doc.set_step(held, step.min(self.ed.doc.step_count()));
        }
        self.fix_selection();
    }

    /// [`Workspace::onto_poses`] of one line, as it was at `start`.
    #[allow(clippy::too_many_arguments)]
    pub fn onto_pose(&mut self, held: u64, start: &Mat, side: &Mouth, grab: [f64; 3], choice: usize, turn: i32, degrees: f64) -> Option<Mat> {
        self.onto_poses(&[(held, *start)], side, grab, choice, turn, degrees)?.first().copied()
    }

    /// Where the lines of `held`, with holes, go together on a pin side that has caught them: their
    /// free hole nearest to `grab` (a point of the file) against the collar, or behind the parts
    /// already there. `choice` turns them end for end, `turn` about the pin by steps of `degrees`.
    /// `None` when the side is full.
    pub fn onto_poses(&mut self, held: &[(u64, Mat)], side: &Mouth, grab: [f64; 3], choice: usize, turn: i32, degrees: f64) -> Option<Vec<Mat>> {
        let ids: Vec<u64> = held.iter().map(|h| h.0).collect();
        let middle = |h: &Connector| scale(add(h.from, h.to), 0.5);
        let parts = self.held_connectors(held);
        let hole = free_holes(&parts).into_iter().filter(|h| h.kind == ConnectorKind::RoundHole).min_by(|a, b| norm(sub(middle(a), grab)).total_cmp(&norm(sub(middle(b), grab))))?;
        // from the collar toward the tip
        let out = scale(side.inward, -1.0);
        let collar = add(side.at, scale(side.inward, side.length));
        let thick = hole.length();
        let mut taken = self.holes_along(&ids, collar, out);
        taken.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut from: f64 = 0.0;
        for (a, b) in taken {
            if a < from + thick - 0.5 && b > from + 0.5 {
                from = b;
            }
        }
        // a part thicker than the side still goes against the collar
        if from > 0.5 && from + thick > side.length + 0.5 {
            return None;
        }
        let mut along = hole.direction();
        if dot(along, out) < 0.0 {
            along = scale(along, -1.0);
        }
        if choice % 2 == 1 {
            along = scale(along, -1.0);
        }
        let (axis, angle) = between(along, out);
        let roll = (turn as f64 * if degrees > 0.0 { degrees } else { 90.0 }).to_radians();
        let rotate = |v: [f64; 3]| turned(turned(v, axis, angle), out, roll);
        let target = add(collar, scale(out, from + thick * 0.5));
        Some(held.iter().map(|(_, start)| placed_by(start, rotate, middle(&hole), target)).collect())
    }

    /// Where the lines of `held`, with holes, go together on an axle that has caught them (`axle`:
    /// one end, toward the other, its length and an arm of its cross): their free hole nearest to
    /// `grab` at `wanted` along it, on the nearest free place half a stud apart. A cross hole lines
    /// up with the axle; `choice` turns them end for end, `turn` about it. `None` when it is full.
    #[allow(clippy::too_many_arguments)]
    pub fn axle_poses(&mut self, held: &[(u64, Mat)], axle: &Mouth, grab: [f64; 3], wanted: f64, choice: usize, turn: i32, degrees: f64) -> Option<Vec<Mat>> {
        let ids: Vec<u64> = held.iter().map(|h| h.0).collect();
        let middle = |h: &Connector| scale(add(h.from, h.to), 0.5);
        let parts = self.held_connectors(held);
        let hole = free_holes(&parts).into_iter().min_by(|a, b| norm(sub(middle(a), grab)).total_cmp(&norm(sub(middle(b), grab))))?;
        let out = axle.inward;
        let half = hole.length() * 0.5;
        // the places of the hole along the axle: wholly on it, or its middle when it is the longer
        let places: Vec<f64> = if hole.length() >= axle.length - 0.5 {
            vec![axle.length * 0.5]
        } else {
            (0..).map(|k| half + 10.0 * k as f64).take_while(|c| *c <= axle.length - half + 0.5).collect()
        };
        let taken = self.holes_along(&ids, axle.at, out);
        let place = places.into_iter().filter(|&c| !taken.iter().any(|&(a, b)| a < c + half - 0.5 && b > c - half + 0.5)).min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()))?;
        let mut along = hole.direction();
        if dot(along, out) < 0.0 {
            along = scale(along, -1.0);
        }
        if choice % 2 == 1 {
            along = scale(along, -1.0);
        }
        let (axis, angle) = between(along, out);
        let cross_hole = hole.kind == ConnectorKind::CrossHole;
        let mut roll = 0.0;
        if cross_hole {
            let arm = turned(hole.side, axis, angle);
            let to_axle = dot(out, cross(arm, axle.side)).atan2(dot(arm, axle.side));
            let quarter = std::f64::consts::FRAC_PI_2;
            roll = to_axle - (to_axle / quarter).round() * quarter;
        }
        roll += (turn as f64 * if cross_hole || degrees <= 0.0 { 90.0 } else { degrees }).to_radians();
        let rotate = |v: [f64; 3]| turned(turned(v, axis, angle), out, roll);
        let target = add(axle.at, scale(out, place));
        Some(held.iter().map(|(_, start)| placed_by(start, rotate, middle(&hole), target)).collect())
    }

    /// The hole the line is threaded in, if it is a pin or an axle that sits in one: the one it fills
    /// the most.
    pub fn threaded(&mut self, id: u64) -> Option<Threaded> {
        let line = self.ed.doc.get(id)?.clone();
        let shafts = self.placed_connectors(&line.part, &line.matrix);
        let mouths = self.mouths_for(id);
        let mut best: Option<(f64, Threaded)> = None;
        for s in shafts.iter().filter(|c| male(c.kind)) {
            let d = s.direction();
            // each hole shows two mouths: take them in pairs
            for pair in mouths.chunks(2) {
                let [a, b] = pair else { continue };
                if !s.kind.fits(a.kind) || dot(d, a.inward).abs() < 0.999 {
                    continue;
                }
                let along = |p: [f64; 3]| dot(sub(p, s.from), d);
                let off = norm(sub(sub(a.at, s.from), scale(d, along(a.at))));
                let (low, high) = (along(a.at).min(along(b.at)), along(a.at).max(along(b.at)));
                let filled = high.min(s.length()) - low.max(0.0);
                // a part set by hand is seldom on the hole's axis to the unit: a LDU off still sits in it
                if off > 1.0 || filled <= 0.5 || best.is_some_and(|(f, _)| f >= filled) {
                    continue;
                }
                // the end of the hole toward the middle of the shaft: what sticks out is there
                let middle = s.length() * 0.5;
                let mouth = if (middle - along(a.at)) * (along(b.at) - along(a.at)) <= 0.0 { *a } else { *b };
                best = Some((filled, Threaded { mouth }));
            }
        }
        best.map(|b| b.1)
    }

    /// Slides a threaded line along its hole by `by` units (positive: further in), as far as the
    /// collars let it (unless overlaps are allowed). One undo step; overlaps do not block it, a pin shares its hole by nature.
    pub fn slide_threaded(&mut self, id: u64, by: f64) -> bool {
        let Some(t) = self.threaded(id) else { return false };
        let Some(line) = self.ed.doc.get(id).cloned() else { return false };
        let d = t.mouth.inward;
        let collars: Vec<[f64; 3]> = self.placed_sides(&line.part, &line.matrix, 0).into_iter().filter(|s| dot(s.direction(), d).abs() > 0.999).map(|s| s.from).collect();
        // each collar and the holes on its line, as distances along the way in
        // with the constraints off nothing stops it: a part may be pushed through what is in its way
        let collars = if self.avoid_overlaps { collars } else { Vec::new() };
        let stops: Vec<(f64, Vec<(f64, f64)>)> = collars.into_iter().map(|c| (dot(sub(c, t.mouth.at), d), self.holes_along(&[id], t.mouth.at, d))).collect();
        // a collar going from `c0` to `c1` enters a hole it was not in
        let enters = |c0: f64, c1: f64, holes: &[(f64, f64)]| holes.iter().any(|&(a, b)| c0.min(c1) < b - 0.5 && c0.max(c1) > a + 0.5 && !(c0 > a + 0.5 && c0 < b - 0.5));
        // as far as asked, or up to the last step before a collar would enter a hole
        let mut travel: f64 = 0.0;
        while travel.abs() < by.abs() - 1e-9 {
            let next = travel + (by.abs() - travel.abs()).min(10.0).copysign(by);
            if stops.iter().any(|(c, holes)| enters(c + travel, c + next, holes)) {
                break;
            }
            travel = next;
        }
        if travel == 0.0 {
            return false;
        }
        let mut m = line.matrix;
        for row in 0..3 {
            m[4 * row + 3] += d[row] * travel;
        }
        self.set_place(id, m)
    }

    /// Turns a threaded line end for end (the next way of putting it in the same mouth). One undo step.
    pub fn flip_threaded(&mut self, id: u64) -> bool {
        let Some(t) = self.threaded(id) else { return false };
        let Some(line) = self.ed.doc.get(id).cloned() else { return false };
        let shafts = self.placed_connectors(&line.part, &line.matrix);
        let mut all = ways(&shafts, &t.mouth, None);
        let collars = self.held_collars(&[(id, line.matrix)]);
        no_collar_first(&mut all, &collars);
        if all.len() < 2 {
            return false;
        }
        // the way it is in now: its tip is the one inside the hole, and it needs no turning
        let inside = |w: &Way| dot(sub(w.tip, t.mouth.at), t.mouth.inward);
        let now = (0..all.len()).filter(|&i| inside(&all[i]) > 0.0 && dot(all[i].lead, t.mouth.inward) > 0.999).max_by(|&a, &b| inside(&all[a]).total_cmp(&inside(&all[b])));
        let other = (now.unwrap_or(0) + 1) % all.len();
        let Some(m) = self.thread_pose(id, &line.matrix, &t.mouth, None, other, 0, 90.0) else { return false };
        self.set_place(id, m)
    }

    /// The pin or axle a line sits on by its holes, when it is the one place it is held at (all the pins and axles
    /// through its holes are on one line): where it passes the hole and its direction, and whether the hole is a
    /// cross. The line can turn about it. `None` when it has no hole on a pin, or is held in two directions.
    pub fn pivot_pin(&mut self, id: u64) -> Option<([f64; 3], [f64; 3], bool)> {
        self.pivot_found(id).map(|(at, axis, cross, _, _)| (at, axis, cross))
    }

    /// The pins and axles a line sits on by its holes, as the lines (each one place it could turn about), the
    /// pivot to turn about and the lines that turn with it. A beam pinned at both ends turns about the pin whose
    /// far side is the bigger (or, level, the older in the file: the ground), and carries the other end along.
    fn pivots_of(&mut self, id: u64) -> Vec<([f64; 3], [f64; 3], bool, Vec<u64>)> {
        let Some(line) = self.ed.doc.get(id).cloned() else { return Vec::new() };
        let mine: Vec<Connector> = self.placed_connectors(&line.part, &line.matrix).into_iter().filter(|c| !male(c.kind)).collect();
        if mine.is_empty() {
            return Vec::new();
        }
        // (where, direction, cross, the pin's line)
        let mut found: Vec<([f64; 3], [f64; 3], bool, u64)> = Vec::new();
        for (pin, part, m) in self.shown_but(&[id]) {
            for s in self.placed_connectors(&part, &m).into_iter().filter(|c| male(c.kind)) {
                let ds = s.direction();
                for h in &mine {
                    let dh = h.direction();
                    if !s.kind.fits(h.kind) || dot(ds, dh).abs() < 0.999 {
                        continue;
                    }
                    let c = sub(s.from, h.from);
                    let lateral = norm(sub(c, scale(dh, dot(c, dh))));
                    let t = |p: [f64; 3]| dot(sub(p, h.from), dh);
                    let (s0, s1) = (t(s.from).min(t(s.to)), t(s.from).max(t(s.to)));
                    if lateral < 1.0 && s1.min(h.length()) - s0.max(0.0) > 0.5 {
                        found.push((scale(add(h.from, h.to), 0.5), ds, h.kind == ConnectorKind::CrossHole, pin));
                    }
                }
            }
        }
        // the pins on one line are one pivot
        let mut pivots: Vec<([f64; 3], [f64; 3], bool, Vec<u64>)> = Vec::new();
        for f in &found {
            let same = |p: &([f64; 3], [f64; 3], bool, Vec<u64>)| dot(p.1, f.1).abs() > 0.999 && norm(sub(sub(f.0, p.0), scale(p.1, dot(sub(f.0, p.0), p.1)))) < 1.0;
            match pivots.iter_mut().find(|p| same(p)) {
                Some(p) => p.3.push(f.3),
                None => pivots.push((f.0, f.1, f.2, vec![f.3])),
            }
        }
        // a ball in a socket (or a socket on a ball) is a pivot too: free about its centre, rolled about its stem
        let all_mine = self.placed_connectors(&line.part, &line.matrix);
        for (other, part, m) in self.shown_but(&[id]) {
            let theirs = self.placed_connectors(&part, &m);
            for c in all_mine.iter().filter(|c| matches!(c.kind, ConnectorKind::Ball | ConnectorKind::BallSocket)) {
                for o in theirs.iter().filter(|o| o.kind != c.kind && matches!(o.kind, ConnectorKind::Ball | ConnectorKind::BallSocket) && norm(sub(o.from, c.from)) < 1.0) {
                    let (mine_way, theirs_way) = (stem_of(c, &all_mine).0, stem_of(o, &theirs).0);
                    let way = if norm(mine_way) > 0.5 { mine_way } else if norm(theirs_way) > 0.5 { theirs_way } else { [0.0, 1.0, 0.0] };
                    pivots.push((c.from, way, false, vec![other]));
                }
            }
        }
        pivots
    }

    /// Every place the line could turn about: where, and whether it is a ball. Empty when it sits on nothing.
    pub fn pivot_options(&mut self, id: u64) -> Vec<([f64; 3], bool)> {
        self.pivots_of(id).into_iter().map(|(at, _, _, pins)| (at, pins.len() == 1 && self.is_ball_pivot(id, at))).collect()
    }

    fn is_ball_pivot(&mut self, id: u64, at: [f64; 3]) -> bool {
        let Some(line) = self.ed.doc.get(id).cloned() else { return false };
        self.placed_connectors(&line.part, &line.matrix).iter().any(|c| matches!(c.kind, ConnectorKind::Ball | ConnectorKind::BallSocket) && norm(sub(c.from, at)) < 1.0)
    }

    /// Makes `at` (one of the [`Workspace::pivot_options`]) the place the line turns about, until it is no longer one.
    pub fn choose_pivot(&mut self, id: u64, at: [f64; 3]) {
        self.pivot_choice = Some((id, at));
        self.swing_cache = None;
    }

    /// Takes the next of the places the line could turn about (the one in use, then the others in turn), and returns how
    /// many lines turn with it. `None` when it sits on nothing.
    pub fn next_pivot(&mut self, id: u64) -> Option<usize> {
        let options = self.pivot_options(id);
        let (now, _, _, _, _) = self.pivot_found(id)?;
        let i = options.iter().position(|o| norm(sub(o.0, now)) < 1.0).unwrap_or(0);
        self.choose_pivot(id, options[(i + 1) % options.len()].0);
        self.pivot_found(id).map(|f| f.4.len())
    }

    fn pivot_found(&mut self, id: u64) -> Option<([f64; 3], [f64; 3], bool, Vec<u64>, Vec<u64>)> {
        let mut pivots = self.pivots_of(id);
        // the one chosen by hand, if it is still there
        if let Some((cid, cat)) = self.pivot_choice {
            if cid == id {
                if let Some(i) = pivots.iter().position(|p| norm(sub(p.0, cat)) < 1.0) {
                    pivots = vec![pivots.swap_remove(i)];
                }
            }
        }
        let order: Vec<u64> = self.shown_but(&[]).iter().map(|p| p.0).collect();
        let index = |g: &u64| order.iter().position(|o| o == g).unwrap_or(usize::MAX);
        let mut best: Option<(([f64; 3], [f64; 3], bool, Vec<u64>), Vec<u64>, (bool, usize, std::cmp::Reverse<usize>))> = None;
        for (at, axis, cross, pins) in pivots {
            let (group, both_ends) = self.attached_to(id, &pins, at, axis);
            // held at both ends last; then the smaller side; then the one that leaves the oldest line where it is
            let key = (both_ends, group.len(), std::cmp::Reverse(group.iter().map(index).min().unwrap_or(0)));
            if best.as_ref().map_or(true, |b| key < b.2) {
                best = Some(((at, axis, cross, pins), group, key));
            }
        }
        best.map(|((at, axis, cross, pins), group, _)| (at, axis, cross, pins, group))
    }

    /// The lines that turn with `id` about its pivot: those joined to it, by a pin or axle in a hole or a ball in a
    /// socket, other than through the pins it turns on. When the chain comes back to the pivot (a part that holds the
    /// same pin from the other side, or one on the line of the pivot) the pivot is held at both ends: `id` alone, and true.
    fn attached_to(&mut self, id: u64, pins: &[u64], at: [f64; 3], axis: [f64; 3]) -> (Vec<u64>, bool) {
        let parts: Vec<(u64, Vec<Connector>)> = self.shown_but(&[]).into_iter().filter(|p| !pins.contains(&p.0)).map(|(i, part, m)| (i, self.placed_connectors(&part, &m))).collect();
        let on_pivot = |list: &[Connector]| {
            list.iter().any(|c| {
                let ball = matches!(c.kind, ConnectorKind::Ball | ConnectorKind::BallSocket) && norm(sub(c.from, at)) < 1.0;
                ball || (!male(c.kind) && dot(c.direction(), axis).abs() > 0.999 && norm(sub(sub(c.from, at), scale(axis, dot(sub(c.from, at), axis)))) < 1.0)
            })
        };
        let touching = |a: &[Connector], b: &[Connector]| {
            let shaft_in_hole = |s: &Connector, h: &Connector| {
                let (ds, dh) = (s.direction(), h.direction());
                if !male(s.kind) || male(h.kind) || !s.kind.fits(h.kind) || dot(ds, dh).abs() < 0.999 {
                    return false;
                }
                let c = sub(s.from, h.from);
                let t = |p: [f64; 3]| dot(sub(p, h.from), dh);
                let (s0, s1) = (t(s.from).min(t(s.to)), t(s.from).max(t(s.to)));
                norm(sub(c, scale(dh, dot(c, dh)))) < 1.0 && s1.min(h.length()) - s0.max(0.0) > 0.5
            };
            let ball_in_socket = |x: &Connector, y: &Connector| x.kind == ConnectorKind::Ball && y.kind == ConnectorKind::BallSocket && norm(sub(x.from, y.from)) < 1.0;
            a.iter().any(|x| b.iter().any(|y| shaft_in_hole(x, y) || shaft_in_hole(y, x) || ball_in_socket(x, y) || ball_in_socket(y, x)))
        };
        let mut group = vec![id];
        let Some(start) = parts.iter().position(|p| p.0 == id) else { return (group, false) };
        let mut seen = vec![false; parts.len()];
        seen[start] = true;
        let mut queue = vec![start];
        while let Some(i) = queue.pop() {
            for j in 0..parts.len() {
                if !seen[j] && touching(&parts[i].1, &parts[j].1) {
                    // reaching a part that holds the pivot: it is held at the other end too
                    if on_pivot(&parts[j].1) {
                        return (vec![id], true);
                    }
                    seen[j] = true;
                    group.push(parts[j].0);
                    queue.push(j);
                }
            }
        }
        (group, false)
    }

    /// Starts swinging the line `id` about the pin, axle or ball it sits on, from the point `grab` of it that the
    /// pointer took. `None` when it sits on none (or is held at both ends).
    pub fn swing_start(&mut self, id: u64, grab: [f64; 3]) -> Option<Swing> {
        let (at, axis, cross, _, group) = self.pivot_found(id)?;
        let mine = self.ed.doc.get(id)?.clone();
        let ball = self.placed_connectors(&mine.part, &mine.matrix).iter().any(|c| matches!(c.kind, ConnectorKind::Ball | ConnectorKind::BallSocket) && norm(sub(c.from, at)) < 1.0);
        let starts = group.iter().filter_map(|g| self.ed.doc.get(*g).map(|p| (p.id, p.matrix))).collect();
        Some(Swing { at, axis: unit(axis), ball, cross, grab, starts })
    }

    /// Swings the lines of `swing` to where the pointer ray (`origin`, `dir`) takes the point that was grabbed: on a
    /// ball, the grabbed point follows the pointer over the sphere about the ball; on a pin or axle, the part turns
    /// about the axis by the pointer's angle (by 15 degrees at a time with `coarse`, by quarters in a cross hole).
    /// Returns the turn in degrees; `None` when the ray gives nothing (parallel to the plane of the turn).
    pub fn swing_to(&mut self, swing: &Swing, origin: [f64; 3], dir: [f64; 3], coarse: bool) -> Option<f64> {
        let (axis, angle) = if swing.ball {
            let v0 = sub(swing.grab, swing.at);
            let radius = norm(v0).max(20.0);
            let to_centre = sub(swing.at, origin);
            let along = dot(to_centre, dir);
            let miss = dot(to_centre, to_centre) - along * along;
            let reach = radius * radius - miss;
            // the side of the sphere the part was taken on (the pointer may see it from either): the other side
            // would make the part follow the pointer the wrong way. The nearest point of the ray when it misses.
            let hit = if reach >= 0.0 {
                let [near, far] = [along - reach.sqrt(), along + reach.sqrt()].map(|t| add(origin, scale(dir, t)));
                if dot(sub(near, swing.at), v0) >= dot(sub(far, swing.at), v0) { near } else { far }
            } else {
                add(origin, scale(dir, along))
            };
            let v = sub(hit, swing.at);
            if norm(v) < 1e-6 {
                return None;
            }
            between(unit(v0), unit(v))
        } else {
            let tilt = dot(dir, swing.axis);
            if tilt.abs() < 0.05 {
                return None;
            }
            let hit = add(origin, scale(dir, dot(sub(swing.at, origin), swing.axis) / tilt));
            let flat = |x: [f64; 3]| sub(x, scale(swing.axis, dot(x, swing.axis)));
            let (r0, r) = (flat(sub(swing.grab, swing.at)), flat(sub(hit, swing.at)));
            if norm(r0) < 1e-6 || norm(r) < 1e-6 {
                return None;
            }
            let mut angle = dot(swing.axis, cross(r0, r)).atan2(dot(r0, r)).to_degrees();
            let step = if swing.cross { 90.0 } else if coarse { 15.0 } else { 0.0 };
            if step > 0.0 {
                angle = (angle / step).round() * step;
            }
            (swing.axis, angle.to_radians())
        };
        for (id, start) in &swing.starts {
            let columns = [0, 1, 2].map(|c| turned([start[c], start[4 + c], start[8 + c]], axis, angle));
            let origin = add(swing.at, turned(sub([start[3], start[7], start[11]], swing.at), axis, angle));
            let mut m = *start;
            for row in 0..3 {
                for (c, column) in columns.iter().enumerate() {
                    m[4 * row + c] = (column[row] * 1e6).round() / 1e6 + 0.0;
                }
                m[4 * row + 3] = (origin[row] * 1e6).round() / 1e6 + 0.0;
            }
            self.ed.doc.set_matrix(*id, m);
        }
        Some(angle.to_degrees())
    }

    /// A turn of a part that sits on a pin, an axle or a ball, by `degrees` about the world axis `axis` (0 = X, 1 = up,
    /// 2 = Z): it turns about its pivot with what is attached to it, and does not settle onto a support (it would
    /// leave its joint). `None`: the line is on no pivot, the turn is the usual one. `Some(None)`: refused (a pin
    /// only turns about its own axis). The lines are those of `starts` as they began; the rest of the chain is
    /// remembered from the first call of a gesture.
    pub(super) fn pivot_turn(&mut self, starts: &[(u64, Mat)], axis: usize, degrees: f64) -> Option<Option<Vec<(Placed, Mat)>>> {
        let &[(id, start)] = starts else { return None };
        if !self.snap_connections {
            return None;
        }
        let swing = match &self.swing_cache {
            Some((cached, at, swing)) if *cached == id && *at == start => swing.clone(),
            _ => {
                let swing = self.swing_start(id, [0.0; 3])?;
                self.swing_cache = Some((id, start, swing.clone()));
                swing
            }
        };
        if !swing.ball {
            let world = [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]][axis];
            if dot(world, swing.axis).abs() < 0.999 {
                return Some(None);
            }
        }
        let group = swing
            .starts
            .iter()
            .filter_map(|(gid, m)| Some((self.ed.doc.get(*gid)?.clone(), tessera_core::edit::turn_world_degrees(m, axis, degrees, swing.at))))
            .collect();
        Some(Some(group))
    }

    /// Puts the lines of `swing` back where it began.
    pub fn swing_undo(&mut self, swing: &Swing) {
        for (id, start) in &swing.starts {
            self.ed.doc.set_matrix(*id, *start);
        }
    }

    /// Turns a line about the pin or axle it sits on (see [`Workspace::pivot_pin`]): a quarter in a cross hole,
    /// `degrees` in a round one. One undo step.
    pub fn roll_on_pin(&mut self, id: u64, turns: i32, degrees: f64) -> bool {
        let Some((at, axis, cross, _, group)) = self.pivot_found(id) else { return false };
        let step = if cross || degrees <= 0.0 { 90.0 } else { degrees };
        let angle = (turns as f64 * step).to_radians();
        let mut moves = Vec::new();
        for line in group {
            let Some(p) = self.ed.doc.get(line).cloned() else { continue };
            let start = p.matrix;
            let columns = [0, 1, 2].map(|c| turned([start[c], start[4 + c], start[8 + c]], axis, angle));
            let origin = add(at, turned(sub([start[3], start[7], start[11]], at), axis, angle));
            let mut m = start;
            for row in 0..3 {
                for (c, column) in columns.iter().enumerate() {
                    m[4 * row + c] = (column[row] * 1e6).round() / 1e6 + 0.0;
                }
                m[4 * row + 3] = (origin[row] * 1e6).round() / 1e6 + 0.0;
            }
            moves.push((p, m));
        }
        self.write(&moves)
    }

    /// Turns a threaded line about its axis: a quarter in a cross hole, `degrees` in a round one,
    /// where it is (not back to the depth it was caught at). One undo step.
    pub fn roll_threaded(&mut self, id: u64, turns: i32, degrees: f64) -> bool {
        let Some(t) = self.threaded(id) else { return false };
        let Some(line) = self.ed.doc.get(id).cloned() else { return false };
        let step = if t.mouth.kind == ConnectorKind::CrossHole { 90.0 } else if degrees > 0.0 { degrees } else { 90.0 };
        let angle = (turns as f64 * step).to_radians();
        let axis = t.mouth.inward;
        let start = line.matrix;
        let columns = [0, 1, 2].map(|c| turned([start[c], start[4 + c], start[8 + c]], axis, angle));
        let from_axis = sub([start[3], start[7], start[11]], t.mouth.at);
        let origin = add(t.mouth.at, turned(from_axis, axis, angle));
        let mut m = start;
        for row in 0..3 {
            for (c, column) in columns.iter().enumerate() {
                m[4 * row + c] = (column[row] * 1e6).round() / 1e6 + 0.0;
            }
            m[4 * row + 3] = (origin[row] * 1e6).round() / 1e6 + 0.0;
        }
        self.set_place(id, m)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{skip_without_library, ws};
    use super::*;
    use tessera_core::math::IDENTITY;

    fn shafts(w: &mut Workspace, id: u64) -> Vec<Connector> {
        let p = w.ed.doc.get(id).unwrap().clone();
        w.placed_connectors(&p.part, &p.matrix)
    }

    fn at(x: f64, y: f64, z: f64) -> Mat {
        let mut m = IDENTITY;
        (m[3], m[7], m[11]) = (x, y, z);
        m
    }

    /// The ends of a segment in order, rounded.
    fn span(c: &Connector) -> ([i64; 3], [i64; 3]) {
        let (a, b) = (c.from.map(|v| v.round() as i64), c.to.map(|v| v.round() as i64));
        (a.min(b), a.max(b))
    }

    #[test]
    fn a_hole_catches_a_pin_up_to_its_collar_and_it_slides_flips_and_turns_there() {
        let Some(mut w) = ws() else { return skip_without_library() };
        // a beam along Z whose holes are upright, and a pin lying along X
        w.add_at("32523.dat", 4, at(0.0, 0.0, 0.0)).unwrap();
        let pin = w.add_at("2780.dat", 0, at(200.0, -50.0, 0.0)).unwrap();
        let mouths = w.mouths_for(pin);
        assert_eq!(mouths.len(), 6);
        // the top of the middle hole (Y down)
        let top = *mouths.iter().find(|m| m.at == [0.0, -10.0, 0.0]).unwrap();
        assert!(w.threaded(pin).is_none());
        let start = w.ed.doc.get(pin).unwrap().matrix;
        let m = w.thread_pose(pin, &start, &top, None, 0, 0, 90.0).unwrap();
        w.set_place(pin, m);
        // upright, half in the hole: the collar on the face
        assert_eq!(span(&shafts(&mut w, pin)[0]), ([0, -30, 0], [0, 10, 0]));
        assert_eq!(w.threaded(pin).unwrap().mouth.at, [0.0, -10.0, 0.0]);

        assert!(!w.slide_threaded(pin, 10.0), "the collar is against the beam");
        assert!(w.slide_threaded(pin, -10.0));
        assert_eq!(span(&shafts(&mut w, pin)[0]), ([0, -40, 0], [0, 0, 0]));
        w.undo();
        let before = w.ed.doc.get(pin).unwrap().matrix;
        assert!(w.flip_threaded(pin));
        assert_eq!(span(&shafts(&mut w, pin)[0]), ([0, -30, 0], [0, 10, 0]), "same place");
        assert_ne!(w.ed.doc.get(pin).unwrap().matrix, before, "the other end first");
        assert!(w.roll_threaded(pin, 1, 45.0));
        assert_eq!(span(&shafts(&mut w, pin)[0]), ([0, -30, 0], [0, 10, 0]), "turning moves it nowhere");
    }

    #[test]
    fn an_axle_lines_its_cross_up_with_the_hole_and_a_pin_does_not_enter_a_cross() {
        let Some(mut w) = ws() else { return skip_without_library() };
        // the 8 tooth gear: a cross hole along Z; here turned 30° about it
        let (s, c) = 30f64.to_radians().sin_cos();
        let gear = w.add_at("3647.dat", 7, [c, -s, 0.0, 0.0, s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]).unwrap();
        let axle = w.add_at("3705.dat", 0, at(100.0, 0.0, 0.0)).unwrap();
        let mouth = *w.mouths_for(axle).iter().find(|m| m.at[2] < 0.0).unwrap();
        let start = w.ed.doc.get(axle).unwrap().matrix;
        for turn in 0..2 {
            let m = w.thread_pose(axle, &start, &mouth, None, 0, turn, 15.0).unwrap();
            w.set_place(axle, m);
            let shaft = shafts(&mut w, axle)[0];
            // an arm of the axle along an arm of the hole, or a quarter from it
            let cos = dot(shaft.side, mouth.side).abs();
            assert!(cos < 1e-3 || cos > 0.999, "turn {turn}: {cos}");
            assert!(shaft.direction()[2].abs() > 0.999);
        }
        assert_eq!(w.threaded(axle).unwrap().mouth.part, gear);
        let pin = w.add_at("2780.dat", 0, at(200.0, 0.0, 0.0)).unwrap();
        assert!(w.mouths_for(pin).is_empty());
    }

    #[test]
    fn only_a_free_end_goes_in_first_and_the_pin_comes_before_the_axle() {
        let Some(mut w) = ws() else { return skip_without_library() };
        w.add_at("18654.dat", 4, at(0.0, 0.0, 0.0)).unwrap();
        // axle-pin: pin from -20 to 0, axle from 0 to 20
        let part = w.add_at("3749.dat", 7, at(200.0, 0.0, 0.0)).unwrap();
        let mouth = w.mouths_for(part)[0];
        let all = w.placed_connectors("3749.dat", &at(200.0, 0.0, 0.0));
        let list = ways(&all, &mouth, None);
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].shaft.kind, list[1].shaft.kind), (ConnectorKind::Pin, ConnectorKind::Axle));
        assert_eq!(list[0].tip.map(|v| v.round()), [180.0, 0.0, 0.0]);
        assert_eq!(list[1].tip.map(|v| v.round()), [220.0, 0.0, 0.0]);
        // held by the axle, even close to the collar: the axle goes in first
        let held = ways(&all, &mouth, Some([203.0, -6.0, 0.0]));
        assert_eq!(held[0].shaft.kind, ConnectorKind::Axle);
        assert_eq!(held[1].shaft.kind, ConnectorKind::Pin);
        let held = ways(&all, &mouth, Some([197.0, -8.0, 0.0]));
        assert_eq!(held[0].shaft.kind, ConnectorKind::Pin);
    }

    #[test]
    fn a_plain_pin_goes_in_by_the_end_held() {
        let Some(mut w) = ws() else { return skip_without_library() };
        w.add_at("18654.dat", 4, at(0.0, 0.0, 0.0)).unwrap();
        let pin = w.add_at("2780.dat", 0, at(200.0, 0.0, 0.0)).unwrap();
        let mouth = w.mouths_for(pin)[0];
        let all = shafts(&mut w, pin);
        for x in [185.0, 215.0] {
            assert_eq!(ways(&all, &mouth, Some([x, -6.0, 0.0]))[0].tip[0].round(), if x < 200.0 { 180.0 } else { 220.0 });
        }
    }

    #[test]
    fn two_half_beams_fill_a_pin_side_and_one_alone_slides_between_the_collars() {
        let Some(mut w) = ws() else { return skip_without_library() };
        // a pin along X: collar at 0, two sides of 20
        let pin = w.add_at("2780.dat", 0, at(0.0, 0.0, 0.0)).unwrap();
        // two half beams lying elsewhere, their holes upright
        let first = w.add_at("32250.dat", 4, at(200.0, 0.0, 0.0)).unwrap();
        let second = w.add_at("32250.dat", 14, at(300.0, 0.0, 0.0)).unwrap();
        let side = *w.mouths_for(first).iter().find(|m| m.at[0] > 10.0).unwrap();
        assert_eq!((side.part, side.kind, side.length), (pin, ConnectorKind::Pin, 20.0));
        let seat = |w: &mut Workspace, id: u64| -> Option<(i64, i64)> {
            let start = w.ed.doc.get(id).unwrap().matrix;
            let grab = [start[3], start[7], start[11] + 40.0];
            let m = w.onto_pose(id, &start, &side, grab, 0, 0, 90.0)?;
            w.set_place(id, m);
            // the hole of it that is on the pin
            let on = shafts(w, id).into_iter().find(|c| c.kind == ConnectorKind::RoundHole && c.from[1].abs() < 0.5 && c.from[2].abs() < 0.5 && c.direction()[0].abs() > 0.99)?;
            let (a, b) = span(&on);
            Some((a[0], b[0]))
        };
        // against the collar, then behind
        assert_eq!(seat(&mut w, first), Some((0, 10)));
        assert_eq!(seat(&mut w, second), Some((10, 20)));
        let third = w.add_at("32250.dat", 1, at(400.0, 0.0, 0.0)).unwrap();
        assert_eq!(seat(&mut w, third), None, "the side is full");

        // with one half beam the pin has a play of one step, with two none
        w.ed.edit(|d| d.remove(second));
        let x = |w: &Workspace| w.ed.doc.get(pin).unwrap().matrix[3].round();
        let mouth = w.threaded(pin).unwrap().mouth;
        let out = if mouth.inward[0] > 0.0 { -10.0 } else { 10.0 };
        let collar_in = -out;
        assert!(!w.slide_threaded(pin, collar_in), "the collar cannot enter the hole: {mouth:?}");
        assert_eq!(x(&w), 0.0);
        assert!(w.slide_threaded(pin, out));
        assert!(w.slide_threaded(pin, collar_in), "back to the collar");
        assert!(!w.slide_threaded(pin, collar_in * 5.0));
        assert_eq!(x(&w), 0.0);
    }

    #[test]
    fn no_edit_puts_a_part_on_its_twin() {
        let Some(mut w) = ws() else { return skip_without_library() };
        w.avoid_overlaps = false;
        w.gravity = false;
        let a = w.add_at("2780.dat", 0, at(0.0, 0.0, 0.0)).unwrap();
        assert!(w.add_at("2780.dat", 4, at(0.0, 0.0, 0.0)).is_none(), "whatever the colour");
        assert!(std::mem::take(&mut w.refused_double));
        // the pin turned end for end is the same pin at the same place
        assert!(w.add_at("2780.dat", 0, [-1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0]).is_none());
        // paste and duplicate go beside
        w.select_only(Some(a));
        assert!(w.copy_selected());
        assert!(w.paste());
        assert!(w.paste());
        let places: Vec<i64> = w.ed.doc.parts().map(|p| (p.matrix[3] * 10.0 + p.matrix[11]).round() as i64).collect();
        assert_eq!(places.len(), 3);
        assert!(places.iter().collect::<std::collections::HashSet<_>>().len() == 3, "{places:?}");
        // nor can a part be moved or typed onto another
        let b = w.selection()[0];
        let there = w.ed.doc.get(b).unwrap().matrix;
        assert!(!w.set_place(b, at(0.0, 0.0, 0.0)));
        assert!(!w.translate_selected([-there[3], -there[7], -there[11]], false));
        assert_eq!(w.ed.doc.get(b).unwrap().matrix, there);
        assert!(w.refused_double);
    }

    #[test]
    fn a_hole_with_a_pin_in_it_is_occupied_and_its_pin_can_be_replaced() {
        let Some(mut w) = ws() else { return skip_without_library() };
        w.add_at("32523.dat", 4, at(0.0, 0.0, 0.0)).unwrap();
        let old = w.add_at("2780.dat", 0, at(100.0, 0.0, 0.0)).unwrap();
        let new = w.add_at("3749.dat", 7, at(200.0, 0.0, 0.0)).unwrap();
        let mouths = w.mouths_for(new);
        let middle = *mouths.iter().find(|m| m.at == [0.0, -10.0, 0.0]).unwrap();
        assert!(w.occupants(new, &middle).is_empty());
        let m = w.thread_pose(old, &at(100.0, 0.0, 0.0), &middle, None, 0, 0, 90.0).unwrap();
        w.set_place(old, m);
        assert_eq!(w.occupants(new, &middle), [old]);
        // from the other mouth of the same hole too, and not the holes beside it
        let below = *mouths.iter().find(|m| m.at == [0.0, 10.0, 0.0]).unwrap();
        assert_eq!(w.occupants(new, &below), [old]);
        let beside = *mouths.iter().find(|m| m.at == [0.0, -10.0, 20.0]).unwrap();
        assert!(w.occupants(new, &beside).is_empty());
        w.ed.checkpoint();
        w.replace_occupants(new, &[old]);
        assert!(w.ed.doc.get(old).is_none() && w.ed.doc.get(new).is_some());
        w.undo();
        assert!(w.ed.doc.get(old).is_some());
    }

    #[test]
    fn pins_selected_together_or_grouped_go_in_together() {
        let Some(mut w) = ws() else { return skip_without_library() };
        w.add_at("32523.dat", 4, at(0.0, 0.0, 0.0)).unwrap();
        // two pins a hole apart, lying as the holes want them once turned
        let a = w.add_at("2780.dat", 0, at(200.0, 0.0, 0.0)).unwrap();
        let b = w.add_at("2780.dat", 0, at(200.0, 0.0, 20.0)).unwrap();
        let held: Vec<(u64, Mat)> = [a, b].iter().map(|&id| (id, w.ed.doc.get(id).unwrap().matrix)).collect();
        let mouths = w.mouths_for_all(&held);
        let top = *mouths.iter().find(|m| m.at == [0.0, -10.0, 0.0]).unwrap();
        // held by the first one: it goes into that hole, the other into a neighbour
        let poses = w.thread_poses(&held, &top, Some([215.0, 0.0, 0.0]), 0, 0, 90.0).unwrap();
        let apart = norm(sub([poses[0][3], poses[0][7], poses[0][11]], [poses[1][3], poses[1][7], poses[1][11]]));
        assert!((apart - 20.0).abs() < 1e-6, "{apart}");
        assert!((poses[0][3]).abs() < 1e-6 && (poses[0][11]).abs() < 1e-6, "{:?}", poses[0]);
        assert!((poses[1][7] - poses[0][7]).abs() < 1e-6, "{poses:?}");
        // the same as one sub-model line
        w.select_only(Some(a));
        w.toggle_selected(b);
        w.group_selected("groupe").unwrap();
        let group = w.selection()[0];
        let start = w.ed.doc.get(group).unwrap().matrix;
        assert!(w.mouths_for(group).iter().any(|m| m.at == [0.0, -10.0, 0.0]));
        let pose = w.thread_pose(group, &start, &top, Some([215.0, 0.0, 0.0]), 0, 0, 90.0).unwrap();
        w.set_place(group, pose);
        let ends: Vec<_> = shafts(&mut w, group).into_iter().filter(|c| c.kind == ConnectorKind::Pin).collect();
        assert!(ends.iter().any(|c| (c.from[0]).abs() < 0.5 && (c.from[2]).abs() < 0.5), "{ends:?}");
    }

    #[test]
    fn an_end_inside_another_held_part_does_not_go_in_first() {
        let shaft = |a: f64, b: f64| Connector { kind: ConnectorKind::Pin, from: [a, 0.0, 0.0], to: [b, 0.0, 0.0], side: [0.0; 3] };
        let hole = Connector { kind: ConnectorKind::RoundHole, from: [10.0, 0.0, 0.0], to: [30.0, 0.0, 0.0], side: [0.0; 3] };
        let mouth = Mouth { part: 0, kind: ConnectorKind::RoundHole, at: [0.0; 3], inward: [1.0, 0.0, 0.0], length: 20.0, side: [0.0; 3] };
        // a pin pushed into a beam held with it: only its other end is free
        let held = vec![vec![shaft(-10.0, 30.0)], vec![hole]];
        let list = free_ways(&held, &mouth, None);
        assert_eq!(list.iter().map(|w| w.tip[0]).collect::<Vec<_>>(), [-10.0]);
        // and that hole is not free for another pin
        assert!(free_holes(&held).is_empty());
    }

    #[test]
    fn a_gear_goes_onto_an_axle_where_it_is_pointed_and_lines_up_with_it() {
        let Some(mut w) = ws() else { return skip_without_library() };
        // an axle 80 long along X, a gear and a beam to put on it
        let axle = w.add_at("3705.dat", 0, at(0.0, 0.0, 0.0)).unwrap();
        let gear = w.add_at("3647.dat", 7, at(200.0, 0.0, 0.0)).unwrap();
        let start = w.ed.doc.get(gear).unwrap().matrix;
        let held = [(gear, start)];
        let mouths = w.mouths_for(gear);
        let [on] = mouths[..] else { panic!("{mouths:?}") };
        assert_eq!((on.part, on.kind, on.length), (axle, ConnectorKind::Axle, 80.0));
        // the places are half a stud apart, the gear wholly on the axle
        for (wanted, from_end) in [(0.0, 10.0), (33.0, 30.0), (500.0, 70.0)] {
            let pose = w.axle_poses(&held, &on, [200.0, 0.0, 0.0], wanted, 0, 0, 90.0).unwrap();
            let x = on.at[0] + on.inward[0] * from_end;
            assert!((pose[0][3] - x).abs() < 1e-6 && pose[0][7].abs() < 1e-6, "{wanted}: {:?}", pose[0]);
        }
        let pose = w.axle_poses(&held, &on, [200.0, 0.0, 0.0], 10.0, 0, 0, 90.0).unwrap();
        w.set_place(gear, pose[0]);
        let hole = shafts(&mut w, gear)[0];
        assert!(dot(hole.direction(), on.inward).abs() > 0.999);
        let arm = dot(hole.side, on.side).abs();
        assert!(arm > 0.999 || arm < 0.001, "{arm}");
        // a second one at the same place goes beside the first
        let other = w.add_at("3647.dat", 7, at(300.0, 0.0, 0.0)).unwrap();
        let start = w.ed.doc.get(other).unwrap().matrix;
        let pose = w.axle_poses(&[(other, start)], &on, [300.0, 0.0, 0.0], 10.0, 0, 0, 90.0).unwrap();
        assert!((pose[0][3] - (on.at[0] + on.inward[0] * 30.0)).abs() < 1e-6, "{:?}", pose[0]);
    }

    #[test]
    fn a_long_pin_with_a_stop_bush_goes_tip_first_to_the_bush_through_two_half_beams() {
        let Some(mut w) = ws() else { return skip_without_library() };
        // holes from y = -10 to 0 and from 0 to 10
        w.add_at("32449.dat", 4, at(0.0, -5.0, 0.0)).unwrap();
        w.add_at("32449.dat", 1, at(0.0, 5.0, 0.0)).unwrap();
        let pin = w.add_at("32054.dat", 0, at(200.0, -100.0, 0.0)).unwrap();
        let start = w.ed.doc.get(pin).unwrap().matrix;
        let top = *w.mouths_for(pin).iter().find(|m| m.at == [0.0, -10.0, -10.0]).unwrap();
        // held by the bush, and whatever T asks: never the bush first
        for (grab, choice) in [(Some([172.0, -100.0, 0.0]), 0), (None, 1)] {
            let m = w.thread_pose(pin, &start, &top, grab, choice, 0, 90.0).unwrap();
            w.set_place(pin, m);
            let line = w.ed.doc.get(pin).unwrap().clone();
            let side = w.placed_sides(&line.part, &line.matrix, 0)[0];
            assert!(side.to[1] > side.from[1], "{side:?}");
            // two notches further in, the bush is against the first half beam
            for _ in 0..2 {
                let inward = w.threaded(pin).unwrap().mouth.inward[1];
                assert!(w.slide_threaded(pin, 10.0 * inward.signum()));
            }
            let line = w.ed.doc.get(pin).unwrap().clone();
            assert_eq!(w.placed_sides(&line.part, &line.matrix, 0)[0].from[1].round(), -10.0);
            let inward = w.threaded(pin).unwrap().mouth.inward[1];
            assert!(!w.slide_threaded(pin, 10.0 * inward.signum()), "the bush stops there");
            w.set_place(pin, start);
        }
    }

    #[test]
    fn an_axle_set_by_hand_a_little_off_its_holes_still_sits_in_them() {
        let Some(mut w) = ws() else { return skip_without_library() };
        // placed by hand: the axle is 0.6 off the axis of the hole of the first part
        let text = "0 FILE main.ldr\n1 15 60 -18.7789 17.3179 0 0 1 -0.8829 0.4695 0 -0.4695 -0.8829 0 6536.dat\n1 0 60 -45 4 0 0 1 -0.8829 0.4695 0 -0.4695 -0.8829 0 3705.dat\n";
        w.ed.doc = tessera_core::edit::Document::from_text(text);
        let axle = w.ed.doc.parts().find(|p| p.part == "3705.dat").unwrap().id;
        assert_eq!(w.threaded(axle).map(|t| t.mouth.kind), Some(ConnectorKind::CrossHole));
    }

    #[test]
    fn a_beam_on_a_pin_turns_about_it_and_a_shaft_goes_deeper_when_asked() {
        let Some(mut w) = ws() else { return skip_without_library() };
        // a beam (holes upright) with an upright pin through its middle hole
        let beam = w.add_at("32523.dat", 4, at(0.0, 0.0, 0.0)).unwrap();
        let pin = w.add_at("2780.dat", 0, at(200.0, -50.0, 0.0)).unwrap();
        let top = *w.mouths_for(pin).iter().find(|m| m.at == [0.0, -10.0, 0.0]).unwrap();
        let start = w.ed.doc.get(pin).unwrap().matrix;
        let m = w.thread_pose(pin, &start, &top, None, 0, 0, 90.0).unwrap();
        w.set_place(pin, m);
        let (at_, axis, cross) = w.pivot_pin(beam).expect("the beam sits on the pin");
        assert_eq!((at_.map(|v| v.round() as i64), cross), ([0, 0, 0], false));
        assert!(axis[1].abs() > 0.999);
        // turned a quarter about the pin: the middle hole stays where it is, the ends swing
        assert!(w.roll_on_pin(beam, 1, 90.0));
        let holes: Vec<_> = shafts(&mut w, beam).iter().map(span).collect();
        assert!(holes.contains(&([0, -10, 0], [0, 10, 0])), "{holes:?}");
        assert!(holes.contains(&([-20, -10, 0], [-20, 10, 0])) || holes.contains(&([20, -10, 0], [20, 10, 0])), "the end hole swung to X: {holes:?}");
        // a loose pin is on nothing
        let loose = w.add_at("2780.dat", 0, at(300.0, 0.0, 0.0)).unwrap();
        assert!(w.pivot_pin(loose).is_none());
        // deeper: the pin's tip further into the hole, between touching and wholly in
        let start = at(200.0, -50.0, 0.0);
        let tip_y = |w: &mut Workspace, deeper: f64| {
            let poses = w.thread_poses_deep(&[(pin, start)], &top, None, 0, 0, 90.0, deeper).unwrap();
            w.ed.doc.set_matrix(pin, poses[0]);
            shafts(w, pin)[0].from[1].max(shafts(w, pin)[0].to[1])
        };
        let (base, more, less) = (tip_y(&mut w, 0.0), tip_y(&mut w, 10.0), tip_y(&mut w, -10.0));
        assert!((more - base - 10.0).abs() < 1e-6 && (base - less - 10.0).abs() < 1e-6, "{less} {base} {more}");
    }

    #[test]
    fn what_is_pinned_to_a_part_turns_with_it_about_its_pin() {
        let Some(mut w) = ws() else { return skip_without_library() };
        // three beams, each pinned to the next (the recette's chain): A - pin - B - pin - C
        let upright = |x: f64, y: f64, z: f64| [0.0, -1.0, 0.0, x, 1.0, 0.0, 0.0, y, 0.0, 0.0, 1.0, z];
        let a = w.add_at("32523.dat", 0, at(0.0, 0.0, 0.0)).unwrap();
        let b = w.add_at("32523.dat", 71, at(0.0, -20.0, 40.0)).unwrap();
        let c = w.add_at("32523.dat", 71, at(0.0, -40.0, 80.0)).unwrap();
        let p1 = w.add_at("2780.dat", 0, upright(0.0, -10.0, 20.0)).unwrap();
        let p2 = w.add_at("2780.dat", 0, upright(0.0, -30.0, 60.0)).unwrap();
        let place = |w: &mut Workspace, id: u64| w.ed.doc.get(id).unwrap().matrix;
        let before: Vec<_> = [a, b, c, p1, p2].map(|i| place(&mut w, i)).into();
        assert!(w.roll_on_pin(b, 1, 90.0));
        let after: Vec<_> = [a, b, c, p1, p2].map(|i| place(&mut w, i)).into();
        assert_eq!(before[0], after[0], "A holds the pin: it stays");
        assert_eq!(before[3], after[3], "the pin it turns on stays");
        assert_ne!(before[1], after[1], "B turned");
        assert_ne!(before[2], after[2], "C, pinned to B, went along");
        assert_ne!(before[4], after[4], "and so did the pin between them");
        // C turned alone, about its own pin: B and A stay
        let before = after;
        assert!(w.roll_on_pin(c, 1, 90.0));
        let after: Vec<_> = [a, b, c, p1, p2].map(|i| place(&mut w, i)).into();
        assert_eq!((before[0], before[1], before[4]), (after[0], after[1], after[4]), "C is the end of the chain");
        assert_ne!(before[2], after[2]);
    }

    #[test]
    fn a_link_with_two_sockets_meets_two_balls_at_its_distance() {
        use super::BallPair;
        let Some(mut w) = ws() else { return skip_without_library() };
        // two ball studs (the ball of 6628 is 10 behind its origin) 100 apart, in different directions
        let _one = w.add_at("6628.dat", 1, at(10.0, 0.0, 0.0)).unwrap();
        let _two = w.add_at("6628.dat", 1, at(10.0 + 60.0, 0.0, 80.0)).unwrap();
        let link = w.add_at("2739a.dat", 7, at(300.0, -50.0, 40.0)).unwrap();
        let mouths = w.mouths_for(link);
        let first = *mouths.iter().find(|m| m.kind == ConnectorKind::Ball && m.at.iter().all(|v| v.abs() < 0.5)).expect("the first ball is offered");
        let held = vec![(link, w.ed.doc.get(link).unwrap().matrix)];
        let poses = w.ball_poses(&held, &first, 0, 90.0).unwrap();
        assert_eq!(w.ball_pair, BallPair::Both);
        w.ed.doc.set_matrix(link, poses[0]);
        let sockets: Vec<[f64; 3]> = shafts(&mut w, link).iter().filter(|c| c.kind == ConnectorKind::BallSocket).map(|c| c.from.map(|v| (v * 10.0).round() / 10.0)).collect();
        assert!(sockets.contains(&[0.0, 0.0, 0.0]) && sockets.contains(&[60.0, 0.0, 80.0]), "{sockets:?}");
        // balls 150 apart: one of them only
        let far = w.add_at("2739a.dat", 7, at(300.0, -50.0, 40.0)).unwrap();
        w.ed.doc.remove(_two);
        let _three = w.add_at("6628.dat", 1, at(10.0 + 150.0, 0.0, 0.0)).unwrap();
        let first = *w.mouths_for(far).iter().find(|m| m.kind == ConnectorKind::Ball && m.at.iter().all(|v| v.abs() < 0.5)).unwrap();
        let held = vec![(far, w.ed.doc.get(far).unwrap().matrix)];
        w.ball_poses(&held, &first, 0, 90.0).unwrap();
        assert_eq!(w.ball_pair, BallPair::TooFar);
    }

    #[test]
    fn a_ball_joint_that_is_seated_turns_about_its_centre_with_r() {
        let Some(mut w) = ws() else { return skip_without_library() };
        let arm = w.add_at("2739a.dat", 7, at(0.0, 0.0, 0.0)).unwrap();
        let stud = w.add_at("6628.dat", 1, at(300.0, 40.0, 0.0)).unwrap();
        let m = *w.mouths_for(stud).iter().find(|m| m.part == arm && m.kind == ConnectorKind::BallSocket && m.at[2].abs() < 0.5).unwrap();
        let held = vec![(stud, w.ed.doc.get(stud).unwrap().matrix)];
        let pose = w.ball_poses(&held, &m, 0, 90.0).unwrap();
        w.ed.doc.set_matrix(stud, pose[0]);
        assert!(w.pivot_pin(stud).is_some(), "seated in the socket, it is a pivot");
        let centre = |w: &mut Workspace| shafts(w, stud).iter().find(|c| c.kind == ConnectorKind::Ball).unwrap().from.map(|v| (v * 100.0).round() / 100.0);
        let before = (centre(&mut w), w.ed.doc.get(stud).unwrap().matrix);
        assert!(w.roll_on_pin(stud, 1, 90.0));
        let after = (centre(&mut w), w.ed.doc.get(stud).unwrap().matrix);
        assert_eq!(before.0, after.0, "the ball stays where it is");
        assert_ne!(before.1, after.1, "and the part turned");
        // a ball that is in no socket turns about nothing
        let loose = w.add_at("6628.dat", 1, at(600.0, 0.0, 0.0)).unwrap();
        assert!(w.pivot_pin(loose).is_none());
    }

    #[test]
    fn dragging_a_part_on_a_pin_or_a_ball_swings_it_about_the_pivot() {
        let Some(mut w) = ws() else { return skip_without_library() };
        // a beam on an upright pin through its middle hole (as in the roll test)
        let beam = w.add_at("32523.dat", 4, at(0.0, 0.0, 0.0)).unwrap();
        let pin = w.add_at("2780.dat", 0, at(200.0, -50.0, 0.0)).unwrap();
        let top = *w.mouths_for(pin).iter().find(|m| m.at == [0.0, -10.0, 0.0]).unwrap();
        let start = w.ed.doc.get(pin).unwrap().matrix;
        let m = w.thread_pose(pin, &start, &top, None, 0, 0, 90.0).unwrap();
        w.set_place(pin, m);
        // grab the beam 20 along +Z of the pin; the pointer then comes from straight above to 20 along +X: a quarter turn
        let swing = w.swing_start(beam, [0.0, 0.0, 20.0]).expect("the beam swings");
        assert!(!swing.ball);
        let down = [0.0, 1.0, 0.0];
        let degrees = w.swing_to(&swing, [20.0, -100.0, 0.0], down, false).unwrap();
        assert!((degrees.abs() - 90.0).abs() < 1e-6, "{degrees}");
        let holes: Vec<_> = shafts(&mut w, beam).iter().map(span).collect();
        assert!(holes.contains(&([0, -10, 0], [0, 10, 0])), "the hole on the pin stays: {holes:?}");
        assert!(holes.contains(&([20, -10, 0], [20, 10, 0])) || holes.contains(&([-20, -10, 0], [-20, 10, 0])), "the beam swung to X: {holes:?}");
        w.swing_undo(&swing);
        assert_eq!(w.ed.doc.get(beam).unwrap().matrix, swing.starts[0].1, "put back");

        // a ball stud in a socket: the pointer takes it round the ball, the ball does not move
        let arm = w.add_at("2739a.dat", 7, at(500.0, 0.0, 0.0)).unwrap();
        let stud = w.add_at("6628.dat", 1, at(800.0, 40.0, 0.0)).unwrap();
        let m = *w.mouths_for(stud).iter().find(|m| m.part == arm && m.kind == ConnectorKind::BallSocket && (m.at[2]).abs() < 0.5).unwrap();
        let pose = w.ball_poses(&[(stud, w.ed.doc.get(stud).unwrap().matrix)], &m, 0, 90.0).unwrap();
        w.ed.doc.set_matrix(stud, pose[0]);
        let centre = |w: &mut Workspace| shafts(w, stud).iter().find(|c| c.kind == ConnectorKind::Ball).unwrap().from.map(|v| (v * 100.0).round() / 100.0);
        let before = centre(&mut w);
        let grab = shafts(&mut w, stud).iter().find(|c| c.kind == ConnectorKind::Ball).unwrap().to;
        let grab = [before[0] + (grab[0] - before[0]) * 3.0, before[1] + (grab[1] - before[1]) * 3.0, before[2] + (grab[2] - before[2]) * 3.0];
        let swing = w.swing_start(stud, grab).expect("the stud swings");
        assert!(swing.ball);
        // the pointer sees the sphere from the side: some point a quarter round
        let moved = w.ed.doc.get(stud).unwrap().matrix;
        let ray_at = |p: [f64; 3]| ([p[0] + 300.0, p[1], p[2]], [-1.0, 0.0, 0.0]);
        let v = [grab[0] - before[0], grab[1] - before[1], grab[2] - before[2]];
        let r = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let target = [before[0], before[1], before[2] + r * 0.9];
        let (o, d) = ray_at(target);
        assert!(w.swing_to(&swing, o, d, false).is_some());
        assert_eq!(before, centre(&mut w), "the ball stays in its socket");
        assert_ne!(moved, w.ed.doc.get(stud).unwrap().matrix, "the stud swung");
    }

    #[test]
    fn a_ball_joint_is_caught_upside_down_and_below_the_floor() {
        let Some(mut w) = ws() else { return skip_without_library() };
        // the arm and the stud 300 below the floor (Y is down), the stud head over heels
        let arm = w.add_at("2739a.dat", 7, at(0.0, 300.0, 0.0)).unwrap();
        let upside = [1.0, 0.0, 0.0, 400.0, 0.0, -1.0, 0.0, 340.0, 0.0, 0.0, -1.0, 0.0];
        let stud = w.add_at("6628.dat", 1, upside).unwrap();
        let m = *w.mouths_for(stud).iter().find(|m| m.part == arm && m.kind == ConnectorKind::BallSocket && (m.at[2]).abs() < 0.5).expect("the socket is offered");
        let pose = w.ball_poses(&[(stud, upside)], &m, 0, 90.0).expect("a pose");
        w.ed.doc.set_matrix(stud, pose[0]);
        let ball = shafts(&mut w, stud).into_iter().find(|c| c.kind == ConnectorKind::Ball).unwrap().from;
        assert!((0..3).all(|k| (ball[k] - m.at[k]).abs() < 1e-6), "{ball:?} vs {:?}", m.at);
        assert!(w.pivot_pin(stud).is_some(), "and it is a pivot there");
    }

    #[test]
    fn the_rotation_tool_turns_a_part_about_its_joint_and_does_not_unseat_it() {
        let Some(mut w) = ws() else { return skip_without_library() };
        let arm = w.add_at("2739a.dat", 7, at(0.0, 0.0, 0.0)).unwrap();
        let stud = w.add_at("6628.dat", 1, at(300.0, 40.0, 0.0)).unwrap();
        let m = *w.mouths_for(stud).iter().find(|m| m.part == arm && m.kind == ConnectorKind::BallSocket && m.at[2].abs() < 0.5).unwrap();
        let pose = w.ball_poses(&[(stud, w.ed.doc.get(stud).unwrap().matrix)], &m, 0, 90.0).unwrap();
        w.ed.doc.set_matrix(stud, pose[0]);
        let centre = |w: &mut Workspace| shafts(w, stud).iter().find(|c| c.kind == ConnectorKind::Ball).unwrap().from.map(|v| (v * 100.0).round() / 100.0);
        let (before, start) = (centre(&mut w), w.ed.doc.get(stud).unwrap().matrix);
        for axis in 0..3 {
            assert!(w.turn_group_degrees(&[(stud, start)], axis, 30.0), "axis {axis}");
            assert_eq!(before, centre(&mut w), "the ball stays in its socket (axis {axis})");
            assert_ne!(start, w.ed.doc.get(stud).unwrap().matrix);
            w.ed.doc.set_matrix(stud, start);
        }
    }

    #[test]
    fn a_pin_with_an_axle_hole_in_its_bush_takes_an_axle_by_it() {
        let Some(mut w) = ws() else { return skip_without_library() };
        let pin = w.add_at("32054.dat", 0, at(0.0, 0.0, 0.0)).unwrap();
        let axle = w.add_at("3705.dat", 0, at(300.0, 0.0, 0.0)).unwrap();
        let mouths = w.mouths_for(pin);
        let m = *mouths.iter().find(|m| m.part == axle && m.kind == ConnectorKind::Axle).expect("the axle is offered");
        let start = w.ed.doc.get(pin).unwrap().matrix;
        let pose = w.axle_poses(&[(pin, start)], &m, [0.0; 3], 10.0, 0, 0, 90.0).expect("a pose");
        w.ed.doc.set_matrix(pin, pose[0]);
        let p = w.ed.doc.get(pin).unwrap().clone();
        let hole = w.placed_connectors(&p.part, &p.matrix).into_iter().find(|c| c.kind == ConnectorKind::CrossHole).unwrap();
        let a = w.ed.doc.get(axle).unwrap().clone();
        let shaft = w.placed_connectors(&a.part, &a.matrix).into_iter().find(|c| c.kind == ConnectorKind::Axle).unwrap();
        // the axle's line runs through the hole
        let (d, v) = (shaft.direction(), sub(hole.from, shaft.from));
        assert!(norm(cross(d, v)) < 1e-6, "axle and hole on one line");
    }

    #[test]
    fn a_pivot_can_be_picked_among_the_places_a_part_sits_on() {
        let Some(mut w) = ws() else { return skip_without_library() };
        let beam = w.add_at("32523.dat", 4, at(0.0, 0.0, 0.0)).unwrap();
        let pin0 = w.add_at("2780.dat", 0, at(200.0, -50.0, 0.0)).unwrap();
        let mut holes: Vec<[f64; 2]> = w.mouths_for(pin0).iter().filter(|m| m.part == beam && m.at[1] < -9.0).map(|m| [m.at[0], m.at[2]]).collect();
        w.ed.doc.remove(pin0);
        holes.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        holes.dedup_by(|a, b| (a[0] - b[0]).abs() < 0.5 && (a[1] - b[1]).abs() < 0.5);
        let pins: Vec<u64> = holes.iter().take(2).map(|x| {
            let pin = w.add_at("2780.dat", 0, at(200.0 + x[0], -50.0, 40.0 + x[1])).unwrap();
            let start = w.ed.doc.get(pin).unwrap().matrix;
            let top = *w.mouths_for(pin).iter().find(|m| m.part == beam && (m.at[0] - x[0]).abs() < 0.5 && (m.at[2] - x[1]).abs() < 0.5 && m.at[1] < -9.0).unwrap();
            let m = w.thread_pose(pin, &start, &top, None, 0, 0, 90.0).unwrap();
            w.set_place(pin, m);
            pin
        }).collect();
        assert_eq!(pins.len(), 2);
        let options = w.pivot_options(beam);
        assert_eq!(options.len(), 2, "{options:?}");
        for (at, _) in &options {
            w.choose_pivot(beam, *at);
            let found = w.pivot_pin(beam).unwrap().0;
            assert!(norm(sub(found, *at)) < 1.0, "{found:?} vs {at:?}");
        }
    }
}
