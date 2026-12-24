//! The editing logic of the application, free of any window: an [`Editor`] over a document plus the
//! geometry knowledge (part boxes, studs) needed to place, move, rotate and pick parts.

mod sections;
mod state;
mod collide;
mod align;
pub use align::{along, Base, GridFrame};
mod place;
mod commands;

use crate::library::LibSource;
use tessera_core::edit::*;
use tessera_core::math::{apply, mul, Mat, IDENTITY};
use tessera_core::model::group_instances;
use tessera_core::{
    build_model_from_text, build_model_with_refs_from_text, normalize_file_name, ColorTable, Document, GeometryBuilder, ModelData, PartInfo,
    PickIndex,
};
use tessera_render::{ghost_colors, GHOST_CODE};
use tessera_studio_ui::tree::{UnofficialView, UNOFFICIAL_COLOR};
use std::collections::{HashMap, HashSet};

mod mirror;
mod threading;
pub use threading::{BallPair, Mouth, Swing, Threaded};

/// Overlap smaller than this (LDU) is contact, not collision.
const COLLISION_EPS: f64 = 0.5;

/// Applies `change` to every id and says whether any of them changed. Unlike `any`, it does not stop at the first one.
fn change_each(ids: &[u64], change: impl FnMut(u64) -> bool) -> bool {
    ids.iter().copied().map(change).filter(|changed| *changed).count() > 0
}

/// What the view does to the unofficial parts of `model`: takes them out, or paints them and ghosts
/// all the others.
pub fn show_unofficial(model: &mut ModelData, unofficial: &HashSet<String>, view: UnofficialView) {
    if unofficial.is_empty() || view == UnofficialView::default() {
        return;
    }
    if view.hidden {
        model.instances.retain(|i| !unofficial.contains(&i.part));
    }
    if view.highlight && !view.hidden {
        for inst in &mut model.instances {
            inst.color = if unofficial.contains(&inst.part) { UNOFFICIAL_COLOR } else { GHOST_CODE };
        }
    }
    model.groups = group_instances(&model.instances);
}

/// Takes the instances `hidden` out of `model` (display only).
pub fn hide_ids(model: &mut ModelData, hidden: &HashSet<u32>) {
    model.instances.retain(|i| !hidden.contains(&i.id));
    model.groups = group_instances(&model.instances);
}

/// Colour used to show the selected part (a direct colour, amber).
pub const HIGHLIGHT: i32 = 0x2FF_B300;

pub struct Workspace {
    pub builder: GeometryBuilder<LibSource>,
    pub colors: ColorTable,
    pub ed: Editor,
    pub unofficial: UnofficialView,
    /// The groups entered, outermost first (see [`Workspace::enter`]).
    trail: Vec<Level>,
    /// The selected lines of the file being edited (parts or sub-models); the last one is the primary.
    selection: Vec<u64>,
    /// Display only, never written to the file: lines not shown, and the ones shown alone.
    hidden: HashSet<u64>,
    /// Lines copied or cut.
    clipboard: Vec<Placed>,
    /// Lines that can be seen but neither picked nor selected, so not changed either.
    locked: HashSet<u64>,
    /// Only the build steps up to this one are shown.
    view_step: Option<u32>,
    /// What each linked mirror and its source said when last made alike: (source, mirror) names.
    mirrors: HashMap<(String, String), (String, String)>,
    /// The step new parts go into (`None`: the last one).
    build_step: Option<u32>,
    /// The step of a horizontal move with the mouse, in LDU (a stud, half a stud, a plate, free).
    pub grid: f64,
    /// In a local edit, draw the rest faintly instead of not at all.
    pub ghost_rest: bool,
    /// Refuse moves, turns and drops that would put a part inside another. Off for Technic, where
    /// axles and pins deliberately pass through beams.
    pub avoid_overlaps: bool,
    /// Moved and turned parts fall (or climb) onto what is under them. Off, they keep their height:
    /// the support is found from the parts' boxes, which does not suit Technic or sub-models.
    pub gravity: bool,
    /// A pin or an axle being dragged is caught by the holes it fits.
    pub snap_connections: bool,
    /// While a part is dragged, lines show where its edges and corners line up with the other parts (and it is caught by them).
    pub guides: bool,
    /// The alignment lines of the drag under way, as segments in the file's frame (Y down); empty when there are none.
    pub guide_lines: Vec<([f64; 3], [f64; 3])>,
    /// The view looks from under the model: a dragged part clips under what is above it.
    pub from_below: bool,
    /// ⌘ is held: free placement, no guides for this drag step (set by the editor).
    pub free_drag: bool,
    /// An edit was refused because it would have put a part exactly on one like it (taken by the
    /// editor to say so).
    pub refused_double: bool,
    /// A line drawn as a ghost: shown where it would go, not yet let go of.
    pub ghost_preview: Vec<u64>,
    /// What the last ball joint pose found to join (see [`BallPair`]).
    pub ball_pair: BallPair,
    /// The pivot the user picked for a line: the line and where.
    pub pivot_choice: Option<(u64, [f64; 3])>,
    /// The pivot of the line a gesture turns, kept for the length of the gesture: the line, where it began, the swing.
    pub swing_cache: Option<(u64, Mat, Swing)>,
    /// Parts shown grey and see-through where a tutorial wants them put (not in the file): part and placement.
    pub target_ghosts: Vec<(String, Mat)>,
    connectors: HashMap<String, std::sync::Arc<Vec<tessera_core::connect::Connector>>>,
    /// The connectors of the parts inside each sub-model, in its own coordinates: kept while the lines stay the same.
    leaf_cache: Option<threading::LeafCache>,
    anchors: HashMap<String, std::sync::Arc<Vec<tessera_core::anchor::Anchor>>>,
    /// The line positions are counted from, when one was taken.
    pub reference: Option<u64>,
    /// A gesture (typing, arrows, a drag in a field) is changing the model: its writes make no undo
    /// step of their own, the one taken when it began covers them.
    pub live: bool,
    sides: HashMap<String, std::sync::Arc<Vec<tessera_core::connect::Connector>>>,
    infos: HashMap<String, Option<PartInfo>>,
    /// The last count of [`Workspace::selection_overlaps`], asked for at every frame: for which lines, and the answer.
    overlaps: Option<(u64, usize, Vec<u64>, usize)>,
}

/// One group entered.
#[derive(Debug, Clone, Copy)]
struct Level {
    /// The file the group's line is in, and the line.
    from: usize,
    line: u64,
    /// The group's file, and where the copy entered is drawn.
    file: usize,
    /// Where the work happens: the copy stood straight, so only moved (see [`Workspace::enter`]).
    frame: Mat,
    /// Where that copy really is in the model.
    place: Mat,
}

/// Two parts of different groups share a volume (see [`Workspace::clash_of`]).
#[derive(Debug, Clone)]
pub struct Clash {
    /// The other part: its line, file and name.
    pub id: u64,
    pub file: usize,
    pub part: String,
    /// The move, in the file of the part, that gets it out (LDU).
    pub way_out: [f64; 3],
}

impl Workspace {
    pub fn new(builder: GeometryBuilder<LibSource>, colors: ColorTable, doc: Document) -> Workspace {
        // the ghost's colour is only ever used by the display
        let colors = ghost_colors(&colors);
        Workspace {
            unofficial: Default::default(),
            trail: Vec::new(),
            builder,
            colors,
            ed: Editor::new(doc),
            selection: Vec::new(),
            hidden: HashSet::new(),
            clipboard: Vec::new(),
            locked: HashSet::new(),
            view_step: None,
            build_step: None,
            mirrors: HashMap::new(),
            grid: STUD_PITCH,
            ghost_rest: true,
            avoid_overlaps: true,
            gravity: true,
            snap_connections: true,
            guides: true,
            guide_lines: Vec::new(),
            free_drag: false,
            from_below: false,
            refused_double: false,
            ghost_preview: Vec::new(),
            ball_pair: BallPair::One,
            pivot_choice: None,
            swing_cache: None,
            target_ghosts: Vec::new(),
            connectors: HashMap::new(),
            leaf_cache: None,
            anchors: HashMap::new(),
            reference: None,
            live: false,
            sides: HashMap::new(),
            overlaps: None,
            infos: HashMap::new(),
        }
    }

    // ------------------------------------------------------------ selection and visibility

    // ------------------------------------------------------------ exact edits (for the assistant)

fn fix_selection(&mut self) {
        let doc = &self.ed.doc;
        self.selection.retain(|id| doc.get(*id).is_some());
    }

    /// The model, and for each of its instances the line of the file being edited that places it
    /// (`None` for what is outside that file).
    fn owned_model(&mut self) -> Result<(ModelData, Vec<Option<u64>>), String> {
        let text = self.ed.doc.to_text();
        let active = self.ed.doc.active();
        let lines: Vec<u64> = self.ed.doc.parts().map(|p| p.id).collect();
        let file = self.ed.doc.file_names().get(active).map(|n| normalize_file_name(n)).unwrap_or_default();
        let r = self.builder.resolver_mut();
        r.clear_local();
        let (model, paths) = build_model_with_refs_from_text(r, &text, Default::default())?;
        let owners = model
            .instances
            .iter()
            .zip(&paths)
            .map(|(inst, path)| {
                // how deep in the tree the file being edited is, above this instance
                let mut chain = vec![inst.node];
                while let Some(parent) = model.nodes.get(chain[chain.len() - 1]).and_then(|n| n.parent) {
                    chain.push(parent);
                }
                chain.reverse();
                let depth = if active == 0 { Some(0) } else { chain.iter().position(|n| model.nodes[*n].name == file) };
                depth.and_then(|d| path.get(d)).and_then(|i| lines.get(*i as usize)).copied()
            })
            .collect();
        // the whole model is turned so that the file being edited stands straight
        let (place, frame) = (self.place(), self.frame());
        let mut model: ModelData = model;
        if place != frame {
            if let Some(back) = inverse(&place) {
                let turn = mul(&frame, &back);
                for inst in &mut model.instances {
                    inst.matrix = mul(&turn, &inst.matrix);
                }
                model.groups = group_instances(&model.instances);
            }
        }
        Ok((model, owners))
    }

    /// The line under a ray (in LDraw space), with the hit distance: tested against the triangles of
    /// what is shown, so a click beside a part, inside its box, goes through it.
    pub fn pick(&mut self, origin: [f64; 3], dir: [f64; 3]) -> Option<(u64, f64)> {
        let (mut model, owners) = self.owned_model().ok()?;
        // a locked part is seen but the click goes through it; so it does through what is around an
        // entered group
        let inside = !self.trail.is_empty();
        if self.unofficial.hidden {
            let found = self.unofficial_among(model.instances.iter().map(|i| i.part.as_str()));
            model.instances.retain(|i| !found.contains(&i.part));
        }
        model.instances.retain(|i| match owners[i.id as usize] {
            Some(id) => self.visibility(id) == Visibility::Shown && !self.is_locked(id),
            None => !inside,
        });
        let index = PickIndex::build(&mut self.builder, &model);
        let (hit, t) = index.pick(&mut self.builder, origin, dir, None)?;
        owners[hit as usize].map(|id| (id, t))
    }

        /// Expands a document into placed parts, using this workspace's library.
    pub fn model(&mut self, doc: &Document) -> Result<ModelData, String> {
        let r = self.builder.resolver_mut();
        r.clear_local();
        build_model_from_text(r, &doc.to_text(), Default::default())
    }

    /// Those of `parts` that are not yet published.
    pub fn unofficial_among<'a>(&mut self, parts: impl Iterator<Item = &'a str>) -> HashSet<String> {
        let resolver = self.builder.resolver_mut();
        parts.filter(|p| resolver.is_unofficial(p)).map(String::from).collect()
    }

    /// What to draw: the unselected parts (the ghosted ones almost clear) and the selected ones in
    /// the highlight colour, apart so that they do not fight; hidden parts are in neither. Every
    /// copy of the file being edited shows the same.
    pub fn display(&mut self) -> Result<Display, String> {
        // the target ghosts are lines for the length of the build, then gone: they are never the file's
        let targets: Vec<(String, Mat)> = self.target_ghosts.clone();
        let temp: Vec<u64> = targets.iter().map(|(part, m)| self.ed.doc.add(part, 16, *m)).collect();
        let built = self.owned_model();
        for id in &temp {
            self.ed.doc.remove(*id);
        }
        let (mut model, owners) = built?;
        let (mut rest, mut selected) = (Vec::new(), Vec::new());
        for inst in &mut model.instances {
            let (seen, is_selected) = match owners[inst.id as usize] {
                Some(id) => (self.visibility(id), self.is_selected(id)),
                // outside the file being edited: "the rest" of a local edit
                None if self.trail.is_empty() => (Visibility::Shown, false),
                None => (if self.ghost_rest { Visibility::Ghost } else { Visibility::Hidden }, false),
            };
            match seen {
                Visibility::Shown if is_selected => selected.push(inst.id),
                Visibility::Shown => rest.push(inst.id),
                Visibility::Ghost => {
                    inst.color = GHOST_CODE;
                    rest.push(inst.id);
                }
                Visibility::Hidden => {}
            }
        }
        for inst in &mut model.instances {
            if owners[inst.id as usize].is_some_and(|id| self.ghost_preview.contains(&id) || temp.contains(&id)) {
                inst.color = GHOST_CODE;
            }
        }
        model.groups = group_instances(&model.instances);
        if self.unofficial != UnofficialView::default() {
            let found = self.unofficial_among(model.instances.iter().map(|i| i.part.as_str()));
            let drawn: HashSet<u32> = model.instances.iter().filter(|i| !(self.unofficial.hidden && found.contains(&i.part))).map(|i| i.id).collect();
            rest.retain(|i| drawn.contains(i));
            selected.retain(|i| drawn.contains(i));
            // hidden parts have left both lists: only the colours are left to change
            show_unofficial(&mut model, &found, UnofficialView { hidden: false, ..self.unofficial });
        }
        let primary: Vec<u32> = selected.iter().copied().filter(|&i| owners[i as usize].is_some_and(|id| self.primary() == Some(id))).collect();
        // the selection keeps its colours: it is shown by an outline
        // the reference part, outlined whether or not it is selected
        let reference: Vec<u32> = rest.iter().chain(&selected).copied().filter(|&i| owners[i as usize].is_some_and(|id| self.reference_line().is_some_and(|r| r.id == id))).collect();
        Ok(Display { rest: model.split(&rest, None).1, selected: model.split(&selected, None).1, primary: model.split(&primary, None).1, reference: model.split(&reference, None).1 })
    }
}

/// The placement that undoes `m`.
fn inverse(m: &Mat) -> Option<Mat> {
    let c = |a: usize, b: usize, d: usize, e: usize| m[a] * m[b] - m[d] * m[e];
    // the adjugate of the turn
    let adj = [c(5, 10, 6, 9), c(2, 9, 1, 10), c(1, 6, 2, 5), c(6, 8, 4, 10), c(0, 10, 2, 8), c(2, 4, 0, 6), c(4, 9, 5, 8), c(1, 8, 0, 9), c(0, 5, 1, 4)];
    let det = m[0] * adj[0] + m[1] * adj[3] + m[2] * adj[6];
    if det.abs() < 1e-9 {
        return None;
    }
    let mut out = *m;
    for row in 0..3 {
        for col in 0..3 {
            out[4 * row + col] = adj[3 * row + col] / det;
        }
        out[4 * row + 3] = -(0..3).map(|k| adj[3 * row + k] / det * m[4 * k + 3]).sum::<f64>();
    }
    Some(out)
}

/// The turn of a placement as three angles in degrees, about the axes seen on screen (X right, Y up,
/// Z toward the viewer): first Z, then X, then Y, so that turning a part flat on the table only
/// changes Y. `None` when the part is mirrored or scaled.
pub fn orientation(m: &Mat) -> Option<[f64; 3]> {
    // the world as drawn is LDraw turned half a turn about X
    let flip = [1.0, -1.0, -1.0];
    let r: [[f64; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| flip[i] * m[4 * i + j] * flip[j]));
    let dot = |a: usize, b: usize| (0..3).map(|k| r[a][k] * r[b][k]).sum::<f64>();
    let det = r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1]) - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0]) + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]);
    let square = (0..3).all(|a| (0..3).all(|b| (dot(a, b) - f64::from(a == b)).abs() < 1e-3));
    if !square || det < 0.0 {
        return None;
    }
    let x = (-r[1][2]).clamp(-1.0, 1.0).asin();
    let (y, z) = if r[1][2].abs() < 0.999_999 { (r[0][2].atan2(r[2][2]), r[1][0].atan2(r[1][1])) } else { ((-r[2][0]).atan2(r[0][0]), 0.0) };
    Some([x, y, z].map(|a| {
        let d = (a.to_degrees() * 1000.0).round() / 1000.0;
        if d <= -180.0 {
            180.0
        } else {
            d + 0.0
        }
    }))
}

/// How a line of the file is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Shown,
    Ghost,
    Hidden,
}

/// The two pictures of the model the editor draws.
pub struct Display {
    pub rest: ModelData,
    pub selected: ModelData,
    /// The primary line, also in `selected`: outlined more heavily.
    pub primary: ModelData,
    /// The reference line, also in `rest` or `selected`: outlined while positions are counted from it.
    pub reference: ModelData,
}

#[cfg(test)]
mod tests;
