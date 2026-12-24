//! Where the parts are: their solids, what overlaps, and the free spots.

use super::*;

impl Workspace {
    /// Measurements of a part (cached); `None` if it has no geometry or cannot be found.
    pub fn info(&mut self, part: &str) -> Option<PartInfo> {
        let key = normalize_file_name(part);
        if !self.infos.contains_key(&key) {
            let info = self.builder.build(&key).ok().and_then(|g| PartInfo::from_geometry(&g));
            self.infos.insert(key.clone(), info);
        }
        self.infos[&key].clone()
    }

    pub fn aabb(&mut self, part: &str, m: &Mat) -> Option<Aabb> {
        self.info(part).map(|i| Aabb::of(&i, m))
    }

    /// The room `part` takes so placed (see [`Aabb::solids`]); nothing when it cannot be measured.
    pub(super) fn solids(&mut self, part: &str, m: &Mat) -> Vec<Aabb> {
        self.info(part).map_or_else(Vec::new, |i| Aabb::solids(&i, m))
    }

    /// The room every part except `except` takes.
    pub fn others(&mut self, except: Option<u64>) -> Vec<Aabb> {
        let parts: Vec<_> = self.ed.doc.parts().filter(|p| Some(p.id) != except).map(|p| (p.part.clone(), p.matrix)).collect();
        parts.iter().flat_map(|(n, m)| self.solids(n, m)).collect()
    }

    /// Would `part` placed with `m` share a volume with any part other than `except`?
    pub fn collides(&mut self, part: &str, m: &Mat, except: Option<u64>) -> bool {
        let mine = self.solids(part, m);
        self.others(except).iter().any(|o| mine.iter().any(|b| b.collides(o, COLLISION_EPS)))
    }

    /// Would `part` so placed run into any part?
    pub(crate) fn meets_any(&mut self, part: &str, m: &Mat) -> bool {
        self.collides(part, m, None)
    }

    /// The first part of another group (or another copy of it) that line `id` runs into, the model
    /// taken as a whole and in the world. What one group holds against itself is not looked at here.
    pub fn clash_of(&mut self, id: u64) -> Option<Clash> {
        let world = self.ed.doc.world_parts();
        let mine: Vec<_> = world.iter().filter(|w| w.id == id).cloned().collect();
        for m in &mine {
            let boxes = self.solids(&m.part, &m.matrix);
            for o in world.iter().filter(|o| o.id != id && o.path != m.path) {
                let theirs = self.solids(&o.part, &o.matrix);
                let push = boxes.iter().find_map(|b| theirs.iter().find_map(|t| b.push_out(t, COLLISION_EPS)));
                if let Some(v) = push {
                    // from the world back to the file of the part: the group's matrix turned back
                    let p = &m.parent;
                    let way_out = [
                        p[0] * v[0] + p[4] * v[1] + p[8] * v[2],
                        p[1] * v[0] + p[5] * v[1] + p[9] * v[2],
                        p[2] * v[0] + p[6] * v[1] + p[10] * v[2],
                    ];
                    return Some(Clash { id: o.id, file: o.file, part: o.part.clone(), way_out });
                }
            }
        }
        None
    }

    /// Moves line `id` out of what it runs into in other groups, as one undo step. False when it
    /// runs into nothing or does not get out within a few moves.
    pub fn clear_clash(&mut self, id: u64) -> bool {
        let Some(first) = self.clash_of(id) else { return false };
        self.ed.edit(|_| ());
        let mut next = Some(first);
        for _ in 0..8 {
            let Some(c) = next else { return true };
            if let Some(p) = self.ed.doc.get(id).map(|p| p.matrix) {
                // half LDU steps, so that the part keeps a clean position
                let step = |d: f64| (d * 2.0).round() / 2.0;
                self.ed.doc.set_matrix(id, translated(&p, step(c.way_out[0]), step(c.way_out[1]), step(c.way_out[2])));
            }
            next = self.clash_of(id);
        }
        next.is_none()
    }

/// How many unselected parts the selection overlaps (for a warning when blocking is off).
    pub fn selection_overlaps(&mut self) -> usize {
        if self.selection.is_empty() {
            return 0;
        }
        let (revision, active) = (self.ed.doc.revision(), self.ed.doc.active());
        if let Some((r, a, ids, count)) = &self.overlaps {
            if (*r, *a) == (revision, active) && *ids == self.selection {
                return *count;
            }
        }
        let count = self.count_overlaps();
        self.overlaps = Some((revision, active, self.selection.clone(), count));
        count
    }

    fn count_overlaps(&mut self) -> usize {
        let selected = self.lines(&self.selection.clone());
        let boxes: Vec<Aabb> = selected.iter().flat_map(|p| self.solids(&p.part, &p.matrix)).collect();
        let ids = self.selection.clone();
        self.solids_but(&ids).iter().filter(|part| part.iter().any(|o| boxes.iter().any(|b| b.collides(o, COLLISION_EPS)))).count()
    }

    pub(super) fn lines(&self, ids: &[u64]) -> Vec<Placed> {
        ids.iter().filter_map(|id| self.ed.doc.get(*id).cloned()).collect()
    }

    /// The room of every part that is not one of `ids`, part by part.
    pub(super) fn solids_but(&mut self, ids: &[u64]) -> Vec<Vec<Aabb>> {
        let parts: Vec<_> = self.ed.doc.parts().filter(|p| !ids.contains(&p.id)).map(|p| (p.part.clone(), p.matrix)).collect();
        parts.iter().map(|(n, m)| self.solids(n, m)).collect()
    }

    /// The vertical move that lets a group fall, as one block, onto what is under it.
    pub(super) fn settle(&mut self, group: &[(Placed, Mat)]) -> f64 {
        if !self.gravity {
            return 0.0;
        }
        let ids: Vec<u64> = group.iter().map(|g| g.0.id).collect();
        let others = self.solids_but(&ids).concat();
        let mine: Vec<Aabb> = group.iter().flat_map(|(p, m)| self.solids(&p.part, m)).collect();
        let dy = mine.iter().map(|b| rest_dy(b, &others)).fold(f64::INFINITY, f64::min);
        if dy.is_finite() {
            dy
        } else {
            0.0
        }
    }

    /// The move across the floor that puts the group on the studs under it: from the middle of one
    /// of the cells its parts cover to the nearest stud of another part, if one is within half a
    /// stud. (The cells, not the part's own studs, say where it takes studs underneath: a jumper
    /// plate has one stud above and four places below.)
    pub(super) fn stud_magnet(&mut self, group: &[(Placed, Mat)]) -> Option<(f64, f64)> {
        const REACH: f64 = STUD_PITCH * 0.5;
        let mut sockets: Vec<[f64; 2]> = Vec::new();
        for (p, m) in group {
            let Some(info) = self.info(&p.part) else { continue };
            let b = Aabb::of(&info, m);
            let faces = grid_faces(&info, m);
            // the middles of the cells between the faces of the body
            let cells = |axis: usize, face: f64| {
                let first = face + ((b.min[axis] - face) / STUD_PITCH).round() * STUD_PITCH + STUD_PITCH * 0.5;
                (0..).map(move |i| first + STUD_PITCH * i as f64).take_while(move |&c| c < b.max[axis] - 6.0)
            };
            for x in cells(0, faces[0]) {
                sockets.extend(cells(2, faces[1]).map(|z| [x, z]));
            }
        }
        let ids: Vec<u64> = group.iter().map(|g| g.0.id).collect();
        let others: Vec<(String, Mat)> = self.ed.doc.parts().filter(|p| !ids.contains(&p.id)).map(|p| (p.part.clone(), p.matrix)).collect();
        let (lo, hi) = self.bounds_of(group)?;
        let mut best: Option<(f64, f64, f64)> = None;
        for (name, m) in others {
            let Some(info) = self.info(&name) else { continue };
            for (s, axis) in info.studs.iter().zip(&info.stud_axes) {
                let (tip, base) = (apply(&m, axis[0] as f64, axis[1] as f64, axis[2] as f64), apply(&m, 0.0, 0.0, 0.0));
                if tip[1] - base[1] > -0.99 {
                    continue;
                }
                let s = apply(&m, s[0] as f64, s[1] as f64, s[2] as f64);
                // under the group, and not above where it could climb
                if s[0] < lo[0] - REACH || s[0] > hi[0] + REACH || s[2] < lo[2] - REACH || s[2] > hi[2] + REACH || s[1] < hi[1] - MAX_CLIMB {
                    continue;
                }
                for q in &sockets {
                    let (dx, dz) = (s[0] - q[0], s[2] - q[1]);
                    let far = dx.hypot(dz);
                    if dx.abs() <= REACH && dz.abs() <= REACH && best.is_none_or(|b| far < b.0 - 1e-6) {
                        best = Some((far, dx, dz));
                    }
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    /// Would any of the group, so placed, run into a part outside it that it does not already
    /// overlap? (In a real model many boxes overlap to begin with: pins in beams, nested shapes.)
    pub(super) fn group_collides(&mut self, group: &[(Placed, Mat)]) -> bool {
        let ids: Vec<u64> = group.iter().map(|g| g.0.id).collect();
        let others = self.solids_but(&ids);
        group.iter().any(|(p, m)| {
            let new = self.solids(&p.part, m);
            let now = self.ed.doc.get(p.id).map(|c| c.matrix).map_or_else(Vec::new, |c| self.solids(&p.part, &c));
            let meets = |mine: &[Aabb], part: &[Aabb]| mine.iter().any(|b| part.iter().any(|o| b.collides(o, COLLISION_EPS)));
            others.iter().any(|part| meets(&new, part) && !meets(&now, part))
        })
    }

    /// Whether the same part sits at both places: same name, same origin, same box.
    pub(super) fn same_place(&mut self, part: &str, a: &Mat, b: &Mat) -> bool {
        let near = |x: f64, y: f64| (x - y).abs() < 0.5;
        if ![3, 7, 11].iter().all(|&i| near(a[i], b[i])) {
            return false;
        }
        match (self.aabb(part, a), self.aabb(part, b)) {
            (Some(a), Some(b)) => (0..3).all(|i| near(a.min[i], b.min[i]) && near(a.max[i], b.max[i])),
            _ => (0..12).all(|i| near(a[i], b[i])),
        }
    }

    /// Would one of the group, so placed, land exactly on a line of the same part outside the group,
    /// where it is not already? Two parts cannot be at one place, whatever their colours.
    pub fn would_double(&mut self, group: &[(Placed, Mat)]) -> bool {
        let ids: Vec<u64> = group.iter().map(|g| g.0.id).collect();
        let others: Vec<(String, Mat)> = self.ed.doc.parts_of(self.ed.doc.active()).filter(|p| !ids.contains(&p.id)).map(|p| (normalize_file_name(&p.part), p.matrix)).collect();
        for (p, m) in group {
            let name = normalize_file_name(&p.part);
            let now = self.ed.doc.get(p.id).map(|c| c.matrix);
            for (other, at) in &others {
                if *other == name && self.same_place(&name, m, at) && !now.is_some_and(|now| self.same_place(&name, &now, at)) {
                    return true;
                }
            }
        }
        false
    }

    pub(super) fn refuses_double(&mut self, group: &[(Placed, Mat)]) -> bool {
        let double = self.would_double(group);
        self.refused_double |= double;
        double
    }

    /// The selected lines and where they are now: what a drag starts from.
    pub fn selection_starts(&self) -> Vec<(u64, Mat)> {
        self.lines(&self.selection).iter().map(|p| (p.id, p.matrix)).collect()
    }

    /// The box around the lines at these places, in the file's own frame.
    pub(super) fn bounds_of(&mut self, group: &[(Placed, Mat)]) -> Option<([f64; 3], [f64; 3])> {
        let boxes: Vec<Aabb> = group.iter().filter_map(|(p, m)| self.aabb(&p.part, m)).collect();
        let mut it = boxes.iter();
        let first = it.next()?;
        Some(it.fold((first.min, first.max), |(lo, hi), b| ([0, 1, 2].map(|i| lo[i].min(b.min[i])), [0, 1, 2].map(|i| hi[i].max(b.max[i])))))
    }

        /// The free spot nearest to `(x, z)` for a new part: `(x, z)` itself if it is free, else the
    /// closest free lattice cell within a few cells.
    pub(super) fn free_spot(&mut self, part: &str, x: f64, z: f64, others_except: Option<u64>, base: &Mat) -> Option<Mat> {
        const RADIUS: i32 = 6;
        let mut cells: Vec<(i32, i32)> = (-RADIUS..=RADIUS).flat_map(|i| (-RADIUS..=RADIUS).map(move |j| (i, j))).collect();
        cells.sort_by_key(|&(i, j)| i * i + j * j);
        for (i, j) in cells {
            let m = self.placed_at(part, x + i as f64 * STUD_PITCH, z + j as f64 * STUD_PITCH, others_except, base)?;
            let new = Placed { id: others_except.unwrap_or(u64::MAX), part: part.to_string(), color: 0, matrix: m };
            if !self.would_double(&[(new, m)]) && (!self.avoid_overlaps || !self.collides(part, &m, others_except)) {
                return Some(m);
            }
        }
        None
    }

    /// Where the model sits on the 20 LDU grid: the faces of its widest part (see [`grid_faces`]), a
    /// baseplate when there is one, so that a part put off the grid does not drag the next ones with
    /// it. `None` in an empty model. New and rotated parts keep this phase so they still fit.
    pub fn grid_phase(&mut self) -> Option<[f64; 2]> {
        let parts: Vec<_> = self.ed.doc.parts().map(|p| (p.part.clone(), p.matrix)).collect();
        let mut widest: Option<(f64, [f64; 2])> = None;
        for (n, m) in parts {
            let Some(i) = self.info(&n) else { continue };
            let b = Aabb::of(&i, &m);
            let area = (b.max[0] - b.min[0]) * (b.max[2] - b.min[2]);
            // the first of equals stays
            if widest.is_none_or(|(a, _)| area > a + 1.0) {
                widest = Some((area, grid_faces(&i, &m)));
            }
        }
        widest.map(|(_, faces)| faces)
    }
}
