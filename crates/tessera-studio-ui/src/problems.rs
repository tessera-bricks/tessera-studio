//! The "Problems" panel: the files the model asks for and nobody has, and where the missing parts should be.

use crate::i18n::{t, ta};
use crate::light_gizmos::{project, GizmoView};
use crate::ui::ModelInfo;
use crate::view_menu::{Request, ViewMenu};
use tessera_core::ModelData;

const RED: egui::Color32 = egui::Color32::from_rgb(0xFF, 0x6B, 0x6B);

/// A part the library does not have.
#[derive(Debug, Clone, PartialEq)]
pub struct MissingPart {
    pub name: String,
    /// Where it is placed, in the coordinates of the 3D view.
    pub places: Vec<[f32; 3]>,
    /// The sub-models it is placed in.
    pub inside: Vec<String>,
}

impl MissingPart {
    /// The places of `name` in the model.
    pub fn of(m: &ModelData, name: &str) -> MissingPart {
        let (mut places, mut inside) = (Vec::new(), Vec::<String>::new());
        for i in m.instances.iter().filter(|i| i.part == name) {
            // the model has Y down, the view Y up
            places.push([i.matrix[3] as f32, -(i.matrix[7] as f32), -(i.matrix[11] as f32)]);
            if let Some(node) = m.nodes.get(i.node) {
                if !inside.contains(&node.name) {
                    inside.push(node.name.clone());
                }
            }
        }
        MissingPart { name: name.to_string(), places, inside }
    }
}

/// What is unfolded in the list, and what is marked in the 3D view.
#[derive(Default)]
pub struct Problems {
    open: Option<String>,
    pub marked: Option<String>,
}

/// The list as text, one file a line.
fn as_text(info: &ModelInfo) -> String {
    let models = info.missing.iter().cloned();
    let parts = info.missing_parts.iter().map(|p| format!("{} x{}", p.name, p.places.len()));
    models.chain(parts).collect::<Vec<_>>().join("\n")
}

/// A line of the list; true when clicked.
fn row(ui: &mut egui::Ui, name: &str, count: Option<usize>, open: bool) -> bool {
    let st = crate::dock::CardStyle::of(ui.visuals());
    let (r, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(r, 6.0, if open { st.active.gamma_multiply(0.18) } else { st.header });
    if open {
        p.rect_stroke(r, 6.0, egui::Stroke::new(1.0, st.active), egui::StrokeKind::Inside);
    }
    p.circle_filled(egui::pos2(r.left() + 13.0, r.center().y), 4.0, RED);
    p.with_clip_rect(egui::Rect::from_min_max(r.min, egui::pos2(r.right() - 56.0, r.bottom()))).text(egui::pos2(r.left() + 26.0, r.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(12.0), st.title);
    if let Some(n) = count {
        p.text(egui::pos2(r.right() - 28.0, r.center().y), egui::Align2::RIGHT_CENTER, format!("\u{d7}{n}"), egui::FontId::proportional(11.0), st.icon);
        crate::widgets::chevron(p, egui::pos2(r.right() - 14.0, r.center().y), open, st.icon);
    }
    response.clicked()
}

pub fn show(ui: &mut egui::Ui, info: &ModelInfo, state: &mut Problems, view: &mut ViewMenu) {
    ui.set_max_width(ui.available_width().min(296.0));
    let count = info.missing.len() + info.missing_parts.len();
    if count == 0 {
        ui.label(t("problems.none"));
        return;
    }
    ui.strong(ta(if count == 1 { "problems.one" } else { "problems.count" }, &[&count.to_string()]));
    ui.weak(t("problems.incomplete"));
    if !info.missing.is_empty() {
        ui.add_space(4.0);
        crate::widgets::caption(ui, &t("problems.submodels"));
        for name in &info.missing {
            row(ui, name, None, false);
        }
    }
    if !info.missing_parts.is_empty() {
        ui.add_space(4.0);
        crate::widgets::caption(ui, &t("problems.parts"));
        for part in &info.missing_parts {
            let open = state.open.as_deref() == Some(part.name.as_str());
            if row(ui, &part.name, Some(part.places.len()), open) {
                state.open = (!open).then(|| part.name.clone());
            }
            if open {
                ui.weak(ta("problems.where", &[&part.places.len().to_string(), &part.inside.join(", ")]));
                if crate::widgets::primary_button(ui, &t("problems.show"), ui.available_width()) {
                    state.marked = Some(part.name.clone());
                    if let Some(look) = frame(&part.places) {
                        view.request(look);
                    }
                }
            }
        }
    }
    ui.add_space(4.0);
    if ui.button(t("problems.copy")).clicked() {
        ui.ctx().copy_text(as_text(info));
    }
}

/// The view that goes to the middle of the places.
fn frame(places: &[[f32; 3]]) -> Option<Request> {
    let first = *places.first()?;
    let (lo, hi) = places.iter().fold((first, first), |(lo, hi), p| ([0, 1, 2].map(|k| lo[k].min(p[k])), [0, 1, 2].map(|k| hi[k].max(p[k]))));
    Some(Request::Look { go: true, point: [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0) })
}

/// A dashed square at each place of the marked part, and the line that names it and takes the marks away.
pub fn markers(ctx: &egui::Context, painter: &egui::Painter, ppp: f32, view: egui::Rect, info: &ModelInfo, state: &mut Problems, gv: &GizmoView) {
    let Some(part) = state.marked.as_deref().and_then(|name| info.missing_parts.iter().find(|p| p.name == name)) else { return };
    for place in &part.places {
        let Some(at) = project(&gv.camera, gv.rect, place.map(f64::from)) else { continue };
        let r = egui::Rect::from_center_size(egui::pos2(at[0] / ppp, at[1] / ppp), egui::vec2(26.0, 26.0));
        painter.rect_filled(r, 4.0, RED.gamma_multiply(0.25));
        let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
        painter.extend(egui::Shape::dashed_line(&corners, egui::Stroke::new(1.5, RED), 5.0, 3.0));
    }
    let mut close = false;
    egui::Area::new(egui::Id::NULL.with("problem_marks")).order(egui::Order::Middle).pivot(egui::Align2::CENTER_BOTTOM).fixed_pos(view.center_bottom() - egui::vec2(0.0, 12.0)).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(ta("problems.banner", &[&part.name, &part.places.len().to_string()])).extend());
                close = ui.button("\u{d7}").clicked();
            });
        });
    });
    if close {
        state.marked = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_goes_to_the_middle_of_the_places() {
        assert_eq!(frame(&[]), None);
        assert_eq!(frame(&[[0.0, 2.0, 0.0], [10.0, 4.0, -6.0]]), Some(Request::Look { go: true, point: [5.0, 3.0, -3.0] }));
    }

    #[test]
    fn a_missing_part_knows_its_places() {
        let part = MissingPart { name: "61332a.dat".into(), places: vec![[0.0; 3]; 4], inside: vec![] };
        let info = ModelInfo { name: "m".into(), instances: 4, groups: 1, step_count: 1, parts: vec![], missing: vec!["cabine.ldr".into()], missing_parts: vec![part], unofficial: Default::default(), unofficial_count: 0, nodes: vec![], chapters: vec![], ..Default::default() };
        assert_eq!(as_text(&info), "cabine.ldr\n61332a.dat x4");
        let ctx = egui::Context::default();
        let mut state = Problems { open: Some("61332a.dat".into()), marked: None };
        ctx.run_ui(Default::default(), |ui| show(ui, &info, &mut state, &mut ViewMenu::default())).drop_without_applying_deltas();
    }
}
