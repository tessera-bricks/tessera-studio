//! Commands on the selection: turn, move, align, copy, paste, steps and colour.

use super::*;

impl Workspace {
    /// Moves the selection one step of the grid (`steps` of them) on the ground, as one undo step.
    /// `dir` is a direction of the world as drawn, on the floor `[x, z]`: the nearest axis is taken.
    pub fn step_selected(&mut self, dir: [f32; 2], steps: f64) -> bool {
        let starts = self.selection_starts();
        if starts.is_empty() {
            return false;
        }
        let way = self.grid.max(1.0) * steps;
        // the world as drawn has LDraw's Z the other way
        let (dx, dz) = if dir[0].abs() >= dir[1].abs() { (way.copysign(dir[0] as f64), 0.0) } else { (0.0, -way.copysign(dir[1] as f64)) };
        self.ed.checkpoint();
        let before: Vec<Mat> = starts.iter().map(|s| s.1).collect();
        let done = self.move_group(&starts, dx, dz) && starts.iter().zip(&before).any(|(s, m)| self.ed.doc.get(s.0).is_some_and(|p| p.matrix != *m));
        if !done {
            self.ed.cancel_checkpoint();
        }
        done
    }

    /// Turns the selection, as one block about its middle; returns false (and changes nothing) if
    /// there is no selection or a turned part would end up inside another.
    pub fn rotate_selected(&mut self, quarters: i32) -> bool {
        let Some(group) = self.turned(&self.selection_starts(), 1, quarters) else { return false };
        if self.refuses_double(&group) || (self.avoid_overlaps && self.group_collides(&group)) {
            return false;
        }
        self.ed.edit(|d| {
            for (p, m) in &group {
                d.set_matrix(p.id, *m);
            }
        });
        true
    }

    pub fn remove_selected(&mut self) {
        let ids = std::mem::take(&mut self.selection);
        if !ids.is_empty() {
            self.ed.edit(|d| {
                for id in ids {
                    d.remove(id);
                }
            });
        }
    }

    /// Keeps the selection to paste it later (in this file or another one of the model).
    pub fn copy_selected(&mut self) -> bool {
        // in file order, which paste keeps
        let lines: Vec<Placed> = self.ed.doc.parts().filter(|p| self.is_selected(p.id)).cloned().collect();
        if lines.is_empty() {
            return false;
        }
        self.clipboard = lines;
        true
    }

    pub fn cut_selected(&mut self) -> bool {
        let done = self.copy_selected();
        if done {
            self.remove_selected();
        }
        done
    }

    /// Puts the copied lines where they were taken from, or beside if the place is taken, and
    /// selects them.
    pub fn paste(&mut self) -> bool {
        let lines = self.pastable();
        if lines.is_empty() {
            return false;
        }
        let Some(placed) = self.clear_of_all(&lines, 0) else { return false };
        self.insert_copies(placed)
    }

    /// Puts the copied lines at `point` (the world as drawn, in LDraw's axes): their middle over it,
    /// on the grid, resting there (or on what is under, with gravity). The nearest free place when
    /// that one is taken. Selects them.
    pub fn paste_at(&mut self, point: [f64; 3]) -> bool {
        let lines = self.pastable();
        let places: Vec<(Placed, Mat)> = lines.iter().map(|p| (Placed { id: u64::MAX, ..p.clone() }, p.matrix)).collect();
        let Some((lo, hi)) = self.bounds_of(&places) else { return self.paste() };
        let frame = self.frame();
        let (x, z) = self.local_xz(point[0] - frame[3], point[2] - frame[11]);
        let step = self.grid.max(1.0);
        let (dx, dz) = (snap_delta(x - (lo[0] + hi[0]) * 0.5, step), snap_delta(z - (lo[2] + hi[2]) * 0.5, step));
        // the bottom of the group (Y down) on the height pointed at
        let dy = point[1] - frame[7] - hi[1];
        let cell = self.grid.max(STUD_PITCH * 0.5);
        const RADIUS: i32 = 12;
        let mut cells: Vec<(i32, i32)> = (-RADIUS..=RADIUS).flat_map(|i| (-RADIUS..=RADIUS).map(move |j| (i, j))).collect();
        cells.sort_by_key(|&(i, j)| (i * i + j * j, -i, -j));
        for (i, j) in cells {
            let mut group: Vec<(Placed, Mat)> = places.iter().map(|(p, m)| (p.clone(), translated(m, dx + i as f64 * cell, dy, dz + j as f64 * cell))).collect();
            if self.snap_connections {
                if let Some((x, z)) = self.stud_magnet(&group) {
                    for (_, m) in &mut group {
                        *m = translated(m, x, 0.0, z);
                    }
                }
            }
            let fall = self.settle(&group);
            for (_, m) in &mut group {
                *m = translated(m, 0.0, fall, 0.0);
            }
            if !self.would_double(&group) && (!self.avoid_overlaps || !self.group_collides(&group)) {
                return self.insert_copies(group);
            }
        }
        false
    }

    /// The copied lines that can go into the file being edited.
    pub(super) fn pastable(&self) -> Vec<Placed> {
        // a sub-model cannot be placed inside itself
        let here = self.ed.doc.file_names().get(self.ed.doc.active()).map(|n| normalize_file_name(n)).unwrap_or_default();
        self.clipboard.iter().filter(|p| normalize_file_name(&p.part) != here).cloned().collect()
    }

    pub(super) fn insert_copies(&mut self, placed: Vec<(Placed, Mat)>) -> bool {
        self.selection = self.ed.edit(|d| placed.iter().map(|(p, m)| d.add(&p.part, p.color, *m)).collect());
        self.put_in_build_step(&self.selection.clone());
        true
    }

    pub fn forget_clipboard(&mut self) {
        self.clipboard.clear();
    }

    /// Copies the selection next to itself and selects the copies. One part goes one stud over, on
    /// top of whatever is there; several keep their places relative to each other.
    pub fn duplicate_selected(&mut self) -> bool {
        let lines = self.lines(&self.selection.clone());
        let copies: Vec<(Placed, Mat)> = match lines.as_slice() {
            [] => return false,
            [p] => {
                let (x, z) = (p.matrix[3] + STUD_PITCH, p.matrix[11]);
                let base = translated(&p.matrix, STUD_PITCH, 0.0, 0.0);
                let Some(m) = self.free_spot(&p.part, x, z, None, &base) else { return false };
                vec![(p.clone(), m)]
            }
            _ => {
                let Some(copies) = self.clear_of_all(&lines, 1) else { return false };
                copies
            }
        };
        self.selection = self.ed.edit(|d| copies.iter().map(|(p, m)| d.add(&p.part, p.color, *m)).collect());
        self.put_in_build_step(&self.selection.clone());
        true
    }

    /// Puts a copy of each selected line where it is, in the same step, and selects the copies: what
    /// an Alt + drag takes away. Does not record history (checkpoint before the drag). Returns the
    /// copies and their places, empty when nothing is selected.
    pub fn copy_for_drag(&mut self) -> Vec<(u64, Mat)> {
        let lines = self.lines(&self.selection.clone());
        let copies: Vec<(u64, Mat)> = lines
            .iter()
            .map(|p| {
                let step = self.ed.doc.step_of(p.id);
                let id = self.ed.doc.add(&p.part, p.color, p.matrix);
                if let Some(step) = step {
                    self.ed.doc.set_step(id, step);
                }
                (id, p.matrix)
            })
            .collect();
        if !copies.is_empty() {
            self.selection = copies.iter().map(|c| c.0).collect();
        }
        copies
    }

    /// (step of the primary line, number of steps), both 1-based.
    pub fn selected_step(&self) -> Option<(u32, u32)> {
        let id = self.primary()?;
        Some((self.ed.doc.step_of(id)?, self.ed.doc.step_count()))
    }

    /// Moves the selection to the step before (-1) or after (+1) the primary line's. Returns false
    /// when there is nothing to move or no such step.
    pub fn move_selected_step(&mut self, delta: i32) -> bool {
        let Some(id) = self.primary() else { return false };
        let Some(step) = self.ed.doc.step_of(id) else { return false };
        let Some(to) = step.checked_add_signed(delta) else { return false };
        if to == 0 || to > self.ed.doc.step_count() + 1 || to == step {
            return false;
        }
        // in file order, so that they keep their order in the new step
        let ids: Vec<u64> = self.ed.doc.parts().map(|p| p.id).filter(|id| self.is_selected(*id)).collect();
        self.ed.edit(|d| change_each(&ids, |id| d.set_step(id, to)))
    }

    /// Ends the build step right after the primary line (the parts that follow start the next one).
    pub fn end_step_after_selected(&mut self) -> bool {
        let Some(id) = self.primary() else { return false };
        if self.ed.doc.get(id).is_none() {
            return false;
        }
        // Only a real change is an undo step.
        let mut probe = self.ed.doc.clone();
        if !probe.split_step_after(id) {
            return false;
        }
        self.ed.edit(|d| d.split_step_after(id))
    }

    pub fn set_color_selected(&mut self, color: i32) {
        let ids = self.selection.clone();
        if !ids.is_empty() {
            self.ed.edit(|d| {
                for id in ids {
                    d.set_color(id, color);
                }
            });
        }
    }

    /// The centre of the selection's box, in the world as drawn (Y up): where its gizmo sits.
    pub fn selected_centre(&mut self) -> Option<glam::Vec3> {
        let frame = self.frame();
        let group: Vec<(Placed, Mat)> = self.lines(&self.selection.clone()).into_iter().map(|p| { let m = mul(&frame, &p.matrix); (p, m) }).collect();
        let (lo, hi) = self.bounds_of(&group)?;
        let c = |i: usize| ((lo[i] + hi[i]) * 0.5) as f32;
        // LDraw's Y points down, the renderer's up (and its Z is turned too: half a turn about X).
        Some(glam::Vec3::new(c(0), -c(1), -c(2)))
    }

    /// The diagonal of the selection's box, in world units.
    pub fn selected_extent(&mut self) -> Option<f32> {
        let group: Vec<(Placed, Mat)> = self.lines(&self.selection.clone()).into_iter().map(|p| { let m = p.matrix; (p, m) }).collect();
        let (lo, hi) = self.bounds_of(&group)?;
        Some((0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f64>().sqrt() as f32)
    }

    /// Slides a part along a world axis (0 = X, 1 = up, 2 = Z) by `delta` world units from where it was
    /// at the start of a drag. Sideways it moves by studs and settles onto its support, like dragging
    /// the part itself; upward it moves by whole plates, free of any support. Like [`Workspace::move_to`]
    /// it does not record history (checkpoint before the drag) and stays put when the target is inside
    /// another part. Returns whether it moved.
    pub fn move_along(&mut self, id: u64, start: &Mat, axis: usize, delta: f64) -> bool {
        self.slide_group(&[(id, *start)], axis, delta)
    }

    /// [`Workspace::move_along`] for several parts as one block.
    pub fn slide_group(&mut self, starts: &[(u64, Mat)], axis: usize, delta: f64) -> bool {
        match axis {
            0 => self.move_group(starts, delta, 0.0), // the scene's X is LDraw's X
            2 => self.move_group(starts, 0.0, -delta), // the scene's Z is LDraw's -Z
            _ => {
                let step = if self.grid > 1.0 { PLATE_HEIGHT } else { 1.0 };
                let up = (delta / step).round() * step;
                let mut group = self.group(starts);
                for (_, m) in &mut group {
                    *m = translated(m, 0.0, -up, 0.0); // LDraw's Y is down
                }
                self.place_group(&group)
            }
        }
    }

    /// Turns a part by `quarters` quarter turns about a world axis (0 = X, 1 = up, 2 = Z) through the
    /// centre of its box, from where it was at the start of a drag, then lets it settle onto what is
    /// under it. About the up axis it keeps its studs on the lattice. Does not record history. Returns
    /// whether it moved (it stays put when the turned part would end up inside another).
    pub fn turn_about(&mut self, id: u64, start: &Mat, axis: usize, quarters: i32) -> bool {
        self.turn_group(&[(id, *start)], axis, quarters)
    }

    /// [`Workspace::turn_about`] for several parts, turning as one block about the middle of the group.
    pub fn turn_group(&mut self, starts: &[(u64, Mat)], axis: usize, quarters: i32) -> bool {
        let Some(group) = self.turned(starts, axis, quarters) else { return false };
        self.place_group(&group)
    }

    /// [`Workspace::turn_group`] by any angle, in degrees.
    pub fn turn_group_degrees(&mut self, starts: &[(u64, Mat)], axis: usize, degrees: f64) -> bool {
        let Some(group) = self.turned_degrees(starts, axis, degrees) else { return false };
        self.place_group(&group)
    }

    /// Turns the selection by any angle as one undo step; refused like a quarter turn.
    pub fn rotate_selected_degrees(&mut self, axis: usize, degrees: f64) -> bool {
        let Some(group) = self.turned_degrees(&self.selection_starts(), axis, degrees) else { return false };
        if self.avoid_overlaps && self.group_collides(&group) {
            return false;
        }
        self.write(&group)
    }

    pub(super) fn turned_degrees(&mut self, starts: &[(u64, Mat)], axis: usize, degrees: f64) -> Option<Vec<(Placed, Mat)>> {
        let quarters = degrees / 90.0;
        if (quarters - quarters.round()).abs() < 1e-9 {
            return self.turned(starts, axis, quarters.round() as i32);
        }
        if let Some(pivoted) = self.pivot_turn(starts, axis, degrees) {
            return pivoted;
        }
        // off the quarter turns the grid cannot be kept: simply about the middle
        let mut group = self.group(starts);
        let (lo, hi) = self.bounds_of(&group)?;
        let centre = [0, 1, 2].map(|i| (lo[i] + hi[i]) * 0.5);
        for (_, m) in &mut group {
            *m = turn_world_degrees(m, axis, degrees, centre);
        }
        let dy = self.settle(&group);
        for (_, m) in &mut group {
            *m = translated(m, 0.0, dy, 0.0);
        }
        Some(group)
    }

    /// Gives the primary line this orientation (see [`orientation`]); the rest of the selection turns
    /// with it about its origin. Exact: nothing falls, nothing is refused. One undo step.
    pub fn set_orientation(&mut self, degrees: [f64; 3]) -> bool {
        let Some(first) = self.primary().and_then(|id| self.ed.doc.get(id)).map(|p| p.matrix) else { return false };
        let Some(was) = orientation(&first) else { return false };
        let pivot = [first[3], first[7], first[11]];
        let mut group = self.group(&self.selection_starts());
        for (_, m) in &mut group {
            // back to no turn (undo Y, X, Z), then to the new one (Z, X, Y)
            for (axis, angle) in [(1, -was[1]), (0, -was[0]), (2, -was[2]), (2, degrees[2]), (0, degrees[0]), (1, degrees[1])] {
                if angle != 0.0 {
                    *m = turn_world_degrees(m, axis, angle, pivot);
                }
            }
        }
        self.write(&group)
    }

    /// Gives every selected part the orientation of the primary one, each keeping its own place.
    pub fn match_orientation_selected(&mut self) -> bool {
        let Some(first) = self.primary().and_then(|id| self.ed.doc.get(id)).map(|p| p.matrix) else { return false };
        let mut group = self.group(&self.selection_starts());
        let primary = self.primary();
        let mut changed = false;
        for (p, m) in &mut group {
            if Some(p.id) == primary {
                continue;
            }
            let mut n = first;
            (n[3], n[7], n[11]) = (m[3], m[7], m[11]);
            changed |= n != *m;
            *m = n;
        }
        changed && self.write(&group)
    }

    /// Where the lines end up when turned and settled (nothing is written).
    pub(super) fn turned(&mut self, starts: &[(u64, Mat)], axis: usize, quarters: i32) -> Option<Vec<(Placed, Mat)>> {
        if let Some(pivoted) = self.pivot_turn(starts, axis, f64::from(quarters) * 90.0) {
            return pivoted;
        }
        let mut group = self.group(starts);
        let (lo, hi) = self.bounds_of(&group)?;
        let centre = [0, 1, 2].map(|i| (lo[i] + hi[i]) * 0.5);
        if let [(p, m)] = group.as_mut_slice() {
            let info = self.info(&p.part)?;
            *m = if axis == 1 { rotate_part(m, &info, quarters) } else { turn_world(m, axis, quarters, centre) };
        } else {
            // About the vertical the pivot is a corner of the grid cells the group sits in: a quarter
            // turn about it maps the grid onto itself.
            let mut pivot = centre;
            if axis == 1 {
                let first = group.iter().find_map(|(p, m)| self.info(&p.part).map(|i| (*m, grid_faces(&i, m))));
                if let Some((m, faces)) = first {
                    pivot = spin_pivot(centre, &m, faces);
                }
            }
            for (_, m) in &mut group {
                *m = turn_world(m, axis, quarters, pivot);
            }
        }
        // Turning changes the footprint: settle onto what is now underneath.
        let dy = self.settle(&group);
        for (_, m) in &mut group {
            *m = translated(m, 0.0, dy, 0.0);
        }
        Some(group)
    }

    /// Moves the selection by exactly `d` (LDU, in the file's frame: Y down), then lets it fall if
    /// `settle`. Overlaps are not refused. One undo step.
    pub fn translate_selected(&mut self, d: [f64; 3], settle: bool) -> bool {
        let mut group = self.group(&self.selection_starts());
        if group.is_empty() {
            return false;
        }
        for (_, m) in &mut group {
            *m = translated(m, d[0], d[1], d[2]);
        }
        if settle {
            let dy = self.settle(&group);
            for (_, m) in &mut group {
                *m = translated(m, 0.0, dy, 0.0);
            }
        }
        self.write(&group)
    }

    /// Turns the selection as one block. Overlaps are not refused. One undo step.
    pub fn turn_selected(&mut self, axis: usize, quarters: i32) -> bool {
        let Some(group) = self.turned(&self.selection_starts(), axis, quarters) else { return false };
        self.write(&group)
    }

    /// Places one line exactly. One undo step.
    pub fn set_place(&mut self, id: u64, m: Mat) -> bool {
        let Some(p) = self.ed.doc.get(id).cloned() else { return false };
        self.write(&[(p, m)])
    }

    /// Lines the selected parts up on one side of their common box (`axis` 0 = X, 2 = Z, in the file's frame).
    pub fn align_selected(&mut self, axis: usize, to: tessera_core::align::Align) -> bool {
        self.spread_selected(|boxes| tessera_core::align::align(boxes, axis, to), axis)
    }

    /// Spreads the selected parts so the gaps along `axis` are equal (three parts or more).
    pub fn distribute_selected(&mut self, axis: usize) -> bool {
        self.spread_selected(|boxes| tessera_core::align::distribute(boxes, axis), axis)
    }

    pub(super) fn spread_selected(&mut self, moves: impl Fn(&[Aabb]) -> Vec<f64>, axis: usize) -> bool {
        let mut group = self.group(&self.selection_starts());
        let boxes: Vec<Aabb> = group.iter().filter_map(|(p, m)| self.aabb(&p.part, m)).collect();
        if group.len() < 2 || boxes.len() != group.len() {
            return false;
        }
        let deltas = moves(&boxes);
        if deltas.iter().all(|d| d.abs() < 1e-9) {
            return false;
        }
        for ((_, m), d) in group.iter_mut().zip(&deltas) {
            *m = if axis == 0 { translated(m, *d, 0.0, 0.0) } else { translated(m, 0.0, 0.0, *d) };
        }
        if self.refuses_double(&group) || (self.avoid_overlaps && self.group_collides(&group)) {
            return false;
        }
        self.ed.edit(|d| {
            for (p, m) in &group {
                d.set_matrix(p.id, *m);
            }
        });
        true
    }

    /// Moves the selection up (positive: down) by `dy`, ignoring supports.
    pub fn nudge_selected(&mut self, dy: f64) -> bool {
        let mut group = self.group(&self.selection_starts());
        for (_, m) in &mut group {
            *m = translated(m, 0.0, dy, 0.0);
        }
        if group.is_empty() || self.refuses_double(&group) || (self.avoid_overlaps && self.group_collides(&group)) {
            return false;
        }
        self.ed.edit(|d| {
            for (p, m) in &group {
                d.set_matrix(p.id, *m);
            }
        });
        true
    }

        pub fn undo(&mut self) {
        self.ed.undo();
        self.check_trail();
        self.fix_selection();
        self.forget_locals();
    }

    pub fn redo(&mut self) {
        self.ed.redo();
        self.check_trail();
        self.fix_selection();
        self.forget_locals();
    }
}
