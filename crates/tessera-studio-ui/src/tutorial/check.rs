//! What the studio can observe, and the conditions a step is checked against.
//!
//! The conditions are a closed list: a pack picks from it and cannot add one. Each is a small pure function of a [`Snapshot`] (what
//! the application looks like at this moment) and of the [`Baseline`] taken when the step began, so a condition is tested without a window.

use super::pack::RawCheck;
use crate::shell::ModeId;
use std::collections::{HashMap, HashSet};

/// The state of the application a condition may look at. A mode fills the part of it it knows; the rest stays empty.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub mode: Option<ModeId>,
    /// The editor is on its part screen.
    pub part_editor: bool,
    /// The active tool, by name (`move`, `rotate`...).
    pub tool: Option<String>,
    /// The part files of the selected lines.
    pub selected: Vec<String>,
    /// How many times each part file is placed in the file being edited.
    pub placed: HashMap<String, usize>,
    /// How the views of the part editor are laid out (`one`, `two`, `quad`).
    pub layout: Option<String>,
    /// The corners of the quads of the part being edited.
    pub quads: Vec<[[f64; 3]; 4]>,
    /// Its sub-files: name, position, size along each axis.
    pub refs: Vec<(String, [f64; 3], [f64; 3])>,
    /// Its edge lines.
    pub edges: usize,
    /// The camera was moved (orbit, pan, zoom) since the step began.
    pub camera_moved: bool,
    /// The camera turned round the model, moved sideways, or came closer or went farther (since the step began).
    pub camera_orbited: bool,
    pub camera_panned: bool,
    pub camera_zoomed: bool,
    /// The name of the camera preset in use (`iso`, `front`...).
    pub view: Option<String>,
    /// The panels that are open.
    pub panels: HashSet<String>,
    /// Shortcuts pressed during this frame (`R`, `F`...).
    pub keys: Vec<String>,
    /// Anchors activated (clicked) during this frame.
    pub clicks: Vec<String>,
}

/// What was true when the step began (counts are compared with it).
#[derive(Debug, Clone, Default)]
pub struct Baseline {
    pub placed: HashMap<String, usize>,
    pub edges: usize,
}

impl Baseline {
    pub fn of(s: &Snapshot) -> Baseline {
        Baseline { placed: s.placed.clone(), edges: s.edges }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Condition {
    Mode(ModeId),
    Tool(String),
    /// Exactly this many lines are selected.
    Selected(usize),
    SelectedPart(String),
    /// At least `min` more of this part than when the step began.
    PartAdded { part: String, min: usize },
    /// At least `min` of this part in the file.
    PartCount { part: String, min: usize },
    Layout(String),
    /// A quad with these four corners (in any order) for each of the list.
    QuadsAt(Vec<[[f64; 3]; 4]>),
    /// A sub-file of this name at each place, with these sizes when given.
    RefsAt { part: String, at: Vec<[f64; 3]>, scale: Option<[f64; 3]> },
    /// At least this many more edge lines than when the step began.
    EdgesAdded(usize),
    CameraMoved,
    CameraOrbited,
    CameraPanned,
    CameraZoomed,
    View(String),
    PanelOpen(String),
    KeyPressed(String),
    Clicked(String),
    /// A condition of a newer version: never true, the step is played by hand.
    Unknown,
}

impl Condition {
    pub fn from_raw(c: &RawCheck) -> Condition {
        if let Some(m) = &c.mode {
            return ModeId::parse(m).map(Condition::Mode).unwrap_or(Condition::Unknown);
        }
        if let Some(t) = &c.tool {
            return Condition::Tool(t.clone());
        }
        if let Some(n) = c.selected {
            return Condition::Selected(n);
        }
        if let Some(p) = &c.selected_part {
            return Condition::SelectedPart(p.clone());
        }
        if let Some(p) = &c.part_added {
            return Condition::PartAdded { part: p.clone(), min: c.min.unwrap_or(1) };
        }
        if let Some(p) = &c.part_count {
            return Condition::PartCount { part: p.clone(), min: c.min.unwrap_or(1) };
        }
        if let Some(l) = &c.layout {
            return Condition::Layout(l.clone());
        }
        if let Some(q) = &c.quads_at {
            return Condition::QuadsAt(q.clone());
        }
        if let Some(r) = &c.refs_at {
            return Condition::RefsAt { part: r.part.clone(), at: r.at.clone(), scale: r.scale };
        }
        if let Some(n) = c.edges_added {
            return Condition::EdgesAdded(n);
        }
        if c.camera_moved == Some(true) {
            return Condition::CameraMoved;
        }
        if c.camera_orbited == Some(true) {
            return Condition::CameraOrbited;
        }
        if c.camera_panned == Some(true) {
            return Condition::CameraPanned;
        }
        if c.camera_zoomed == Some(true) {
            return Condition::CameraZoomed;
        }
        if let Some(v) = &c.view {
            return Condition::View(v.clone());
        }
        if let Some(p) = &c.panel_open {
            return Condition::PanelOpen(p.clone());
        }
        if let Some(k) = &c.key_pressed {
            return Condition::KeyPressed(k.clone());
        }
        if let Some(a) = &c.clicked {
            return Condition::Clicked(a.clone());
        }
        Condition::Unknown
    }

    /// For a condition about several things: how many are there, out of how many.
    pub fn progress(&self, s: &Snapshot) -> Option<(usize, usize)> {
        const NEAR: f64 = 0.5;
        let near = |a: &[f64; 3], b: &[f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() <= NEAR);
        match self {
            Condition::QuadsAt(want) => {
                let there = |q: &[[f64; 3]; 4]| s.quads.iter().any(|have| q.iter().all(|c| have.iter().any(|h| near(c, h))));
                Some((want.iter().filter(|q| there(q)).count(), want.len()))
            }
            Condition::RefsAt { part, at, scale } => {
                let there = |p: &[f64; 3]| {
                    s.refs.iter().any(|(name, pos, size)| same_part(name, part) && near(p, pos) && scale.is_none_or(|w| (0..3).all(|k| (w[k].abs() - size[k].abs()).abs() <= 0.01)))
                };
                Some((at.iter().filter(|p| there(p)).count(), at.len()))
            }
            _ => None,
        }
    }

    /// Whether the condition holds now.
    pub fn holds(&self, s: &Snapshot, base: &Baseline) -> bool {
        match self {
            Condition::Mode(m) => s.mode == Some(*m),
            Condition::Tool(t) => s.tool.as_deref() == Some(t.as_str()),
            Condition::Selected(n) => s.selected.len() == *n,
            Condition::SelectedPart(p) => s.selected.iter().any(|x| same_part(x, p)),
            Condition::PartAdded { part, min } => count(&s.placed, part) >= count(&base.placed, part) + min,
            Condition::PartCount { part, min } => count(&s.placed, part) >= *min,
            Condition::Layout(l) => s.layout.as_deref() == Some(l.as_str()),
            Condition::QuadsAt(_) | Condition::RefsAt { .. } => self.progress(s).is_some_and(|(done, all)| done == all),
            Condition::EdgesAdded(n) => s.edges >= base.edges + n,
            Condition::CameraMoved => s.camera_moved,
            Condition::CameraOrbited => s.camera_orbited,
            Condition::CameraPanned => s.camera_panned,
            Condition::CameraZoomed => s.camera_zoomed,
            Condition::View(v) => s.view.as_deref() == Some(v.as_str()),
            Condition::PanelOpen(p) => s.panels.contains(p),
            Condition::KeyPressed(k) => s.keys.iter().any(|x| x.eq_ignore_ascii_case(k)),
            Condition::Clicked(a) => s.clicks.iter().any(|x| x == a),
            Condition::Unknown => false,
        }
    }
}

/// Part files are compared by name without case or `.dat` (`3020`, `3020.dat`).
fn same_part(a: &str, b: &str) -> bool {
    norm(a) == norm(b)
}

fn norm(p: &str) -> String {
    p.trim().to_ascii_lowercase().trim_end_matches(".dat").rsplit(['\\', '/']).next().unwrap_or("").to_string()
}

fn count(m: &HashMap<String, usize>, part: &str) -> usize {
    m.iter().filter(|(k, _)| same_part(k, part)).map(|(_, v)| *v).sum()
}
