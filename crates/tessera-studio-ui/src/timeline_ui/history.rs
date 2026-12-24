//! Undo and redo of the timeline (its tracks, cuts, links, formulas, muted layers; not the live
//! values set by hand). The timeline is plain data, so the history is a stack of copies of it: each
//! frame it is compared with the last committed copy, and a change becomes one step when the pointer
//! is up, so a drag of keys, however long, is a single step. Nothing has to be called by the places
//! that change the timeline (the sheet, the menus, the assembly buttons).

use super::TimelineUi;
use tessera_timeline::Timeline;

/// How many steps are kept.
const DEPTH: usize = 200;

#[derive(Default)]
pub(super) struct History {
    undo: Vec<Timeline>,
    redo: Vec<Timeline>,
    /// The timeline as of the last step: what a change is compared with.
    committed: Option<Timeline>,
}

impl TimelineUi {
    /// Records the changes made since the last call as a step. Call once per frame, before drawing.
    pub fn track_history(&mut self, ctx: &egui::Context) {
        let now = &self.s.tl;
        let h = &mut self.history;
        match &h.committed {
            None => h.committed = Some(now.clone()),
            Some(before) if before != now => {
                // a gesture in progress (a drag of keys, a slider) is one step: wait for the pointer to be released
                if ctx.input(|i| i.pointer.any_down()) {
                    return;
                }
                let before = before.clone();
                h.undo.push(before);
                if h.undo.len() > DEPTH {
                    h.undo.remove(0);
                }
                h.redo.clear();
                h.committed = Some(now.clone());
            }
            Some(_) => {}
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    /// Puts the timeline back as it was before the last step.
    pub fn undo(&mut self) {
        if let Some(before) = self.history.undo.pop() {
            let now = std::mem::replace(&mut self.s.tl, before.clone());
            self.history.redo.push(now);
            self.restored(before);
        }
    }

    /// Redoes the step that was undone.
    pub fn redo(&mut self) {
        if let Some(after) = self.history.redo.pop() {
            let now = std::mem::replace(&mut self.s.tl, after.clone());
            self.history.undo.push(now);
            self.restored(after);
        }
    }

    /// Drops what is selected, after the timeline was changed from outside the panel (an import).
    pub fn forget_selection(&mut self) {
        self.selected_keys.clear();
        self.selected_track = None;
    }

    fn restored(&mut self, tl: Timeline) {
        self.history.committed = Some(tl);
        self.selected_keys.clear();
        if self.selected_track.as_ref().is_some_and(|p| self.s.tl.track(p).is_none()) {
            self.selected_track = None;
        }
        self.dirty = true;
    }

    /// Cmd+Z, Cmd+Shift+Z and Cmd+Y. Where the application has another undo (the editor's), they
    /// only act while the pointer is over the timeline.
    pub fn history_keys(&mut self, ctx: &egui::Context, over_panel: bool) {
        if ctx.egui_wants_keyboard_input() || !(self.global_undo_keys || over_panel) {
            return;
        }
        use egui::{Key, Modifiers};
        let (redo, undo) = ctx.input_mut(|i| (i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y), i.consume_key(Modifiers::COMMAND, Key::Z)));
        if redo {
            self.redo();
        } else if undo {
            self.undo();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_timeline::Easing;

    /// One egui pass with `input`, tracking the history in it.
    fn pass(ui: &mut TimelineUi, ctx: &egui::Context, input: egui::RawInput) {
        let mut out = ctx.run_ui(input, |u| ui.track_history(u.ctx()));
        out.textures_delta.clear();
    }

    fn frame(ui: &mut TimelineUi, ctx: &egui::Context) {
        pass(ui, ctx, egui::RawInput::default());
    }

    #[test]
    fn a_change_is_one_step_that_can_be_undone_and_redone() {
        let ctx = egui::Context::default();
        let mut ui = TimelineUi::default();
        frame(&mut ui, &ctx); // the starting point
        assert!(!ui.can_undo());
        ui.s.tl.set_key("model/position/0", 0.0, 1.0, Easing::Linear);
        ui.s.tl.set_key("model/position/0", 1.0, 2.0, Easing::Linear); // two keys in one frame: one step
        frame(&mut ui, &ctx);
        assert!(ui.can_undo() && !ui.can_redo());
        ui.undo();
        assert!(ui.s.tl.tracks.is_empty() && ui.can_redo() && ui.dirty);
        ui.redo();
        assert_eq!(ui.s.tl.track("model/position/0").map(|t| t.keys.len()), Some(2));
        // a new change forgets what could be redone
        ui.undo();
        ui.s.tl.set_key("model/scale", 0.0, 1.0, Easing::Linear);
        frame(&mut ui, &ctx);
        assert!(!ui.can_redo());
        assert!(ui.s.tl.track("model/position/0").is_none());
    }

    #[test]
    fn undo_does_not_record_itself_as_a_change() {
        let ctx = egui::Context::default();
        let mut ui = TimelineUi::default();
        frame(&mut ui, &ctx);
        ui.s.tl.set_key("model/scale", 0.0, 1.0, Easing::Linear);
        frame(&mut ui, &ctx);
        ui.undo();
        frame(&mut ui, &ctx);
        assert!(!ui.can_undo() && ui.can_redo(), "undoing leaves the redo, adds no step");
    }

    #[test]
    fn a_gesture_waits_for_the_pointer_to_be_up() {
        let ctx = egui::Context::default();
        let mut ui = TimelineUi::default();
        frame(&mut ui, &ctx);
        ui.s.tl.set_key("model/scale", 0.0, 1.0, Easing::Linear);
        let down = egui::RawInput { events: vec![egui::Event::PointerButton { pos: egui::pos2(5.0, 5.0), button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }], ..Default::default() };
        pass(&mut ui, &ctx, down);
        assert!(!ui.can_undo(), "still dragging");
        let up = egui::RawInput { events: vec![egui::Event::PointerButton { pos: egui::pos2(5.0, 5.0), button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }], ..Default::default() };
        pass(&mut ui, &ctx, up);
        assert!(ui.can_undo(), "released: one step");
    }
}
