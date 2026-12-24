//! Copies of a group: independent ones, and mirrored ones (across the model's middle plane, x = 0).
//! A linked mirror is a sub-model of its own, written anew whenever the one it mirrors changes (or
//! the other way round when it is the mirror that is edited).

use super::Workspace;
use tessera_core::edit::{BodyLine, Placed};
use tessera_core::math::{mul, Mat, IDENTITY};
use tessera_core::normalize_file_name;
use std::collections::{HashMap, HashSet};

/// The reflection across x = 0 of the file a line is in.
const ACROSS: Mat = [-1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];

/// A reflection across the plane `axis = at` (0 = X, 2 = Z).
fn reflection(axis: usize, at: f64) -> Mat {
    let mut m = IDENTITY;
    m[axis * 4 + axis] = -1.0;
    m[axis * 4 + 3] = 2.0 * at;
    m
}

/// Points kept on a fine lattice, found again within a hair.
struct Cloud(HashSet<[i64; 3]>);

impl Cloud {
    const FINE: f64 = 4.0;
    fn key(p: [f64; 3]) -> [i64; 3] {
        p.map(|v| (v * Self::FINE).round() as i64)
    }
    fn new(points: &[[f64; 3]]) -> Cloud {
        Cloud(points.iter().map(|p| Self::key(*p)).collect())
    }
    fn holds(&self, p: [f64; 3]) -> bool {
        let k = Self::key(p);
        (-1..=1).any(|i| (-1..=1).any(|j| (-1..=1).any(|l| self.0.contains(&[k[0] + i, k[1] + j, k[2] + l]))))
    }
}

fn span(points: &[[f64; 3]], axis: usize) -> (f64, f64) {
    points.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[axis]), b.max(p[axis])))
}

impl Workspace {
    fn points(&mut self, part: &str) -> Vec<[f64; 3]> {
        let Ok(g) = self.builder.build(&normalize_file_name(part)) else { return Vec::new() };
        g.faces.iter().flat_map(|f| f.positions.as_chunks::<3>().0.iter().map(|v| [v[0] as f64, v[1] as f64, v[2] as f64])).collect()
    }

    /// The reflection that turns the shape of `a` into that of `b`, if there is one.
    fn turned_into(&mut self, a: &str, b: &str) -> Option<Mat> {
        let (from, to) = (self.points(a), self.points(b));
        if from.is_empty() || to.is_empty() {
            return None;
        }
        let there = Cloud::new(&to);
        [0, 2].into_iter().find_map(|axis| {
            let at = (span(&from, axis).0 + span(&to, axis).1) * 0.5;
            let m = reflection(axis, at);
            from.iter().all(|p| there.holds(tessera_core::math::apply(&m, p[0], p[1], p[2]))).then_some(m)
        })
    }

    /// What stands for `part` in a mirror image: the part itself when its shape has a plane of
    /// symmetry, else its other hand (« … Left » for « … Right » in `parts`, (file, description)).
    /// With the reflection from the one's shape to the other's. `None`: it has no mirror image.
    fn other_hand(&mut self, part: &str, parts: &[(String, String)]) -> Option<(String, Mat)> {
        if let Some(m) = self.turned_into(part, part) {
            return Some((part.to_string(), m));
        }
        let mut key = normalize_file_name(part);
        let mut description = self.builder.part_description(&key)?;
        // an old number only says where the part went
        if let Some(new) = description.trim_start_matches('~').strip_prefix("Moved to ") {
            key = normalize_file_name(&format!("{}.dat", new.trim()));
            description = self.builder.part_description(&key)?;
        }
        let swapped: Vec<&str> = description.split(' ').map(|w| match w { "Left" => "Right", "Right" => "Left", w => w }).collect();
        let swapped = swapped.join(" ");
        if swapped == description {
            return None;
        }
        let squeeze = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let other = parts.iter().find(|p| squeeze(&p.1) == squeeze(&swapped)).map(|p| p.0.clone())?;
        let m = self.turned_into(part, &other)?;
        Some((other, m))
    }

    fn file_named(&self, name: &str) -> Option<usize> {
        let key = normalize_file_name(name);
        // a section named `*.dat` is a part
        (!key.ends_with(".dat")).then(|| self.ed.doc.file_names().iter().position(|n| normalize_file_name(n) == key))?
    }

    /// The sub-model already linked to `file` as its mirror image, either way round.
    fn mirror_of(&self, file: usize) -> Option<usize> {
        if let Some(source) = self.ed.doc.mirror_source(file) {
            return self.file_named(&source);
        }
        let name = normalize_file_name(self.ed.doc.file_names().get(file)?);
        (0..self.ed.doc.file_count()).find(|&f| self.ed.doc.mirror_source(f).is_some_and(|s| normalize_file_name(&s) == name))
    }

    /// A name no file has: `<base>`, then `<base>-2`…
    fn free_name(&self, base: &str) -> String {
        let base = base.trim_end_matches(".ldr").trim_end_matches(".mpd");
        let taken: HashSet<String> = self.ed.doc.file_names().iter().map(|n| normalize_file_name(n)).collect();
        (1..).map(|n| if n == 1 { format!("{base}.ldr") } else { format!("{base}-{n}.ldr") }).find(|n| !taken.contains(&normalize_file_name(n))).expect("some name is free")
    }

    /// The mirror image of the lines of `file`. Sub-models in it get mirror images of their own,
    /// made as needed. Parts with no mirror image are added to `odd`.
    fn mirrored_body(&mut self, file: usize, linked: bool, parts: &[(String, String)], odd: &mut Vec<String>) -> Vec<BodyLine> {
        let body = self.ed.doc.body(file);
        body.into_iter()
            .map(|line| {
                let BodyLine::Part(p) = line else { return BodyLine::Step };
                if let Some(child) = self.file_named(&p.part) {
                    let name = match self.mirror_of(child).filter(|_| linked) {
                        Some(other) => self.ed.doc.file_names()[other].clone(),
                        None => self.add_mirror(child, linked, parts, odd),
                    };
                    return BodyLine::Part(Placed { part: name, matrix: mul(&ACROSS, &mul(&p.matrix, &ACROSS)), ..p });
                }
                let (part, own) = self.other_hand(&p.part, parts).unwrap_or_else(|| {
                    odd.push(p.part.clone());
                    (p.part.clone(), ACROSS)
                });
                BodyLine::Part(Placed { part, matrix: mul(&ACROSS, &mul(&p.matrix, &own)), ..p })
            })
            .collect()
    }

    /// A new sub-model, the mirror image of `file`; returns its name.
    fn add_mirror(&mut self, file: usize, linked: bool, parts: &[(String, String)], odd: &mut Vec<String>) -> String {
        let source = self.ed.doc.file_names()[file].clone();
        let name = self.free_name(&format!("{}-miroir", source.trim_end_matches(".ldr")));
        let body = self.mirrored_body(file, linked, parts, odd);
        self.ed.doc.add_file(&name, linked.then_some(source.as_str()), &body);
        name
    }

    /// A new sub-model holding what `file` holds, its own sub-models copied too; returns its name.
    fn add_clone(&mut self, file: usize, done: &mut HashMap<usize, String>) -> String {
        if let Some(name) = done.get(&file) {
            return name.clone();
        }
        let source = self.ed.doc.file_names()[file].clone();
        let name = self.free_name(&format!("{}-copie", source.trim_end_matches(".ldr")));
        let body: Vec<BodyLine> = self
            .ed
            .doc
            .body(file)
            .into_iter()
            .map(|line| match line {
                BodyLine::Part(p) => match self.file_named(&p.part) {
                    Some(child) => BodyLine::Part(Placed { part: self.add_clone(child, done), ..p }),
                    None => BodyLine::Part(p),
                },
                step => step,
            })
            .collect();
        self.ed.doc.add_file(&name, None, &body);
        done.insert(file, name.clone());
        name
    }

    /// Copies the group of line `line` and selects the copy. `linked`: changing one changes the
    /// other. `mirrored`: its image across the model's middle plane. One undo step. Returns the
    /// parts that had no mirror image (placed as they are, turned over), `None` when the line is
    /// not a group.
    pub fn copy_group(&mut self, line: u64, linked: bool, mirrored: bool, parts: &[(String, String)]) -> Option<Vec<String>> {
        let placed = self.ed.doc.get(line)?.clone();
        let file = self.file_named(&placed.part)?;
        if !mirrored && linked {
            self.select_only(Some(line));
            return self.duplicate_selected().then(Vec::new);
        }
        let mut odd = Vec::new();
        self.ed.checkpoint();
        let name = if !mirrored {
            self.add_clone(file, &mut HashMap::new())
        } else {
            match self.mirror_of(file).filter(|_| linked) {
                Some(other) => self.ed.doc.file_names()[other].clone(),
                None => self.add_mirror(file, linked, parts, &mut odd),
            }
        };
        self.forget_locals();
        let wanted = if mirrored { mul(&ACROSS, &mul(&placed.matrix, &ACROSS)) } else { placed.matrix };
        let new = Placed { id: u64::MAX, part: name.clone(), color: placed.color, matrix: wanted };
        // its image where it falls, or beside when that place is taken
        let group = vec![(new.clone(), wanted)];
        let free = !self.would_double(&group) && !self.meets_any(&name, &wanted);
        let at = if mirrored && free { wanted } else { self.clear_of_all(std::slice::from_ref(&new), 1).and_then(|g| g.first().map(|g| g.1)).unwrap_or(wanted) };
        let id = self.ed.doc.add(&name, placed.color, at);
        self.put_in_build_step(&[id]);
        self.select_only(Some(id));
        odd.sort();
        odd.dedup();
        Some(odd)
    }

    /// Brings every linked mirror up to date with the side that changed since the last call. Part
    /// of the edit that made the change, not an undo step of its own.
    pub fn sync_mirrors(&mut self, parts: &[(String, String)]) -> bool {
        let mut changed = false;
        for file in 0..self.ed.doc.file_count() {
            let Some(source) = self.ed.doc.mirror_source(file).and_then(|s| self.file_named(&s)) else { continue };
            let names = self.ed.doc.file_names();
            let key = (names[source].clone(), names[file].clone());
            let (a, b) = (self.ed.doc.body(source), self.ed.doc.body(file));
            let now = (written(&a), written(&b));
            let before = self.mirrors.get(&key);
            // nothing moved: no shape to look at
            if before == Some(&now) {
                continue;
            }
            // the mirror was edited and its source was not: it is the one to follow
            let backwards = before.is_some_and(|k| k.0 == now.0 && k.1 != now.1);
            let (from, to) = if backwards { (file, source) } else { (source, file) };
            let image = self.mirrored_body(from, true, parts, &mut Vec::new());
            if written(&image) != written(&self.ed.doc.body(to)) {
                self.ed.doc.set_body(to, &image);
                self.forget_locals();
                changed = true;
            }
            let now = (written(&self.ed.doc.body(source)), written(&self.ed.doc.body(file)));
            self.mirrors.insert(key, now);
        }
        changed
    }
}

/// What lines say, to compare them: to a hundredth, and not by their ids.
fn written(body: &[BodyLine]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut step: Vec<String> = Vec::new();
    for l in body {
        match l {
            BodyLine::Part(p) => {
                let m: Vec<String> = p.matrix.iter().map(|v| format!("{:.2}", if v.abs() < 0.005 { 0.0 } else { *v })).collect();
                step.push(format!("{} {} {}", normalize_file_name(&p.part), p.color, m.join(" ")));
            }
            BodyLine::Step => {
                step.sort();
                lines.append(&mut step);
                lines.push("STEP".into());
            }
        }
    }
    step.sort();
    lines.append(&mut step);
    lines.join("\n")
}
