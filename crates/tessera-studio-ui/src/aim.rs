//! Aiming: the things a camera can be pointed at, found under the cursor and lit up when hovered.
//!
//! A camera has two points, where it stands and what it looks at. This module is about the second:
//! the model's centre, the lights (the sun included) and the points of interest are *targets*; the
//! one under the cursor is highlighted, and a click in aim mode (or a double-click anywhere) sends the
//! camera's aim there. Everything works on world coordinates, like the gizmos, so the tests need no window.

use crate::light_gizmos::{handles, project, GizmoView, Handle};
use tessera_stage::{ModelContext, StageState};

/// Pixels the cursor may be from a target to be on it.
pub const HIT_RADIUS: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AimKind {
    Model,
    Light,
    Poi,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AimTarget {
    pub kind: AimKind,
    pub label: String,
    pub world: [f64; 3],
    /// A locked point of interest does not move when dragged (shown with a padlock).
    pub locked: bool,
}

/// Everything the camera can be aimed at: the model's centre, each enabled light (`lights` off hides
/// them, as when the setting is off) and the points of interest.
pub fn targets(state: &StageState, ctx: &ModelContext, lights: bool, model_label: &str) -> Vec<AimTarget> {
    let mut out = vec![AimTarget { kind: AimKind::Model, label: model_label.to_string(), world: ctx.center, locked: false }];
    if lights {
        for (h, world) in handles(state, ctx) {
            // a spot's target is not somewhere to look at: its position (the lamp) is
            if let Handle::Sun(i) | Handle::Position(i) = h {
                out.push(AimTarget { kind: AimKind::Light, label: state.lighting[i].id.clone(), world, locked: false });
            }
        }
    }
    out.extend(state.pois.iter().map(|p| AimTarget { kind: AimKind::Poi, label: p.name.clone(), world: p.world(ctx), locked: p.locked }));
    out
}

/// The target under `cursor` (physical pixels): the nearest one within [`HIT_RADIUS`].
pub fn hover(targets: &[AimTarget], view: &GizmoView, cursor: [f32; 2]) -> Option<usize> {
    targets
        .iter()
        .enumerate()
        .filter_map(|(i, t)| project(&view.camera, view.rect, t.world).map(|s| (i, ((s[0] - cursor[0]).powi(2) + (s[1] - cursor[1]).powi(2)).sqrt())))
        .filter(|(_, d)| *d <= HIT_RADIUS)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Draws the points of interest (a diamond and their name), and, to help aiming, a faint ring on
/// every target while `aiming` and a bright ring with its name on the one hovered.
pub fn draw(painter: &egui::Painter, ppp: f32, targets: &[AimTarget], view: &GizmoView, hovered: Option<usize>, aiming: bool) {
    let accent = egui::Color32::from_rgb(255, 190, 60);
    for (i, t) in targets.iter().enumerate() {
        let Some(s) = project(&view.camera, view.rect, t.world).map(|s| egui::pos2(s[0] / ppp, s[1] / ppp)) else { continue };
        if t.kind == AimKind::Poi {
            let d = 7.0;
            let diamond = vec![s + egui::vec2(0.0, -d), s + egui::vec2(d, 0.0), s + egui::vec2(0.0, d), s + egui::vec2(-d, 0.0)];
            painter.add(egui::Shape::convex_polygon(diamond, egui::Color32::from_rgb(30, 30, 34), egui::Stroke::new(1.6, accent)));
            if t.locked {
                crate::widgets::padlock(painter, s + egui::vec2(12.0, -11.0), true, accent);
            }
            if hovered != Some(i) {
                label(painter, s + egui::vec2(0.0, 12.0), &t.label);
            }
        }
        if hovered == Some(i) {
            painter.circle_stroke(s, 18.0, egui::Stroke::new(2.5, accent));
            painter.circle_stroke(s, 22.0, egui::Stroke::new(1.0, accent.gamma_multiply(0.5)));
            label(painter, s + egui::vec2(0.0, 26.0), &t.label);
        } else if aiming {
            painter.circle_stroke(s, 14.0, egui::Stroke::new(1.2, accent.gamma_multiply(0.45)));
        }
    }
}

/// A small dot where the camera looks: the point it turns about (the aim of the view or of the camera looked through).
pub fn draw_aim_point(painter: &egui::Painter, ppp: f32, view: &GizmoView) {
    let Some(s) = project(&view.camera, view.rect, view.camera.target.to_array().map(f64::from)).map(|s| egui::pos2(s[0] / ppp, s[1] / ppp)) else { return };
    painter.circle_filled(s, 3.5, egui::Color32::from_black_alpha(150));
    painter.circle_filled(s, 2.2, egui::Color32::WHITE);
    painter.circle_stroke(s, 6.0, egui::Stroke::new(1.0, egui::Color32::from_white_alpha(130)));
}

fn label(painter: &egui::Painter, at: egui::Pos2, text: &str) {
    let font = egui::FontId::proportional(11.0);
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        painter.text(at + egui::vec2(dx, dy), egui::Align2::CENTER_TOP, text, font.clone(), egui::Color32::from_black_alpha(200));
    }
    painter.text(at, egui::Align2::CENTER_TOP, text, font, egui::Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_render::Camera;
    use tessera_stage::{preset, PoiSpec};

    fn view() -> GizmoView {
        let mut camera = Camera::fit(glam::Vec3::ZERO, 100.0);
        camera.distance = 600.0;
        GizmoView { camera, rect: [0.0, 0.0, 800.0, 600.0], ctx: ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 } }
    }

    #[test]
    fn the_model_the_lights_and_the_points_of_interest_are_targets() {
        let mut state = preset("studio").or_else(|| preset("plateau")).unwrap();
        state.pois.push(PoiSpec::new("poi1", "Porte", [0.5, 0.0, 0.0]));
        let ts = targets(&state, &view().ctx, true, "Modèle");
        assert_eq!(ts[0].kind, AimKind::Model);
        assert!(ts.iter().any(|t| t.kind == AimKind::Poi && t.label == "Porte" && t.world == [50.0, 0.0, 0.0]));
        assert!(ts.iter().any(|t| t.kind == AimKind::Light), "the lights can be aimed at (the sun included)");
        let off = targets(&state, &view().ctx, false, "Modèle");
        assert!(off.iter().all(|t| t.kind != AimKind::Light));
    }

    #[test]
    fn the_target_under_the_cursor_is_found_and_only_that_one() {
        let v = view();
        let mut state = preset("plateau").unwrap();
        state.pois.push(PoiSpec::new("poi1", "Porte", [1.0, 0.0, 0.0]));
        let ts = targets(&state, &v.ctx, false, "Modèle");
        let s = project(&v.camera, v.rect, ts[1].world).unwrap();
        assert_eq!(hover(&ts, &v, [s[0] + 5.0, s[1] - 4.0]), Some(1));
        assert_eq!(hover(&ts, &v, [s[0] + 60.0, s[1]]), None, "far from everything");
        let c = project(&v.camera, v.rect, ts[0].world).unwrap();
        assert_eq!(hover(&ts, &v, c), Some(0), "the model's centre");
    }
}
