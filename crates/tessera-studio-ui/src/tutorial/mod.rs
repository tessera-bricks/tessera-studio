//! Tutorials: guided steps played over the application.
//!
//! * [`pack`]: the data (a manifest, chapters of steps, texts) and its checks.
//! * [`check`]: what is observed of the studio ([`check::Snapshot`]) and the closed list of conditions.
//! * [`anchors`]: names the interface gives to its controls so a step can point at one.
//! * [`player`]: where the user is in a pack.
//! * [`card`]: the guidance card, the chapters and the end of a chapter.

pub mod anchors;
pub mod card;
pub mod check;
pub mod learn;
pub mod pack;
pub mod player;

pub use anchors::anchor;

/// A stable id from a name (the layers and the data of the tutorial).
#[allow(deprecated)]
fn id(name: &str) -> egui::Id {
    egui::Id::new(name)
}

#[cfg(test)]
mod tests;
