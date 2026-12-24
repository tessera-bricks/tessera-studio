//! Groups and the files of an MPD: sections, sub-models and placing them.

use super::*;

impl Workspace {
    /// Whether the line places a section of the model: a group.
    pub fn is_group(&self, id: u64) -> bool {
        self.group_file(id).is_some()
    }

    /// The model has a section of this name.
    pub fn has_section(&self, part: &str) -> bool {
        self.ed.doc.section_of(part).is_some()
    }

    /// The sub-model a reference places (a section named `*.dat` is a part the model brings with it, not a group).
    pub fn group_named(&self, part: &str) -> Option<usize> {
        // (references and section names agree on the ending, whatever the case)
        self.ed.doc.section_of(part).filter(|_| !part.trim_end().to_ascii_lowercase().ends_with(".dat"))
    }

    /// The file the line places, if it is a group.
    pub fn group_file(&self, id: u64) -> Option<usize> {
        self.group_named(&self.ed.doc.get(id)?.part)
    }

    /// Renames a sub-model (one undo step). A name held by a sub-model that is placed nowhere is
    /// taken from it (it becomes « name-ancien »). Returns the name taken, `None` when refused.
    pub fn rename_file(&mut self, file: usize, name: &str) -> Option<String> {
        let mut probe = self.ed.doc.clone();
        let aside = self.holder_to_move_aside(file, name);
        if let Some((other, new)) = &aside {
            probe.rename_file(*other, new)?;
        }
        let taken = probe.rename_file(file, name)?;
        // what was measured under the old name goes; then under all the names there are
        self.forget_locals();
        self.ed.edit(|d| {
            if let Some((other, new)) = &aside {
                d.rename_file(*other, new);
            }
            d.rename_file(file, name).is_some()
        });
        self.forget_locals();
        Some(taken)
    }

    /// The unplaced sub-model that has the name wanted for `file`, and the name it would take.
    pub(super) fn holder_to_move_aside(&self, file: usize, name: &str) -> Option<(usize, String)> {
        let stem = |n: &str| {
            let n = normalize_file_name(&n.split_whitespace().collect::<Vec<_>>().join(" "));
            n.strip_suffix(".ldr").or_else(|| n.strip_suffix(".mpd")).map_or(n.clone(), str::to_string)
        };
        let wanted = stem(name);
        let names = self.ed.doc.file_names();
        let other = self.ed.doc.unused_files().into_iter().find(|&f| f != file && f != self.ed.doc.active() && !names[f].to_lowercase().ends_with(".dat") && stem(&names[f]) == wanted)?;
        let old = names[other].trim_end_matches(".ldr").trim_end_matches(".mpd");
        let taken: Vec<String> = names.iter().map(|n| stem(n)).collect();
        let new = (1..).map(|n| if n == 1 { format!("{old}-ancien") } else { format!("{old}-ancien-{n}") }).find(|n| !taken.contains(&stem(n)))?;
        Some((other, new))
    }

    /// Takes out the sub-models placed nowhere (one undo step) and goes back to the main model.
    /// Returns how many went.
    pub fn remove_unused_files(&mut self) -> usize {
        let mut probe = self.ed.doc.clone();
        let removed = probe.remove_unused_files();
        if removed.is_empty() {
            return 0;
        }
        self.ed.edit(|d| !d.remove_unused_files().is_empty());
        self.forget_files(&removed);
        removed.len()
    }

    /// The same for sub-model `file` alone: its name, or `None` when something holds it.
    pub fn remove_unused_file(&mut self, file: usize) -> Option<String> {
        let name = self.ed.doc.clone().remove_unused_file(file)?;
        self.ed.edit(|d| d.remove_unused_file(file).is_some());
        self.forget_files(std::slice::from_ref(&name));
        Some(name)
    }

    pub(super) fn forget_files(&mut self, names: &[String]) {
        let keys: Vec<String> = names.iter().map(|n| normalize_file_name(n)).collect();
        self.clipboard.retain(|p| !keys.contains(&normalize_file_name(&p.part)));
        self.reset_view_state();
    }

    /// The sub-models that can be placed in the file being edited: not itself, nor one that holds
    /// it (a model cannot be inside itself), nor a part the model brings with it.
    pub fn placeable_files(&self) -> Vec<usize> {
        let doc = &self.ed.doc;
        let files = doc.file_names();
        // which files place each file, read once; then up from the one being edited
        let mut above = vec![Vec::new(); files.len()];
        for from in 0..files.len() {
            for child in doc.parts_of(from).filter_map(|p| doc.section_of(&p.part)) {
                above[child].push(from);
            }
        }
        let mut holds_here = vec![false; files.len()];
        let mut next = vec![doc.active()];
        while let Some(f) = next.pop() {
            if !std::mem::replace(&mut holds_here[f], true) {
                next.extend(above[f].iter().copied());
            }
        }
        (1..files.len()).filter(|&f| !files[f].trim().to_ascii_lowercase().ends_with(".dat") && !holds_here[f]).collect()
    }

    /// Places sub-model `file` in the file being edited, near the spot `(x, z)` of the world as
    /// drawn, and selects it.
    pub fn place_file(&mut self, file: usize, x: f64, z: f64) -> Option<u64> {
        if !self.placeable_files().contains(&file) {
            return None;
        }
        let name = self.ed.doc.file_names().get(file)?.clone();
        self.add(&name, 16, x, z)
    }

    /// Adds parts the model brings with it (one undo step).
    pub fn embed(&mut self, sections: &str) {
        self.ed.edit(|d| {
            d.append_sections(sections);
            true
        });
        self.forget_locals();
    }

    /// Moves lines of the edited file into the sub-model that `group` places, where they stay put
    /// on screen, and selects the group. Does not record history. False when `group` is not a
    /// sub-model, or one of the lines holds it.
    pub fn absorb(&mut self, ids: &[u64], group: u64) -> bool {
        let Some(line) = self.ed.doc.get(group).cloned() else { return false };
        let names: Vec<String> = self.ed.doc.file_names().iter().map(|n| normalize_file_name(n)).collect();
        let section = |part: &str| names.iter().position(|n| !n.is_empty() && *n == normalize_file_name(part));
        let Some(file) = section(&line.part) else { return false };
        // a section cannot end up inside itself
        let mut inside: Vec<usize> = ids.iter().filter_map(|&id| self.ed.doc.get(id).and_then(|p| section(&p.part))).collect();
        let mut seen = HashSet::new();
        while let Some(f) = inside.pop() {
            if f == file {
                return false;
            }
            if seen.insert(f) {
                inside.extend(self.ed.doc.parts_of(f).filter_map(|p| section(&p.part)));
            }
        }
        let Some(back) = inverse(&line.matrix) else { return false };
        let clean = |v: f64| (v * 1e4).round() / 1e4 + 0.0;
        if ids.contains(&group) || !self.ed.doc.move_into(ids, file, |m| mul(&back, m).map(clean)) {
            return false;
        }
        self.selection = vec![group];
        self.forget_locals();
        true
    }

    /// Makes a sub-model `<prefix>-<n>.ldr` of the selected lines (two or more), placed where they
    /// are, and selects it. Returns its name.
    pub fn group_selected(&mut self, prefix: &str) -> Option<String> {
        if self.selection.len() < 2 {
            return None;
        }
        let places: Vec<(Placed, Mat)> = self.lines(&self.selection.clone()).into_iter().map(|p| (p.clone(), p.matrix)).collect();
        // its origin: the middle of what it holds, on the half-stud grid, at the bottom
        let (lo, hi) = self.bounds_of(&places)?;
        let half = STUD_PITCH * 0.5;
        let origin = [snap_delta((lo[0] + hi[0]) * 0.5, half), hi[1].round(), snap_delta((lo[2] + hi[2]) * 0.5, half)];
        let taken: HashSet<String> = self.ed.doc.file_names().iter().map(|n| normalize_file_name(n)).collect();
        let name = (1..).map(|n| format!("{prefix}-{n}.ldr")).find(|n| !taken.contains(&normalize_file_name(n)))?;
        let ids = self.selection.clone();
        self.ed.checkpoint();
        let Some(new) = self.ed.doc.group(&ids, &name, origin) else {
            self.ed.cancel_checkpoint();
            return None;
        };
        self.selection = vec![new];
        self.forget_locals();
        Some(name)
    }
}
