//! The state of a tutorial being played: where it is, what is validated, how long it took. No window: it is fed [`Snapshot`]s.

use super::check::{Baseline, Snapshot};
use super::pack::{Chapter, Pack, Step};
use std::sync::Arc;

/// What the guidance card shows about the step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The action is not done yet.
    Waiting,
    /// Every condition holds: "Next" is lit.
    Done,
    /// The hint is open.
    Hint,
}

/// The figures of a chapter just finished.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    pub steps: usize,
    pub seconds: f64,
    pub hints: usize,
}

#[derive(Debug, Clone)]
pub struct Player {
    pub pack: Arc<Pack>,
    pub chapter: usize,
    pub step: usize,
    /// Per condition of the current step: it was true once (a latched condition stays true: an undo does not un-validate).
    done: Vec<bool>,
    base: Baseline,
    /// The next snapshot is the one the step starts from.
    fresh: bool,
    pub hint_open: bool,
    /// Hints opened in this chapter.
    hints: usize,
    seconds: f64,
    /// Set when the last step of the chapter was passed; cleared by [`Player::start_chapter`].
    pub finished: Option<Summary>,
}

impl Player {
    pub fn new(pack: Arc<Pack>) -> Player {
        let mut p = Player { pack, chapter: 0, step: 0, done: Vec::new(), base: Baseline::default(), fresh: true, hint_open: false, hints: 0, seconds: 0.0, finished: None };
        p.reset_step();
        p
    }

    pub fn current_chapter(&self) -> &Chapter {
        &self.pack.chapters[self.chapter]
    }

    pub fn current_step(&self) -> &Step {
        &self.current_chapter().steps[self.step]
    }

    /// Starts (or restarts) chapter `i` at its first step.
    pub fn start_chapter(&mut self, i: usize) {
        self.chapter = i.min(self.pack.chapters.len() - 1);
        self.step = 0;
        self.hints = 0;
        self.seconds = 0.0;
        self.finished = None;
        self.reset_step();
    }

    /// Puts the player at step `n` of the current chapter (resuming where the user stopped).
    pub fn go_to(&mut self, n: usize) {
        self.step = n.min(self.current_chapter().steps.len() - 1);
        self.reset_step();
    }

    fn reset_step(&mut self) {
        self.done = vec![false; self.current_step().checks.len()];
        self.fresh = true;
        self.hint_open = false;
    }

    /// Looks at the application: takes the baseline when the step has just begun, validates the conditions that hold. `dt` is the time since the last call.
    pub fn update(&mut self, snap: &Snapshot, dt: f64) {
        if self.finished.is_some() {
            return;
        }
        self.seconds += dt;
        if std::mem::take(&mut self.fresh) {
            self.base = Baseline::of(snap);
        }
        let step = &self.pack.chapters[self.chapter].steps[self.step];
        for (i, c) in step.checks.iter().enumerate() {
            if !self.done[i] && c.condition.holds(snap, &self.base) {
                self.done[i] = true;
            }
        }
    }

    /// Whether condition `i` of the step is validated (its tick box).
    pub fn is_done(&self, i: usize) -> bool {
        self.done.get(i).copied().unwrap_or(false)
    }

    /// Every condition holds (a step with none is done at once: it is read, then "Next").
    pub fn ready(&self) -> bool {
        self.done.iter().all(|d| *d)
    }

    pub fn phase(&self) -> Phase {
        if self.ready() {
            Phase::Done
        } else if self.hint_open {
            Phase::Hint
        } else {
            Phase::Waiting
        }
    }

    /// "Next" can be pressed: the step is done, or it may be passed by hand (always for "Skip", see [`Player::skip`]).
    pub fn can_next(&self) -> bool {
        self.ready()
    }

    pub fn open_hint(&mut self) {
        if !self.hint_open && self.current_step().hint.is_some() {
            self.hint_open = true;
            self.hints += 1;
        }
    }

    /// Goes to the next step, or finishes the chapter. Does not check the conditions: the card decides when to offer it.
    pub fn next(&mut self) {
        if self.step + 1 < self.current_chapter().steps.len() {
            self.step += 1;
            self.reset_step();
        } else {
            self.finished = Some(Summary { steps: self.current_chapter().steps.len(), seconds: self.seconds, hints: self.hints });
        }
    }

    /// "Skip the step": always possible.
    pub fn skip(&mut self) {
        self.next();
    }

    pub fn previous(&mut self) {
        if self.step > 0 {
            self.step -= 1;
            self.reset_step();
        }
    }

    /// The chapter after the current one, if there is one.
    pub fn next_chapter(&self) -> Option<usize> {
        (self.chapter + 1 < self.pack.chapters.len()).then_some(self.chapter + 1)
    }
}
