//! When the window draws again. A frame is drawn when something asks for it (input, a mode with work to do, a delay
//! egui asked for): never because the previous one was drawn, or the studio would draw for ever.

use std::sync::{Arc, Mutex};
use std::time::Duration;
use web_time::Instant;

/// Frames drawn after the last input: what a widget did shows in the frame after the one that handled it.
const SETTLE: u8 = 2;
/// The least time between two frames of a hidden window: nothing is shown, so nothing waits for the display and a
/// request would be answered at once, thousands of times a second.
const HIDDEN: Duration = Duration::from_millis(16);

#[derive(Default)]
pub struct Pacer {
    settle: u8,
    last: Option<Instant>,
    /// When the next frame is wanted, if not at once.
    wake: Arc<Mutex<Option<Instant>>>,
}

fn sooner(wake: &Mutex<Option<Instant>>, at: Instant) {
    let mut wake = wake.lock().unwrap_or_else(|e| e.into_inner());
    *wake = Some(wake.map_or(at, |w| w.min(at)));
}

impl Pacer {
    /// Follows the delays `ctx` is asked to be repainted after (tooltips, the text cursor, a message fading out).
    pub fn follow(&self, ctx: &egui::Context) {
        let wake = self.wake.clone();
        ctx.set_request_repaint_callback(move |info| {
            if let Some(at) = Instant::now().checked_add(info.delay) {
                sooner(&wake, at);
            }
        });
    }

    /// Something happened: draw, and a couple of frames more to let the screen catch up.
    pub fn touched(&mut self) {
        self.settle = SETTLE;
    }

    /// A frame is asked for sooner than `interval` after the last one: it is put off until then.
    pub fn early(&self, interval: Option<Duration>) -> bool {
        // the display's own rhythm may run a little ahead: do not wait a whole frame more for that
        let Some(at) = interval.zip(self.last).map(|(i, last)| last + i.saturating_sub(Duration::from_millis(2))) else { return false };
        let early = at > Instant::now();
        if early {
            sooner(&self.wake, at);
        }
        early
    }

    /// A frame was drawn. True when another is owed to the last input.
    pub fn drawn(&mut self) -> bool {
        self.last = Some(Instant::now());
        let more = self.settle > 0;
        self.settle = self.settle.saturating_sub(1);
        more
    }

    /// Wants a frame. True: ask the window for it now. A hidden window gets it later instead.
    pub fn want(&self, hidden: bool) -> bool {
        if hidden {
            sooner(&self.wake, Instant::now());
        }
        !hidden
    }

    /// Before the event loop sleeps: whether a frame is due now, else when to wake up for one.
    pub fn due(&self, hidden: bool) -> (bool, Option<Instant>) {
        let mut wake = self.wake.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mut at) = *wake else { return (false, None) };
        // hidden, even what is asked for at once waits its turn
        if let Some(last) = self.last.filter(|_| hidden) {
            at = at.max(last + HIDDEN);
        }
        if at > Instant::now() {
            return (false, Some(at));
        }
        *wake = None;
        (true, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_drawn_for_ever() {
        let mut p = Pacer::default();
        assert!(!p.drawn(), "no input, no further frame");
        p.touched();
        assert!(p.drawn() && p.drawn() && !p.drawn(), "two frames after an input, then rest");
        assert_eq!(p.due(false), (false, None));
    }

    #[test]
    fn a_hidden_window_waits_even_for_what_is_asked_at_once() {
        let mut p = Pacer::default();
        assert!(p.want(false), "shown: asked for at once");
        p.drawn();
        assert!(!p.want(true));
        let (now, at) = p.due(true);
        assert!(!now && at.is_some(), "later, not at once");
        assert!(p.due(false).0, "shown again, it is due");
    }

    #[test]
    fn a_frame_rate_limit_puts_frames_off() {
        let mut p = Pacer::default();
        let slow = Some(Duration::from_secs(60));
        assert!(!p.early(slow), "the first frame is not held back");
        p.drawn();
        assert!(p.early(slow) && !p.early(None));
        let (now, at) = p.due(false);
        assert!(!now && at.is_some(), "it comes later");
    }

    #[test]
    fn a_delay_asked_of_egui_is_kept() {
        let p = Pacer::default();
        let ctx = egui::Context::default();
        p.follow(&ctx);
        let frame = |ask: Option<Duration>| ctx.run_ui(Default::default(), |ui| if let Some(d) = ask { ui.ctx().request_repaint_after(d) }).drop_without_applying_deltas();
        // the first frames of a context ask to be drawn again at once
        for _ in 0..3 {
            frame(None);
        }
        p.due(false);
        frame(Some(Duration::from_secs(60)));
        let (now, at) = p.due(false);
        assert!(!now && at.is_some_and(|at| at > Instant::now() + Duration::from_secs(30)));
    }
}
