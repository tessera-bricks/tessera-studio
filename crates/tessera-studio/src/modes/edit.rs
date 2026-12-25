//! Model editor window.
//!
//!   tessera-studio edit [model.ldr] [--ldraw DIR]
//!   tessera-studio edit [model.ldr] --demo --shot out.png [--size WxH]   (scripted, offscreen)
//!
//! Left click selects and drags a part (it snaps to the stud lattice and falls onto its support),
//! Cmd/Ctrl + click adds a part to the selection or takes it out, and dragging moves them all.
//! H hides the selection, Shift + H the rest, Alt + H shows all.
//! Alt + drag on a part takes a copy of it. Dragging on nothing (or Alt + drag there) orbits, right or middle drag pans, wheel zooms.
//! R rotates, Delete removes, Ctrl+D duplicates, Ctrl+C / X / V copy, cut and paste, Ctrl+Z /
//! Ctrl+Shift+Z undo and redo, Ctrl+S saves, PageUp / PageDown lift or lower the selection by one
//! plate (so do Alt + up / down arrows; the arrows alone move it on the ground), F frames the selection (Shift + F, or nothing selected: the model).

mod layout;
mod stock;
mod files;
mod versions;
mod outline;
mod checks;
mod align;
mod apply;
mod window;
mod holes;
mod cli;
use layout::draw;
use window::{arrow_sign, draw_threading};
pub use cli::run;
#[cfg(target_arch = "wasm32")]
pub(crate) use cli::web_data;

use crate::gpu::{AppEvent, Win};
use crate::host::{self, Flow, Mode};
use crate::shell::ModeId;
use crate::library::{find_ldraw, list_parts, opt, LibSource, WebLib};
#[cfg(target_arch = "wasm32")]
use crate::library::WebStart;
use crate::i18n::{t, ta, tn};
use crate::modes::view::BACKGROUND;
use crate::workspace::Mouth;
use crate::workspace::Workspace;
use panels::{Crumbs, EditorView, LevelEntry, PanelState, Props, Row, Tool};
use tessera_core::edit::PLATE_HEIGHT;
use tessera_core::math::Mat;
use tessera_core::{normalize_file_name, parse_ldconfig, try_load, Placed, ColorTable, DirSource, Document, FileResolver, GeometryBuilder};
#[cfg(target_arch = "wasm32")]
use tessera_core::MemSource;
#[cfg(not(target_arch = "wasm32"))]
use tessera_render::headless_device;
use tessera_render::{Camera, Renderer, Scene, View, Outline};
use glam::Vec3;
use std::path::{Path, PathBuf};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::EventLoopProxy;
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};

mod chip;
mod palette;
mod panels;
mod parts;
pub(crate) mod thumbs;

// ---------------------------------------------------------------- panels

/// What is left to do once a system panel has answered.
type Then = Box<dyn FnOnce(&mut Data) + Send>;

#[derive(Debug, Clone, PartialEq)]
enum Action {
    /// The unsaved work of an earlier run: take it, or set it aside.
    TakeDraft,
    IgnoreDraft,
    /// Looks at the draft beside the model (true), or goes back to the model (false).
    CompareDraft(bool),
    /// Frames the n-th part of the list of differences in both views, and marks it.
    FocusPiece(usize),
    /// Lines the selection up on one side (axis 0 = X, 2 = Z).
    Align { axis: usize, to: tessera_core::align::Align },
    /// Spreads the selection so the gaps along the axis are equal.
    Distribute(usize),
    /// Every selected part takes the orientation of the primary one.
    MatchOrientation,
    Add(String),
    /// Takes a part from the library in hand: it follows the pointer as a ghost until a click puts it down.
    Hold(String),
    SetColor(i32),
    /// Opens the colour panel.
    OpenPalette,
    /// The swatch of a tree line: selects the part and shows the colours it exists in (the part, the line to select).
    PickPartColor(String, Option<u64>),
    /// The parts that officially exist in one colour only take it (elements.csv).
    FixOfficialColors,
    /// Write a sub-model (by its name) to a file of its own, with the sub-models it places (desktop).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    ExportFile(String),
    /// Write the quality report to a file (chosen in a dialog; its extension gives the format).
    ExportQuality,
    /// Write the parts of the model as a list in one of the formats of [`tessera_core::stock_import::ExportFormat::ALL`] (desktop).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    ExportParts(usize),
    /// Every line of the file in the first colour takes the second.
    ReplaceColor(i32, i32, bool),
    Undo,
    Redo,
    Save,
    SaveAs,
    /// Give sub-model `n` of the file another name.
    Rename(usize, String),
    Delete,
    Rotate,
    Duplicate,
    /// ⌘G: the selected lines become a sub-model.
    Group,
    Copy,
    Cut,
    Paste,
    /// End the build step right after the selection.
    StepEnd,
    /// Browser only: choose a file to edit.
    Open,
    /// Edit another file of the MPD (a sub-model).
    SetFile(usize),
    /// Edit what a group holds, in place (a double click on it).
    Enter(u64),
    /// Edit the part a line places, in the part editor (a double click on it). Desktop only.
    OpenPart(u64),
    /// Back up to level `n` of the breadcrumb (0: the first).
    GoUp(usize),
    /// The breadcrumb level `n` is swapped for another file of that depth (opened, or entered from the level above).
    OpenLevel(usize, usize),
    /// Take the line of the stock in hand.
    Take(usize),
    ImportStock,
    /// Put the finished model over the origin, on the floor.
    Recenter,
    Straighten,
    /// A field gesture starts or goes on (one undo step for all of it), and ends, or is cancelled.
    LiveBegin,
    LiveEnd { cancel: bool },
    GroupOrigin,
    CleanCoordinates,
    TakeReference,
    ToggleAxes,
    SetBase(crate::workspace::Base),
    /// Move the selection along one axis of the frame positions are counted in.
    Shift { axis: usize, value: f64 },
    DropToFloor,
    /// Take out the sub-models placed nowhere.
    RemoveUnused,
    /// Write the header typed in the panel into the file being edited.
    ApplyHeader(tessera_core::Header),
    /// Applies the header typed, then fills the empty fields of the other model files from it.
    PropagateHeader(tessera_core::Header),
    /// The debugger looks the document over again.
    Analyze,
    /// Apply the fix of issue `n`, or of all that have one.
    FixIssue(usize),
    FixAll,
    /// Show the text of issue `n`.
    PickIssue(usize),
    /// Take line `line` of file `file` out of the source, or put back the one taken out (`n`th).
    DeleteLine { file: usize, line: usize, text: String },
    RestoreLine(usize),
    /// Go to the part (or the file) issue `n` is about.
    GoToIssue(usize),
    /// Apply the fixes of the ticked problems.
    FixChecked(Vec<panels::IssueKey>),
    /// Select the lines of a part (its first group that has some).
    SelectPart(String),
    /// Hide everything but the selection.
    HideOthers,
    /// Every sub-model of the tree unfolded, or folded.
    FoldAll(bool),
    /// The File panel: another of its tabs, another file, a problem to see on its line.
    FileTab(panels::FileTab),
    ShowFile(usize),
    ShowProblem(usize),
    /// Write what is left to place of the stock as a list, in format `n`.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    ExportMissing(usize),
    /// Keep the model as it is, under this name.
    MarkVersion(String),
    /// Look at the differences with a version, go back to it, write it to a file of its own.
    PickVersion(u64),
    RestoreVersion(u64),
    ExportVersion(u64),
    /// Select every line of the file in this colour.
    SelectColor(i32),
    /// Lock the selected lines.
    LockSelected,
    /// The name of the sub-model `name` is edited (the field of the top bar).
    RenameStart(String),
    ShowAll,
    /// Open the first selected part in the part editor.
    OpenSelected,
    /// Write a folder with a copy of the part and a report, for the LDraw Parts Tracker.
    PrepareSubmission(String),
    /// Move the selected part out of what it runs into in another group.
    ClearClash,
    /// Open the group of a line and select it.
    GoToLine { file: usize, id: u64 },
    /// Take out one of them.
    RemoveFile(usize),
    /// Place a sub-model of the list in the file being edited.
    PlaceFile(usize),
    /// Copy the group of a line: linked or not, mirrored or not.
    CopyGroup { id: u64, linked: bool, mirrored: bool },
    /// Select these lines (a ⇧ click in the tree).
    SelectRange(Vec<u64>),
    /// Build step `n` (`None`: all shown, new parts at the end).
    ChooseStep(Option<u32>),
    NewStep,
    RemoveStep,
    /// Move the selection into the step being built.
    /// The selected parts go into this step.
    StepHere(u32),
    /// Build line `i` of the stock with another part (`None`: its own again).
    Link(usize, Option<String>),
    /// Link every line [`Stock::suggest_links`] is sure about.
    LinkSuggested,
    /// Wait for the part to link to line `i`.
    LinkPick(usize),
    /// Take the part of line `i` from a file.
    LinkFile(usize),
    /// Take the parts of all the lines without one from a model.
    FindParts,
    Favorite(String),
    /// Wait for the part that replaces the selected ones (or stop waiting).
    Replacing(bool),
    Tool(Tool),
    /// The step of a move, in LDU, and the angle of a turn, in degrees.
    Grid(f64),
    Angle(f64),
    Hide,
    GhostRest(bool),
    /// Frame the selection (or the model).
    Frame,
    SelectLine { id: u64, add: bool },
    ViewUnofficial(tessera_studio_ui::tree::UnofficialView),
    ToggleHidden(u64),
    ToggleLocked(u64),
    /// Open or close a sub-model of the tree.
    Fold(u64),
    /// Set one coordinate of the primary line; the rest of the selection follows.
    SetPosition { axis: usize, value: f64 },
    SetAngles([f64; 3]),
    Turn { axis: usize, degrees: f64 },
}

struct Panels<'a> {
    crumbs: Option<Crumbs>,
    /// How many differences with the draft each file has (while comparing); empty otherwise.
    file_diffs: Vec<usize>,
    parts_panel: &'a mut parts::PartsPanel,
    thumbs: &'a mut thumbs::Thumbs,
    /// The menus and mode selector (None in offscreen captures).
    shell: Option<&'a mut crate::shell::Shell>,
    /// The Save-as window (None in offscreen captures).
    save: Option<&'a mut tessera_studio_ui::archive_ui::ArchiveUi>,
    title: String,
    palette: &'a [(String, String)],
    /// Lower-case "name description" per palette entry, for searching.
    haystack: &'a [String],
    colors: &'a [(i32, String, u32)],
    filter: &'a mut String,
    color: &'a mut i32,
    /// Refuse placements that would put a part inside another.
    avoid: &'a mut bool,
    /// Moved parts fall onto what is under them.
    gravity: &'a mut bool,
    /// How many other parts the selection overlaps (only counted when blocking is off).
    overlap: usize,
    /// What the tool bar, the tree, the properties and the steps show.
    editor: EditorView,
    state: &'a mut PanelState,
    /// How many lines are selected and how many are hidden.
    selected: usize,
    hidden: usize,
    parts: usize,
    /// The files of the MPD (empty names shown as the main model), the one being edited, and how many
    /// copies of it the model holds (editing it changes them all).
    files: Vec<String>,
    /// The sub-models placed nowhere in the model.
    unplaced: Vec<usize>,
    /// Those that can be placed in the file being edited.
    placeable: Vec<usize>,
    active_file: usize,
    copies: usize,
    can_undo: bool,
    can_redo: bool,
    status: &'a str,
    /// Sky, ground and lights.
    stage: &'a mut crate::stage_panel::StageUi,
    gizmo_view: Option<crate::light_gizmos::GizmoView>,
    /// The box of the model (renderer space), for its bounding box and dimensions.
    bounds: Option<(glam::Vec3, glam::Vec3)>,
    /// A pin or axle is caught by holes it fits (the Technic connections).
    snap: &'a mut bool,
    guides: &'a mut bool,
    /// The holes that can take the pin or axle being dragged.
    threading: ThreadOverlay,
    /// The travel of the drag under way and where to write it (points).
    readout: Option<(String, [f32; 2])>,
    /// Space is held: the cursor over the view says that a drag slides it.
    hand: bool,
    /// The gizmo of the selected part: where it is (world) and its state.
    part_gizmo: Option<(glam::Vec3, &'a crate::part_gizmo::PartGizmo)>,
    /// The movable panels.
    dock: &'a mut crate::dock::Dock,
    /// The shooting cameras.
    shots: &'a mut crate::shots::ShotUi,
    /// The animation.
    timeline: &'a mut crate::timeline_ui::TimelineUi,
    /// The View chip of the 3D area.
    view: &'a mut crate::view_menu::ViewMenu,
    /// Unsaved work of an earlier run, waiting for an answer.
    draft: Option<&'a crate::recovery::Draft>,
    /// Looking at the draft: the two views and what differs, nothing else.
    comparing: bool,
    changes: &'a (Vec<crate::recovery::PieceChange>, usize),
    focus: Option<usize>,
    /// Where the part chosen in the list of differences is drawn (its line's position, through the frame).
    focus_world: Option<[f64; 3]>,
    dates: &'a (String, String),
}

pub(crate) fn color32(v: u32) -> egui::Color32 {
    egui::Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

// ---------------------------------------------------------------- shared state

pub(crate) struct Data {
    ws: Workspace,
    /// The line whose part is to be opened in the part editor, taken by the window.
    asked_part: Option<u64>,
    /// Browser: the library lives in memory and is fetched on demand.
    web: Option<WebLib>,
    /// Sky, ground and lights (the "Setting and lighting" panel).
    stage: crate::stage_panel::StageUi,
    dock: crate::dock::Dock,
    shots: crate::shots::ShotUi,
    view: crate::view_menu::ViewMenu,
    timeline: crate::timeline_ui::TimelineUi,
    /// The arrows and rings of the selected part.
    part_gizmo: crate::part_gizmo::PartGizmo,
    /// Look for library files the model still needs (after opening, or after files arrived).
    check_missing: bool,
    /// The reference part alone, to outline it.
    reference_scene: Option<Scene>,
    /// An action waiting for library files (adding a part whose file is not here yet).
    pending: Option<Action>,
    /// Files to fetch, asked for by the last action (the window starts the fetch).
    to_fetch: Vec<String>,
    palette: Vec<(String, String)>,
    haystack: Vec<String>,
    /// Desktop: the parts list is read from the library folder on a thread (about 25 000 files: seconds), then replaces `palette`.
    palette_job: Option<std::sync::mpsc::Receiver<Vec<(String, String)>>>,
    colors: Vec<(i32, String, u32)>,
    filter: String,
    color: i32,
    parts_panel: parts::PartsPanel,
    thumbs: thumbs::Thumbs,
    align: align::AlignState,
    /// What the live « Décaler » gesture has moved so far, per axis.
    live_shift: [f64; 3],
    /// The axes at the origin are drawn.
    axes: bool,
    /// What the position fields are counted from.
    base: crate::workspace::Base,
    tool: Tool,
    /// The angle of a turn, in degrees.
    angle: f64,
    /// Where the pointer was over the model when ⌘V was pressed (LDraw axes): the paste goes there.
    paste_point: Option<[f64; 3]>,
    panels: PanelState,
    /// Sub-model lines opened in the tree.
    unfolded: std::collections::HashSet<u64>,
    descriptions: std::collections::HashMap<String, String>,
    /// Where each part the model uses comes from (library parts only: read once).
    origins: std::collections::HashMap<String, tessera_core::PartOrigin>,
    /// The part the Add tool places: the last one taken from the palette.
    last_part: Option<String>,
    /// The part in hand (taken from the library), until put down or let go.
    hold: Option<String>,
    /// A panel asked to frame the selection.
    want_frame: bool,
    path: Option<PathBuf>,
    saved: String,
    #[cfg(not(target_arch = "wasm32"))]
    kept: crate::recovery::Kept,
    /// Unsaved work of an earlier run, not yet taken nor ignored.
    draft: Option<crate::recovery::Draft>,
    /// The draft is being looked at, beside the model: nothing can be changed.
    comparing: bool,
    /// The part of the list being looked at, and the camera still has to go there.
    focus: Option<usize>,
    focus_camera: bool,
    /// The outline of the part has to be built again (it was just chosen).
    focus_scenes: bool,
    /// How far the camera was before the first part was framed: the zoom goes from there.
    focus_distance: Option<f32>,
    /// The dates written on the two views of the comparison: the saved model's, the draft's.
    dates: (String, String),
    /// The parts that differ in the draft, and how many other lines do (worked out when the comparison opens).
    changes: (Vec<crate::recovery::PieceChange>, usize),
    /// The `.tsra` the model is saved into; `path` is then the copy worked on.
    archive: Option<PathBuf>,
    /// In the browser: the archive the page opened, which File > Save downloads again with the model as it is now.
    #[cfg(target_arch = "wasm32")]
    web_doc: Option<crate::web_doc::WebDoc>,
    /// The window is to ask where to save.
    ask_save: bool,
    /// The staging, cameras and animation the viewer holds for this document: what an archive saved from here carries.
    #[cfg(not(target_arch = "wasm32"))]
    live_composition: Option<tessera_player::archive::Archive>,
    /// The folder « Browse… » answered with.
    #[cfg(not(target_arch = "wasm32"))]
    picked_folder: Option<PathBuf>,
    /// The parts last chosen in « Save as ».
    #[cfg(not(target_arch = "wasm32"))]
    include: Option<tessera_player::archive::Include>,
    /// The system panel waited for, and what to do with its answer.
    asked: tessera_studio_ui::sysdialog::Ask<Then>,
    status: String,
    /// Where new parts are dropped: the point the camera looks at (renderer space, Y up).
    camera_target: Vec3,
}

pub(crate) fn color_list(table: &ColorTable) -> Vec<(i32, String, u32)> {
    let mut v: Vec<_> = table.values().filter(|c| c.alpha >= 1.0).map(|c| (c.code, c.name.clone(), c.value)).collect();
    v.sort();
    v
}

/// Every colour of the table, transparent and patterned ones included (the Official colours).
fn color_list_all(table: &ColorTable) -> Vec<(i32, String, u32)> {
    let mut v: Vec<_> = table.values().map(|c| (c.code, c.name.clone(), c.value)).collect();
    v.sort();
    v
}

/// What the panels show of the window itself; an offscreen capture has none of it.
#[derive(Default)]
struct Overlays<'a> {
    /// The menus and mode selector.
    shell: Option<&'a mut crate::shell::Shell>,
    save: Option<&'a mut tessera_studio_ui::archive_ui::ArchiveUi>,
    overlap: usize,
    gizmo_view: Option<crate::light_gizmos::GizmoView>,
    bounds: Option<(glam::Vec3, glam::Vec3)>,
    hand: bool,
    readout: Option<(String, [f32; 2])>,
    /// Where the move and rotate handles go.
    gizmo_centre: Option<glam::Vec3>,
    threading: ThreadOverlay,
}

impl Data {
    /// Desktop: reads the library folder and the file.
    pub(crate) fn open(file: Option<&str>, ldraw: &Path) -> Result<Data, String> {
        let colors = parse_ldconfig(&std::fs::read_to_string(ldraw.join("LDConfig.ldr")).map_err(|e| e.to_string())?);
        let (doc, path, saved) = match file {
            Some(f) if Path::new(f).exists() => {
                let text = String::from_utf8_lossy(&std::fs::read(f).map_err(|e| e.to_string())?).into_owned();
                (Document::from_text(&text), Some(PathBuf::from(f)), text)
            }
            Some(f) => (Document::new(), Some(PathBuf::from(f)), String::new()), // a new file
            None => (Document::new(), None, String::new()),
        };
        let mut data = Data::new(colors, LibSource::Dir(DirSource::new(ldraw)), None, Vec::new(), doc, path, saved);
        let (tx, rx) = std::sync::mpsc::channel();
        let dir = ldraw.to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(list_parts(&dir));
        });
        data.palette_job = Some(rx);
        data.poll_settings(true);
        if data.path.as_deref().is_some_and(Path::exists) {
            let text = data.saved.clone();
            data.keep_version(versions::Kind::Opened, "", &text);
        }
        Ok(data)
    }

    /// Looks at the Rebrickable settings (they are edited in another window, so at most every second and a half,
    /// or at once with `force`) and reads the folder again when they changed; the model is analysed again then,
    /// since the official colours are part of the checks.
    fn poll_settings(&mut self, force: bool) {
        if cfg!(test) || cfg!(target_arch = "wasm32") {
            return;
        }
        let now = std::time::Instant::now();
        if !force && self.panels.settings_checked.is_some_and(|t| now.duration_since(t).as_secs_f32() < 1.5) {
            return;
        }
        self.panels.settings_checked = Some(now);
        let s = crate::config::Settings::load();
        let key = (s.rebrickable_dir.clone(), s.rebrickable_moulds);
        if self.panels.elements_key.as_ref() == Some(&key) {
            return;
        }
        let rubber = tessera_core::colors::rubber_bases(&self.ws.colors);
        self.panels.elements = key.0.as_ref().and_then(|d| crate::library::load_rebrickable(d, key.1).ok()).map(|mut r| {
            r.elements.add_equivalents(&rubber);
            std::rc::Rc::new(r.elements)
        });
        self.panels.elements_key = Some(key);
        if self.panels.debug_open || !self.panels.issues.is_empty() {
            self.analyze();
        }
    }

    fn new(colors: ColorTable, source: LibSource, web: Option<WebLib>, palette: Vec<(String, String)>, doc: Document, path: Option<PathBuf>, saved: String) -> Data {
        let builder = GeometryBuilder::new(FileResolver::new(source), colors.clone());
        let haystack = palette.iter().map(|(n, d)| format!("{} {}", n.to_lowercase(), d.to_lowercase())).collect();
        let kinds = Data::color_kinds(&colors);
        let mut d = Data {
            asked_part: None,
            colors: color_list_all(&colors),
            ws: Workspace::new(builder, colors, doc),
            web,
            stage: Default::default(),
            dock: crate::dock::edit_dock().persist("editor"),
            shots: Default::default(),
            view: { let mut v = crate::view_menu::ViewMenu::default(); v.model_edit = true; v },
            timeline: Default::default(),
            part_gizmo: Default::default(),
            check_missing: true,
            reference_scene: None,
            pending: None,
            to_fetch: Vec::new(),
            palette,
            haystack,
            palette_job: None,
            filter: String::new(),
            color: 4,
            // not in tests: they must not read or write the user's favourites
            parts_panel: parts::PartsPanel::load(if cfg!(test) { None } else { crate::config::config_dir().map(|d| d.join("parts.txt")) }),
            thumbs: Default::default(),
            align: Default::default(),
            live_shift: [0.0; 3],
            axes: false,
            base: Default::default(),
            tool: Tool::Move,
            angle: 90.0,
            paste_point: None,
            panels: PanelState { color_kinds: kinds, ..PanelState::default() },
            unfolded: Default::default(),
            descriptions: Default::default(),
            origins: Default::default(),
            last_part: None,
            hold: None,
            want_frame: false,
            path,
            saved,
            #[cfg(not(target_arch = "wasm32"))]
            kept: Default::default(),
            draft: None,
            comparing: false,
            focus: None,
            focus_camera: false,
            focus_scenes: false,
            focus_distance: None,
            dates: Default::default(),
            changes: Default::default(),
            archive: None,
            #[cfg(target_arch = "wasm32")]
            web_doc: None,
            ask_save: false,
            #[cfg(not(target_arch = "wasm32"))]
            live_composition: None,
            #[cfg(not(target_arch = "wasm32"))]
            include: None,
            #[cfg(not(target_arch = "wasm32"))]
            picked_folder: None,
            asked: Default::default(),
            status: String::new(),
            camera_target: Vec3::ZERO,
        };
        // "Modified" means: different from the file as the editor writes it back (`\n` line ends).
        if !d.saved.is_empty() {
            d.saved = d.ws.ed.doc.to_text();
        }
        d.load_stock_beside();
        d
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod mcp;

// ---------------------------------------------------------------- window

enum Drag {
    None,
    /// Turning the view about `pivot`.
    Orbit { pivot: Vec3 },
    Pan,
    /// Moving the selection: where it started, the height of the drag plane and the grab point.
    /// `clicked` is the part pressed: if nothing moves, it alone stays selected.
    Move { starts: Vec<(u64, Mat)>, clicked: u64, plane_y: f64, p0: [f64; 3], moved: bool },
    /// An arrow or a ring of the selection's gizmo: the parts and where they were at the start.
    PartGizmo { starts: Vec<(u64, Mat)>, moved: bool },
    /// A part on a pin, an axle or a ball: the drag swings it about that pivot, with what is attached to it.
    Swing { swing: crate::workspace::Swing, moved: bool },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Copying {
    No,
    /// The button is down on a part with Alt: the copy is made once the pointer travels.
    Wanted,
    Made,
}

/// The drag of a pin or an axle: the holes it fits, the one that has caught it, and how.
struct Catching {
    mouths: Vec<Mouth>,
    /// How far along the axle that has caught the part the pointer is.
    along: f64,
    /// For each mouth, the lines already in that hole (never for a side of a pin).
    filled: Vec<Vec<u64>>,
    /// Where the part was grabbed (in the file's frame): what is held there goes in first, the
    /// shaft of a pin and axle, or the hole nearest to it of a part going onto a pin.
    grab: [f64; 3],
    /// What the bubble by the cursor says while a hole holds the part.
    label: String,
    caught: Option<usize>,
    /// Which end of which shaft goes in (T), and the turn about the hole's axis (R).
    choice: usize,
    turn: i32,
    /// A hole picked by its mark (a digit or a letter): the mouth facing the camera and where the
    /// pointer was; it holds the part until the pointer has gone somewhere else.
    forced: Option<(usize, [f32; 2])>,
    /// Alt: the part goes in by the other face of the hole.
    swap: bool,
    /// The arrows: LDU further in (negative: out) than where the shaft is caught.
    deeper: f64,
}

/// What the help for threading draws, in physical pixels.
#[derive(Default)]
struct ThreadOverlay {
    /// The outline of each hole that can take the part, whether it has caught it, and whether
    /// something is in it already.
    rings: Vec<(Vec<[f32; 2]>, bool, bool)>,
    /// The pins and axles that can take the part, end to end, and whether it is on them.
    shafts: Vec<([f32; 2], [f32; 2], bool)>,
    /// The axis of the hole that has caught it.
    axis: Option<([f32; 2], [f32; 2])>,
    /// The alignment lines of a drag, end to end.
    guides: Vec<([f32; 2], [f32; 2])>,
    /// The align tool, the origin axes and the reference: a point, or a line, and its colour.
    marks: Vec<(Vec<[f32; 2]>, u8)>,
    labels: Vec<([f32; 2], String)>,
    /// The other face of the hole that has caught the part, seen through the part.
    far_rings: Vec<Vec<[f32; 2]>>,
    /// The marks of the holes of the part under the pointer: where, which, and whether the hole has
    /// caught the part.
    flags: Vec<([f32; 2], String, bool)>,
    /// The pivot of the selected part, on screen.
    pivot: Option<[f32; 2]>,
    /// The other places it could turn about, on screen: a click takes one.
    pivot_options: Vec<[f32; 2]>,
}

/// How close (points) the cursor must be to a hole for it to catch, and for it to light up.
const CATCH: f32 = 40.0;
const LIT: f32 = 220.0;
/// How near the pointer (points) a part must be for its holes to show their marks.
const MARKED: f32 = 260.0;
/// How far the pointer may wander (points) from where a mark was pressed before the hole lets go.
const FORCED: f32 = 30.0;

struct Live {
    /// The camera and view rectangle for the light icons (from the last frame).
    gizmo_view: Option<crate::light_gizmos::GizmoView>,
    /// The box of the model as of the last frame, and of the content it is measured from (LDraw's world as drawn).
    bounds: Option<(glam::Vec3, glam::Vec3)>,
    content: Option<([f64; 3], [f64; 3])>,
    /// The plane of the placement grid.
    grid: Option<crate::workspace::GridFrame>,
    /// The model's size and place as of the last frame (for the split screen's cameras).
    split_ctx: Option<tessera_stage::ModelContext>,
    /// A composition or a transition to draw instead of the view camera this frame.
    picture: Option<tessera_player::frame::Picture>,
    /// The view is cut in two halves (the comparison): the cursor is read in the half it is over.
    halved: bool,
    /// The camera as of the last frame, for the tutorials (did the view move?).
    tutorial_cam: Option<[f32; 6]>,
    /// The line of the part in hand, once it follows the pointer in the view.
    carry_id: Option<u64>,
    /// The chosen part of the list of differences, as the saved model has it and as the draft has it: they are outlined.
    focus_cur: Option<Scene>,
    focus_draft: Option<Scene>,
    /// The draft, drawn in the right half while it is compared.
    draft_scene: Option<Scene>,
    /// The file of the document the draft scene shows.
    draft_for: Option<usize>,
    scene: Scene,
    sel: Scene,
    primary: Scene,
    camera: Camera,
    view_rect: [f32; 4],
    cursor: PhysicalPosition<f64>,
    drag: Drag,
    /// Where the left button went down, while it can still be a click; whether it was on nothing.
    press: Option<(PhysicalPosition<f64>, bool)>,
    /// The part pressed that was not selected: a click selects it, a drag only turns the view.
    to_select: Option<u64>,
    /// Space is held: a left drag slides the view and touches no part.
    space: bool,
    /// The last click (egui time, place): two close ones make a double-click, which aims the camera.
    last_click: Option<(f64, PhysicalPosition<f64>)>,
    /// How far the drag under way has taken the selection, to show by the cursor.
    readout: Option<String>,
    /// A pin or an axle is being dragged: the holes that can catch it.
    catching: Option<Catching>,
    /// An Alt + drag of a part: whether its copy is still to be made, or has been.
    copying: Copying,
    mods: ModifiersState,
    refit: bool,
    /// How far from the eye what a pan was started on is: the view slides at the pace of that.
    pan_depth: f32,
    /// Where the selected part turns about, when it sits on a pin, an axle or a ball (file frame).
    pivot: Option<[f64; 3]>,
    /// Every place it could turn about (file frame), the one in use included.
    pivot_options: Vec<[f64; 3]>,
    /// Frame the selection on the next frame, keeping the angle of the view.
    frame_selection: bool,
    /// Which scenes must be rebuilt before the next frame.
    stale_all: bool,
    stale_sel: bool,
}

/// The model editor as a mode of the studio window.
pub struct EditMode {
    proxy: EventLoopProxy<AppEvent>,
    /// Browser: library files are being fetched (do not ask twice).
    fetching: bool,
    /// The first picture was built before the library arrived: frame the camera on the next one.
    refit_after_build: bool,
    data: Data,
    live: Live,
    /// Shared with the other modes: told when the model changes.
    project: Option<crate::project::SharedProject>,
}

/// Ray under the cursor in LDraw space (Y down), as origin and direction.
fn cursor_ray(l: &Live) -> ([f64; 3], [f64; 3]) {
    let [mut x, y, mut w, h] = l.view_rect;
    // two views side by side while comparing: the one under the cursor
    if l.halved {
        w /= 2.0;
        if l.cursor.x as f32 >= x + w {
            x += w;
        }
    }
    let ndc = ((l.cursor.x as f32 - x) / w * 2.0 - 1.0, 1.0 - (l.cursor.y as f32 - y) / h * 2.0);
    let (o, d) = l.camera.ray(ndc, w / h);
    ([o.x as f64, -o.y as f64, -o.z as f64], [d.x as f64, -d.y as f64, -d.z as f64])
}

fn inside(rect: [f32; 4], p: PhysicalPosition<f64>) -> bool {
    let [x, y, w, h] = rect;
    let (px, py) = (p.x as f32, p.y as f32);
    px >= x && px < x + w && py >= y && py < y + h
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn norm3(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// The selected line, when it is alone, threaded in a hole and the help for connections is on.
fn threaded_selection(d: &mut Data) -> Option<u64> {
    let &[id] = d.ws.selection() else { return None };
    (d.ws.snap_connections && d.ws.threaded(id).is_some()).then_some(id)
}

/// The selected line, when it is alone and sits on a pin or an axle by its holes.
fn pinned_selection(d: &mut Data) -> Option<u64> {
    let &[id] = d.ws.selection() else { return None };
    (d.ws.snap_connections && d.ws.pivot_pin(id).is_some()).then_some(id)
}

/// What an arrow does to the threaded line selected: which line, and +1 (further in) or -1. The
/// arrows move it as it is seen: left and right along a pin lying across, all four along an
/// upright one (up and right: upward).
fn slide_way(d: &mut Data, yaw: f32, arrow: NamedKey) -> Option<(u64, f64)> {
    let id = threaded_selection(d)?;
    let t = d.ws.threaded(id)?;
    let axis = (d.ws.drawn(add3(t.mouth.at, t.mouth.inward)) - d.ws.drawn(t.mouth.at)).normalize_or_zero();
    let toward = if matches!(arrow, NamedKey::ArrowRight | NamedKey::ArrowUp) { 1.0 } else { -1.0 };
    Some((id, toward * f64::from(arrow_sign(axis, yaw, matches!(arrow, NamedKey::ArrowUp | NamedKey::ArrowDown))?)))
}

/// The holes that can catch what is dragged: lines with a pin or an axle (or holes, onto pins),
/// one or several moving together.
fn catching_for(d: &mut Data, starts: &[(u64, Mat)], grab: [f64; 3]) -> Option<Catching> {
    if starts.is_empty() || !d.ws.snap_connections {
        return None;
    }
    let ids: Vec<u64> = starts.iter().map(|s| s.0).collect();
    let mouths = d.ws.mouths_for_all(starts);
    let grab = d.ws.to_file(grab);
    // the holes (not the pins and axles) ask what already fills them, all in one pass
    let holes: Vec<&Mouth> = mouths.iter().filter(|m| !onto(m) && !ball(m)).collect();
    let mut found = d.ws.occupants_of_each(&ids, &holes).into_iter();
    let filled = mouths.iter().map(|m| if onto(m) || ball(m) { Vec::new() } else { found.next().unwrap_or_default() }).collect();
    (!mouths.is_empty()).then(|| Catching { mouths, along: 0.0, filled, grab, label: String::new(), caught: None, choice: 0, turn: 0, forced: None, swap: false, deeper: 0.0 })
}

/// Whether the mouth is a pin or an axle that takes the holes held, not a hole.
fn onto(m: &Mouth) -> bool {
    matches!(m.kind, tessera_core::connect::ConnectorKind::Pin | tessera_core::connect::ConnectorKind::Axle)
}

/// Whether the mouth is a ball or a socket (caught at its centre, not a hole with two ends).
fn ball(m: &Mouth) -> bool {
    matches!(m.kind, tessera_core::connect::ConnectorKind::Ball | tessera_core::connect::ConnectorKind::BallSocket)
}

/// The mouth at the other end of the same hole (the holes come in pairs, one mouth at each end).
fn partner(mouths: &[Mouth], i: usize) -> Option<usize> {
    let j = i ^ 1;
    let (a, b) = (mouths.get(i)?, mouths.get(j)?);
    (!onto(a) && !onto(b) && !ball(a) && !ball(b) && a.part == b.part && a.kind == b.kind).then_some(j)
}

/// The holes of one part with their marks: for each, the mouth that faces the camera and its mark.
fn hole_marks(d: &Data, gv: &crate::light_gizmos::GizmoView, mouths: &[Mouth], part: u64) -> Vec<(usize, String)> {
    let (mut holes, mut fronts) = (Vec::new(), Vec::new());
    for i in (0..mouths.len()).step_by(2) {
        let Some(j) = partner(mouths, i) else { continue };
        if mouths[i].part != part {
            continue;
        }
        let seen = [i, j].into_iter().filter_map(|k| mouth_on_screen(d, gv, &mouths[k]).map(|(p, depth)| (k, p, depth))).min_by(|a, b| a.2.total_cmp(&b.2));
        let Some((k, p, _)) = seen else { continue };
        holes.push(holes::HoleAt { kind: mouths[k].kind, x: p[0], y: p[1] });
        fronts.push(k);
    }
    holes::marks(&holes).into_iter().zip(fronts).filter_map(|(m, k)| m.map(|m| (k, m))).collect()
}

/// The part whose holes show their marks: the one that has caught what is dragged, else the one
/// nearest the pointer.
fn marked_part(d: &Data, gv: &crate::light_gizmos::GizmoView, catching: &Catching, cursor: [f32; 2], ppp: f32) -> Option<u64> {
    if let Some(m) = catching.caught.and_then(|i| catching.mouths.get(i)).filter(|m| !onto(m) && !ball(m)) {
        return Some(m.part);
    }
    catching
        .mouths
        .iter()
        .filter(|m| !onto(m) && !ball(m))
        .filter_map(|m| mouth_on_screen(d, gv, m).map(|(p, _)| (m.part, (p[0] - cursor[0]).hypot(p[1] - cursor[1]))))
        .filter(|f| f.1 <= MARKED * ppp)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|f| f.0)
}

/// The ends of a pin or axle mouth on screen.
fn shaft_on_screen(d: &Data, gv: &crate::light_gizmos::GizmoView, m: &Mouth) -> Option<([f32; 2], [f32; 2])> {
    let screen = |p: [f64; 3]| crate::light_gizmos::project(&gv.camera, gv.rect, d.ws.drawn(p).to_array().map(f64::from));
    screen(m.at).zip(screen(add3(m.at, m.inward.map(|v| v * m.length))))
}

/// Where a mouth is on screen, if its open side faces the viewer.
fn mouth_on_screen(d: &Data, gv: &crate::light_gizmos::GizmoView, m: &Mouth) -> Option<([f32; 2], f32)> {
    let at = d.ws.drawn(m.at);
    let outward = (at - d.ws.drawn(add3(m.at, m.inward))).normalize_or_zero();
    let to_eye = gv.camera.eye() - at;
    // a pin or an axle is seen from its side as well as from its end
    // a ball or a socket is a point, which has no face to look at: it is caught from any side
    if !onto(m) && !ball(m) && outward.dot(to_eye.normalize_or_zero()) < 0.15 {
        return None;
    }
    let p = crate::light_gizmos::project(&gv.camera, gv.rect, at.to_array().map(f64::from))?;
    Some((p, to_eye.length()))
}

/// How near an edge of the view (points) a drag starts to slide it, and how fast at the edge
/// (points per second; half as much again beyond).
const EDGE: f32 = 48.0;
const EDGE_SPEED: f32 = 600.0;

/// How the view slides, in pixels per second as a pointer drag would give it, while parts are held
/// with the pointer near an edge of `rect` or past it: the faster, the further out.
fn edge_push(rect: [f32; 4], cursor: [f32; 2], ppp: f32) -> [f32; 2] {
    let margin = EDGE * ppp;
    let along = |at: f32, low: f32, size: f32| {
        let depth = |from_edge: f32| ((margin - from_edge) / margin).clamp(0.0, 1.5);
        // toward the low edge the content goes the other way, to show what is beyond
        (depth(at - low) - depth(low + size - at)) * EDGE_SPEED * ppp
    };
    [along(cursor[0], rect[0], rect[2]), along(cursor[1], rect[1], rect[3])]
}

/// What fills the hole that holds the dragged part.
fn filled_under(l: &Live) -> Vec<u64> {
    l.catching.as_ref().and_then(|c| c.caught.map(|i| c.filled[i].clone())).unwrap_or_default()
}

fn end_catching(d: &mut Data, l: &mut Live) {
    if l.catching.take().is_some() && !std::mem::take(&mut d.ws.ghost_preview).is_empty() {
        d.status.clear();
        l.stale_all = true;
    }
}

/// What the cursor is on, as drawn (Y up): a part, else the ground.
fn point_under(d: &mut Data, l: &Live) -> Option<Vec3> {
    let (o, dir) = cursor_ray(l);
    let at = match d.ws.pick(o, dir) {
        Some((_, t)) => Some([o[0] + dir[0] * t, o[1] + dir[1] * t, o[2] + dir[2] * t]),
        None => tessera_core::edit::ray_plane_y(o, dir, 0.0),
    };
    at.map(|p| Vec3::new(p[0] as f32, -p[1] as f32, -p[2] as f32))
}

/// How far from the eye (along the view) what is under the cursor is, kept within reason of the distance to the target.
fn pan_depth_at(d: &mut Data, l: &Live) -> f32 {
    let eye = l.camera.eye();
    let fwd = (l.camera.target - eye).normalize_or_zero();
    let distance = l.camera.distance;
    point_under(d, l).map(|p| (p - eye).dot(fwd)).filter(|v| *v > 0.0).map_or(distance, |v| v.clamp(distance * 0.25, distance * 30.0))
}

/// Where the gizmo of the selection sits: its centre, or with the rotation tool the pivot of a part on a pin or a ball.
fn gizmo_centre(d: &mut Data, l: &Live) -> Option<Vec3> {
    if d.tool == Tool::Rotate && l.pivot.is_some() && pinned_selection(d).is_some() {
        return l.pivot.map(|p| d.ws.drawn(p));
    }
    d.ws.selected_centre()
}

/// What the view turns about: the selection, else what is under the cursor, else where it looks.
fn pivot(d: &mut Data, l: &Live) -> Vec3 {
    d.ws.selected_centre().or_else(|| point_under(d, l)).unwrap_or(l.camera.target)
}

/// How far the first dragged line has gone: studs across, plates up, along the axes of the view's gizmo.
fn travel(d: &Data, starts: &[(u64, Mat)]) -> Option<String> {
    let (id, was) = starts.first()?;
    let now = d.ws.ed.doc.get(*id)?.matrix;
    let studs = [("X", (now[3] - was[3]) / 20.0), ("Z", (was[11] - now[11]) / 20.0)];
    let mut parts: Vec<String> = studs.iter().filter(|(_, v)| v.abs() > 1e-6).map(|(a, v)| ta("me.travel_studs", &[a, &signed(*v)])).collect();
    let plates = (was[7] - now[7]) / 8.0;
    if plates.abs() > 1e-6 {
        parts.push(ta("me.travel_plates", &[&signed(plates)]));
    }
    (!parts.is_empty()).then(|| parts.join("   "))
}

/// `+2`, `-0.5`: at most two decimals.
fn signed(v: f64) -> String {
    let text = format!("{v:+.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The ground of the editor is LDraw's `y = 0` (Y-up: 0 too), not the bottom of the model: parts
/// are dropped onto it. The shadow centres on whatever is built.
///
/// No sky and no landscape in the editor: a plain floor with the placement grid, and the footprint of the model.
fn ground(scene: &Scene, sel: &Scene, placement: &tessera_studio_ui::placement_overlay::PlacementUi, frame: Option<&crate::workspace::GridFrame>) -> tessera_render::Backdrop {
    let b = scene.backdrop().or(sel.backdrop());
    // nothing to frame yet: the world's floor, around the origin
    let world = crate::workspace::GridFrame { origin: [0.0; 3], x: [1.0, 0.0, 0.0], up: [0.0, 1.0, 0.0], z: [0.0, 0.0, -1.0], footprint: [0.0; 4], region: [-GRID_MARGIN, -GRID_MARGIN, GRID_MARGIN, GRID_MARGIN] };
    let f = frame.copied().unwrap_or(world);
    let floor = tessera_render::Placement { origin: f.origin, x: f.x, up: f.up, z: f.z, footprint: f.footprint, region: f.region, grid: placement.grid, tint: placement.footprint };
    tessera_render::Backdrop { ground_y: 0.0, centre: b.map_or([0.0; 2], |b| b.centre), radius: b.map_or(200.0, |b| b.radius.max(100.0)), placement: Some(floor) }
}

/// The box of the content (LDraw's world as drawn) in the renderer's space.
fn render_box(content: ([f64; 3], [f64; 3])) -> (Vec3, Vec3) {
    let (lo, hi) = content;
    (Vec3::new(lo[0] as f32, -hi[1] as f32, -hi[2] as f32), Vec3::new(hi[0] as f32, -lo[1] as f32, -lo[2] as f32))
}

/// How far the placement grid goes beyond the content: four studs.
const GRID_MARGIN: f32 = 80.0;

/// The box of both scenes together (renderer space).
fn bounds_of(scene: &Scene, sel: &Scene) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for (a, b) in [scene.bounds(), sel.bounds()].into_iter().flatten() {
        lo = lo.min(a);
        hi = hi.max(b);
    }
    if lo.x > hi.x { (Vec3::ZERO, Vec3::ZERO) } else { (lo, hi) }
}

fn fit_camera(scene: &Scene, sel: &Scene, aspect: f32) -> Camera {
    let mut pts: Vec<Vec3> = scene.fit_points().to_vec();
    pts.extend_from_slice(sel.fit_points());
    let mut cam = Camera::fit(Vec3::ZERO, 160.0);
    if !pts.is_empty() {
        cam.fit_to_points(&pts, aspect);
    }
    cam
}

// ---------------------------------------------------------------- offscreen demo

/// The model editor alone in a studio window (`tessera-studio edit`).
fn run_in_host(data: Data) -> Result<(), String> {
    let mut data = Some(data);
    host::run(
        vec![ModeId::Edit],
        ModeId::Edit,
        Box::new(move |_, win, proxy| {
            let d = data.take().ok_or("the model editor is already open")?;
            Ok(Box::new(EditMode::new(win, d, proxy.clone())?) as Box<dyn Mode>)
        }),
    )
}

#[cfg(test)]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod archive_tests;
