//! The panels of the model editor: the tool bar down the left edge, the options bar, the model tree,
//! the properties of the selection and the build steps (mock-up: figcraft, « 12 · Éditeur »).
//!
//! The panels only read an [`EditorView`] made before the frame and answer with [`Action`]s.

use super::{color32, Action};
use crate::number_field::Spec;
use crate::i18n::{t, ta, tn};
use egui::{Color32, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

const AMBER: Color32 = tessera_studio_ui::tokens::ACCENT;

/// What a click in the 3D view does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Tool {
    /// Chooses parts; nothing moves.
    Select,
    /// Chooses and drags parts; arrows on the selection.
    #[default]
    Move,
    /// Rings on the selection.
    Rotate,
    /// Places the part last taken from the palette.
    Add,
    /// A corner, an edge or a face of what moves, then where it goes.
    Align,
    Paint,
    Eyedropper,
}

/// A line of the tree.
#[derive(Debug, Clone)]
pub(crate) struct Row {
    /// The line of the file being edited; `None` for what a sub-model holds (read only).
    pub id: Option<u64>,
    /// For a line inside an open sub-model: the line of the file being edited that places that sub-model. Clicking it selects that line, double-clicking enters the sub-model.
    pub owner: Option<u64>,
    /// The line of the sub-model's own file this row stands for (a part inside an unfolded group).
    pub inner: Option<u64>,
    /// The sub-model this line places, if it is one.
    pub file: Option<String>,
    pub depth: usize,
    pub label: String,
    /// Colour of the swatch (parts only).
    pub rgb: Option<u32>,
    /// « Name (code) » of that colour, for the tooltip of the swatch.
    pub color_label: String,
    /// The part's file name (parts only), and whether its colour is not an official one for it (elements.csv).
    pub part: String,
    pub unavailable: bool,
    pub count: Option<usize>,
    /// Open branch (sub-models of the file being edited).
    pub open: bool,
    pub selected: bool,
    pub hidden: bool,
    pub locked: bool,
    /// Unofficial parts on this line: 1 for such a part, the number inside for a sub-model.
    pub unofficial: usize,
}

/// The primary selected line, for the properties panel.
#[derive(Debug, Clone)]
pub(crate) struct Props {
    pub count: usize,
    pub part: String,
    pub description: String,
    pub color: i32,
    pub color_name: String,
    pub position: [f64; 3],
    /// The position differs between the selected lines on this axis.
    pub mixed: [bool; 3],
    /// `None`: mirrored or scaled, its angles say nothing.
    pub angles: Option<[f64; 3]>,
    /// What `position` is counted from, whether a reference is taken, and whether the axes show.
    pub base: crate::workspace::Base,
    pub referenced: bool,
    pub axes: bool,
    /// The part of another group it runs into, if any.
    pub clash: Option<ClashView>,
}

/// A part of another group that the selected one runs into.
#[derive(Debug, Clone)]
pub(crate) struct ClashView {
    pub id: u64,
    pub file: usize,
    pub part: String,
    /// Name of the group it is in.
    pub file_name: String,
    /// How far it has to move to get out (LDU).
    pub distance: f64,
}

/// What the panels show, read from the document before the frame.
#[derive(Debug, Clone, Default)]
pub(crate) struct EditorView {
    /// Unofficial parts in the file being edited (sub-models included), and how the view shows them.
    pub unofficial_count: usize,
    /// Parts (sub-models opened), different references, sub-models, steps: the tiles of the Model panel.
    pub counts: [usize; 4],
    pub unofficial: tessera_studio_ui::tree::UnofficialView,
    /// How many lines of the file use each colour.
    pub colors_used: Vec<(i32, usize)>,
    /// The same for the selection and what it holds.
    pub colors_sel: Vec<(i32, usize)>,
    pub tool: Tool,
    pub rows: Vec<Row>,
    pub props: Option<Props>,
    /// (steps of the file, the step shown up to).
    pub steps: (u32, Option<u32>),
    /// The parts of each step, and the step new parts go into.
    pub step_sizes: Vec<usize>,
    /// The step of each line of the tree (0 for what a sub-model holds), as `rows`.
    pub row_steps: Vec<u32>,
    pub build_step: Option<u32>,
    pub grid: f64,
    pub angle: f64,
    pub ghost_rest: bool,
    /// The header of the file being edited, and its name.
    pub header: tessera_core::Header,
    pub file_name: String,
    /// The headers of the other model files, for filling their empty fields.
    pub other_headers: Vec<tessera_core::Header>,
}

/// A line taken out of a file in the debugger, kept to be put back.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Ghost {
    pub file: usize,
    /// How many lines of the file come before it now (0-based place of the line that follows it).
    pub at: usize,
    pub text: String,
    /// How many lines the file had when this was last put right: if the file has another number
    /// of lines, something else changed it and the place is no longer known.
    pub lines: usize,
}

/// A small square button drawn by hand (the font has no glyph for these).
fn small_icon(ui: &mut Ui, tip: String, draw: &dyn Fn(&egui::Painter, Rect, Color32)) -> bool {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(22.0, 16.0), Sense::click());
    let col = if r.hovered() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
    if r.hovered() {
        ui.painter().rect_filled(rect, 3.0, Color32::from_white_alpha(14));
    }
    draw(ui.painter(), rect, col);
    r.on_hover_text(tip).clicked()
}

/// A turned-back arrow: the line comes back.
fn draw_rollback(p: &egui::Painter, r: Rect, c: Color32) {
    let (m, rad) = (r.center(), 4.5);
    let pts: Vec<Pos2> = (0..=9).map(|i| {
        let a = (-60.0 + 270.0 * i as f32 / 9.0).to_radians();
        m + egui::vec2(a.cos(), a.sin()) * rad
    }).collect();
    p.add(egui::Shape::line(pts.clone(), Stroke::new(1.5, c)));
    // the head at the start of the arc, pointing back along it
    let tip = pts[0];
    p.line_segment([tip, tip + egui::vec2(-4.0, -0.5)], Stroke::new(1.5, c));
    p.line_segment([tip, tip + egui::vec2(0.0, -4.0)], Stroke::new(1.5, c));
}

/// What names a problem across two analyses.
pub(crate) type IssueKey = (&'static str, usize, Option<usize>, String);

pub(crate) fn issue_key(i: &tessera_core::Issue) -> IssueKey {
    (i.code, i.file, i.line, i.subject.clone())
}

/// The header fields to make blink (a click on a header problem of the debugger): which, and since when.
#[derive(Debug, Clone, Default)]
pub(crate) struct HeaderFlash {
    /// Set at the first frame that draws the header.
    pub start: Option<f64>,
    /// `description`, `Author`, `!LICENSE`, `Name`.
    pub keys: Vec<String>,
}

/// What the History panel keeps: the list and the differences are worked out when the model or the pick changes.
#[derive(Debug, Clone, Default)]
pub(crate) struct HistoryState {
    pub stale: bool,
    /// The text and the file the list was made from.
    pub text: String,
    pub file: Option<std::path::PathBuf>,
    pub available: bool,
    pub versions: Vec<super::versions::Version>,
    pub unsaved: bool,
    pub picked: Option<u64>,
    /// The changed lines since the picked version, with a line of context; None between changes is a gap.
    pub changes: Option<Changes>,
    pub too_big: bool,
    /// The name being typed for a mark, and whether going back is being asked.
    pub name: String,
    pub asking: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Changes {
    pub lines: Vec<Option<(super::versions::Sign, String)>>,
    pub added: usize,
    pub removed: usize,
}

/// The lines that differ, each run with the line before and after it.
pub(crate) fn changed_lines(lines: &[(super::versions::Sign, &str)]) -> Changes {
    use super::versions::Sign;
    let (added, removed) = super::versions::counts(lines);
    let near = |i: usize| lines[i.saturating_sub(1)..(i + 2).min(lines.len())].iter().any(|l| l.0 != Sign::Same);
    let mut out: Vec<Option<(Sign, String)>> = Vec::new();
    let mut gap = false;
    for (i, (sign, text)) in lines.iter().enumerate() {
        if near(i) {
            if gap && !out.is_empty() {
                out.push(None);
            }
            out.push(Some((*sign, text.to_string())));
            gap = false;
        } else {
            gap = true;
        }
    }
    Changes { lines: out, added, removed }
}

/// How long ago, in words.
fn ago(time: u64) -> String {
    let seconds = super::versions::now().saturating_sub(time);
    match seconds {
        0..=59 => t("history.now"),
        60..=3599 => ta("history.minutes", &[&(seconds / 60).to_string()]),
        3600..=86_399 => ta("history.hours", &[&(seconds / 3600).to_string()]),
        _ => ta("history.days", &[&(seconds / 86_400).to_string()]),
    }
}

pub(crate) fn history(ui: &mut Ui, state: &mut PanelState, actions: &mut Vec<Action>) {
    use super::versions::{Kind, Sign};
    let h = &mut state.history;
    ui.set_max_width(ui.available_width().min(296.0));
    if !h.available {
        ui.weak(t("history.unavailable"));
        return;
    }
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut h.name).hint_text(t("history.name_hint")).desired_width((ui.available_width() - 80.0).max(60.0)));
        if ui.button(t("history.mark")).clicked() {
            actions.push(Action::MarkVersion(h.name.clone()));
        }
    });
    if h.unsaved {
        ui.colored_label(Color32::from_rgb(0x5C, 0xD6, 0x8A), t("history.unsaved"));
    }
    egui::ScrollArea::vertical().id_salt("history_versions").max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        for v in &h.versions {
            let on = h.picked == Some(v.id);
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.0), Sense::click());
            let visuals = ui.visuals();
            let p = ui.painter();
            p.rect_filled(rect, 6.0, if on { AMBER.gamma_multiply(0.18) } else if resp.hovered() { visuals.widgets.hovered.weak_bg_fill } else { visuals.extreme_bg_color });
            if on {
                p.rect_stroke(rect, 6.0, Stroke::new(1.0, AMBER), egui::StrokeKind::Inside);
            }
            p.circle_filled(rect.left_center() + egui::vec2(12.0, 0.0), if v.kind == Kind::Marked { 4.5 } else { 3.0 }, if v.kind == Kind::Marked { AMBER } else { visuals.weak_text_color() });
            let title = match v.kind {
                Kind::Marked if !v.name.is_empty() => v.name.clone(),
                Kind::Marked => t("history.marked"),
                Kind::Saved => t("history.saved"),
                Kind::Opened => t("history.opened"),
            };
            p.with_clip_rect(Rect::from_min_max(rect.min, egui::pos2(rect.right() - 70.0, rect.bottom()))).text(rect.left_top() + egui::vec2(24.0, 4.0), egui::Align2::LEFT_TOP, title, egui::FontId::proportional(12.0), visuals.strong_text_color());
            p.text(rect.left_bottom() + egui::vec2(24.0, -4.0), egui::Align2::LEFT_BOTTOM, ago(v.time), egui::FontId::proportional(10.0), visuals.weak_text_color());
            p.text(rect.right_center() - egui::vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, tn("me.parts", v.parts, &[]), egui::FontId::proportional(10.0), visuals.weak_text_color());
            if resp.clicked() {
                h.asking = false;
                actions.push(Action::PickVersion(v.id));
            }
        }
    });
    let Some(id) = h.picked else { return };
    ui.add_space(4.0);
    let same = h.changes.as_ref().is_some_and(|c| c.added + c.removed == 0);
    if h.too_big {
        ui.weak(t("history.too_big"));
    } else if same {
        ui.weak(t("history.same"));
    } else if let Some(changes) = &h.changes {
        ui.weak(ta("history.counts", &[&changes.added.to_string(), &changes.removed.to_string()]));
        egui::ScrollArea::vertical().id_salt("history_changes").max_height(200.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for line in changes.lines.iter().take(400) {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 17.0), Sense::hover());
                let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                let weak = ui.visuals().weak_text_color();
                let Some((sign, text)) = line else {
                    p.text(rect.center(), egui::Align2::CENTER_CENTER, "...", egui::FontId::monospace(10.0), weak);
                    continue;
                };
                let (mark, color) = match sign {
                    Sign::Added => ("+", Color32::from_rgb(0x5C, 0xD6, 0x8A)),
                    Sign::Removed => ("-", Color32::from_rgb(0xFF, 0x6B, 0x6B)),
                    Sign::Same => (" ", weak),
                };
                if *sign != Sign::Same {
                    p.rect_filled(rect, 0.0, color.gamma_multiply(0.14));
                }
                p.text(rect.left_center() + egui::vec2(4.0, 0.0), egui::Align2::LEFT_CENTER, mark, egui::FontId::monospace(11.0), color);
                p.text(rect.left_center() + egui::vec2(18.0, 0.0), egui::Align2::LEFT_CENTER, text, egui::FontId::monospace(11.0), ui.visuals().text_color());
            }
        });
    }
    if h.asking {
        egui::Frame::group(ui.style()).stroke(Stroke::new(1.0, AMBER)).show(ui, |ui| {
            ui.strong(t("history.ask"));
            ui.weak(t("history.ask_kept"));
            ui.horizontal(|ui| {
                if ui.button(t("history.go_back")).clicked() {
                    h.asking = false;
                    actions.push(Action::RestoreVersion(id));
                }
                if ui.button(t("compose.cancel")).clicked() {
                    h.asking = false;
                }
            });
        });
    } else {
        ui.horizontal(|ui| {
            if ui.add_enabled(!same, egui::Button::new(t("history.restore"))).clicked() {
                h.asking = true;
            }
            if ui.button(t("history.export")).clicked() {
                actions.push(Action::ExportVersion(id));
            }
        });
    }
}

/// What the panels keep between frames.
#[derive(Debug, Clone, Default)]
pub(crate) struct PanelState {
    pub search: String,
    pub history: HistoryState,
    /// The colour the tree is narrowed to: (0xRRGGBB, its name).
    pub color_filter: Option<(u32, String)>,
    pub header_flash: Option<HeaderFlash>,
    /// The problems ticked for "fix the selection": (code, file, line, subject), which survive a new analysis.
    pub checked: Vec<IssueKey>,
    /// The kind of each colour: 0 solid, 1 transparent, 2 pattern.
    pub color_kinds: std::collections::HashMap<i32, u8>,
    /// Which colours each part officially exists in (File > Settings: the Rebrickable folder), the settings it was read with
    /// (folder, pool the moulds; none: not read yet), and when the settings were looked at last.
    pub elements: Option<std::rc::Rc<tessera_core::ElementColors>>,
    pub elements_key: Option<(Option<std::path::PathBuf>, bool)>,
    pub settings_checked: Option<std::time::Instant>,
    /// A number being typed or dragged: (field, value), written when the gesture ends.
    pub recent: Vec<i32>,
    /// The colour panel: tab, search, sort.
    pub palette: super::palette::PaletteState,
    /// The line of the tree a ⇧ click selects from.
    pub anchor: Option<u64>,
    /// The next part taken from the panel replaces the selected ones.
    pub replacing: bool,
    /// The sub-model being renamed, and what is typed.
    pub renaming: Option<(usize, String)>,
    /// The top bar's switches for the edge lines and the conditional lines (shown by default).
    pub hide_edges: bool,
    pub hide_conditional: bool,
    /// How the surfaces are drawn (`model/look`: colour, clay, BFC, facets).
    pub look: f64,
    /// The placement grid, the bounding box and the unit of its dimensions.
    pub placement: tessera_studio_ui::placement_overlay::PlacementUi,
    /// The header being typed, and the header of the file it was made from (to see it change under us).
    pub draft: Option<tessera_core::Header>,
    pub loaded: tessera_core::Header,
    /// The debugger panel along the bottom, and whether it is folded to its bar.
    pub debug_open: bool,
    pub debug_min: bool,
    pub issues: Vec<tessera_core::Issue>,
    /// The issue shown, the file whose text is shown, and its lines.
    pub picked: Option<usize>,
    pub source: Vec<tessera_core::LineView>,
    pub source_file: usize,
    /// The lines of the model selected (ids of placements), and whether the text must scroll to them.
    pub sel_ids: Vec<u64>,
    pub sel_scroll: bool,
    /// The tab of the File panel, the file chosen in it and what is searched in its text.
    pub file_tab: FileTab,
    pub chosen_file: Option<usize>,
    pub text_search: String,
    /// The document the problems were last looked for in.
    pub analysed: String,
    /// Lines taken out of the source, which can be put back until the program closes.
    pub ghosts: Vec<Ghost>,
    /// Only the file being edited.
    pub only_active: bool,
    /// The kinds of problem hidden (errors, warnings, infos).
    pub hide: [bool; 3],
}

/// The breadcrumb over the view while a sub-model is edited.
#[derive(Debug, Clone, Default)]
pub(crate) struct Crumbs {
    /// The levels, the main model (or the file entered from) first.
    pub names: Vec<String>,
    /// How many copies of the file being edited the model holds.
    pub copies: usize,
    /// Groups were entered: there is something to go back up to.
    pub entered: bool,
    /// A sub-model is being edited (the badge shows); false at the main model.
    pub local: bool,
    /// The file of each level, and what each level can be swapped for (the files at its depth).
    pub levels: Vec<usize>,
    pub options: Vec<Vec<LevelEntry>>,
}

/// A file offered by a level of the breadcrumb.
#[derive(Debug, Clone)]
pub(crate) struct LevelEntry {
    pub file: usize,
    pub name: String,
    /// Sub-models it holds, and its own parts: shown as `n (p)` when it has sub-models.
    pub subs: usize,
    pub parts: usize,
    /// The file of this level.
    pub current: bool,
}

// ---------------------------------------------------------------- icons (egui's font has few glyphs)

#[derive(Debug, Clone, Copy)]
pub(crate) enum Glyph {
    Select,
    Move,
    Rotate,
    Add,
    Align,
    Paint,
    Eyedropper,
    Eye,
    EyeOff,
    Frame,
    Lock,
    Unlock,
    Closed,
    Open,
}

fn draw_glyph(p: &egui::Painter, r: Rect, g: Glyph, color: Color32) {
    let at = |x: f32, y: f32| Pos2::new(r.center().x + x * r.width() / 2.0, r.center().y + y * r.height() / 2.0);
    let s = Stroke::new((r.width() / 11.0).max(1.2), color);
    let line = |a: (f32, f32), b: (f32, f32)| {
        p.line_segment([at(a.0, a.1), at(b.0, b.1)], s);
    };
    let path = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::line(pts.iter().map(|(x, y)| at(*x, *y)).collect(), s));
    };
    let circle = |c: (f32, f32), radius: f32| {
        p.circle_stroke(at(c.0, c.1), radius * r.width() / 2.0, s);
    };
    match g {
        Glyph::Select => path(&[(-0.5, -0.8), (0.55, 0.15), (0.02, 0.22), (0.35, 0.8), (0.08, 0.9), (-0.22, 0.32), (-0.55, 0.65), (-0.5, -0.8)]),
        Glyph::Move => {
            line((-0.85, 0.0), (0.85, 0.0));
            line((0.0, -0.85), (0.0, 0.85));
            path(&[(-0.6, -0.25), (-0.85, 0.0), (-0.6, 0.25)]);
            path(&[(0.6, -0.25), (0.85, 0.0), (0.6, 0.25)]);
            path(&[(-0.25, -0.6), (0.0, -0.85), (0.25, -0.6)]);
            path(&[(-0.25, 0.6), (0.0, 0.85), (0.25, 0.6)]);
        }
        Glyph::Rotate => {
            let arc: Vec<(f32, f32)> = (0..=18).map(|i| {
                let a = (-50.0 + i as f32 * 16.0).to_radians();
                (a.cos() * 0.7, a.sin() * 0.7)
            }).collect();
            path(&arc);
            path(&[(0.2, -0.75), (0.46, -0.53), (0.18, -0.3)]);
        }
        Glyph::Add => {
            line((-0.7, 0.0), (0.7, 0.0));
            line((0.0, -0.7), (0.0, 0.7));
        }
        Glyph::Align => {
            circle((-0.5, 0.5), 0.25);
            circle((0.5, -0.5), 0.25);
            line((-0.3, 0.3), (0.3, -0.3));
        }
        Glyph::Paint => {
            path(&[(0.0, -0.85), (0.5, -0.1), (0.57, 0.28), (0.4, 0.62), (0.0, 0.8), (-0.4, 0.62), (-0.57, 0.28), (-0.5, -0.1), (0.0, -0.85)]);
        }
        Glyph::Eyedropper => {
            path(&[(-0.8, 0.8), (-0.65, 0.4), (0.2, -0.45), (0.45, -0.2), (-0.4, 0.65), (-0.8, 0.8)]);
            line((0.05, -0.6), (0.6, -0.05));
            circle((0.55, -0.55), 0.25);
        }
        Glyph::Eye | Glyph::EyeOff => {
            path(&[(-0.9, 0.0), (-0.5, -0.38), (0.0, -0.52), (0.5, -0.38), (0.9, 0.0), (0.5, 0.38), (0.0, 0.52), (-0.5, 0.38), (-0.9, 0.0)]);
            circle((0.0, 0.0), 0.2);
            if matches!(g, Glyph::EyeOff) {
                line((-0.7, 0.7), (0.7, -0.7));
            }
        }
        Glyph::Frame => {
            circle((0.0, 0.0), 0.5);
            line((0.0, -0.9), (0.0, -0.5));
            line((0.0, 0.5), (0.0, 0.9));
            line((-0.9, 0.0), (-0.5, 0.0));
            line((0.5, 0.0), (0.9, 0.0));
        }
        Glyph::Lock | Glyph::Unlock => {
            path(&[(-0.55, -0.02), (0.55, -0.02), (0.55, 0.78), (-0.55, 0.78), (-0.55, -0.02)]);
            if matches!(g, Glyph::Lock) {
                path(&[(-0.34, -0.02), (-0.34, -0.45), (-0.18, -0.7), (0.18, -0.7), (0.34, -0.45), (0.34, -0.02)]);
            } else {
                path(&[(-0.34, -0.02), (-0.34, -0.55), (-0.18, -0.82), (0.18, -0.82), (0.34, -0.6)]);
            }
        }
        Glyph::Closed => path(&[(-0.25, -0.5), (0.3, 0.0), (-0.25, 0.5)]),
        Glyph::Open => path(&[(-0.5, -0.25), (0.0, 0.3), (0.5, -0.25)]),
    }
}

/// A small icon button; `on`: amber.
fn icon_button(ui: &mut Ui, side: f32, glyph: Glyph, on: bool, faint: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    let color = if on {
        AMBER
    } else if resp.hovered() {
        ui.visuals().strong_text_color()
    } else if faint {
        ui.visuals().weak_text_color().gamma_multiply(0.55)
    } else {
        ui.visuals().weak_text_color()
    };
    draw_glyph(ui.painter(), rect.shrink(side * 0.15), glyph, color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ---------------------------------------------------------------- tool bar

/// The tools down the left edge.
pub(crate) fn tool_bar(ui: &mut Ui, v: &EditorView, selected: usize, actions: &mut Vec<Action>) {
    egui::Panel::left("edit_tools").resizable(false).exact_size(48.0).show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(4.0);
            let button = |ui: &mut Ui, glyph: Glyph, on: bool, enabled: bool, key: &str, tip: &str| -> bool {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(36.0), if enabled { Sense::click() } else { Sense::hover() });
                if on {
                    ui.painter().rect_filled(rect, 8.0, AMBER);
                } else if resp.hovered() && enabled {
                    ui.painter().rect_filled(rect, 8.0, ui.visuals().widgets.hovered.bg_fill);
                }
                let color = if on { Color32::BLACK } else if enabled { ui.visuals().text_color() } else { ui.visuals().weak_text_color().gamma_multiply(0.5) };
                draw_glyph(ui.painter(), Rect::from_center_size(rect.center() - egui::vec2(2.0, 2.0), Vec2::splat(18.0)), glyph, color);
                ui.painter().text(rect.right_bottom() - egui::vec2(3.0, 1.0), egui::Align2::RIGHT_BOTTOM, key, egui::FontId::proportional(9.0), color.gamma_multiply(0.75));
                tessera_studio_ui::tutorial::anchor(ui.ctx(), &format!("edit.tool.{}", tip.trim_start_matches("me.tool_")), rect);
                resp.on_hover_text(format!("{}  ({key})", t(tip))).clicked() && enabled
            };
            for (tool, glyph, key, tip) in [(Tool::Select, Glyph::Select, "V", "me.tool_select"), (Tool::Move, Glyph::Move, "G", "me.tool_move"), (Tool::Rotate, Glyph::Rotate, "R", "me.tool_rotate"), (Tool::Add, Glyph::Add, "A", "me.tool_add"), (Tool::Align, Glyph::Align, "M", "me.tool_align")] {
                if button(ui, glyph, v.tool == tool, true, key, tip) {
                    actions.push(Action::Tool(tool));
                }
            }
            ui.separator();
            for (tool, glyph, key, tip) in [(Tool::Paint, Glyph::Paint, "P", "me.tool_paint"), (Tool::Eyedropper, Glyph::Eyedropper, "E", "me.tool_eyedropper")] {
                if button(ui, glyph, v.tool == tool, true, key, tip) {
                    actions.push(Action::Tool(tool));
                }
            }
            ui.separator();
            if button(ui, Glyph::EyeOff, false, selected > 0, "H", "me.tool_hide") {
                actions.push(Action::Hide);
            }
            if button(ui, Glyph::Frame, false, true, "F", "me.tool_frame") {
                actions.push(Action::Frame);
            }
        });
    });
}

// ---------------------------------------------------------------- options bar

/// Grid and angle of the moves and turns.
pub(crate) fn grid_options(ui: &mut Ui, v: &EditorView, actions: &mut Vec<Action>) {
    ui.label(t("me.grid"));
    for (step, label) in [(20.0, "me.grid_stud"), (10.0, "me.grid_half"), (8.0, "me.grid_plate"), (1.0, "me.grid_free")] {
        if ui.selectable_label(v.grid == step, t(label)).clicked() {
            actions.push(Action::Grid(step));
        }
    }
    ui.separator();
    ui.label(t("me.angle"));
    egui::ComboBox::from_id_salt("angle").width(70.0).selected_text(format!("{}°", v.angle)).show_ui(ui, |ui| {
        for a in [90.0, 45.0, 22.5, 15.0, 5.0, 1.0] {
            if ui.selectable_label(v.angle == a, format!("{a}°")).clicked() {
                actions.push(Action::Angle(a));
            }
        }
    });
}

// ---------------------------------------------------------------- placement toggles

#[derive(Clone, Copy)]
enum Toggle {
    Magnet,
    Support,
    NoOverlap,
    Guides,
}

fn draw_toggle(p: &egui::Painter, c: Pos2, which: Toggle, color: Color32) {
    let s = Stroke::new(1.6, color);
    let at = |x: f32, y: f32| c + Vec2::new(x, y);
    match which {
        Toggle::Magnet => {
            // a horseshoe: legs, an arc, and the two pole tips
            let mut pts = vec![at(-6.0, 7.0), at(-6.0, -1.0)];
            for k in 0..=12 {
                let a = std::f32::consts::PI + k as f32 * std::f32::consts::PI / 12.0;
                pts.push(at(6.0 * a.cos(), -1.0 + 6.0 * a.sin()));
            }
            pts.push(at(6.0, 7.0));
            p.add(egui::Shape::line(pts, s));
            p.line_segment([at(-6.0, 3.5), at(-2.5, 3.5)], Stroke::new(2.4, color));
            p.line_segment([at(2.5, 3.5), at(6.0, 3.5)], Stroke::new(2.4, color));
        }
        Toggle::Support => {
            p.line_segment([at(-7.0, 6.5), at(7.0, 6.5)], Stroke::new(2.0, color));
            p.rect_stroke(Rect::from_min_max(at(-4.0, -6.5), at(4.0, -0.5)), 1.5, s, egui::StrokeKind::Inside);
            p.line_segment([at(0.0, 1.5), at(0.0, 4.5)], s);
        }
        Toggle::NoOverlap => {
            p.rect_stroke(Rect::from_min_max(at(-7.0, -6.5), at(1.5, 2.0)), 1.5, s, egui::StrokeKind::Inside);
            p.rect_stroke(Rect::from_min_max(at(-2.0, -1.5), at(7.0, 7.0)), 1.5, s, egui::StrokeKind::Inside);
            p.line_segment([at(-7.0, 8.0), at(7.0, -8.0)], s);
        }
        Toggle::Guides => {
            for y in [-3.0, 3.0] {
                p.line_segment([at(-7.0, y), at(7.0, y)], Stroke::new(1.2, color));
            }
            for x in [-3.0, 3.0] {
                for y in [-7.0, -3.0, 1.0, 5.0] {
                    p.line_segment([at(x, y), at(x, y + 2.0)], Stroke::new(1.2, color));
                }
            }
        }
    }
}

fn icon_toggle(ui: &mut Ui, on: &mut bool, which: Toggle, title: &str, tip: &str) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(30.0, 22.0), Sense::click());
    let (fill, edge, color) = if *on {
        (AMBER.gamma_multiply(0.16), AMBER, AMBER)
    } else if resp.hovered() {
        (ui.visuals().widgets.hovered.bg_fill, ui.visuals().widgets.noninteractive.bg_stroke.color, ui.visuals().text_color())
    } else {
        (Color32::TRANSPARENT, ui.visuals().widgets.noninteractive.bg_stroke.color, ui.visuals().weak_text_color())
    };
    ui.painter().rect_filled(rect, 6.0, fill);
    ui.painter().rect_stroke(rect, 6.0, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    draw_toggle(ui.painter(), rect.center(), which, color);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{title}\n{tip}")).clicked() {
        *on = !*on;
    }
}

#[derive(Clone, Copy)]
enum AlignIcon {
    Left,
    HCenter,
    Right,
    Top,
    VCenter,
    Bottom,
    SpreadH,
    SpreadV,
}

fn draw_align(p: &egui::Painter, c: Pos2, which: AlignIcon, color: Color32) {
    let s = Stroke::new(1.5, color);
    let at = |x: f32, y: f32| c + Vec2::new(x, y);
    let bar = |x0: f32, y0: f32, x1: f32, y1: f32| p.rect_filled(Rect::from_min_max(at(x0, y0), at(x1, y1)), 1.0, color);
    match which {
        AlignIcon::Left => { p.line_segment([at(-7.0, -7.0), at(-7.0, 7.0)], s); bar(-5.0, -5.0, 6.0, -1.0); bar(-5.0, 1.0, 2.0, 5.0); }
        AlignIcon::HCenter => { p.line_segment([at(0.0, -7.0), at(0.0, 7.0)], s); bar(-6.0, -5.0, 6.0, -1.0); bar(-3.0, 1.0, 3.0, 5.0); }
        AlignIcon::Right => { p.line_segment([at(7.0, -7.0), at(7.0, 7.0)], s); bar(-6.0, -5.0, 5.0, -1.0); bar(-2.0, 1.0, 5.0, 5.0); }
        AlignIcon::Top => { p.line_segment([at(-7.0, -7.0), at(7.0, -7.0)], s); bar(-5.0, -5.0, -1.0, 6.0); bar(1.0, -5.0, 5.0, 2.0); }
        AlignIcon::VCenter => { p.line_segment([at(-7.0, 0.0), at(7.0, 0.0)], s); bar(-5.0, -6.0, -1.0, 6.0); bar(1.0, -3.0, 5.0, 3.0); }
        AlignIcon::Bottom => { p.line_segment([at(-7.0, 7.0), at(7.0, 7.0)], s); bar(-5.0, -6.0, -1.0, 5.0); bar(1.0, -2.0, 5.0, 5.0); }
        AlignIcon::SpreadH => { p.line_segment([at(-7.0, -7.0), at(-7.0, 7.0)], s); p.line_segment([at(7.0, -7.0), at(7.0, 7.0)], s); bar(-2.0, -4.0, 2.0, 4.0); }
        AlignIcon::SpreadV => { p.line_segment([at(-7.0, -7.0), at(7.0, -7.0)], s); p.line_segment([at(-7.0, 7.0), at(7.0, 7.0)], s); bar(-4.0, -2.0, 4.0, 2.0); }
    }
}

/// Align (two parts or more) and spread (three or more) the selection, on the options bar of the Move tool.
pub(crate) fn align_buttons(ui: &mut Ui, selected: usize, actions: &mut Vec<Action>) {
    use tessera_core::align::Align::{Max, Middle, Min};
    ui.spacing_mut().item_spacing.x = 4.0;
    ui.label(t("me.align"));
    let items = [
        (AlignIcon::Left, "me.align_left", Action::Align { axis: 0, to: Min }, 2),
        (AlignIcon::HCenter, "me.align_hcenter", Action::Align { axis: 0, to: Middle }, 2),
        (AlignIcon::Right, "me.align_right", Action::Align { axis: 0, to: Max }, 2),
        (AlignIcon::Top, "me.align_top", Action::Align { axis: 2, to: Min }, 2),
        (AlignIcon::VCenter, "me.align_vcenter", Action::Align { axis: 2, to: Middle }, 2),
        (AlignIcon::Bottom, "me.align_bottom", Action::Align { axis: 2, to: Max }, 2),
        (AlignIcon::SpreadH, "me.spread_h", Action::Distribute(0), 3),
        (AlignIcon::SpreadV, "me.spread_v", Action::Distribute(2), 3),
    ];
    for (n, (icon, tip, action, need)) in items.into_iter().enumerate() {
        if n == 6 {
            ui.add_space(6.0);
        }
        let enabled = selected >= need;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(30.0, 28.0), if enabled { Sense::click() } else { Sense::hover() });
        let color = if !enabled {
            ui.visuals().weak_text_color().gamma_multiply(0.45)
        } else if resp.hovered() {
            AMBER
        } else {
            ui.visuals().text_color()
        };
        if resp.hovered() && enabled {
            ui.painter().rect_filled(rect, 6.0, ui.visuals().widgets.hovered.bg_fill);
        }
        draw_align(ui.painter(), rect.center(), icon, color);
        if resp.on_hover_text(t(tip)).clicked() {
            actions.push(action);
        }
    }
}

/// What the positions are counted from, for the bar of the Move tool (as in the properties).
pub(crate) fn base_choice(ui: &mut Ui, props: &Props, actions: &mut Vec<Action>) {
    use crate::workspace::Base;
    for (base, name, enabled) in [(Base::World, "me.base_world", true), (Base::Reference, "me.base_reference", props.referenced), (Base::Own, "me.base_own", true)] {
        if ui.add_enabled(enabled, egui::Button::selectable(props.base == base, t(name))).clicked() {
            actions.push(Action::SetBase(base));
        }
    }
}

/// The bar of the Paint tool: the colour in hand, the last ones used, the whole palette.
pub(crate) fn paint_options(ui: &mut Ui, colors: &[(i32, String, u32)], current: i32, recent: &[i32], actions: &mut Vec<Action>) {
    let swatch = |ui: &mut Ui, code: i32, side: f32| {
        let (_, name, value) = colors.iter().find(|c| c.0 == code)?;
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
        ui.painter().rect_filled(rect.shrink(1.0), 4.0, color32(*value));
        let edge = if code == current { AMBER } else if resp.hovered() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color().gamma_multiply(0.6) };
        ui.painter().rect_stroke(rect.shrink(1.0), 4.0, Stroke::new(1.0, edge), egui::StrokeKind::Outside);
        let name = name.replace('_', " ");
        Some((resp.on_hover_text(format!("{name} ({code})")), name))
    };
    if let Some((resp, name)) = swatch(ui, current, 20.0) {
        ui.label(format!("{name} · {current}"));
        if resp.clicked() {
            actions.push(Action::OpenPalette);
        }
    }
    let others: Vec<i32> = recent.iter().copied().filter(|&c| c != current).take(6).collect();
    if !others.is_empty() {
        ui.separator();
        ui.weak(t("me.recent"));
        for code in others {
            if swatch(ui, code, 18.0).is_some_and(|(resp, _)| resp.clicked()) {
                actions.push(Action::SetColor(code));
            }
        }
    }
    if ui.button("...").on_hover_text(t("me.colors_open")).clicked() {
        actions.push(Action::OpenPalette);
    }
}

/// The options of the Rotate tool: turn by the angle about each axis, give the selection the orientation of the first, reset.
pub(crate) fn rotation_buttons(ui: &mut Ui, angle: f64, selected: usize, actions: &mut Vec<Action>) {
    ui.spacing_mut().item_spacing.x = 4.0;
    ui.label(t("me.turn"));
    for (n, (axis, sign, label)) in [(0, -1.0, "X−"), (0, 1.0, "X+"), (1, -1.0, "Y−"), (1, 1.0, "Y+"), (2, -1.0, "Z−"), (2, 1.0, "Z+")].into_iter().enumerate() {
        if n > 0 && n % 2 == 0 {
            ui.add_space(6.0);
        }
        let resp = ui.add_sized([34.0, 28.0], egui::Button::new(egui::RichText::new(label).strong()));
        if resp.on_hover_text(ta("me.turn_tip", &[&format!("{angle}")])).clicked() {
            actions.push(Action::Turn { axis, degrees: sign * angle });
        }
    }
    ui.separator();
    ui.label(t("me.orient"));
    if ui.add_enabled(selected >= 2, egui::Button::new(t("me.orient_match"))).on_hover_text(t("me.orient_match_tip")).clicked() {
        actions.push(Action::MatchOrientation);
    }
    if ui.button(t("me.orient_reset")).on_hover_text(t("me.orient_reset_tip")).clicked() {
        actions.push(Action::SetAngles([0.0, 0.0, 0.0]));
    }
}

/// The four placement switches of the options bar: connections, support, overlaps, alignment guides.
pub(crate) fn placement_toggles(ui: &mut Ui, snap: &mut bool, gravity: &mut bool, avoid: &mut bool, guides: &mut bool) {
    ui.spacing_mut().item_spacing.x = 4.0;
    icon_toggle(ui, snap, Toggle::Magnet, &t("me.snap"), &t("me.snap_tip"));
    icon_toggle(ui, gravity, Toggle::Support, &t("me.gravity"), &t("me.gravity_tip"));
    icon_toggle(ui, avoid, Toggle::NoOverlap, &t("me.prevent_overlaps"), &t("me.prevent_overlaps_tip"));
    icon_toggle(ui, guides, Toggle::Guides, &t("me.guides"), &t("me.guides_tip"));
}

// ---------------------------------------------------------------- tree

const ROW: f32 = 22.0;
const ICON: f32 = 18.0;

pub(crate) fn tree(ui: &mut Ui, v: &EditorView, state: &mut PanelState, actions: &mut Vec<Action>) {
    use tessera_studio_ui::widgets::icon_toggle;
    ui.horizontal(|ui| {
        let width = ui.available_width().min(296.0) - 3.0 * (26.0 + ui.spacing().item_spacing.x);
        ui.add(egui::TextEdit::singleline(&mut state.search).hint_text(t("me.tree_search")).desired_width(width - 8.0));
        // the colour filter: among the colours the lines show
        let filtering = state.color_filter.is_some();
        let pick = icon_toggle(ui, 26.0, filtering, |p, c, color| draw_glyph(p, Rect::from_center_size(c, Vec2::splat(16.0)), Glyph::Eyedropper, color)).on_hover_text(t("me.tree_color_filter"));
        egui::Popup::menu(&pick).show(|ui| {
            let mut colours: Vec<(u32, &str)> = v.rows.iter().filter_map(|r| r.rgb.map(|c| (c, r.color_label.as_str()))).collect();
            colours.sort_by(|a, b| a.1.cmp(b.1));
            colours.dedup();
            for (rgb, name) in colours {
                ui.horizontal(|ui| {
                    let (swatch, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                    ui.painter().rect_filled(swatch, 2.0, color32(rgb));
                    if ui.button(name).clicked() {
                        state.color_filter = Some((rgb, name.to_string()));
                        ui.close();
                    }
                });
            }
        });
        for (open, key) in [(false, "tree.collapse_all"), (true, "tree.expand_all")] {
            // two chevrons: towards each other to close, apart to open
            let resp = icon_toggle(ui, 26.0, false, |p, c, color| {
                for side in [-1.0f32, 1.0] {
                    let tip = if open { side * 7.0 } else { side * 1.5 };
                    let base = if open { side * 3.0 } else { side * 5.5 };
                    let stroke = Stroke::new(1.4, color);
                    p.line_segment([c + Vec2::new(-4.0, base), c + Vec2::new(0.0, tip)], stroke);
                    p.line_segment([c + Vec2::new(0.0, tip), c + Vec2::new(4.0, base)], stroke);
                }
            });
            if resp.on_hover_text(t(key)).clicked() {
                actions.push(Action::FoldAll(open));
            }
        }
    });
    let words: Vec<String> = state.search.to_lowercase().split_whitespace().map(String::from).collect();
    let colour = state.color_filter.as_ref().map(|c| c.0);
    let rows: Vec<&Row> = v.rows.iter().filter(|r| {
        let label = r.label.to_lowercase();
        words.iter().all(|w| label.contains(w.as_str())) && colour.is_none_or(|c| r.rgb == Some(c))
    }).collect();
    if colour.is_some() || !words.is_empty() {
        ui.horizontal(|ui| {
            if let Some((rgb, name)) = state.color_filter.clone() {
                let (swatch, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                ui.painter().rect_filled(swatch, 2.0, color32(rgb));
                if ui.button(format!("{name} \u{d7}")).clicked() {
                    state.color_filter = None;
                }
            }
            let parts = rows.iter().filter(|r| r.rgb.is_some()).count();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.weak(tn("me.parts", parts, &[])));
        });
    }
    if rows.is_empty() {
        ui.weak(t("tree.empty"));
        return;
    }
    let mut view = v.unofficial;
    if v.unofficial_count > 0 && tessera_studio_ui::tree::unofficial_band(ui, v.unofficial_count, &mut view) {
        actions.push(Action::ViewUnofficial(view));
    }
    let (add, range) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
    let from = actions.len();
    let height = (ui.ctx().content_rect().height() * 0.5).max(160.0);
    // before the area: it works out which rows are in sight from this spacing
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical().id_salt("edit_tree").max_height(height).auto_shrink([false, true]).show_rows(ui, ROW, rows.len(), |ui, range| {
        for r in &rows[range] {
            tree_row(ui, r, v.unofficial, add, actions);
        }
    });
    // ⇧ click: every line from the last one clicked to this one
    for action in actions[from..].iter_mut() {
        let Action::SelectLine { id, .. } = *action else { continue };
        let at = |id: u64| rows.iter().position(|r| r.id == Some(id));
        match (range, state.anchor.and_then(at), at(id)) {
            (true, Some(a), Some(b)) => {
                let mut ids: Vec<u64> = rows[a.min(b)..=a.max(b)].iter().filter_map(|r| r.id).collect();
                // the line clicked is the primary one
                if a > b {
                    ids.reverse();
                }
                *action = Action::SelectRange(ids);
            }
            _ => state.anchor = Some(id),
        }
    }
    selection_bar(ui, v, actions);
}

/// What can be done with the selected lines, as icons under the tree.
fn selection_bar(ui: &mut Ui, v: &EditorView, actions: &mut Vec<Action>) {
    use tessera_studio_ui::widgets::icon_toggle;
    let selected = v.rows.iter().filter(|r| r.id.is_some() && r.selected).count();
    let hidden = v.rows.iter().any(|r| r.hidden);
    if selected == 0 && !hidden {
        return;
    }
    ui.add_space(6.0);
    ui.separator();
    ui.label(egui::RichText::new(tn("me.selected", selected, &[])).strong().color(AMBER));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let line = |color| Stroke::new(1.3, color);
        ui.add_enabled_ui(selected >= 2, |ui| {
            let group = icon_toggle(ui, 28.0, false, |p, c, color| {
                for (dx, dy) in [(-7.0, -7.0), (7.0, -7.0), (-7.0, 7.0), (7.0, 7.0)] {
                    let at = c + Vec2::new(dx, dy);
                    p.line_segment([at, at - Vec2::new(dx * 0.45, 0.0)], line(color));
                    p.line_segment([at, at - Vec2::new(0.0, dy * 0.45)], line(color));
                }
                p.rect_stroke(Rect::from_center_size(c, Vec2::new(6.0, 5.0)), 1.0, line(color), egui::StrokeKind::Middle);
            });
            if group.on_hover_text(ta("me.group_n", &[&selected.to_string()])).clicked() {
                actions.push(Action::Group);
            }
        });
        // isolate: hide the rest; with something hidden it brings everything back
        let isolate = icon_toggle(ui, 28.0, hidden, |p, c, color| {
            p.circle_stroke(c, 7.0, line(color));
            p.circle_filled(c, 1.8, color);
        });
        if isolate.on_hover_text(t(if hidden { "me.tree_show_all" } else { "me.tree_isolate" })).clicked() {
            actions.push(if hidden { Action::ShowAll } else { Action::HideOthers });
        }
        ui.add_enabled_ui(selected > 0, |ui| {
            for (glyph, tip, action) in [(Glyph::EyeOff, "me.tree_hide", Action::Hide), (Glyph::Lock, "me.tree_lock_selection", Action::LockSelected)] {
                if icon_toggle(ui, 28.0, false, |p, c, color| draw_glyph(p, Rect::from_center_size(c, Vec2::splat(16.0)), glyph, color)).on_hover_text(t(tip)).clicked() {
                    actions.push(action);
                }
            }
            let none = icon_toggle(ui, 28.0, false, |p, c, color| {
                p.line_segment([c + Vec2::new(-5.0, -5.0), c + Vec2::new(5.0, 5.0)], line(color));
                p.line_segment([c + Vec2::new(5.0, -5.0), c + Vec2::new(-5.0, 5.0)], line(color));
            });
            if none.on_hover_text(t("me.tree_none")).clicked() {
                actions.push(Action::SelectRange(Vec::new()));
            }
        });
    });
}

fn tree_row(ui: &mut Ui, r: &Row, view: tessera_studio_ui::tree::UnofficialView, add: bool, actions: &mut Vec<Action>) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, ROW), Sense::hover());
    if r.selected {
        ui.painter().rect_filled(rect, 4.0, AMBER.gamma_multiply(0.18));
        ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, AMBER), egui::StrokeKind::Inside);
    }
    let icons = if r.id.is_some() { 2.0 * (ICON + 3.0) } else { 0.0 };
    let mut x = rect.left() + 2.0 + r.depth as f32 * 14.0;
    let cell = |x: f32, w: f32| Rect::from_min_size(egui::pos2(x, rect.top() + (ROW - w) / 2.0), Vec2::splat(w));
    if let (Some(id), Some(_)) = (r.id, &r.file) {
        let at = cell(x, 14.0);
        let resp = ui.interact(at, ui.scope_id().with(("fold", id)), Sense::click());
        draw_glyph(ui.painter(), at.shrink(2.0), if r.open { Glyph::Open } else { Glyph::Closed }, ui.visuals().text_color());
        if resp.clicked() {
            actions.push(Action::Fold(id));
        }
    }
    x += 16.0;
    // a sub-model: a small yellow cube (the yellow border is for the selection)
    if r.file.is_some() || (r.id.is_none() && r.rgb.is_none()) {
        let c = cell(x, 14.0).center();
        let st = Stroke::new(1.3, AMBER);
        let v = |dx: f32, dy: f32| c + Vec2::new(dx, dy);
        ui.painter().add(egui::Shape::closed_line(vec![v(0.0, -6.0), v(5.5, -3.0), v(5.5, 3.0), v(0.0, 6.0), v(-5.5, 3.0), v(-5.5, -3.0)], st));
        ui.painter().add(egui::Shape::line(vec![v(-5.5, -3.0), v(0.0, 0.0), v(5.5, -3.0)], st));
        ui.painter().line_segment([v(0.0, 0.0), v(0.0, 6.0)], st);
        x += 18.0;
    }
    if r.unavailable {
        // a part that never came in this colour: a small orange warning triangle before the swatch
        let at = cell(x, 14.0);
        let c = at.center();
        let orange = Color32::from_rgb(0xFF, 0x8A, 0x00);
        ui.painter().add(egui::Shape::convex_polygon(vec![c + Vec2::new(0.0, -6.0), c + Vec2::new(6.5, 5.0), c + Vec2::new(-6.5, 5.0)], orange.gamma_multiply(0.3), Stroke::new(1.3, orange)));
        ui.painter().line_segment([c + Vec2::new(0.0, -2.0), c + Vec2::new(0.0, 1.0)], Stroke::new(1.3, orange));
        ui.painter().circle_filled(c + Vec2::new(0.0, 3.2), 0.8, orange);
        ui.interact(at, ui.scope_id().with(("warn", r.id, rect.top() as i32)), Sense::hover()).on_hover_text(t("me.tree_unavailable"));
        x += 16.0;
    }
    if let Some(rgb) = r.rgb {
        // the swatch opens the colour panel on the colours this part exists in
        let sw = ui.interact(cell(x, 14.0), ui.scope_id().with(("swatch", r.id, rect.top() as i32)), Sense::click());
        if sw.hovered() {
            ui.painter().rect_stroke(cell(x, 14.0), 3.0, Stroke::new(1.5, AMBER), egui::StrokeKind::Outside);
        }
        if sw.on_hover_text(format!("{}\n{}", r.color_label, t("me.tree_pick_color"))).clicked() {
            actions.push(Action::PickPartColor(r.part.clone(), r.id.or(r.owner)));
        }
        ui.painter().rect_filled(cell(x, 10.0), 2.0, color32(rgb));
        // an outline: black would melt into the panel
        ui.painter().rect_stroke(cell(x, 10.0), 2.0, Stroke::new(1.0, ui.visuals().weak_text_color().gamma_multiply(0.7)), egui::StrokeKind::Outside);
        x += 16.0;
    }
    // a part taken out of the view by the band above
    let away = view.hidden && r.unofficial > 0 && r.file.is_none() && r.rgb.is_some();
    if r.unofficial > 0 {
        let at = cell(x, 14.0);
        tessera_studio_ui::icons::paint(ui.painter(), at.center(), 14.0, tessera_studio_ui::icons::Glyph::Flask, tessera_studio_ui::tree::UNOFFICIAL_MARK);
        let tip = if r.rgb.is_some() { t("unofficial.part") } else { tn("unofficial.contains", r.unofficial, &[]) };
        ui.interact(at, ui.scope_id().with(("unofficial", r.id, rect.top() as i32)), Sense::hover()).on_hover_text(tip);
        x += 16.0;
    }
    let dim = r.hidden || away || r.id.is_none();
    let color = if dim { ui.visuals().weak_text_color() } else { ui.visuals().text_color() };
    let right = rect.right() - icons - 4.0;
    let count = r.count.map(|n| n.to_string());
    let count_width = if count.is_some() { 34.0 } else { 0.0 };
    let text = Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2((right - count_width).max(x), rect.bottom()));
    ui.painter().with_clip_rect(text).text(text.left_center(), egui::Align2::LEFT_CENTER, &r.label, egui::FontId::proportional(12.0), color);
    if let Some(c) = count {
        ui.painter().text(egui::pos2(right, rect.center().y), egui::Align2::RIGHT_CENTER, c, egui::FontId::proportional(11.0), ui.visuals().weak_text_color());
    }
    let label = ui.interact(text, ui.scope_id().with(("row", r.id, rect.top() as i32)), Sense::click());
    if let (Some(id), Some(_)) = (r.id, &r.file) {
        label.context_menu(|ui| {
            line_menu(ui, "me.tree_enter", vec![Action::Enter(id)], actions);
            line_menu(ui, "me.rename", vec![Action::RenameStart(r.file.clone().unwrap_or_default())], actions);
            if cfg!(not(target_arch = "wasm32")) {
                line_menu(ui, "me.export_file", vec![Action::ExportFile(r.file.clone().unwrap_or_default())], actions);
            }
            ui.separator();
            group_copies(ui, id, actions);
            ui.separator();
            line_menu(ui, "me.delete", on_line(r.selected, id, Action::Delete), actions);
        });
    } else if let Some(id) = r.id {
        label.context_menu(|ui| {
            if cfg!(not(target_arch = "wasm32")) {
                line_menu(ui, "me.tree_open_part", vec![Action::OpenPart(id)], actions);
            }
            line_menu(ui, "me.tree_colour", vec![Action::PickPartColor(r.part.clone(), Some(id))], actions);
            ui.separator();
            line_menu(ui, "me.duplicate", on_line(r.selected, id, Action::Duplicate), actions);
            line_menu(ui, "me.tree_group", on_line(r.selected, id, Action::Group), actions);
            ui.separator();
            line_menu(ui, "me.delete", on_line(r.selected, id, Action::Delete), actions);
        });
    }
    if let (None, Some(owner)) = (r.id, r.owner) {
        // a part inside an unfolded sub-model: it opens in the part editor as the others do
        if let Some(inner) = r.inner.filter(|_| cfg!(not(target_arch = "wasm32"))) {
            label.clone().context_menu(|ui| {
                line_menu(ui, "me.tree_open_part", vec![Action::OpenPart(inner)], actions);
                line_menu(ui, "me.tree_colour", vec![Action::PickPartColor(r.part.clone(), Some(owner))], actions);
            });
        }
        if label.double_clicked() {
            actions.push(Action::Enter(owner));
        } else if label.clicked() {
            actions.push(Action::SelectLine { id: owner, add });
        }
    }
    if let Some(id) = r.id {
        if label.double_clicked() && r.file.is_some() {
            actions.push(Action::Enter(id));
        } else if label.double_clicked() && cfg!(not(target_arch = "wasm32")) {
            actions.push(Action::OpenPart(id));
        } else if label.clicked() {
            actions.push(Action::SelectLine { id, add });
        }
        let mut ix = rect.right() - icons;
        for (glyph, on, faint, tip, action) in [
            (if r.hidden || away { Glyph::EyeOff } else { Glyph::Eye }, false, r.hidden || away, "me.tree_eye", Action::ToggleHidden(id)),
            (if r.locked { Glyph::Lock } else { Glyph::Unlock }, r.locked, !r.locked, "me.tree_lock", Action::ToggleLocked(id)),
        ] {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(cell(ix, ICON)).id_salt((tip, id)));
            if icon_button(&mut child, ICON, glyph, on, faint).on_hover_text(t(tip)).clicked() {
                actions.push(action);
            }
            ix += ICON + 3.0;
        }
    }
}

/// The ways of copying a group.
fn group_copies(ui: &mut Ui, id: u64, actions: &mut Vec<Action>) {
    for (label, linked, mirrored) in [("me.copy_linked", true, false), ("me.copy_own", false, false), ("me.mirror_linked", true, true), ("me.mirror_own", false, true)] {
        if ui.button(t(label)).clicked() {
            actions.push(Action::CopyGroup { id, linked, mirrored });
            ui.close();
        }
    }
}

/// An action on the selection, from the menu of a line: a line outside the selection is selected first.
fn on_line(selected: bool, id: u64, action: Action) -> Vec<Action> {
    if selected {
        vec![action]
    } else {
        vec![Action::SelectLine { id, add: false }, action]
    }
}

fn line_menu(ui: &mut Ui, key: &str, what: Vec<Action>, actions: &mut Vec<Action>) {
    if ui.button(t(key)).clicked() {
        actions.extend(what);
        ui.close();
    }
}

// ---------------------------------------------------------------- properties

/// A number field (see `number_field`): the view follows each change at once, and the whole gesture
/// is one undo step. `make` turns a value into the action that applies it.
fn number(ui: &mut Ui, field: u8, current: f64, mixed: bool, spec: &Spec, actions: &mut Vec<Action>, make: impl Fn(f64) -> Action) {
    use crate::number_field::Change;
    match crate::number_field::number_field(ui, ("props-number", field), current, mixed, spec, 56.0) {
        Some(Change::Live(v)) => actions.extend([Action::LiveBegin, make(v)]),
        Some(Change::Done(v)) => actions.extend([Action::LiveBegin, make(v), Action::LiveEnd { cancel: false }]),
        Some(Change::Cancel) => actions.push(Action::LiveEnd { cancel: true }),
        None => {}
    }
}

const AXES: [(&str, Color32); 3] = [("X", Color32::from_rgb(0xFF, 0x7B, 0x7B)), ("Y", Color32::from_rgb(0x6F, 0xD0, 0x8C)), ("Z", Color32::from_rgb(0x7B, 0xA7, 0xFF))];

pub(crate) fn properties(ui: &mut Ui, v: &EditorView, state: &mut PanelState, colors: &[(i32, String, u32)], current: i32, actions: &mut Vec<Action>) {
    use tessera_studio_ui::stage_panel::group;
    use tessera_studio_ui::widgets::{icon_toggle, segmented};
    let name_of = |code: i32| colors.iter().find(|c| c.0 == code).map_or("?".to_string(), |c| c.1.replace('_', " "));
    let chip = |ui: &mut Ui, code: i32, actions: &mut Vec<Action>| {
        if let Some((_, _, value)) = colors.iter().find(|c| c.0 == code) {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
            super::chip::paint(ui, rect, super::chip::Size::Medium, &super::chip::Chip { code, name: "", rgb: *value }, false, resp.hovered());
            if resp.on_hover_text(format!("{} ({code})\n{}", name_of(code), t("me.colors_open"))).clicked() {
                actions.push(Action::OpenPalette);
            }
        }
    };
    let Some(p) = &v.props else {
        // nothing selected: the colour of the next parts
        state.replacing = false;
        ui.weak(t("me.no_selection"));
        ui.label(t("me.next_colour"));
        ui.horizontal(|ui| {
            chip(ui, current, actions);
            ui.label(name_of(current));
        });
        return;
    };
    ui.set_max_width(ui.available_width().min(296.0));
    let reference = p.part.trim_end_matches(".dat");
    ui.horizontal(|ui| {
        chip(ui, p.color, actions);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if p.count > 1 {
                ui.strong(tn("me.selected", p.count, &[]));
            } else {
                ui.strong(if p.description.is_empty() { reference } else { &p.description });
                ui.weak(format!("{reference} · {}", p.color_name));
            }
        });
    });
    if state.replacing {
        ui.colored_label(AMBER, t("me.replace_pick"));
    }
    if let Some(c) = &p.clash {
        let red = Color32::from_rgb(0xFF, 0x8C, 0x8C);
        egui::Frame::group(ui.style()).stroke(egui::Stroke::new(1.0, tessera_studio_ui::tokens::state::CRITICAL)).show(ui, |ui| {
            ui.colored_label(red, ta("me.clash", &[c.part.trim_end_matches(".dat")]));
            ui.weak(ta("me.clash_where", &[&c.file_name, &format!("{:.1}", c.distance)]));
            ui.horizontal(|ui| {
                if ui.button(t("me.clash_fix")).on_hover_text(t("me.clash_fix_tip")).clicked() {
                    actions.push(Action::ClearClash);
                }
                if ui.button(t("me.clash_see")).clicked() {
                    actions.push(Action::GoToLine { file: c.file, id: c.id });
                }
            });
        });
    }
    let axes_row = |ui: &mut Ui, field: u8, values: [f64; 3], mixed: [bool; 3], spec: Spec, actions: &mut Vec<Action>, make: &dyn Fn(usize, f64) -> Action| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (k, (name, color)) in AXES.iter().enumerate() {
                ui.colored_label(*color, *name);
                number(ui, field + k as u8, values[k], mixed[k], &spec, actions, |value| make(k, value));
            }
        });
    };
    group(ui, "props_position", &t("me.position"), true, None, |ui| {
        use crate::workspace::Base;
        let bases = [(Base::World, "me.base_world", true), (Base::Reference, "me.base_reference", p.referenced), (Base::Own, "me.base_own", true)];
        let names: Vec<String> = bases.iter().map(|b| t(b.1)).collect();
        let choices: Vec<(&str, bool)> = names.iter().zip(&bases).map(|(n, b)| (n.as_str(), b.2)).collect();
        if let Some(i) = segmented(ui, &choices, bases.iter().position(|b| b.0 == p.base).unwrap_or(0)) {
            actions.push(Action::SetBase(bases[i].0));
        }
        // counted from its own axes, a part is always at 0
        if p.base != Base::Own {
            let mixed = [0, 1, 2].map(|k| p.base == Base::World && p.mixed[k]);
            axes_row(ui, 0, p.position, mixed, Spec::new(1.0), actions, &|axis, value| Action::SetPosition { axis, value });
        }
        ui.weak(t("me.shift"));
        axes_row(ui, 6, [0.0; 3], [false; 3], Spec::new(1.0), actions, &|axis, value| Action::Shift { axis, value });
    });
    group(ui, "props_orientation", &t("me.orientation"), true, None, |ui| {
        match p.angles {
            Some(angles) => axes_row(ui, 3, angles, [false; 3], Spec::new(1.0).unit("°").decimals(2), actions, &|axis, value| {
                let mut new = angles;
                new[axis] = value;
                Action::SetAngles(new)
            }),
            None => {
                ui.weak(t("me.mirrored"));
            }
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (k, (name, color)) in AXES.iter().enumerate() {
                for (sign, mark) in [(-1.0, "−"), (1.0, "+")] {
                    let text = egui::RichText::new(format!("{name}{mark}")).color(*color);
                    if ui.button(text).on_hover_text(format!("{}°", sign * v.angle)).clicked() {
                        actions.push(Action::Turn { axis: k, degrees: sign * v.angle });
                    }
                }
            }
        });
    });
    group(ui, "props_step", &t("me.step_and_colour"), true, None, |ui| {
        // the step of the selection, when all of it is in one
        let held: Vec<u32> = v.rows.iter().zip(&v.row_steps).filter(|(r, _)| r.selected && r.depth == 0).map(|(_, &s)| s).collect();
        let step = held.first().copied().filter(|&n| held.iter().all(|&s| s == n));
        ui.horizontal(|ui| {
            if ui.add_enabled(step.is_some_and(|n| n > 1), egui::Button::new("<")).on_hover_text(t("me.step_prev")).clicked() {
                actions.push(Action::StepHere(step.unwrap_or(2) - 1));
            }
            ui.label(step.map_or_else(|| t("me.step_mixed"), |n| ta("me.step_row", &[&n.to_string()])));
            if ui.add_enabled(step.is_some_and(|n| n < v.steps.0), egui::Button::new(">")).on_hover_text(t("me.step_next")).clicked() {
                actions.push(Action::StepHere(step.unwrap_or(0) + 1));
            }
            ui.add_space(12.0);
            chip(ui, p.color, actions);
            ui.label(&p.color_name);
        });
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let line = |color| Stroke::new(1.4, color);
        // two arrows, one each way
        let replace = icon_toggle(ui, 28.0, state.replacing, |p, c, color| {
            for (y, side) in [(-3.5, 1.0f32), (3.5, -1.0)] {
                p.line_segment([c + Vec2::new(-6.0, y), c + Vec2::new(6.0, y)], line(color));
                p.add(egui::Shape::line(vec![c + Vec2::new(3.0 * side, y - 3.0), c + Vec2::new(6.0 * side, y), c + Vec2::new(3.0 * side, y + 3.0)], line(color)));
            }
        });
        if replace.on_hover_text(t("me.replace_tip")).clicked() {
            actions.push(Action::Replacing(!state.replacing));
        }
        let copy = icon_toggle(ui, 28.0, false, |p, c, color| {
            p.rect_stroke(Rect::from_min_size(c + Vec2::new(-6.0, -3.0), Vec2::splat(9.0)), 1.0, line(color), egui::StrokeKind::Middle);
            p.add(egui::Shape::line(vec![c + Vec2::new(-3.0, -3.0), c + Vec2::new(-3.0, -6.0), c + Vec2::new(6.0, -6.0), c + Vec2::new(6.0, 3.0), c + Vec2::new(3.0, 3.0)], line(color)));
        });
        if copy.on_hover_text(t("me.duplicate")).clicked() {
            actions.push(Action::Duplicate);
        }
        let reference = icon_toggle(ui, 28.0, false, |p, c, color| {
            p.circle_stroke(c, 5.0, line(color));
            for d in [Vec2::new(1.0, 0.0), Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(0.0, -1.0)] {
                p.line_segment([c + d * 3.0, c + d * 8.0], line(color));
            }
        });
        if reference.on_hover_text(format!("{}\n{}", t("me.take_reference"), t("me.take_reference_tip"))).clicked() {
            actions.push(Action::TakeReference);
        }
        let axes = icon_toggle(ui, 28.0, p.axes, |p, c, color| {
            p.add(egui::Shape::line(vec![c + Vec2::new(-5.0, -7.0), c + Vec2::new(-5.0, 5.0), c + Vec2::new(7.0, 5.0)], line(color)));
            p.line_segment([c + Vec2::new(-5.0, 5.0), c + Vec2::new(2.0, -2.0)], line(color));
        });
        if axes.on_hover_text(t("me.axes")).clicked() {
            actions.push(Action::ToggleAxes);
        }
        let bin = icon_toggle(ui, 28.0, false, |p, c, color| {
            p.line_segment([c + Vec2::new(-6.0, -4.0), c + Vec2::new(6.0, -4.0)], line(color));
            p.line_segment([c + Vec2::new(-2.0, -6.0), c + Vec2::new(2.0, -6.0)], line(color));
            p.add(egui::Shape::line(vec![c + Vec2::new(-4.5, -4.0), c + Vec2::new(-3.5, 7.0), c + Vec2::new(3.5, 7.0), c + Vec2::new(4.5, -4.0)], line(color)));
        });
        if bin.on_hover_text(t("sel.delete")).clicked() {
            actions.push(Action::Delete);
        }
        if let [group] = v.rows.iter().filter(|r| r.selected && r.file.is_some()).filter_map(|r| r.id).collect::<Vec<_>>()[..] {
            if p.count == 1 {
                ui.menu_button(t("me.copy_group"), |ui| group_copies(ui, group, actions));
            }
        }
    });
}

// ---------------------------------------------------------------- breadcrumb

/// « Main model › group »: at the top left of the view, under its chip, while a sub-model is edited.
/// The breadcrumb: a bar across the top of the 3D area (which starts right under it) while a sub-model is edited.
/// Each name goes back up to that level; the badge says the edit is local.
pub(crate) fn breadcrumb(ui: &mut Ui, c: &Crumbs, ghost_rest: bool, actions: &mut Vec<Action>) {
    let fill = ui.visuals().window_fill();
    let frame = egui::Frame::NONE.fill(fill).inner_margin(egui::Margin::symmetric(12, 6)).stroke(Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color));
    egui::Panel::top("edit_crumbs").frame(frame).show_separator_line(false).show(ui, |ui| {
        ui.horizontal(|ui| {
            for (i, name) in c.names.iter().enumerate() {
                let last = i + 1 == c.names.len();
                let text = if last { egui::RichText::new(name).strong() } else { egui::RichText::new(name).weak() };
                let options = c.options.get(i).map_or(&[][..], |o| &o[..]);
                let resp = ui.add(egui::Button::new(text).frame(false)).on_hover_cursor(egui::CursorIcon::PointingHand);
                if options.len() > 1 {
                    // the other files at this depth: choosing one opens it (the current one goes back up to this level)
                    egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClick).show(|ui| {
                        ui.set_min_width(230.0);
                        ui.label(egui::RichText::new(t("me.crumb_files")).small().weak());
                        for o in options {
                            let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(230.0), 24.0), Sense::click());
                            if o.current {
                                ui.painter().rect_filled(rect, 4.0, AMBER.gamma_multiply(0.20));
                            } else if r.hovered() {
                                ui.painter().rect_filled(rect, 4.0, ui.visuals().widgets.hovered.bg_fill);
                            }
                            let color = if o.current { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
                            ui.painter().text(rect.left_center() + egui::vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, &o.name, egui::FontId::proportional(12.5), color);
                            if o.subs > 0 {
                                ui.painter().text(rect.right_center() - egui::vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, format!("{} ({})", o.subs, o.parts), egui::FontId::proportional(11.0), ui.visuals().weak_text_color());
                            }
                            if r.clicked() {
                                actions.push(Action::OpenLevel(i, o.file));
                            }
                        }
                    });
                } else if resp.clicked() && !last {
                    actions.push(Action::GoUp(i));
                }
                if last {
                    break;
                }
                let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                draw_glyph(ui.painter(), r, Glyph::Closed, ui.visuals().weak_text_color());
            }
            if !c.local {
                return;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // [ Édition locale | Échap ]: the label is only a state (outlined), the key part is the way out
                let dark = tessera_studio_ui::tokens::text::ON_ACCENT;
                let label = ui.painter().layout_no_wrap(t("me.local_edit"), egui::FontId::proportional(11.5), AMBER);
                let key = ui.painter().layout_no_wrap(t("me.leave_key"), egui::FontId::proportional(11.5), dark);
                let (lw, kw) = (label.size().x + 16.0, if c.entered { key.size().x + 16.0 } else { 0.0 });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(lw + kw, 22.0), Sense::hover());
                let r = 5u8;
                ui.painter().rect_stroke(rect, r as f32, Stroke::new(1.2, AMBER), egui::StrokeKind::Inside);
                ui.painter().galley(egui::pos2(rect.left() + 8.0, rect.center().y - label.size().y / 2.0), label, AMBER);
                if c.entered {
                    let key_rect = Rect::from_min_max(egui::pos2(rect.right() - kw, rect.top()), rect.max);
                    let resp = ui.interact(key_rect, ui.scope_id().with("leave_local"), Sense::click());
                    let fill = if resp.hovered() { AMBER } else { AMBER.gamma_multiply(0.92) };
                    ui.painter().rect_filled(key_rect.shrink(1.0), egui::CornerRadius { nw: 0, sw: 0, ne: r - 1, se: r - 1 }, fill);
                    ui.painter().galley(key_rect.center() - key.size() / 2.0, key, dark);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("me.group_leave")).clicked() {
                        actions.push(Action::GoUp(c.names.len().saturating_sub(2)));
                    }
                }
                if c.entered {
                    ui.weak(t("me.rest"));
                    for (ghost, label) in [(false, "me.rest_hidden"), (true, "me.rest_ghost")] {
                        if ui.selectable_label(ghost_rest == ghost, t(label)).clicked() {
                            actions.push(Action::GhostRest(ghost));
                        }
                    }
                }
                if c.copies > 1 {
                    ui.colored_label(AMBER, tn("me.copies", c.copies, &[]));
                }
            });
        });
    });
}

// ---------------------------------------------------------------- steps

/// First, previous, next, last: a bar and a chevron, or a chevron alone.
fn step_button(ui: &mut Ui, width: f32, left: bool, end: bool, enabled: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 26.0), if enabled { Sense::click() } else { Sense::hover() });
    let visuals = ui.visuals();
    let fill = if enabled && resp.hovered() { visuals.widgets.hovered.weak_bg_fill } else { visuals.widgets.inactive.weak_bg_fill };
    ui.painter().rect_filled(rect, 6.0, fill);
    let color = if enabled { visuals.strong_text_color() } else { visuals.weak_text_color().gamma_multiply(0.5) };
    let (c, side, st) = (rect.center(), if left { -1.0 } else { 1.0 }, Stroke::new(1.6, color));
    ui.painter().add(egui::Shape::line(vec![c + Vec2::new(-3.0 * side, -5.0), c + Vec2::new(3.0 * side, 0.0), c + Vec2::new(-3.0 * side, 5.0)], st));
    if end {
        ui.painter().line_segment([c + Vec2::new(5.5 * side, -5.0), c + Vec2::new(5.5 * side, 5.0)], st);
    }
    resp
}

/// An arrow up to a bar: what goes there.
fn arrow_to_bar(p: &egui::Painter, c: egui::Pos2, down: bool, color: Color32) {
    let st = Stroke::new(1.4, color);
    let at = |x: f32, y: f32| if down { c + Vec2::new(y, x) } else { c + Vec2::new(x, y) };
    p.line_segment([at(-6.0, 0.0), at(3.0, 0.0)], st);
    p.add(egui::Shape::line(vec![at(0.0, -3.5), at(3.5, 0.0), at(0.0, 3.5)], st));
    p.line_segment([at(6.0, -5.0), at(6.0, 5.0)], st);
}

pub(crate) fn steps(ui: &mut Ui, v: &EditorView, actions: &mut Vec<Action>) {
    use tessera_studio_ui::widgets::icon_toggle;
    let (count, up_to) = v.steps;
    let current = v.build_step;
    // the new last step shows before it has a part
    let shown = count.max(current.unwrap_or(0)).max(1);
    let at = current.unwrap_or(shown);
    ui.vertical_centered(|ui| ui.label(egui::RichText::new(ta("me.step_of", &[&at.to_string(), &shown.to_string()])).size(15.0).strong()));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let width = ((ui.available_width().min(296.0) - 12.0) / 4.0).floor();
        for (left, end, to, tip) in [(true, true, 1, "me.step_first"), (true, false, at.saturating_sub(1), "me.step_prev"), (false, false, at + 1, "me.step_next"), (false, true, shown, "me.step_last")] {
            let enabled = to >= 1 && to <= shown && to != at;
            if step_button(ui, width, left, end, enabled).on_hover_text(t(tip)).clicked() {
                actions.push(Action::ChooseStep(Some(to)));
            }
        }
    });
    if shown > 1 {
        let mut n = at;
        ui.spacing_mut().slider_width = ui.available_width().min(296.0) - 8.0;
        if ui.add(egui::Slider::new(&mut n, 1..=shown).show_value(false).trailing_fill(true)).changed() {
            actions.push(Action::ChooseStep(Some(n)));
        }
    }
    let selected = v.props.is_some();
    // the step holding all the selection, if one does: there is nowhere to move it there
    let held: Vec<u32> = v.rows.iter().zip(&v.row_steps).filter(|(r, _)| r.selected && r.depth == 0).map(|(_, &s)| s).collect();
    let holds_all = held.first().copied().filter(|&n| held.iter().all(|&s| s == n));
    let add = ui.input(|i| i.modifiers.command);
    ui.spacing_mut().item_spacing.y = 2.0;
    egui::ScrollArea::vertical().id_salt("edit_steps").max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
        for n in 1..=shown {
            let size = v.step_sizes.get(n as usize - 1).copied().unwrap_or(0);
            let here = current == Some(n);
            // the whole line chooses the step
            let (rect, row) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), Sense::click());
            let visuals = ui.visuals().clone();
            let fill = if here { AMBER.gamma_multiply(0.18) } else if row.hovered() { visuals.widgets.hovered.weak_bg_fill } else { visuals.extreme_bg_color };
            ui.painter().rect_filled(rect, 5.0, fill);
            if here {
                ui.painter().rect_stroke(rect, 5.0, Stroke::new(1.0, AMBER), egui::StrokeKind::Inside);
            }
            let strong = if here { AMBER } else { visuals.text_color() };
            let colour = if up_to.is_some_and(|u| n > u) { visuals.weak_text_color() } else { strong };
            let font = egui::TextStyle::Body.resolve(ui.style());
            draw_glyph(ui.painter(), Rect::from_center_size(rect.left_center() + egui::vec2(11.0, 0.0), Vec2::splat(10.0)), if here { Glyph::Open } else { Glyph::Closed }, visuals.text_color());
            ui.painter().text(rect.left_center() + egui::vec2(22.0, 0.0), egui::Align2::LEFT_CENTER, ta("me.step_row", &[&n.to_string()]), font, colour);
            // a dot on the steps holding the selection
            if held.contains(&n) {
                ui.painter().circle_filled(rect.left_center() + egui::vec2(88.0, 0.0), 3.0, AMBER);
            }
            // the colours of what the step adds
            let mut colours: Vec<u32> = Vec::new();
            for (r, _) in v.rows.iter().zip(&v.row_steps).filter(|(r, &s)| s == n && r.depth == 0) {
                if let Some(c) = r.rgb.filter(|c| !colours.contains(c)) {
                    colours.push(c);
                }
            }
            for (k, &c) in colours.iter().take(6).enumerate() {
                let swatch = Rect::from_center_size(rect.left_center() + egui::vec2(100.0 + 13.0 * k as f32, 0.0), Vec2::splat(10.0));
                ui.painter().rect_filled(swatch, 2.0, color32(c));
                ui.painter().rect_stroke(swatch, 2.0, Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.5)), egui::StrokeKind::Outside);
            }
            let movable = selected && holds_all != Some(n);
            let right = if movable { rect.right() - 36.0 } else { rect.right() - 8.0 };
            ui.painter().text(egui::pos2(right, rect.center().y), egui::Align2::RIGHT_CENTER, tn("me.parts", size, &[]), egui::FontId::proportional(11.0), visuals.weak_text_color());
            let mut moved = false;
            if movable {
                let place = Rect::from_min_max(egui::pos2(rect.right() - 30.0, rect.top() + 2.0), rect.right_bottom() - egui::vec2(3.0, 2.0));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place).id_salt(("step_here", n)));
                moved = icon_toggle(&mut child, 22.0, false, |p, c, color| arrow_to_bar(p, c, false, color)).on_hover_text(t("me.step_here")).clicked();
            }
            if moved {
                actions.push(Action::StepHere(n));
            } else if row.clicked() {
                actions.push(Action::ChooseStep((!here).then_some(n)));
            }
            row.context_menu(|ui| {
                line_menu(ui, "me.step_insert_after", vec![Action::ChooseStep(Some(n)), Action::NewStep], actions);
                let ids: Vec<u64> = v.rows.iter().zip(&v.row_steps).filter(|(_, &s)| s == n).filter_map(|(r, _)| r.id).collect();
                line_menu(ui, "me.step_select", vec![Action::SelectRange(ids)], actions);
                if count > 1 {
                    // the parts of a step removed join the one before it (the first: the one after)
                    let key = if n > 1 { "me.step_merge" } else { "me.step_remove" };
                    line_menu(ui, key, vec![Action::ChooseStep(Some(n)), Action::RemoveStep], actions);
                }
            });
            // what the chosen step holds
            if here {
                for (r, _) in v.rows.iter().zip(&v.row_steps).filter(|(r, &s)| s == n && r.depth == 0) {
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        if let Some(c) = r.rgb {
                            let (swatch, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                            ui.painter().rect_filled(swatch, 2.0, color32(c));
                        }
                        if ui.selectable_label(r.selected, &r.label).clicked() {
                            if let Some(id) = r.id {
                                actions.push(Action::SelectLine { id, add });
                            }
                        }
                    });
                }
            }
        }
    });
    ui.add_space(4.0);
    ui.separator();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let new = icon_toggle(ui, 28.0, true, |p, c, color| {
            p.line_segment([c - Vec2::new(6.0, 0.0), c + Vec2::new(6.0, 0.0)], Stroke::new(1.6, color));
            p.line_segment([c - Vec2::new(0.0, 6.0), c + Vec2::new(0.0, 6.0)], Stroke::new(1.6, color));
        });
        if new.on_hover_text(t("me.step_new_tip")).clicked() {
            actions.push(Action::NewStep);
        }
        ui.add_enabled_ui(current.is_some(), |ui| {
            if icon_toggle(ui, 28.0, false, |p, c, color| draw_glyph(p, Rect::from_center_size(c, Vec2::splat(16.0)), Glyph::Eye, color)).on_hover_text(t("me.view_all_steps")).clicked() {
                actions.push(Action::ChooseStep(None));
            }
        });
        ui.add_enabled_ui(selected, |ui| {
            if icon_toggle(ui, 28.0, false, |p, c, color| arrow_to_bar(p, c, true, color)).on_hover_text(t("me.step_end_tip")).clicked() {
                actions.push(Action::StepEnd);
            }
        });
        ui.add_enabled_ui(selected && current.is_some() && current != holds_all, |ui| {
            if icon_toggle(ui, 28.0, false, |p, c, color| arrow_to_bar(p, c, false, color)).on_hover_text(t("me.step_here")).clicked() {
                actions.push(Action::StepHere(at));
            }
        });
        ui.add_enabled_ui(current.is_some() && count > 1, |ui| {
            let bin = icon_toggle(ui, 28.0, false, |p, c, color| {
                let st = Stroke::new(1.3, color);
                p.line_segment([c + Vec2::new(-6.0, -4.0), c + Vec2::new(6.0, -4.0)], st);
                p.line_segment([c + Vec2::new(-2.0, -6.0), c + Vec2::new(2.0, -6.0)], st);
                p.add(egui::Shape::line(vec![c + Vec2::new(-4.5, -4.0), c + Vec2::new(-3.5, 7.0), c + Vec2::new(3.5, 7.0), c + Vec2::new(4.5, -4.0)], st));
            });
            if bin.on_hover_text(t("me.step_remove")).clicked() {
                actions.push(Action::RemoveStep);
            }
        });
    });
}

// ---------------------------------------------------------------- header of the file

pub(crate) fn header(ui: &mut Ui, v: &EditorView, state: &mut PanelState, actions: &mut Vec<Action>) {
    // a new draft when the file (or the document, by an undo) is not the one it was made from
    if state.draft.is_none() || state.loaded != v.header {
        state.draft = Some(v.header.clone());
        state.loaded = v.header.clone();
    }
    // the fields a problem of the debugger points at blink for a couple of seconds
    let now = ui.input(|i| i.time);
    if let Some(f) = state.header_flash.as_mut() {
        f.start.get_or_insert(now);
    }
    let flash = state.header_flash.clone().filter(|f| f.start.is_some_and(|s| now - s < 2.6));
    if flash.is_none() {
        state.header_flash = None;
    }
    let Some(h) = state.draft.as_mut() else { return };
    let line = |ui: &mut Ui, label: &str, key: &str, text: &mut String| {
        ui.label(t(label));
        let resp = ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY));
        if key == "!LICENSE" && text.trim().is_empty() {
            ui.painter().rect_stroke(resp.rect, 4.0, Stroke::new(1.0, AMBER), egui::StrokeKind::Outside);
        }
        if let Some(f) = flash.as_ref().filter(|f| f.keys.iter().any(|k| k == key)) {
            let pulse = 0.5 + 0.5 * ((now - f.start.unwrap_or(now)) * std::f64::consts::TAU * 1.6).sin() as f32;
            ui.painter().rect_stroke(resp.rect.expand(2.0), 4.0, Stroke::new(2.0, AMBER.gamma_multiply(0.35 + 0.65 * pulse)), egui::StrokeKind::Outside);
            ui.ctx().request_repaint();
            if f.start == Some(now) {
                resp.scroll_to_me(Some(egui::Align::Center));
            }
        }
        ui.end_row();
    };
    egui::Grid::new("hd_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
        line(ui, "hd.description", "description", &mut h.description);
        line(ui, "hd.name", "Name", &mut h.name);
        line(ui, "hd.author", "Author", &mut h.author);
        line(ui, "hd.type", "type", &mut h.org);
        line(ui, "hd.license", "!LICENSE", &mut h.license);
        line(ui, "hd.category", "category", &mut h.category);
        line(ui, "hd.keywords", "keywords", &mut h.keywords);
    });
    ui.add_space(6.0);
    ui.label(t("hd.help"));
    let mut help = h.help.join("\n");
    if ui.add(egui::TextEdit::multiline(&mut help).desired_rows(2).desired_width(f32::INFINITY)).changed() {
        h.help = help.lines().map(str::to_string).collect();
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(t("hd.history")).strong());
        if ui.small_button(t("hd.history_add")).clicked() {
            let who = h.history.last().map(|x| x.1.clone()).filter(|w| !w.is_empty()).unwrap_or_else(|| h.author.clone());
            h.history.push((super::super::notice::today(), who, String::new()));
        }
    });
    let mut gone = None;
    for (i, (date, who, what)) in h.history.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(date).desired_width(76.0));
            ui.add(egui::TextEdit::singleline(who).desired_width(70.0));
            let room = (ui.available_width() - 26.0).max(40.0);
            ui.add(egui::TextEdit::singleline(what).desired_width(room));
            if ui.small_button("×").clicked() {
                gone = Some(i);
            }
        });
    }
    if let Some(i) = gone {
        h.history.remove(i);
    }
    if !h.other.is_empty() {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(t("hd.other")).strong()).on_hover_text(t("hd.other_tip"));
        for l in &h.other {
            ui.label(egui::RichText::new(l).monospace().weak().size(11.0));
        }
    }
    ui.add_space(8.0);
    let (changed, typed) = (*h != v.header, h.clone());
    let fillable = v.other_headers.iter().filter(|o| (*o).clone().fill_from(&typed)).count();
    let propagated = typed.clone();
    ui.horizontal(|ui| {
        if ui.add_enabled(changed, egui::Button::new(t("hd.apply"))).clicked() {
            actions.push(Action::ApplyHeader(typed));
        }
        if ui.add_enabled(changed, egui::Button::new(t("hd.revert"))).clicked() {
            state.draft = Some(v.header.clone());
        }
    });
    if !v.other_headers.is_empty() {
        ui.add_space(4.0);
        let button = egui::Button::new(ta("hd.propagate", &[&fillable.to_string()])).min_size(egui::vec2(ui.available_width(), 0.0));
        if ui.add_enabled(fillable > 0, button).clicked() {
            actions.push(Action::PropagateHeader(propagated));
        }
        ui.label(egui::RichText::new(t("hd.propagate_note")).weak().size(11.0));
    }
}

// ---------------------------------------------------------------- debugger

const RED: Color32 = Color32::from_rgb(0xE5, 0x53, 0x4B);
const ORANGE: Color32 = Color32::from_rgb(0xE0, 0xA0, 0x30);
const BLUE: Color32 = Color32::from_rgb(0x4C, 0x9B, 0xE8);

fn severity_color(s: tessera_core::Severity) -> Color32 {
    match s {
        tessera_core::Severity::Error => RED,
        tessera_core::Severity::Warning => ORANGE,
        tessera_core::Severity::Info => BLUE,
    }
}

/// The big floating window of the debugger: the problems on the left, the text of the file on the right.
pub(crate) fn debugger(ui: &mut Ui, v: &EditorView, files: &[String], active_file: usize, colors: &[(i32, String, u32)], state: &mut PanelState, actions: &mut Vec<Action>) {
    use tessera_core::Severity;
    let mut close = false;
    let min = state.debug_min;
    egui::Panel::bottom("debugger").resizable(!min).default_size(280.0).min_size(120.0).show(ui, |ui| {
        let name = |f: usize| files.get(f).map(|n| if n.is_empty() { t("me.main_model") } else { n.clone() }).unwrap_or_default();
        let count = |s: Severity| state.issues.iter().filter(|i| i.severity == s).count();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(t("dbg.title")).strong());
            if ui.button(t("dbg.analyze")).clicked() {
                actions.push(Action::Analyze);
            }
            if !min {
                ui.checkbox(&mut state.only_active, ta("dbg.only_active", &[&v.file_name]));
            }
            ui.separator();
            for (k, s, key) in [(0, Severity::Error, "dbg.errors"), (1, Severity::Warning, "dbg.warnings"), (2, Severity::Info, "dbg.infos")] {
                let mut shown = !state.hide[k];
                let label = egui::RichText::new(tn(key, count(s), &[])).color(severity_color(s));
                if ui.toggle_value(&mut shown, label).changed() {
                    state.hide[k] = !shown;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // close, then fold or unfold (the chevrons are drawn: the font has no glyph for them)
                let side = |ui: &mut Ui, tip: String, draw: &dyn Fn(&egui::Painter, Rect, Color32)| {
                    let (rect, r) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::click());
                    let col = if r.hovered() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
                    draw(ui.painter(), rect, col);
                    r.on_hover_text(tip).clicked()
                };
                if side(ui, t("dbg.close"), &|p, r, c| {
                    let (m, d) = (r.center(), 4.0);
                    p.line_segment([m + egui::vec2(-d, -d), m + egui::vec2(d, d)], Stroke::new(1.5, c));
                    p.line_segment([m + egui::vec2(-d, d), m + egui::vec2(d, -d)], Stroke::new(1.5, c));
                }) {
                    close = true;
                }
                let up = min;
                if side(ui, t(if min { "dbg.unfold" } else { "dbg.fold" }), &|p, r, c| {
                    let (m, d) = (r.center(), 5.0);
                    let k = if up { -1.0 } else { 1.0 };
                    p.line_segment([m + egui::vec2(-d, -k * d * 0.5), m + egui::vec2(0.0, k * d * 0.5)], Stroke::new(1.5, c));
                    p.line_segment([m + egui::vec2(0.0, k * d * 0.5), m + egui::vec2(d, -k * d * 0.5)], Stroke::new(1.5, c));
                }) {
                    state.debug_min = !state.debug_min;
                }
                // ticked problems first; else every fix that does not change a colour
                state.checked.retain(|k| state.issues.iter().any(|i| i.fix.is_some() && issue_key(i) == *k));
                let ticked = state.checked.len();
                let fixable = state.issues.iter().filter(|i| i.fix.as_ref().is_some_and(|f| !matches!(f, tessera_core::Fix::SetColor(..) | tessera_core::Fix::Nudge(..)))).count();
                if ticked > 0 {
                    if ui.button(ta("dbg.fix_checked", &[&ticked.to_string()])).on_hover_text(t("dbg.fix_checked_tip")).clicked() {
                        actions.push(Action::FixChecked(state.checked.clone()));
                    }
                } else if ui.add_enabled(fixable > 0, egui::Button::new(ta("dbg.fix_all", &[&fixable.to_string()]))).on_hover_text(t("dbg.fix_all_tip")).clicked() {
                    actions.push(Action::FixAll);
                }
                if !cfg!(target_arch = "wasm32") && ui.button(t("dbg.export")).on_hover_text(t("dbg.export_tip")).clicked() {
                    actions.push(Action::ExportQuality);
                }
                // tick or untick everything that has a fix
                let all: Vec<IssueKey> = state.issues.iter().filter(|i| i.fix.is_some()).map(issue_key).collect();
                if !all.is_empty() {
                    let everything = ticked == all.len();
                    if ui.selectable_label(everything, t(if everything { "dbg.untick_all" } else { "dbg.tick_all" })).on_hover_text(t("dbg.tick_tip")).clicked() {
                        state.checked = if everything { Vec::new() } else { all };
                    }
                }
            });
        });
        if min {
            return;
        }
        ui.separator();
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width() * 0.42, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::ScrollArea::vertical().id_salt("dbg_issues").auto_shrink([false, false]).show(ui, |ui| {
                    if state.issues.is_empty() {
                        ui.add_space(12.0);
                        ui.label(t("dbg.clean"));
                    }
                    for (i, it) in state.issues.iter().enumerate() {
                        let k = match it.severity { Severity::Error => 0, Severity::Warning => 1, Severity::Info => 2 };
                        if state.hide[k] || (state.only_active && it.file != active_file) {
                            continue;
                        }
                        let picked = state.picked == Some(i);
                        let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), Sense::click());
                        if picked {
                            ui.painter().rect_filled(rect, 4.0, AMBER.gamma_multiply(0.18));
                            ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, AMBER), egui::StrokeKind::Inside);
                        } else if r.hovered() {
                            ui.painter().rect_filled(rect, 4.0, Color32::from_white_alpha(10));
                        }
                        ui.painter().circle_filled(rect.left_center() + egui::vec2(12.0, 0.0), 5.0, severity_color(it.severity));
                        let place = match it.line {
                            Some(l) => format!("{} · {}", name(it.file), ta("dbg.line", &[&l.to_string()])),
                            None => name(it.file),
                        };
                        let title = t(&format!("dbg.{}", it.code));
                        ui.painter().text(rect.min + egui::vec2(26.0, 6.0), egui::Align2::LEFT_TOP, title, egui::FontId::proportional(13.0), ui.visuals().text_color());
                        let sub = if it.subject.is_empty() { place } else { format!("{}  ·  {}", it.subject, place) };
                        // how far the part is from the grid, and what that amounts to
                        let sub = match it.category() {
                            Some(c) => format!("{sub}  ·  Δ{:.2} LDU, {}", it.score.unwrap_or(0.0), t(&format!("dbg.gap_{c}"))),
                            None => sub,
                        };
                        // an unofficial colour: the colour it has, an arrow, the closest official one (what the quick fix gives)
                        if it.code == "color_not_official" {
                            let now = it.subject.rsplit_once('(').and_then(|(_, c)| c.trim_end_matches(')').parse::<i32>().ok());
                            let to = match &it.fix {
                                Some(tessera_core::Fix::SetColor(_, c)) => Some(*c),
                                _ => None,
                            };
                            let rgb = |c: i32| colors.iter().find(|x| x.0 == c).map(|x| x.2);
                            let label = |c: i32| colors.iter().find(|x| x.0 == c).map_or(String::new(), |x| format!("{} ({})", x.1.replace('_', " "), c));
                            let mut x = rect.right() - 30.0 - if to.is_some() { 52.0 } else { 20.0 };
                            let y = rect.center().y;
                            if let Some(v) = now.and_then(rgb) {
                                let sw = egui::Rect::from_center_size(egui::pos2(x + 9.0, y), Vec2::splat(18.0));
                                super::chip::paint(ui, sw, super::chip::Size::Medium, &super::chip::Chip { code: now.unwrap_or(0), name: "", rgb: v }, false, false);
                                ui.interact(sw, ui.scope_id().with(("now", it.line, it.file)), Sense::hover()).on_hover_text(label(now.unwrap_or(0)));
                                x += 22.0;
                            }
                            if let Some(v) = to.and_then(rgb) {
                                let a = egui::pos2(x + 2.0, y);
                                ui.painter().line_segment([a, a + egui::vec2(8.0, 0.0)], Stroke::new(1.3, ui.visuals().weak_text_color()));
                                ui.painter().line_segment([a + egui::vec2(8.0, 0.0), a + egui::vec2(5.0, -3.0)], Stroke::new(1.3, ui.visuals().weak_text_color()));
                                ui.painter().line_segment([a + egui::vec2(8.0, 0.0), a + egui::vec2(5.0, 3.0)], Stroke::new(1.3, ui.visuals().weak_text_color()));
                                let sw = egui::Rect::from_center_size(egui::pos2(x + 24.0, y), Vec2::splat(18.0));
                                super::chip::paint(ui, sw, super::chip::Size::Medium, &super::chip::Chip { code: to.unwrap_or(0), name: "", rgb: v }, true, false);
                                ui.interact(sw, ui.scope_id().with(("to", it.line, it.file)), Sense::hover()).on_hover_text(label(to.unwrap_or(0)));
                            }
                        }

                        ui.painter().text(rect.min + egui::vec2(26.0, 23.0), egui::Align2::LEFT_TOP, sub, egui::FontId::proportional(11.0), ui.visuals().weak_text_color());
                        // a box to tick the problems whose fix you want (only those that have one)
                        let mut on_box = false;
                        if it.fix.is_some() {
                            let key = issue_key(it);
                            let bx = egui::Rect::from_center_size(rect.right_center() - egui::vec2(16.0, 0.0), egui::vec2(16.0, 16.0));
                            let br = ui.interact(bx.expand(3.0), ui.scope_id().with(("tick", i)), Sense::click());
                            let on = state.checked.contains(&key);
                            ui.painter().rect_filled(bx, 3.0, if on { AMBER } else { Color32::TRANSPARENT });
                            ui.painter().rect_stroke(bx, 3.0, Stroke::new(1.3, if on || br.hovered() { AMBER } else { ui.visuals().weak_text_color() }), egui::StrokeKind::Inside);
                            if on {
                                let (a, b, c) = (bx.left_top() + egui::vec2(3.5, 8.5), bx.left_top() + egui::vec2(6.5, 11.5), bx.left_top() + egui::vec2(12.5, 4.5));
                                ui.painter().add(egui::Shape::line(vec![a, b, c], Stroke::new(1.8, Color32::BLACK)));
                            }
                            if br.on_hover_text(t("dbg.tick_one")).clicked() {
                                if on {
                                    state.checked.retain(|k| *k != key);
                                } else {
                                    state.checked.push(key);
                                }
                                on_box = true;
                            }
                        }
                        if r.clicked() && !on_box {
                            actions.push(Action::PickIssue(i));
                        }
                    }
                });
            });
            ui.separator();
            ui.vertical(|ui| {
                let it = state.picked.and_then(|i| state.issues.get(i)).cloned();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(name(state.source_file)).strong());
                    ui.label(egui::RichText::new(ta("dbg.lines", &[&state.source.len().to_string()])).weak());
                });
                let tall = (ui.available_height() - 110.0).max(120.0);
                source_lines(ui, state, "dbg_source", "", tall, actions);
                ui.separator();
                let Some(it) = it else {
                    ui.label(egui::RichText::new(t("dbg.pick")).weak());
                    return;
                };
                ui.label(egui::RichText::new(t(&format!("dbg.{}", it.code))).strong());
                ui.label(t(&format!("dbg.{}_why", it.code)));
                ui.horizontal(|ui| {
                    if let (Some(_), Some(i)) = (&it.fix, state.picked) {
                        if ui.button(t(&format!("dbg.{}_fix", it.code))).clicked() {
                            actions.push(Action::FixIssue(i));
                        }
                    }
                    if ui.button(t("dbg.go")).on_hover_text(t("dbg.go_tip")).clicked() {
                        if let Some(i) = state.picked {
                            actions.push(Action::GoToIssue(i));
                        }
                    }
                });
            });
        });
    });
    if close {
        state.debug_open = false;
    }
}

/// The text of the file shown, with the line of the picked problem lit, the lines of the selected parts
/// lit too (the view scrolls to them when the selection changes), and what was taken out, struck through.
/// A search keeps the lines that hold it. Long lines scroll sideways.
fn source_lines(ui: &mut Ui, state: &mut PanelState, id: &str, search: &str, tall: f32, actions: &mut Vec<Action>) {
    const LINE: f32 = 15.0;
    const GUTTER: f32 = 50.0;
    let it = state.picked.and_then(|i| state.issues.get(i)).cloned();
    let search = search.to_lowercase();
    let font = egui::FontId::monospace(11.0);
    let glyph = ui.fonts_mut(|f| f.glyph_width(&font, 'm'));
    let widest = state.source.iter().map(|l| l.text.trim_end().chars().count()).max().unwrap_or(0);
    let content = GUTTER + widest as f32 * glyph + 12.0;
    let scroll_to_selection = std::mem::take(&mut state.sel_scroll);
    let mut scrolled = false;
    egui::ScrollArea::both().id_salt(id).max_height(tall).auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let width = ui.available_width().max(content);
        let ghosts: Vec<(usize, &Ghost)> = state.ghosts.iter().enumerate().filter(|(_, g)| g.file == state.source_file).collect();
        let mut next_ghost = 0;
        let ghost_row = |ui: &mut Ui, k: usize, g: &Ghost, actions: &mut Vec<Action>| {
            let row = ui.horizontal(|ui| {
                if small_icon(ui, t("dbg.restore_line"), &|p, r, c| draw_rollback(p, r, c)) {
                    actions.push(Action::RestoreLine(k));
                }
                let label = ui.add(egui::Label::new(egui::RichText::new(g.text.trim_end()).monospace().size(11.0).weak()).wrap_mode(egui::TextWrapMode::Extend));
                ui.painter().line_segment([label.rect.left_center(), label.rect.right_center()], Stroke::new(1.0, ui.visuals().weak_text_color()));
            });
            ui.painter().rect_filled(row.response.rect.expand2(egui::vec2(2.0, 0.0)), 2.0, RED.gamma_multiply(0.10));
        };
        for lv in &state.source {
            if !search.is_empty() && !lv.text.to_lowercase().contains(&search) {
                continue;
            }
            while next_ghost < ghosts.len() && ghosts[next_ghost].1.at < lv.line {
                ghost_row(ui, ghosts[next_ghost].0, ghosts[next_ghost].1, actions);
                next_ghost += 1;
            }
            let hot = it.as_ref().is_some_and(|it| it.file == state.source_file && it.line == Some(lv.line));
            let selected = lv.id.is_some_and(|id| state.sel_ids.contains(&id));
            let text = lv.text.trim_end();
            // the `0 FILE` line stays: taking it out would join two files
            let keeps = text.trim_start().starts_with("0 FILE");
            let (rect, row) = ui.allocate_exact_size(egui::vec2(width, LINE), if lv.id.is_some() { Sense::click() } else { Sense::hover() });
            if hot {
                if let Some(it) = &it {
                    ui.painter().rect_filled(rect, 2.0, severity_color(it.severity).gamma_multiply(0.30));
                }
            } else if selected {
                ui.painter().rect_filled(rect, 2.0, AMBER.gamma_multiply(0.22));
            } else if row.hovered() {
                ui.painter().rect_filled(rect, 2.0, Color32::from_white_alpha(10));
            }
            // a click on the line of a part selects it (⌘/Ctrl: adds it to, or takes it out of, the selection)
            if let (Some(part), true) = (lv.id, row.clicked()) {
                let mut ids = state.sel_ids.clone();
                if ui.input(|i| i.modifiers.command) {
                    match ids.iter().position(|&x| x == part) {
                        Some(k) => {
                            ids.remove(k);
                        }
                        None => ids.push(part),
                    }
                } else {
                    ids = vec![part];
                }
                // the text already shows it: no need to scroll to it when the selection comes back changed
                state.sel_ids = ids.clone();
                actions.push(Action::SelectRange(ids));
            }
            if ui.is_rect_visible(rect) {
                let colour = if hot { Color32::WHITE } else if text.trim_start().starts_with("0 STEP") { BLUE } else if selected { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
                let mid = rect.center().y;
                ui.painter().text(egui::pos2(rect.left() + 18.0, mid), egui::Align2::LEFT_CENTER, format!("{:>3}", lv.line), font.clone(), ui.visuals().weak_text_color());
                ui.painter().text(egui::pos2(rect.left() + GUTTER, mid), egui::Align2::LEFT_CENTER, text, font.clone(), colour);
            }
            // the way to take the line out shows under the pointer
            if !keeps && row.hovered() {
                let at = Rect::from_min_size(rect.min, egui::vec2(16.0, LINE));
                let del = ui.interact(at, ui.scope_id().with((id, "del", lv.line)), Sense::click());
                let m = at.center();
                ui.painter().line_segment([m + egui::vec2(-4.0, 0.0), m + egui::vec2(4.0, 0.0)], Stroke::new(1.6, if del.hovered() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() }));
                if del.on_hover_text(t("dbg.delete_line")).clicked() {
                    actions.push(Action::DeleteLine { file: state.source_file, line: lv.line, text: lv.text.clone() });
                }
            }
            if let (true, Some(_)) = (hot, &it) {
                if state.picked.is_some() && ui.ctx().data(|d| d.get_temp::<usize>(egui::Id::NULL.with(("scrolled", id)))) != state.picked {
                    ui.scroll_to_rect(Rect::from_min_size(rect.min, egui::vec2(1.0, LINE)), Some(egui::Align::Center));
                    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::NULL.with(("scrolled", id)), state.picked.unwrap_or(0)));
                }
            } else if selected && scroll_to_selection && !scrolled {
                ui.scroll_to_rect(Rect::from_min_size(rect.min, egui::vec2(1.0, LINE)), Some(egui::Align::Center));
                scrolled = true;
            }
        }
        // what was taken out at the end of the file
        while next_ghost < ghosts.len() {
            ghost_row(ui, ghosts[next_ghost].0, ghosts[next_ghost].1, actions);
            next_ghost += 1;
        }
    });
}

// ---------------------------------------------------------------- the File panel

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum FileTab {
    #[default]
    Info,
    Text,
    Problems,
}

/// One panel for a file of the model: its header, its text and its problems.
pub(crate) fn file_panel(ui: &mut Ui, v: &EditorView, files: &[String], active_file: usize, state: &mut PanelState, actions: &mut Vec<Action>) {
    let name = |f: usize| files.get(f).map(|n| if n.is_empty() { t("me.main_model") } else { n.clone() }).unwrap_or_default();
    let shown = if state.file_tab == FileTab::Info { active_file } else { state.source_file };
    let of_file = |f: usize| state.issues.iter().filter(|i| i.file == f).count();
    let label = |f: usize| match of_file(f) {
        0 => name(f),
        n => format!("{}  ({n})", name(f)),
    };
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("file_choice").width((ui.available_width() - 34.0).max(80.0)).truncate().selected_text(label(shown)).show_ui(ui, |ui| {
            for f in 0..files.len() {
                if ui.selectable_label(f == shown, label(f)).clicked() {
                    actions.push(Action::ShowFile(f));
                }
            }
        });
        // the large window at the bottom: problems and text side by side
        if tessera_studio_ui::widgets::icon_toggle(ui, 24.0, state.debug_open, |p, c, color| {
            let line = Stroke::new(1.4, color);
            p.add(egui::Shape::line(vec![c + egui::vec2(-4.0, -2.0), c + egui::vec2(0.0, -6.0), c + egui::vec2(4.0, -2.0)], line));
            p.add(egui::Shape::line(vec![c + egui::vec2(-4.0, 2.0), c + egui::vec2(0.0, 6.0), c + egui::vec2(4.0, 2.0)], line));
        }).on_hover_text(t("file.expand")).clicked() {
            if state.debug_open {
                state.debug_open = false;
            } else {
                actions.push(Action::Analyze);
            }
        }
    });
    // the problems of the file shown, not of the whole model (the choice above counts them file by file)
    let problems = match of_file(shown) {
        0 => t("file.problems"),
        n => format!("{} {n}", t("file.problems")),
    };
    ui.horizontal(|ui| {
        for (tab, label) in [(FileTab::Info, t("file.info")), (FileTab::Text, t("file.text")), (FileTab::Problems, problems)] {
            if ui.selectable_label(state.file_tab == tab, label).clicked() {
                actions.push(Action::FileTab(tab));
            }
        }
    });
    ui.add_space(4.0);
    match state.file_tab {
        FileTab::Info => {
            header(ui, v, state, actions);
            // a sub-model leaves for a file of its own
            if active_file != 0 && cfg!(not(target_arch = "wasm32")) {
                ui.add_space(6.0);
                if ui.button(t("me.export_file")).on_hover_text(t("me.export_file_tip")).clicked() {
                    actions.push(Action::ExportFile(files.get(active_file).cloned().unwrap_or_default()));
                }
            }
        }
        FileTab::Text => {
            ui.add(egui::TextEdit::singleline(&mut state.text_search).hint_text(t("file.search")).desired_width(f32::INFINITY));
            let search = state.text_search.clone();
            let below = if state.picked.is_some() { 190.0 } else { 30.0 };
            let bottom = crate::dock::body_bottom(ui).unwrap_or_else(|| ui.ctx().content_rect().bottom());
            let tall = (bottom - ui.cursor().top() - below).max(140.0);
            source_lines(ui, state, "file_source", &search, tall, actions);
            issue_card(ui, state, actions);
            ui.weak(ta("dbg.lines", &[&state.source.len().to_string()]));
        }
        FileTab::Problems => problem_list(ui, state, files, shown, actions),
    }
}

/// The picked problem: what it is, what can be done, and the way to the next one.
fn issue_card(ui: &mut Ui, state: &PanelState, actions: &mut Vec<Action>) {
    let Some((i, it)) = state.picked.and_then(|i| state.issues.get(i).map(|it| (i, it.clone()))) else { return };
    // the problems of the file the text shows: the arrows go from one to the next in that file
    let same: Vec<usize> = state.issues.iter().enumerate().filter(|(_, o)| o.file == it.file).map(|(k, _)| k).collect();
    let n = same.len();
    let at = same.iter().position(|&k| k == i).unwrap_or(0);
    egui::Frame::group(ui.style()).stroke(Stroke::new(1.0, severity_color(it.severity))).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.strong(t(&format!("dbg.{}", it.code)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(">").clicked() {
                    actions.push(Action::PickIssue(same[(at + 1) % n]));
                }
                ui.label(format!("{}/{n}", at + 1));
                if ui.small_button("<").clicked() {
                    actions.push(Action::PickIssue(same[(at + n - 1) % n]));
                }
            });
        });
        ui.weak(t(&format!("dbg.{}_why", it.code)));
        ui.horizontal_wrapped(|ui| {
            if it.fix.is_some() && ui.button(t(&format!("dbg.{}_fix", it.code))).clicked() {
                actions.push(Action::FixIssue(i));
            }
            if ui.button(t("dbg.go")).on_hover_text(t("dbg.go_tip")).clicked() {
                actions.push(Action::GoToIssue(i));
            }
            let line = state.source.iter().find(|l| it.file == state.source_file && Some(l.line) == it.line);
            if let Some(l) = line.filter(|l| !l.text.trim_start().starts_with("0 FILE")) {
                if ui.button(t("dbg.delete_line")).clicked() {
                    actions.push(Action::DeleteLine { file: state.source_file, line: l.line, text: l.text.clone() });
                }
            }
        });
    });
}

fn problem_list(ui: &mut Ui, state: &mut PanelState, files: &[String], shown: usize, actions: &mut Vec<Action>) {
    use tessera_core::Severity;
    if !state.issues.iter().any(|i| i.file == shown) {
        ui.label(t("dbg.clean"));
        return;
    }
    let count = |s: Severity| state.issues.iter().filter(|i| i.file == shown && i.severity == s).count();
    ui.horizontal_wrapped(|ui| {
        for (s, key) in [(Severity::Error, "dbg.errors"), (Severity::Warning, "dbg.warnings"), (Severity::Info, "dbg.infos")] {
            if count(s) > 0 {
                ui.colored_label(severity_color(s), tn(key, count(s), &[]));
            }
        }
    });
    for (i, it) in state.issues.iter().enumerate().filter(|(_, it)| it.file == shown) {
        let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 38.0), Sense::click());
        if !ui.is_rect_visible(rect) {
            continue;
        }
        let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let on = state.picked == Some(i);
        p.rect_filled(rect, 6.0, if r.hovered() { ui.visuals().widgets.hovered.weak_bg_fill } else { ui.visuals().extreme_bg_color });
        if on {
            p.rect_stroke(rect, 6.0, Stroke::new(1.0, AMBER), egui::StrokeKind::Inside);
        }
        p.circle_filled(rect.left_center() + egui::vec2(12.0, 0.0), 4.0, severity_color(it.severity));
        let file = files.get(it.file).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| t("me.main_model"));
        let place = it.line.map_or_else(|| file.clone(), |l| format!("{file} · {}", ta("dbg.line", &[&l.to_string()])));
        let sub = if it.subject.is_empty() { place } else { format!("{}  ·  {place}", it.subject) };
        p.text(rect.min + egui::vec2(24.0, 5.0), egui::Align2::LEFT_TOP, t(&format!("dbg.{}", it.code)), egui::FontId::proportional(12.5), ui.visuals().strong_text_color());
        p.text(rect.min + egui::vec2(24.0, 22.0), egui::Align2::LEFT_TOP, sub, egui::FontId::proportional(10.0), ui.visuals().weak_text_color());
        if r.clicked() {
            actions.push(Action::ShowProblem(i));
        }
    }
    ui.add_space(4.0);
    ui.weak(t("file.click_line"));
    ui.horizontal(|ui| {
        let fixable = state.issues.iter().filter(|i| i.fix.as_ref().is_some_and(|f| !matches!(f, tessera_core::Fix::SetColor(..) | tessera_core::Fix::Nudge(..)))).count();
        if ui.add_enabled(fixable > 0, egui::Button::new(ta("dbg.fix_all", &[&fixable.to_string()]))).on_hover_text(t("dbg.fix_all_tip")).clicked() {
            actions.push(Action::FixAll);
        }
        if !cfg!(target_arch = "wasm32") && ui.button(t("dbg.export")).on_hover_text(t("dbg.export_tip")).clicked() {
            actions.push(Action::ExportQuality);
        }
    });
}

#[cfg(test)]
mod history_tests {
    use super::*;
    use super::super::versions::{Kind, Version};

    #[test]
    fn the_history_panel_lays_out_and_shows_only_what_changed() {
        let old = "0 a\n0 b\n0 c\n0 d\n0 e\n0 f\n";
        let new = "0 a\n0 b\n0 c\n0 d\n0 e\n0 g\n";
        let changes = changed_lines(&super::super::versions::diff(old, new).unwrap());
        assert_eq!((changes.added, changes.removed), (1, 1));
        assert_eq!(changes.lines.iter().flatten().map(|l| l.1.as_str()).collect::<Vec<_>>(), vec!["0 e", "0 f", "0 g"]);
        let versions = vec![Version { id: 2, time: 0, kind: Kind::Marked, parts: 3, name: "cab".into() }, Version { id: 1, time: 0, kind: Kind::Opened, parts: 2, name: String::new() }];
        let mut state = PanelState::default();
        state.history = HistoryState { available: true, unsaved: true, versions, picked: Some(2), changes: Some(changes), ..Default::default() };
        let ctx = egui::Context::default();
        let mut actions = Vec::new();
        for asking in [false, true] {
            state.history.asking = asking;
            ctx.run_ui(Default::default(), |ui| history(ui, &mut state, &mut actions)).drop_without_applying_deltas();
        }
        assert!(actions.is_empty(), "drawing asks for nothing");
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;

    #[test]
    fn every_tab_of_the_file_panel_lays_out_and_asks_for_nothing() {
        let issue = tessera_core::Issue { severity: tessera_core::Severity::Error, code: "bad_line", file: 0, line: Some(1), subject: String::new(), fix: None, score: None };
        let mut state = PanelState { issues: vec![issue], picked: Some(0), ..Default::default() };
        let mut actions = Vec::new();
        let ctx = egui::Context::default();
        for tab in [FileTab::Text, FileTab::Problems] {
            state.file_tab = tab;
            ctx.run_ui(Default::default(), |ui| {
                issue_card(ui, &state, &mut actions);
                source_lines(ui, &mut state, "t", "x", 200.0, &mut actions);
                problem_list(ui, &mut state, &["a.ldr".into()], 0, &mut actions);
            })
            .drop_without_applying_deltas();
        }
        assert!(actions.is_empty());
    }
}
