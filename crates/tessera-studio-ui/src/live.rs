//! The player's per-frame preparation with the desktop / browser file saving plugged in.

use crate::shots::ShotUi;
use crate::stage_panel::StageUi;
use crate::timeline_ui::TimelineUi;
use tessera_player::frame::{FrameInput, FrameOutput};
use tessera_render::{Camera, Renderer};

/// Prepares one frame (see `tessera_player::frame::frame`); the images of a sequence are saved as files.
pub fn frame(
    stage: &mut StageUi,
    shots: &mut ShotUi,
    timeline: &mut TimelineUi,
    renderer: &mut Renderer,
    camera: &mut Camera,
    input: &FrameInput,
    step: Option<(&mut u32, u32)>,
) -> FrameOutput {
    tessera_player::frame::frame(stage, shots, timeline, renderer, camera, input, step, &mut |path, bytes| crate::platform::save_bytes(path, bytes).map(|_| ()))
}
