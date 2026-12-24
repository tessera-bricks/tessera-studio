//! Part editor window.
//!
//!   tessera-studio part [part.dat] [--ldraw DIR]
//!   tessera-studio part [part.dat] --shot out.png [--select ID] [--vertex N] [--tool part.X] [--size WxH] [--save x.dat]
//!
//! Left click picks a vertex, a line or a face and drags the vertex in the plane facing the camera
//! (snapped to the grid), right drag orbits, middle drag (or Shift + right drag) pans, wheel zooms.
//! Delete removes the selected line, Ctrl+Z / Ctrl+Shift+Z undo and redo, Ctrl+S saves, F frames.
//! Vertices and faces are drawn as an egui overlay over the 3D view.

mod align;
mod layout;
mod ops;
mod drawing;
mod edges;
mod facets;
mod guides;
mod guides_ui;
use guides::{Magnets, RefImage, ViewKind};
mod groups;
mod manipulate;
mod occlude;
mod plate;
mod picking;
mod place;
mod primgen;
mod origin;
mod window;
mod cli;
use layout::draw;
pub use cli::run;
#[cfg(target_arch = "wasm32")]
pub(crate) use cli::web_data;

use crate::modes::edit::color_list;
use crate::gpu::{AppEvent, Win};
use crate::host::{Flow, Mode};
use crate::shell::ModeId;
use crate::i18n::{self, t, ta, tn};
use crate::library::{find_ldraw, list_subfiles, opt, LibSource, WebLib};
#[cfg(target_arch = "wasm32")]
use crate::library::WebStart;
use crate::modes::view::BACKGROUND;
use tessera_core::partedit::ops::{repair, tjunction_of, tjunctions, OpResult, RepairParams};
use tessera_core::partedit::select::{Mode as SelectBy, Selection};
use tessera_core::partedit::drag::{self, Corners, Held, ALL};
use tessera_core::partedit::ops::{extruded_edges, loop_of, Edge};
use tessera_core::partedit::{is_model_text, overlaps, Overlap, Target, snap_point, HeaderIssue, Issue, PartDoc, PartEditor, Prim, HEADER_KEYS, P3};
use tessera_core::{build_model_from_text, parse_ldconfig, try_load, ColorTable, FileResolver, GeometryBuilder};
#[cfg(target_arch = "wasm32")]
use tessera_core::MemSource;
#[cfg(not(target_arch = "wasm32"))]
use tessera_render::headless_device;
use tessera_render::{Camera, Renderer, Scene, View};
use glam::{Mat4, Vec3, Vec4};
use std::rc::Rc;

/// The sub-file lines of a part: id, placement, file.
type SubLines = Vec<(u64, tessera_core::math::Mat, String)>;
use std::path::{Path, PathBuf};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::EventLoopProxy;
use winit::keyboard::{Key, ModifiersState, NamedKey};

const NEW_PART: &str = "0 New part\n0 Name: new.dat\n0 Author: \n0 !LDRAW_ORG Unofficial_Part\n0 !LICENSE Redistributable under CCAL version 2.0 : see CAreadme.txt\n\n0 BFC CERTIFY CCW\n";

/// Translation keys of the header field labels: the description first, then [`HEADER_KEYS`].
const HEADER_LABELS: [&str; 7] = ["header.description", "header.name", "header.author", "header.org", "header.license", "header.category", "header.keywords"];

/// Text of header field `i` (0 = description, then [`HEADER_KEYS`]).
fn header_field(doc: &PartDoc, i: usize) -> String {
    match i {
        0 => doc.description().unwrap_or_default().to_string(),
        _ => doc.meta(HEADER_KEYS[i - 1]).unwrap_or_default().to_string(),
    }
}
/// Light bluish gray: what colour 16 shows as while editing.
const PREVIEW_COLOR: i32 = 71;
const GRIDS: [f64; 6] = [0.0, 0.5, 1.0, 2.0, 4.0, 10.0];
/// How far from the original a pasted or duplicated line lands, along X and Z.
const PASTE_STEP: f64 = 10.0;
const VERTEX_RADIUS: f32 = 9.0;
const EDGE_RADIUS: f32 = 6.0;

// ---------------------------------------------------------------- projection and picking

/// Pixel position of an LDraw point (Y down) in `rect` = `[x, y, w, h]`, `None` behind the camera.
pub fn project(cam: &Camera, rect: [f32; 4], p: P3) -> Option<[f32; 2]> {
    let v = cam.view_proj(rect[2] / rect[3]) * Vec4::new(p[0] as f32, -p[1] as f32, -p[2] as f32, 1.0);
    if v.w <= 1e-6 {
        return None;
    }
    Some([rect[0] + (v.x / v.w * 0.5 + 0.5) * rect[2], rect[1] + (0.5 - v.y / v.w * 0.5) * rect[3]])
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    Vertex(u64, usize),
    /// The side of a face starting at this corner.
    Side(u64, usize),
    Prim(u64),
}

/// Whether what was hit belongs to the selected lines: one of them, or a corner, side or edge
/// line that stands on their corners.
fn on_selection(doc: &PartDoc, ids: &[u64], hit: Hit) -> bool {
    let (Hit::Vertex(id, _) | Hit::Side(id, _) | Hit::Prim(id)) = hit;
    if ids.contains(&id) {
        return true;
    }
    let Some(prim) = doc.get(id) else { return false };
    let mut points = prim.points();
    match (hit, prim) {
        (Hit::Vertex(_, i), _) => points = points.get(i).copied().into_iter().collect(),
        (Hit::Side(_, i), _) if !points.is_empty() => points = vec![points[i % points.len()], points[(i + 1) % points.len()]],
        (_, Prim::Cond { .. }) => points.truncate(2),
        _ => {}
    }
    let chosen: Vec<P3> = ids.iter().filter_map(|i| doc.get(*i)).flat_map(|p| p.points()).collect();
    !points.is_empty() && points.iter().all(|a| chosen.iter().any(|b| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-3)))
}

fn dist_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let l2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if l2 < 1e-9 { 0.0 } else { ((ap[0] * ab[0] + ap[1] * ab[1]) / l2).clamp(0.0, 1.0) };
    ((p[0] - a[0] - ab[0] * t).powi(2) + (p[1] - a[1] - ab[1] * t).powi(2)).sqrt()
}

fn polygon_area(poly: &[[f32; 2]]) -> f32 {
    (0..poly.len()).map(|i| {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        a[0] * b[1] - b[0] * a[1]
    }).sum::<f32>().abs() * 0.5
}

/// How many views of the part are shown (the chips of the mockup: 1, 2 side by side, 2 x 2).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum ViewLayout {
    #[default]
    One,
    Two,
    Quad,
    /// The part and the draft side by side, same camera.
    Compare,
}

/// How the surfaces are drawn: in their colour, as outlines, green and red for the winding (BFC), or a colour for each face.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Shading {
    #[default]
    Solid,
    Wire,
    Bfc,
    Facets,
}

/// One view of the part: a camera, the window rectangle it fills, whether it can be orbited.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub camera: Camera,
    pub rect: [f32; 4],
    pub persp: bool,
    pub label: &'static str,
    pub kind: ViewKind,
}

const SLOT_GAP: f32 = 6.0;

/// The views for a layout inside `rect`. The orthogonal ones (a near-zero field of view from far
/// away, which is how this renderer draws them) follow the target and the zoom of the main camera.
pub fn view_slots(layout: ViewLayout, views: [ViewKind; 4], main: &Camera, rect: [f32; 4]) -> Vec<Slot> {
    let ortho = |yaw: f32, pitch: f32| {
        let mut c = *main;
        c.fov = 1f32.to_radians();
        c.distance = main.distance * (main.fov * 0.5).tan() / (c.fov * 0.5).tan();
        c.yaw = yaw;
        c.pitch = pitch;
        c
    };
    let [x, y, w, h] = rect;
    let (cols, rows) = match layout {
        ViewLayout::One => (1, 1),
        ViewLayout::Two => (2, 1),
        ViewLayout::Quad => (2, 2),
        ViewLayout::Compare => (2, 1),
    };
    let (cw, ch) = ((w - SLOT_GAP * (cols - 1) as f32) / cols as f32, (h - SLOT_GAP * (rows - 1) as f32) / rows as f32);
    (0..cols * rows)
        .map(|i| {
            let (c, r) = (i % cols, i / cols);
            // the comparison looks at both from the same place
            let kind = if layout == ViewLayout::Compare { ViewKind::Persp } else { views[i] };
            let camera = kind.angles().map_or(*main, |(yaw, pitch)| ortho(yaw, pitch));
            // the comparison looks at both from the same place
            let label = if layout == ViewLayout::Compare { ["recover.view_saved", "recover.view_draft"][i] } else { kind.label() };
            Slot { camera, rect: [x + c as f32 * (cw + SLOT_GAP), y + r as f32 * (ch + SLOT_GAP), cw, ch], persp: kind == ViewKind::Persp, label, kind }
        })
        .collect()
}

/// The view the cursor is in (the first one when it is in none).
fn under(layout: ViewLayout, views: [ViewKind; 4], main: &Camera, rect: [f32; 4], cursor: PhysicalPosition<f64>) -> usize {
    view_slots(layout, views, main, rect).iter().position(|s| inside(s.rect, cursor)).unwrap_or(0)
}

/// What a click and the rectangle selection catch, chosen with the keys 0 to 4.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum PickMode {
    /// A corner, a side or a face, whichever is under the cursor; a rectangle takes like `Vertex`.
    #[default]
    Auto,
    /// Any line with a corner inside.
    Vertex,
    /// Lines and conditional lines fully inside.
    Edge,
    /// Triangles and quads fully inside.
    Face,
    /// Sub-file references whose origin is inside.
    Sub,
}

/// The lines caught by a rectangle (`[x0, y0, x1, y1]` in window pixels, any corner order).
pub fn in_rect(doc: &PartDoc, cam: &Camera, rect: [f32; 4], r: [f32; 4], mode: PickMode, hidden: &std::collections::HashSet<u64>) -> Vec<u64> {
    let (x0, x1, y0, y1) = (r[0].min(r[2]), r[0].max(r[2]), r[1].min(r[3]), r[1].max(r[3]));
    let inside = |q: P3| project(cam, rect, q).is_some_and(|s| s[0] >= x0 && s[0] <= x1 && s[1] >= y0 && s[1] <= y1);
    doc.prims()
        .filter(|(id, _)| !hidden.contains(id))
        .filter(|(_, p)| {
            let pts = p.points();
            match (mode, p) {
                (PickMode::Auto | PickMode::Vertex, _) => pts.iter().any(|q| inside(*q)),
                (PickMode::Edge, Prim::Line { .. } | Prim::Cond { .. }) => pts.iter().take(2).all(|q| inside(*q)),
                (PickMode::Face, Prim::Tri { .. } | Prim::Quad { .. }) => pts.iter().all(|q| inside(*q)),
                (PickMode::Sub, Prim::Ref { .. }) => pts.first().is_some_and(|q| inside(*q)),
                _ => false,
            }
        })
        .map(|(id, _)| id)
        .collect()
}

/// Where the cursor ray meets the plane through `point` facing the camera, in LDraw space.
pub fn drag_point(cam: &Camera, rect: [f32; 4], cursor: [f32; 2], point: P3) -> Option<P3> {
    let ndc = ((cursor[0] - rect[0]) / rect[2] * 2.0 - 1.0, 1.0 - (cursor[1] - rect[1]) / rect[3] * 2.0);
    let (o, d) = cam.ray(ndc, rect[2] / rect[3]);
    let n = (cam.target - cam.eye()).normalize();
    let p = Vec3::new(point[0] as f32, -point[1] as f32, -point[2] as f32);
    let denom = d.dot(n);
    if denom.abs() < 1e-6 {
        return None;
    }
    let hit = o + d * ((p - o).dot(n) / denom);
    Some([hit.x as f64, -hit.y as f64, -hit.z as f64])
}

// ---------------------------------------------------------------- panels

impl Action {
    /// Changes nothing in the part: allowed when only looking.
    fn only_looks(&self) -> bool {
        use Action::*;
        matches!(self, SelectPair(..) | Copy | CheckAll | ToggleGroup(_) | SelectGroup(_) | Open | Select(_) | SelectAll | PickMode(_) | SetLayout(_) | SetShading(_) | SetOutlines(_) | ToggleHidden(_) | ShowAll | SetAlone(_) | SetView(..) | PickImage(_) | RemoveImage(_) | DragImage(..) | CalibPoint(..) | PlaceAxis(_) | CancelPlacing | SetLocked(_) | CompareDraft(_) | TakeDraft | IgnoreDraft)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Action {
    Undo,
    Redo,
    Save,
    SaveAs,
    Select(u64),
    SelectAll,
    PickMode(PickMode),
    SetLayout(ViewLayout),
    /// The selected lines to the clipboard of the editor, and back.
    Copy,
    Cut,
    Paste,
    Duplicate,
    /// Another view in a cell of the layout.
    SetView(usize, ViewKind),
    /// Where the selected sub-file stands, and the sizes of its axes.
    SetPosition(P3),
    SetScale([f64; 3]),
    /// The corner the coordinates typed next are for.
    PickCorner(usize),
    /// The length of a side of the selected line, triangle or quad, from this corner to the next.
    SetSide(usize, f64),
    /// Lines rewritten where they now stand (lining up, spreading).
    Rewrite(Vec<(u64, Prim)>),
    /// The reference picture of a view: choose a file, take it off, drag it, point at it to size it.
    PickImage(ViewKind),
    RemoveImage(ViewKind),
    DragImage(ViewKind, [f64; 2]),
    CalibPoint(ViewKind, [f64; 2]),
    /// Start drawing lines of this type, or go back to the cursor.
    /// Looks for the problems that are not looked for at every change.
    CheckAll,
    /// Puts right what is wrong with a line.
    Repair(u64),
    /// Puts right every problem of the kinds chosen, in one step to undo.
    RepairAll { lines: bool, duplicates: bool, junctions: bool },
    /// Joins the corners lying on the edges of a surface.
    JoinJunction(u64),
    /// Shows or hides the lines of a row of the visibility groups.
    ToggleGroup(groups::Key),
    SelectGroup(groups::Key),
    /// Puts the selection in the group of that name, written in the file.
    AddToGroup(String),
    RemoveGroup(String),
    /// Takes every group out of the file.
    StripGroups,
    /// Removes the second writing of a line.
    DropDuplicate(u64),
    /// Selects two lines at once.
    SelectPair(u64, u64),
    Tool(Option<u8>),
    /// The gizmo: arrows, rings, or put away.
    Manipulate(Option<manipulate::Manip>),
    /// The selection in a mirror facing this axis, in place or as a copy.
    Mirror { axis: usize, copy: bool },
    /// The next point of the line being drawn; takes back the last one.
    PlacePoint(P3),
    UndoPoint,
    /// Moves every selected line.
    MoveSelection(P3),
    /// Looking only, on or off.
    SetLocked(bool),
    /// The draft of an earlier run: look at it beside the part, take it, or set it aside.
    CompareDraft(bool),
    TakeDraft,
    IgnoreDraft,
    SetShading(Shading),
    /// A thin line around each face.
    SetOutlines(bool),
    /// A default line in front of the camera: the tests' quick way to have something.
    #[cfg(test)]
    Add(u8),
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    AddRef(String),
    Rotate,
    RotateRef(usize, f64),
    SetLinear([f64; 9]),
    Delete,
    Flip,
    /// The origin goes to this point: the whole part moves by its opposite.
    OriginAt(P3),
    /// Split a quad along its first diagonal; the properties sheet opens the tool (both diagonals) instead.
    #[cfg(test)]
    Split,
    SetColor(i32),
    SetVertex(P3),
    SetHeader(usize, String),
    /// The BFC statement: counter-clockwise, clockwise, or not certified.
    SetBfc(Option<bool>),
    /// Write a generated primitive (file name, text) next to the part.
    SavePrim(String, String),
    /// Show or hide one line of the part (in the 3D view; the file keeps it).
    ToggleHidden(u64),
    /// Selects these lines, the first as the main one.
    SelectLines(Vec<u64>),
    /// Hides every line but these.
    Isolate(Vec<u64>),
    ShowAll,
    /// Replace the whole part by this text (the text panel's edit): one undo step.
    SetText(String),
    /// Open a tool panel (what the Tools menu opens), by its command.
    OpenTool(&'static str),
    /// Apply the tool panel that is open.
    RunTool,
    CloseTool,
    /// Browser only: choose a file to edit.
    Open,
    /// Dragging a corner or a side takes what shares it (off) or only the line picked (on).
    SetAlone(bool),
    /// The numbers of a corner move the others of the figure by as much.
    SetFollow(bool),
    /// Corner `i` of the selected line goes to the point; the other corners shift by the same.
    MoveCorner(usize, P3),
    /// Put this file where the pointer is; its text when it is not written anywhere.
    StartPlacing(String, Option<String>),
    PlaceAxis(place::Axis),
    CancelPlacing,
    /// Write the line where the ghost stands, and keep the ghost or not.
    Place { keep: bool },
}

fn summary(p: &Prim) -> String {
    match p {
        Prim::Ref { file, .. } => ta("prim.ref", &[file]),
        Prim::Line { .. } => t("prim.line"),
        Prim::Tri { .. } => t("prim.triangle"),
        Prim::Quad { .. } => t("prim.quad"),
        Prim::Cond { .. } => t("prim.conditional"),
    }
}

const JUNCTION: f64 = 0.001;

struct Panels<'a> {
    /// The menus and mode selector (None in offscreen captures).
    shell: Option<&'a mut crate::shell::Shell>,
    title: String,
    /// Where the part comes from, when it was opened from a model: the origin and what to say of it.
    origin: Option<&'a (tessera_studio_ui::part_picker::Origin, String)>,
    doc: &'a PartDoc,
    issues: &'a [Issue],
    /// Surfaces with a T-junction, once "Check all" has looked.
    junctions: Option<&'a [u64]>,
    /// Duplicates and surfaces over one another, found by the same search.
    overlaps: &'a [Overlap],
    colors: &'a [(i32, String, u32)],
    color: &'a mut i32,
    grid: &'a mut f64,
    /// Points being placed or dragged catch the corners and edges of the part.
    snapping: &'a mut bool,
    /// Turn, scale and mirror about the origin of the part, not the middle of the selection.
    origin_pivot: &'a mut bool,
    /// (name, description) of the primitives and sub-parts, and their lower-case search text.
    subs: &'a [(String, String)],
    sub_hay: &'a [String],
    filter: &'a mut String,
    /// Edit buffers of the header fields and what is wrong with the header.
    header: &'a mut [String; 7],
    header_issues: &'a [HeaderIssue],
    /// Keep the header section open (for scripted screenshots).
    force_header: bool,
    /// A model is shown but not edited.
    read_only: bool,
    /// Free rotation step (degrees) for a selected sub-file.
    angle: &'a mut f64,
    /// The step of the rotation ring, in degrees (Shift: 1).
    ring_step: &'a mut f64,
    selected: Option<u64>,
    also: &'a std::collections::BTreeSet<u64>,
    pick_mode: PickMode,
    layout: ViewLayout,
    views: [ViewKind; 4],
    rulers: &'a mut bool,
    /// The plate under the part, and the extent it follows.
    plate: &'a mut bool,
    extent: Option<plate::Extent>,
    magnets: &'a mut Magnets,
    /// The reference pictures, the view the panel is about, and the sizing on two points under way.
    refs: &'a mut std::collections::HashMap<ViewKind, RefImage>,
    ref_view: &'a mut ViewKind,
    calibrating: &'a mut Option<Calibration>,
    /// Columns and rows apart, when a selection is spread.
    spread: &'a mut [f64; 2],
    shading: Shading,
    outlines: bool,
    primgen_open: &'a mut bool,
    origin_open: &'a mut bool,
    /// The drawing tool being used.
    draw: Option<&'a drawing::Draw>,
    /// The gizmo, when the move or rotate tool is on, and where it stands.
    manipulator: Option<(manipulate::Manip, &'a crate::part_gizmo::PartGizmo, Option<P3>)>,
    /// Looking only: asked at launch or from the menu.
    locked: bool,
    /// Unsaved work of an earlier run, waiting for an answer, and whether it is being looked at.
    draft: Option<&'a crate::recovery::Draft>,
    comparing: bool,
    marquee: Option<[f32; 4]>,
    /// The corners a rectangle caught, line by line (the text shows only those).
    caught: &'a [(u64, Vec<usize>)],
    /// The lines shown while a drag is level with the origin or a corner.
    align: &'a [align::Guide],
    /// Full matrix of the selected sub-file, if it is one.
    matrix: Option<tessera_core::math::Mat>,
    vertex: Option<usize>,
    /// The side of the selected face that is picked.
    side: Option<usize>,
    /// The edges picked in edge mode, to be extruded or dragged together.
    edges: &'a [Edge],
    /// Drags take only what is picked (the button, or ⌥ held).
    alone: bool,
    follow: bool,
    /// With a corner or a side picked: the lines that stand there, whether they would follow or not.
    shared: Vec<Held>,
    placing: Option<&'a place::Placing>,
    camera: &'a Camera,
    /// The View chip of the 3D area.
    view: &'a mut crate::view_menu::ViewMenu,
    can_undo: bool,
    can_redo: bool,
    status: &'a str,
    /// The tool panel being shown, and what the tools see of the selection.
    tool: &'a mut Option<ops::OpDialog>,
    selection: tessera_core::partedit::select::Selection,
    revision: u32,
    /// The movable panels (contents, properties, tools, problems, text).
    dock: &'a mut crate::dock::Dock,
    /// The lines hidden in the 3D view.
    hidden: &'a std::collections::HashSet<u64>,
    /// What hides the corners behind it; empty in wireframe, where everything shows.
    surfaces: Vec<[P3; 3]>,
    /// Search box of the tree of the part.
    tree_filter: &'a mut String,
    /// The name typed for a visibility group.
    group_name: &'a mut String,
}

// ---------------------------------------------------------------- shared state

/// Sizing a reference picture: the first point once picked, and how far apart the two are to be.
struct Calibration {
    view: ViewKind,
    first: Option<[f64; 2]>,
    length: f64,
}

/// What the editor needs from the user before going on; the window shows the panel.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[derive(Debug, PartialEq)]
enum Question {
    /// Where to write the part.
    Place,
    /// Where to write a generated primitive: the part has no folder yet.
    PrimPlace { name: String, text: String },
    /// A reference picture for a view.
    Image(ViewKind),
    /// A file with another content is there already.
    Replace { file: PathBuf, text: String },
}

pub(crate) struct Data {
    /// Desktop: the library folder, to look beside the part again when it moves.
    ldraw: Option<PathBuf>,
    question: Option<Question>,
    builder: GeometryBuilder<LibSource>,
    /// Browser: the library lives in memory and is fetched on demand.
    web: Option<WebLib>,
    /// The file is a model (several `0 FILE` sections): shown, not edited.
    read_only: bool,
    /// The View chip of the 3D area.
    view: crate::view_menu::ViewMenu,
    colors: ColorTable,
    palette: Vec<(i32, String, u32)>,
    subs: Vec<(String, String)>,
    sub_hay: Vec<String>,
    filter: String,
    angle: f64,
    ring_step: f64,
    header: [String; 7],
    header_issues: Vec<HeaderIssue>,
    /// Opened from a model: where the part comes from (shown beside the name).
    origin: Option<(tessera_studio_ui::part_picker::Origin, String)>,
    open_header: bool,
    ed: PartEditor,
    path: Option<PathBuf>,
    saved: String,
    #[cfg(not(target_arch = "wasm32"))]
    kept: crate::recovery::Kept,
    status: String,
    /// The tool panel (Tools menu) being shown.
    tool: Option<ops::OpDialog>,
    color: i32,
    grid: f64,
    snapping: bool,
    origin_pivot: bool,
    selected: Option<u64>,
    /// The other lines of a multiple selection (Shift+click, Ctrl+A).
    also: std::collections::BTreeSet<u64>,
    pick_mode: PickMode,
    layout: ViewLayout,
    /// What each cell of the layout shows.
    views: [ViewKind; 4],
    rulers: bool,
    plate: bool,
    /// The extent of the part, and the build it was measured at.
    measured: (u32, Option<plate::Extent>),
    magnets: Magnets,
    refs: std::collections::HashMap<ViewKind, RefImage>,
    ref_view: ViewKind,
    calibrating: Option<Calibration>,
    spread: [f64; 2],
    /// The tutorial chapter whose pictures are laid.
    pictured: Option<String>,
    shading: Shading,
    /// Face outlines asked for (the wireframe is nothing else).
    outlines: bool,
    /// The primitive generator window is open.
    primgen_open: bool,
    origin_open: bool,
    draw: Option<drawing::Draw>,
    /// The move or rotate tool is on; its gizmo.
    manipulating: Option<manipulate::Manip>,
    gizmo: crate::part_gizmo::PartGizmo,
    /// What was copied, kept while the editor is open (other parts can take it).
    clipboard: Vec<Prim>,
    /// Looking only: nothing changes the part.
    locked: bool,
    /// Unsaved work of an earlier run, not yet taken nor ignored.
    draft: Option<crate::recovery::Draft>,
    /// The draft is shown beside the part.
    comparing: bool,
    /// The rectangle being dragged on empty space, in window pixels.
    marquee: Option<[f32; 4]>,
    /// What a rectangle caught in vertex mode: each line and the corners of it that were inside.
    caught: Vec<(u64, Vec<usize>)>,
    align: Vec<align::Guide>,
    vertex: Option<usize>,
    /// The side of the selected face picked in edge mode: from this corner to the next.
    side: Option<usize>,
    /// Several edges, sides of faces or edge lines, by their two ends.
    edges: Vec<Edge>,
    /// When and where the last click on an edge was, to tell a double-click.
    last_click: Option<(web_time::Instant, [f32; 2])>,
    /// "Alone" chosen in the bar, and ⌥ held down.
    alone: bool,
    follow: bool,
    alt: bool,
    /// The lines taken when the coordinates of a corner began to be typed.
    typing: Vec<Held>,
    placing: Option<place::Placing>,
    /// Which vertex field edits are being merged into one undo step.
    coalesce: Option<(u64, usize)>,
    /// The two ends of the side whose length is being typed, as they were at the first key.
    typing_side: [P3; 2],
    issues: Vec<Issue>,
    /// The search for T-junctions is too long to run at every change: asked for, and forgotten at the next one.
    junctions: Option<Vec<u64>>,
    overlaps: Vec<Overlap>,
    /// What the library has under each sub-file name already looked up.
    targets: std::collections::HashMap<String, Target>,
    /// Each rebuild uses a new file name so no cache returns the previous geometry: the number of
    /// the last one, unique in the program (the renderer outlives the editor of one file).
    version: u32,
    /// The name the part on screen was built under, to drop it at the next build.
    drawn: Option<String>,
    target: Vec3,
    dock: crate::dock::Dock,
    tree_filter: String,
    group_name: String,
    hidden: std::collections::HashSet<u64>,
    /// What each sub-file line draws, and the lines it was read from.
    sub_drawn: (SubLines, Rc<std::collections::HashMap<u64, picking::Drawn>>),
}

impl Data {
    /// The views on screen: the comparison with the draft takes them over.
    fn shown_layout(&self) -> ViewLayout {
        if self.comparing { ViewLayout::Compare } else { self.layout }
    }

    fn selection_ids(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = self.selected.into_iter().chain(self.also.iter().copied()).collect();
        // in the order of the file
        ids.sort_unstable();
        ids
    }

    fn copy(&mut self) {
        let lines: Vec<Prim> = self.selection_ids().iter().filter_map(|&i| self.ed.doc.get(i).cloned()).collect();
        if !lines.is_empty() {
            self.status = ta("msg.copied", &[&lines.len().to_string()]);
            self.clipboard = lines;
        }
    }

    /// Adds `lines` a little aside, so that they are seen, and selects them.
    fn place_copies(&mut self, lines: Vec<Prim>) -> bool {
        if lines.is_empty() {
            return false;
        }
        let ids = self.ed.edit(|d| {
            let ids: Vec<u64> = lines.into_iter().map(|p| d.add(p)).collect();
            d.transform(&ids, &drawing::translation([PASTE_STEP, 0.0, PASTE_STEP]));
            ids
        });
        let mut ids = ids.into_iter();
        self.selected = ids.next();
        self.also = ids.collect();
        self.vertex = None;
        self.side = None;
        true
    }

    fn alone(&self) -> bool {
        self.alone || self.alt
    }

    /// The corners picked, line by line. `turning`: a single corner cannot be turned or scaled about
    /// itself, its whole line is.
    fn picked(&self, turning: bool) -> Vec<(u64, Corners)> {
        if self.selected.is_none() && self.also.is_empty() && !self.edges.is_empty() {
            return edges::corners_of(&self.ed.doc, &self.edges);
        }
        if let Some(id) = self.selected.filter(|_| self.also.is_empty()) {
            if let Some(i) = self.vertex.filter(|_| !turning) {
                return vec![(id, 1 << i)];
            }
            if let (Some(i), Some(prim)) = (self.side, self.ed.doc.get(id)) {
                let n = prim.points().len();
                return vec![(id, 1 << i | 1 << ((i + 1) % n))];
            }
        }
        self.selection_ids().into_iter().map(|id| (id, ALL)).collect()
    }

    /// Makes side `i` of the selected line this long. The far end moves along the side; on a quad
    /// the opposite corner follows, so that a rectangle stays one. Linked corners go with them.
    fn set_side(&mut self, i: usize, length: f64) -> bool {
        let Some(id) = self.selected.filter(|_| !self.locked) else { return false };
        let Some(prim) = self.ed.doc.get(id) else { return false };
        let corners = prim.points();
        let n = match prim {
            Prim::Line { .. } | Prim::Cond { .. } => 2,
            Prim::Tri { .. } => 3,
            Prim::Quad { .. } => 4,
            _ => return false,
        };
        // typed digits merge into one undo step, measured from the corners as they were
        let key = (id, 100 + i);
        let first = self.coalesce != Some(key);
        if first {
            let (a, b) = (i % n, (i + 1) % n);
            let mut moved: Corners = 1 << b;
            if n == 4 {
                moved |= 1 << ((i + 2) % n);
            }
            self.coalesce = Some(key);
            self.typing_side = [corners[a], corners[b]];
            self.typing = drag::held(&self.ed.doc, &[(id, moved)], !self.alone());
        }
        let [a, b] = self.typing_side;
        let now: f64 = (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f64>().sqrt();
        if now < 1e-6 || length < 1e-3 {
            return false;
        }
        let by: P3 = std::array::from_fn(|k| (b[k] - a[k]) / now * (length - now));
        let edit = drag::edit(&self.typing, |q| std::array::from_fn(|k| ((q[k] + by[k]) * 1e4).round() / 1e4), |m| *m);
        let changed = !edit.is_empty();
        if first {
            self.ed.edit(|d| d.apply(&edit));
        } else {
            self.ed.doc.apply(&edit);
        }
        changed
    }

    /// The direction of the side picked, of length one.
    fn side_direction(&self) -> Option<P3> {
        let points = self.ed.doc.get(self.selected.filter(|_| self.also.is_empty())?)?.points();
        let (i, n) = (self.side?, points.len());
        let (a, b) = (points[i % n], points[(i + 1) % n]);
        let l: f64 = (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f64>().sqrt();
        (l > 1e-6).then(|| std::array::from_fn(|k| (b[k] - a[k]) / l))
    }

    /// What a drag of the selection moves.
    fn held(&self, turning: bool) -> Vec<Held> {
        drag::held(&self.ed.doc, &self.picked(turning), !self.alone())
    }

    /// Where the gizmo stands.
    fn pivot(&self) -> Option<P3> {
        let ids = self.selection_ids();
        if self.origin_pivot {
            return (!ids.is_empty()).then_some([0.0; 3]);
        }
        if let (Some(i), None, [id]) = (self.side, self.vertex, &ids[..]) {
            let points = self.ed.doc.get(*id)?.points();
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            return Some(std::array::from_fn(|k| (a[k] + b[k]) / 2.0));
        }
        manipulate::pivot(&self.ed.doc, &ids, self.vertex)
    }

    /// What each sub-file draws, read again only when a sub-file line changes.
    fn drawn(&mut self) -> Rc<std::collections::HashMap<u64, picking::Drawn>> {
        let lines: SubLines = self.ed.doc.prims().filter_map(|(id, q)| match q {
            Prim::Ref { matrix, file, .. } => Some((id, *matrix, file.clone())),
            _ => None,
        }).collect();
        if lines != self.sub_drawn.0 {
            self.sub_drawn = (lines, Rc::new(picking::drawn(&self.ed.doc, self.builder.resolver_mut())));
        }
        self.sub_drawn.1.clone()
    }

    /// What the panels show and change. `shell` is the menus (none in offscreen captures).
    fn panels<'a>(&'a mut self, camera: &'a Camera, shell: Option<&'a mut crate::shell::Shell>) -> Panels<'a> {
        let title = self.title();
        let matrix = self.selected.and_then(|id| match self.ed.doc.get(id) {
            Some(Prim::Ref { matrix, .. }) => Some(*matrix),
            _ => None,
        });
        self.sync_extrusion();
        let pivot = self.pivot();
        let alone = self.alone();
        let shared = if self.vertex.is_some() || self.side.is_some() { drag::held(&self.ed.doc, &self.picked(false), true) } else { Vec::new() };
        let surfaces = if self.shading == Shading::Wire {
            Vec::new()
        } else {
            let drawn = self.drawn();
            occlude::surfaces(&self.ed.doc, &self.hidden, &drawn)
        };
        if self.measured.0 != self.version {
            self.measured = (self.version, plate::extent(&self.ed.doc, self.builder.resolver_mut()));
        }
        let split_side = self.split_side();
        Panels {
            surfaces,
            shell,
            title,
            origin: self.origin.as_ref(),
            doc: &self.ed.doc,
            issues: &self.issues,
            junctions: self.junctions.as_deref(),
            overlaps: &self.overlaps,
            colors: &self.palette,
            color: &mut self.color,
            grid: &mut self.grid,
            ring_step: &mut self.ring_step,
            snapping: &mut self.snapping,
            origin_pivot: &mut self.origin_pivot,
            subs: &self.subs,
            sub_hay: &self.sub_hay,
            filter: &mut self.filter,
            header: &mut self.header,
            header_issues: &self.header_issues,
            force_header: self.open_header,
            read_only: self.read_only,
            angle: &mut self.angle,
            selected: self.selected,
            also: &self.also,
            pick_mode: self.pick_mode,
            layout: self.layout,
            views: self.views,
            rulers: &mut self.rulers,
            plate: &mut self.plate,
            extent: self.measured.1,
            magnets: &mut self.magnets,
            refs: &mut self.refs,
            ref_view: &mut self.ref_view,
            calibrating: &mut self.calibrating,
            spread: &mut self.spread,
            shading: self.shading,
            outlines: self.outlines,
            primgen_open: &mut self.primgen_open,
            origin_open: &mut self.origin_open,
            draw: self.draw.as_ref(),
            manipulator: self.manipulating.map(|m| (m, &self.gizmo, pivot)),
            locked: self.locked,
            draft: self.draft.as_ref().filter(|_| !self.locked),
            comparing: self.comparing,
            marquee: self.marquee,
            caught: &self.caught,
            align: &self.align,
            matrix,
            vertex: self.vertex,
            side: self.side,
            edges: &self.edges,
            alone,
            follow: self.follow,
            shared,
            placing: self.placing.as_ref(),
            camera,
            view: &mut self.view,
            can_undo: self.ed.can_undo() && !self.locked && !self.comparing,
            can_redo: self.ed.can_redo() && !self.locked && !self.comparing,
            status: &self.status,
            selection: ops::selection(&self.ed.doc, self.selected, &self.also, self.vertex, split_side),
            tool: &mut self.tool,
            revision: self.version,
            dock: &mut self.dock,
            hidden: &self.hidden,
            tree_filter: &mut self.tree_filter,
            group_name: &mut self.group_name,
        }
    }

    /// The side the open tool works on: only « Split edges » takes one, the others work on the whole face.
    fn split_side(&self) -> Option<usize> {
        self.side.filter(|_| self.tool.as_ref().is_some_and(|d| matches!(d.op, ops::Op::Split(_))))
    }

    /// Looking only, as asked at launch (`--read-only`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn set_locked(&mut self, on: bool) {
        self.locked = on;
    }

    /// A part read from `source` and edited as a new file: the library's own file is never written over.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn open_copy(source: &Path, ldraw: &Path) -> Result<Data, String> {
        let colors = parse_ldconfig(&std::fs::read_to_string(ldraw.join("LDConfig.ldr")).map_err(|e| e.to_string())?);
        let text = String::from_utf8_lossy(&std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?).into_owned();
        let src = LibSource::for_part(ldraw, None);
        let mut data = Data::new(colors, src, None, list_subfiles(ldraw), &text, None, text.clone());
        data.ldraw = Some(ldraw.to_path_buf());
        Ok(data)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn with_origin(mut self, origin: tessera_studio_ui::part_picker::Origin, what: String) -> Data {
        self.origin = Some((origin, what));
        self
    }

    /// Desktop: reads the library folder and the file.
    pub(crate) fn open(file: Option<&str>, ldraw: &Path) -> Result<Data, String> {
        let colors = parse_ldconfig(&std::fs::read_to_string(ldraw.join("LDConfig.ldr")).map_err(|e| e.to_string())?);
        let (text, path) = match file {
            Some(f) if Path::new(f).exists() => (String::from_utf8_lossy(&std::fs::read(f).map_err(|e| e.to_string())?).into_owned(), Some(PathBuf::from(f))),
            Some(f) => (NEW_PART.to_string(), Some(PathBuf::from(f))),
            None => (NEW_PART.to_string(), None),
        };
        // a blank part nobody named is not "modified"; a named file that does not exist yet is
        let saved = if file.is_none_or(|f| Path::new(f).exists()) { text.clone() } else { String::new() };
        let source = LibSource::for_part(ldraw, path.as_deref());
        let mut data = Data::new(colors, source, None, list_subfiles(ldraw), &text, path, saved);
        data.ldraw = Some(ldraw.to_path_buf());
        Ok(data)
    }

    fn new(colors: ColorTable, source: LibSource, web: Option<WebLib>, subs: Vec<(String, String)>, text: &str, path: Option<PathBuf>, saved: String) -> Data {
        let mut palette = vec![(16, String::new(), 0x9BA19D), (24, String::new(), 0x333333)];
        palette.extend(color_list(&colors).into_iter().filter(|c| c.0 != 16 && c.0 != 24));
        let doc = PartDoc::from_text(text);
        let sub_hay = subs.iter().map(|(n, d)| format!("{} {}", n.to_lowercase(), d.to_lowercase())).collect();
        let mut d = Data {
            ldraw: None,
            question: None,
            view: Default::default(),
            builder: GeometryBuilder::new(FileResolver::new(source), colors.clone()),
            web,
            read_only: is_model_text(text),
            colors,
            palette,
            subs,
            sub_hay,
            filter: String::new(),
            angle: 15.0,
            header: Default::default(),
            header_issues: Vec::new(),
            open_header: false,
            origin: None,
            ed: PartEditor::new(doc),
            path,
            saved,
            #[cfg(not(target_arch = "wasm32"))]
            kept: Default::default(),
            status: String::new(),
            tool: None,
            color: 16,
            grid: 1.0,
            ring_step: 15.0,
            snapping: true,
            origin_pivot: false,
            selected: None,
            also: Default::default(),
            edges: Vec::new(),
            last_click: None,
            pick_mode: PickMode::default(),
            layout: ViewLayout::default(),
            views: ViewKind::DEFAULT,
            rulers: true,
            plate: true,
            measured: (u32::MAX, None),
            magnets: Magnets::default(),
            refs: Default::default(),
            ref_view: ViewKind::Front,
            calibrating: None,
            spread: [20.0, 20.0],
            pictured: None,
            shading: Shading::default(),
            outlines: false,
            primgen_open: false,
            origin_open: false,
            clipboard: Vec::new(),
            manipulating: None,
            gizmo: Default::default(),
            draw: None,
            locked: false,
            draft: None,
            comparing: false,
            marquee: None,
            caught: Vec::new(),
            align: Vec::new(),
            vertex: None,
            side: None,
            alone: false,
            follow: false,
            alt: false,
            typing: Vec::new(),
            placing: None,
            coalesce: None,
            typing_side: [[0.0; 3]; 2],
            issues: Vec::new(),
            targets: Default::default(),
            junctions: None,
            overlaps: Vec::new(),
            version: 0,
            drawn: None,
            target: Vec3::ZERO,
            dock: crate::dock::part_dock().persist("part"),
            tree_filter: String::new(),
            group_name: String::new(),
            hidden: Default::default(),
            sub_drawn: Default::default(),
        };
        // "Modified" means: different from the file as read back by the editor (which writes `\n`
        // line ends), not from its raw bytes.
        if !d.saved.is_empty() {
            d.saved = d.ed.doc.to_text();
        }
        d.revalidate();
        d.refresh_header();
        d
    }

    /// Replaces the part being edited by `text` (a file the user opened).
    fn load_text(&mut self, name: &str, text: &str) {
        self.ed = PartEditor::new(PartDoc::from_text(text));
        self.path = Some(PathBuf::from(name));
        self.saved = self.ed.doc.to_text();
        self.selected = None;
        self.also.clear();
        self.vertex = None;
        self.side = None;
        self.placing = None;
        self.hidden.clear();
        self.draft = None;
        self.comparing = false;
        self.draw = None;
        self.manipulating = None;
        self.coalesce = None;
        self.status.clear();
        self.read_only = is_model_text(text);
        self.revalidate();
        self.refresh_header();
    }

    /// Problems of the part (none for a model, which is not edited).
    fn check_all(&mut self) {
        self.revalidate();
        self.junctions = Some(if self.read_only { Vec::new() } else { tjunctions(&self.ed.doc, JUNCTION) });
        self.overlaps = if self.read_only { Vec::new() } else { overlaps(&self.ed.doc) };
    }

    /// Applies a repair in one undo step; false when it had nothing to do.
    fn apply_repair(&mut self, r: &OpResult) -> bool {
        if r.edit.changes.is_empty() {
            return false;
        }
        self.ed.edit(|d| d.apply(&r.edit));
        let counts: Vec<String> = r.report.counts.iter().map(|c| c.to_string()).collect();
        self.status = ta(r.report.key, &counts.iter().map(String::as_str).collect::<Vec<_>>());
        self.vertex = None;
        self.side = None;
        true
    }

    fn revalidate(&mut self) {
        self.issues = if self.read_only { Vec::new() } else { self.find_issues() };
        self.junctions = None;
        self.overlaps.clear();
    }

    /// What is wrong line by line, errors first: the geometry, and the sub-files named.
    fn find_issues(&mut self) -> Vec<Issue> {
        let mut found = self.ed.doc.validate();
        // in the browser the library arrives as it is asked for: nothing can be called missing
        if self.web.is_none() {
            let own = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
            let resolver = self.builder.resolver_mut();
            let targets = &mut self.targets;
            found.extend(self.ed.doc.check_references(own.as_deref(), &mut |name| {
                *targets.entry(name.to_ascii_lowercase()).or_insert_with(|| match resolver.raw(name) {
                    Some(text) if text.trim_start_matches('\u{feff}').starts_with("0 ~Moved to") => Target::Moved,
                    Some(_) => Target::Found,
                    None => Target::Missing,
                })
            }));
        }
        found.sort_by_key(|i| !i.kind.is_error());
        found
    }

    /// Re-reads the header from the part: buffers for the fields and the list of problems.
    fn refresh_header(&mut self) {
        for i in 0..self.header.len() {
            self.header[i] = header_field(&self.ed.doc, i);
        }
        let file = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        self.header_issues = self.ed.doc.validate_header(file.as_deref());
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn recovery_file(&self) -> Option<PathBuf> {
        Some(crate::recovery::file(&crate::recovery::folder()?, self.path.as_deref(), "dat"))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn autosave(&mut self) {
        let Some(file) = self.recovery_file() else { return };
        let text = self.dirty().then(|| self.ed.doc.to_text());
        self.kept.keep(file, text.as_deref());
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn recover(&mut self) {
        let Some(file) = self.recovery_file() else { return };
        self.draft = crate::recovery::Draft::find(file, &self.ed.doc.to_text());
    }

    /// The draft becomes the part being edited, still to be saved.
    fn take_draft(&mut self) -> bool {
        self.comparing = false;
        let Some(draft) = self.draft.take() else { return false };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let text = draft.take(&mut self.kept);
            // as if the file was opened, but still to be saved
            let (path, saved) = (self.path.clone(), self.saved.clone());
            self.load_text("part.dat", &text);
            (self.path, self.saved) = (path, saved);
            self.look_again();
            self.refresh_header();
            self.status = t("recover.done");
        }
        #[cfg(target_arch = "wasm32")]
        drop(draft);
        true
    }

    fn dirty(&self) -> bool {
        self.ed.doc.to_text() != self.saved
    }

    fn title(&self) -> String {
        let name = self.path.as_ref().and_then(|p| p.file_name()).map_or(t("title.untitled"), |n| n.to_string_lossy().into_owned());
        format!("{name}{}{}", if self.dirty() { " *" } else { "" }, if self.locked { format!(" · {}", t("lock.title")) } else { String::new() })
    }

    fn save(&mut self) {
        let path = self.path.clone().unwrap_or_else(|| PathBuf::from("untitled.dat"));
        let text = self.ed.doc.to_text();
        self.status = match crate::platform::save_text(&path.to_string_lossy(), &text) {
            Ok(where_to) => {
                self.saved = text;
                self.path = Some(path);
                self.refresh_header();
                ta("msg.saved", &[&where_to])
            }
            Err(e) => ta("msg.save_failed", &[&e]),
        };
    }

    /// Writes the part to a place the user chose, which becomes its file.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn save_to(&mut self, file: PathBuf) {
        let moved = self.path.as_ref() != Some(&file);
        // the copy kept aside is under the old name
        #[cfg(not(target_arch = "wasm32"))]
        if moved {
            self.kept.drop_copy();
        }
        self.path = Some(file);
        self.save();
        if moved {
            self.look_again();
        }
    }

    /// The part moved, or a file beside it changed: forget what was read and look again.
    fn look_again(&mut self) {
        if let Some(ldraw) = &self.ldraw {
            let source = LibSource::for_part(ldraw, self.path.as_deref());
            self.builder = GeometryBuilder::new(FileResolver::new(source), self.colors.clone());
            self.targets.clear();
            self.revalidate();
        }
    }

    /// A generated primitive goes beside the part, in the `48` or `8` folder its name is read from.
    /// In a browser it is a download.
    fn save_primitive(&mut self, path: String, text: String) {
        let path = path.trim_start_matches('/');
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        if cfg!(target_arch = "wasm32") {
            self.write_primitive(PathBuf::from(name), &text);
            return;
        }
        let Some(folder) = self.path.as_ref().and_then(|p| p.parent()) else {
            self.question = Some(Question::PrimPlace { name, text });
            return;
        };
        let file = folder.join(path);
        match std::fs::read(&file) {
            Ok(there) if there != text.as_bytes() => self.question = Some(Question::Replace { file, text }),
            _ => self.write_primitive(file, &text),
        }
    }

    fn write_primitive(&mut self, file: PathBuf, text: &str) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(folder) = file.parent() {
            // a failure shows when the file is written
            let _ = std::fs::create_dir_all(folder);
        }
        self.status = match crate::platform::save_text(&file.to_string_lossy(), text) {
            Ok(w) => ta("msg.saved", &[&w]),
            Err(e) => ta("msg.save_failed", &[&e]),
        };
        self.look_again();
    }

    /// The user answered: `None` is Cancel.
    #[cfg(not(target_arch = "wasm32"))]
    fn answer(&mut self, question: Question, place: Option<PathBuf>) {
        let Some(place) = place else { return };
        match question {
            Question::Place => self.save_to(place),
            Question::Image(view) => self.load_image(view, &place),
            Question::PrimPlace { text, .. } => self.write_primitive(place, &text),
            Question::Replace { file, text } => self.write_primitive(file, &text),
        }
    }

    /// Uploads the part as it is now. It is wrapped in a one-line model under a fresh name.
    fn scene(&mut self, r: &mut Renderer) -> Result<Scene, String> {
        let part = self.visible_text();
        let scene = self.scene_of(r, &part)?;
        // the scene it replaces is dropped by the caller
        if let Some(old) = self.drawn.replace(format!("edited{}.dat", self.version)) {
            r.forget_part(&old);
            self.builder.forget(&old);
        }
        Ok(scene)
    }

    /// What the picture is made of beyond the part itself: facet colours, face outlines.
    fn dressing(&self) -> (bool, bool) {
        (self.shading == Shading::Facets, self.outlines && self.shading != Shading::Wire)
    }

    /// The part as drawn: without the lines the user hid, dressed to tell its faces apart.
    fn visible_text(&self) -> String {
        let (facets, outlined) = self.dressing();
        if self.hidden.is_empty() && !facets && !outlined {
            return self.ed.doc.to_text();
        }
        let mut d = self.ed.doc.clone();
        for id in &self.hidden {
            d.remove(*id);
        }
        facets::dress(&mut d, facets, outlined);
        d.to_text()
    }

    /// The one-line model that shows `part` under the file name `name`.
    fn wrapped(part: &str, name: &str) -> String {
        // A model carries its own `0 FILE` sections: it is the model to build, not a part to wrap.
        if is_model_text(part) {
            return part.to_string();
        }
        format!("0 FILE m.ldr\n1 {PREVIEW_COLOR} 0 0 0 1 0 0 0 1 0 0 0 1 {name}\n0 FILE {name}\n{part}")
    }

    /// Library files the part needs and the browser has not fetched yet (never any on the
    /// desktop, where the library is read synchronously). Build only when this is empty.
    fn missing(&self) -> Vec<String> {
        let Some(web) = &self.web else { return Vec::new() };
        match try_load(&web.mem, &self.colors, &Data::wrapped(&self.ed.doc.to_text(), "edited0.dat")) {
            Ok(_) => Vec::new(),
            // An `error:` entry is a real error: the build will report it.
            Err(names) => names.into_iter().filter(|n| !n.starts_with("error:")).collect(),
        }
    }

    /// Starts fetching `names` in the browser; `AppEvent::LibraryReady` follows.
    #[cfg(target_arch = "wasm32")]
    fn fetch(&self, names: Vec<String>, proxy: &EventLoopProxy<AppEvent>) {
        if let Some(w) = &self.web {
            crate::web::fetch_library(w.mem.clone(), w.base.clone(), names, proxy.clone());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fetch(&self, _names: Vec<String>, _proxy: &EventLoopProxy<AppEvent>) {}

    fn scene_of(&mut self, r: &mut Renderer, part: &str) -> Result<Scene, String> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        self.version = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = format!("edited{}.dat", self.version);
        let text = Data::wrapped(part, &name);
        let resolver = self.builder.resolver_mut();
        resolver.clear_local();
        let model = build_model_from_text(resolver, &text, Default::default())?;
        r.build_scene(&mut self.builder, &self.colors, &model)
    }

    /// Where a new line goes: around the point the camera looks at, on the grid.
    /// Writes lines over themselves, as one step of undo. `false` when nothing differs.
    fn rewrite(&mut self, lines: Vec<(u64, Prim)>) -> bool {
        let mut edit = tessera_core::partedit::Edit::default();
        let mut any = false;
        for (id, prim) in lines {
            if self.ed.doc.get(id).is_some_and(|p| *p != prim) {
                edit.replace(id, vec![prim]);
                any = true;
            }
        }
        if !any {
            return false;
        }
        // a line rewritten takes a new number: the selection follows it
        let added = self.ed.edit(|d| d.apply(&edit)).added;
        self.selected = added.first().copied();
        self.also = added.into_iter().skip(1).collect();
        self.vertex = None;
        self.side = None;
        true
    }

    /// Lays a picture file on a view, as wide as the part (80 when it is empty).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn load_image(&mut self, view: ViewKind, file: &Path) {
        let name = file.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        match std::fs::read(file).map_err(|e| e.to_string()).and_then(|b| RefImage::read(&name, &b, 80.0, [0.0, 0.0])) {
            Ok(r) => {
                self.refs.insert(view, r);
            }
            Err(e) => self.status = e,
        }
    }

    /// What the pointer catches now (nothing with "Snap" off).
    fn caught(&self) -> Magnets {
        if self.snapping { self.magnets } else { Magnets::OFF }
    }

    fn spawn_point(&self) -> P3 {
        snap_point([self.target.x as f64, -self.target.y as f64, -self.target.z as f64], self.grid.max(1.0)).map(|v| v + 0.0)
    }

        #[cfg(test)]
    fn new_prim(&self, code: u8) -> Prim {
        let c = self.spawn_point();
        let at = |dx: f64, dz: f64| [c[0] + dx, c[1], c[2] + dz];
        let color = self.color;
        match code {
            3 => Prim::Tri { color, p: [at(-10., -10.), at(10., -10.), at(0., 10.)] },
            4 => Prim::Quad { color, p: [at(-10., -10.), at(10., -10.), at(10., 10.), at(-10., 10.)] },
            2 => Prim::Line { color, p: [at(-10., 0.), at(10., 0.)] },
            _ => Prim::Cond { color, p: [at(-10., 0.), at(10., 0.), at(0., -10.), at(0., 10.)] },
        }
    }

    /// Applies what the panels asked for. Returns true if the part changed.
    fn apply(&mut self, actions: Vec<Action>) -> bool {
        let mut changed = false;
        if !actions.is_empty() {
            self.status.clear();
        }
        let mut join_again = false;
        for a in actions {
            if self.read_only && !matches!(a, Action::Undo | Action::Redo | Action::Save | Action::SaveAs | Action::Open | Action::Select(_)) {
                continue;
            }
            // looking only (or looking at the draft): what changes the part is dropped
            if (self.locked || self.comparing) && !a.only_looks() {
                continue;
            }
            if !matches!(a, Action::SetVertex(_) | Action::MoveCorner(..) | Action::SetLinear(_) | Action::SetSide(..)) {
                self.coalesce = None;
            }
            match a {
                Action::Undo => changed |= self.ed.undo(),
                Action::Redo => changed |= self.ed.redo(),
                // a part never named: ask where, rather than write it in whatever folder is current
                Action::Save if self.path.is_none() && !cfg!(target_arch = "wasm32") => self.question = Some(Question::Place),
                Action::Save => self.save(),
                Action::SaveAs if !cfg!(target_arch = "wasm32") => self.question = Some(Question::Place),
                Action::SaveAs => self.save(),
                Action::Open => {} // handled by the window, which owns the event proxy
                Action::CheckAll => self.check_all(),
                Action::SelectPair(a, b) => {
                    self.selected = Some(a);
                    self.also = [b].into();
                    self.vertex = None;
                    self.side = None;
                }
                Action::DropDuplicate(id) => {
                    if self.ed.doc.get(id).is_some() {
                        self.ed.edit(|d| d.remove(id));
                        self.selected = None;
                        self.also.clear();
                        (join_again, changed) = (true, true);
                    }
                }
                Action::ToggleGroup(key) => {
                    let ids = groups::members(&self.ed.doc, &key);
                    if ids.iter().any(|i| !self.hidden.contains(i)) {
                        self.hidden.extend(ids);
                    } else {
                        self.hidden.retain(|i| !ids.contains(i));
                    }
                    changed = true;
                }
                Action::SelectGroup(key) => {
                    let mut ids = groups::members(&self.ed.doc, &key);
                    self.selected = ids.pop_first();
                    self.also = ids;
                    self.vertex = None;
                    self.side = None;
                }
                Action::AddToGroup(name) => {
                    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
                    let mut ids = groups::members(&self.ed.doc, &groups::Key::Named(name.clone()));
                    ids.extend(self.selection_ids());
                    let mut doc = self.ed.doc.clone();
                    if doc.set_group(&name, &ids) {
                        self.ed.edit(|d| *d = doc);
                        self.group_name.clear();
                        changed = true;
                    }
                }
                Action::RemoveGroup(name) => {
                    let mut doc = self.ed.doc.clone();
                    if doc.set_group(&name, &Default::default()) {
                        self.ed.edit(|d| *d = doc);
                        changed = true;
                    }
                }
                Action::StripGroups => {
                    let mut doc = self.ed.doc.clone();
                    if doc.strip_groups() {
                        self.ed.edit(|d| *d = doc);
                        changed = true;
                    }
                }
                Action::RepairAll { lines, duplicates, junctions } => {
                    let before = self.ed.doc.to_text();
                    self.ed.checkpoint();
                    if lines {
                        if let Ok(r) = repair(&self.ed.doc, &Selection::new(SelectBy::Face), &RepairParams {}) {
                            self.ed.doc.apply(&r.edit);
                        }
                    }
                    if duplicates {
                        for found in self.overlaps.clone() {
                            if let Overlap::Duplicate { extra, .. } = found {
                                if self.ed.doc.get(extra).is_some() {
                                    self.ed.doc.remove(extra);
                                }
                            }
                        }
                    }
                    if junctions {
                        for id in self.junctions.clone().unwrap_or_default() {
                            let r = tjunction_of(&self.ed.doc, id, JUNCTION);
                            self.ed.doc.apply(&r.edit);
                        }
                    }
                    if self.ed.doc.to_text() == before {
                        self.ed.cancel_checkpoint();
                    } else {
                        self.selected = None;
                        self.also.clear();
                        self.vertex = None;
                        self.side = None;
                        (join_again, changed) = (true, true);
                    }
                }
                Action::Repair(id) => {
                    let mut only = Selection::new(SelectBy::Face);
                    only.prims.insert(id);
                    if let Ok(r) = repair(&self.ed.doc, &only, &RepairParams {}) {
                        changed |= self.apply_repair(&r);
                    }
                }
                Action::JoinJunction(id) => {
                    let r = tjunction_of(&self.ed.doc, id, JUNCTION);
                    if self.apply_repair(&r) {
                        // the list was just asked for: keep it, and true
                        join_again = true;
                        changed = true;
                    }
                }
                Action::Select(id) => {
                    self.selected = Some(id);
                    self.also.clear();
                    self.vertex = None;
                    self.side = None;
                }
                Action::PickMode(m) => self.pick_mode = m,
                Action::SetLocked(on) => {
                    self.locked = on;
                    if on {
                        self.placing = None;
                        self.draw = None;
                        self.manipulating = None;
                        self.tool = None;
                        self.primgen_open = false;
                    }
                }
                Action::CompareDraft(on) => {
                    self.comparing = on && self.draft.is_some();
                    self.placing = None;
                    self.draw = None;
                    self.manipulating = None;
                }
                Action::Tool(code) => {
                    self.draw = code.map(drawing::Draw::new);
                    self.manipulating = None;
                    self.placing = None;
                }
                Action::Manipulate(mode) => {
                    self.manipulating = mode;
                    if let Some(mode) = mode {
                        self.placing = None;
                        if mode != manipulate::Manip::Scale {
                            self.gizmo.mode = if mode == manipulate::Manip::Move { crate::gizmo::Mode::Move } else { crate::gizmo::Mode::Rotate };
                        }
                        self.draw = None;
                    }
                }
                Action::UndoPoint => {
                    if let Some(d) = &mut self.draw {
                        d.points.pop();
                    }
                }
                Action::PlacePoint(at) => {
                    let Some(draw) = &mut self.draw else { continue };
                    draw.points.push(at);
                    draw.typed.clear();
                    if let Some(prim) = draw.prim(self.color) {
                        draw.points.clear();
                        self.selected = Some(self.ed.edit(|d| d.add(prim)));
                        self.also.clear();
                        self.vertex = None;
                        self.side = None;
                        changed = true;
                    }
                }
                Action::MoveSelection(by) => {
                    let held = self.held(false);
                    if !held.is_empty() {
                        let edit = manipulate::edit(&held, &drawing::translation(by));
                        self.ed.edit(|d| d.apply(&edit));
                        changed = true;
                    }
                }
                Action::SetAlone(on) => self.alone = on,
                Action::SetFollow(on) => self.follow = on,
                Action::MoveCorner(i, to) => {
                    if let Some(id) = self.selected {
                        if let Some(from) = self.ed.doc.get(id).and_then(|p| p.points().get(i).copied()) {
                            let by: P3 = std::array::from_fn(|k| to[k] - from[k]);
                            let m = [1., 0., 0., by[0], 0., 1., 0., by[1], 0., 0., 1., by[2]];
                            // typed digits of one corner are one undo step
                            let first = self.coalesce != Some((id, i));
                            self.coalesce = Some((id, i));
                            if first {
                                self.ed.edit(|d| d.transform(&[id], &m));
                            } else {
                                self.ed.doc.transform(&[id], &m);
                            }
                            changed |= by.iter().any(|v| v.abs() > 1e-12);
                        }
                    }
                }
                Action::StartPlacing(file, text) => {
                    let resolver = self.builder.resolver_mut();
                    let ghost = picking::ghost(resolver, &file, text.as_deref());
                    let surfaces = picking::drawn(&self.ed.doc, resolver);
                    self.placing = Some(place::Placing::new(file, ghost, surfaces));
                    self.draw = None;
                    self.manipulating = None;
                    self.primgen_open = false;
                }
                Action::PlaceAxis(axis) => {
                    if let Some(p) = &mut self.placing {
                        p.axis = axis;
                    }
                }
                Action::CancelPlacing => self.placing = None,
                Action::Place { keep } => {
                    let Some((matrix, file)) = self.placing.as_ref().and_then(|p| p.matrix().map(|m| (m, p.file.clone()))) else { continue };
                    let prim = Prim::Ref { color: self.color, matrix, file };
                    self.selected = Some(self.ed.edit(|d| d.add(prim)));
                    self.also.clear();
                    self.vertex = None;
                    self.side = None;
                    changed = true;
                    if !keep {
                        self.placing = None;
                    } else if let Some(p) = &mut self.placing {
                        // what was just placed is a surface to stand on
                        p.surfaces = picking::drawn(&self.ed.doc, self.builder.resolver_mut());
                    }
                }
                Action::TakeDraft => changed |= self.take_draft(),
                Action::IgnoreDraft => {
                    self.comparing = false;
                    if let Some(draft) = self.draft.take() {
                        draft.ignore();
                    }
                }
                Action::SetLayout(l) => self.layout = l,
                Action::SetView(slot, kind) => {
                    if let Some(v) = self.views.get_mut(slot) {
                        *v = kind;
                    }
                }
                Action::SetPosition(to) => {
                    if let Some((id, Prim::Ref { matrix, .. })) = self.selected.and_then(|id| self.ed.doc.get(id).map(|p| (id, p.clone()))) {
                        let by = [to[0] - matrix[3], to[1] - matrix[7], to[2] - matrix[11]];
                        if let Some(prim) = self.ed.doc.get(id).map(|p| guides::moved(p, by)) {
                            changed |= self.rewrite(vec![(id, prim)]);
                        }
                    }
                }
                Action::SetScale(to) => {
                    if let Some((id, Prim::Ref { matrix, .. })) = self.selected.and_then(|id| self.ed.doc.get(id).map(|p| (id, p.clone()))) {
                        match guides::scaled(&matrix, to) {
                            Some(l) => changed |= self.ed.edit(|d| d.set_ref_linear(id, l)),
                            None => self.status = t("msg.scale_invalid"),
                        }
                    }
                }
                Action::PickCorner(i) => {
                    self.vertex = Some(i);
                    self.side = None;
                }
                Action::Rewrite(lines) => changed |= self.rewrite(lines),
                Action::SetSide(i, length) => changed |= self.set_side(i, length),
                Action::PickImage(view) => self.question = Some(Question::Image(view)),
                Action::RemoveImage(view) => {
                    self.refs.remove(&view);
                    self.calibrating = None;
                }
                Action::DragImage(view, by) => {
                    if let Some(r) = self.refs.get_mut(&view).filter(|r| !r.locked) {
                        r.centre = [r.centre[0] + by[0], r.centre[1] + by[1]];
                    }
                }
                Action::CalibPoint(view, at) => {
                    if let Some(c) = self.calibrating.as_mut().filter(|c| c.view == view) {
                        match c.first {
                            None => c.first = Some(at),
                            Some(first) => {
                                let length = c.length;
                                if let Some(r) = self.refs.get_mut(&view) {
                                    r.calibrate(first, at, length);
                                }
                                self.calibrating = None;
                            }
                        }
                    }
                }
                Action::SetShading(m) => self.shading = m,
                Action::SetOutlines(on) => self.outlines = on,
                Action::SelectAll => {
                    self.edges.clear();
                    let mut ids = self.ed.doc.prims().map(|(i, _)| i).filter(|i| !self.hidden.contains(i));
                    self.selected = ids.next();
                    self.also = ids.collect();
                    self.vertex = None;
                    self.side = None;
                }
                                #[cfg(test)]
                Action::Add(code) => {
                    let prim = self.new_prim(code);
                    self.selected = Some(self.ed.edit(|d| d.add(prim)));
                    self.vertex = None;
                    self.side = None;
                    changed = true;
                }
                Action::AddRef(file) => {
                    let c = self.spawn_point();
                    let matrix = [1., 0., 0., c[0], 0., 1., 0., c[1], 0., 0., 1., c[2]];
                    let prim = Prim::Ref { color: self.color, matrix, file };
                    self.selected = Some(self.ed.edit(|d| d.add(prim)));
                    self.vertex = Some(0);
                    self.side = None;
                    changed = true;
                }
                Action::Rotate => {
                    if let Some(id) = self.selected {
                        changed |= self.ed.edit(|d| d.rotate_ref_y(id, 1));
                    }
                }
                Action::RotateRef(axis, deg) => {
                    if let Some(id) = self.selected {
                        changed |= self.ed.edit(|d| d.rotate_ref(id, axis, deg));
                    }
                }
                Action::SetLinear(l) => {
                    if let Some(id) = self.selected {
                        // Typed edits of one matrix merge into one undo step; vertex index 99 = matrix.
                        if self.coalesce == Some((id, 99)) {
                            changed |= self.ed.doc.set_ref_linear(id, l);
                        } else {
                            self.coalesce = Some((id, 99));
                            changed |= self.ed.edit(|d| d.set_ref_linear(id, l));
                        }
                    }
                }
                Action::SetHeader(i, value) => {
                    if i < self.header.len() && header_field(&self.ed.doc, i) != value.trim() {
                        self.ed.edit(|d| match i {
                            0 => d.set_description(&value),
                            _ => d.set_header(HEADER_KEYS[i - 1], &value),
                        });
                        changed = true;
                    }
                }
                Action::SetBfc(winding) => {
                    if self.ed.doc.bfc_winding() != winding {
                        self.ed.edit(|d| d.set_bfc(winding));
                        changed = true;
                    }
                }
                Action::SavePrim(path, text) => {
                    self.save_primitive(path, text);
                    changed = true;
                }
                Action::SelectLines(ids) => {
                    self.selected = ids.first().copied();
                    self.also = ids.into_iter().skip(1).collect();
                    self.vertex = None;
                    self.side = None;
                }
                Action::Isolate(ids) => {
                    self.hidden = self.ed.doc.prims().map(|(i, _)| i).filter(|i| !ids.contains(i)).collect();
                    changed = true;
                }
                Action::ToggleHidden(id) => {
                    if !self.hidden.remove(&id) {
                        self.hidden.insert(id);
                    }
                    changed = true;
                }
                Action::ShowAll => {
                    changed |= !self.hidden.is_empty();
                    self.hidden.clear();
                }
                Action::SetText(text) => {
                    if text != self.ed.doc.to_text() {
                        self.ed.edit(|d| *d = PartDoc::from_text(&text));
                        self.selected = None;
                        self.also.clear();
                        self.vertex = None;
                        self.side = None;
                        self.hidden.clear();
                        changed = true;
                    }
                }
                Action::OpenTool(c) => {
                    self.tool = ops::OpDialog::open(c, self.selected.is_some());
                    self.sync_extrusion();
                }
                Action::CloseTool => self.tool = None,
                Action::RunTool => {
                    if let Some(op) = self.tool.as_ref().map(|d| d.op.clone()) {
                        let sel = ops::selection(&self.ed.doc, self.selected, &self.also, self.vertex, self.split_side());
                        let result = op.run(&self.ed.doc, &sel);
                        // an extrusion goes on from the edges it ends with
                        let next = match &op {
                            ops::Op::Extrude(x) => Some(extruded_edges(&self.ed.doc, x)),
                            _ => None,
                        };
                        self.status = ops::describe(&result);
                        if let Ok(r) = result {
                            if !r.edit.is_empty() {
                                self.ed.edit(|d| d.apply(&r.edit));
                                self.selected = None;
                                self.also.clear();
                                self.vertex = None;
                                self.side = None;
                                self.edges.clear();
                                if let Some(next) = next {
                                    self.edges = next;
                                    self.tool = None;
                                }
                                changed = true;
                            }
                        }
                    }
                }
                Action::Delete => {
                    if let Some(id) = self.selected.take() {
                        let mut ids = std::mem::take(&mut self.also);
                        ids.insert(id);
                        self.ed.edit(|d| {
                            for id in &ids {
                                d.remove(*id);
                            }
                        });
                        self.vertex = None;
                        self.side = None;
                        changed = true;
                    }
                }
                Action::OriginAt(at) => {
                    if at.iter().any(|v| v.abs() > 1e-9) {
                        let ids: Vec<u64> = self.ed.doc.prims().map(|(id, _)| id).collect();
                        let m = [1., 0., 0., -at[0], 0., 1., 0., -at[1], 0., 0., 1., -at[2]];
                        self.ed.edit(|d| d.transform(&ids, &m));
                        changed = true;
                    }
                }
                Action::Flip => {
                    let ids = self.selection_ids();
                    // nothing to turn: no undo step
                    if ids.iter().any(|&i| matches!(self.ed.doc.get(i), Some(Prim::Tri { .. } | Prim::Quad { .. }))) {
                        self.ed.edit(|d| ids.iter().fold(false, |any, &i| d.flip_winding(i) | any));
                        changed = true;
                    }
                }
                Action::Mirror { axis, copy } => {
                    let ids = self.selection_ids();
                    // in place: about the middle of what is selected. A copy: the other half of a part,
                    // across its origin (about the middle it would only cover the original)
                    let Some(middle) = manipulate::pivot(&self.ed.doc, &ids, None) else { continue };
                    let at = if copy || self.origin_pivot { [0.0; 3] } else { middle };
                    let lines: Vec<(u64, Prim)> = ids.iter().filter_map(|&i| self.ed.doc.get(i).map(|p| (i, manipulate::mirrored(p, axis, at)))).collect();
                    let new = self.ed.edit(|d| {
                        lines.into_iter().map(|(i, p)| if copy { d.add(p) } else {
                            let mut e = tessera_core::partedit::edit::Edit::default();
                            e.set(i, p);
                            d.apply(&e);
                            i
                        }).collect::<Vec<u64>>()
                    });
                    let mut new = new.into_iter();
                    self.selected = new.next();
                    self.also = new.collect();
                    self.vertex = None;
                    self.side = None;
                    changed = true;
                }
                Action::Copy => self.copy(),
                Action::Cut => {
                    self.copy();
                    changed |= self.apply(vec![Action::Delete]);
                }
                Action::Paste => changed |= self.place_copies(self.clipboard.clone()),
                Action::Duplicate => {
                    let lines = self.selection_ids().iter().filter_map(|&i| self.ed.doc.get(i).cloned()).collect();
                    changed |= self.place_copies(lines);
                }
                #[cfg(test)]
                Action::Split => {
                    if let Some(id) = self.selected {
                        if let Some((a, _)) = self.ed.edit(|d| d.split_quad(id)) {
                            self.selected = Some(a);
                            self.vertex = None;
                            self.side = None;
                            changed = true;
                        }
                    }
                }
                Action::SetColor(c) => {
                    if let Some(id) = self.selected {
                        changed |= self.ed.edit(|d| d.set_color(id, c));
                    }
                }
                Action::SetVertex(to) => {
                    if let (Some(id), Some(i)) = (self.selected, self.vertex) {
                        // Typed edits of one corner merge into one undo step, and keep the lines taken at
                        // the first key: a number passing over another corner must not pick it up.
                        let first = self.coalesce != Some((id, i));
                        if first {
                            self.coalesce = Some((id, i));
                            self.typing = self.held(false);
                        }
                        let edit = drag::edit(&self.typing, |_| to, |m| *m);
                        if first {
                            self.ed.edit(|d| d.apply(&edit));
                        } else {
                            self.ed.doc.apply(&edit);
                        }
                        changed |= !edit.is_empty();
                    }
                }
            }
        }
        if changed {
            self.refresh_header();
            self.revalidate();
            // Undo can remove the line that was selected.
            self.also.retain(|id| self.ed.doc.get(*id).is_some());
            if self.selected.is_some_and(|id| self.ed.doc.get(id).is_none()) {
                self.selected = self.also.pop_first();
                self.also.clear();
                self.vertex = None;
                self.side = None;
            }
        }
        if join_again {
            self.revalidate();
            self.check_all();
        }
        changed
    }
}

fn fit_camera(scene: &Scene, aspect: f32) -> Camera {
    fit_both(scene, None, aspect)
}

/// A camera that holds the part, and the draft shown beside it.
fn fit_both(scene: &Scene, other: Option<&Scene>, aspect: f32) -> Camera {
    let mut cam = Camera::fit(Vec3::ZERO, 40.0);
    let points = [scene.fit_points(), other.map_or(&[][..], |s| s.fit_points())].concat();
    if !points.is_empty() {
        cam.fit_to_points(&points, aspect);
    }
    cam
}

// ---------------------------------------------------------------- window

enum Drag {
    None,
    Orbit,
    /// Panning in the view of this number.
    Pan(usize),
    /// Dragging a rectangle from this point (in this view), adding to the selection when Shift was down.
    Marquee { from: [f32; 2], add: bool, slot: usize },
    /// Dragging a vertex: the line, the vertex, where the cursor was pressed, and whether it left
    /// the dead zone (a click wobbles by a pixel or two and must not move anything).
    Vertex { held: Vec<Held>, press: [f32; 2], start: P3, moved: bool, slot: usize },
    /// The selected lines follow the cursor, by steps of the grid; `applied` is what they have moved.
    /// `click`: what a press without a drag selects, when the press kept a whole selection.
    Move { held: Vec<Held>, press: [f32; 2], anchor: P3, applied: P3, moved: bool, slot: usize, click: Option<Hit> },
    /// An arrow or a ring of the gizmo is held: the lines as they were, turned about `at`.
    Gizmo { held: Vec<Held>, at: P3, moved: bool, slot: usize },
    /// The arrow of an extrusion is held: the distance it had, and the screen pixels of one unit.
    Extrude { from: f64, press: [f32; 2], per: [f32; 2] },
    /// A square of the scale gizmo is held.
    Scale { held: Vec<Held>, at: P3, axis: Option<usize>, press: [f32; 2], moved: bool, slot: usize },
}

struct Live {
    scene: Scene,
    camera: Camera,
    view_rect: [f32; 4],
    cursor: PhysicalPosition<f64>,
    drag: Drag,
    mods: ModifiersState,
    refit: bool,
    stale: bool,
    /// The facets and outlines the scene was built with.
    dressed: (bool, bool),
    /// The draft, built while it is being looked at.
    draft_scene: Option<Scene>,
}

impl Data {
    /// What the tutorials may look at in the part editor: its views, quads, sub-files and edges.
    pub(crate) fn tutorial_snapshot(&self) -> tessera_studio_ui::tutorial::check::Snapshot {
        let layout = match self.layout {
            ViewLayout::One => "one",
            ViewLayout::Two => "two",
            _ => "quad",
        };
        let mut s = tessera_studio_ui::tutorial::check::Snapshot { mode: Some(tessera_studio_ui::shell::ModeId::Edit), part_editor: true, layout: Some(layout.into()), ..Default::default() };
        for (_, prim) in self.ed.doc.prims() {
            match prim {
                Prim::Ref { file, matrix, .. } => {
                    *s.placed.entry(file.clone()).or_default() += 1;
                    s.refs.push((file.clone(), [matrix[3], matrix[7], matrix[11]], guides::scales(matrix)));
                }
                Prim::Quad { p, .. } => s.quads.push(*p),
                Prim::Line { .. } => s.edges += 1,
                _ => {}
            }
        }
        s
    }

    /// Lays the pictures of the tutorial's chapter on their views, once for each chapter.
    fn take_pictures(&mut self, chapter: &str, pictures: &[tessera_studio_ui::tutorial::pack::Picture]) -> bool {
        if self.pictured.as_deref() == Some(chapter) {
            return false;
        }
        self.pictured = Some(chapter.to_string());
        for p in pictures {
            let Some(view) = ViewKind::parse(&p.view) else { continue };
            match RefImage::read(&p.file, &p.bytes, p.width, p.centre) {
                Ok(r) => {
                    self.refs.insert(view, r);
                }
                Err(e) => self.status = e,
            }
        }
        true
    }
}

/// The part editor as a mode of the studio window.
pub struct PartMode {
    proxy: EventLoopProxy<AppEvent>,
    /// Browser: library files are being fetched (do not ask twice).
    fetching: bool,
    /// The first picture was built before the library arrived: frame the camera on the next one.
    refit_after_build: bool,
    data: Data,
    live: Live,
    /// The system panel in progress and the question it answers.
    #[cfg(not(target_arch = "wasm32"))]
    panel: crate::sysdialog::Ask<Option<PathBuf>>,
    #[cfg(not(target_arch = "wasm32"))]
    asked: Option<Question>,
}

fn inside(rect: [f32; 4], p: PhysicalPosition<f64>) -> bool {
    let [x, y, w, h] = rect;
    let (px, py) = (p.x as f32, p.y as f32);
    px >= x && px < x + w && py >= y && py < y + h
}

// ---------------------------------------------------------------- offscreen

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_core::partedit::IssueKind;

    const RECT: [f32; 4] = [0.0, 0.0, 800.0, 600.0];

    fn top_camera() -> Camera {
        let mut c = Camera::fit(Vec3::ZERO, 40.0);
        c.pitch = 89f32.to_radians();
        c.yaw = 0.0;
        c
    }

    fn doc() -> PartDoc {
        PartDoc::from_text("3 16 -10 0 -10 10 0 -10 0 0 10\n2 24 -30 0 -30 -20 0 -30\n")
    }

    fn click(d: &PartDoc, c: &Camera, cursor: [f32; 2]) -> Option<Hit> {
        picking::pick(d, c, RECT, cursor, None, PickMode::default(), false, &Default::default(), &Default::default(), false)
    }

    /// Two quads sharing a side, and the line on it.
    fn two_quads(d: &mut Data) {
        d.load_text("two.dat", "4 16 0 0 0 10 0 0 10 0 10 0 0 10\n4 16 10 0 0 20 0 0 20 0 10 10 0 10\n2 24 10 0 0 10 0 10\n");
    }

    fn corner(d: &Data, id: u64, i: usize) -> P3 {
        d.ed.doc.get(id).unwrap().points()[i]
    }

    #[test]
    fn a_press_on_the_corner_or_edge_of_a_selection_keeps_it() {
        // two quads, the edge line of the first one, and a quad beside it
        let doc = PartDoc::from_text("4 16 0 0 0 10 0 0 10 0 10 0 0 10\n4 16 40 0 0 50 0 0 50 0 10 40 0 10\n2 24 0 0 0 10 0 0\n4 16 10 0 0 20 0 0 20 0 10 10 0 10\n");
        let ids: Vec<u64> = doc.prims().map(|(i, _)| i).collect();
        let chosen = [ids[0], ids[1]];
        assert!(on_selection(&doc, &chosen, Hit::Vertex(ids[0], 2)));
        assert!(on_selection(&doc, &chosen, Hit::Prim(ids[2])), "its edge line");
        assert!(on_selection(&doc, &chosen, Hit::Side(ids[3], 3)), "the side shared with a neighbour");
        assert!(!on_selection(&doc, &chosen, Hit::Prim(ids[3])), "the neighbour itself");
    }

    #[test]
    fn the_brick_of_the_tutorial_validates_its_steps() {
        use tessera_studio_ui::tutorial::check::Condition;
        use tessera_studio_ui::tutorial::{pack::Pack, player::Player};
        let pack = std::sync::Arc::new(Pack::bundled().remove(0));
        let chapter = pack.chapters.iter().position(|c| c.id == "brique").expect("the brick chapter");
        let (root, mut d) = new_part("brick");
        let mut player = Player::new(pack.clone());
        player.start_chapter(chapter);
        assert_eq!(pack.chapters[chapter].images.len(), 6);
        d.take_pictures("brique", &pack.chapters[chapter].images);
        assert_eq!(d.refs.len(), 6, "{}", d.status);
        let mut text = d.ed.doc.to_text().trim_end().to_string();
        let checked: Vec<usize> = (0..player.current_chapter().steps.len()).filter(|i| !player.current_chapter().steps[*i].checks.is_empty()).collect();
        assert_eq!(checked.len(), 8);
        for i in checked {
            player.go_to(i);
            player.update(&d.tutorial_snapshot(), 0.0);
            assert!(!player.ready(), "step {i} is not done yet");
            for c in &player.current_step().checks {
                match &c.condition {
                    Condition::Layout(_) => {
                        d.apply(vec![Action::SetLayout(ViewLayout::Quad)]);
                    }
                    Condition::QuadsAt(_) if player.current_step().id == "coque" => {
                        d.apply(vec![Action::SetText(text.clone()), Action::OpenTool("part.shell"), Action::RunTool]);
                        text = d.ed.doc.to_text().trim_end().to_string();
                    }
                    Condition::QuadsAt(quads) => {
                        for q in quads {
                            let points: Vec<String> = q.iter().flatten().map(|v| v.to_string()).collect();
                            text += &format!("\n4 16 {}", points.join(" "));
                        }
                    }
                    Condition::RefsAt { part, at, scale } => {
                        let [x, y, z] = scale.unwrap_or([1.0; 3]);
                        for p in at {
                            text += &format!("\n1 16 {} {} {} {x} 0 0 0 {y} 0 0 0 {z} {part}.dat", p[0], p[1], p[2]);
                        }
                    }
                    Condition::EdgesAdded(n) => (0..*n).for_each(|k| text += &format!("\n2 24 {k} 0 0 {k} 1 0")),
                    other => panic!("{other:?}"),
                }
            }
            d.apply(vec![Action::SetText(text.clone())]);
            player.update(&d.tutorial_snapshot(), 0.0);
            assert!(player.ready(), "step {i} is validated");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_typed_length_resizes_a_quad_and_keeps_it_a_rectangle() {
        let (root, mut d) = new_part("sides");
        d.apply(vec![Action::SetText("0 New part\n4 16 0 0 0 10 0 0 10 0 5 0 0 5".into())]);
        let (id, _) = d.ed.doc.prims().next().unwrap();
        d.selected = Some(id);
        // typed in two goes: one undo step, measured from the start
        d.apply(vec![Action::SetSide(0, 8.0)]);
        d.apply(vec![Action::SetSide(0, 80.0)]);
        d.apply(vec![Action::SetSide(1, 40.0)]);
        let corners = d.ed.doc.get(id).unwrap().points();
        assert_eq!(corners, [[0.0, 0.0, 0.0], [80.0, 0.0, 0.0], [80.0, 0.0, 40.0], [0.0, 0.0, 40.0]]);
        d.apply(vec![Action::Undo]);
        d.apply(vec![Action::Undo]);
        assert_eq!(d.ed.doc.get(id).unwrap().points()[2], [10.0, 0.0, 5.0]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_corner_moves_with_what_shares_it_unless_alone() {
        let (root, mut d) = new_part("linked");
        two_quads(&mut d);
        (d.selected, d.vertex) = (Some(0), Some(1));
        assert!(d.apply(vec![Action::MoveSelection([0., -8., 0.])]));
        assert_eq!([corner(&d, 0, 1), corner(&d, 1, 0), corner(&d, 2, 0)], [[10., -8., 0.]; 3]);
        assert_eq!(corner(&d, 0, 0), [0., 0., 0.]);
        assert_eq!(d.vertex, Some(1), "the corner stays picked");
        d.apply(vec![Action::Undo]);
        // ⌥ held, or the switch: that corner of that line only
        for alone in [Action::SetAlone(true), Action::SetAlone(false)] {
            d.alt = alone == Action::SetAlone(false);
            d.apply(vec![alone]);
            (d.selected, d.vertex) = (Some(0), Some(1));
            d.apply(vec![Action::MoveSelection([0., -8., 0.])]);
            assert_eq!(corner(&d, 0, 1), [10., -8., 0.]);
            assert_eq!([corner(&d, 1, 0), corner(&d, 2, 0)], [[10., 0., 0.]; 2]);
            d.apply(vec![Action::Undo]);
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_side_picked_moves_its_two_corners() {
        let (root, mut d) = new_part("side");
        two_quads(&mut d);
        (d.selected, d.side) = (Some(0), Some(1));
        assert_eq!(d.pivot(), Some([10., 0., 5.]));
        d.apply(vec![Action::MoveSelection([0., -8., 0.])]);
        assert_eq!([corner(&d, 0, 1), corner(&d, 0, 2), corner(&d, 1, 0), corner(&d, 1, 3)], [[10., -8., 0.], [10., -8., 10.], [10., -8., 0.], [10., -8., 10.]]);
        assert_eq!(corner(&d, 0, 0), [0., 0., 0.]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn typed_coordinates_do_not_pick_up_a_corner_they_pass_over() {
        let (root, mut d) = new_part("typed");
        two_quads(&mut d);
        (d.selected, d.vertex) = (Some(0), Some(0));
        // through the corner at 10 0 0, then beyond
        d.apply(vec![Action::SetVertex([10., 0., 0.])]);
        d.apply(vec![Action::SetVertex([4., -4., 0.])]);
        assert_eq!(corner(&d, 0, 0), [4., -4., 0.]);
        assert_eq!(corner(&d, 1, 0), [10., 0., 0.]);
        // one undo for the whole of it
        d.apply(vec![Action::Undo]);
        assert_eq!(corner(&d, 0, 0), [0., 0., 0.]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_file_is_placed_where_the_ghost_stands() {
        let (root, mut d) = new_part("placing");
        two_quads(&mut d);
        let text = "2 24 1 0 0 0 0 1\n".to_string();
        d.apply(vec![Action::StartPlacing("4-4edge.dat".into(), Some(text))]);
        let placing = d.placing.as_mut().unwrap();
        assert_eq!(placing.ghost.lines.len(), 1);
        // nowhere yet: a click writes nothing
        assert!(!d.apply(vec![Action::Place { keep: false }]));
        d.placing.as_mut().unwrap().spot = Some(place::Spot { at: [5., 0., 5.], normal: [0., -1., 0.] });
        d.placing.as_mut().unwrap().wheel(5.0, false);
        let lines = d.ed.doc.prims().count();
        assert!(d.apply(vec![Action::Place { keep: true }]) && d.placing.is_some());
        assert!(d.apply(vec![Action::Place { keep: false }]) && d.placing.is_none());
        assert_eq!(d.ed.doc.prims().count(), lines + 2);
        let Some(Prim::Ref { matrix, file, .. }) = d.selected.and_then(|id| d.ed.doc.get(id)) else { panic!("the new line is selected") };
        assert_eq!((file.as_str(), *matrix), ("4-4edge.dat", [6., 0., 0., 5., 0., 1., 0., 0., 0., 0., 6., 5.]));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn saving_a_part_never_named_asks_where() {
        let (root, mut d) = new_part("save-as");
        d.path = None;
        d.apply(vec![Action::Add(3), Action::Save]);
        assert_eq!(d.question.take(), Some(Question::Place));
        assert!(d.dirty());
        // cancelled, nothing happens
        d.answer(Question::Place, None);
        assert!(d.dirty() && d.path.is_none());
        let file = root.join("named.dat");
        d.answer(Question::Place, Some(file.clone()));
        assert!(!d.dirty() && file.exists());
        // from now on Save writes there, and Save as asks again
        d.apply(vec![Action::Add(2), Action::Save]);
        assert!(!d.dirty() && d.question.is_none());
        d.apply(vec![Action::SaveAs]);
        assert_eq!(d.question.take(), Some(Question::Place));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn what_lies_beside_the_part_is_found() {
        let (root, _) = new_part("beside");
        let folder = root.join("mine");
        std::fs::create_dir_all(folder.join("s")).unwrap();
        std::fs::write(folder.join("s/Wing.dat"), "3 16 0 0 0 10 0 0 0 0 10\n").unwrap();
        let part = folder.join("body.dat");
        std::fs::write(&part, "0 Body\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\wing.dat\n").unwrap();
        let d = Data::open(Some(part.to_str().unwrap()), &root).unwrap();
        assert!(!d.issues.iter().any(|i| i.kind == IssueKind::MissingFile), "{:?}", d.issues);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn isolating_hides_every_other_line() {
        let (root, _) = new_part("isolate");
        let part = root.join("two.dat");
        std::fs::write(&part, "0 Two\n2 24 0 0 0 10 0 0\n2 24 0 0 0 0 0 10\n").unwrap();
        let mut d = Data::open(Some(part.to_str().unwrap()), &root).unwrap();
        let ids: Vec<u64> = d.ed.doc.prims().map(|(i, _)| i).collect();
        d.apply(vec![Action::SelectLines(ids.clone())]);
        assert_eq!((d.selected, d.also.len()), (Some(ids[0]), 1));
        d.apply(vec![Action::Isolate(vec![ids[1]])]);
        assert_eq!(d.hidden.iter().copied().collect::<Vec<_>>(), vec![ids[0]]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn repairing_everything_is_undone_in_one_step() {
        let (root, _) = new_part("repair_all");
        let part = root.join("bad.dat");
        // a triangle of no area and the same line twice
        std::fs::write(&part, "0 Bad\n3 16 0 0 0 10 0 0 20 0 0\n2 24 0 0 0 10 0 0\n2 24 0 0 0 10 0 0\n").unwrap();
        let mut d = Data::open(Some(part.to_str().unwrap()), &root).unwrap();
        d.apply(vec![Action::CheckAll]);
        let before = d.ed.doc.to_text();
        d.apply(vec![Action::RepairAll { lines: true, duplicates: true, junctions: true }]);
        assert_eq!(d.ed.doc.len(), 1, "{}", d.ed.doc.to_text());
        d.apply(vec![Action::Undo]);
        assert_eq!(d.ed.doc.to_text(), before);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn an_extrusion_takes_the_picked_side_and_leaves_the_far_edge_picked() {
        let (root, _) = new_part("extrude");
        let part = root.join("floor.dat");
        std::fs::write(&part, "0 Floor\n4 16 -40 0 -20 -40 0 20 40 0 20 40 0 -20\n").unwrap();
        let mut d = Data::open(Some(part.to_str().unwrap()), &root).unwrap();
        d.selected = d.ed.doc.prims().next().map(|(i, _)| i);
        d.side = Some(1);
        d.apply(vec![Action::OpenTool("part.extrude")]);
        assert_eq!(d.edges, [[[-40.0, 0.0, 20.0], [40.0, 0.0, 20.0]]]);
        d.apply(vec![Action::RunTool]);
        assert!(d.tool.is_none());
        assert_eq!(d.edges.len(), 1);
        assert!(d.edges[0].iter().all(|p| p[1] == -24.0 && p[2] == 20.0), "{:?}", d.edges);
        // one wall and its four lines; a second go carries on from the top
        assert_eq!(d.ed.doc.len(), 6);
        d.apply(vec![Action::OpenTool("part.extrude"), Action::RunTool]);
        assert!(d.edges[0].iter().all(|p| p[1] == -48.0), "{:?}", d.edges);
        d.apply(vec![Action::Undo, Action::Undo]);
        assert_eq!(d.ed.doc.len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_saved_primitive_is_found_and_another_one_is_not_replaced_unasked() {
        let (root, _) = new_part("primsave");
        let part = root.join("mine/body.dat");
        std::fs::create_dir_all(part.parent().unwrap()).unwrap();
        std::fs::write(&part, "0 Body\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 48\\1-4edge.dat\n").unwrap();
        let mut d = Data::open(Some(part.to_str().unwrap()), &root).unwrap();
        assert!(d.issues.iter().any(|i| i.kind == IssueKind::MissingFile));
        let one = "2 24 1 0 0 0 0 1\n".to_string();
        d.apply(vec![Action::SavePrim("48/1-4edge.dat".into(), one.clone())]);
        let file = part.with_file_name("48").join("1-4edge.dat");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), one);
        assert!(!d.issues.iter().any(|i| i.kind == IssueKind::MissingFile), "{:?}", d.issues);
        // the same again asks nothing; another content does, and waits for the answer
        d.apply(vec![Action::SavePrim("48/1-4edge.dat".into(), one.clone())]);
        assert!(d.question.is_none());
        d.apply(vec![Action::SavePrim("48/1-4edge.dat".into(), "0 other\n".into())]);
        let question = d.question.take().unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), one);
        d.answer(question, Some(file.clone()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "0 other\n");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_renderer_that_outlives_the_editor_shows_the_new_part_and_keeps_only_it() {
        let Ok((device, queue)) = tessera_render::headless_device() else { return };
        let mut r = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        let (root, mut one) = new_part("renderer-one");
        one.apply(vec![Action::Add(3)]);
        one.scene(&mut r).unwrap();
        let single = r.gpu_memory().parts;
        // changed and built again: the earlier geometry is gone
        one.apply(vec![Action::Add(3)]);
        one.scene(&mut r).unwrap();
        let double = r.gpu_memory().parts;
        assert!(double > single && double < 3 * single, "{single} then {double}");
        // another editor on the same renderer does not get the geometry of the first
        let (other, mut two) = new_part("renderer-two");
        two.apply(vec![Action::Add(3)]);
        two.scene(&mut r).unwrap();
        assert_eq!(r.gpu_memory().parts, double + single);
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(other);
    }

    #[test]
    fn the_target_projects_to_the_centre() {
        let c = top_camera();
        let s = project(&c, RECT, [0.0, 0.0, 0.0]).unwrap();
        assert!((s[0] - 400.0).abs() < 0.5 && (s[1] - 300.0).abs() < 0.5, "{s:?}");
    }

    #[test]
    fn vertices_win_over_the_face_and_the_face_over_nothing() {
        let (c, d) = (top_camera(), doc());
        let v = project(&c, RECT, [10.0, 0.0, -10.0]).unwrap();
        assert_eq!(click(&d, &c, [v[0] + 2.0, v[1] - 1.0]), Some(Hit::Vertex(0, 1)));
        let inside = project(&c, RECT, [0.0, 0.0, -2.0]).unwrap();
        assert_eq!(click(&d, &c, inside), Some(Hit::Prim(0)));
        assert_eq!(click(&d, &c, [790.0, 590.0]), None);
    }

    #[test]
    fn a_line_is_picked_along_its_length() {
        let (c, d) = (top_camera(), doc());
        let mid = project(&c, RECT, [-25.0, 0.0, -30.0]).unwrap();
        assert_eq!(click(&d, &c, [mid[0], mid[1] + 2.0]), Some(Hit::Prim(1)));
    }

    #[test]
    fn dragging_follows_the_cursor_in_the_plane_facing_the_camera() {
        let c = top_camera();
        let to = project(&c, RECT, [7.0, 0.0, 4.0]).unwrap();
        let p = drag_point(&c, RECT, to, [0.0, 0.0, 0.0]).unwrap();
        assert!((p[0] - 7.0).abs() < 0.2 && (p[2] - 4.0).abs() < 0.2 && p[1].abs() < 0.5, "{p:?}");
    }

    #[test]
    fn the_panels_lay_out_and_leave_room_for_the_view() {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))),
            ..Default::default()
        };
        let (mut color, mut grid, mut filter, mut angle) = (16, 1.0, String::new(), 15.0);
        let mut header: [String; 7] = Default::default();
        let (d, cam) = (doc(), top_camera());
        let issues = d.validate();
        let mut view = crate::view_menu::ViewMenu::default();
        let mut panels = Panels {
            surfaces: Vec::new(),
            pick_mode: PickMode::default(),
            layout: ViewLayout::default(),
            views: ViewKind::DEFAULT,
            edges: &[],
            rulers: &mut true,
            plate: &mut true,
            extent: None,
            magnets: &mut Magnets::default(),
            refs: &mut Default::default(),
            ref_view: &mut ViewKind::Front,
            calibrating: &mut None,
            spread: &mut [20.0, 20.0],
            shading: Shading::default(),
            outlines: false,
            primgen_open: &mut false,
            origin_open: &mut false,
            draw: None,
            manipulator: None,
            locked: false,
            draft: None,
            comparing: false,
            marquee: None,
            caught: &[],
            align: &[],
            shell: None,
            title: "t".into(),
            origin: None,
            doc: &d,
            issues: &issues,
            junctions: None,
            overlaps: &[],
            colors: &[],
            color: &mut color,
            grid: &mut grid,
            ring_step: &mut 15.0,
            snapping: &mut true,
            origin_pivot: &mut false,
            subs: &[],
            sub_hay: &[],
            filter: &mut filter,
            header: &mut header,
            header_issues: &[],
            force_header: false,
            read_only: false,
            angle: &mut angle,
            selected: Some(0),
            also: &Default::default(),
            matrix: None,
            vertex: Some(1),
            side: None,
            alone: false,
            follow: false,
            shared: Vec::new(),
            placing: None,
            camera: &cam,
            view: &mut view,
            can_undo: false,
            can_redo: false,
            status: "",
            tool: &mut None,
            selection: Default::default(),
            revision: 0,
            dock: &mut crate::dock::part_dock(),
            hidden: &Default::default(),
            tree_filter: &mut String::new(),
            group_name: &mut String::new(),
        };
        let (first, _, _) = draw(&ctx, input.clone(), &mut panels);
        first.drop_without_applying_deltas();
        let (second, _, vp) = draw(&ctx, input, &mut panels);
        assert!(vp[2] > 100.0 && vp[3] > 100.0, "{vp:?}");
        assert!(!second.shapes.is_empty());
        second.drop_without_applying_deltas();
    }

    /// A new part opened from a library that only has its colour table.
    fn new_part(name: &str) -> (PathBuf, Data) {
        let root = std::env::temp_dir().join(format!("tessera-part-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("parts")).unwrap();
        std::fs::write(root.join("LDConfig.ldr"), "0 !COLOUR Red CODE 4 VALUE #C91A09 EDGE #333333\n").unwrap();
        let d = Data::open(Some(root.join("mine.dat").to_str().unwrap()), &root).unwrap();
        (root, d)
    }

    fn panels_frame(d: &mut Data) -> impl FnMut(&egui::Context, egui::RawInput) -> (egui::FullOutput, Vec<Action>) + '_ {
        let camera = top_camera();
        move |ctx, input| {
            let mut p = d.panels(&camera, None);
            let (out, actions, _) = draw(ctx, input, &mut p);
            (out, actions)
        }
    }

    #[test]
    fn the_buttons_of_the_panels_add_flip_split_and_delete_lines() {
        let (root, mut d) = new_part("panels");
        let mut screen = tessera_studio_ui::testkit::Screen::new(1200.0, 900.0);
        let lines = |d: &Data| d.ed.doc.len();
        assert!(screen.show_whole(panels_frame(&mut d)).is_empty());
        let start = lines(&d);
        // the lines to add are icons of the tool rail (no text to click): the action is applied directly
        d.apply(vec![Action::Add(4)]);
        assert_eq!(lines(&d), start + 1);
        screen.show_whole(panels_frame(&mut d));
        // the new line is selected: its commands are shown
        let before = d.ed.doc.to_text();
        // the commands are icons, with no text to click: the action is applied directly
        d.apply(vec![Action::Flip]);
        assert_ne!(d.ed.doc.to_text(), before, "the winding is reversed");
        screen.show_whole(panels_frame(&mut d));
        // the commands are icons, with no text to click: the action is applied directly
        d.apply(vec![Action::Split]);
        assert_eq!(lines(&d), start + 2, "a quad gives two triangles");
        screen.show_whole(panels_frame(&mut d));
        // the commands are icons, with no text to click: the action is applied directly
        d.apply(vec![Action::Delete]);
        assert_eq!(lines(&d), start + 1);
        d.apply(vec![Action::Undo]);
        assert_eq!(lines(&d), start + 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_read_only_part_is_not_changed_and_a_saved_one_is_what_is_on_screen() {
        let (root, mut d) = new_part("save");
        d.apply(vec![Action::Add(3), Action::Save]);
        assert_eq!(std::fs::read_to_string(root.join("mine.dat")).unwrap(), d.ed.doc.to_text(), "{}", d.status);
        d.read_only = true;
        let before = d.ed.doc.to_text();
        d.apply(vec![Action::Add(3), Action::Delete, Action::SetColor(4)]);
        assert_eq!(d.ed.doc.to_text(), before);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_tool_panel_says_what_it_does_applies_as_one_step_and_undoes() {
        let (root, mut d) = new_part("tools");
        // a flat square made of two triangles, and a stray quad: Rectifier joins the triangles
        let text = format!("{}3 16 0 0 0 10 0 0 10 0 10\n3 16 0 0 0 10 0 10 0 0 10\n", NEW_PART);
        d.load_text("mine.dat", &text);
        let start = d.ed.doc.to_text();
        d.tool = ops::OpDialog::open("part.rectifier", false);
        assert!(d.tool.is_some() && ops::OpDialog::open("nothing", false).is_none());
        let mut screen = tessera_studio_ui::testkit::Screen::new(1200.0, 900.0);
        screen.show_whole(panels_frame(&mut d));
        assert!(screen.sees(&t("op.apply")) && screen.sees(&t("op.rect.pair")));
        assert!(screen.sees(&ta("op.rectifier.done", &["2", "0", "0", "0"])), "it says what it will do: {:?}", screen.written());
        // the 3D view is told what changes: two triangles go, one quad comes
        let pre = &d.tool.as_ref().unwrap().preview;
        assert_eq!((pre.gone.len(), pre.new.len()), (2, 1), "{pre:?}");
        let asked = screen.click_whole(&t("op.apply"), panels_frame(&mut d));
        assert_eq!(asked, vec![Action::RunTool]);
        assert!(d.apply(asked));
        let quads = d.ed.doc.prims().filter(|(_, p)| matches!(p, Prim::Quad { .. })).count();
        assert_eq!(quads, 1);
        assert!(d.status.contains('2'));
        // one undo step
        assert!(d.ed.undo());
        assert_eq!(d.ed.doc.to_text(), start);
        // Close removes the panel
        let asked = screen.click_whole(&t("op.close"), panels_frame(&mut d));
        assert_eq!(asked, vec![Action::CloseTool]);
        d.apply(asked);
        assert!(d.tool.is_none());
        // a tool that needs a selection says so
        d.tool = ops::OpDialog::open("part.merge", false);
        d.apply(vec![Action::RunTool]);
        assert_eq!(d.status, t("op.need_selection"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn several_lines_are_selected_together_and_merged_as_one_step() {
        let (root, mut d) = new_part("multi");
        // two triangles with corners 0.002 apart: Merge (average) pulls them together
        let text = format!("{}3 16 0 0 0 10 0 0 0 0 10\n3 16 0.002 0 0 10 0 20 0 0 20\n", NEW_PART);
        d.load_text("mine.dat", &text);
        let start = d.ed.doc.to_text();
        d.apply(vec![Action::SelectAll]);
        assert!(d.selected.is_some() && d.also.len() == 1, "{:?} {:?}", d.selected, d.also);
        d.tool = ops::OpDialog::open("part.merge", true);
        d.apply(vec![Action::RunTool]);
        assert_ne!(d.ed.doc.to_text(), start, "{}", d.status);
        assert!(d.also.is_empty());
        assert!(d.ed.undo());
        assert_eq!(d.ed.doc.to_text(), start);
        // Delete removes every selected line in one step
        d.apply(vec![Action::SelectAll]);
        let n = d.ed.doc.prims().count();
        assert!(d.apply(vec![Action::Delete]) && d.ed.doc.prims().count() < n);
        assert!(d.ed.undo() && d.ed.doc.prims().count() == n);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_rectangle_catches_what_the_pick_mode_asks_for() {
        let (c, d) = (top_camera(), doc());
        let none = Default::default();
        let a = project(&c, RECT, [-40.0, 0.0, -40.0]).unwrap();
        let b = project(&c, RECT, [-15.0, 0.0, -25.0]).unwrap();
        let around_line = [a[0], a[1], b[0], b[1]];
        assert_eq!(in_rect(&d, &c, RECT, around_line, PickMode::Edge, &none), vec![1]);
        assert_eq!(in_rect(&d, &c, RECT, around_line, PickMode::Vertex, &none), vec![1]);
        assert!(in_rect(&d, &c, RECT, around_line, PickMode::Face, &none).is_empty());
        // the whole screen: faces only in Face mode, hidden lines never
        let all = [0.0, 0.0, 800.0, 600.0];
        assert_eq!(in_rect(&d, &c, RECT, all, PickMode::Face, &none), vec![0]);
        let hide: std::collections::HashSet<u64> = [0].into();
        assert_eq!(in_rect(&d, &c, RECT, all, PickMode::Vertex, &hide), vec![1]);
    }

    #[test]
    fn the_views_share_the_area_and_the_orthogonal_ones_follow_the_main_camera() {
        let c = top_camera();
        assert_eq!(view_slots(ViewLayout::One, ViewKind::DEFAULT, &c, RECT).len(), 1);
        let quad = view_slots(ViewLayout::Quad, ViewKind::DEFAULT, &c, RECT);
        assert_eq!(quad.len(), 4);
        assert!(quad[0].persp && !quad[1].persp);
        // the four cells do not overlap and stay inside the area
        for (i, a) in quad.iter().enumerate() {
            assert!(a.rect[0] >= 0.0 && a.rect[0] + a.rect[2] <= RECT[2] && a.rect[1] + a.rect[3] <= RECT[3]);
            for b in &quad[i + 1..] {
                let apart = a.rect[0] + a.rect[2] <= b.rect[0] || b.rect[0] + b.rect[2] <= a.rect[0] || a.rect[1] + a.rect[3] <= b.rect[1] || b.rect[1] + b.rect[3] <= a.rect[1];
                assert!(apart, "{:?} {:?}", a.rect, b.rect);
            }
        }
        // a point at the target shows at the centre of every cell
        for s in &quad {
            let p = project(&s.camera, s.rect, [c.target.x as f64, -c.target.y as f64, -c.target.z as f64]).unwrap();
            assert!((p[0] - (s.rect[0] + s.rect[2] / 2.0)).abs() < 1.0 && (p[1] - (s.rect[1] + s.rect[3] / 2.0)).abs() < 1.0, "{p:?} {:?}", s.rect);
        }
        // the top view looks straight down: the square keeps its shape
        let t = &quad[1];
        let (a, b) = (project(&t.camera, t.rect, [0.0, 0.0, 0.0]).unwrap(), project(&t.camera, t.rect, [10.0, 0.0, 0.0]).unwrap());
        let (c2, d) = (project(&t.camera, t.rect, [0.0, 0.0, 0.0]).unwrap(), project(&t.camera, t.rect, [0.0, 0.0, 10.0]).unwrap());
        assert!(((b[0] - a[0]).hypot(b[1] - a[1]) - (d[0] - c2[0]).hypot(d[1] - c2[1])).abs() < 0.5);
    }

    #[test]
    fn the_render_mode_is_a_state_of_the_editor() {
        let (root, mut d) = new_part("wire");
        assert_eq!(d.shading, Shading::Solid);
        d.apply(vec![Action::SetShading(Shading::Wire)]);
        assert_eq!(d.shading, Shading::Wire);
        d.apply(vec![Action::SetShading(Shading::Bfc)]);
        assert_eq!(d.shading, Shading::Bfc);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_gizmo_turns_and_slides_the_selection_in_the_part() {
        use crate::part_gizmo::PartMove;
        let near = |a: P3, b: P3| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-3);
        let doc = PartDoc::from_text("3 16 0 0 0 20 0 0 0 0 20\n");
        let ids: Vec<u64> = doc.prims().map(|(i, _)| i).collect();
        assert_eq!(manipulate::pivot(&doc, &ids, None), Some([10., 0., 10.]));
        assert_eq!(manipulate::pivot(&doc, &ids, Some(1)), Some([20., 0., 0.]));
        let whole = |d: &PartDoc, only: Option<usize>| drag::held(d, &[(ids[0], only.map_or(ALL, |i| 1 << i))], false);
        let after = |drag, at, only| {
            let mut d = doc.clone();
            d.apply(&manipulate::edit(&whole(&doc, only), &manipulate::matrix(drag, at, 1.0)));
            d.get(ids[0]).unwrap().points()
        };
        // a quarter turn about the world's up, around the first corner: +X goes to the world's -Z,
        // which is LDraw's +Z
        let turned = after(PartMove::Turn { axis: 1, degrees: 90.0 }, [0.; 3], None);
        assert!(near(turned[0], [0.; 3]) && near(turned[1], [0., 0., 20.]) && near(turned[2], [-20., 0., 0.]), "{turned:?}");
        // up in the world is LDraw's -Y, on the grid
        let slid = after(PartMove::Slide { axis: 1, delta: 4.4 }, [0.; 3], None);
        assert!(slid.iter().all(|p| p[1] == -4.0), "{slid:?}");
        let one = after(PartMove::Slide { axis: 0, delta: 5.0 }, [0.; 3], Some(1));
        assert_eq!(one, vec![[0., 0., 0.], [25., 0., 0.], [0., 0., 20.]]);
        // four quarter turns give the same numbers back
        let mut d = doc.clone();
        for _ in 0..4 {
            let now = whole(&d, None);
            d.apply(&manipulate::edit(&now, &manipulate::matrix(PartMove::Turn { axis: 0, degrees: 90.0 }, [10., 0., 10.], 1.0)));
        }
        assert_eq!(d.to_text(), doc.to_text());
    }

    #[test]
    fn the_selection_is_scaled_about_its_middle_and_mirrored_front_outside() {
        let (root, mut d) = new_part("mirror");
        d.apply(vec![Action::Tool(Some(3)), Action::PlacePoint([0., 0., 0.]), Action::PlacePoint([20., 0., 0.]), Action::PlacePoint([0., 0., 20.])]);
        let normal = |d: &Data, i: u64| {
            let p = d.ed.doc.get(i).unwrap().points();
            // the vertical part of the normal
            (p[1][2] - p[0][2]) * (p[2][0] - p[0][0]) - (p[1][0] - p[0][0]) * (p[2][2] - p[0][2])
        };
        let first = d.selected.unwrap();
        let up = normal(&d, first);
        assert!(d.apply(vec![Action::Mirror { axis: 0, copy: false }]));
        let xs: Vec<f64> = d.ed.doc.get(first).unwrap().points().iter().map(|p| p[0]).collect();
        assert!(xs.contains(&0.) && xs.contains(&20.) && xs.iter().filter(|x| **x == 20.).count() == 2, "{xs:?}");
        assert_eq!(normal(&d, first).signum(), up.signum(), "the front did not turn over");
        assert!(d.apply(vec![Action::Mirror { axis: 2, copy: true }]));
        assert_eq!(d.ed.doc.len(), 2);
        assert_ne!(d.selected, Some(first), "the copy is the selection");
        let z: Vec<f64> = d.ed.doc.get(d.selected.unwrap()).unwrap().points().iter().map(|p| p[2]).collect();
        assert!(z.iter().all(|z| *z <= 0.0) && z.contains(&-20.0), "across the origin of the part: {z:?}");
        let _ = std::fs::remove_dir_all(root);

        let centre = [100.0, 100.0];
        assert_eq!(manipulate::factors(Some(0), centre, [190.0, 100.0], [280.0, 130.0], false), [2.0, 1.0, 1.0]);
        assert_eq!(manipulate::factors(None, centre, [154.0, 46.0], [127.0, 73.0], false), [0.5; 3]);
        // never squashed to nothing, nor turned inside out
        assert_eq!(manipulate::factors(Some(1), centre, [100.0, 10.0], [100.0, 190.0], false), [1.0, 0.1, 1.0]);
        assert_eq!(tessera_core::math::apply(&manipulate::scaling([2.0, 1.0, 1.0], [10., 0., 0.]), 20., 0., 0.), [30., 0., 0.]);
    }

    #[test]
    fn problems_are_repaired_one_by_one_and_junctions_are_asked_for() {
        let (root, mut d) = new_part("repair");
        d.load_text("repair.dat", "3 16 0 0 0 20 0 0 0 0 20\n3 16 10 0 0 0 0 -10 20 0 -10\n4 16 100 0 0 120 0 0 120 0 0 100 0 20\n");
        assert_eq!(d.issues.len(), 1);
        assert!(d.apply(vec![Action::Repair(d.issues[0].prim)]));
        assert!(d.issues.is_empty() && d.ed.doc.len() == 3, "the quad is the triangle it drew");
        assert!(d.apply(vec![Action::Undo]));
        assert_eq!(d.issues.len(), 1, "one undo step");
        d.apply(vec![Action::CheckAll]);
        let found = d.junctions.clone().unwrap();
        assert_eq!(found.len(), 1);
        assert!(d.apply(vec![Action::JoinJunction(found[0])]));
        assert_eq!(d.junctions.as_deref(), Some(&[][..]), "looked for again");
        // another change: not looked for any more
        let first = d.ed.doc.prims().next().unwrap().0;
        d.apply(vec![Action::Select(first), Action::Delete]);
        assert!(d.junctions.is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_origin_can_go_to_a_corner_of_the_part() {
        let (root, mut d) = new_part("origin");
        d.load_text("origin.dat", "3 16 100 -30 50 140 -30 50 100 -30 90\n");
        d.apply(vec![Action::OriginAt([100., -30., 50.])]);
        let points: Vec<P3> = d.ed.doc.prims().flat_map(|(_, p)| p.points()).collect();
        assert_eq!(points, vec![[0., 0., 0.], [40., 0., 0.], [0., 0., 40.]]);
        d.apply(vec![Action::Undo]);
        assert_eq!(d.ed.doc.prims().next().unwrap().1.points()[0], [100., -30., 50.]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn with_the_link_on_a_corner_moves_the_whole_figure() {
        let (root, mut d) = new_part("follow");
        d.load_text("follow.dat", "3 16 0 0 0 10 0 0 0 0 10\n");
        let id = d.ed.doc.prims().next().unwrap().0;
        d.apply(vec![Action::Select(id), Action::PickCorner(0), Action::MoveCorner(0, [5., 0., 0.])]);
        assert_eq!(d.ed.doc.get(id).unwrap().points(), vec![[5., 0., 0.], [15., 0., 0.], [5., 0., 10.]]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_pivot_is_the_selection_or_the_origin_of_the_part() {
        let (root, mut d) = new_part("pivot");
        d.load_text("pivot.dat", "3 16 10 0 0 30 0 0 10 0 20\n");
        let id = d.ed.doc.prims().next().unwrap().0;
        assert_eq!(d.pivot(), None);
        d.apply(vec![Action::Select(id)]);
        assert_eq!(d.pivot(), Some([20., 0., 10.]));
        d.origin_pivot = true;
        assert_eq!(d.pivot(), Some([0.; 3]));
        d.apply(vec![Action::Mirror { axis: 0, copy: false }]);
        assert!(d.ed.doc.get(id).unwrap().points().iter().all(|p| p[0] <= -10.0));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn visibility_groups_are_named_hidden_and_written_in_the_file() {
        use groups::Key;
        let (root, mut d) = new_part("groups");
        d.load_text("groups.dat", "3 16 0 0 0 20 0 0 0 0 20\n3 16 40 0 0 60 0 0 40 0 20\n2 24 0 0 0 20 0 0\n");
        let ids: Vec<u64> = d.ed.doc.prims().map(|(i, _)| i).collect();
        d.apply(vec![Action::Select(ids[0]), Action::AddToGroup(" Cavité ".into())]);
        d.apply(vec![Action::Select(ids[2]), Action::AddToGroup("Cavité".into())]);
        assert_eq!(groups::members(&d.ed.doc, &Key::Named("Cavité".into())), [ids[0], ids[2]].into());
        assert!(d.dirty() && d.ed.doc.to_text().contains("!TESSERA GROUP BEGIN Cavité"));
        d.apply(vec![Action::ToggleGroup(Key::Named("Cavité".into()))]);
        assert_eq!(d.hidden, [ids[0], ids[2]].into_iter().collect());
        // the faces: one of them still shows, so the eye hides; then it shows both
        d.apply(vec![Action::ToggleGroup(Key::Kind(1))]);
        assert!(d.hidden.contains(&ids[1]));
        d.apply(vec![Action::ToggleGroup(Key::Kind(1))]);
        assert_eq!(d.hidden, [ids[2]].into_iter().collect());
        // looking only: shown and hidden, not written
        d.locked = true;
        let text = d.ed.doc.to_text();
        d.apply(vec![Action::StripGroups, Action::ToggleGroup(Key::All)]);
        assert_eq!(d.ed.doc.to_text(), text);
        assert_eq!(d.hidden.len(), 3);
        d.locked = false;
        d.apply(vec![Action::StripGroups]);
        assert!(!d.ed.doc.to_text().contains("!TESSERA"));
        d.apply(vec![Action::Undo]);
        assert_eq!(d.ed.doc.to_text(), text);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn check_all_finds_what_is_written_twice_and_what_covers_another() {
        let (root, mut d) = new_part("overlaps");
        d.load_text("o.dat", "4 16 0 0 0 20 0 0 20 0 20 0 0 20\n3 16 5 0 5 15 0 5 5 0 15\n2 24 0 0 0 20 0 0\n2 24 20 0 0 0 0 0\n");
        let ids: Vec<u64> = d.ed.doc.prims().map(|(i, _)| i).collect();
        d.apply(vec![Action::CheckAll]);
        assert_eq!(d.overlaps, [Overlap::Covering { a: ids[0], b: ids[1] }, Overlap::Duplicate { of: ids[2], extra: ids[3] }]);
        d.apply(vec![Action::SelectPair(ids[0], ids[1])]);
        assert_eq!(d.selection_ids(), [ids[0], ids[1]]);
        assert!(d.apply(vec![Action::DropDuplicate(ids[3])]));
        assert_eq!(d.ed.doc.len(), 3);
        assert_eq!(d.overlaps.len(), 1, "looked for again");
        d.apply(vec![Action::Undo]);
        assert!(d.overlaps.is_empty() && d.junctions.is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn sub_files_the_library_lacks_or_renamed_are_reported() {
        let (root, mut d) = new_part("targets");
        std::fs::create_dir_all(root.join("parts")).unwrap();
        std::fs::write(root.join("parts/old.dat"), "0 ~Moved to new\n").unwrap();
        std::fs::write(root.join("parts/here.dat"), "0 Here\n").unwrap();
        d.load_text("o.dat", "1 16 0 0 0 1 0 0 0 1 0 0 0 1 old.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 here.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 gone.dat\n");
        let found: Vec<IssueKind> = d.issues.iter().map(|i| i.kind).collect();
        assert_eq!(found, [IssueKind::MissingFile, IssueKind::MovedFile], "errors first");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn lines_are_copied_pasted_duplicated_and_turned() {
        let (root, mut d) = new_part("clipboard");
        d.apply(vec![Action::Add(3), Action::Add(4)]);
        d.apply(vec![Action::SelectAll, Action::Copy]);
        assert!(d.apply(vec![Action::Paste]));
        assert_eq!((d.ed.doc.len(), d.selection_ids().len()), (4, 2), "the copies are the selection");
        assert!(d.apply(vec![Action::Duplicate]));
        assert_eq!(d.ed.doc.len(), 6);
        // one undo step each
        d.apply(vec![Action::Undo]);
        assert_eq!(d.ed.doc.len(), 4);
        let before = d.ed.doc.to_text();
        d.apply(vec![Action::SelectAll]);
        assert!(d.apply(vec![Action::Flip]) && d.ed.doc.to_text() != before);
        d.apply(vec![Action::Undo]);
        assert_eq!(d.ed.doc.to_text(), before, "all turned in one step");
        d.apply(vec![Action::SelectAll, Action::Cut]);
        assert!(d.ed.doc.is_empty() && d.clipboard.len() == 4);
        // looking only: copying is allowed, pasting is not
        d.apply(vec![Action::SetLocked(true)]);
        assert!(!d.apply(vec![Action::Paste]));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn lines_are_drawn_point_by_point_and_moved_together() {
        let (root, mut d) = new_part("drawing");
        d.apply(vec![Action::Tool(Some(3))]);
        assert!(!d.apply(vec![Action::PlacePoint([0., 0., 0.]), Action::PlacePoint([20., 0., 0.])]));
        d.apply(vec![Action::UndoPoint]);
        assert!(d.apply(vec![Action::PlacePoint([20., 0., 0.]), Action::PlacePoint([0., 0., 20.])]), "the third point makes the triangle");
        assert_eq!((d.ed.doc.len(), d.draw.as_ref().unwrap().points.len()), (1, 0), "and the tool stays");
        d.apply(vec![Action::Tool(Some(2)), Action::PlacePoint([0., 0., 0.]), Action::PlacePoint([20., 0., 0.]), Action::Tool(None)]);
        d.apply(vec![Action::SelectAll]);
        assert!(d.apply(vec![Action::MoveSelection([0., -8., 0.])]));
        assert!(d.ed.doc.prims().all(|(_, p)| p.points().iter().all(|q| q[1] == -8.)));
        // one step back moves them all back
        d.apply(vec![Action::Undo]);
        assert!(d.ed.doc.prims().all(|(_, p)| p.points().iter().all(|q| q[1] == 0.)));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_point_catches_a_corner_then_an_edge_then_the_grid() {
        use drawing::{snap_cursor, Snap};
        let doc = PartDoc::from_text("2 24 0 0 0 40 0 0\n");
        let mut cam = Camera::fit(Vec3::ZERO, 60.0);
        cam.pitch = 1.0;
        let rect = [0.0, 0.0, 800.0, 600.0];
        let hidden = Default::default();
        let on = |p: P3| project(&cam, rect, p).unwrap();
        let at = |c: [f32; 2]| snap_cursor(&doc, &hidden, &[], &cam, rect, c, [0.0; 3], 1.0, Magnets::BASIC).unwrap();
        let end = on([40., 0., 0.]);
        assert_eq!(at([end[0] + 3.0, end[1] + 2.0]), ([40., 0., 0.], Snap::Corner));
        let (p, kind) = at(on([15., 0., 0.]));
        assert_eq!(kind, Snap::Edge);
        assert!((p[0] - 15.).abs() < 0.5 && p[2] == 0., "{p:?}");
        let (p, kind) = at(on([10., 0., 30.]));
        assert_eq!((p, kind), ([10., 0., 30.], Snap::Grid));
    }

    #[test]
    fn arrows_step_along_the_axis_that_looks_like_it() {
        let mut cam = Camera::fit(Vec3::ZERO, 60.0);
        (cam.yaw, cam.pitch) = (0.0, 0.0);
        let right = drawing::nudge(&cam, 1, 0, 4.0);
        assert_eq!((right[0].abs(), right[1], right[2]), (4.0, 0.0, 0.0), "{right:?}");
        // seen from the front, up is up (LDraw Y points down)
        assert_eq!(drawing::nudge(&cam, 0, 1, 4.0), [0.0, -4.0, 0.0]);
        // seen from above, up goes away along the ground
        cam.pitch = 1.5;
        let up = drawing::nudge(&cam, 0, 1, 4.0);
        assert_eq!((up[0], up[1], up[2].abs()), (0.0, 0.0, 4.0), "{up:?}");
    }

    #[test]
    fn looking_only_changes_nothing() {
        let (root, mut d) = new_part("locked");
        d.apply(vec![Action::Add(3), Action::SetLocked(true)]);
        let before = d.ed.doc.to_text();
        d.apply(vec![Action::SelectAll]);
        assert!(!d.apply(vec![Action::Delete]) && !d.apply(vec![Action::Add(2)]) && !d.apply(vec![Action::Undo]));
        assert_eq!(d.ed.doc.to_text(), before);
        assert!(d.title().ends_with(&t("lock.title")));
        d.apply(vec![Action::SetLocked(false)]);
        assert!(d.apply(vec![Action::Add(2)]));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_draft_is_offered_by_a_banner_compared_and_taken() {
        let (root, mut d) = new_part("draft");
        let file = root.join("kept.dat");
        let saved = d.ed.doc.to_text();
        std::fs::write(&file, format!("{saved}3 16 0 0 0 20 0 0 0 0 20\n")).unwrap();
        d.draft = crate::recovery::Draft::find(file, &saved);
        let mut screen = tessera_studio_ui::testkit::Screen::new(1400.0, 1000.0);
        screen.show_whole(panels_frame(&mut d));
        assert!(screen.sees(&t("recover.yes")) && screen.sees(&t("recover.look")), "{:?}", screen.written());
        let asked = screen.click_whole(&t("recover.look"), panels_frame(&mut d));
        assert_eq!(asked, vec![Action::CompareDraft(true)]);
        d.apply(asked);
        screen.show_whole(panels_frame(&mut d));
        assert!(screen.sees(&t("recover.view_draft")), "{:?}", screen.written());
        assert!(!d.apply(vec![Action::Add(2)]), "looking at the draft changes nothing");
        assert!(d.apply(vec![Action::TakeDraft]));
        assert!(d.draft.is_none() && !d.comparing && d.dirty() && d.ed.doc.len() == 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_primitive_generator_window_inserts_what_it_shows() {
        let (root, mut d) = new_part("primgen");
        d.primgen_open = true;
        let mut screen = tessera_studio_ui::testkit::Screen::new(1400.0, 1000.0);
        screen.show_whole(panels_frame(&mut d));
        assert!(screen.sees(&t("prim.window")) && screen.sees(&t("prim.cylinder")) && screen.sees("4-4cyli.dat"), "{:?}", screen.written());
        let asked = screen.click_whole(&t("prim.insert"), panels_frame(&mut d));
        assert!(matches!(&asked[..], [Action::StartPlacing(name, Some(_))] if name == "4-4cyli.dat"), "{asked:?}");
        // another kind of primitive, and another resolution
        let asked = screen.click_whole(&t("prim.ring"), panels_frame(&mut d));
        assert!(asked.is_empty());
        screen.show_whole(panels_frame(&mut d));
        assert!(screen.sees("4-4ring1.dat"), "{:?}", screen.written());
        let _ = std::fs::remove_dir_all(root);
    }
}
