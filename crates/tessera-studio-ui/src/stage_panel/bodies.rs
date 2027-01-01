//! The sky of any setting with a painted one: what is behind (its own sky, or space) and the bodies standing in it (mockup « Ciel —
//! fond et astres »). The list is a view of the scene's settings (`params/<id>`): a row is selected, its settings show below, and the
//! timeline animates them like any other.

use super::{group, param_row};
use crate::i18n::{decor, t, ta};
use tessera_stage::{AerialSky, ParamSpec, SkySpec, StageState};

const FAR: [&str; 3] = ["galaxy", "pulsar", "black_hole"];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Body {
    /// 1 is the setting's own sun.
    Sun(usize),
    /// From 0.
    Planet(usize),
    Far(usize),
}

impl Body {
    /// Its name among the hidden ones; the first sun cannot be hidden.
    fn key(self) -> Option<&'static str> {
        match self {
            Body::Sun(1) => None,
            Body::Sun(n) => Some(AerialSky::HIDDEN[n - 2]),
            Body::Planet(n) => Some(AerialSky::HIDDEN[2 + n]),
            Body::Far(n) => Some(FAR[n]),
        }
    }

    fn name(self) -> String {
        match self {
            Body::Sun(n) => ta("stage.body_sun", &[&n.to_string()]),
            Body::Planet(n) => ta("stage.body_planet", &[&(n + 1).to_string()]),
            Body::Far(n) => t(&format!("stage.body_{}", FAR[n])),
        }
    }

    /// The setting `id` is one of this body's.
    fn owns(self, id: &str) -> bool {
        match self {
            Body::Sun(1) => id == "sun_az" || id == "sun_el",
            Body::Sun(n) => id.starts_with(&format!("sun{n}_")),
            Body::Planet(n) => id.starts_with(&format!("planet{}_", n + 1)),
            Body::Far(n) => id.strip_prefix(FAR[n]).is_some_and(|rest| rest.starts_with('_') && rest != "_on"),
        }
    }
}

fn aerial(state: &StageState) -> Option<AerialSky> {
    match state.sky {
        SkySpec::Clouds(c) => c.aerial,
        _ => None,
    }
}

fn aerial_mut(state: &mut StageState) -> Option<&mut AerialSky> {
    match &mut state.sky {
        SkySpec::Clouds(c) => c.aerial.as_mut(),
        _ => None,
    }
}

pub(super) fn in_space(state: &StageState) -> bool {
    aerial(state).is_some_and(|a| a.backdrop > 0.5)
}

fn of_stars(id: &str) -> bool {
    id == "stars" || id.starts_with("star_") || id == "nebula" || id.starts_with("nebula_")
}

/// Is this setting shown by this part of the panel rather than in the scene's own list?
pub(super) fn is_body_setting(state: &StageState, p: &ParamSpec) -> bool {
    if !state.takes_bodies() {
        return false;
    }
    let sun_or_planet = p.id == "sun_az" || p.id == "sun_el" || p.id.starts_with("planet");
    sun_or_planet || p.targets.iter().any(|t| ["suns", "sun2", "sun3", "planet", "space"].iter().any(|k| t.path.strip_prefix("sky/aerial/").is_some_and(|rest| rest.starts_with(k))))
}

/// Space behind everything, or the setting's own sky; over a ground, whether space brings the night.
pub(super) fn backdrop(ui: &mut egui::Ui, state: &mut StageState) -> bool {
    let mut changed = false;
    group(ui, "sky_backdrop", &crate::widgets::sentence(&t("stage.backdrop")), true, None, |ui| {
        let now = usize::from(in_space(state));
        let labels = [t("stage.backdrop_sky"), t("stage.backdrop_space")];
        if let Some(i) = crate::widgets::segmented(ui, &[(&labels[0], true), (&labels[1], true)], now).filter(|&i| i != now) {
            state.add_bodies();
            if let Some(a) = aerial_mut(state) {
                a.backdrop = i as f64;
                changed = true;
            }
        }
        let Some(a) = aerial(state).filter(|a| a.backdrop > 0.5 && a.grounded > 0.5) else { return };
        if state.ground.is_none() {
            return;
        }
        ui.label(egui::RichText::new(t("stage.under_space")).size(12.0));
        let now = usize::from(a.night < 0.5);
        let labels = [t("stage.under_space_night"), t("stage.under_space_scene")];
        if let Some(i) = crate::widgets::segmented(ui, &[(&labels[0], true), (&labels[1], true)], now).filter(|&i| i != now) {
            if let Some(a) = aerial_mut(state) {
                a.night = f64::from(u8::from(i == 0));
                changed = true;
            }
        }
    });
    changed
}

/// Stars and nebula, in space.
pub(super) fn stars(ui: &mut egui::Ui, state: &mut StageState) -> bool {
    let ids: Vec<String> = state.params.iter().filter(|p| of_stars(&p.id)).map(|p| p.id.clone()).collect();
    if !in_space(state) || ids.is_empty() {
        return false;
    }
    let mut changed = false;
    group(ui, "sky_stars", &crate::widgets::sentence(&t("stage.stars_nebula")), false, None, |ui| {
        for id in &ids {
            changed |= param_row(ui, state, id);
        }
    });
    changed
}

fn listed(state: &StageState) -> Vec<Body> {
    let a = aerial(state);
    let suns = a.map_or(1, |a| a.suns.round().clamp(1.0, 3.0) as usize);
    let planets = a.map_or(0, |a| a.planet_count.round().clamp(0.0, 3.0) as usize);
    let mut out: Vec<Body> = (1..=suns).map(Body::Sun).collect();
    out.extend((0..planets).map(Body::Planet));
    if let Some(s) = a.and_then(|a| a.space) {
        let shown = [s.galaxy.shown, s.pulsar.shown, s.black_hole.shown];
        out.extend((0..3).filter(|&n| shown[n] > 0.5).map(Body::Far));
    }
    out
}

fn set(state: &mut StageState, id: &str, value: f64) -> bool {
    tessera_timeline::set_stage_param(state, id, value)
}

/// One more of a kind (the first one absent), and its row selected.
fn add(state: &mut StageState, kind: Body) -> Option<Body> {
    state.add_bodies();
    let a = aerial(state)?;
    let body = match kind {
        Body::Sun(_) => {
            let n = a.suns.round() as usize + 1;
            set(state, "sun_count", (n - 1) as f64).then_some(Body::Sun(n))
        }
        Body::Planet(_) => {
            let n = a.planet_count.round() as usize;
            let ok = set(state, "planet_count", (n + 1) as f64);
            // in air a planet fades a little into the blue, the farther ones less
            if a.backdrop < 0.5 {
                set(state, &format!("planet{}_haze", n + 1), [0.3, 0.2, 0.15][n.min(2)]);
            }
            ok.then_some(Body::Planet(n))
        }
        Body::Far(n) => set(state, &format!("{}_on", FAR[n]), 1.0).then_some(Body::Far(n)),
    };
    if let (Some(key), Some(a)) = (body.and_then(Body::key), aerial_mut(state)) {
        a.set_hidden(key, false);
    }
    body
}

fn remove(state: &mut StageState, body: Body) {
    match body {
        Body::Sun(n) => state.remove_sun(n),
        Body::Planet(n) => state.remove_planet(n),
        Body::Far(n) => {
            set(state, &format!("{}_on", FAR[n]), 0.0);
            if let Some(a) = aerial_mut(state) {
                a.set_hidden(FAR[n], false);
            }
        }
    }
}

/// Where a planet's setting folds away: its colours, its rings, the finer ones; `None` stays in sight.
fn fold(id: &str) -> Option<&'static str> {
    let key = id.split_once('_').map_or("", |(_, rest)| rest);
    if key == "palette" || key == "shuffle" || key.starts_with("color_") {
        Some("stage.body_colors")
    } else if key.starts_with("ring") || key == "align" {
        Some("stage.body_rings")
    } else if ["swirl", "seed", "axis_roll", "axis_tilt", "guide", "explode", "pieces", "haze", "craters", "crater_shape", "crater_spread"].contains(&key) {
        Some("stage.advanced")
    } else {
        None
    }
}

/// The settings of the selected body. `sun` draws the glow and size of the setting's own sun.
fn settings(ui: &mut egui::Ui, state: &mut StageState, body: Body, sun: &mut dyn FnMut(&mut egui::Ui, &mut StageState) -> bool) -> (bool, bool) {
    let ids: Vec<String> = state.params.iter().filter(|p| body.owns(&p.id) && tessera_stage::is_visible(&state.params, p)).map(|p| p.id.clone()).collect();
    let (mut changed, mut params) = (false, false);
    crate::widgets::caption(ui, &body.name());
    let folded = |id: &str| matches!(body, Body::Planet(_)).then(|| fold(id)).flatten();
    for id in ids.iter().filter(|id| folded(id).is_none()) {
        params |= param_row(ui, state, id);
    }
    if body == Body::Sun(1) {
        changed |= sun(ui, state);
    }
    for title in ["stage.body_colors", "stage.body_rings", "stage.advanced"] {
        let inside: Vec<&String> = ids.iter().filter(|id| folded(id) == Some(title)).collect();
        if !inside.is_empty() {
            egui::CollapsingHeader::new(crate::widgets::sentence(&t(title))).id_salt(("body", title)).show(ui, |ui| {
                for id in inside {
                    params |= param_row(ui, state, id);
                }
            });
        }
    }
    (changed, params)
}

/// The list of the bodies and the selected one's settings. Returns (the sky changed, a setting changed).
pub(super) fn list(ui: &mut egui::Ui, state: &mut StageState, sun: &mut dyn FnMut(&mut egui::Ui, &mut StageState) -> bool) -> (bool, bool) {
    let (mut changed, mut params) = (false, false);
    let memory = egui::Id::NULL.with("sky_body");
    group(ui, "sky_bodies", &crate::widgets::sentence(&t("stage.bodies")), true, None, |ui| {
        let rows = listed(state);
        let mut selected = ui.data(|d| d.get_temp::<usize>(memory)).unwrap_or(0).min(rows.len() - 1);
        let mut removed = None;
        for (i, &body) in rows.iter().enumerate() {
            let hidden = body.key().is_some_and(|key| aerial(state).is_some_and(|a| a.is_hidden(key)));
            let hint = match body {
                Body::Sun(1) => t("stage.body_main"),
                Body::Planet(n) => state.params.iter().find(|p| p.id == format!("planet{}_kind", n + 1)).and_then(|p| p.options.get(p.current().round() as usize)).map(|o| decor(o)).unwrap_or_default(),
                _ => String::new(),
            };
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 24.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(key) = body.key() {
                    let tip = t(if hidden { "stage.show_tip" } else { "stage.hide_tip" });
                    if crate::widgets::icon_toggle(ui, 22.0, hidden, |p, c, color| crate::widgets::eye(p, c, !hidden, color)).on_hover_text(tip).clicked() {
                        state.add_bodies();
                        if let Some(a) = aerial_mut(state) {
                            a.set_hidden(key, !hidden);
                            changed = true;
                        }
                    }
                }
                ui.weak(hint);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let row = ui.add(egui::Button::selectable(i == selected, body.name()).min_size(egui::vec2(ui.available_width(), 22.0)));
                    if row.clicked() {
                        selected = i;
                    }
                    if body != Body::Sun(1) {
                        row.context_menu(|ui| {
                            if ui.button(t("stage.body_remove")).clicked() {
                                removed = Some(body);
                                ui.close();
                            }
                        });
                    }
                });
            });
        }
        let has = |body: Body| rows.contains(&body);
        let mut added = None;
        ui.menu_button(format!("+ {}", t("stage.body_add")), |ui| {
            let kinds = [
                (Body::Sun(2), "stage.body_add_sun", !has(Body::Sun(3))),
                (Body::Planet(0), "stage.body_add_planet", !has(Body::Planet(2))),
                (Body::Far(0), "stage.body_galaxy", !has(Body::Far(0))),
                (Body::Far(1), "stage.body_pulsar", !has(Body::Far(1))),
                (Body::Far(2), "stage.body_black_hole", !has(Body::Far(2))),
            ];
            for (kind, label, free) in kinds {
                if kind == Body::Far(0) {
                    ui.separator();
                }
                if ui.add_enabled(free, egui::Button::new(t(label))).clicked() {
                    added = Some(kind);
                    ui.close();
                }
            }
        });
        if let Some(body) = added.and_then(|kind| add(state, kind)) {
            selected = listed(state).iter().position(|&b| b == body).unwrap_or(selected);
            params = true;
        }
        if let Some(body) = removed {
            remove(state, body);
            params = true;
        }
        let rows = listed(state);
        selected = selected.min(rows.len() - 1);
        ui.data_mut(|d| d.insert_temp(memory, selected));
        ui.separator();
        let (c, p) = settings(ui, state, rows[selected], sun);
        changed |= c;
        params |= p;
    });
    (changed, params)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_draws_on_every_kind_of_sky() {
        let ctx = egui::Context::default();
        for name in ["jungle", "aerial", "parking"] {
            let mut s = tessera_stage::preset(name).unwrap();
            for kind in [Body::Planet(0), Body::Far(1)] {
                add(&mut s, kind);
            }
            if let Some(a) = aerial_mut(&mut s) {
                a.backdrop = 1.0;
            }
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                if s.takes_bodies() {
                    backdrop(ui, &mut s);
                    stars(ui, &mut s);
                    list(ui, &mut s, &mut |_, _| false);
                }
            });
            out.textures_delta.clear();
        }
    }

    #[test]
    fn bodies_are_added_listed_and_removed_on_a_setting_with_a_ground() {
        let mut s = tessera_stage::preset("jungle").unwrap();
        assert_eq!(listed(&s), [Body::Sun(1)]);
        for kind in [Body::Planet(0), Body::Planet(0), Body::Sun(2), Body::Far(2)] {
            assert!(add(&mut s, kind).is_some(), "{kind:?}");
        }
        assert_eq!(listed(&s), [Body::Sun(1), Body::Sun(2), Body::Planet(0), Body::Planet(1), Body::Far(2)]);
        for body in listed(&s).into_iter().skip(1) {
            assert!(s.params.iter().any(|p| body.owns(&p.id)), "{body:?} has settings");
        }
        for body in [Body::Far(2), Body::Planet(0), Body::Planet(0), Body::Sun(2)] {
            remove(&mut s, body);
        }
        assert_eq!(listed(&s), [Body::Sun(1)]);
    }
}
