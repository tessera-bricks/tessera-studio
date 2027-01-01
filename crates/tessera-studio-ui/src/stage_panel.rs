//! The "Setting and lighting" panels: a [`StageUi`] (the player's staging) edited with egui. The
//! panels only edit data; the window hands it to `Renderer::set_stage` when [`StageUi::take_changed`]
//! says something changed. The staging itself is `tessera_player::stage`, shared with every viewer.

use crate::i18n::{decor, t, ta};
use tessera_stage::{lighting_preset, preset, Follow, GroundShape, LightKind, LightSpec, PlatformSpec, SkyMood, SkySpec, SolidShape, SolidSpec, StageState, WallShape, WallSpec, LIGHTING_PRESETS, PRESET_NAMES};

mod bodies;

pub use tessera_player::stage::{floor_y, stage_context, Stage as StageUi};

fn to_rgb(hex: u32) -> [u8; 3] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8]
}

fn from_rgb(c: [u8; 3]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32
}

/// The "Lights" tab: the list of lights (the setting must be on for them to show).
/// `picked`: the light whose marker is selected in the 3D view.
pub fn show_lights(s: &mut StageUi, ui: &mut egui::Ui, picked: Option<usize>) {
    if !s.enabled {
        ui.weak(t("stage.lights_need_setting"));
        return;
    }
    if light_editor(ui, &mut s.state.lighting, picked) {
        s.lights_edited();
    }
}

/// The tabs of the "Setting" panel.
const TABS: [&str; 4] = ["stage.tab_sky", "stage.tab_ground", "stage.tab_structure", "stage.tab_render"];

/// A slider that the scene may drive: when it does, the row is left out (one control per property, see [`driven_paths`]; the scene's own
/// setting, in the same panel, replaces it).
fn param_slider(ui: &mut egui::Ui, mine: bool, label: &str, slider: egui::Slider<'_>) -> bool {
    mine && crate::widgets::labeled_slider(ui, &t(label), slider).changed()
}

/// A label with a colour button on the right.
fn color_row(ui: &mut egui::Ui, label: &str, color: &mut u32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(crate::widgets::sentence(&t(label)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| changed = rgb_button(ui, color));
    });
    changed
}

/// A label and the two ground shapes as one pill.
fn shape_row(ui: &mut egui::Ui, shape: &mut GroundShape) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(crate::widgets::sentence(&t("stage.shape")));
        let current = usize::from(*shape == GroundShape::Square);
        if let Some(i) = crate::widgets::segmented(ui, &[(&crate::widgets::sentence(&t("stage.disc")), true), (&crate::widgets::sentence(&t("stage.square")), true)], current) {
            *shape = if i == 0 { GroundShape::Disc } else { GroundShape::Square };
            changed = true;
        }
    });
    changed
}

/// A group of settings: a framed block whose title folds it, with a switch of its own when the group can be turned off.
/// True when the switch was clicked.
pub fn group(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, title: &str, open: bool, switch: Option<&mut bool>, body: impl FnOnce(&mut egui::Ui)) -> bool {
    let st = crate::dock::CardStyle::of(ui.visuals());
    let mut switched = false;
    egui::Frame::new().fill(st.header).corner_radius(8).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let id = ui.make_persistent_id(id);
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open);
        ui.horizontal(|ui| {
            let (arrow, a) = ui.allocate_exact_size(egui::vec2(10.0, 16.0), egui::Sense::click());
            crate::widgets::chevron(ui.painter(), arrow.center(), state.is_open(), st.icon);
            let name = ui.add(egui::Label::new(egui::RichText::new(title).size(12.0).strong()).sense(egui::Sense::click()));
            if a.clicked() || name.clicked() {
                state.toggle(ui);
            }
            if let Some(on) = switch {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| switched = crate::widgets::switch(ui, on));
            }
        });
        state.show_body_unindented(ui, body);
    });
    switched
}

/// The small pictures of the stagings in the gallery, drawn by the mode that has the renderer (the panel only asks).
#[derive(Default)]
pub struct StagePreviews {
    /// By key: a provided staging's name, or `mine/<name>`.
    pub pictures: std::collections::HashMap<String, egui::TextureId>,
    pub wanted: Vec<String>,
}

impl StagePreviews {
    /// A picture is out of date (the staging was saved over, renamed or deleted).
    pub fn forget(&mut self, key: &str) {
        self.pictures.remove(key);
    }
}

/// The previews shared by the panel and the mode, kept in the egui context.
pub fn previews(ctx: &egui::Context) -> std::sync::Arc<std::sync::Mutex<StagePreviews>> {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<std::sync::Arc<std::sync::Mutex<StagePreviews>>>(egui::Id::NULL.with("stage_previews")).clone())
}

/// What the gallery shows, kept between frames: the provided stagings with the colour of their tile, then the user's.
struct Gallery {
    builtin: Vec<(&'static str, u32)>,
    mine: Vec<crate::my_stages::Mine>,
}

fn gallery(ctx: &egui::Context, refresh: bool) -> std::sync::Arc<Gallery> {
    let id = egui::Id::NULL.with("stage_gallery");
    let kept = ctx.data(|d| d.get_temp::<std::sync::Arc<Gallery>>(id));
    if let (Some(g), false) = (&kept, refresh) {
        return g.clone();
    }
    let builtin = kept.map(|g| g.builtin.clone()).unwrap_or_else(|| PRESET_NAMES.iter().map(|n| (*n, preset(n).map_or(0x808890, |p| crate::my_stages::swatch(&p)))).collect());
    let g = std::sync::Arc::new(Gallery { builtin, mine: crate::my_stages::list() });
    ctx.data_mut(|d| d.insert_temp(id, g.clone()));
    g
}

/// A question of the gallery, answered in a small window.
#[derive(Clone, PartialEq)]
enum Ask {
    /// "New staging": from what (0 the current one, 1 nothing), and its name.
    New(u8, String),
    SaveAs(String),
    Rename(String, String),
    Delete(String),
}

/// What the gallery asks the panel to do, once drawn.
enum Do {
    UseBuiltin(&'static str),
    UseMine(String),
    Duplicate(String),
    Export(String),
    Import,
    Revert,
}

/// A preview over `rect`, cropped to its shape.
fn cover(p: &egui::Painter, id: egui::TextureId, rect: egui::Rect) {
    let aspect = rect.width() / rect.height();
    let have = 192.0 / 64.0;
    let uv = if aspect > have {
        let h = have / aspect;
        egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - h) / 2.0), egui::pos2(1.0, (1.0 + h) / 2.0))
    } else {
        let w = aspect / have;
        egui::Rect::from_min_max(egui::pos2((1.0 - w) / 2.0, 0.0), egui::pos2((1.0 + w) / 2.0, 1.0))
    };
    p.image(id, rect, uv, egui::Color32::WHITE);
}

fn tile(ui: &mut egui::Ui, width: f32, color: u32, picture: Option<egui::TextureId>, label: &str, on: bool) -> egui::Response {
    let st = crate::dock::CardStyle::of(ui.visuals());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 72.0), egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 8.0, st.header);
    let c = to_rgb(color);
    let swatch = egui::Rect::from_min_size(rect.min + egui::vec2(4.0, 4.0), egui::vec2(width - 8.0, 46.0));
    p.rect_filled(swatch, 5.0, egui::Color32::from_rgb(c[0], c[1], c[2]));
    if let Some(id) = picture {
        cover(p, id, swatch);
    }
    p.text(egui::pos2(rect.center().x, rect.bottom() - 11.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.0), st.title);
    if on || resp.hovered() {
        p.rect_stroke(rect, 8.0, egui::Stroke::new(1.0, if on { st.active } else { st.grip }), egui::StrokeKind::Inside);
    }
    resp
}

/// The staging in use, its state, the gallery of the provided ones and of "My settings".
fn preset_head(ui: &mut egui::Ui, s: &mut StageUi) -> bool {
    use crate::my_stages as mine;
    let ctx = ui.ctx().clone();
    let st = crate::dock::CardStyle::of(ui.visuals());
    let own = s.preset.strip_prefix(mine::PREFIX).map(String::from);
    // the staging as it comes (provided, or as the user saved it): what tells whether the scene was modified
    let strip = |mut state: StageState| {
        state.pois.clear();
        state.compositions.clear();
        state
    };
    let key = egui::Id::NULL.with(("stage_pristine", &s.preset));
    let pristine = ctx.data(|d| d.get_temp::<std::sync::Arc<StageState>>(key)).or_else(|| {
        let state = match &own {
            Some(n) => mine::load_json(n).and_then(|j| StageState::from_json(&j).ok()),
            None => preset(&s.preset),
        }?;
        let a = std::sync::Arc::new(strip(state));
        ctx.data_mut(|d| d.insert_temp(key, a.clone()));
        Some(a)
    });
    let modified = pristine.as_ref().is_some_and(|p| **p != strip(s.state.clone()));
    let mut changed = false;
    let mut act: Option<Do> = None;
    let ask_id = egui::Id::NULL.with("stage_ask");
    let mut ask: Option<Ask> = ctx.data(|d| d.get_temp(ask_id)).flatten();
    let mut refresh = false;
    let color = mine::swatch(&s.state);
    let c = to_rgb(color);
    let title = own.clone().unwrap_or_else(|| t(&format!("stage.preset.{}", s.preset)));
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(64.0, 32.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 4.0, egui::Color32::from_rgb(c[0], c[1], c[2]));
        // its preview, drawn on demand like the gallery's
        let current = own.as_ref().map_or(s.preset.clone(), |n| format!("{}{n}", mine::PREFIX));
        let shared = previews(&ctx);
        let found = {
            let mut shared = shared.lock().unwrap_or_else(|e| e.into_inner());
            let found = shared.pictures.get(&current).copied();
            if found.is_none() && !shared.wanted.contains(&current) {
                shared.wanted.push(current.clone());
            }
            found
        };
        if let Some(id) = found {
            cover(ui.painter(), id, rect);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(egui::RichText::new(title.clone()).strong());
            let key = match (own.is_some(), modified) {
                (false, false) => "stage.builtin",
                (false, true) => "stage.modified",
                (true, false) => "stage.mine_state",
                (true, true) => "stage.mine_modified",
            };
            ui.label(egui::RichText::new(t(key)).size(10.0).color(if modified { st.active } else { st.grip }));
        });
    });
    if modified {
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 6.0) / 2.0;
            if mine::available() && crate::widgets::secondary_button(ui, &t("stage.save_as"), w) {
                ask = Some(Ask::SaveAs(mine::unique(&format!("{title} 2"))));
            }
            if crate::widgets::secondary_button(ui, &t("stage.revert"), w) {
                act = Some(Do::Revert);
            }
        });
    }
    group(ui, "stage_gallery", &crate::widgets::sentence(&t("stage.gallery")), false, None, |ui| {
        let g = gallery(&ctx, false);
        let shared = previews(&ctx);
        let mut shared = shared.lock().unwrap_or_else(|e| e.into_inner());
        let mut picture = |key: &str| -> Option<egui::TextureId> {
            let found = shared.pictures.get(key).copied();
            if found.is_none() && !shared.wanted.iter().any(|w| w == key) {
                shared.wanted.push(key.to_string());
            }
            found
        };
        let width = (ui.available_width() - 6.0) / 2.0;
        ui.label(egui::RichText::new(t("stage.gallery_builtin").to_uppercase()).size(10.0).color(st.grip));
        for row in g.builtin.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (name, color) in row {
                    if tile(ui, width, *color, picture(name), &t(&format!("stage.preset.{name}")), own.is_none() && s.preset == *name).clicked() {
                        act = Some(Do::UseBuiltin(name));
                    }
                }
            });
        }
        if mine::available() {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(t("stage.gallery_mine").to_uppercase()).size(10.0).color(st.grip));
            let n = g.mine.len();
            for k in (0..n + 1).step_by(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for i in k..(k + 2).min(n + 1) {
                        if i == n {
                            // the tile that makes a new one
                            let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 72.0), egui::Sense::click());
                            let p = ui.painter();
                            p.rect_filled(rect, 8.0, st.header);
                            p.rect_stroke(rect, 8.0, egui::Stroke::new(1.0, if resp.hovered() { st.active } else { st.grip }), egui::StrokeKind::Inside);
                            let ink = st.active;
                            let plus = egui::pos2(rect.center().x, rect.center().y - 9.0);
                            p.line_segment([plus - egui::vec2(8.0, 0.0), plus + egui::vec2(8.0, 0.0)], egui::Stroke::new(1.8, ink));
                            p.line_segment([plus - egui::vec2(0.0, 8.0), plus + egui::vec2(0.0, 8.0)], egui::Stroke::new(1.8, ink));
                            p.text(egui::pos2(rect.center().x, rect.bottom() - 11.0), egui::Align2::CENTER_CENTER, t("stage.new"), egui::FontId::proportional(11.0), ink);
                            if resp.clicked() {
                                ask = Some(Ask::New(0, mine::unique(&t("stage.new_default_name"))));
                            }
                        } else {
                            let m = &g.mine[i];
                            let resp = tile(ui, width, m.color, picture(&format!("{}{}", mine::PREFIX, m.name)), &m.name, own.as_deref() == Some(m.name.as_str()));
                            if resp.clicked() {
                                act = Some(Do::UseMine(m.name.clone()));
                            }
                            resp.context_menu(|ui| {
                                if ui.button(t("stage.rename")).clicked() {
                                    ask = Some(Ask::Rename(m.name.clone(), m.name.clone()));
                                    ui.close();
                                }
                                if ui.button(t("stage.duplicate")).clicked() {
                                    act = Some(Do::Duplicate(m.name.clone()));
                                    ui.close();
                                }
                                if ui.button(t("stage.export")).clicked() {
                                    act = Some(Do::Export(m.name.clone()));
                                    ui.close();
                                }
                                if ui.button(t("stage.delete")).clicked() {
                                    ask = Some(Ask::Delete(m.name.clone()));
                                    ui.close();
                                }
                            });
                        }
                    }
                });
            }
            ui.add_space(2.0);
            if crate::widgets::secondary_button(ui, &t("stage.import"), ui.available_width()) {
                act = Some(Do::Import);
            }
        }
    });
    // the file panels (export, import): the answer comes a few frames after the click
    let export_id = egui::Id::NULL.with("stage_export");
    #[cfg(not(target_arch = "wasm32"))]
    let import_id = egui::Id::NULL.with("stage_import");
    let export_target: Option<String> = ctx.data(|d| d.get_temp(export_id));
    #[cfg(not(target_arch = "wasm32"))]
    let start_export = matches!(act, Some(Do::Export(_)));
    let export_name = match &act {
        Some(Do::Export(n)) => Some(n.clone()),
        _ => export_target.clone(),
    };
    if let Some(n) = &export_name {
        ctx.data_mut(|d| d.insert_temp(export_id, n.clone()));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let file_name = format!("{}.json", export_name.clone().unwrap_or_default());
        if let Some(Some(path)) = crate::sysdialog::picked(&ctx, export_id.with("dlg"), start_export, move || rfd::FileDialog::new().add_filter("Tessera setting", &["json"]).set_file_name(file_name).save_file()) {
            if let Some(json) = export_target.as_deref().and_then(mine::load_json) {
                if let Err(e) = std::fs::write(&path, json) {
                    crate::applog::error(&format!("{}: {e}", path.display()));
                }
            }
        }
        if let Some(Some(path)) = crate::sysdialog::picked(&ctx, import_id, matches!(act, Some(Do::Import)), || rfd::FileDialog::new().add_filter("Tessera setting", &["json"]).pick_file()) {
            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|j| StageState::from_json(&j).map(|_| j)) {
                Ok(json) => {
                    let name = mine::unique(&path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                    if mine::save_json(&name, &json).is_ok() {
                        refresh = true;
                        act = Some(Do::UseMine(name));
                    }
                }
                Err(e) => crate::applog::error(&format!("{}: {e}", path.display())),
            }
        }
    }
    // the questions
    if let Some(q) = ask.clone() {
        let (title, mut keep) = (
            t(match &q {
                Ask::New(..) => "stage.new_title",
                Ask::SaveAs(_) => "stage.save_as_title",
                Ask::Rename(..) => "stage.rename_title",
                Ask::Delete(_) => "stage.delete_title",
            }),
            true,
        );
        let mut q = q;
        let mut open = true;
        crate::window_frame::show(&ctx, &crate::window_frame::Spec { id: "stage_ask", title: &title, width: 380.0 }, &mut open, |ui| {
            let mut ok = false;
            crate::window_frame::body(ui, |ui| {
                let name_field = |ui: &mut egui::Ui, name: &mut String| {
                    ui.label(egui::RichText::new(t("stage.name")).size(12.0).color(st.grip));
                    let r = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                    r.request_focus();
                    r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                };
                match &mut q {
                    Ask::New(from, name) => {
                        ui.label(egui::RichText::new(t("stage.from")).size(12.0).color(st.grip));
                        for (i, (key, sub)) in [("stage.from_current", "stage.from_current_sub"), ("stage.from_empty", "stage.from_empty_sub")].into_iter().enumerate() {
                            if ui.radio(*from == i as u8, egui::RichText::new(t(key)).strong()).clicked() {
                                *from = i as u8;
                            }
                            ui.label(egui::RichText::new(t(sub)).size(10.5).color(st.grip));
                        }
                        ui.add_enabled(false, egui::Label::new(egui::RichText::new(t("stage.from_hdr_soon")).size(10.5)));
                        ok |= name_field(ui, name);
                    }
                    Ask::SaveAs(name) | Ask::Rename(_, name) => ok |= name_field(ui, name),
                    Ask::Delete(name) => {
                        ui.label(ta("stage.delete_ask", &[name]));
                    }
                }
            });
            let label = match &q {
                Ask::New(..) | Ask::SaveAs(_) => "stage.create",
                Ask::Rename(..) => "stage.rename",
                Ask::Delete(_) => "stage.delete",
            };
            match crate::window_frame::actions_plain(ui, &[&t("stage.cancel")], &t(label), true) {
                crate::widgets::Footer::Cancel => keep = false,
                crate::widgets::Footer::Main => ok = true,
                _ => {}
            }
            if ok {
                keep = false;
                match &q {
                    Ask::New(from, name) => {
                        let name = mine::unique(name);
                        let state = if *from == 0 { s.state.clone() } else { StageState { pois: s.state.pois.clone(), compositions: s.state.compositions.clone(), ..empty_stage() } };
                        if mine::save_json(&name, &state.to_json()).is_ok() {
                            refresh = true;
                            act = Some(Do::UseMine(name));
                        }
                    }
                    Ask::SaveAs(name) => {
                        let name = mine::unique(name);
                        if mine::save_json(&name, &s.state.to_json()).is_ok() {
                            refresh = true;
                            // the scene stays as it is: it now is that staging
                            s.preset = format!("{}{name}", mine::PREFIX);
                            ctx.data_mut(|d| d.remove::<std::sync::Arc<StageState>>(egui::Id::NULL.with(("stage_pristine", &s.preset))));
                        }
                    }
                    Ask::Rename(old, name) => {
                        let new = mine::clean(name);
                        if !new.is_empty() && new != *old && mine::rename(old, &mine::unique(&new)).is_ok() {
                            refresh = true;
                            if own.as_deref() == Some(old.as_str()) {
                                s.preset = format!("{}{}", mine::PREFIX, mine::clean(name));
                            }
                        }
                    }
                    Ask::Delete(name) => {
                        mine::delete(name);
                        refresh = true;
                        if own.as_deref() == Some(name.as_str()) {
                            s.preset = "desert".into();
                        }
                    }
                }
            }
        });
        keep &= open;
        ask = keep.then_some(q);
    }
    ctx.data_mut(|d| d.insert_temp(ask_id, ask));
    // what was asked
    match act {
        Some(Do::UseBuiltin(name)) => changed |= s.use_preset(name),
        Some(Do::UseMine(name)) => {
            if let Some(json) = mine::load_json(&name) {
                changed |= s.use_json(&format!("{}{name}", mine::PREFIX), &json).is_ok();
            }
        }
        Some(Do::Duplicate(name)) => {
            if let Some(json) = mine::load_json(&name) {
                refresh |= mine::save_json(&mine::unique(&name), &json).is_ok();
            }
        }
        Some(Do::Revert) => {
            match &own {
                Some(n) => {
                    if let Some(json) = mine::load_json(n) {
                        changed |= s.use_json(&s.preset.clone(), &json).is_ok();
                    }
                }
                None => changed |= s.use_preset(&s.preset.clone()),
            };
        }
        _ => {}
    }
    if refresh {
        gallery(&ctx, true);
        // a staging may have been saved over, renamed or deleted: its picture is drawn again when asked
        let shared = previews(&ctx);
        let mut shared = shared.lock().unwrap_or_else(|e| e.into_inner());
        let names: Vec<String> = gallery(&ctx, false).mine.iter().map(|m| format!("{}{}", mine::PREFIX, m.name)).collect();
        shared.pictures.retain(|k, _| !k.starts_with(mine::PREFIX) || names.contains(k));
    }
    changed
}

/// A staging with nothing in it: a plain sky, no ground, one soft light.
fn empty_stage() -> StageState {
    let mut state = preset("studio").expect("the studio preset exists");
    state.ground = None;
    state.platform = None;
    state.walls = Vec::new();
    state.solids = Vec::new();
    state
}

/// The tabs as tiles: a dot over the name. Returns the one clicked.
fn tab_tiles(ui: &mut egui::Ui, labels: &[String], selected: usize) -> Option<usize> {
    let st = crate::dock::CardStyle::of(ui.visuals());
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let w = (ui.available_width() - 4.0 * (labels.len() - 1) as f32) / labels.len() as f32;
        for (i, label) in labels.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 40.0), egui::Sense::click());
            let on = i == selected;
            let p = ui.painter();
            p.rect_filled(rect, 6.0, if on { st.active.gamma_multiply(0.18) } else { st.header });
            if on || resp.hovered() {
                p.rect_stroke(rect, 6.0, egui::Stroke::new(1.0, if on { st.active } else { st.grip }), egui::StrokeKind::Inside);
            }
            p.circle_filled(egui::pos2(rect.center().x, rect.top() + 13.0), 4.0, if on { st.active } else { st.grip });
            p.text(egui::pos2(rect.center().x, rect.bottom() - 11.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(10.5), if on { st.active } else { st.title });
            if resp.clicked() {
                picked = Some(i);
            }
        }
    });
    picked
}

/// The "Decor" panel: on/off and the preset on top, then the tabs sky, ground, structure (platform, walls, objects) and rendering. In
/// each tab the generic settings come first, then, after a separator, what the scene itself declares for that tab (`params`).
pub fn show(s: &mut StageUi, ui: &mut egui::Ui) {
    let mut changed = false;
    changed |= crate::widgets::switch_row(ui, &t("stage.enable"), &mut s.enabled);
    if !s.enabled {
        s.changed |= changed;
        return;
    }
    changed |= preset_head(ui, s);
    // no sky tab for a closed room (a plain colour behind the walls) unless the scene still offers sky settings
    let sky_shown = matches!(s.state.sky, SkySpec::Clouds(_)) || s.state.params.iter().any(|p| p.panel_tab() == "sky");
    let shown: Vec<usize> = (0..TABS.len()).filter(|&i| i != 0 || sky_shown).collect();
    let tab_id = egui::Id::NULL.with("stage_panel_tab");
    let stored = ui.data(|d| d.get_temp::<usize>(tab_id)).unwrap_or(0);
    let mut tab = if shown.contains(&stored) { stored } else { shown[0] };
    let labels: Vec<String> = shown.iter().map(|&i| t(TABS[i])).collect();
    if let Some(i) = tab_tiles(ui, &labels, shown.iter().position(|&x| x == tab).unwrap_or(0)) {
        tab = shown[i];
        ui.data_mut(|d| d.insert_temp(tab_id, tab));
    }
    ui.add_space(4.0);
    let driven = driven_paths(&s.state);
    let mine = |path: &str| !driven.iter().any(|d| d == path);

    let mut params_changed = false;
    match tab {
        0 => {
            if s.state.takes_bodies() {
                changed |= bodies::backdrop(ui, &mut s.state);
                if bodies::in_space(&s.state) {
                    params_changed |= bodies::stars(ui, &mut s.state);
                } else {
                    changed |= sky_tab(ui, &mut s.state.sky, &mine);
                }
                let mut sun = |ui: &mut egui::Ui, state: &mut StageState| sun_controls(ui, &mut state.sky, &mine);
                let (sky, settings) = bodies::list(ui, &mut s.state, &mut sun);
                changed |= sky;
                params_changed |= settings;
            } else {
                changed |= sky_tab(ui, &mut s.state.sky, &mine);
            }
            // the fog that melts the ground into the sky belongs to the sky: its switch here, the scene's own fog settings below
            if let Some(g) = &mut s.state.ground {
                let mut on = g.horizon;
                let mut inner = false;
                let toggled = group(ui, "sky_horizon", &crate::widgets::sentence(&t("stage.group_horizon")), true, Some(&mut on), |ui| {
                    if g.horizon {
                        inner = fog_controls(ui, g, &mine);
                    }
                });
                g.horizon = on;
                changed |= inner || toggled;
            }
            params_changed |= scene_params_section(ui, &mut s.state, "sky");
        }
        1 => {
            // where the model stands in the setting (a circuit, a lane), when the scene offers places: first of all
            params_changed |= scene_params_section(ui, &mut s.state, "place");
            // where the setting stands (the world origin, or the model) and how big it is
            group(ui, "placement", &crate::widgets::sentence(&t("stage.group_placement")), true, None, |ui| {
                let mut at_origin = s.state.placement.anchor == tessera_stage::StageAnchor::Origin;
                if crate::widgets::switch_row(ui, &t("stage.at_origin"), &mut at_origin) {
                    s.state.placement.anchor = if at_origin { tessera_stage::StageAnchor::Origin } else { tessera_stage::StageAnchor::Model };
                    changed = true;
                }
                changed |= crate::widgets::labeled_slider(ui, &t("stage.setting_size"), egui::Slider::new(&mut s.state.placement.scale, 0.05..=40.0).logarithmic(true)).changed();
                ui.weak(t("stage.size_hint"));
            });
            changed |= ground_tab(ui, &mut s.state, &s.preset, &mine);
            // with the ground switched off, nothing below it is shown (what stands on it and the scene's own ground settings)
            if s.state.ground.is_some() {
                changed |= scatter_section(ui, &mut s.state, &mine);
                params_changed |= scene_params_section(ui, &mut s.state, "ground");
            }
        }
        2 => {
            changed |= platform_section(ui, &mut s.state.platform);
            changed |= walls_section(ui, &mut s.state.walls, &mut s.pictures);
            changed |= objects_section(ui, &mut s.state);
            params_changed |= scene_params_section(ui, &mut s.state, "structure");
        }
        _ => {
            group(ui, "render_image", &crate::widgets::sentence(&t("stage.group_image")), true, None, |ui| {
                changed |= param_slider(ui, mine("stage/exposure"), "stage.exposure", egui::Slider::new(&mut s.state.exposure, 0.2..=4.0).logarithmic(true));
                changed |= param_slider(ui, mine("stage/environment"), "stage.environment", egui::Slider::new(&mut s.state.environment_intensity, 0.0..=2.0));
            });
            group(ui, "render_surfaces", &crate::widgets::sentence(&t("stage.group_surfaces")), true, None, |ui| {
                changed |= crate::widgets::switch_row(ui, &t("stage.smooth"), &mut s.state.smooth_normals);
                ui.weak(t("stage.lights_own_panel"));
            });
            params_changed |= scene_params_section(ui, &mut s.state, "render");
        }
    }
    if params_changed {
        // a parameter may move a light, and a lamp or a sky sun follows its light
        s.lights_edited();
        changed = true;
    }
    s.changed |= changed;
}

/// The horizon fog of any ground (the scene need not declare it): where it starts, where it is full, how thick. Its distances are shares
/// of the map when it is `relative`, else model radii.
fn fog_controls(ui: &mut egui::Ui, g: &mut tessera_stage::GroundSpec, mine: &dyn Fn(&str) -> bool) -> bool {
    let size = g.size;
    let f = g.fog.get_or_insert_with(Default::default);
    let reach = if f.relative { 1.0 } else { size.max(1.0) };
    let mut changed = param_slider(ui, mine("ground/fog/start"), "stage.fog_start", egui::Slider::new(&mut f.start, 0.0..=reach));
    changed |= param_slider(ui, mine("ground/fog/end"), "stage.fog_end", egui::Slider::new(&mut f.end, 0.0..=reach));
    changed |= param_slider(ui, mine("ground/fog/density"), "stage.fog_density", egui::Slider::new(&mut f.density, 0.0..=1.0));
    changed |= crate::widgets::switch_row(ui, &t("stage.fog_from_edge"), &mut f.from_edge);
    changed
}

/// Sky tab: the two colours, the clouds, the sun.
fn sky_tab(ui: &mut egui::Ui, sky: &mut SkySpec, mine: &dyn Fn(&str) -> bool) -> bool {
    let mut changed = false;
    let SkySpec::Clouds(c) = sky else {
        ui.weak(t("stage.sky_plain"));
        return false;
    };
    let title = |key: &str| crate::widgets::sentence(&t(key));
    group(ui, "sky_colors", &title("stage.group_colors"), true, None, |ui| {
        changed |= color_row(ui, "stage.zenith", &mut c.zenith);
        changed |= color_row(ui, "stage.horizon", &mut c.horizon);
    });
    // moods: shortcuts that set the clouds, haze, glow and colours (they stay free to change; nothing is driven)
    group(ui, "sky_mood", &title("stage.group_mood"), true, None, |ui| {
        let names: Vec<String> = SkyMood::ALL.iter().map(|m| crate::widgets::sentence(&t(&format!("stage.mood.{}", m.key())))).collect();
        let choices: Vec<(&str, bool)> = names.iter().map(|n| (n.as_str(), true)).collect();
        if let Some(i) = crate::widgets::segmented(ui, &choices, usize::MAX) {
            SkyMood::ALL[i].apply(c);
            changed = true;
        }
    });
    group(ui, "sky_clouds", &title("stage.group_clouds"), true, None, |ui| {
        changed |= param_slider(ui, mine("sky/coverage"), "stage.clouds", egui::Slider::new(&mut c.coverage, 0.0..=1.0));
        changed |= param_slider(ui, mine("sky/cloud_scale"), "stage.cloud_scale", egui::Slider::new(&mut c.cloud_scale, 0.2..=5.0).logarithmic(true));
        changed |= param_slider(ui, mine("sky/haze"), "stage.haze", egui::Slider::new(&mut c.haze, 0.0..=1.0));
    });
    changed
}

/// The glow and size of the setting's own sun (in the list of bodies).
fn sun_controls(ui: &mut egui::Ui, sky: &mut SkySpec, mine: &dyn Fn(&str) -> bool) -> bool {
    let SkySpec::Clouds(c) = sky else { return false };
    let mut changed = param_slider(ui, mine("sky/sun_glow"), "stage.sun_glow", egui::Slider::new(&mut c.sun_glow, 0.0..=3.0));
    changed |= param_slider(ui, mine("sky/sun_size"), "stage.sun_size", egui::Slider::new(&mut c.sun_size, 0.2..=5.0).logarithmic(true));
    changed
}

/// Ground tab: the surface first (colour, relief, variation, roughness), then "Advanced" (shape, size, edge, reflection, texture, stones).
fn ground_tab(ui: &mut egui::Ui, state: &mut StageState, preset_name: &str, mine: &dyn Fn(&str) -> bool) -> bool {
    let mut changed = false;
    let mut on = state.ground.is_some();
    let toggled = group(ui, "ground_surface", &crate::widgets::sentence(&t("stage.group_surface")), true, Some(&mut on), |ui| {
        let Some(g) = &mut state.ground else { return };
        changed |= color_row(ui, "stage.ground_color", &mut g.texture.color);
        // the dunes (noise relief) lie over any ground; on a shaped terrain (island, valley...) they stay on its low ground, and its own relief
        // settings are below
        changed |= param_slider(ui, mine("ground/relief"), "stage.relief", egui::Slider::new(&mut g.relief, 0.0..=3.0));
        changed |= param_slider(ui, mine("ground/relief_scale"), "stage.relief_scale", egui::Slider::new(&mut g.relief_scale, 0.5..=20.0).logarithmic(true));
        changed |= param_slider(ui, mine("ground/variation"), "stage.variation", egui::Slider::new(&mut g.variation, 0.0..=1.0));
        changed |= param_slider(ui, mine("ground/roughness"), "stage.roughness", egui::Slider::new(&mut g.texture.roughness, 0.0..=1.0));
    });
    if toggled {
        // switching the ground off keeps it aside: switching it on again brings back the scene's own ground (sea, island...),
        // not the desert's; with nothing kept (another scene was loaded since) the preset's ground, else the desert's
        let stash_id = egui::Id::NULL.with("ground_stash");
        if on {
            let kept = ui.data(|d| d.get_temp::<(String, tessera_stage::GroundSpec)>(stash_id)).filter(|(name, _)| name == preset_name).map(|(_, g)| g);
            state.ground = kept.or_else(|| preset(preset_name).and_then(|p| p.ground)).or_else(|| preset("desert").and_then(|p| p.ground));
        } else if let Some(g) = state.ground.take() {
            ui.data_mut(|d| d.insert_temp(stash_id, (preset_name.to_string(), g)));
        }
        changed = true;
    }
    let Some(g) = &mut state.ground else { return changed };
    group(ui, "ground_advanced", &crate::widgets::sentence(&t("stage.advanced")), false, None, |ui| {
        changed |= shape_row(ui, &mut g.shape);
        changed |= param_slider(ui, mine("ground/size"), "stage.map_radius", egui::Slider::new(&mut g.size, 4.0..=400.0).logarithmic(true).clamping(egui::SliderClamping::Edits));
        changed |= param_slider(ui, mine("ground/edge_fade"), "stage.edge_fade", egui::Slider::new(&mut g.edge_fade, 0.0..=1.0));
        changed |= param_slider(ui, mine("ground/reflection"), "stage.reflection", egui::Slider::new(&mut g.reflection, 0.0..=1.0));
        ui.add_enabled_ui(g.reflection > 0.0, |ui| {
            changed |= param_slider(ui, mine("ground/reflection_blur"), "stage.reflection_blur", egui::Slider::new(&mut g.reflection_blur, 0.0..=3.0));
        });
        changed |= param_slider(ui, mine("ground/bump"), "stage.bump", egui::Slider::new(&mut g.texture.bump, 0.0..=4.0));
        changed |= crate::widgets::switch_row(ui, &t("stage.anti_tiling"), &mut g.texture.anti_tiling);
    });
    changed
}

/// What stands on the ground, one block per group of props that has an `id` (palms, rocks, blocks of ice...), for any scene: how many, how
/// big, their colour and, for boulders, their shape and orientation. A setting the scene itself declares replaces the one here (see
/// [`driven_paths`]).
fn scatter_section(ui: &mut egui::Ui, state: &mut StageState, mine: &dyn Fn(&str) -> bool) -> bool {
    use tessera_stage::ScatterKind;
    let mut changed = false;
    if !state.scatter.iter().any(|g| !g.id.is_empty()) && state.ground.is_none() {
        return false;
    }
    // the stones of the ground (the small ones that lie on it): one more block, with the others
    if let Some(g) = &mut state.ground {
        group(ui, "scatter_all", &crate::widgets::sentence(&t("stage.scatter")), true, None, |ui| {
            changed |= crate::widgets::switch_row(ui, &t("stage.clear_under_model"), &mut g.clear_under_model);
        });
        group(ui, "ground_stones", &crate::widgets::sentence(&t("stage.rocks")), false, None, |ui| {
            let mut stones = g.rocks.and_then(|r| r.count).unwrap_or(0) as i32;
            if crate::widgets::labeled_slider(ui, &t("stage.scatter_count"), egui::Slider::new(&mut stones, 0..=300)).changed() {
                let mut spec = g.rocks.unwrap_or_default();
                spec.count = Some(stones as u32);
                g.rocks = Some(spec);
                changed = true;
            }
            if stones > 0 {
                changed |= rocks_controls(ui, g);
            }
        });
    }
    for g in state.scatter.iter_mut().filter(|g| !g.id.is_empty()) {
        let key = format!("stage.scatter.{}", g.id);
        let title = if t(&key) == key { crate::widgets::sentence(&g.id) } else { t(&key) };
        let p = |leaf: &str| format!("scatter/{}/{leaf}", g.id);
        group(ui, ("scatter", g.id.clone()), &title, false, None, |ui| {
            let mut count = g.count as i32;
            if mine(&p("count")) && crate::widgets::labeled_slider(ui, &t("stage.scatter_count"), egui::Slider::new(&mut count, 0..=(g.count as i32 * 3).max(300))).changed() {
                g.count = count.max(0) as u32;
                changed = true;
            }
            let max_size = (g.size * 3.0).max(2.5);
            changed |= param_slider(ui, mine(&p("size")), "stage.scatter_size", egui::Slider::new(&mut g.size, 0.05..=max_size).logarithmic(true));
            if g.kind == ScatterKind::Boulder {
                changed |= param_slider(ui, mine(&p("stretch")), "stage.scatter_stretch", egui::Slider::new(&mut g.stretch, 0.5..=4.0));
                changed |= param_slider(ui, mine(&p("flat")), "stage.scatter_flat", egui::Slider::new(&mut g.flat, 0.3..=2.5));
                changed |= param_slider(ui, mine(&p("heading")), "stage.scatter_heading", egui::Slider::new(&mut g.heading, -180.0..=180.0).suffix(" °"));
                changed |= param_slider(ui, mine(&p("heading_var")), "stage.scatter_heading_var", egui::Slider::new(&mut g.heading_var, 0.0..=1.0));
                changed |= param_slider(ui, mine(&p("tilt")), "stage.scatter_tilt", egui::Slider::new(&mut g.tilt, 0.0..=45.0).suffix(" °"));
            }
            if mine(&p("tint/r")) {
                changed |= color_row(ui, "stage.scatter_tint", &mut g.tint);
            }
            if g.snow > 0.0 && mine(&p("snow_color/r")) {
                changed |= color_row(ui, "stage.scatter_snow_color", &mut g.snow_color);
            }
            egui::CollapsingHeader::new(crate::widgets::sentence(&t("stage.advanced"))).id_salt(("scatter_advanced", g.id.clone())).show(ui, |ui| {
                changed |= param_slider(ui, mine(&p("size_var")), "stage.scatter_size_var", egui::Slider::new(&mut g.size_var, 0.0..=1.2));
                changed |= param_slider(ui, mine(&p("snow")), "stage.scatter_snow", egui::Slider::new(&mut g.snow, 0.0..=1.0));
                changed |= param_slider(ui, mine(&p("min_radius")), "stage.scatter_inner", egui::Slider::new(&mut g.min_radius, 0.0..=40.0));
                changed |= param_slider(ui, mine(&p("max_radius")), "stage.scatter_outer", egui::Slider::new(&mut g.max_radius, 1.0..=60.0));
            });
        });
    }
    changed
}

/// The look of the stones: their colour and how much each one differs (shade, size, roundness, height, heading, lean), and a button
/// that arranges them another way. A control shows the engine's default until it is touched.
fn rocks_controls(ui: &mut egui::Ui, g: &mut tessera_stage::GroundSpec) -> bool {
    use egui::Slider;
    let mut spec = g.rocks.unwrap_or_default();
    let before = spec;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(crate::widgets::sentence(&t("stage.rock_color"))).color(crate::widgets::TEXT2));
        let mut c = spec.color.unwrap_or(0x7a6a58);
        if rgb_button(ui, &mut c) {
            spec.color = Some(c);
        }
    });
    // (label key, value, default, range)
    let num = |ui: &mut egui::Ui, key: &str, v: &mut Option<f64>, default: f64, range: std::ops::RangeInclusive<f64>| {
        let mut x = v.unwrap_or(default);
        if crate::widgets::labeled_slider(ui, &t(key), Slider::new(&mut x, range)).changed() {
            *v = Some(x);
        }
    };
    num(ui, "stage.rock_color_variation", &mut spec.color_variation, 0.0, 0.0..=1.0);
    num(ui, "stage.rock_size", &mut spec.size, 0.1, 0.02..=0.5);
    num(ui, "stage.rock_size_variation", &mut spec.size_variation, 1.0, 0.0..=2.0);
    num(ui, "stage.rock_irregularity", &mut spec.irregularity, 1.0, 0.0..=2.0);
    num(ui, "stage.rock_height", &mut spec.height, 1.0, 0.1..=3.0);
    num(ui, "stage.rock_spin", &mut spec.spin, 1.0, 0.0..=1.0);
    num(ui, "stage.rock_tilt", &mut spec.tilt, 0.0, 0.0..=60.0);
    if crate::widgets::secondary_button(ui, &t("stage.rock_shuffle"), ui.available_width()) {
        // another arrangement: the seed moves on by a step that does not repeat soon
        spec.seed = Some(spec.seed.unwrap_or(0).wrapping_add(7919) % 1_000_003);
    }
    let changed = spec != before;
    if changed {
        g.rocks = Some(spec);
    }
    changed
}

/// The property paths that the scene's own settings drive (`params`): the generic panels hide those controls, so that one number is
/// never edited from two places (the scene setting would show a stale value, and either could undo the other).
fn driven_paths(state: &StageState) -> Vec<String> {
    state.params.iter().flat_map(|p| p.targets.iter().map(|t| t.path.clone())).collect()
}

/// The settings this scene offers (ceiling height, mountains...) for one tab of the panel: after a separator and a legend, one block per
/// group (Map, Relief, Water...), one slider per declared parameter, each writing the properties it drives; the fine ones fold under
/// "Advanced". Double-click returns a slider to the scene's default. The same numbers are rows of the timeline (`params/<id>`), so each can
/// be animated there. A dot in the margin marks them as the scene's own.
fn scene_params_section(ui: &mut egui::Ui, state: &mut StageState, tab: &str) -> bool {
    // only the parameters of this tab that matter now (see `show_when`); a group with none left is not shown
    let shown: Vec<String> = state.params.iter().filter(|p| p.panel_tab() == tab && tessera_stage::is_visible(&state.params, p) && !bodies::is_body_setting(state, p)).map(|p| p.id.clone()).collect();
    if shown.is_empty() {
        return false;
    }
    let mut changed = false;
    group(ui, ("scene_own", tab), &crate::widgets::sentence(&t("stage.scene_own")), true, None, |ui| {
    // a group with a switch (`<name>_on`, two options) that is off shows nothing but that switch
    let switched_off: Vec<Option<String>> = state.params.iter().filter(|p| is_switch(p) && p.current().round() < 1.0).map(|p| p.group.clone()).collect();
    let shown: Vec<String> = shown.into_iter().filter(|id| state.params.iter().find(|p| &p.id == id).is_some_and(|p| is_switch(p) || !switched_off.contains(&p.group))).collect();
    let mut groups: Vec<Option<String>> = Vec::new();
    for p in state.params.iter().filter(|p| shown.contains(&p.id)) {
        if !groups.contains(&p.group) {
            groups.push(p.group.clone());
        }
    }
    for group in groups {
        if let Some(name) = &group {
            crate::widgets::caption(ui, &decor(name));
        }
        let in_group = |advanced: bool| -> Vec<String> { state.params.iter().filter(|p| p.group == group && p.advanced == advanced && shown.contains(&p.id)).map(|p| p.id.clone()).collect() };
        let (plain, advanced) = (in_group(false), in_group(true));
        for id in &plain {
            changed |= param_row(ui, state, id);
        }
        if !advanced.is_empty() {
            egui::CollapsingHeader::new(crate::widgets::sentence(&t("stage.advanced"))).id_salt(("scene_advanced", tab, group.clone())).show(ui, |ui| {
                for id in &advanced {
                    changed |= param_row(ui, state, id);
                }
            });
        }
    }
    });
    changed
}

/// A parameter that is an on/off switch: two options and an id ending in `_on` (the relief, the trail, a second waterfall...).
fn is_switch(p: &tessera_stage::ParamSpec) -> bool {
    p.is_switch()
}

/// The amber dot that marks a setting as the scene's own, drawn in the margin before the row.
fn dot(ui: &egui::Ui) {
    let y = ui.cursor().top() + ui.spacing().interact_size.y * 0.5;
    ui.painter().circle_filled(egui::pos2(ui.max_rect().left() - 6.0, y), 2.5, crate::theme::ACCENT);
}

/// One parameter of the scene: a slider (double-click resets it) or, for a choice, one button per option.
fn param_row(ui: &mut egui::Ui, state: &mut StageState, id: &str) -> bool {
    let Some(p) = state.params.iter().find(|p| p.id == id) else { return false };
    let (label, range, default, unit) = (decor(&p.label), p.min..=p.max.max(p.min), p.default, p.unit.clone());
    let mut v = p.current();
    dot(ui);
    if p.color {
        // a colour: the picker, and the number kept is its 0xRRGGBB (the target's r, g, b are written)
        let mut rgb = v.round().clamp(0.0, 16_777_215.0) as u32;
        let mut picked = false;
        ui.horizontal(|ui| {
            ui.label(crate::widgets::sentence(&label));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| picked = rgb_button(ui, &mut rgb));
        });
        return picked && tessera_timeline::set_stage_param(state, id, rgb as f64);
    }
    if is_switch(p) {
        // an on/off setting: a label and a switch
        let mut on = v.round() >= 1.0;
        let was = on;
        let switched = crate::widgets::switch_row(ui, &label, &mut on);
        return switched && on != was && tessera_timeline::set_stage_param(state, id, f64::from(on));
    }
    if p.align.is_some() {
        return crate::widgets::secondary_button(ui, &crate::widgets::sentence(&label), ui.available_width()) && tessera_timeline::align_stage_ring(state, id);
    }
    if p.shuffle.is_some() {
        return crate::widgets::secondary_button(ui, &crate::widgets::sentence(&label), ui.available_width()) && tessera_timeline::shuffle_stage_colors(state, id);
    }
    if p.options.len() > 4 {
        // a long choice: a drop-down list
        let options: Vec<String> = p.options.iter().map(|o| decor(o)).collect();
        let chosen = (v.round().max(0.0) as usize).min(options.len() - 1);
        let mut picked = chosen;
        ui.label(label);
        egui::ComboBox::from_id_salt(("scene_choice", id)).width(ui.available_width()).selected_text(options[chosen].as_str()).show_ui(ui, |ui| {
            for (i, name) in options.iter().enumerate() {
                ui.selectable_value(&mut picked, i, name.as_str());
            }
        });
        return picked != chosen && tessera_timeline::set_stage_param(state, id, picked as f64);
    }
    if !p.options.is_empty() {
        // a choice: a label and the options as one toggle (the value is the number of the chosen one)
        let (options, chosen) = (p.options.iter().map(|o| decor(o)).collect::<Vec<_>>(), v.round() as usize);
        ui.label(label);
        let choices: Vec<(&str, bool)> = options.iter().map(|o| (o.as_str(), true)).collect();
        return match crate::widgets::segmented(ui, &choices, chosen) {
            Some(i) if i != chosen => tessera_timeline::set_stage_param(state, id, i as f64),
            _ => false,
        };
    }
    let step = p.step();
    let mut slider = egui::Slider::new(&mut v, range);
    if let Some(u) = unit {
        slider = slider.suffix(format!(" {u}"));
    }
    let response = crate::widgets::labeled_slider(ui, &label, slider).on_hover_text(t("stage.param_reset"));
    let reset = response.double_clicked();
    if reset {
        v = default;
    } else if response.changed() {
        // by hand, one notch at a time (not while only shown: a scene may hold a number between two)
        v = (v / step).round() * step;
    }
    (response.changed() || reset) && tessera_timeline::set_stage_param(state, id, v)
}

/// The raised stage: shape, size and the mirror top.
fn platform_section(ui: &mut egui::Ui, platform: &mut Option<PlatformSpec>) -> bool {
    let mut changed = false;
    let mut on = platform.is_some();
    let toggled = group(ui, "platform", &crate::widgets::sentence(&t("stage.platform")), true, Some(&mut on), |ui| {
        let Some(p) = platform else { return };
        changed |= shape_row(ui, &mut p.shape);
        changed |= crate::widgets::labeled_slider(ui, &t("stage.radius"), egui::Slider::new(&mut p.radius, 0.5..=12.0)).changed();
        changed |= crate::widgets::labeled_slider(ui, &t("stage.height"), egui::Slider::new(&mut p.height, 0.02..=1.0).logarithmic(true)).changed();
        changed |= crate::widgets::labeled_slider(ui, &t("stage.reflection"), egui::Slider::new(&mut p.reflection, 0.0..=1.0)).changed();
        changed |= crate::widgets::labeled_slider(ui, &t("stage.reflection_blur"), egui::Slider::new(&mut p.reflection_blur, 0.0..=3.0)).changed();
        changed |= crate::widgets::labeled_slider(ui, &t("stage.roughness"), egui::Slider::new(&mut p.top.roughness, 0.0..=1.0)).changed();
        changed |= color_row(ui, "stage.top_color", &mut p.top.color);
        changed |= color_row(ui, "stage.side_color", &mut p.side.color);
    });
    if toggled {
        *platform = if on { Some(PlatformSpec::default()) } else { None };
        changed = true;
    }
    changed
}

/// The backdrops: their shape (a wall, a circle, a "C"), where they stand, and what covers them (a colour, a pattern or a picture).
fn walls_section(ui: &mut egui::Ui, walls: &mut Vec<WallSpec>, pictures: &mut std::collections::HashMap<String, std::sync::Arc<Vec<u8>>>) -> bool {
    let mut changed = false;
    group(ui, "walls", &crate::widgets::sentence(&t("stage.walls")), true, None, |ui| {
    let mut remove = None;
    for (i, w) in walls.iter_mut().enumerate() {
        let hint = format!("{} {}", t("stage.wall"), i + 1);
        let (name, visible) = (w.name.clone(), w.visible);
        let h = crate::widgets::item_header(ui, ("wall", i), i == 0, &name, &hint, visible, |ui| {
            let mut c = wall_shape_controls(ui, w);
            ui.add_space(4.0);
            c |= wall_material_controls(ui, i, w, pictures);
            c
        });
        changed |= h.changed;
        if let Some(name) = h.renamed {
            w.name = name;
            changed = true;
        }
        if h.toggled {
            w.visible = !w.visible;
            changed = true;
        }
        if h.removed {
            remove = Some(i);
        }
    }
    if let Some(i) = remove {
        walls.remove(i);
        changed = true;
    }
    if ui.button(t("stage.wall_add")).clicked() {
        walls.push(WallSpec { id: format!("wall{}", walls.len() + 1), shape: WallShape::Circle, arc: 270.0, distance: 3.2, height: 3.5, cove: 1.2, ..WallSpec::default() });
        changed = true;
    }
    });
    changed
}

/// A sub-title in the panel's quiet style, then a row of choices; returns the new choice when one was clicked.
fn choice_row(ui: &mut egui::Ui, label: &str, choices: &[String], current: usize) -> Option<usize> {
    ui.label(egui::RichText::new(crate::widgets::sentence(label)).color(crate::widgets::TEXT2));
    let cells: Vec<(&str, bool)> = choices.iter().map(|c| (c.as_str(), true)).collect();
    crate::widgets::segmented(ui, &cells, current)
}

/// Shape, side and size of a backdrop.
fn wall_shape_controls(ui: &mut egui::Ui, w: &mut WallSpec) -> bool {
    use egui::Slider;
    let mut changed = false;
    let shapes = [WallShape::Flat, WallShape::Circle, WallShape::C];
    let names: Vec<String> = ["flat", "circle", "c"].iter().map(|k| t(&format!("stage.wall_shape.{k}"))).collect();
    if let Some(n) = choice_row(ui, &t("stage.wall_shape"), &names, shapes.iter().position(|s| *s == w.shape).unwrap_or(0)) {
        w.shape = shapes[n];
        changed = true;
    }
    // where it stands round the model, whatever the shape: a circle or a C is centred on this angle
    changed |= crate::widgets::labeled_slider(ui, &t("stage.wall_angle"), Slider::new(&mut w.angle, 0.0..=360.0).suffix("\u{b0}")).on_hover_text(t("stage.wall_angle_tip")).changed();
    let slider = |ui: &mut egui::Ui, key: &str, v: &mut f64, r: std::ops::RangeInclusive<f64>| crate::widgets::labeled_slider(ui, &t(key), Slider::new(v, r)).changed();
    match w.shape {
        WallShape::Flat => {
            changed |= slider(ui, "stage.wall_distance", &mut w.distance, 0.5..=30.0);
            changed |= slider(ui, "stage.width", &mut w.width, 1.0..=80.0);
        }
        WallShape::Circle => {
            changed |= slider(ui, "stage.wall_radius", &mut w.distance, 0.5..=30.0);
            changed |= crate::widgets::labeled_slider(ui, &t("stage.wall_arc"), Slider::new(&mut w.arc, 30.0..=360.0).suffix("°")).changed();
        }
        WallShape::C => {
            changed |= slider(ui, "stage.width", &mut w.width, 1.0..=80.0);
            changed |= slider(ui, "stage.wall_distance", &mut w.distance, 0.5..=30.0);
            changed |= slider(ui, "stage.wall_wing", &mut w.wing, 0.0..=20.0);
            changed |= slider(ui, "stage.wall_corner", &mut w.corner, 0.0..=8.0);
        }
    }
    changed |= slider(ui, "stage.height", &mut w.height, 0.5..=30.0);
    changed |= slider(ui, "stage.wall_cove", &mut w.cove, 0.0..=4.0);
    changed
}

/// What covers a backdrop: a colour, a pattern, or a picture over its colour.
fn wall_material_controls(ui: &mut egui::Ui, index: usize, w: &mut WallSpec, pictures: &mut std::collections::HashMap<String, std::sync::Arc<Vec<u8>>>) -> bool {
    use tessera_stage::texture::Procedural;
    let mut changed = false;
    crate::widgets::caption(ui, &t("stage.wall_material"));
    let current = if w.image.is_some() { 2 } else if w.texture.procedural.is_some() { 1 } else { 0 };
    let names: Vec<String> = ["color", "pattern", "image"].iter().map(|k| t(&format!("stage.material.{k}"))).collect();
    if let Some(n) = crate::widgets::segmented(ui, &names.iter().map(|n| (n.as_str(), true)).collect::<Vec<_>>(), current) {
        match n {
            0 => {
                w.texture.procedural = None;
                w.image = None;
            }
            1 => {
                w.texture.procedural.get_or_insert(Procedural::Checker);
                w.image = None;
            }
            _ => {
                // the picture is laid over the colour: a pattern behind it would only be ignored
                w.texture.procedural = None;
                w.image.get_or_insert_with(Default::default);
            }
        }
        changed = true;
    }
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(crate::widgets::sentence(&t("stage.ground_color"))).color(crate::widgets::TEXT2));
        changed |= rgb_button(ui, &mut w.texture.color);
    });
    // tile size and relief are the pattern's: a picture covers the whole backdrop once and has no relief
    if let (Some(kind), None) = (w.texture.procedural, &w.image) {
        let mut picked = kind;
        egui::ComboBox::from_id_salt(("wall_pattern", index)).width(ui.available_width()).selected_text(t(&format!("stage.pattern.{}", kind.name()))).show_ui(ui, |ui| {
            for k in Procedural::ALL {
                ui.selectable_value(&mut picked, k, t(&format!("stage.pattern.{}", k.name())));
            }
        });
        if picked != kind {
            w.texture.procedural = Some(picked);
            changed = true;
        }
        changed |= crate::widgets::labeled_slider(ui, &t("stage.tile"), egui::Slider::new(&mut w.texture.tile_size, 20.0..=1000.0).logarithmic(true)).changed();
        changed |= crate::widgets::labeled_slider(ui, &t("stage.bump"), egui::Slider::new(&mut w.texture.bump, 0.0..=4.0)).changed();
    }
    if let Some(img) = w.image.as_mut() {
        changed |= wall_image_controls(ui, index, img, pictures);
    }
    changed |= crate::widgets::labeled_slider(ui, &t("stage.roughness"), egui::Slider::new(&mut w.texture.roughness, 0.0..=1.0)).changed();
    changed
}

/// The size of a picture file, read once per file (the panel is drawn every frame).
fn picture_size(ui: &egui::Ui, name: &str, bytes: &std::sync::Arc<Vec<u8>>) -> Option<(u32, u32)> {
    let id = egui::Id::NULL.with(("picture_size", name, bytes.len(), std::sync::Arc::as_ptr(bytes) as usize));
    if let Some(known) = ui.data(|d| d.get_temp::<Option<(u32, u32)>>(id)) {
        return known;
    }
    let size = image::ImageReader::new(std::io::Cursor::new(bytes.as_slice())).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
    ui.data_mut(|d| d.insert_temp(id, size));
    size
}

/// The picture of a backdrop: the file, how it repeats, the space between and around the pictures, its turn, mirror and opacity.
fn wall_image_controls(ui: &mut egui::Ui, index: usize, img: &mut tessera_stage::WallImage, pictures: &mut std::collections::HashMap<String, std::sync::Arc<Vec<u8>>>) -> bool {
    use egui::Slider;
    use tessera_stage::Repeat;
    let mut changed = false;
    let error_id = egui::Id::NULL.with(("wall_image_error", index));
    ui.horizontal(|ui| {
        if img.file.is_empty() {
            ui.label(egui::RichText::new(t("stage.image_none")).color(crate::widgets::LABEL));
        } else if let Some(bytes) = pictures.get(&img.file) {
            let dims = picture_size(ui, &img.file, bytes).map(|(w, h)| ta("stage.image_info", &[&w.to_string(), &h.to_string()])).unwrap_or_else(|| t("stage.image_unreadable"));
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(&img.file).color(crate::widgets::TEXT).strong());
                ui.label(egui::RichText::new(dims).size(11.0).color(crate::widgets::MUTED));
            });
        } else {
            ui.label(egui::RichText::new(ta("stage.image_missing", &[&img.file])).color(crate::theme::ACCENT));
        }
    });
    ui.horizontal(|ui| {
        let half = (ui.available_width() - 6.0) / 2.0;
        let clicked = crate::widgets::secondary_button(ui, &t("stage.image_pick"), half);
        if let Some(picked) = crate::sysdialog::picked(ui.ctx(), error_id.with("ask"), clicked, pick_picture) {
            match picked {
                Ok(Some((name, bytes))) => {
                    pictures.insert(name.clone(), std::sync::Arc::new(bytes));
                    img.file = name;
                    ui.data_mut(|d| d.remove_temp::<String>(error_id));
                    changed = true;
                }
                Ok(None) => {}
                Err(e) => {
                    ui.data_mut(|d| d.insert_temp(error_id, e));
                }
            }
        }
        if crate::widgets::tertiary_button(ui, &t("stage.image_remove"), half) {
            img.file.clear();
            changed = true;
        }
    });
    if let Some(e) = ui.data(|d| d.get_temp::<String>(error_id)) {
        ui.label(egui::RichText::new(e).size(11.0).color(crate::theme::ACCENT));
    }
    ui.add_space(4.0);
    crate::widgets::caption(ui, &t("stage.image_repeat"));
    let repeats = [Repeat::None, Repeat::X, Repeat::Y, Repeat::Xy];
    let names: Vec<String> = ["none", "x", "y", "xy"].iter().map(|k| t(&format!("stage.repeat.{k}"))).collect();
    if let Some(n) = crate::widgets::segmented(ui, &names.iter().map(|n| (n.as_str(), true)).collect::<Vec<_>>(), repeats.iter().position(|r| *r == img.repeat).unwrap_or(0)) {
        img.repeat = repeats[n];
        changed = true;
    }
    changed |= crate::widgets::labeled_slider(ui, &t("stage.image_scale"), Slider::new(&mut img.scale, 0.05..=12.0).logarithmic(true)).changed();
    if img.repeat != Repeat::None {
        if matches!(img.repeat, Repeat::X | Repeat::Xy) {
            changed |= crate::widgets::labeled_slider(ui, &t("stage.image_gap_x"), Slider::new(&mut img.gap[0], 0.0..=5.0)).changed();
        }
        if matches!(img.repeat, Repeat::Y | Repeat::Xy) {
            changed |= crate::widgets::labeled_slider(ui, &t("stage.image_gap_y"), Slider::new(&mut img.gap[1], 0.0..=5.0)).changed();
        }
    }
    ui.add_space(4.0);
    crate::widgets::caption(ui, &t("stage.image_margins"));
    // top, right, bottom, left
    for (k, key) in ["top", "right", "bottom", "left"].iter().enumerate() {
        changed |= crate::widgets::labeled_slider(ui, &t(&format!("stage.margin.{key}")), Slider::new(&mut img.margin[k], 0.0..=12.0)).changed();
    }
    ui.add_space(4.0);
    crate::widgets::caption(ui, &t("stage.image_turn"));
    let names: Vec<String> = ["0°", "90°", "180°", "270°"].iter().map(|n| n.to_string()).collect();
    if let Some(n) = crate::widgets::segmented(ui, &names.iter().map(|n| (n.as_str(), true)).collect::<Vec<_>>(), (img.turn % 4) as usize) {
        img.turn = n as u8;
        changed = true;
    }
    changed |= crate::widgets::switch_row(ui, &t("stage.mirror_x"), &mut img.mirror_x);
    changed |= crate::widgets::switch_row(ui, &t("stage.mirror_y"), &mut img.mirror_y);
    ui.add_space(4.0);
    changed |= crate::widgets::labeled_slider(ui, &t("stage.opacity"), Slider::new(&mut img.opacity, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)).custom_parser(|s| s.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0))).changed();
    changed
}

/// Asks for a picture file (PNG or JPEG): its name and bytes, `None` when the dialog was cancelled. Refused when it is not a picture
/// or is over 25 MB.
#[cfg(not(target_arch = "wasm32"))]
fn pick_picture() -> Result<Option<(String, Vec<u8>)>, String> {
    let Some(path) = rfd::FileDialog::new().add_filter("PNG / JPEG", &["png", "jpg", "jpeg"]).pick_file() else { return Ok(None) };
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    if bytes.len() > 25 * 1024 * 1024 {
        return Err(t("stage.image_too_big"));
    }
    tessera_render::decode_picture(&bytes).map_err(|e| ta("stage.image_unreadable_why", &[&e]))?;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "image.png".to_string());
    Ok(Some((name, bytes)))
}

/// The browser has no synchronous file dialog: pictures reach the web studio inside a `.tsra` archive.
#[cfg(target_arch = "wasm32")]
fn pick_picture() -> Result<Option<(String, Vec<u8>)>, String> {
    Err(t("stage.image_web"))
}

/// Solids that are not the model: free shapes you place, and the lamps hung on the lights.
fn objects_section(ui: &mut egui::Ui, state: &mut StageState) -> bool {
    let mut changed = false;
    group(ui, "objects", &crate::widgets::sentence(&t("stage.objects")), true, None, |ui| {
        // The lamps (one row per light that has any).
        let mut lamp_lights: Vec<String> = Vec::new();
        for s in &state.solids {
            if let Some(Follow::Beam { light, .. } | Follow::Rod { light, .. }) = &s.follow {
                if !lamp_lights.contains(light) {
                    lamp_lights.push(light.clone());
                }
            }
        }
        for id in &lamp_lights {
            ui.horizontal(|ui| {
                ui.label(format!("{} {}", t("stage.lamp"), id));
                if ui.small_button(t("stage.light_remove")).clicked() {
                    state.solids.retain(|s| !matches!(&s.follow, Some(Follow::Beam { light, .. } | Follow::Rod { light, .. }) if light == id));
                    changed = true;
                }
            });
        }
        // The free solids.
        let mut remove = None;
        for (i, s) in state.solids.iter_mut().enumerate().filter(|(_, s)| s.follow.is_none()) {
            let hint = format!("{}  {}", t(&format!("stage.solid.{}", solid_key(s.shape))), s.id);
            let (id, shape_name) = (s.id.clone(), s.name.clone());
            let h = crate::widgets::item_header(ui, ("solid", i), false, &shape_name, &hint, s.visible, |ui| {
                let mut c = position_row(ui, format!("solid/{id}/position"), &t("stage.position"), &mut s.position, tessera_stage::Space::Model);
                c |= vec3_row(ui, &t("stage.size"), &mut s.size);
                c |= crate::widgets::labeled_slider(ui, &t("stage.roughness"), egui::Slider::new(&mut s.roughness, 0.0..=1.0)).changed();
                c |= crate::widgets::labeled_slider(ui, &t("stage.metalness"), egui::Slider::new(&mut s.metalness, 0.0..=1.0)).changed();
                c |= crate::widgets::labeled_slider(ui, &t("stage.emissive"), egui::Slider::new(&mut s.emissive, 0.0..=8.0)).changed();
                ui.horizontal(|ui| c |= rgb_button(ui, &mut s.color));
                c
            });
            changed |= h.changed;
            if let Some(name) = h.renamed {
                s.name = name;
                changed = true;
            }
            if h.toggled {
                s.visible = !s.visible;
                changed = true;
            }
            if h.removed {
                remove = Some(i);
            }
        }
        if let Some(i) = remove {
            state.solids.remove(i);
            changed = true;
        }
        // Add a free solid, or a lamp for a light that has none.
        ui.horizontal_wrapped(|ui| {
            ui.label(t("stage.light_add"));
            for shape in [SolidShape::Box, SolidShape::Cylinder, SolidShape::Cone, SolidShape::Sphere, SolidShape::Torus] {
                if ui.small_button(t(&format!("stage.solid.{}", solid_key(shape)))).clicked() {
                    let mut n = 1;
                    let id = loop {
                        let id = format!("{}{n}", solid_key(shape));
                        if state.solids.iter().all(|s| s.id != id) {
                            break id;
                        }
                        n += 1;
                    };
                    let mut s = SolidSpec::new(&id, shape);
                    s.position = [0.0, 0.5, 0.0];
                    s.size = [0.5; 3];
                    s.color = 0x8890a0;
                    state.solids.push(s);
                    changed = true;
                }
            }
        });
        let candidates: Vec<(String, u32)> = state
            .lighting
            .iter()
            .filter(|l| matches!(l.kind, LightKind::Spot { .. } | LightKind::Point { .. } | LightKind::Ring { .. }) && !lamp_lights.contains(&l.id))
            .map(|l| (l.id.clone(), l.color))
            .collect();
        if !candidates.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(t("stage.lamp_add"));
                for (id, color) in candidates {
                    if ui.small_button(&id).clicked() {
                        state.solids.extend(tessera_stage::lamp_solids(&id, color, None));
                        changed = true;
                    }
                }
            });
        }
    });
    changed
}

fn solid_key(shape: SolidShape) -> &'static str {
    match shape {
        SolidShape::Box => "box",
        SolidShape::Cylinder => "cylinder",
        SolidShape::Cone => "cone",
        SolidShape::Torus => "torus",
        SolidShape::Sphere => "sphere",
    }
}

const LIGHT_TYPES: [&str; 7] = ["directional", "point", "spot", "hemisphere", "ambient", "area", "ring"];

fn rgb_button(ui: &mut egui::Ui, color: &mut u32) -> bool {
    let mut c = to_rgb(*color);
    let changed = ui.color_edit_button_srgb(&mut c).changed();
    if changed {
        *color = from_rgb(c);
    }
    changed
}

fn vec3_row(ui: &mut egui::Ui, label: &str, v: &mut [f64; 3]) -> bool {
    ui.label(label);
    crate::widgets::vec3_row(ui, v, 0.05)
}

/// A position (x y z): the same, with the target button to put it where a click in the scene lands. `field` names it for the pick.
fn position_row(ui: &mut egui::Ui, field: String, label: &str, v: &mut [f64; 3], space: tessera_stage::Space) -> bool {
    crate::widgets::vec3_pick(ui, &field, label, v, 0.05, |w, ctx| crate::light_gizmos::from_world(w, space, ctx))
}

/// The most lights a scene holds.
const MAX_LIGHTS: usize = 8;

/// The sets of lights offered as tiles, and the studio ones under the third.
const SETUPS: [(&str, &str); 4] = [("default", "stage.setup.default"), ("sun", "stage.setup.sun"), ("studio", "stage.setup.studio"), ("none", "stage.setup.none")];
const STUDIOS: [(&str, &str); 4] = [("studio", "stage.setup.soft"), ("studio-hard", "stage.setup.hard"), ("studio-contrast", "stage.setup.contrast"), ("studio-catalog", "stage.setup.catalog")];

/// The set the lights are exactly, if they still are one.
fn setup_of(lights: &[LightSpec]) -> Option<&'static str> {
    LIGHTING_PRESETS.into_iter().find(|n| lighting_preset(n, 0.15, 2.5).is_some_and(|l| l == lights))
}

/// A new id for a light of this type, unused in the list.
fn free_id(lights: &[LightSpec], name: &str) -> String {
    (1..).map(|n| format!("{name}{n}")).find(|id| lights.iter().all(|l| &l.id != id)).unwrap_or_default()
}

/// `Spot 2`: the type and the rank among the lights of that type.
fn light_name(lights: &[LightSpec], i: usize) -> String {
    let kind = lights[i].type_name();
    let rank = lights[..=i].iter().filter(|l| l.type_name() == kind).count();
    format!("{} {rank}", t(&format!("stage.light.{kind}")))
}

fn tiles(ui: &mut egui::Ui, choices: &[(&str, &str)], on: impl Fn(&str) -> bool, height: f32) -> Option<&'static str> {
    let st = crate::dock::CardStyle::of(ui.visuals());
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let w = (ui.available_width().min(296.0) - 4.0 * (choices.len() - 1) as f32) / choices.len() as f32;
        for (name, key) in choices {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, height), egui::Sense::click());
            let chosen = on(name);
            let p = ui.painter();
            p.rect_filled(rect, 6.0, if chosen { st.active.gamma_multiply(0.18) } else { st.header });
            if chosen || resp.hovered() {
                p.rect_stroke(rect, 6.0, egui::Stroke::new(1.0, if chosen { st.active } else { st.grip }), egui::StrokeKind::Inside);
            }
            p.text(rect.center(), egui::Align2::CENTER_CENTER, t(key), egui::FontId::proportional(10.5), if chosen { st.active } else { st.title });
            if resp.clicked() {
                picked = LIGHTING_PRESETS.into_iter().find(|p| p == name);
            }
        }
    });
    picked
}

/// A line of the list: colour, name, intensity gauge and value, switch. True when it was clicked; the switch changes `l`.
fn light_row(ui: &mut egui::Ui, l: &mut LightSpec, name: &str, chosen: bool, changed: &mut bool) -> bool {
    let st = crate::dock::CardStyle::of(ui.visuals());
    let width = ui.available_width().min(296.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 30.0), egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 6.0, if chosen { st.active.gamma_multiply(0.18) } else { st.header });
    if chosen {
        p.rect_stroke(rect, 6.0, egui::Stroke::new(1.0, st.active), egui::StrokeKind::Inside);
    }
    let c = to_rgb(l.color);
    p.circle_filled(egui::pos2(rect.left() + 14.0, rect.center().y), 6.0, egui::Color32::from_rgb(c[0], c[1], c[2]));
    let text = if l.enabled { st.title } else { st.grip };
    p.with_clip_rect(egui::Rect::from_min_max(rect.min, egui::pos2(rect.left() + 112.0, rect.bottom()))).text(egui::pos2(rect.left() + 28.0, rect.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(12.0), text);
    let gauge = egui::Rect::from_min_max(egui::pos2(rect.left() + 120.0, rect.center().y - 3.0), egui::pos2(rect.right() - 76.0, rect.center().y + 3.0));
    p.rect_filled(gauge, 3.0, ui.visuals().extreme_bg_color);
    let part = (l.intensity / 8.0).clamp(0.0, 1.0) as f32;
    p.rect_filled(egui::Rect::from_min_size(gauge.min, egui::vec2(gauge.width() * part, gauge.height())), 3.0, if l.enabled { st.active } else { st.grip });
    p.text(egui::pos2(rect.right() - 44.0, rect.center().y), egui::Align2::RIGHT_CENTER, format!("{:.1}", l.intensity), egui::FontId::proportional(11.0), text);
    let at = egui::Rect::from_min_size(egui::pos2(rect.right() - 36.0, rect.center().y - 8.0), egui::vec2(30.0, 16.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(at).id_salt(("light_on", &l.id)));
    *changed |= crate::widgets::switch(&mut child, &mut l.enabled);
    resp.clicked()
}

/// The lights: the sets, the list, then the settings of the chosen one. True when anything changed.
fn light_editor(ui: &mut egui::Ui, lights: &mut Vec<LightSpec>, picked: Option<usize>) -> bool {
    let mut changed = false;
    // the chosen line, and the marker last seen selected: a new marker takes the choice
    let memory = egui::Id::NULL.with("light_choice");
    let (mut chosen, seen): (String, Option<usize>) = ui.data(|d| d.get_temp(memory)).unwrap_or_default();
    if picked != seen {
        if let Some(l) = picked.and_then(|i| lights.get(i)) {
            chosen = l.id.clone();
        }
    }
    let current = setup_of(lights);
    crate::widgets::caption(ui, &t("stage.light_setup"));
    let studio = current.is_some_and(|c| c.starts_with("studio"));
    let mut apply = tiles(ui, &SETUPS, |n| current == Some(n) || (n == "studio" && studio), 36.0);
    if studio {
        apply = tiles(ui, &STUDIOS, |n| current == Some(n), 22.0).or(apply);
    }
    if let Some(l) = apply.and_then(|n| lighting_preset(n, 0.15, 2.5)) {
        *lights = l;
        changed = true;
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        crate::widgets::caption(ui, &ta("stage.light_count", &[&lights.len().to_string(), &MAX_LIGHTS.to_string()]));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_enabled_ui(lights.len() < MAX_LIGHTS, |ui| {
                ui.menu_button("+", |ui| {
                    for name in LIGHT_TYPES {
                        if ui.button(t(&format!("stage.light.{name}"))).clicked() {
                            let id = free_id(lights, name);
                            if let Some(mut l) = LightSpec::default_of(&id, name) {
                                l.cast_shadow = false;
                                lights.push(l);
                                chosen = id;
                                changed = true;
                            }
                            ui.close();
                        }
                    }
                });
            });
        });
    });
    if !lights.iter().any(|l| l.id == chosen) {
        chosen = lights.first().map(|l| l.id.clone()).unwrap_or_default();
    }
    for i in 0..lights.len() {
        let name = light_name(lights, i);
        let on = lights[i].id == chosen;
        if light_row(ui, &mut lights[i], &name, on, &mut changed) {
            chosen = lights[i].id.clone();
        }
    }
    if let Some(i) = lights.iter().position(|l| l.id == chosen) {
        ui.separator();
        let name = light_name(lights, i);
        let (mut remove, mut duplicate) = (false, false);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(name).strong().color(crate::dock::CardStyle::of(ui.visuals()).active));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                remove = ui.button(t("stage.light_remove")).clicked();
                duplicate = ui.add_enabled(lights.len() < MAX_LIGHTS, egui::Button::new(t("stage.light_duplicate"))).clicked();
            });
        });
        changed |= light_settings(ui, &mut lights[i]);
        if duplicate {
            let mut copy = lights[i].clone();
            copy.id = free_id(lights, copy.type_name());
            chosen = copy.id.clone();
            lights.insert(i + 1, copy);
            changed = true;
        }
        if remove {
            lights.remove(i);
            changed = true;
        }
    }
    ui.data_mut(|d| d.insert_temp(memory, (chosen, picked)));
    changed
}

/// The settings of one light.
fn light_settings(ui: &mut egui::Ui, l: &mut LightSpec) -> bool {
    let mut changed = color_row(ui, "stage.color", &mut l.color);
    changed |= crate::widgets::labeled_slider(ui, &t("stage.intensity"), egui::Slider::new(&mut l.intensity, 0.0..=8.0)).changed();
    let (lid, lspace) = (l.id.clone(), l.space);
    match &mut l.kind {
        LightKind::Directional { azimuth, elevation } => {
            changed |= crate::widgets::labeled_slider(ui, &t("stage.azimuth"), egui::Slider::new(azimuth, -180.0..=180.0).suffix("°")).changed();
            changed |= crate::widgets::labeled_slider(ui, &t("stage.elevation"), egui::Slider::new(elevation, -10.0..=90.0).suffix("°")).changed();
            changed |= crate::widgets::switch_row(ui, &t("stage.shadows"), &mut l.cast_shadow);
        }
        LightKind::Hemisphere { ground_color } => {
            changed |= color_row(ui, "stage.ambient_ground", ground_color);
        }
        LightKind::Ambient => {}
        LightKind::Point { position } => {
            changed |= position_row(ui, format!("light/{lid}/position"), &t("stage.position"), position, lspace);
        }
        LightKind::Spot { position, target, angle, penumbra } => {
            changed |= position_row(ui, format!("light/{lid}/position"), &t("stage.position"), position, lspace);
            changed |= position_row(ui, format!("light/{lid}/target"), &t("stage.target"), target, lspace);
            changed |= crate::widgets::labeled_slider(ui, &t("stage.cone"), egui::Slider::new(angle, 1.0..=89.0).suffix("°")).changed();
            changed |= crate::widgets::labeled_slider(ui, &t("stage.penumbra"), egui::Slider::new(penumbra, 0.0..=1.0)).changed();
        }
        LightKind::Ring { position, target, radius } => {
            changed |= position_row(ui, format!("light/{lid}/position"), &t("stage.position"), position, lspace);
            changed |= position_row(ui, format!("light/{lid}/target"), &t("stage.target"), target, lspace);
            changed |= crate::widgets::labeled_slider(ui, &t("stage.ring_radius"), egui::Slider::new(radius, 0.05..=3.0)).changed();
        }
        LightKind::Area { position, target, width, height } => {
            changed |= position_row(ui, format!("light/{lid}/position"), &t("stage.position"), position, lspace);
            changed |= position_row(ui, format!("light/{lid}/target"), &t("stage.target"), target, lspace);
            changed |= crate::widgets::labeled_slider(ui, &t("stage.width"), egui::Slider::new(width, 0.1..=10.0)).changed();
            changed |= crate::widgets::labeled_slider(ui, &t("stage.height"), egui::Slider::new(height, 0.1..=10.0)).changed();
        }
    }
    ui.weak(t(if l.space == tessera_stage::Space::World { "stage.space_world" } else { "stage.space_model" }));
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::Screen;
    use crate::widgets::sentence;

    fn label(key: &str) -> String {
        sentence(&t(key))
    }

    fn open(preset: &str) -> (Screen, StageUi) {
        let mut s = StageUi::default();
        assert!(s.use_preset(preset), "{preset}");
        s.enabled = true;
        s.changed = false;
        // tall enough for the longest tab
        (Screen::new(340.0, 6000.0), s)
    }

    #[test]
    fn looking_at_any_tab_of_any_preset_changes_nothing() {
        for preset in PRESET_NAMES {
            let (mut screen, mut s) = open(preset);
            let before = s.state.clone();
            screen.show(|ui| show(&mut s, ui));
            for tab in TABS {
                if screen.sees(&t(tab)) {
                    screen.click(&t(tab), |ui| show(&mut s, ui));
                    screen.show(|ui| show(&mut s, ui));
                }
                assert!(!s.changed, "{preset} / {tab}");
                assert_eq!(s.state, before, "{preset} / {tab}");
            }
        }
    }

    #[test]
    fn the_first_switch_turns_the_setting_off_and_hides_the_rest() {
        let (mut screen, mut s) = open("studio");
        screen.show(|ui| show(&mut s, ui));
        screen.click_switch(&label("stage.enable"), |ui| show(&mut s, ui));
        assert!(!s.enabled && s.changed);
        screen.show(|ui| show(&mut s, ui));
        assert!(!screen.sees(&t("stage.tab_render")), "{:?}", screen.written());
    }

    #[test]
    fn the_render_tab_holds_the_smooth_normals_switch() {
        let (mut screen, mut s) = open("studio");
        screen.show(|ui| show(&mut s, ui));
        screen.click(&t("stage.tab_render"), |ui| show(&mut s, ui));
        screen.show(|ui| show(&mut s, ui));
        assert!(!s.changed, "choosing a tab is not a change of the scene");
        let smooth = s.state.smooth_normals;
        screen.click_switch(&label("stage.smooth"), |ui| show(&mut s, ui));
        assert_eq!(s.state.smooth_normals, !smooth);
        assert!(s.changed);
    }

    #[test]
    fn a_name_of_a_scene_is_translated_and_another_is_left_as_it_is() {
        // the tests run in English, the language the scenes are written in
        assert_eq!(decor("Scene sun"), t("decor.scene_sun"));
        assert_eq!(decor("My own setting"), "My own setting");
    }

    #[test]
    fn the_lights_are_named_by_type_and_a_set_is_recognised() {
        let mut lights = lighting_preset("studio", 0.15, 2.5).unwrap();
        assert_eq!(setup_of(&lights), Some("studio"));
        let spot = |id: &str| LightSpec::default_of(id, "spot").unwrap();
        let two = [spot("a"), spot("b")];
        assert!(light_name(&two, 0).ends_with(" 1") && light_name(&two, 1).ends_with(" 2"));
        assert_eq!(free_id(&[spot("spot1")], "spot"), "spot2");
        lights.push(spot("extra"));
        assert_eq!(setup_of(&lights), None);
    }

    #[test]
    fn the_light_panel_changes_nothing_by_being_shown() {
        for preset in PRESET_NAMES {
            let (mut screen, mut s) = open(preset);
            let before = s.state.clone();
            screen.show(|ui| show_lights(&mut s, ui, None));
            assert!(!s.changed, "{preset}");
            assert_eq!(s.state, before, "{preset}");
        }
    }
}
