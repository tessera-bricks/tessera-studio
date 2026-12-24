//! The Assembly panel: the parts of the model flying apart and together. The assembly is an attribute
//! of the model: sliders for its numbers (progress, spread, start distance, stagger, spin: animated by
//! the timeline as `model/assembly/*`), pills for its kinds (how parts are pushed apart, where they
//! start, in what order, and whether parts or whole blocks fly: choices, also animated as
//! `model/assembly/unit|mode|scatter|order`, held between keys). The assembling itself is keyed in the timeline.

use crate::i18n::t;
use crate::widgets::{caption, segmented};
use tessera_player::timeline::TimelineState;

/// The progress on a full row, the four other numbers two by two, as gauges (mockup « Assemblage »).
fn gauges(ui: &mut egui::Ui, a: &mut tessera_timeline::AssemblyState) {
    let range = |name: &str| tessera_timeline::PropKind::range(&format!("model/assembly/{name}")).unwrap_or((0.0, 1.0));
    let full = ui.available_width();
    crate::widgets::gauge(ui, full, &t("assembly.progress"), &mut a.progress, range("progress"), 2, "");
    let half = ((full - ui.spacing().item_spacing.x) / 2.0).floor();
    ui.horizontal(|ui| {
        crate::widgets::gauge(ui, half, &t("assembly.spread"), &mut a.spread, range("spread"), 2, "");
        crate::widgets::gauge(ui, half, &t("assembly.distance_short"), &mut a.distance, range("distance"), 0, "");
    });
    ui.horizontal(|ui| {
        crate::widgets::gauge(ui, half, &t("assembly.stagger"), &mut a.stagger, range("stagger"), 2, "");
        crate::widgets::gauge(ui, half, &t("assembly.spin_short"), &mut a.spin, range("spin"), 0, "\u{b0}");
    });
}

pub fn show(tl: &mut TimelineState, ui: &mut egui::Ui) {
    caption(ui, &t("assembly.settings"));
    gauges(ui, &mut tl.extras.model.assembly);

    // the kinds of assembly: choices, each also a track of the timeline (held between keys)
    for (name, caption_key) in [("unit", "assembly.unit"), ("mode", "assembly.mode"), ("scatter", "assembly.scatter"), ("order", "assembly.order")] {
        ui.add_space(4.0);
        caption(ui, &t(caption_key));
        let path = format!("model/assembly/{name}");
        let count = tessera_timeline::PropKind::options(&path).unwrap_or(0);
        let labels: Vec<String> = (0..count).filter_map(|i| choice_label(&path, i)).collect();
        let a = &mut tl.extras.model.assembly;
        let value = match name {
            "mode" => &mut a.mode,
            "scatter" => &mut a.scatter,
            "unit" => &mut a.unit,
            _ => &mut a.order,
        };
        let current = value.round().clamp(0.0, count.saturating_sub(1) as f64) as usize;
        let choices: Vec<(&str, bool)> = labels.iter().map(|l| (l.as_str(), true)).collect();
        if let Some(i) = segmented(ui, &choices, current) {
            *value = i as f64;
        }
    }

    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button(t("assembly.reset")).on_hover_text(t("assembly.reset_tip")).clicked() {
            for path in ["progress", "spread", "distance", "stagger", "spin", "mode", "scatter", "order"] {
                tl.tl.remove_track(&format!("model/assembly/{path}"));
            }
            tl.extras.model.assembly = Default::default();
        }
    });
    ui.weak(t("assembly.tip"));
}

/// The choice of how the surfaces are drawn (colour, clay, BFC, facets), as a drop-down for a top bar. `value` is the number of
/// the option (`model/look`); returns whether it changed.
pub fn look_combo(ui: &mut egui::Ui, value: &mut f64) -> bool {
    let count = tessera_timeline::PropKind::options("model/look").unwrap_or(0);
    let current = value.round().clamp(0.0, count.saturating_sub(1) as f64) as usize;
    let name = |i: usize| choice_label("model/look", i).unwrap_or_default();
    let mut picked = None;
    egui::ComboBox::from_id_salt("look").selected_text(format!("{}: {}", t("look.title"), name(current))).show_ui(ui, |ui| {
        for i in 0..count {
            if ui.selectable_label(i == current, name(i)).clicked() {
                picked = Some(i);
            }
        }
    });
    match picked {
        Some(i) if i != current => {
            *value = i as f64;
            true
        }
        _ => false,
    }
}

/// The name of option `index` of the choice at `path` (`model/assembly/scatter`...), in the user's language.
pub fn choice_label(path: &str, index: usize) -> Option<String> {
    let key = match (path.rsplit('/').next()?, index) {
        ("unit", 0) => "assembly.unit.parts",
        ("unit", 1) => "assembly.unit.parts_by_block",
        ("unit", 2) => "assembly.unit.blocks",
        ("mode", 0) => "assembly.mode.assemblies",
        ("mode", 1) => "assembly.mode.radial",
        ("scatter", 0) => "assembly.scatter.explode",
        ("scatter", 1) => "assembly.scatter.sky",
        ("scatter", 2) => "assembly.scatter.random",
        ("order", 0) => "assembly.order.steps",
        ("order", 1) => "assembly.order.height",
        ("order", 2) => "assembly.order.outside_in",
        ("look", 0) => "look.color",
        ("look", 1) => "look.clay",
        ("look", 2) => "look.bfc",
        ("look", 3) => "look.facets",
        _ => return None,
    };
    Some(t(key))
}
