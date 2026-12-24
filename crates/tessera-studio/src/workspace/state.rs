//! What is selected, hidden or locked, the build step and the group being edited.

use super::*;

impl Workspace {
    pub fn selection(&self) -> &[u64] {
        &self.selection
    }

    /// The line the properties panel talks about: the last one picked.
    pub fn primary(&self) -> Option<u64> {
        self.selection.last().copied()
    }

    pub fn is_selected(&self, id: u64) -> bool {
        self.selection.contains(&id)
    }

    pub fn select_only(&mut self, id: Option<u64>) {
        self.selection = id.into_iter().filter(|id| !self.locked.contains(id)).collect();
    }

    /// Adds the line to the selection, or takes it out.
    pub fn toggle_selected(&mut self, id: u64) {
        match self.selection.iter().position(|s| *s == id) {
            Some(i) => {
                self.selection.remove(i);
            }
            None if self.locked.contains(&id) => {}
            None => self.selection.push(id),
        }
    }

    /// Makes a selected line the primary one.
    pub fn make_primary(&mut self, id: u64) {
        if self.is_selected(id) {
            self.toggle_selected(id);
            self.toggle_selected(id);
        }
    }

    pub fn visibility(&self, id: u64) -> Visibility {
        let later = self.view_step.is_some_and(|n| self.ed.doc.step_of(id).is_some_and(|s| s > n));
        if later || self.hidden.contains(&id) {
            Visibility::Hidden
        } else {
            Visibility::Shown
        }
    }

    /// Lines of the file being edited that were hidden by hand.
    pub fn hidden_count(&self) -> usize {
        self.ed.doc.parts().filter(|p| self.hidden.contains(&p.id)).count()
    }

    pub fn hide_selected(&mut self) -> bool {
        let any = !self.selection.is_empty();
        self.hidden.extend(self.selection.drain(..));
        any
    }

    /// Hides everything that is not selected.
    pub fn hide_others(&mut self) -> bool {
        if self.selection.is_empty() {
            return false;
        }
        let rest: Vec<u64> = self.ed.doc.parts().map(|p| p.id).filter(|id| !self.is_selected(*id)).collect();
        self.hidden.extend(rest);
        true
    }

    /// Nothing hidden.
    pub fn show_all(&mut self) -> bool {
        let any = !self.hidden.is_empty();
        self.hidden.clear();
        any
    }

    pub fn is_hidden(&self, id: u64) -> bool {
        self.hidden.contains(&id)
    }

    /// The eye of a line in the tree.
    pub fn toggle_hidden(&mut self, id: u64) {
        if !self.hidden.remove(&id) {
            self.hidden.insert(id);
            self.selection.retain(|s| *s != id);
        }
    }

    pub fn is_locked(&self, id: u64) -> bool {
        self.locked.contains(&id)
    }

    /// The padlock of a line in the tree.
    pub fn toggle_locked(&mut self, id: u64) {
        if !self.locked.remove(&id) {
            self.locked.insert(id);
            self.selection.retain(|s| *s != id);
        }
    }

    pub fn view_step(&self) -> Option<u32> {
        self.view_step
    }

    /// Shows the build up to step `n` only (`None`: all of it).
    pub fn set_view_step(&mut self, n: Option<u32>) {
        self.view_step = n;
        let kept: Vec<u64> = self.selection.iter().copied().filter(|id| self.visibility(*id) != Visibility::Hidden).collect();
        self.selection = kept;
    }

    /// The step new parts go into: the chosen one, which may be one past the last (not opened yet).
    pub fn build_step(&self) -> Option<u32> {
        self.build_step.map(|n| n.min(self.ed.doc.step_count() + 1))
    }

    /// Builds step `n` from now on, and shows the model as far as it (`None`: all of it, new
    /// parts at the end).
    pub fn choose_step(&mut self, n: Option<u32>) {
        let count = self.ed.doc.step_count();
        self.build_step = n.filter(|&n| n >= 1).map(|n| n.min(count + 1));
        self.set_view_step(self.build_step.filter(|&n| n < count));
    }

    /// A new step after the chosen one (after the last when none is), and builds it.
    pub fn new_step(&mut self) {
        let count = self.ed.doc.step_count();
        let here = self.build_step().unwrap_or(count);
        if here < count {
            self.ed.edit(|d| d.insert_step_after(here));
            self.choose_step(Some(here + 1));
        } else if self.ed.doc.parts().next().is_some() {
            // the new last step opens with its first part
            self.choose_step(Some(count + 1));
        }
    }

    /// Removes the chosen step: its parts join the one before (the first: the one after).
    pub fn remove_step(&mut self) -> bool {
        let Some(n) = self.build_step() else { return false };
        if n > self.ed.doc.step_count() {
            self.choose_step(None);
            return false;
        }
        let at = n.saturating_sub(1).max(1);
        if self.ed.doc.step_count() < 2 {
            return false;
        }
        self.ed.edit(|d| d.merge_step_with_next(at));
        self.choose_step(Some(at));
        true
    }

    /// Moves the selected parts into step `n`, which becomes the chosen one. The selection is taken before the
    /// step is chosen: showing the model only as far as `n` would drop the parts of later steps from it.
    pub fn selection_to_step(&mut self, n: u32) -> bool {
        let n = n.clamp(1, self.ed.doc.step_count() + 1);
        let ids: Vec<u64> = self.ed.doc.parts().map(|p| p.id).filter(|id| self.is_selected(*id)).collect();
        let moved = self.ed.edit(|d| change_each(&ids, |id| d.step_of(id) != Some(n) && d.set_step(id, n)));
        self.choose_step(Some(n));
        moved
    }

    /// Parts just put in the model go into the chosen step (part of the same undo step).
    pub(super) fn put_in_build_step(&mut self, ids: &[u64]) {
        if let Some(n) = self.build_step() {
            for &id in ids {
                self.ed.doc.set_step(id, n);
            }
        }
    }

    /// Selects these lines, the last one the primary.
    pub fn select_many(&mut self, ids: &[u64]) {
        self.selection = ids.iter().copied().filter(|id| !self.locked.contains(id)).collect();
    }

    /// Edits what the group of line `line` holds. It is shown straight, as in its own file, however
    /// that copy is turned in the model: the middle of it stays where it was and the rest of the
    /// model turns around it. False when the line is not a group.
    pub fn enter(&mut self, line: u64) -> bool {
        let Some(placed) = self.ed.doc.get(line).cloned() else { return false };
        let key = normalize_file_name(&placed.part);
        let names = self.ed.doc.file_names();
        let Some(file) = names.iter().position(|n| !n.is_empty() && !key.ends_with(".dat") && normalize_file_name(n) == key) else { return false };
        let (from, place) = (self.ed.doc.active(), mul(&self.place(), &placed.matrix));
        if !self.ed.doc.set_active(file) {
            return false;
        }
        let held: Vec<(Placed, Mat)> = self.ed.doc.parts_of(file).map(|p| (p.clone(), p.matrix)).collect();
        let c = self.bounds_of(&held).map_or([0.0; 3], |(lo, hi)| [0, 1, 2].map(|i| (lo[i] + hi[i]) * 0.5));
        let at = apply(&place, c[0], c[1], c[2]);
        let level = Level { from, line, file, frame: translated(&IDENTITY, at[0] - c[0], at[1] - c[1], at[2] - c[2]), place };
        let mut trail = std::mem::take(&mut self.trail);
        trail.push(level);
        self.reset_view_state();
        self.trail = trail;
        true
    }

    /// The one way to show another file of the model, whoever asks (the tree, the breadcrumb, the two file lists, a problem,
    /// the assistant): the main model, or a sub-model entered from the main one through the groups that lead to it, so that
    /// the view is isolated the same way every time (what is around is ghosted or hidden as chosen). A file that no line
    /// places (nothing leads to it) is opened by itself. Nothing happens when it is already the one shown. Returns whether the
    /// view changed; false too when there is no such file.
    pub fn goto_file(&mut self, file: usize) -> bool {
        if file >= self.ed.doc.file_names().len() {
            return false;
        }
        if self.ed.doc.active() == file && (file == 0 || !self.trail.is_empty()) {
            return false;
        }
        if file != 0 && self.enter_file(file) {
            return true;
        }
        let was = (self.ed.doc.active(), self.trail.len());
        self.ed.doc.set_active(file);
        self.reset_view_state();
        was != (self.ed.doc.active(), 0)
    }

    /// Enters the group of file `file` the way the tree does, from the main model, through the groups that lead to it: the
    /// view keeps its isolation (what is around is ghosted or hidden as chosen). False, and nothing changed, when no
    /// line of the model leads to that file.
    pub fn enter_file(&mut self, file: usize) -> bool {
        let names = self.ed.doc.file_names();
        if file == 0 || file >= names.len() {
            return false;
        }
        // the lines that lead from the main model to `file`, breadth first
        let mut reached: Vec<Option<(usize, u64)>> = vec![None; names.len()];
        let mut queue = std::collections::VecDeque::from([0usize]);
        let mut seen = vec![false; names.len()];
        seen[0] = true;
        while let Some(at) = queue.pop_front() {
            if at == file {
                break;
            }
            let lines: Vec<(u64, String)> = self.ed.doc.parts_of(at).map(|p| (p.id, p.part.clone())).collect();
            for (id, part) in lines {
                let key = normalize_file_name(&part);
                if key.ends_with(".dat") {
                    continue;
                }
                if let Some(child) = names.iter().position(|n| !n.is_empty() && normalize_file_name(n) == key) {
                    if !seen[child] {
                        seen[child] = true;
                        reached[child] = Some((at, id));
                        queue.push_back(child);
                    }
                }
            }
        }
        if !seen[file] {
            return false;
        }
        let mut path = Vec::new();
        let mut at = file;
        while let Some((from, line)) = reached[at] {
            path.push(line);
            at = from;
        }
        path.reverse();
        // from the top: out of what was entered, then in through each line
        self.ed.doc.set_active(0);
        self.reset_view_state();
        for line in path {
            if !self.enter(line) {
                return false;
            }
        }
        true
    }

    /// Goes back up until `depth` groups are entered, and selects the group left. False when
    /// there was nothing to leave.
    pub fn leave_to(&mut self, depth: usize) -> bool {
        let Some(level) = self.trail.get(depth).copied() else { return false };
        let mut trail = std::mem::take(&mut self.trail);
        trail.truncate(depth);
        self.ed.doc.set_active(level.from);
        self.reset_view_state();
        self.trail = trail;
        if self.ed.doc.get(level.line).is_some() {
            self.select_only(Some(level.line));
        }
        true
    }

    /// The files of the groups entered, outermost first.
    pub fn entered(&self) -> Vec<usize> {
        self.trail.iter().map(|l| l.file).collect()
    }

    /// The file the first group was entered from (the file being edited when none is).
    pub fn entered_from(&self) -> usize {
        self.trail.first().map_or(self.ed.doc.active(), |l| l.from)
    }

    /// After an undo or a redo: out of the groups whose line is gone.
    pub(super) fn check_trail(&mut self) {
        let mut keep = 0;
        while let Some(l) = self.trail.get(keep) {
            if self.ed.doc.get(l.line).is_none() || l.file >= self.ed.doc.file_names().len() {
                break;
            }
            keep += 1;
        }
        if keep < self.trail.len() {
            self.leave_to(keep);
        } else if let Some(l) = self.trail.last() {
            self.ed.doc.set_active(l.file);
        }
    }

    /// Puts another part in the place of each selected one, keeping place and colour.
    pub fn replace_selected(&mut self, part: &str) -> bool {
        let ids: Vec<u64> = self.selection.iter().copied().filter(|&id| !self.is_group(id) && self.ed.doc.get(id).is_some_and(|p| p.part != part)).collect();
        if ids.is_empty() {
            return false;
        }
        self.ed.edit(|d| change_each(&ids, |id| d.set_part(id, part)))
    }

    /// Forgets the selection and what is hidden: another file is being edited.
    /// Works with `doc` in place of the model for the time of `f`, then puts the model, its view state and its history back:
    /// what a comparison with a draft needs to draw the draft with the same library and the same geometry already built.
    pub fn with_document<R>(&mut self, doc: tessera_core::Document, f: impl FnOnce(&mut Workspace) -> R) -> R {
        let ed = std::mem::replace(&mut self.ed, tessera_core::Editor::new(doc));
        let trail = std::mem::take(&mut self.trail);
        let selection = std::mem::take(&mut self.selection);
        let hidden = std::mem::take(&mut self.hidden);
        let out = f(self);
        self.ed = ed;
        self.trail = trail;
        self.selection = selection;
        self.hidden = hidden;
        out
    }

    pub fn reset_view_state(&mut self) {
        self.trail.clear();
        self.selection.clear();
        self.hidden.clear();
        self.locked.clear();
        self.view_step = None;
        self.build_step = None;
        self.forget_locals();
    }
}
