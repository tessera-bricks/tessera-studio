//! The "Timeline" tab: play the animation, key what is selected, cut between shooting cameras, link
//! properties, move keys on a dope sheet, and render the animation as a numbered image sequence.
//!
//! The animation itself is the `tessera-timeline` crate (plain data, no drawing); this file is the
//! panel and the glue that applies a time to the live scene.

use crate::gizmo::Anchor;
use crate::i18n::{t, ta};
use crate::shots::ShotUi;
use crate::stage_panel::StageUi;
use std::ops::{Deref, DerefMut};
use tessera_player::timeline::{easing_for, Msg, TimelineState};
use tessera_render::{Renderer, Scene};
use tessera_stage::ModelContext;
use tessera_timeline::Easing;

pub use tessera_player::timeline::{model_matrix, Job};


/// The animation state of the player plus what only the panel needs (the key being dragged, the
/// link being made, the selection last seen). It dereferences to [`TimelineState`], so the window
/// calls `tick`, `update`, `model_matrix`... on it directly.
pub struct TimelineUi {
    pub s: TimelineState,
    /// The key being dragged on the dope sheet: its track and time.
    drag_key: Option<(String, f64)>,
    link_source: Option<String>,
    link_scale: f64,
    link_offset: f64,
    seen_selection: Option<Anchor>,
    /// The tab of the side pane (selection, sequence, tools) and what the layers are filtered by.
    pane_tab: usize,
    layer_filter: String,
    /// The parameter whose formula is being edited, the text of each formula being typed, and what
    /// is wrong with the text last typed.
    formula_open: Option<String>,
    formula_text: std::collections::HashMap<String, String>,
    formula_typo: std::collections::HashMap<String, String>,
    /// The bottom panel: shown fully or folded to its header, the layers opened, the keys selected
    /// and copied, the visible part of the timeline (start in seconds, zoom).
    pub panel_open: bool,
    layers_open: std::collections::BTreeSet<String>,
    /// The groups of parameters unfolded (`model/position`, `model/assembly`...); each parameter of a group has its own row and keys.
    groups_open: std::collections::BTreeSet<String>,
    selected_keys: Vec<(String, f64)>,
    /// Undo and redo of the timeline.
    history: history::History,
    /// The whole timeline panel (header, ruler, layers, tracks) as of the last frame: the keyboard shortcuts of the keys work over all of it.
    panel_rect: Option<egui::Rect>,
    /// The height the panel starts with (the user resizes it from there).
    pub panel_height: f32,
    /// Cmd+Z / Cmd+Shift+Z undo the timeline wherever the pointer is (off in the editor, which has its own undo).
    pub global_undo_keys: bool,
    /// The key a right click landed on (its row's lead path and time), for the menu that stays open after the click.
    menu_key: Option<(String, f64)>,
    clipboard: Vec<(String, f64, f64, tessera_timeline::Easing)>,
    view_start: f64,
    zoom: f64,
    /// The parameter whose formula has its window open.
    formula_dialog: Option<String>,
    /// A change of mode (object, to orbit) waiting for the confirmation of the conversion of its keys.
    motion_confirm: Option<(String, bool)>,
    /// A cleaning of the animation waiting for its confirmation.
    cleanup_confirm: Option<Cleanup>,
    /// The cut selected in the cuts row (its time), the one being dragged, and the one under the right-click menu
    /// (the time of the click and the cut there, if any).
    selected_cut: Option<f64>,
    drag_cut: Option<f64>,
    cut_menu: Option<(f64, Option<f64>)>,
    /// The cut (its time) whose transition card is open.
    pub transition_open: Option<f64>,
    /// The export window of the sequence: open, and what it was told.
    export: ExportUi,
    /// The rectangle being dragged to select keys, and where each key was drawn this frame.
    marquee: Option<(egui::Pos2, egui::Pos2)>,
    marquee_done: bool,
    key_hits: Vec<(String, f64, egui::Pos2)>,
    /// The paths of each row, by its first path (what a selected key stands for).
    row_paths: std::collections::HashMap<String, Vec<String>>,
}

impl Default for TimelineUi {
    fn default() -> Self {
        let mut state = TimelineState::default();
        state.shots_dir = crate::config::shots_dir();
        TimelineUi { s: state, drag_key: None, link_source: None, link_scale: 1.0, link_offset: 0.0, seen_selection: None, pane_tab: 0, layer_filter: String::new(), formula_open: None, formula_text: Default::default(), formula_typo: Default::default(), panel_open: true, layers_open: Default::default(), groups_open: Default::default(), selected_keys: Vec::new(), history: Default::default(), global_undo_keys: false, panel_rect: None, panel_height: 300.0, menu_key: None, clipboard: Vec::new(), view_start: 0.0, zoom: 1.0, formula_dialog: None, motion_confirm: None, cleanup_confirm: None, selected_cut: None, drag_cut: None, cut_menu: None, transition_open: None, export: ExportUi::default(), marquee: None, marquee_done: false, key_hits: Vec::new(), row_paths: Default::default() }
    }
}

mod history;
mod panel;
mod transition;
mod player;

impl TimelineUi {
    /// Opens the layer of `object` in the bottom panel (for captures and tests).
    pub fn open_layer(&mut self, object: &str) {
        self.layers_open.insert(object.to_string());
    }

    /// Opens the export window of pictures and videos.
    pub fn open_export(&mut self) {
        self.export.open = true;
        #[cfg(not(target_arch = "wasm32"))]
        {
            // the preference may have changed since the studio opened
            self.s.shots_dir = crate::config::shots_dir();
            self.export.ffmpeg = crate::platform::has_ffmpeg();
        }
    }

    /// Unfolds a group of parameters (`model/position`, `model/assembly`) in its layer (for captures and tests).
    pub fn open_group(&mut self, id: &str) {
        self.groups_open.insert(id.to_string());
    }

    /// Opens the formula of `path` with `text` typed in (for captures and tests).
    pub fn open_formula(&mut self, path: &str, text: &str) {
        self.formula_text.insert(path.to_string(), text.to_string());
        self.formula_open = Some(path.to_string());
        if let Err(e) = self.s.tl.set_formula(path, text) {
            self.formula_typo.insert(path.to_string(), e);
        }
    }
}

impl Deref for TimelineUi {
    type Target = TimelineState;
    fn deref(&self) -> &TimelineState {
        &self.s
    }
}

impl DerefMut for TimelineUi {
    fn deref_mut(&mut self) -> &mut TimelineState {
        &mut self.s
    }
}

/// A message as text in the current language.
pub fn msg_text(m: &Msg) -> String {
    if m.is_empty() {
        return String::new();
    }
    let args: Vec<&str> = m.args.iter().map(String::as_str).collect();
    ta(m.key, &args)
}

/// Renders a few frames of the sequence if one is running (see `TimelineState::run_job`), saving
/// the images to files.
#[allow(clippy::too_many_arguments)]
impl TimelineUi {
    /// A sequence whose images are all rendered: when a video was asked for, hands them to `ffmpeg` (the images were in a
    /// temporary folder and go once the video is made). Called every frame by the window (the job itself runs in the
    /// player's frame), and by `run_job`.
    /// Asks for the sequence to be rendered as a video at `file`: the images go to a temporary folder, `ffmpeg` makes the
    /// video once they are all there (see [`TimelineUi::poll_finished`]), and the images are removed.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_video(&mut self, file: &str) {
        self.s.export_dir = Some(std::env::temp_dir().join(format!("tessera-sequence-{}", std::process::id())).display().to_string());
        self.export.video_out = Some(file.to_string());
        self.s.request_render();
    }

    /// What the exported videos say of the model (metadata tags: `title`, `artist`, `copyright`).
    pub fn set_credits(&mut self, credits: Vec<(String, String)>) {
        self.export.credits = credits;
    }

    pub fn poll_finished(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(job) = self.s.finished.take() {
            if let Some(out) = self.export.video_out.take() {
                self.s.status = match crate::platform::encode_video_to(&job.dir, &job.stem, job.fps, &out, true, Some(self.export.quality.crf()), &[self.export.credits.clone(), std::mem::take(&mut self.export.extra)].concat()) {
                    Ok(path) => {
                        self.export.written = Some((path.clone(), job.dir.clone()));
                        Msg::new("timeline.video", &[&path])
                    }
                    Err(_) => {
                        let _ = std::fs::remove_dir_all(&job.dir);
                        Msg::new("timeline.video_no_ffmpeg_only", &[&out])
                    }
                };
            }
        }
    }

    pub fn run_job(
        &mut self,
        shots: &ShotUi,
        stage: &StageUi,
        renderer: &mut Renderer,
        scenes: &[&Scene],
        backdrop: Option<tessera_render::Backdrop>,
        ctx: &ModelContext,
        model: &str,
        background: [f64; 3],
    ) -> bool {
        let more = self.s.run_job(shots, stage, renderer, scenes, backdrop, ctx, model, background, &mut |path, bytes| crate::platform::save_bytes(path, bytes).map(|_| ()));
        self.poll_finished();
        more
    }
}

fn easing_key(e: Easing) -> &'static str {
    match e {
        Easing::Linear => "easing.linear",
        Easing::Smooth => "easing.smooth",
        Easing::In => "easing.in",
        Easing::Out => "easing.out",
        Easing::InOut => "easing.inout",
        Easing::SineInOut => "easing.sine",
        Easing::CubicIn => "easing.cubic_in",
        Easing::CubicOut => "easing.cubic_out",
        Easing::ExpoInOut => "easing.expo",
        Easing::BackOut => "easing.back",
        Easing::ElasticOut => "easing.elastic",
        Easing::BounceOut => "easing.bounce",
        Easing::Step => "easing.step",
        Easing::Bezier { .. } => "easing.bezier",
    }
}

/// An easing chooser: the named ones, and a Bézier curve with its four numbers. Returns whether it changed.
fn easing_picker(ui: &mut egui::Ui, id: &str, easing: &mut Easing) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id).selected_text(t(easing_key(*easing))).show_ui(ui, |ui| {
        for e in Easing::ALL {
            changed |= ui.selectable_value(easing, e, t(easing_key(e))).changed();
        }
        if ui.selectable_label(matches!(easing, Easing::Bezier { .. }), t("easing.bezier")).clicked() && !matches!(easing, Easing::Bezier { .. }) {
            *easing = Easing::bezier();
            changed = true;
        }
    });
    if let Easing::Bezier { x1, y1, x2, y2 } = easing {
        ui.horizontal(|ui| {
            for (name, v, range) in [("x1", x1, 0.0..=1.0), ("y1", y1, -1.0..=2.0), ("x2", x2, 0.0..=1.0), ("y2", y2, -1.0..=2.0)] {
                ui.label(name);
                changed |= ui.add(egui::DragValue::new(v).speed(0.01).range(range).max_decimals(2)).changed();
            }
        });
    }
    changed
}






/// The path prefix of what an anchor belongs to (`lights/key`, `cameras/cam1`).
fn object_of(stage: &StageUi, shots: &ShotUi, a: Anchor) -> Option<String> {
    match a {
        Anchor::Light(h) => stage.state.lighting.get(h.light()).map(|l| format!("lights/{}", l.id)),
        Anchor::Camera(h) => shots.cameras.get(h.camera()).map(|c| format!("cameras/{}", c.id)),
        Anchor::Poi(i) => stage.state.pois.get(i).map(|p| format!("pois/{}", p.id)),
    }
}

/// The cleanings the animation tools offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cleanup {
    /// Keys that change nothing, and constant tracks.
    Keys,
    /// Tracks of cameras nobody looks through, and of the idle position / orbit family.
    Unused,
}

/// How much the video is compressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Quality {
    Light,
    #[default]
    Normal,
    High,
}

impl Quality {
    /// The constant rate factor given to `ffmpeg`: the lower, the finer.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn crf(self) -> u32 {
        match self {
            Quality::Light => 28,
            Quality::Normal => 23,
            Quality::High => 18,
        }
    }

    /// About how many bytes a video of `frames` images of `w` × `h` takes.
    pub fn weight(self, frames: usize, (w, h): (u32, u32)) -> u64 {
        let bits_per_pixel = match self {
            Quality::Light => 0.025,
            Quality::Normal => 0.05,
            Quality::High => 0.1,
        };
        (frames as f64 * f64::from(w) * f64::from(h) * bits_per_pixel / 8.0) as u64
    }
}

/// What the export window holds.
#[derive(Debug, Clone, Default)]
pub(crate) struct ExportUi {
    pub open: bool,
    /// One picture, of a camera or a composition (else the sequence).
    pub image: bool,
    /// A video (else numbered PNG images).
    pub video: bool,
    /// What the picture is of.
    pub source: Option<tessera_player::shots::CaptureRequest>,
    pub quality: Quality,
    /// The video being encoded or just written, and the folder of its images (which goes when `ffmpeg` is done).
    pub written: Option<(String, String)>,
    /// The folder of the images (empty: the default one) or the file of the video (empty: the default one).
    pub images_dir: String,
    pub video_file: String,
    /// Whether `ffmpeg` was found when the window opened.
    pub ffmpeg: bool,
    /// The video file of the job running, taken when its images are done.
    pub video_out: Option<String>,
    /// What the video says of the model, as metadata tags (`title`, `artist`, `copyright`).
    pub credits: Vec<(String, String)>,
    /// The tags the window adds when a video starts: the editor (`author`) and the decorator (`composer`).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub extra: Vec<(String, String)>,
}
