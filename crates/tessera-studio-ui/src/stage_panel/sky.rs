//! The sky of a painted setting (mockup « Ciel V2 — un seul ciel »): presets that jump to an hour or a weather, the sliders
//! they move (air, sun, clouds, haze) and whether the light follows them. Every number stays free to change and to animate.

use super::{color_row, group, param_slider};
use crate::i18n::t;
use tessera_stage::{LightKind, Moment, SkyMood, SkySpec, StageState};

fn title(key: &str) -> String {
    crate::widgets::sentence(&t(key))
}

/// A row of preset buttons under a caption; returns the one clicked (none stays selected: a preset is an action).
fn presets(ui: &mut egui::Ui, caption: &str, names: &[String]) -> Option<usize> {
    crate::widgets::caption(ui, &t(caption));
    let choices: Vec<(&str, bool)> = names.iter().map(|n| (n.as_str(), true)).collect();
    crate::widgets::segmented(ui, &choices, usize::MAX)
}

fn slider(ui: &mut egui::Ui, label: &str, value: &mut f64, range: std::ops::RangeInclusive<f64>, suffix: &str) -> bool {
    crate::widgets::labeled_slider(ui, &t(label), egui::Slider::new(value, range).suffix(suffix).max_decimals(0)).changed()
}

/// A share shown in percent.
fn percent(ui: &mut egui::Ui, label: &str, value: &mut f64) -> bool {
    let mut shown = (*value * 100.0).round();
    let changed = slider(ui, label, &mut shown, 0.0..=100.0, " %");
    if changed {
        *value = shown / 100.0;
    }
    changed
}

/// The presets, the atmosphere and the sun, and who lights the scene. Returns whether the sky changed.
pub(super) fn show(ui: &mut egui::Ui, state: &mut StageState, mine: &dyn Fn(&str) -> bool) -> bool {
    let mut changed = false;
    group(ui, "sky_presets", &title("stage.sky_presets"), true, None, |ui| {
        let names: Vec<String> = Moment::ALL.iter().map(|m| crate::widgets::sentence(&t(&format!("stage.moment.{}", m.key())))).collect();
        if let Some(i) = presets(ui, "stage.sky_moment", &names) {
            state.set_moment(Moment::ALL[i]);
            changed = true;
        }
        let names: Vec<String> = SkyMood::ALL.iter().map(|m| crate::widgets::sentence(&t(&format!("stage.mood.{}", m.key())))).collect();
        if let Some(i) = presets(ui, "stage.sky_weather", &names) {
            if let SkySpec::Clouds(c) = &mut state.sky {
                SkyMood::ALL[i].apply_weather(c);
                changed = true;
            }
        }
    });
    let SkySpec::Clouds(now) = state.sky else { return changed };
    let mut air = now.aerial.map_or(1.0, |a| if a.backdrop > 0.5 { 0.0 } else if a.follow > 0.5 { a.atmosphere } else { 1.0 });
    let (mut azimuth, mut elevation) = (now.sun_azimuth, now.sun_elevation);
    let (mut coverage, mut haze) = (now.coverage, now.haze);
    let mut scale = now.cloud_scale;
    let (mut zenith, mut horizon, mut below) = (now.zenith, now.horizon, now.ground);
    group(ui, "sky_atmosphere", &title("stage.group_atmosphere"), true, None, |ui| {
        if percent(ui, "stage.atmosphere", &mut air) && state.follow_sky() {
            if let SkySpec::Clouds(c) = &mut state.sky {
                if let Some(a) = c.aerial.as_mut() {
                    a.atmosphere = air;
                }
            }
            changed = true;
        }
        let up = slider(ui, "stage.sun_height", &mut elevation, -90.0..=90.0, "°");
        let turned = slider(ui, "stage.sun_direction", &mut azimuth, -180.0..=180.0, "°");
        if up || turned {
            // the hour only shows on a sky that follows its sun
            if up {
                state.follow_sky();
            }
            state.aim_sun(azimuth, elevation);
            changed = true;
        }
        let mut weather = mine("sky/coverage") && percent(ui, "stage.clouds", &mut coverage);
        weather |= mine("sky/haze") && percent(ui, "stage.haze", &mut haze);
        egui::CollapsingHeader::new(title("stage.group_colors")).id_salt("sky_colors").show(ui, |ui| {
            weather |= color_row(ui, "stage.zenith", &mut zenith);
            weather |= color_row(ui, "stage.horizon", &mut horizon);
            weather |= color_row(ui, "stage.below", &mut below);
        });
        egui::CollapsingHeader::new(title("stage.group_clouds")).id_salt("sky_clouds").show(ui, |ui| {
            weather |= param_slider(ui, mine("sky/cloud_scale"), "stage.cloud_scale", egui::Slider::new(&mut scale, 0.2..=5.0).logarithmic(true));
        });
        if weather {
            if let SkySpec::Clouds(c) = &mut state.sky {
                (c.coverage, c.haze, c.cloud_scale, c.zenith, c.horizon, c.ground) = (coverage, haze, scale, zenith, horizon, below);
                changed = true;
            }
        }
    });
    group(ui, "sky_lighting", &title("stage.group_lighting"), true, None, |ui| {
        let now = usize::from(state.daylight().is_none());
        let labels = [t("stage.light_sky"), t("stage.light_scene")];
        if let Some(i) = crate::widgets::segmented(ui, &[(&labels[0], true), (&labels[1], true)], now).filter(|&i| i != now) {
            if i == 0 {
                changed |= state.follow_sky();
            } else if let SkySpec::Clouds(c) = &mut state.sky {
                if let Some(a) = c.aerial.as_mut() {
                    a.follow = 0.0;
                    changed = true;
                }
            }
        }
    });
    changed
}

/// The night lamps of the setting, when it has some: switched by the sky, or by hand.
pub(super) fn lamps(ui: &mut egui::Ui, state: &mut StageState) -> bool {
    if !state.lighting.iter().any(|l| l.night) {
        return false;
    }
    let mut changed = false;
    group(ui, "sky_lamps", &title("stage.lamps"), true, None, |ui| {
        let now = match state.sky {
            SkySpec::Clouds(c) => c.aerial.map_or(0, |a| a.lamps.round() as usize),
            _ => 0,
        };
        let labels = [t("stage.lamps_auto"), t("stage.lamps_off"), t("stage.lamps_on")];
        let choices: Vec<(&str, bool)> = labels.iter().map(|l| (l.as_str(), true)).collect();
        if let Some(i) = crate::widgets::segmented(ui, &choices, now).filter(|&i| i != now) {
            if state.follow_sky() {
                if let SkySpec::Clouds(c) = &mut state.sky {
                    if let Some(a) = c.aerial.as_mut() {
                        a.lamps = i as f64;
                        changed = true;
                    }
                }
            }
        }
    });
    changed
}

/// The settings of the setting's own sun: its disc and glow, the strength of its light, its colour.
pub(super) fn sun(ui: &mut egui::Ui, state: &mut StageState, mine: &dyn Fn(&str) -> bool) -> bool {
    let main = state.main_sun();
    let mut changed = false;
    let SkySpec::Clouds(c) = &mut state.sky else { return false };
    changed |= param_slider(ui, mine("sky/sun_size"), "stage.sun_size", egui::Slider::new(&mut c.sun_size, 0.2..=5.0).logarithmic(true));
    changed |= param_slider(ui, mine("sky/sun_glow"), "stage.sun_glow", egui::Slider::new(&mut c.sun_glow, 0.0..=3.0));
    changed |= color_row(ui, "stage.sun_color", &mut c.sun_color);
    if let Some(l) = main.and_then(|i| state.lighting.get_mut(i)) {
        if matches!(l.kind, LightKind::Directional { .. }) {
            changed |= crate::widgets::labeled_slider(ui, &t("stage.sun_intensity"), egui::Slider::new(&mut l.intensity, 0.0..=6.0)).changed();
        }
    }
    changed
}
