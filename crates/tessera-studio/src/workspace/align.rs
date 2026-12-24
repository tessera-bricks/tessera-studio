//! Putting parts against each other by their corners, edges and faces, counting from a reference,
//! and moving the origin of a group without moving anything on screen.

use super::place::{tidy, undo_pose};
use super::*;
use tessera_core::anchor::{anchors, bring, turn_onto, Anchor, AnchorKind};
use tessera_core::math::{apply_dir, dot, inverse};
use tessera_core::transform::Pivot;

/// What positions are counted from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Base {
    /// The axes of the file being edited.
    #[default]
    World,
    /// The place and axes of the line taken as a reference.
    Reference,
    /// The axes of the primary line itself.
    Own,
}

/// What is left of a move held to the `axes` chosen; none chosen holds nothing.
pub fn along(delta: [f64; 3], axes: [bool; 3]) -> [f64; 3] {
    if axes == [false; 3] {
        return delta;
    }
    [0, 1, 2].map(|i| if axes[i] { delta[i] } else { 0.0 })
}

/// The plane the placement grid is drawn on, in the renderer's space (LDraw turned half a turn about X): a point, the axes
/// x, up (the normal) and z, the footprint tinted and the region the grid covers, in the plane's own coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridFrame {
    pub origin: [f32; 3],
    pub x: [f32; 3],
    pub up: [f32; 3],
    pub z: [f32; 3],
    pub footprint: [f32; 4],
    pub region: [f32; 4],
}

impl Workspace {
    /// The box of everything in the file being edited (a group's parts when one is being edited), in LDraw's world as drawn.
    pub fn content_box(&mut self) -> Option<([f64; 3], [f64; 3])> {
        let frame = self.frame();
        let lines: Vec<(String, Mat)> = self.ed.doc.parts().map(|p| (p.part.clone(), mul(&frame, &p.matrix))).collect();
        let mut leaves = Vec::new();
        for (part, m) in &lines {
            self.parts_in(part, m, 0, &mut leaves);
        }
        let mut boxes = leaves.iter().filter_map(|(n, m)| self.aabb(n, m));
        let first = boxes.next()?;
        Some(boxes.fold((first.min, first.max), |(lo, hi), b| ([0, 1, 2].map(|i| lo[i].min(b.min[i])), [0, 1, 2].map(|i| hi[i].max(b.max[i])))))
    }

    /// The plane of the placement grid for the way positions are counted: the world (the file being edited: the whole model, or
    /// the group being edited), the reference part, or the primary part itself. The grid lies on the world's floor, or under the
    /// part, turned as the part is; it covers the box `content` (see [`Workspace::content_box`]) plus `margin`.
    pub fn grid_frame(&mut self, base: Base, margin: f64, content: ([f64; 3], [f64; 3])) -> GridFrame {
        let (lo, hi) = content;
        let frame = self.frame();
        let line = |id: Option<u64>| id.and_then(|id| self.ed.doc.get(id)).map(|p| (p.part.clone(), p.matrix));
        let part = match base {
            Base::World => None,
            Base::Reference => self.reference_line().map(|p| (p.part.clone(), p.matrix)),
            Base::Own => line(self.primary()),
        };
        let (pose, own) = match part {
            Some((name, m)) => (mul(&frame, &m), Some(name)),
            None => (frame, None),
        };
        let col = |c: usize| [pose[c], pose[4 + c], pose[8 + c]];
        let (r0, r1, r2) = (col(0), col(1), col(2));
        // a part is gridded under it (LDraw's Y points down: its bottom is the larger Y)
        let local = own.as_ref().and_then(|n| self.aabb(n, &IDENTITY));
        let down = local.as_ref().map_or(0.0, |b| b.max[1]);
        let at = [pose[3] + r1[0] * down, pose[7] + r1[1] * down, pose[11] + r1[2] * down];
        let footprint = match &local {
            Some(b) => [b.min[0], b.min[2], b.max[0], b.max[2]],
            None => [lo[0] - at[0], lo[2] - at[2], hi[0] - at[0], hi[2] - at[2]],
        };
        // the box of the content counted in the plane's axes
        let mut region = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for i in 0..8 {
            let p = [if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }];
            let d = [p[0] - at[0], p[1] - at[1], p[2] - at[2]];
            let (a, c) = (dot(d, r0), dot(d, r2));
            region = [region[0].min(a), region[1].min(c), region[2].max(a), region[3].max(c)];
        }
        let region = [region[0] - margin, region[1] - margin, region[2] + margin, region[3] + margin];
        let f = |v: f64| v as f32;
        GridFrame {
            origin: [f(at[0]), f(-at[1]), f(-at[2])],
            x: [f(r0[0]), f(-r0[1]), f(-r0[2])],
            up: [f(-r1[0]), f(r1[1]), f(r1[2])],
            z: [f(r2[0]), f(-r2[1]), f(-r2[2])],
            footprint: footprint.map(f),
            region: region.map(f),
        }
    }

    /// The anchors of a part, in its own coordinates (cached).
    fn anchors_of(&mut self, part: &str) -> std::sync::Arc<Vec<Anchor>> {
        let key = normalize_file_name(part);
        if let Some(found) = self.anchors.get(&key) {
            return found.clone();
        }
        let connectors = self.connectors_of(&key);
        let found = std::sync::Arc::new(self.builder.build(&key).map(|g| anchors(&g, &connectors)).unwrap_or_default());
        self.anchors.insert(key, found.clone());
        found
    }

    /// The anchors of a line where it is, in the frame of the file being edited; a group gives those
    /// of the parts in it.
    pub fn line_anchors(&mut self, id: u64) -> Vec<Anchor> {
        let Some(line) = self.ed.doc.get(id).cloned() else { return Vec::new() };
        let mut leaves = Vec::new();
        self.parts_in(&line.part, &line.matrix, 0, &mut leaves);
        let mut out = Vec::new();
        for (part, m) in leaves {
            out.extend(self.anchors_of(&part).iter().map(|a| a.placed(&m)));
        }
        out
    }

    /// Moves the selection so that its anchor `from` comes to `to`, along the `axes` chosen (X, Y, Z;
    /// none chosen: all three).
    /// `orient`: turned first, so that two faces end against each other, or two edges parallel.
    /// One undo step; false when nothing moved.
    pub fn align(&mut self, from: Anchor, to: Anchor, axes: [bool; 3], orient: bool) -> bool {
        let mut group = self.group(&self.selection_starts());
        if group.is_empty() {
            return false;
        }
        let mut from = from;
        let directed = |a: &Anchor| a.dir.iter().any(|v| v.abs() > 1e-6);
        if orient && directed(&from) && directed(&to) {
            let against = |k| matches!(k, AnchorKind::Face | AnchorKind::Stud | AnchorKind::Socket);
            // faces meet each other; lines take the nearer of the two ways
            let flip = if against(from.kind) && against(to.kind) { true } else { dot(from.dir, to.dir) < 0.0 };
            let way = if flip { to.dir.map(|v| -v) } else { to.dir };
            for (_, m) in &mut group {
                *m = turn_onto(m, from.dir, way, Pivot::Point(from.at));
            }
            from.dir = way;
        }
        let delta = along(bring(&from, &to), axes);
        for (_, m) in &mut group {
            *m = tidy(translated(m, delta[0], delta[1], delta[2]));
        }
        let moved = group.iter().any(|(p, m)| p.matrix.iter().zip(m).any(|(a, b)| (a - b).abs() > 0.001));
        moved && self.write(&group)
    }

    /// The reference, while its file is the one being edited.
    pub fn reference_line(&self) -> Option<&Placed> {
        let id = self.reference?;
        self.ed.doc.parts_of(self.ed.doc.active()).find(|p| p.id == id)
    }

    /// The frame positions are counted in: from the file's own to it, as a matrix placing it.
    pub fn base(&self, base: Base) -> Mat {
        let line = |id: Option<u64>| id.and_then(|id| self.ed.doc.get(id)).map(|p| p.matrix);
        let pose = match base {
            Base::World => None,
            Base::Reference => self.reference_line().map(|p| p.matrix),
            Base::Own => line(self.primary()),
        };
        pose.and_then(|m| inverse(&undo_pose(&m))).unwrap_or(IDENTITY)
    }

    /// Where the primary line is, counted from `base`.
    pub fn position_from(&self, base: Base) -> Option<[f64; 3]> {
        let m = self.ed.doc.get(self.primary()?)?.matrix;
        let back = inverse(&self.base(base))?;
        let at = apply(&back, m[3], m[7], m[11]);
        Some(at.map(|v| (v * 1000.0).round() / 1000.0 + 0.0))
    }

    /// Moves the selection by `by` along the axes of `base`.
    pub fn shift_selected(&mut self, base: Base, by: [f64; 3]) -> bool {
        let d = apply_dir(&self.base(base), by);
        self.translate_selected(d, false)
    }

    /// The group whose origin « set the origin » moves: the one being edited, else the selected one.
    fn origin_target(&mut self) -> Option<usize> {
        if self.ed.doc.active() != 0 {
            return Some(self.ed.doc.active());
        }
        let line = self.ed.doc.get(self.primary()?)?.part.clone();
        self.section_of(&line).filter(|&f| f != 0)
    }

    /// Counts the content of a group from a new origin and puts every copy of the group where it
    /// was: nothing moves on screen. Inside a group with a part selected, the new origin is that
    /// part (place and direction); else the middle of the underside, on the grid. One undo step.
    /// Returns the name of the group; `None` if there is none or its origin is there already.
    pub fn set_group_origin(&mut self) -> Option<String> {
        let file = self.origin_target()?;
        let inside: Vec<(u64, Mat)> = self.ed.doc.parts_of(file).map(|p| (p.id, p.matrix)).collect();
        let chosen = (self.ed.doc.active() == file).then(|| self.primary()).flatten();
        let origin = match chosen.and_then(|id| self.ed.doc.get(id)).map(|p| p.matrix) {
            Some(m) => inverse(&undo_pose(&m))?,
            None => {
                let lines: Vec<(Placed, Mat)> = self.ed.doc.parts_of(file).map(|p| (p.clone(), p.matrix)).collect();
                let (lo, hi) = self.bounds_of(&lines)?;
                let half = STUD_PITCH / 2.0;
                identity_at(((lo[0] + hi[0]) * 0.5 / half).round() * half, (hi[1] / 8.0).round() * 8.0, ((lo[2] + hi[2]) * 0.5 / half).round() * half)
            }
        };
        if origin.iter().zip(&IDENTITY).all(|(a, b)| (a - b).abs() < 0.001) {
            return None;
        }
        let back = inverse(&origin)?;
        let name = self.ed.doc.file_names().get(file)?.clone();
        let key = normalize_file_name(&name);
        let outside: Vec<(u64, Mat)> = (0..self.ed.doc.file_count())
            .flat_map(|f| self.ed.doc.parts_of(f).filter(|p| normalize_file_name(&p.part) == key).map(|p| (p.id, p.matrix)).collect::<Vec<_>>())
            .collect();
        self.ed.edit(|d| {
            for (id, m) in &inside {
                d.set_matrix(*id, tidy(mul(&back, m)));
            }
            for (id, m) in &outside {
                d.set_matrix(*id, tidy(mul(m, &origin)));
            }
            true
        });
        self.forget_locals();
        Some(name)
    }

    /// Removes the dust of computing from every line of every file (`-0.000004`, `19.99999`):
    /// no part moves by more than a thousandth. Returns how many lines changed.
    pub fn clean_coordinates(&mut self) -> usize {
        let changes: Vec<(u64, Mat)> = (0..self.ed.doc.file_count())
            .flat_map(|f| self.ed.doc.parts_of(f).map(|p| (p.id, p.matrix)).collect::<Vec<_>>())
            .filter_map(|(id, m)| {
                let clean = tidy(m);
                (clean != m).then_some((id, clean))
            })
            .collect();
        if !changes.is_empty() {
            self.ed.edit(|d| {
                for (id, m) in &changes {
                    d.set_matrix(*id, *m);
                }
                true
            });
            self.forget_locals();
        }
        changes.len()
    }
}
