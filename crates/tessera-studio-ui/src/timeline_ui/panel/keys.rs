//! What is done to the selected keys, and the keyboard shortcuts.

use super::*;

impl TimelineUi {
    /// What a selected key stands for: the lead path of a row is its x y z (every number of the row).
    pub(super) fn paths_for(&self, lead: &str) -> Vec<String> {
        self.row_paths.get(lead).cloned().unwrap_or_else(|| vec![lead.to_string()])
    }

    /// The row (lead path) a path belongs to.
    pub(super) fn lead_of(&self, path: &str) -> String {
        self.row_paths.iter().find(|(_, v)| v.iter().any(|p| p == path)).map_or_else(|| path.to_string(), |(k, _)| k.clone())
    }

    /// Moves the selected keys, on every row they are in, by `delta` seconds.
    pub(super) fn move_selected(&mut self, delta: f64) {
        // keys to the right move first when going right, to the left first when going left (no overtaking)
        let mut order = self.selected_keys.clone();
        order.sort_by(|a, b| if delta > 0.0 { b.1.total_cmp(&a.1) } else { a.1.total_cmp(&b.1) });
        let mut moved: Vec<(String, f64)> = Vec::new();
        for (lead, t) in order {
            let target = (t + delta).clamp(0.0, self.tl.duration);
            for path in self.paths_for(&lead) {
                self.tl.move_key(&path, t, target);
            }
            moved.push((lead, target));
        }
        self.selected_keys = moved;
        self.dirty = true;
    }

    pub(super) fn set_selected_easing(&mut self, easing: Easing) {
        for (lead, t) in self.selected_keys.clone() {
            for path in self.paths_for(&lead) {
                if let Some(v) = self.tl.track(&path).and_then(|tr| tr.keys.iter().find(|k| (k.t - t).abs() < 1e-6)).map(|k| k.value) {
                    self.tl.set_key(&path, t, v, easing);
                }
            }
        }
        self.dirty = true;
    }

    pub(super) fn delete_selected(&mut self) {
        for (lead, t) in std::mem::take(&mut self.selected_keys) {
            for path in self.paths_for(&lead) {
                self.tl.remove_key(&path, t);
            }
        }
        self.dirty = true;
    }

    /// Copies the selected keys (every number of their rows) with their times relative to the first.
    pub(super) fn copy_selected(&mut self) {
        let first = self.selected_keys.iter().map(|k| k.1).fold(f64::MAX, f64::min);
        let mut out = Vec::new();
        for (lead, t) in &self.selected_keys {
            for path in self.paths_for(lead) {
                if let Some(k) = self.tl.track(&path).and_then(|tr| tr.keys.iter().find(|k| (k.t - t).abs() < 1e-6)) {
                    out.push((path, t - first, k.value, k.easing));
                }
            }
        }
        self.clipboard = out;
    }

    /// Pastes the copied keys with the first one at the playhead; the pasted keys become the selection.
    pub(super) fn paste_at_playhead(&mut self) {
        let at = self.time;
        let mut pasted: Vec<(String, f64)> = Vec::new();
        for (path, dt, v, e) in self.clipboard.clone() {
            let t = (at + dt).clamp(0.0, self.tl.duration);
            self.tl.set_key(&path, t, v, e);
            let lead = self.lead_of(&path);
            if !pasted.iter().any(|(l, tt)| *l == lead && (tt - t).abs() < 1e-6) {
                pasted.push((lead, t));
            }
        }
        self.selected_keys = pasted;
        self.dirty = true;
    }

    /// Over the timeline (the ruler too: that is where the playhead is moved before a paste): Delete
    /// removes the selected keys, Cmd+C / Cmd+X / Cmd+V copy, cut and paste them at the playhead, Cmd+A
    /// selects every key. Where nothing else uses them (the viewer), copy, cut and paste work wherever
    /// the pointer is.
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context, area: Rect) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let in_panel = ctx.pointer_hover_pos().is_some_and(|p| area.contains(p) || self.panel_rect.is_some_and(|r| r.contains(p)));
        if !in_panel && !self.global_undo_keys {
            return;
        }
        // Cmd+C / Cmd+X / Cmd+V reach the application as events (the window layer turns them into
        // Copy, Cut and Paste and sends no key for them), the key press is for the platforms that do send it
        let has = |i: &egui::InputState, f: fn(&egui::Event) -> bool| i.events.iter().any(f);
        let (delete, copy, cut, paste, all) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                has(i, |e| matches!(e, egui::Event::Copy)) || (i.modifiers.command && i.key_pressed(egui::Key::C)),
                has(i, |e| matches!(e, egui::Event::Cut)),
                has(i, |e| matches!(e, egui::Event::Paste(_))) || (i.modifiers.command && i.key_pressed(egui::Key::V)),
                i.modifiers.command && i.key_pressed(egui::Key::A),
            )
        });
        if delete && in_panel && !self.selected_keys.is_empty() {
            self.delete_selected();
        } else if delete && in_panel {
            if let Some(t) = self.selected_cut.take() {
                self.tl.remove_cut(t);
                self.dirty = true;
            }
        }
        if (copy || cut) && !self.selected_keys.is_empty() {
            self.copy_selected();
            // a paste arrives only when the system clipboard holds some text: put a marker there
            ctx.copy_text("tessera keyframes".to_string());
            if cut {
                self.delete_selected();
            }
        }
        if paste && !self.clipboard.is_empty() {
            self.paste_at_playhead();
        }
        if all && in_panel {
            self.selected_keys = self.key_hits.iter().map(|(lead, t, _)| (lead.clone(), *t)).collect();
        }
    }

    /// The transport from the keyboard, whatever is under the pointer: Space plays or pauses,
    /// Cmd+←/→ go to the start / end of the sequence (its work zone), Option+←/→ to the previous /
    /// next key, counted from the selected key or else from the playhead.
    pub(in crate::timeline_ui) fn transport_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        use egui::{Key, Modifiers};
        let (space, start, end, prev, next) = ctx.input_mut(|i| {
            (i.consume_key(Modifiers::NONE, Key::Space), i.consume_key(Modifiers::COMMAND, Key::ArrowLeft), i.consume_key(Modifiers::COMMAND, Key::ArrowRight), i.consume_key(Modifiers::ALT, Key::ArrowLeft), i.consume_key(Modifiers::ALT, Key::ArrowRight))
        });
        let (a, b) = self.work_zone();
        if space {
            self.playing = !self.playing;
            self.last = None;
            if self.playing && self.time >= b {
                self.time = a;
            }
            self.dirty = true;
        }
        if start {
            self.time = a;
            self.dirty = true;
        }
        if end {
            self.time = b;
            self.dirty = true;
        }
        if prev || next {
            self.step_to_key(next);
        }
    }

    /// Moves the playhead to the next (or previous) key: among the keys of the selected key's row
    /// when one is selected (the selection follows), else among all the keys, from the playhead.
    pub fn step_to_key(&mut self, forward: bool) {
        let selected = self.selected_keys.last().cloned();
        let (from, row): (f64, Option<String>) = match &selected {
            Some((lead, t)) => (*t, Some(lead.clone())),
            None => (self.time, None),
        };
        let paths: Vec<String> = match &row {
            Some(lead) => self.paths_for(lead),
            None => self.tl.tracks.iter().map(|t| t.path.clone()).collect(),
        };
        let mut times: Vec<f64> = paths.iter().filter_map(|p| self.tl.track(p)).flat_map(|t| t.keys.iter().map(|k| k.t)).collect();
        times.sort_by(f64::total_cmp);
        times.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        let target = if forward { times.into_iter().find(|t| *t > from + 1e-6) } else { times.into_iter().rev().find(|t| *t < from - 1e-6) };
        if let Some(t) = target {
            self.time = t;
            self.dirty = true;
            if let Some(lead) = row {
                self.selected_keys = vec![(lead, t)];
            }
        }
    }
}
