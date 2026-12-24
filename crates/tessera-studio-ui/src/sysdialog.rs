//! The system's file panels and message boxes, asked for without blocking the event handler of the
//! window. On macOS a panel runs a loop of its own: started inside that handler, the next event of
//! the window finds the handler busy and the program aborts (resizing the panel is enough). So the
//! panel is queued to run once the handler has returned, and its answer is read some frames later.
//! Never call `rfd`'s blocking dialogs directly from an event or a frame: go through [`Ask`].

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

static UP: AtomicUsize = AtomicUsize::new(0);
static ANSWERED: AtomicBool = AtomicBool::new(false);

/// One question to the user, until its answer is taken.
pub struct Ask<T>(Option<Arc<Mutex<Option<T>>>>);

impl<T> Default for Ask<T> {
    fn default() -> Self {
        Ask(None)
    }
}

impl<T: Send + 'static> Ask<T> {
    /// Shows `ask` (a blocking dialog) as soon as it can run. Ignored while one is already pending here.
    pub fn start(&mut self, ask: impl FnOnce() -> T + Send + 'static) {
        if self.0.is_some() {
            return;
        }
        let slot = Arc::new(Mutex::new(None));
        self.0 = Some(slot.clone());
        UP.fetch_add(1, Ordering::SeqCst);
        run(move || {
            let answer = ask();
            if let Ok(mut s) = slot.lock() {
                *s = Some(answer);
            }
            UP.fetch_sub(1, Ordering::SeqCst);
            ANSWERED.store(true, Ordering::SeqCst);
        });
    }

    /// The answer, once.
    pub fn take(&mut self) -> Option<T> {
        let answer = self.0.as_ref()?.lock().ok()?.take()?;
        self.0 = None;
        Some(answer)
    }
}

#[cfg(all(target_os = "macos", not(test)))]
fn run(job: impl FnOnce() + Send + 'static) {
    dispatch2::DispatchQueue::main().exec_async(job);
}

/// Elsewhere the dialog does no harm where it is (and a test has no main loop to queue it on).
#[cfg(any(not(target_os = "macos"), test))]
fn run(job: impl FnOnce()) {
    job();
}

/// [`Ask`] for a button of an egui window: call it every frame the button is drawn, `clicked` saying
/// whether to ask now. Returns the answer when it arrives.
pub fn picked<T: Send + 'static>(ctx: &egui::Context, id: egui::Id, clicked: bool, ask: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let slot = ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<Ask<T>>>>(id).clone());
    let mut slot = slot.lock().ok()?;
    if clicked {
        slot.start(ask);
    }
    slot.take()
}

/// A dialog is up or about to be: the window's loop has to keep looking.
pub fn waiting() -> bool {
    UP.load(Ordering::SeqCst) > 0
}

/// A dialog answered since the last call: a frame is owed, to take the answer.
pub fn answered() -> bool {
    ANSWERED.swap(false, Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_taken_once_and_a_cancel_is_an_answer() {
        let mut ask: Ask<Option<u8>> = Ask::default();
        assert_eq!(ask.take(), None);
        ask.start(|| None);
        ask.start(|| Some(1)); // the first is still pending: ignored
        assert_eq!(ask.take(), Some(None));
        assert_eq!(ask.take(), None);
        assert!(answered() && !waiting());
    }
}
