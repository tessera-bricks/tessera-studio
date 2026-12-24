//! The part editor's tools (Tools menu): one floating panel per operation of `tessera_core::partedit::ops`,
//! with its options, a line saying what it would do, and Apply.

use crate::i18n::{t, ta};
use tessera_core::partedit::adjacency::{edge_key, key, Mesh};
use tessera_core::partedit::ops::*;
use tessera_core::partedit::select::{Mode, Selection};
use tessera_core::partedit::PartDoc;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Op {
    Edger(EdgerParams),
    Rectifier(RectifierParams),
    Unificator(UnificatorParams),
    TJunction(TJunctionParams),
    Merge(MergeParams),
    Split(SplitParams),
    SplitQuads(SplitQuadsParams),
    Unrectifier(UnrectifierParams),
    Orient(OrientParams),
    Symmetry(SymmetryParams),
    Round(RoundParams),
    Shell(ShellParams),
    Extrude(ExtrudeParams),
}

/// What an edit would change, to be drawn over the part before it is applied.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Preview {
    /// Lines the edit removes or rewrites.
    pub gone: Vec<tessera_core::partedit::Prim>,
    /// Lines it adds, or writes instead.
    pub new: Vec<tessera_core::partedit::Prim>,
}

impl Preview {
    pub fn of(doc: &PartDoc, edit: &tessera_core::partedit::edit::Edit) -> Preview {
        use tessera_core::partedit::edit::Change;
        let mut v = Preview::default();
        let was = |id: u64, v: &mut Preview| v.gone.extend(doc.get(id).cloned());
        for c in &edit.changes {
            match c {
                Change::Remove(id) => was(*id, &mut v),
                Change::Replace(id, with) => {
                    was(*id, &mut v);
                    v.new.extend(with.iter().cloned());
                }
                Change::Set(id, p) => {
                    was(*id, &mut v);
                    v.new.push(p.clone());
                }
                Change::Add(p) => v.new.push(p.clone()),
            }
        }
        v
    }
}

/// The tool panel being shown, and what it last said it would do.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct OpDialog {
    pub op: Op,
    /// What the tool would do, for the options, the selection and the part it was worked out on.
    shown: Option<((Op, Selection, u32, usize), String)>,
    /// The change it would make, drawn in the 3D view.
    pub preview: Preview,
}

impl OpDialog {
    /// The panel for a menu command; its scope starts on the selection when there is one.
    pub fn open(command: &str, has_selection: bool) -> Option<OpDialog> {
        let scope = if has_selection { Scope::Selection } else { Scope::File };
        let op = match command {
            "part.edger" => Op::Edger(EdgerParams { scope, ..Default::default() }),
            "part.rectifier" => Op::Rectifier(RectifierParams { scope, ..Default::default() }),
            "part.merge" => Op::Merge(MergeParams::default()),
            "part.split" => Op::Split(SplitParams { scope, ..Default::default() }),
            "part.split_quads" => Op::SplitQuads(SplitQuadsParams { scope, other_diagonal: false }),
            "part.unrectifier" => Op::Unrectifier(UnrectifierParams { scope, ..Default::default() }),
            "part.unificator" => Op::Unificator(UnificatorParams { scope, ..Default::default() }),
            "part.tjunction" => Op::TJunction(TJunctionParams { scope, ..Default::default() }),
            "part.orient" => Op::Orient(OrientParams::default()),
            "part.symmetry" => Op::Symmetry(SymmetryParams { scope, ..Default::default() }),
            "part.shell" => Op::Shell(ShellParams { scope, ..Default::default() }),
            "part.extrude" => Op::Extrude(ExtrudeParams::default()),
            "part.round" => Op::Round(RoundParams { scope, ..Default::default() }),
            _ => return None,
        };
        Some(OpDialog { op, shown: None, preview: Preview::default() })
    }

    pub fn title(&self) -> String {
        let key = match &self.op {
            Op::Edger(_) => "tool.edger",
            Op::Rectifier(_) => "tool.rectifier",
            Op::Unificator(_) => "tool.unificator",
            Op::TJunction(_) => "tool.tjunction",
            Op::Merge(_) => "tool.merge",
            Op::Split(_) => "tool.split",
            Op::SplitQuads(_) => "tool.split_quads",
            Op::Unrectifier(_) => "tool.unrectifier",
            Op::Round(_) => "tool.round",
            Op::Shell(_) => "tool.shell",
            Op::Extrude(_) => "tool.extrude",
            Op::Orient(_) => "tool.orient",
            Op::Symmetry(_) => "tool.symmetry",
        };
        t(key).trim_end_matches('…').to_string()
    }
}

impl Op {
    pub fn run(&self, doc: &PartDoc, sel: &Selection) -> Result<OpResult, OpError> {
        match self {
            Op::Edger(p) => edger2(doc, sel, p),
            Op::Rectifier(p) => rectifier(doc, sel, p),
            Op::Unificator(p) => unificator(doc, sel, p),
            Op::TJunction(p) => tjunction(doc, sel, p),
            Op::Merge(p) => merge(doc, sel, p),
            Op::Split(p) => split_edges(doc, sel, p),
            Op::SplitQuads(p) => split_quads(doc, sel, p),
            Op::Unrectifier(p) => unrectifier(doc, sel, p),
            Op::Round(p) => round(doc, sel, p),
            Op::Shell(p) => shell(doc, sel, p),
            Op::Extrude(p) => extrude(doc, p),
            Op::Orient(p) => orient(doc, sel, p),
            Op::Symmetry(p) => symmetry(doc, sel, p),
        }
    }
}

/// What the selection of the editor (one line, perhaps one of its corners) is for the tools.
pub(super) fn selection(doc: &PartDoc, selected: Option<u64>, also: &std::collections::BTreeSet<u64>, vertex: Option<usize>, side: Option<usize>) -> Selection {
    // a side picked on a face: that edge alone, not the whole face
    let edge = side.zip(selected).filter(|(_, id)| vertex.is_none() && also.iter().all(|a| a == id)).and_then(|(i, id)| {
        let points = doc.get(id)?.points();
        (points.len() > 2 && i < points.len()).then(|| edge_key(key(points[i], Mesh::EPS), key(points[(i + 1) % points.len()], Mesh::EPS)))
    });
    if let Some(e) = edge {
        let mut s = Selection::new(Mode::Edge);
        s.pick_edge(e, false);
        return s;
    }
    let mut s = Selection::new(if vertex.is_some() { Mode::Vertex } else { Mode::Face });
    for id in also {
        s.pick_prim(*id, true);
    }
    if let Some(id) = selected {
        match vertex.and_then(|i| doc.get(id).and_then(|p| p.points().get(i).copied())) {
            Some(p) => s.pick_vertex(key(p, Mesh::EPS), true),
            None => s.pick_prim(id, true),
        }
    }
    s
}

/// A line of text for the outcome of a tool.
pub(super) fn describe(r: &Result<OpResult, OpError>) -> String {
    match r {
        Ok(r) if r.edit.is_empty() => t("op.nothing"),
        Ok(r) => {
            let counts: Vec<String> = r.report.counts.iter().map(|c| c.to_string()).collect();
            let args: Vec<&str> = counts.iter().map(String::as_str).collect();
            ta(r.report.key, &args)
        }
        Err(OpError::NothingSelected) => t("op.need_selection"),
        Err(OpError::BadParam("thickness")) => t("op.shell.too_thick"),
        Err(OpError::BadParam(p)) => ta("op.bad_param", &[p]),
    }
}

fn scope(ui: &mut egui::Ui, s: &mut Scope) {
    ui.horizontal(|ui| {
        ui.label(t("op.scope"));
        let choices = [(t("op.scope.selection"), true), (t("op.scope.file"), true)];
        let choices: Vec<(&str, bool)> = choices.iter().map(|(l, on)| (l.as_str(), *on)).collect();
        if let Some(i) = tessera_studio_ui::widgets::segmented_sized(ui, egui::vec2(190.0, 26.0), &choices, usize::from(*s == Scope::File)) {
            *s = if i == 0 { Scope::Selection } else { Scope::File };
        }
    });
}

fn number(ui: &mut egui::Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, speed: f64, unit: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(v).range(range).speed(speed).suffix(unit));
    });
}

fn choice<T: PartialEq + Copy>(ui: &mut egui::Ui, label: &str, value: &mut T, options: &[(T, String)]) {
    ui.horizontal(|ui| {
        ui.label(label);
        let cells: Vec<(&str, bool)> = options.iter().map(|(_, l)| (l.as_str(), true)).collect();
        let current = options.iter().position(|(v, _)| v == value).unwrap_or(0);
        if let Some(i) = tessera_studio_ui::widgets::segmented_sized(ui, egui::vec2(96.0 * options.len() as f32, 26.0), &cells, current) {
            *value = options[i].0;
        }
    });
}

/// The options of the tool.
pub(super) fn options(ui: &mut egui::Ui, op: &mut Op) {
    match op {
        Op::Edger(p) => {
            scope(ui, &mut p.scope);
            ui.label(egui::RichText::new(t("op.edger.angle")).strong());
            number(ui, &t("op.edger.af"), &mut p.af, 0.0..=180.0, 0.1, "°");
            number(ui, &t("op.edger.ac"), &mut p.ac, 0.0..=180.0, 0.5, "°");
            number(ui, &t("op.edger.ae"), &mut p.ae, 0.0..=180.0, 0.5, "°");
            p.ac = p.ac.max(p.af);
            p.ae = p.ae.max(p.ac);
            ui.checkbox(&mut p.extended_range, t("op.edger.extended"));
            ui.checkbox(&mut p.condline_on_quads, t("op.edger.quads"));
            choice(ui, &t("op.edger.open"), &mut p.unmatched, &[(Unmatched::Matched, t("op.edger.open.ignore")), (Unmatched::Both, t("op.edger.open.add")), (Unmatched::OnlyOpen, t("op.edger.open.only"))]);
            number(ui, &t("op.distance"), &mut p.equal_distance, 0.0..=10.0, 0.0005, " LDU");
        }
        Op::Rectifier(p) => {
            scope(ui, &mut p.scope);
            number(ui, &t("op.rect.angle"), &mut p.max_angle, 0.0..=10.0, 0.05, "°");
            ui.checkbox(&mut p.pair_triangles, t("op.rect.pair"));
            ui.checkbox(&mut p.to_rect, t("op.rect.to_rect"));
            ui.add_enabled_ui(p.to_rect, |ui| {
                ui.checkbox(&mut p.no_rect_on_adjacent_condlines, t("op.rect.nocond"));
                ui.checkbox(&mut p.no_decimals_in_rect, t("op.rect.nodec"));
            });
            ui.checkbox(&mut p.colourise, t("op.rect.colour"));
        }
        Op::Unificator(p) => {
            scope(ui, &mut p.scope);
            number(ui, &t("op.uni.threshold"), &mut p.vertex_threshold, 0.0001..=10.0, 0.001, " LDU");
        }
        Op::TJunction(p) => {
            scope(ui, &mut p.scope);
            number(ui, &t("op.tj.distance"), &mut p.distance, 0.0..=5.0, 0.001, " LDU");
            ui.checkbox(&mut p.fix, t("op.tj.fix"));
        }
        Op::Merge(p) => {
            let mut kind = match p.to {
                MergeTo::Average => 0,
                MergeTo::NearestVertex => 1,
                MergeTo::NearestEdge => 2,
                MergeTo::NearestEdgeSplit => 3,
                MergeTo::NearestFace => 4,
                _ => 0,
            };
            for (i, key) in ["op.merge.average", "op.merge.vertex", "op.merge.edge", "op.merge.edge_split", "op.merge.face"].iter().enumerate() {
                ui.radio_value(&mut kind, i, t(key));
            }
            p.to = [MergeTo::Average, MergeTo::NearestVertex, MergeTo::NearestEdge, MergeTo::NearestEdgeSplit, MergeTo::NearestFace][kind];
        }
        Op::Split(p) => {
            scope(ui, &mut p.scope);
            ui.horizontal(|ui| {
                ui.label(t("op.split.fractions"));
                ui.add(egui::DragValue::new(&mut p.fractions).range(2..=100));
            });
        }
        Op::SplitQuads(p) => {
            scope(ui, &mut p.scope);
            choice(ui, &t("op.splitquads.diagonal"), &mut p.other_diagonal, &[(false, "0–2".into()), (true, "1–3".into())]);
        }
        Op::Orient(_) => {
            ui.label(t("op.orient.hint"));
        }
        Op::Symmetry(p) => {
            scope(ui, &mut p.scope);
            choice(ui, &t("op.sym.plane"), &mut p.axis, &[(0, "X".into()), (1, "Y".into()), (2, "Z".into())]);
            number(ui, &t("op.sym.offset"), &mut p.offset, -100000.0..=100000.0, 0.5, " LDU");
            // named by the axis: "X > 0", "X < 0"
            let name = ["X", "Y", "Z"][p.axis.min(2)];
            let at = p.offset;
            choice(ui, &t("op.sym.keep"), &mut p.keep_positive, &[(true, format!("{name} > {at}")), (false, format!("{name} < {at}"))]);
            number(ui, &t("op.distance"), &mut p.precision, 0.0..=1.0, 0.001, " LDU");
        }
        Op::Shell(p) => {
            number(ui, &t("op.shell.thickness"), &mut p.thickness, 0.01..=1000.0, 0.5, " LDU");
            choice(ui, &t("op.shell.way"), &mut p.inward, &[(true, t("op.shell.inward")), (false, t("op.shell.outward"))]);
            scope(ui, &mut p.scope);
            ui.checkbox(&mut p.close_rim, t("op.shell.rim"));
            ui.checkbox(&mut p.flip_inner, t("op.shell.flip"));
            ui.label(egui::RichText::new(t("op.shell.note")).weak());
        }
        Op::Extrude(p) => {
            ui.label(ta("op.extrude.edges", &[&p.edges.len().to_string()]));
            let was = p.direction;
            choice(ui, &t("op.extrude.direction"), &mut p.direction, &[(Direction::X, "X".into()), (Direction::Y, "Y".into()), (Direction::Z, "Z".into()), (Direction::Extend, t("op.extrude.extend"))]);
            if p.direction != was {
                // outward when extending, up along Y (which runs down in LDraw)
                p.distance = if p.direction == Direction::Y { -p.distance.abs() } else { p.distance.abs() };
            }
            number(ui, &t("op.extrude.distance"), &mut p.distance, -10000.0..=10000.0, 0.5, " LDU");
            ui.horizontal(|ui| {
                for (key, size) in [("op.extrude.plate", 8.0), ("op.extrude.brick", 24.0)] {
                    if ui.button(t(key)).clicked() {
                        p.distance = if p.distance < 0.0 { -size } else { size };
                    }
                }
                if ui.button(t("op.extrude.reverse")).clicked() {
                    p.distance = -p.distance;
                }
            });
            ui.checkbox(&mut p.lines, t("op.extrude.lines"));
            ui.checkbox(&mut p.cap, t("op.extrude.cap"));
        }
        Op::Unrectifier(p) => {
            scope(ui, &mut p.scope);
            ui.checkbox(&mut p.split_quads, t("op.unrect.split"));
        }
        Op::Round(p) => {
            scope(ui, &mut p.scope);
            ui.horizontal(|ui| {
                ui.label(t("op.round.decimals"));
                ui.add(egui::DragValue::new(&mut p.decimals).range(0..=9));
            });
        }
    }
}

/// The panel: options, what Apply would do, Apply and Close. Returns `(apply, close)`.
pub(super) fn window(ctx: &egui::Context, dialog: &mut OpDialog, doc: &PartDoc, sel: &Selection, revision: u32) -> (bool, bool) {
    let (mut apply, mut close) = (false, false);
    let mut open = true;
    let title = dialog.title();
    tessera_studio_ui::window_frame::show(ctx, &tessera_studio_ui::window_frame::Spec { id: "part_op", title: &title, width: 400.0 }, &mut open, |ui| {
        use tessera_studio_ui::window_frame as frame;
        frame::body(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        options(ui, &mut dialog.op);
        ui.add_space(4.0);
        // what it would do: worked out again only when something it depends on changed
        let key = (dialog.op.clone(), sel.clone(), revision, doc.len());
        if dialog.shown.as_ref().is_none_or(|(k, _)| *k != key) {
            let result = dialog.op.run(doc, sel);
            dialog.preview = result.as_ref().map(|r| Preview::of(doc, &r.edit)).unwrap_or_default();
            let mut text = describe(&result);
            // the size of the new skin: its faces come first in the preview, before the rim
            if let (Op::Shell(_), Ok(r)) = (&dialog.op, &result) {
                let skin = r.report.counts.first().copied().unwrap_or(0);
                let points: Vec<[f64; 3]> = dialog.preview.new.iter().take(skin).flat_map(|p| p.points()).collect();
                if !points.is_empty() {
                    let size: [String; 3] = std::array::from_fn(|k| {
                        let (lo, hi) = points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p[k]), hi.max(p[k])));
                        format!("{}", ((hi - lo) * 100.0).round() / 100.0)
                    });
                    // X, Z, then the height
                    text += &format!("\n{}", ta("op.shell.size", &[&size[0], &size[2], &size[1]]));
                }
            }
            dialog.shown = Some((key, text));
        }
        ui.label(egui::RichText::new(dialog.shown.as_ref().map(|s| s.1.as_str()).unwrap_or_default()).weak());
        });
        match frame::actions_plain(ui, &[&t("op.close")], &t("op.apply"), true) {
            tessera_studio_ui::widgets::Footer::Main => apply = true,
            tessera_studio_ui::widgets::Footer::Cancel => close = true,
            _ => {}
        }
    });
    (apply, close || !open)
}

#[cfg(test)]
mod side_tests {
    use super::*;

    #[test]
    fn a_picked_side_splits_that_edge_and_not_the_whole_face() {
        let doc = PartDoc::from_text("1 test\n4 16 0 0 0 10 0 0 10 0 10 0 0 10\n");
        let id = doc.prims().next().unwrap().0;
        let none = std::collections::BTreeSet::new();
        let edges = |side| split_edges(&doc, &selection(&doc, Some(id), &none, None, side), &SplitParams::default()).unwrap().report.counts[0];
        assert_eq!((edges(Some(1)), edges(None)), (1, 4));
    }
}
