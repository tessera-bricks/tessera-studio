//! Anchors: names the interface gives to its controls so a tutorial can point at one.
//!
//! A control calls [`anchor`] where it is drawn (`anchor(ui.ctx(), "edit.tool.move", response.rect)`); the tutorial asks where a name
//! is with [`find`]. The names are a contract (`mode.zone.element`): they are added, never renamed. When no tutorial is playing, [`anchor`] costs one atomic read.
//!
//! The rectangles of a frame are only complete at its end, so [`find`] answers with the last complete frame's when the name has not been drawn yet in this one.

use egui::{Context, Id, Rect};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// The names the interface declares (the contract: they are added, never renamed). The panels of the dock are `panel.<id>`.
pub const KNOWN: &[&str] = &["edit.viewport", "topbar.modes", "edit.tool.select", "edit.tool.move", "edit.tool.rotate", "edit.tool.add", "edit.tool.align", "edit.tool.paint", "edit.tool.eyedropper", "edit.tool.hide", "edit.tool.frame", "edit.parts.category"];

/// The prefix of the names of the parts of the parts panel (`edit.parts.item.3001`).
pub const PART_ITEM: &str = "edit.parts.item.";

/// Whether `name` is one the interface declares.
pub fn is_known(name: &str) -> bool {
    KNOWN.contains(&name) || name.strip_prefix(PART_ITEM).is_some_and(|id| !id.is_empty()) || name.strip_prefix("panel.").is_some_and(|id| !id.is_empty())
}

static PLAYING: AtomicBool = AtomicBool::new(false);

/// Turned on while a tutorial is shown: the controls only record their place then.
pub fn set_playing(on: bool) {
    PLAYING.store(on, Ordering::Relaxed);
}

pub fn playing() -> bool {
    PLAYING.load(Ordering::Relaxed)
}

/// What the step shown points at: a control may adjust itself to it (the parts panel shows the category of the part pointed at).
static FOCUS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn set_focus(names: &[String]) {
    let mut f = FOCUS.lock().unwrap_or_else(|e| e.into_inner());
    if f.as_slice() != names {
        *f = names.to_vec();
    }
}

/// The names the step shown points at that start with `prefix`.
pub fn focused(prefix: &str) -> Vec<String> {
    if !playing() {
        return Vec::new();
    }
    FOCUS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|n| n.starts_with(prefix)).cloned().collect()
}

#[derive(Clone, Default)]
struct Frames {
    frame: u64,
    now: HashMap<String, Rect>,
    last: HashMap<String, Rect>,
}

impl Frames {
    fn roll(&mut self, frame: u64) {
        if frame != self.frame {
            self.last = std::mem::take(&mut self.now);
            self.frame = frame;
        }
    }
}

fn key() -> Id {
    super::id("tessera_tutorial_anchors")
}

/// Records that the control called `name` is at `rect` (in screen points) in this frame.
pub fn anchor(ctx: &Context, name: &str, rect: Rect) {
    if !playing() {
        return;
    }
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| {
        let f = d.get_temp_mut_or_default::<Frames>(key());
        f.roll(frame);
        f.now.insert(name.to_string(), rect);
    });
}

/// Where the control called `name` is, `None` when it is not on screen (a closed panel, another mode).
pub fn find(ctx: &Context, name: &str) -> Option<Rect> {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| {
        let f = d.get_temp_mut_or_default::<Frames>(key());
        f.roll(frame);
        f.now.get(name).or_else(|| f.last.get(name)).copied()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_control_is_found_where_it_was_drawn() {
        let ctx = Context::default();
        set_playing(true);
        let r = Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(30.0, 40.0));
        anchor(&ctx, "edit.tool.move", r);
        assert_eq!(find(&ctx, "edit.tool.move"), Some(r));
        assert_eq!(find(&ctx, "edit.tool.nothing"), None);
        set_playing(false);
    }
}
