//! Adding and dragging parts, with the magnets to studs, sides and ground.

use super::*;

impl Workspace {
    /// Where the file being edited sits in the main model: the copy entered, else its first one (the
    /// identity for the main file).
    pub(super) fn place(&self) -> Mat {
        if let Some(level) = self.trail.last() {
            return level.place;
        }
        self.ed.doc.instances_of(self.ed.doc.active()).first().copied().unwrap_or(IDENTITY)
    }

    /// Where the file being edited is worked on: at its place but never turned. Parts are edited in
    /// the file's own frame; this takes them to where they are drawn, picked and given a gizmo.
    /// Editing a sub-model placed several times changes every copy, but only one is worked on.
    pub fn frame(&self) -> Mat {
        if let Some(level) = self.trail.last() {
            return level.frame;
        }
        let place = self.place();
        translated(&IDENTITY, place[3], place[7], place[11])
    }

    /// A point of the file being edited, where it is drawn (LDraw's axes): the position a line of the file gives, put
    /// through the frame.
    pub fn to_world(&self, at: [f64; 3]) -> [f64; 3] {
        let f = self.frame();
        [f[0] * at[0] + f[1] * at[1] + f[2] * at[2] + f[3], f[4] * at[0] + f[5] * at[1] + f[6] * at[2] + f[7], f[8] * at[0] + f[9] * at[1] + f[10] * at[2] + f[11]]
    }

    /// A horizontal vector of the world as drawn, in the frame of the file being edited (the
    /// transpose of the frame's turn; the identity for the main file).
    pub(super) fn local_xz(&self, dx: f64, dz: f64) -> (f64, f64) {
        let f = self.frame();
        (f[0] * dx + f[8] * dz, f[2] * dx + f[10] * dz)
    }

    /// Forgets what could not be found (the browser has fetched files since): part sizes that came
    /// out empty, and the resolver's cached misses.
    pub fn forget_misses(&mut self) {
        self.infos.retain(|_, v| v.is_some());
        self.connectors.retain(|_, v| !v.is_empty());
        self.sides.retain(|_, v| !v.is_empty());
        self.builder.resolver_mut().clear_cache();
        self.anchors.clear();
    }

    /// Forgets what was measured of the model's own sections, which may have changed.
    pub(super) fn forget_locals(&mut self) {
        self.overlaps = None;
        for name in self.ed.doc.file_names() {
            let key = normalize_file_name(&name);
            self.infos.remove(&key);
            self.connectors.remove(&key);
            self.sides.remove(&key);
            self.anchors.remove(&key);
            self.builder.forget(&key);
        }
        // registers the sections as they are now
        let _ = self.owned_model();
    }

    /// Writes the new places (no history) unless blocking refuses them.
    pub(super) fn place_group(&mut self, group: &[(Placed, Mat)]) -> bool {
        if group.is_empty() || self.refuses_double(group) || (self.avoid_overlaps && self.group_collides(group)) {
            return false;
        }
        for (p, m) in group {
            self.ed.doc.set_matrix(p.id, *m);
        }
        true
    }

    /// The lines of `starts` as they are, each with the place it had when the drag began.
    pub(super) fn group(&self, starts: &[(u64, Mat)]) -> Vec<(Placed, Mat)> {
        starts.iter().filter_map(|(id, m)| self.ed.doc.get(*id).map(|p| (p.clone(), *m))).collect()
    }

    /// Matrix for a part whose faces sit on the grid of the model nearest to `(x, z)`, falling onto
    /// whatever is below it. `None` when the part cannot be measured.
    pub(super) fn placed_at(&mut self, part: &str, x: f64, z: f64, others_except: Option<u64>, base: &Mat) -> Option<Mat> {
        let info = self.info(part)?;
        let phase = self.grid_phase();
        let mut m = translated(base, x - base[3], 0.0, z - base[11]);
        let (dx, dz) = match phase {
            // Follow the model's grid.
            Some([px, pz]) => {
                let [fx, fz] = grid_faces(&info, &m);
                (px + snap_delta(fx - px, STUD_PITCH) - fx, pz + snap_delta(fz - pz, STUD_PITCH) - fz)
            }
            // Nothing to line up with yet: put the origin on the grid, where LDraw bricks sit.
            None => (snap_delta(m[3], STUD_PITCH) - m[3], snap_delta(m[11], STUD_PITCH) - m[11]),
        };
        m = translated(&m, dx, 0.0, dz);
        if self.snap_connections {
            let new = Placed { id: others_except.unwrap_or(u64::MAX), part: part.to_string(), color: 0, matrix: m };
            if let Some((dx, dz)) = self.stud_magnet(&[(new, m)]) {
                m = translated(&m, dx, 0.0, dz);
            }
        }
        let others = self.others(others_except);
        let dy = Aabb::solids(&info, &m).iter().map(|b| rest_dy(b, &others)).fold(f64::INFINITY, f64::min);
        Some(translated(&m, 0.0, if dy.is_finite() { dy } else { 0.0 }, 0.0))
    }

    /// Adds a part near `(x, z)` (undoable) and selects it.
    pub fn add(&mut self, part: &str, color: i32, x: f64, z: f64) -> Option<u64> {
        // `(x, z)` is a spot of the world as drawn; the file being edited has its own frame.
        let f = self.frame();
        let (x, z) = self.local_xz(x - f[3], z - f[11]);
        // Start high so it falls onto the tallest thing under it.
        let m = self.free_spot(part, x, z, None, &identity_at(x, -2000.0, z))?;
        let id = self.ed.edit(|d| d.add(part, color, m));
        self.put_in_build_step(&[id]);
        self.select_only(Some(id));
        Some(id)
    }

/// Moves a part from where it was at the start of a drag by `(dx, dz)` (snapped to the stud
    /// lattice, then dropped onto its support). Does not record history: call
    /// [`Editor::checkpoint`] before the drag.
    ///
    /// `(dx, dz)` is in the world as drawn (it is turned into the frame of the file being edited).
    ///
    /// Returns whether the part was moved: it stays where it was when the target is inside another
    /// part (with `avoid_overlaps`), so a drag stops at an obstacle instead of going through it.
    pub fn move_to(&mut self, id: u64, start: &Mat, dx: f64, dz: f64) -> bool {
        self.move_group(&[(id, *start)], dx, dz)
    }

    /// [`Workspace::move_to`] for several parts moving, falling and stopping as one block.
    pub fn move_group(&mut self, starts: &[(u64, Mat)], dx: f64, dz: f64) -> bool {
        self.drag_group(starts, dx, dz, false)
    }

    /// [`Workspace::move_group`] under the pointer: with `magnet`, the studs under the parts take
    /// them over the grid.
    pub fn drag_group(&mut self, starts: &[(u64, Mat)], dx: f64, dz: f64, magnet: bool) -> bool {
        // `(dx, dz)` is a move of the world as drawn; the parts live in their file's frame.
        let (dx, dz) = self.local_xz(dx, dz);
        let (dx, dz) = (snap_delta(dx, self.grid), snap_delta(dz, self.grid));
        let mut group = self.group(starts);
        // The starting height is the reference: the block may climb or fall from there.
        for (_, m) in &mut group {
            *m = translated(m, dx, 0.0, dz);
        }
        if let Some((x, z)) = self.ground_snap(&group) {
            for (_, m) in &mut group {
                *m = translated(m, x, 0.0, z);
            }
        }
        // a part held on its side goes onto studs that point the same way, and stays there; seen
        // from below, studs go up into the underside of what is above
        if magnet {
            let below = if self.from_below { self.under_magnet(&group) } else { None };
            let found = below.or_else(|| self.side_magnet(&group));
            // no stud to take it: a hole beside another hole lines up with it
            let found = found.or_else(|| if self.stud_magnet(&group).is_none() { self.hole_magnet(&group) } else { None });
            if let Some(d) = found {
                let on: Vec<(Placed, Mat)> = group.iter().map(|(p, m)| (p.clone(), translated(m, d[0], d[1], d[2]))).collect();
                if !self.refuses_double(&on) && (!self.avoid_overlaps || !self.runs_deep(&on)) {
                    for (p, m) in &on {
                        self.ed.doc.set_matrix(p.id, *m);
                    }
                    return true;
                }
            }
        }
        self.guide_lines.clear();
        let mut caught = false;
        if magnet {
            if let Some((x, z)) = self.stud_magnet(&group) {
                caught = true;
                for (_, m) in &mut group {
                    *m = translated(m, x, 0.0, z);
                }
            }
        }
        // no stud to take it: its edges and corners line up with the other parts
        if self.guides && !self.free_drag && !caught {
            self.align_to_neighbours(&mut group);
        }
        let dy = self.settle(&group);
        for (_, m) in &mut group {
            *m = translated(m, 0.0, dy, 0.0);
        }
        self.place_group(&group)
    }

    /// For a block (several lines, or a sub-model): the nudge that puts the part it stands on, its
    /// lowest one (the widest of those), on the grid of the rest of the model. A lone part keeps the
    /// offset it has, and so does everything when the grid is off.
    pub(super) fn ground_snap(&mut self, group: &[(Placed, Mat)]) -> Option<(f64, f64)> {
        let mut leaves = Vec::new();
        for (p, m) in group {
            self.parts_in(&p.part, m, 0, &mut leaves);
        }
        if self.grid <= 1.0 || leaves.len() < 2 {
            return None;
        }
        // (underside, area, faces); Y is down
        let mut foot: Option<(f64, f64, [f64; 2])> = None;
        for (n, m) in leaves {
            let Some(i) = self.info(&n) else { continue };
            let b = Aabb::of(&i, &m);
            let area = (b.max[0] - b.min[0]) * (b.max[2] - b.min[2]);
            if foot.is_none_or(|(y, a, _)| b.max[1] > y + 0.5 || (b.max[1] > y - 0.5 && area > a + 1.0)) {
                foot = Some((b.max[1], area, grid_faces(&i, &m)));
            }
        }
        let [fx, fz] = foot?.2;
        let ids: Vec<u64> = group.iter().map(|g| g.0.id).collect();
        let others: Vec<(String, Mat)> = self.ed.doc.parts_of(self.ed.doc.active()).filter(|p| !ids.contains(&p.id)).map(|p| (p.part.clone(), p.matrix)).collect();
        let mut widest: Option<(f64, [f64; 2])> = None;
        for (n, m) in others {
            let Some(i) = self.info(&n) else { continue };
            let b = Aabb::of(&i, &m);
            let area = (b.max[0] - b.min[0]) * (b.max[2] - b.min[2]);
            if widest.is_none_or(|(a, _)| area > a + 1.0) {
                widest = Some((area, grid_faces(&i, &m)));
            }
        }
        let [px, pz] = widest.map_or([0.0, 0.0], |w| w.1);
        Some((px + snap_delta(fx - px, self.grid) - fx, pz + snap_delta(fz - pz, self.grid) - fz))
    }

    /// The parts a line is made of, where they are: itself, or what its sub-model holds.
    pub(super) fn parts_in(&mut self, part: &str, m: &Mat, depth: usize, out: &mut Vec<(String, Mat)>) {
        match self.section_of(part) {
            Some(file) if depth < 8 => {
                let inside: Vec<(String, Mat)> = self.ed.doc.parts_of(file).map(|p| (p.part.clone(), p.matrix)).collect();
                for (child, at) in inside {
                    self.parts_in(&child, &mul(m, &at), depth + 1, out);
                }
            }
            _ => out.push((part.to_string(), *m)),
        }
    }

    /// Nudges `group` so that its edges or middle line up with a neighbouring part within a few LDU,
    /// and keeps the lines in `guide_lines` for the view to draw.
    pub(super) fn align_to_neighbours(&mut self, group: &mut [(Placed, Mat)]) {
        const TOLERANCE: f64 = 6.0;
        let ids: Vec<u64> = group.iter().map(|g| g.0.id).collect();
        let boxes: Vec<Aabb> = group.iter().filter_map(|(p, m)| self.aabb(&p.part, m)).collect();
        let Some(first) = boxes.first().copied() else { return };
        let mine = boxes.iter().fold(first, |a, b| Aabb { min: [0, 1, 2].map(|i| a.min[i].min(b.min[i])), max: [0, 1, 2].map(|i| a.max[i].max(b.max[i])), top: a.top.min(b.top) });
        let near = |b: &Aabb| (0..3).all(|i| b.max[i] >= mine.min[i] - 400.0 && b.min[i] <= mine.max[i] + 400.0);
        let parts: Vec<_> = self.ed.doc.parts().filter(|p| !ids.contains(&p.id) && !self.is_hidden(p.id)).map(|p| (p.part.clone(), p.matrix)).collect();
        let others: Vec<Aabb> = parts.iter().filter_map(|(n, m)| self.aabb(n, m)).filter(near).collect();
        let snap = tessera_core::align::snap_guides(&mine, &others, TOLERANCE);
        if snap.delta == [0.0, 0.0] {
            return;
        }
        for (_, m) in group.iter_mut() {
            *m = translated(m, snap.delta[0], 0.0, snap.delta[1]);
        }
        self.guide_lines = snap.guides.iter().map(|g| if g.axis == 0 { ([g.at, g.y, g.from], [g.at, g.y, g.to]) } else { ([g.from, g.y, g.at], [g.to, g.y, g.at]) }).collect();
    }

    /// The move that puts the places under a group lying on its side (its first part says which way
    /// it faces) onto studs of other parts that point that way: the one that takes the most studs,
    /// then the nearest. `None` for a group that stands upright, or with no such stud close by.
    pub(super) fn side_magnet(&mut self, group: &[(Placed, Mat)]) -> Option<[f64; 3]> {
        // how far it reaches: sideways, and up or down (a drag cannot choose the height)
        const FLAT: f64 = 16.0;
        const HIGH: f64 = 28.0;
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let way = |m: &Mat, v: [f64; 3]| {
            let (to, zero) = (apply(m, v[0], v[1], v[2]), apply(m, 0.0, 0.0, 0.0));
            [0, 1, 2].map(|i| to[i] - zero[i])
        };
        let first = group.first()?.1;
        let up = way(&first, [0.0, -1.0, 0.0]);
        if up[1].abs() > 0.5 {
            return None;
        }
        // the places underneath: the middle of each cell of the footprint, in the part's own frame
        let mut sockets: Vec<[f64; 3]> = Vec::new();
        for (p, m) in group {
            if dot(way(m, [0.0, -1.0, 0.0]), up) < 0.99 {
                continue;
            }
            let Some(info) = self.info(&p.part) else { continue };
            let faces = grid_faces(&info, &IDENTITY);
            let cells = |axis: usize, face: f64| {
                let first = face + ((info.min[axis] - face) / STUD_PITCH).round() * STUD_PITCH + STUD_PITCH * 0.5;
                (0..).map(move |i| first + STUD_PITCH * i as f64).take_while(move |&c| c < info.max[axis] - 6.0)
            };
            for x in cells(0, faces[0]) {
                sockets.extend(cells(2, faces[1]).map(|z| apply(m, x, info.max[1], z)));
            }
        }
        let ids: Vec<u64> = group.iter().map(|g| g.0.id).collect();
        let others: Vec<(String, Mat)> = self.ed.doc.parts().filter(|p| !ids.contains(&p.id)).map(|p| (p.part.clone(), p.matrix)).collect();
        let mut targets: Vec<[f64; 3]> = Vec::new();
        for (name, m) in others {
            let Some(info) = self.info(&name) else { continue };
            for (s, axis) in info.studs.iter().zip(&info.stud_axes) {
                if dot(way(&m, axis.map(f64::from)), up) > 0.99 {
                    targets.push(apply(&m, s[0] as f64, s[1] as f64, s[2] as f64));
                }
            }
        }
        let mut best: Option<(usize, f64, [f64; 3])> = None;
        for q in &sockets {
            for s in &targets {
                let d = [0, 1, 2].map(|i| s[i] - q[i]);
                if d[0].abs() > FLAT || d[2].abs() > FLAT || d[1].abs() > HIGH {
                    continue;
                }
                let taken = sockets.iter().filter(|q| targets.iter().any(|s| (0..3).all(|i| (q[i] + d[i] - s[i]).abs() < 0.5))).count();
                let far = d[0].hypot(d[2]) + 0.2 * d[1].abs();
                if best.is_none_or(|b| taken > b.0 || (taken == b.0 && far < b.1 - 1e-6)) {
                    best = Some((taken, far, d));
                }
            }
        }
        best.map(|b| b.2)
    }

    /// The move that puts the studs of `group` that point up into the underside of a part above them:
    /// the nearest in height, then the one that takes the most studs, then the nearest across.
    pub(super) fn under_magnet(&mut self, group: &[(Placed, Mat)]) -> Option<[f64; 3]> {
        const REACH: f64 = STUD_PITCH * 0.5;
        // a stud already inside the part above comes down by no more than its length and a plate
        const BACK: f64 = 12.0;
        let points_up = |m: &Mat, v: [f64; 3]| apply(m, v[0], v[1], v[2])[1] - apply(m, 0.0, 0.0, 0.0)[1] < -0.99;
        let mut studs: Vec<[f64; 3]> = Vec::new();
        for (p, m) in group {
            let Some(info) = self.info(&p.part) else { continue };
            for (s, axis) in info.studs.iter().zip(&info.stud_axes) {
                if points_up(m, axis.map(f64::from)) {
                    studs.push(apply(m, s[0] as f64, s[1] as f64, s[2] as f64));
                }
            }
        }
        let ids: Vec<u64> = group.iter().map(|g| g.0.id).collect();
        let others: Vec<(String, Mat)> = self.ed.doc.parts().filter(|p| !ids.contains(&p.id) && !self.is_hidden(p.id)).map(|p| (p.part.clone(), p.matrix)).collect();
        // the middle of each cell under the parts that stand upright
        let mut sockets: Vec<[f64; 3]> = Vec::new();
        for (name, m) in others {
            let Some(info) = self.info(&name) else { continue };
            if !points_up(&m, [0.0, -1.0, 0.0]) {
                continue;
            }
            let faces = grid_faces(&info, &IDENTITY);
            let cells = |axis: usize, face: f64| {
                let first = face + ((info.min[axis] - face) / STUD_PITCH).round() * STUD_PITCH + STUD_PITCH * 0.5;
                (0..).map(move |i| first + STUD_PITCH * i as f64).take_while(move |&c| c < info.max[axis] - 6.0)
            };
            for x in cells(0, faces[0]) {
                sockets.extend(cells(2, faces[1]).map(|z| apply(&m, x, info.max[1], z)));
            }
        }
        let mut best: Option<(f64, usize, f64, [f64; 3])> = None;
        for q in &studs {
            for s in &sockets {
                let d = [0, 1, 2].map(|i| s[i] - q[i]);
                if d[0].abs() > REACH || d[2].abs() > REACH || d[1] > BACK {
                    continue;
                }
                let (high, far) = (d[1].abs(), d[0].hypot(d[2]));
                if best.is_some_and(|b| high > b.0 + 0.5) {
                    continue;
                }
                let taken = studs.iter().filter(|q| sockets.iter().any(|s| (0..3).all(|i| (q[i] + d[i] - s[i]).abs() < 0.5))).count();
                let better = best.is_none_or(|b| high < b.0 - 0.5 || taken > b.1 || (taken == b.1 && far < b.2 - 1e-6));
                if better {
                    best = Some((high, taken, far, d));
                }
            }
        }
        best.map(|b| b.3)
    }

    /// Adds a part clipped under what is at `at`, a spot of the world as drawn on the underside of a
    /// part (undoable), and selects it. `None` when there is no free place there.
    pub fn add_under(&mut self, part: &str, color: i32, at: [f64; 3]) -> Option<u64> {
        let f = self.frame();
        let (x, z) = self.local_xz(at[0] - f[3], at[2] - f[11]);
        let info = self.info(part)?;
        let top = Aabb::of(&info, &IDENTITY).top;
        let mut m = identity_at(x, at[1] - f[7] - top, z);
        let [px, pz] = self.grid_phase().unwrap_or([0.0, 0.0]);
        let [fx, fz] = grid_faces(&info, &m);
        m = translated(&m, px + snap_delta(fx - px, STUD_PITCH) - fx, 0.0, pz + snap_delta(fz - pz, STUD_PITCH) - fz);
        let new = Placed { id: u64::MAX, part: part.to_string(), color, matrix: m };
        let d = self.under_magnet(&[(new.clone(), m)])?;
        m = translated(&m, d[0], d[1], d[2]);
        if self.would_double(&[(new.clone(), m)]) || (self.avoid_overlaps && self.runs_deep(&[(new, m)])) {
            return None;
        }
        self.add_at(part, color, m)
    }

    /// What « straighten » and « drop to the floor » move: the lines given, else the whole file.
    fn lines_or_all(&self, ids: &[u64]) -> Vec<(Placed, Mat)> {
        self.ed.doc.parts_of(self.ed.doc.active()).filter(|p| ids.is_empty() || ids.contains(&p.id)).map(|p| (p.clone(), p.matrix)).collect()
    }

    /// Turns and moves the model so that a reference line is upright over the origin, then rests the
    /// lowest of what moved on the floor. Nothing selected: the whole file, after its first line.
    /// One part selected: the whole file, after it. Several lines, or a group: they alone, after
    /// the first selected. Returns the reference and how many lines moved; `None` if nothing did.
    pub fn straighten(&mut self) -> Option<(String, usize)> {
        let selected = self.selection.clone();
        let alone = selected.len() > 1 || selected.first().is_some_and(|&id| self.is_group(id));
        let group = self.lines_or_all(if alone { &selected } else { &[] });
        let reference = match selected.first() {
            Some(&id) => self.ed.doc.get(id)?.clone(),
            None => group.first()?.0.clone(),
        };
        let back = undo_pose(&reference.matrix);
        let mut moved: Vec<(Placed, Mat)> = group.iter().map(|(p, m)| (p.clone(), tidy(mul(&back, m)))).collect();
        let lift = self.bounds_of(&moved).map_or(0.0, |(_, hi)| -hi[1]);
        for (_, m) in &mut moved {
            *m = tidy(translated(m, 0.0, lift, 0.0));
        }
        let same = moved.iter().zip(&group).all(|(a, b)| a.1.iter().zip(&b.1).all(|(x, y)| (x - y).abs() < 0.001));
        if same || !self.write(&moved) {
            return None;
        }
        Some((reference.part, moved.len()))
    }

    /// Moves the selection, else the whole file, straight down or up until its lowest point is on
    /// the floor. Returns how far up it went; `None` if it was already there.
    pub fn drop_to_floor(&mut self) -> Option<f64> {
        let selected = self.selection.clone();
        let group = self.lines_or_all(&selected);
        let (_, hi) = self.bounds_of(&group)?;
        if hi[1].abs() < 0.01 {
            return None;
        }
        let moved: Vec<(Placed, Mat)> = group.iter().map(|(p, m)| (p.clone(), translated(m, 0.0, -hi[1], 0.0))).collect();
        self.write(&moved).then_some(hi[1])
    }

    /// Does the group run further into other parts than a stud is long? (Clipped on studs, it
    /// shares their room with them.)
    pub(super) fn runs_deep(&mut self, group: &[(Placed, Mat)]) -> bool {
        let ids: Vec<u64> = group.iter().map(|g| g.0.id).collect();
        let others = self.solids_but(&ids);
        group.iter().any(|(p, m)| {
            let mine = self.solids(&p.part, m);
            others.iter().flatten().any(|o| mine.iter().any(|b| b.collides(o, 4.5)))
        })
    }

    /// Moves the whole model (the lines of the main file) so that the middle of its box is over the
    /// origin and its underside rests on the floor (y = 0), in half studs sideways and plates (8)
    /// up, so that every part keeps its place on the grid (the underside may then be a few LDU off
    /// the floor when the model was not on the grid to begin with). One undo step. Returns the move made, `None` when the model is empty or already there.
    pub fn recenter_model(&mut self) -> Option<[f64; 3]> {
        let all: Vec<(Placed, Mat)> = self.ed.doc.parts_of(0).map(|p| (p.clone(), p.matrix)).collect();
        let (lo, hi) = self.bounds_of(&all)?;
        let half = STUD_PITCH / 2.0;
        let d = [-((lo[0] + hi[0]) * 0.5 / half).round() * half, -(hi[1] / 8.0).round() * 8.0, -((lo[2] + hi[2]) * 0.5 / half).round() * half];
        if d.iter().all(|v| v.abs() < 0.01) {
            return None;
        }
        self.ed.edit(|doc| {
            for (p, m) in &all {
                doc.set_matrix(p.id, translated(m, d[0], d[1], d[2]));
            }
            true
        });
        Some(d)
    }

    /// `lines` shifted together along X by the fewest studs (at least `from`) that leave them free of
    /// every part.
    pub(super) fn clear_of_all(&mut self, lines: &[Placed], from: i32) -> Option<Vec<(Placed, Mat)>> {
        let all = self.solids_but(&[]).concat();
        for k in from..=from + 64 {
            let moved: Vec<(Placed, Mat)> = lines.iter().map(|p| (p.clone(), translated(&p.matrix, k as f64 * STUD_PITCH, 0.0, 0.0))).collect();
            // as new lines: those they are copied from count too
            let fresh: Vec<(Placed, Mat)> = moved.iter().map(|(p, m)| (Placed { id: u64::MAX, ..p.clone() }, *m)).collect();
            let free = !self.would_double(&fresh) && (!self.avoid_overlaps || !moved.iter().flat_map(|(p, m)| self.solids(&p.part, m)).any(|b| all.iter().any(|o| b.collides(o, COLLISION_EPS))));
            if free {
                return Some(moved);
            }
        }
        None
    }

    /// Adds a line exactly where asked, and selects it; `None` if the same part is there already.
    pub fn add_at(&mut self, part: &str, color: i32, m: Mat) -> Option<u64> {
        let new = Placed { id: u64::MAX, part: part.to_string(), color, matrix: m };
        if self.refuses_double(&[(new, m)]) {
            return None;
        }
        let id = self.ed.edit(|d| d.add(part, color, m));
        self.put_in_build_step(&[id]);
        self.select_only(Some(id));
        Some(id)
    }

    /// One undo step; false (and nothing written) when it would put a part on its twin.
    pub(super) fn write(&mut self, group: &[(Placed, Mat)]) -> bool {
        if self.refuses_double(group) {
            return false;
        }
        let set = |d: &mut Document| {
            for (p, m) in group {
                d.set_matrix(p.id, *m);
            }
        };
        if self.live {
            // inside a gesture the step was recorded when it began
            set(&mut self.ed.doc);
        } else {
            self.ed.edit(set);
        }
        true
    }
}

/// The transform that brings a part placed with `m` to the origin, upright. A mirrored or stretched
/// reference only gives its direction: the model is turned, never mirrored.
pub(super) fn undo_pose(m: &Mat) -> Mat {
    let unit = |v: [f64; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
        v.map(|c| c / l)
    };
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    // the columns of the turn: where the part's own axes point
    let x = unit([m[0], m[4], m[8]]);
    let y = [m[1], m[5], m[9]];
    let along = x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
    let y = unit([0, 1, 2].map(|i| y[i] - along * x[i]));
    let mut z = cross(x, y);
    // keep the side its own third axis is on: for a mirrored part, turn X round instead
    let mirrored = z[0] * m[2] + z[1] * m[6] + z[2] * m[10] < 0.0;
    let x = if mirrored { x.map(|c| -c) } else { x };
    if mirrored {
        z = cross(x, y);
    }
    // the inverse of a turn is its transpose
    let at = [m[3], m[7], m[11]];
    let mut back = IDENTITY;
    for (row, axis) in [x, y, z].into_iter().enumerate() {
        back[row * 4..row * 4 + 3].copy_from_slice(&axis);
        back[row * 4 + 3] = -(axis[0] * at[0] + axis[1] * at[1] + axis[2] * at[2]);
    }
    back
}

/// Drops the dust of computing: what is within a thousandth of a whole number is that number, and
/// the rest keeps five decimals (`-0` is `0`).
pub(super) fn tidy(m: Mat) -> Mat {
    m.map(|v| if (v - v.round()).abs() < 0.001 { v.round() } else { (v * 100_000.0).round() / 100_000.0 } + 0.0)
}
