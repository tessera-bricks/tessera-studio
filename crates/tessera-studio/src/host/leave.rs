//! Leaving a document (the window closes, another file opens, File > Close): each one with unsaved
//! changes is asked about first, one system panel after the other (see `sysdialog`), and the leaving
//! happens once they are all answered.

use super::*;
use crate::i18n::{t, ta};
use crate::sysdialog::Ask;
use std::path::PathBuf;

/// What waits for the answers.
pub(super) enum Leave {
    Exit,
    Open(PathBuf),
    Close,
}

enum Step {
    /// Save, discard or cancel.
    Question(Slot, Ask<rfd::MessageDialogResult>),
    /// Where to write a document never saved.
    Place(Slot, Ask<Option<PathBuf>>),
}

pub(super) struct Leaving {
    then: Leave,
    /// Documents the user chose to drop.
    dropped: Vec<Slot>,
    step: Option<Step>,
}

impl Host {
    /// Starts leaving. Ignored while an earlier one is still asking.
    pub(super) fn leave(&mut self, then: Leave, event_loop: &ActiveEventLoop) {
        if self.leaving.is_none() {
            self.leaving = Some(Leaving { then, dropped: Vec::new(), step: None });
            self.next_question(event_loop);
        }
    }

    /// Asks about the next unsaved document; with none left, leaves.
    fn next_question(&mut self, event_loop: &ActiveEventLoop) {
        let Some(leaving) = &mut self.leaving else { return };
        let unsaved = self.modes.iter().filter(|(slot, _)| !leaving.dropped.contains(slot)).find_map(|(slot, m)| m.unsaved().map(|name| (*slot, name)));
        if let Some((slot, name)) = unsaved {
            let title = ta("close.title", &[&name]);
            let text = t("close.text");
            let (save, discard, cancel) = (t("close.save"), t("close.discard"), t("close.cancel"));
            let mut ask = Ask::default();
            ask.start(move || {
                rfd::MessageDialog::new()
                    .set_level(rfd::MessageLevel::Warning)
                    .set_title(title)
                    .set_description(text)
                    .set_buttons(rfd::MessageButtons::YesNoCancelCustom(save, discard, cancel))
                    .show()
            });
            leaving.step = Some(Step::Question(slot, ask));
            return;
        }
        let Some(leaving) = self.leaving.take() else { return };
        self.modes.values_mut().for_each(|m| m.drop_autosave());
        // a copy was often due while the question was up: written now, it would offer back what the
        // user has just dropped
        self.autosave_at = None;
        let asked = self.open_in.take();
        match leaving.then {
            Leave::Exit => event_loop.exit(),
            // a model opened from the start screen or from another model opens to be looked at (a part, or an archive of
            // a model still being built, is brought to the editor by `plan`)
            Leave::Open(file) => self.reopen_with = Some((Some(file), asked.unwrap_or(ModeId::Viewer))),
            Leave::Close => self.reopen_with = Some((None, ModeId::Edit)),
        }
        if let Some(win) = &self.win {
            win.window.request_redraw();
        }
    }

    /// Takes the answer of the panel in front, if it has come.
    pub(super) fn poll_leaving(&mut self, event_loop: &ActiveEventLoop) {
        let Some(leaving) = &mut self.leaving else { return };
        let Some(step) = &mut leaving.step else { return };
        match step {
            Step::Question(slot, ask) => {
                let slot = *slot;
                let Some(answer) = ask.take() else { return };
                let (save, discard) = (t("close.save"), t("close.discard"));
                match answer {
                    rfd::MessageDialogResult::Custom(c) if c == discard => leaving.dropped.push(slot),
                    rfd::MessageDialogResult::No => leaving.dropped.push(slot),
                    rfd::MessageDialogResult::Custom(c) if c == save => return self.save_then_go_on(slot, event_loop),
                    rfd::MessageDialogResult::Yes => return self.save_then_go_on(slot, event_loop),
                    _ => return self.stay(),
                }
            }
            Step::Place(slot, ask) => {
                let slot = *slot;
                let Some(answer) = ask.take() else { return };
                match answer {
                    Some(file) if self.modes.get_mut(&slot).is_some_and(|m| m.save_unsaved(Some(file.clone()))) => {}
                    _ => return self.stay(),
                }
            }
        }
        self.next_question(event_loop);
    }

    fn save_then_go_on(&mut self, slot: Slot, event_loop: &ActiveEventLoop) {
        let Some(mode) = self.modes.get_mut(&slot) else { return self.stay() };
        if let Some(panel) = mode.save_panel() {
            let mut ask = Ask::default();
            ask.start(panel);
            if let Some(leaving) = &mut self.leaving {
                leaving.step = Some(Step::Place(slot, ask));
            }
        } else if mode.save_unsaved(None) {
            self.next_question(event_loop);
        } else {
            self.stay();
        }
    }

    /// Cancelled, or a save that failed: nothing is left.
    fn stay(&mut self) {
        self.leaving = None;
        // a comparison asked for goes with the leaving that was to show it
        crate::studio::forget_compare();
        if let Some(win) = &self.win {
            win.window.request_redraw();
        }
    }
}
