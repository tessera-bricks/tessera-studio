//! The timeline as the mock-up draws it: a panel along the bottom of the window, full width. A
//! header (transport, time code, loop, work zone, legend, zoom), the layers on the left (objects,
//! their parameters with a value and a stopwatch, a line for a formula) and the tracks on the
//! right (a ruler with the playhead, keys as ◆ linear, ● eased, ■ held).

mod header;
mod tracks;
mod keys;
mod windows;
mod pane;
pub(super) use header::icon_button;
use tracks::draw_key;

use crate::rail::{draw_icon, Icon};
use super::{easing_for, Msg, TimelineUi};
use crate::dock::CardStyle;
use crate::i18n::t;
use crate::shots::ShotUi;
use crate::stage_panel::StageUi;
use egui::{pos2, vec2, Color32, Rect, Stroke};
use std::collections::HashMap;
use tessera_timeline::{Animatable, Easing};

const ROW_H: f32 = 26.0;
/// How far the properties of a layer are set in, under its icon.
const PROP_INDENT: f32 = 12.0;
const LEFT_W: f32 = 372.0;
const RULER_H: f32 = 26.0;
const GRAB: f32 = 7.0;
/// Space before 0 s on the tracks, so the first keys are not cut by the edge.
const PAD: f32 = 10.0;
pub(super) const ORANGE: Color32 = crate::tokens::ACCENT;

/// A line of the layers column (and of the tracks beside it).
#[derive(Clone)]
enum Row {
    /// An object: `cameras/cam1`, `model`...
    Layer(String),
    /// A parameter, or a group of parameters (the x y z of a position, the numbers of an assembly):
    /// its paths, one number each. A group folded is one row for all its numbers; unfolded it is a
    /// title and each number has a row (and keys) of its own, `depth` 1.
    Param { label: String, paths: Vec<String>, group: Option<(String, bool)>, depth: u8 },
    /// The formula that drives a parameter.
    Formula { path: String },
    /// The cuts between cameras.
    Cuts,
}

/// The look of a key: ◆ for a linear move, ■ held, ● any easing.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Diamond,
    Circle,
    Square,
}

fn shape_of(e: Easing) -> Shape {
    match e {
        Easing::Linear => Shape::Diamond,
        Easing::Step => Shape::Square,
        _ => Shape::Circle,
    }
}

/// `mm:ss:ff` of a time at `fps`.
pub fn time_code(t: f64, fps: f64) -> String {
    let fps = fps.max(1.0);
    let frames = (t.max(0.0) * fps).round() as u64;
    let f = frames % fps.round() as u64;
    let secs = frames / fps.round() as u64;
    format!("{:02}:{:02}:{:02}", secs / 60, secs % 60, f)
}

/// A readable label for a parameter name (`position`, `orbit/yaw`...): the translation if there is one.
fn param_label(base: &str) -> String {
    let key = format!("timeline.param.{}", base.replace('/', "_"));
    let text = t(&key);
    if text != key {
        return text;
    }
    let mut c = base.replace('/', " ").chars().collect::<Vec<_>>();
    if let Some(f) = c.first_mut() {
        *f = f.to_ascii_uppercase();
    }
    c.into_iter().collect()
}

/// Whether an object of the timeline is part of the setting (sky, ground, lights...).
fn is_setting_layer(object: &str) -> bool {
    matches!(object, "params" | "stage" | "sky" | "ground" | "platform" | "cavern") || ["walls/", "scatter/", "waterfalls/", "lights/", "solids/"].iter().any(|p| object.starts_with(p))
}

/// The icon of a layer, after the kind of its object.
fn layer_icon(object: &str) -> Icon {
    match object.split('/').next().unwrap_or(object) {
        "model" => Icon::Model,
        "view" | "cameras" => Icon::Camera,
        "lights" => Icon::Lights,
        "pois" => Icon::Poi,
        "compositions" => Icon::Compose,
        "params" => Icon::Params,
        "walls" => Icon::Wall,
        "solids" => Icon::Solid,
        "scatter" => Icon::Scatter,
        "waterfalls" => Icon::Water,
        _ => Icon::Setting,
    }
}

/// What "cut" aims at: the composition looked at, else the camera selected.
fn cut_target(shots: &ShotUi) -> Option<String> {
    shots.looking_comp.clone().or_else(|| shots.selected.and_then(|i| shots.cameras.get(i)).map(|c| c.id.clone()))
}

/// The rows of the numbers of an unfolded group (X Y Z, R G B...), or just the formulas of a folded one.
fn push_members(rows: &mut Vec<Row>, ui: &TimelineUi, object: &str, members: &[String], open: bool, depth: u8) {
    for m in members {
        if open {
            let leaf = m.rsplit('/').next().unwrap_or("");
            let label = match leaf {
                "0" => "X".to_string(),
                "1" => "Y".to_string(),
                "2" => "Z".to_string(),
                "r" | "g" | "b" | "x" | "y" => leaf.to_uppercase(),
                _ => param_label(m.strip_prefix(&format!("{object}/")).unwrap_or(m)),
            };
            rows.push(Row::Param { label, paths: vec![m.clone()], group: None, depth });
        }
        if ui.tl.formula_of(m).is_some() {
            rows.push(Row::Formula { path: m.clone() });
        }
    }
}

/// The rows of the layers column and what to draw in each.
fn build_rows(ui: &mut TimelineUi, stage: &mut StageUi, shots: &mut ShotUi) -> Vec<Row> {
    let mut objects = ui.scene(stage, shots).objects();
    // A setting that is switched off draws nothing: its layers are not offered (their keys stay, and the rows come back
    // with it). Unless the animation itself switches it on and off.
    let switched_by_animation = ui.tl.track("stage/enabled").is_some() || ui.tl.formula_of("stage/enabled").is_some() || ui.tl.links.iter().any(|l| l.dest == "stage/enabled");
    if !stage.enabled && !switched_by_animation {
        objects.retain(|o| !is_setting_layer(o));
    }
    // the cuts first: their row stays at the top of the panel
    let mut rows = vec![Row::Cuts];
    let filter = ui.layer_filter.trim().to_lowercase();
    if !filter.is_empty() {
        objects.retain(|o| o.to_lowercase().contains(&filter) || tracks::layer_title(o, shots, &stage.state).to_lowercase().contains(&filter));
    }
    for object in objects {
        rows.push(Row::Layer(object.clone()));
        if !ui.layers_open.contains(&object) {
            continue;
        }
        let paths: Vec<String> = ui.scene(stage, shots).paths_of(&object).into_iter().filter(|p| !ui.tl.is_inactive_motion(p)).collect();
        let mut done: Vec<String> = Vec::new();
        // the scene's settings go under the sections of its panel (a planet, the suns...)
        if object == "params" {
            let group_of = |path: &str| stage.state.params.iter().find(|p| path.strip_prefix("params/") == Some(p.id.as_str())).and_then(|p| p.group.clone());
            let mut groups: Vec<Option<String>> = Vec::new();
            for g in paths.iter().map(|p| group_of(p)) {
                if !groups.contains(&g) {
                    groups.push(g);
                }
            }
            for g in groups {
                let members: Vec<String> = paths.iter().filter(|p| group_of(p) == g).cloned().collect();
                let under = g.filter(|_| members.len() > 1).map(|name| {
                    let id = format!("params/group:{name}");
                    let open = ui.groups_open.contains(&id);
                    rows.push(Row::Param { label: crate::i18n::decor(&name), paths: members.clone(), group: Some((id, open)), depth: 0 });
                    open
                });
                if under == Some(false) {
                    for path in members.iter().filter(|p| ui.tl.formula_of(p).is_some()) {
                        rows.push(Row::Formula { path: path.clone() });
                    }
                    continue;
                }
                for path in &members {
                    let label = stage.state.params.iter().find(|p| path.strip_prefix("params/") == Some(p.id.as_str())).map_or_else(|| path.clone(), |p| crate::i18n::decor(&p.label));
                    rows.push(Row::Param { label, paths: vec![path.clone()], group: None, depth: u8::from(under.is_some()) });
                    if ui.tl.formula_of(path).is_some() {
                        rows.push(Row::Formula { path: path.clone() });
                    }
                }
            }
            continue;
        }
        for path in &paths {
            let name = path.strip_prefix(&format!("{object}/")).unwrap_or(path);
            // the numbers that share a prefix (position/0 1 2, assembly/progress spread...) are a group
            let prefix = name.rsplit_once('/').map(|(b, _)| b.to_string());
            let members: Vec<String> = match &prefix {
                Some(b) => paths.iter().filter(|q| q.strip_prefix(&format!("{object}/{b}/")).is_some_and(|rest| !rest.contains('/'))).cloned().collect(),
                None => Vec::new(),
            };
            if let (Some(prefix), true) = (&prefix, members.len() >= 2) {
                if done.contains(prefix) {
                    continue;
                }
                done.push(prefix.clone());
                let id = format!("{object}/{prefix}");
                let open = ui.groups_open.contains(&id);
                rows.push(Row::Param { label: param_label(prefix), paths: members.clone(), group: Some((id, open)), depth: 0 });
                push_members(&mut rows, ui, &object, &members, open, 1);
                continue;
            }
            let label = param_label(name);
            rows.push(Row::Param { label, paths: vec![path.clone()], group: None, depth: 0 });
            if ui.tl.formula_of(path).is_some() {
                rows.push(Row::Formula { path: path.clone() });
            }
        }
    }
    rows
}

impl TimelineUi {
    /// Seconds -> x on the tracks, for the area starting at `left` and `width` wide.
    fn x_of(&self, left: f32, width: f32, t: f64) -> f32 {
        left + PAD + ((t - self.view_start) * self.px_per_second(width)) as f32
    }

    fn t_of(&self, left: f32, width: f32, x: f32) -> f64 {
        self.view_start + ((x - left - PAD) as f64 / self.px_per_second(width)).max(-1e9)
    }

    fn px_per_second(&self, width: f32) -> f64 {
        ((width - 2.0 * PAD) as f64 / self.tl.duration.max(0.1)) * self.zoom.max(1.0)
    }

    /// Keeps the visible part of the timeline inside it.
    fn clamp_view(&mut self, width: f32) {
        let visible = (width - 2.0 * PAD) as f64 / self.px_per_second(width);
        self.view_start = self.view_start.clamp(0.0, (self.tl.duration - visible).max(0.0));
    }

    /// The keys of a scene setting that is a choice or a switch hold their value up to the next one.
    fn hold_scene_choices(&mut self, state: &tessera_stage::StageState) {
        for track in &mut self.s.tl.tracks {
            let Some(id) = track.path.strip_prefix("params/") else { continue };
            if state.params.iter().any(|p| p.id == id && !p.options.is_empty()) {
                for key in &mut track.keys {
                    key.easing = tessera_timeline::Easing::Step;
                }
            }
        }
    }

    /// The panel along the bottom of the window. Call it after the status bar and before the dock.
    pub fn bottom_panel(&mut self, ui: &mut egui::Ui, stage: &mut StageUi, shots: &mut ShotUi, selected: Option<crate::gizmo::Anchor>) {
        let st = CardStyle::of(ui.visuals());
        self.hold_scene_choices(&stage.state);
        self.track_history(ui.ctx());
        if self.panel_open {
            self.transport_keys(ui.ctx());
        }
        // a light or camera picked in the 3D view becomes the object the keys go to, and its layer opens
        if selected != self.seen_selection {
            self.seen_selection = selected;
            if let Some(o) = selected.and_then(|a| super::object_of(stage, shots, a)) {
                self.layers_open.insert(o.clone());
                self.object = Some(o);
            }
        }
        let frame = egui::Frame::NONE.fill(if ui.visuals().dark_mode { crate::tokens::bg::FIELD } else { ui.visuals().panel_fill }).inner_margin(egui::Margin::ZERO);
        if !self.panel_open {
            // folded: the playback bar; its chevron unfolds
            self.player_bar(ui, stage, shots);
            self.history_keys(ui.ctx(), false);
            return;
        }
        let panel = egui::Panel::bottom("timeline_panel").frame(frame).resizable(true).min_size(150.0).default_size(self.panel_height);
        let shown = panel.show(ui, |ui| {
            self.header(ui, stage, shots, &st);
            if ui.available_width() >= pane::PANE_FROM {
                egui::Panel::right("timeline_pane").exact_size(pane::PANE_W).resizable(false).frame(egui::Frame::NONE.fill(st.card).inner_margin(egui::Margin::same(8))).show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("timeline_pane_scroll").auto_shrink([false, false]).show(ui, |ui| self.side_pane(ui, stage, shots));
                });
            }
            let rows = build_rows(self, stage, shots);
            self.body(ui, stage, shots, &rows, &st);
        });
        self.panel_rect = Some(shown.response.rect);
        let over = ui.ctx().pointer_hover_pos().is_some_and(|pos| shown.response.rect.contains(pos));
        self.history_keys(ui.ctx(), over);
    }

    // ---------------------------------------------------------------- header

    // ---------------------------------------------------------------- body
}

/// The group row `cameras/cam1/position` or `.../orbit` of a camera or light: its object and whether it is in orbit mode.
fn motion_switch(group: &str, tl: &tessera_timeline::Timeline) -> Option<(String, bool)> {
    let (object, family) = group.rsplit_once('/')?;
    if !matches!(family, "position" | "orbit") || !(object.starts_with("cameras/") || object.starts_with("lights/")) {
        return None;
    }
    Some((object.to_string(), tl.is_orbit(object)))
}

/// The little button of a position / orbit row that switches to the other mode; true when clicked.
fn motion_pill(ui: &mut egui::Ui, p: &egui::Painter, lrow: Rect, indent: f32, orbit: bool) -> bool {
    let r = Rect::from_min_size(pos2(lrow.left() + 100.0 + indent, lrow.top() + 4.0), vec2(58.0, lrow.height() - 8.0));
    let resp = ui.interact(r, egui::Id::NULL.with(("motion", lrow.top() as i32)), egui::Sense::click()).on_hover_text(t("timeline.motion_tip"));
    let fill = if resp.hovered() { Color32::from_white_alpha(60) } else { Color32::from_white_alpha(32) };
    p.rect_filled(r, 8.0, fill);
    p.rect_stroke(r, 8.0, egui::Stroke::new(1.0, ORANGE.gamma_multiply(0.8)), egui::StrokeKind::Inside);
    p.text(r.center(), egui::Align2::CENTER_CENTER, t(if orbit { "timeline.motion_position" } else { "timeline.motion_orbit" }), egui::FontId::proportional(11.0), ORANGE);
    resp.clicked()
}

/// The same switch with both choices shown and a picture of them, on the title of an unfolded group. True when the other is picked.
fn motion_choice(ui: &mut egui::Ui, p: &egui::Painter, lrow: Rect, indent: f32, orbit: bool) -> bool {
    let id = egui::Id::NULL.with(("motion", lrow.top() as i32));
    let mut picked = false;
    let mut x = lrow.left() + 100.0 + indent;
    for (arc, key, w) in [(false, "timeline.path_line", 50.0), (true, "timeline.path_arc", 38.0)] {
        let r = Rect::from_min_size(pos2(x, lrow.top() + 4.0), vec2(w, lrow.height() - 8.0));
        let resp = ui.interact(r, id.with(arc), egui::Sense::click()).on_hover_text(t("timeline.motion_tip"));
        let on = arc == orbit;
        p.rect_filled(r, 6.0, if on { ORANGE } else if resp.hovered() { Color32::from_white_alpha(40) } else { Color32::from_white_alpha(18) });
        p.text(r.center(), egui::Align2::CENTER_CENTER, t(key), egui::FontId::proportional(11.0), if on { crate::tokens::bg::BAR } else { Color32::from_gray(190) });
        picked |= resp.clicked() && !on;
        x += w + 2.0;
    }
    let help = Rect::from_center_size(pos2(x + 10.0, lrow.center().y), vec2(16.0, 16.0));
    p.circle_stroke(help.center(), 7.0, Stroke::new(1.0, Color32::from_gray(150)));
    p.text(help.center(), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(10.0), Color32::from_gray(190));
    ui.interact(help, id.with("help"), egui::Sense::hover()).on_hover_ui(motion_help);
    picked
}

/// The two ways a camera goes from a key to the next, drawn.
fn motion_help(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        for (arc, name, text) in [(false, "timeline.path_line", "timeline.path_line_tip"), (true, "timeline.path_arc", "timeline.path_arc_tip")] {
            ui.vertical(|ui| {
                ui.set_width(150.0);
                let (r, _) = ui.allocate_exact_size(vec2(150.0, 96.0), egui::Sense::hover());
                let p = ui.painter();
                p.rect_filled(r, 6.0, crate::tokens::bg::FIELD);
                let target = pos2(r.center().x, r.bottom() - 18.0);
                let (a, b) = (pos2(r.left() + 30.0, r.top() + 40.0), pos2(r.right() - 30.0, r.top() + 40.0));
                for k in [a, b] {
                    p.line_segment([k, target], Stroke::new(1.0, Color32::from_gray(90)));
                }
                if arc {
                    let radius = (a - target).length();
                    let (from, to) = ((a - target).angle(), (b - target).angle());
                    let points = (0..=16).map(|i| target + radius * egui::Vec2::angled(from + (to - from) * i as f32 / 16.0)).collect();
                    p.add(egui::Shape::line(points, Stroke::new(1.5, ORANGE)));
                } else {
                    p.line_segment([a, b], Stroke::new(1.5, ORANGE));
                }
                for k in [a, b] {
                    draw_key(p, k, Shape::Diamond, ORANGE, None);
                }
                p.circle_filled(target, 4.0, Color32::WHITE);
                ui.strong(t(name));
                ui.weak(t(text));
            });
        }
    });
}

fn trim(s: f64) -> String {
    let t = format!("{s:.2}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

// ---------------------------------------------------------------- small drawn widgets

#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Start,
    Play,
    Pause,
    End,
}

pub(super) fn pill(ui: &mut egui::Ui, st: &CardStyle, text: &str, strong: bool) {
    egui::Frame::NONE.fill(st.header).stroke(Stroke::new(1.0, st.border)).corner_radius(6).inner_margin(egui::Margin::symmetric(9, 3)).show(ui, |ui| {
        let r = egui::RichText::new(text).monospace().size(14.0).color(st.title);
        ui.label(if strong { r.strong() } else { r });
    });
}

fn legend(ui: &mut egui::Ui, st: &CardStyle) {
    // right to left: the last drawn is the first on the left
    let item = |ui: &mut egui::Ui, shape: Shape, text: String| {
        ui.label(egui::RichText::new(text).size(11.0).color(st.icon));
        let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
        draw_key(ui.painter(), rect.center(), shape, st.icon, None);
    };
    item(ui, Shape::Square, t("timeline.ease_hold"));
    item(ui, Shape::Circle, t("timeline.ease_smooth"));
    item(ui, Shape::Diamond, t("timeline.ease_linear"));
    ui.label(egui::RichText::new(format!("{} :", t("timeline.legend"))).size(11.0).color(st.grip));
}

fn draw_chevron(p: &egui::Painter, c: egui::Pos2, open: bool, color: Color32) {
    crate::widgets::chevron(p, c, open, color);
}

fn draw_eye(p: &egui::Painter, c: egui::Pos2, on: bool, color: Color32) {
    let s = Stroke::new(1.4, color);
    let pts: Vec<egui::Pos2> = (0..=12).map(|k| { let a = std::f32::consts::PI * k as f32 / 12.0; c + vec2(-7.0 + 14.0 * k as f32 / 12.0, -4.0 * a.sin()) }).collect();
    let low: Vec<egui::Pos2> = (0..=12).map(|k| { let a = std::f32::consts::PI * k as f32 / 12.0; c + vec2(-7.0 + 14.0 * k as f32 / 12.0, 4.0 * a.sin()) }).collect();
    p.add(egui::Shape::line(pts, s));
    p.add(egui::Shape::line(low, s));
    if on {
        p.circle_filled(c, 2.4, color);
    } else {
        p.line_segment([c + vec2(-7.0, 6.0), c + vec2(7.0, -6.0)], s);
    }
}

fn draw_stopwatch(p: &egui::Painter, c: egui::Pos2, color: Color32) {
    p.circle_stroke(c + vec2(0.0, 1.0), 7.0, Stroke::new(1.6, color));
    p.line_segment([c + vec2(-2.5, -8.0), c + vec2(2.5, -8.0)], Stroke::new(1.6, color));
    p.line_segment([c + vec2(0.0, 1.0), c + vec2(3.0, -2.5)], Stroke::new(1.6, color));
}

#[cfg(test)]
mod tests;
