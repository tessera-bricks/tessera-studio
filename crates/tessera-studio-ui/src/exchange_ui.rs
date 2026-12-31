//! The window of File > Import elements: what to take from a `.tsra`, a scene file or one part's JSON file, where each
//! camera, point of interest and light of it goes in the scene, and whether what is not taken stays. The rules are in
//! `tessera_player::exchange`; here they are only shown and chosen.

use crate::i18n::{t, ta, tn};
use crate::theme::ACCENT;
use egui::collapsing_header::CollapsingState;
use egui::{Color32, RichText};
use std::collections::BTreeMap;
use tessera_player::archive::Archive;
use tessera_player::exchange::{animated_objects, object_of, Element, How, Selection, Target};
use tessera_player::shots::ShotState;
use tessera_player::stage::Stage;
use tessera_player::timeline::TimelineState;

const NEW: Color32 = Color32::from_rgb(0x6B, 0xE3, 0x9A);
const WIDTH: f32 = 500.0;

/// What the window did when the user pressed Import.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    /// The setting was taken: the pictures it names are read from the folder of the source.
    pub stage: bool,
    pub dir: Option<std::path::PathBuf>,
    pub name: String,
}

#[derive(Debug, Clone)]
struct Session {
    source: Archive,
    /// The file's name, as shown.
    name: String,
    dir: Option<std::path::PathBuf>,
    sel: Selection,
}

#[derive(Debug, Clone, Default)]
pub struct ExchangeUi {
    session: Option<Session>,
}

/// The scene as the window reads it.
struct Scene<'a> {
    stage: &'a Stage,
    shots: &'a ShotState,
    timeline: &'a TimelineState,
}

impl Scene<'_> {
    /// What a camera, a point or a light of the scene is called.
    fn name_of(&self, object: &str) -> Option<String> {
        let (kind, id) = object.split_once('/')?;
        match kind {
            "cameras" => self.shots.cameras.iter().find(|c| c.id == id).map(|c| c.name.clone()),
            "pois" => self.stage.state.pois.iter().find(|p| p.id == id).map(|p| p.name.clone()),
            "lights" => self.stage.state.lighting.iter().find(|l| l.id == id).map(|l| l.id.clone()),
            _ => None,
        }
    }

    fn objects_of(&self, kind: &str) -> Vec<String> {
        match kind {
            "cameras" => self.shots.cameras.iter().map(|c| format!("cameras/{}", c.id)).collect(),
            "pois" => self.stage.state.pois.iter().map(|p| format!("pois/{}", p.id)).collect(),
            "lights" => self.stage.state.lighting.iter().map(|l| format!("lights/{}", l.id)).collect(),
            _ => Vec::new(),
        }
    }
}

fn kind_name(kind: &str) -> String {
    match kind {
        "cameras" => t("exchange.camera"),
        "pois" => t("exchange.poi"),
        "lights" => t("exchange.light"),
        "walls" => t("stage.wall"),
        "params" => t("exchange.param"),
        other => other.to_string(),
    }
}

/// An animated object of the source in words.
fn object_label(object: &str, names: &BTreeMap<String, String>) -> String {
    match object.split_once('/') {
        Some((kind, id)) => format!("{} · {}", kind_name(kind), names.get(object).map_or(id, String::as_str)),
        None => match object {
            "model" => t("timeline.l.model"),
            "view" => t("timeline.l.view"),
            "stage" => t("timeline.l.stage"),
            "sky" => t("timeline.l.sky"),
            "ground" => t("timeline.l.ground"),
            "platform" => t("timeline.l.platform"),
            other => other.to_string(),
        },
    }
}

/// A folding section: a tick (all, some or none of it), its title and what goes at the right end. Returns what the tick
/// was set to when clicked.
fn section(ui: &mut egui::Ui, id: &str, open: bool, ticked: usize, of: usize, title: String, right: impl FnOnce(&mut egui::Ui), body: impl FnOnce(&mut egui::Ui)) -> Option<bool> {
    let mut clicked = None;
    let state = CollapsingState::load_with_default_open(ui.ctx(), ui.make_persistent_id(("exchange", id)), open);
    state
        .show_header(ui, |ui| {
            let mut all = ticked == of && of > 0;
            if ui.add(egui::Checkbox::without_text(&mut all).indeterminate(ticked > 0 && ticked < of)).clicked() {
                clicked = Some(all);
            }
            ui.label(RichText::new(title).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
        })
        .body(body);
    clicked
}

/// Merge or replace, at the right end of a section's header.
fn how_choice(ui: &mut egui::Ui, how: &mut How) {
    // laid out from the right
    ui.selectable_value(how, How::Replace, t("exchange.replace")).on_hover_text(t("exchange.replace_hint"));
    ui.selectable_value(how, How::Merge, t("exchange.merge")).on_hover_text(t("exchange.merge_hint"));
}

fn note(ui: &mut egui::Ui, text: String) {
    ui.horizontal(|ui| {
        ui.add_space(20.0);
        ui.label(RichText::new(text).small().weak());
    });
}

impl Session {
    fn ticked(&self, e: &Element) -> bool {
        self.sel.map.get(&e.object) != Some(&Target::Ignore)
    }

    /// Takes an element or leaves it out; a camera or a point of the source's lists goes with it.
    fn set_ticked(&mut self, e: &Element, on: bool, defaults: &BTreeMap<String, Target>, listed: bool) {
        let target = match defaults.get(&e.object) {
            _ if !on => Target::Ignore,
            Some(Target::Ignore) | None => Target::Create,
            Some(other) => other.clone(),
        };
        self.sel.map.insert(e.object.clone(), target);
        if listed {
            let list = if e.kind() == "cameras" { &mut self.sel.cameras } else { &mut self.sel.pois };
            list.retain(|id| id != e.id());
            if on {
                list.push(e.id().to_string());
            }
        }
    }

    /// One element and where it goes.
    fn element_row(&mut self, ui: &mut egui::Ui, scene: &Scene, e: &Element, defaults: &BTreeMap<String, Target>, listed: bool) {
        let mut on = self.ticked(e) && (!listed || e.kind() != "cameras" || self.sel.cameras.iter().any(|id| id == e.id()));
        ui.push_id(&e.object, |ui| {
            ui.horizontal(|ui| {
                if ui.checkbox(&mut on, "").changed() {
                    self.set_ticked(e, on, defaults, listed);
                }
                let label = if listed { e.name.clone() } else { format!("{} · {}", kind_name(e.kind()), e.name) };
                ui.allocate_ui_with_layout(egui::vec2(184.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_width(184.0);
                    ui.add(egui::Label::new(label).truncate());
                });
                ui.weak("→");
                let current = if on { self.sel.map.get(&e.object).cloned().unwrap_or(Target::Create) } else { Target::Ignore };
                let shown = match &current {
                    Target::Create => RichText::new(t("exchange.new")).color(NEW),
                    Target::Onto(o) => RichText::new(scene.name_of(o).unwrap_or_else(|| o.clone())),
                    Target::Ignore => RichText::new(t("exchange.ignore")).weak(),
                };
                let mut chosen = current.clone();
                egui::ComboBox::from_id_salt("target").width(180.0).selected_text(shown).show_ui(ui, |ui| {
                    if e.can_create() {
                        ui.selectable_value(&mut chosen, Target::Create, RichText::new(t("exchange.new")).color(NEW));
                    }
                    for object in scene.objects_of(e.kind()) {
                        // one of the scene takes one of the file only
                        let taken = self.sel.map.iter().any(|(from, to)| *from != e.object && *to == Target::Onto(object.clone()));
                        let name = scene.name_of(&object).unwrap_or_else(|| object.clone());
                        ui.add_enabled_ui(!taken, |ui| {
                            ui.selectable_value(&mut chosen, Target::Onto(object), name);
                        });
                    }
                    ui.selectable_value(&mut chosen, Target::Ignore, t("exchange.ignore"));
                });
                if chosen != current {
                    let ignore = chosen == Target::Ignore;
                    self.set_ticked(e, !ignore, defaults, listed);
                    self.sel.map.insert(e.object.clone(), chosen);
                }
            });
        });
        if on {
            if e.world {
                note(ui, t("exchange.world"));
            } else if e.kind() == "cameras" {
                match self.sel.map.get(&e.object) {
                    Some(Target::Onto(_)) if !(listed && self.sel.take_settings) => note(ui, t("exchange.keeps_mine")),
                    Some(Target::Create) if !e.defined => note(ui, t("exchange.from_keys")),
                    _ => {}
                }
            }
        }
    }

    /// The window's content. Returns `Some(true)` for Import, `Some(false)` for Cancel.
    fn show(&mut self, ui: &mut egui::Ui, scene: &Scene) -> Option<bool> {
        use crate::window_frame as frame;
        frame::banner_text(ui, frame::Tone::Info, &self.name, Some(&t("exchange.only_ticked")));
        let elements = self.source.elements();
        let defaults = self.source.default_targets(scene.stage, scene.shots);
        let names: BTreeMap<String, String> = elements.iter().map(|e| (e.object.clone(), e.name.clone())).collect();
        let animated = self.source.animation.as_ref().map(|a| animated_objects(&a.timeline)).unwrap_or_default();
        let destinations = self.source.destinations(&self.sel, scene.stage, scene.shots);
        let missing = self.source.missing_targets(&self.sel, scene.stage, scene.shots, scene.timeline);
        let removed = self.source.removed_animation(&self.sel, scene.stage, scene.shots, scene.timeline);

        let listed_cameras: Vec<String> = self.source.cameras.iter().flat_map(|c| c.cameras.iter().map(|c| format!("cameras/{}", c.id))).collect();
        let listed_pois: Vec<String> = self.source.stage.iter().flat_map(|s| s.stage.pois.iter().map(|p| format!("pois/{}", p.id))).collect();

        let max_height = ui.ctx().content_rect().height() * 0.6;
        frame::body(ui, |ui| {
        egui::ScrollArea::vertical().max_height(max_height).show(ui, |ui| {
            if self.source.stage.as_ref().is_some_and(|s| s.scenery) {
                ui.horizontal(|ui| {
                    ui.add_space(ui.spacing().indent);
                    ui.checkbox(&mut self.sel.stage, RichText::new(t("exchange.stage")).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.weak(t("exchange.stage_hint")));
                });
            }
            if let Some(lights) = self.source.stage.as_ref().filter(|s| s.lights).map(|s| s.stage.lighting.len()) {
                ui.horizontal(|ui| {
                    ui.add_space(ui.spacing().indent);
                    ui.checkbox(&mut self.sel.lights, RichText::new(t("exporting.lights")).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.weak(tn("exporting.n_lights", lights, &[])));
                });
            }
            if !listed_pois.is_empty() {
                let points: Vec<&Element> = elements.iter().filter(|e| listed_pois.contains(&e.object)).collect();
                let ticked = self.sel.pois.len();
                let count = format!("{ticked} / {}", points.len());
                let click = section(ui, "pois", false, ticked, points.len(), t("exchange.pois"), |ui| drop(ui.weak(count)), |ui| {
                    for e in &points {
                        let mut on = self.sel.pois.iter().any(|id| id == e.id());
                        if ui.checkbox(&mut on, &e.name).changed() {
                            self.sel.pois.retain(|id| id != e.id());
                            if on {
                                self.sel.pois.push(e.id().to_string());
                                self.set_ticked(e, true, &defaults, true);
                            }
                        }
                    }
                });
                if let Some(on) = click {
                    self.sel.pois = if on { points.iter().map(|e| e.id().to_string()).collect() } else { Vec::new() };
                }
            }
            if !listed_cameras.is_empty() {
                let cameras: Vec<&Element> = elements.iter().filter(|e| listed_cameras.contains(&e.object)).collect();
                let ticked = self.sel.cameras.len();
                let mut how = self.sel.cameras_how;
                let click = section(ui, "cameras", true, ticked, cameras.len(), t("exchange.cameras"), |ui| how_choice(ui, &mut how), |ui| {
                    for e in &cameras {
                        self.element_row(ui, scene, e, &defaults, true);
                    }
                    ui.checkbox(&mut self.sel.take_settings, t("exchange.take_settings"));
                    if let Some(c) = &self.source.cameras {
                        ui.checkbox(&mut self.sel.output, ta("exchange.output", &[&c.output.0.to_string(), &c.output.1.to_string()]));
                    }
                });
                self.sel.cameras_how = how;
                if let Some(on) = click {
                    for e in &cameras {
                        self.set_ticked(e, on, &defaults, true);
                    }
                }
            }
            let comps: Vec<(String, String)> = self.source.stage.iter().flat_map(|s| s.stage.compositions.iter().map(|c| (c.id.clone(), c.name.clone()))).collect();
            if !comps.is_empty() {
                let ticked = self.sel.compositions.len();
                let count = format!("{ticked} / {}", comps.len());
                let click = section(ui, "compositions", true, ticked, comps.len(), t("exchange.compositions"), |ui| drop(ui.weak(count)), |ui| {
                    for (id, name) in &comps {
                        let mut on = self.sel.compositions.contains(id);
                        if ui.checkbox(&mut on, name).changed() {
                            self.sel.compositions.retain(|c| c != id);
                            if on {
                                self.sel.compositions.push(id.clone());
                            }
                        }
                    }
                    ui.add(egui::Label::new(RichText::new(t("exchange.compositions_hint")).small().weak()).wrap());
                });
                if let Some(on) = click {
                    self.sel.compositions = if on { comps.iter().map(|(id, _)| id.clone()).collect() } else { Vec::new() };
                }
            }
            // what the animation names that is in none of the lists above
            let linked: Vec<&Element> = elements
                .iter()
                .filter(|e| !listed_cameras.contains(&e.object) && !listed_pois.contains(&e.object))
                .filter(|e| !(e.kind() == "lights" && self.source.takes_lights(&self.sel)))
                .collect();
            if !linked.is_empty() {
                let ticked = linked.iter().filter(|e| self.ticked(e)).count();
                let count = linked.len().to_string();
                let click = section(ui, "linked", true, ticked, linked.len(), t("exchange.linked"), |ui| drop(ui.weak(count)), |ui| {
                    for e in &linked {
                        self.element_row(ui, scene, e, &defaults, false);
                    }
                });
                if let Some(on) = click {
                    for e in &linked {
                        self.set_ticked(e, on, &defaults, false);
                    }
                }
            }
            if let Some(a) = self.source.animation.clone() {
                let present = animated_objects(&scene.timeline.tl);
                let ticked = animated.iter().filter(|o| self.sel.animation.contains(o)).count();
                let mut how = self.sel.animation_how;
                let click = section(ui, "animation", true, ticked, animated.len(), t("exchange.animation"), |ui| how_choice(ui, &mut how), |ui| {
                    for object in &animated {
                        let destination = destinations.get(object).cloned();
                        let ignored = destination == Some(None);
                        let to = destination.flatten().unwrap_or_else(|| object.clone());
                        let mut label = object_label(object, &names);
                        if let Some(name) = scene.name_of(&to).filter(|n| names.get(object) != Some(n)) {
                            label = format!("{label} → {name}");
                        }
                        let keys: usize = a.timeline.tracks.iter().filter(|t| object_of(&t.path) == *object).map(|t| t.keys.len()).sum();
                        let count = tn("exchange.keys", keys, &[]);
                        let mut on = self.sel.animation.contains(object) && !ignored;
                        ui.horizontal(|ui| {
                            if ui.add_enabled(!ignored, egui::Checkbox::new(&mut on, label)).changed() {
                                self.sel.animation.retain(|o| o != object);
                                if on {
                                    self.sel.animation.push(object.clone());
                                }
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if on && present.contains(&to) {
                                    ui.label(RichText::new(ta("exchange.replaces", &[&count])).small().color(ACCENT));
                                } else {
                                    ui.label(RichText::new(count).small().weak());
                                }
                            });
                        });
                    }
                    if !a.timeline.cuts.is_empty() {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.sel.cuts, t("exchange.cuts"));
                            let mine = scene.timeline.tl.cuts.len();
                            if self.sel.cuts && mine > 0 {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(tn("exchange.cuts_replace", mine, &[])).small().color(ACCENT));
                                });
                            }
                        });
                    }
                    ui.checkbox(&mut self.sel.assembly, t("exchange.assembly"));
                    if !removed.is_empty() {
                        let list: Vec<String> = removed.iter().map(|o| object_label(o, &scene.name_of(o).map(|n| (o.clone(), n)).into_iter().collect())).collect();
                        ui.add(egui::Label::new(RichText::new(ta("exchange.removed", &[&list.join(", ")])).small().weak()).wrap());
                    }
                });
                self.sel.animation_how = how;
                if let Some(on) = click {
                    self.sel.animation = if on { animated.clone() } else { Vec::new() };
                }
            }
        });

        let left_out: Vec<String> = destinations.iter().filter(|(_, to)| to.is_none()).map(|(o, _)| object_label(o, &names)).collect();
        if !missing.is_empty() || !left_out.is_empty() {
            let count = missing.len() + left_out.len();
            egui::CollapsingHeader::new(RichText::new(tn("exchange.warning", count, &[])).color(ACCENT)).id_salt("exchange_warning").show(ui, |ui| {
                for name in &left_out {
                    ui.small(ta("exchange.left_out", &[name]));
                }
                for path in &missing {
                    ui.small(ta("exchange.missing", &[path]));
                }
            });
        }
        });
        let something = self.sel.stage || self.sel.lights || !self.sel.pois.is_empty() || !self.sel.cameras.is_empty() || !self.sel.compositions.is_empty() || self.sel.output || !self.sel.animation.is_empty() || self.sel.cuts || self.sel.assembly;
        let mut out = None;
        match frame::actions_plain(ui, &[&t("exchange.cancel")], &t("exchange.import"), something) {
            crate::widgets::Footer::Main => out = Some(true),
            crate::widgets::Footer::Cancel => out = Some(false),
            _ => {}
        }
        out
    }
}

impl ExchangeUi {
    pub fn is_open(&self) -> bool {
        self.session.is_some()
    }

    /// Opens the window on `source`, read from the file `name` in `dir`, with the proposed choices.
    pub fn open(&mut self, source: Archive, name: &str, dir: Option<std::path::PathBuf>, stage: &Stage, shots: &ShotState, timeline: &TimelineState) {
        let sel = Selection::defaults(&source, stage, shots, timeline);
        self.session = Some(Session { source, name: name.to_string(), dir, sel });
    }

    /// Draws the window and imports when asked to. Call every frame.
    pub fn window(&mut self, ctx: &egui::Context, stage: &mut Stage, shots: &mut ShotState, timeline: &mut TimelineState) -> Option<Imported> {
        let session = self.session.as_mut()?;
        let mut open = true;
        let mut answer = None;
        let title = t("exchange.title");
        crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "exchange", title: &title, width: WIDTH }, &mut open, |ui| {
            answer = session.show(ui, &Scene { stage, shots, timeline });
        });
        match answer {
            Some(true) => {
                let session = self.session.take()?;
                session.source.import(&session.sel, stage, shots, timeline);
                Some(Imported { stage: session.sel.stage, dir: session.dir, name: session.name })
            }
            Some(false) => {
                self.session = None;
                None
            }
            None => {
                if !open {
                    self.session = None;
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_player::archive::Include;
    use tessera_stage::ShotCamera;
    use tessera_timeline::Easing;

    #[test]
    fn the_window_draws_every_section_without_changing_the_scene() {
        let mut stage = Stage::with_preset("showroom").unwrap();
        stage.state.pois.push(tessera_stage::PoiSpec::new("poi1", "Door", [0.0; 3]));
        let mut shots = ShotState::default();
        shots.cameras.push(ShotCamera::new("cam1", "Wide"));
        let mut timeline = TimelineState::default();
        timeline.tl.set_key("cameras/cam1/fov", 0.0, 30.0, Easing::Smooth);
        timeline.tl.set_key("lights/gone/intensity", 0.0, 1.0, Easing::Smooth);
        timeline.tl.set_cut(0.0, "cam1");
        let source = Archive::capture("x", None, None, None, &stage, &shots, &timeline, Include::ALL);
        let before = (stage.state.clone(), shots.cameras.clone(), timeline.tl.clone());
        let mut ui = ExchangeUi::default();
        ui.open(source, "x.tsra", None, &stage, &shots, &timeline);
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |u| {
                assert!(ui.window(u.ctx(), &mut stage, &mut shots, &mut timeline).is_none());
            });
            out.textures_delta.clear();
        }
        assert!(ui.is_open());
        assert_eq!((stage.state, shots.cameras, timeline.tl), before);
    }
}
