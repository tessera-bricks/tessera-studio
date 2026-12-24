//! The panels of the Viewer that describe the model: its figures, its tree and its parts.

use crate::i18n::{t, tn};
use crate::tree::TreeState;
use crate::ui::ModelInfo;

/// The Model panel of the Viewer: what the model is made of, in four tiles, and how it is drawn.
pub fn model(ui: &mut egui::Ui, info: &ModelInfo, tl: &mut tessera_player::timeline::TimelineState) {
    let counts = [info.instances, info.parts.len(), info.groups, info.step_count as usize];
    let m = &mut tl.extras.model;
    tl.dirty |= model_card(ui, counts, &mut m.look, &mut m.edges, &mut m.conditional, None);
}

/// The Model panel: what the model is made of, in four tiles (parts, references, groups, steps), then how it is drawn
/// (`look`, `edges` and `conditional` are the values of `model/look|edges|conditional`). Returns whether a setting changed.
/// The Viewer and the model editor share it.
pub fn model_card(ui: &mut egui::Ui, counts: [usize; 4], look: &mut f64, edges: &mut f64, conditional: &mut f64, placement: Option<&mut crate::placement_overlay::PlacementUi>) -> bool {
    let tiles = [(counts[0], "tab.parts"), (counts[1], "view.references"), (counts[2], "view.groups"), (counts[3], "view.steps")];
    let width = ui.available_width().min(296.0);
    ui.set_max_width(width);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let size = egui::vec2((width - 15.0) / 4.0, 56.0);
        for (value, key) in tiles {
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, 6.0, ui.visuals().extreme_bg_color);
            p.text(egui::pos2(rect.center().x, rect.top() + 21.0), egui::Align2::CENTER_CENTER, value.to_string(), egui::FontId::proportional(15.0), ui.visuals().strong_text_color());
            p.text(egui::pos2(rect.center().x, rect.bottom() - 13.0), egui::Align2::CENTER_CENTER, t(key).to_lowercase(), egui::FontId::proportional(10.0), ui.visuals().weak_text_color());
        }
    });
    let changed = view_box(ui, look, edges, conditional);
    if let Some(p) = placement {
        placement_box(ui, p);
    }
    changed
}

/// The model editor's floor: the grid, the bounding box and the unit of its dimensions.
fn placement_box(ui: &mut egui::Ui, p: &mut crate::placement_overlay::PlacementUi) {
    use crate::placement_overlay::DimUnit;
    use crate::widgets::{caption, segmented, switch_row};
    switch_row(ui, &t("view.grid"), &mut p.grid);
    switch_row(ui, &t("view.footprint"), &mut p.footprint);
    ui.add_space(8.0);
    caption(ui, &t("view.dim_unit"));
    let labels: Vec<String> = DimUnit::ALL.iter().map(|u| u.label()).collect();
    let choices: Vec<(&str, bool)> = labels.iter().map(|l| (l.as_str(), true)).collect();
    let current = DimUnit::ALL.iter().position(|u| *u == p.unit).unwrap_or(0);
    if let Some(i) = segmented(ui, &choices, current) {
        p.unit = DimUnit::ALL[i];
    }
}

/// The colour of the clay look (0xRRGGBB): the one in the preferences the first time, then the one chosen.
pub fn clay_color(ctx: &egui::Context) -> u32 {
    let id = egui::Id::NULL.with("clay_color");
    if let Some(c) = ctx.data(|d| d.get_temp::<u32>(id)) {
        return c;
    }
    let c = crate::config::Settings::load().clay_color.unwrap_or(tessera_render::DEFAULT_CLAY);
    ctx.data_mut(|d| d.insert_temp(id, c));
    c
}

/// Chooses the colour of the clay look, for every view, and keeps it in the preferences.
pub fn set_clay_color(ctx: &egui::Context, rgb: u32) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("clay_color"), rgb));
    let mut settings = crate::config::Settings::load();
    settings.clay_color = (rgb != tessera_render::DEFAULT_CLAY).then_some(rgb);
    let _ = settings.save();
}

/// How the model is drawn: its surfaces (colour, clay, BFC, facets) and whether its edge lines and
/// conditional lines show. All three are properties of the model (`model/look|edges|conditional`),
/// so the timeline can switch them.
fn view_box(ui: &mut egui::Ui, look: &mut f64, edges: &mut f64, conditional: &mut f64) -> bool {
    use crate::widgets::{caption, switch_row};
    ui.add_space(8.0);
    caption(ui, &t("look.title"));
    let count = tessera_timeline::PropKind::options("model/look").unwrap_or(0);
    let labels: Vec<String> = (0..count).filter_map(|i| crate::assembly_panel::choice_label("model/look", i)).collect();
    let choices: Vec<(&str, bool)> = labels.iter().map(|l| (l.as_str(), true)).collect();
    let current = look.round().clamp(0.0, count.saturating_sub(1) as f64) as usize;
    let mut changed = false;
    let tips: Vec<String> = ["look.color_tip", "look.clay_tip", "look.bfc_tip", "look.facets_tip"].iter().map(|k| t(k)).collect();
    let width = ui.available_width();
    if let Some(i) = crate::widgets::segmented_tips(ui, egui::vec2(width, 30.0), &choices, &tips, current) {
        *look = i as f64;
        changed = true;
    }
    // the colour of the clay, when that is the look
    if current == 1 {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(t("look.clay_color"));
            let mut rgb = clay_color(ui.ctx());
            let mut srgb = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.color_edit_button_srgb(&mut srgb).on_hover_text(t("look.clay_color_tip")).changed() {
                    rgb = u32::from(srgb[0]) << 16 | u32::from(srgb[1]) << 8 | u32::from(srgb[2]);
                    set_clay_color(ui.ctx(), rgb);
                }
                if rgb != tessera_render::DEFAULT_CLAY && ui.small_button(t("look.clay_reset")).clicked() {
                    set_clay_color(ui.ctx(), tessera_render::DEFAULT_CLAY);
                }
            });
        });
    }
    ui.add_space(4.0);
    for (value, key) in [(&mut *edges, "view.edges"), (&mut *conditional, "view.conditional")] {
        let mut on = *value >= 0.5;
        if switch_row(ui, &t(key), &mut on) {
            *value = if on { 1.0 } else { 0.0 };
            changed = true;
        }
    }
    changed
}

/// The pipette: a dropper at an angle, its bulb at the top.
fn pipette(p: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.5, color);
    p.line_segment([c + egui::vec2(-5.5, 5.5), c + egui::vec2(1.5, -1.5)], stroke);
    p.line_segment([c + egui::vec2(-1.0, -4.0), c + egui::vec2(4.0, 1.0)], stroke);
    p.line_segment([c + egui::vec2(1.5, -6.5), c + egui::vec2(6.5, -1.5)], egui::Stroke::new(2.4, color));
    p.circle_filled(c + egui::vec2(-6.0, 6.0), 1.2, color);
}

/// The tree of the model: search, pipette (a colour taken from a piece of the view), open or close
/// everything, the unofficial parts, the lines with their eye, and what to do with the selection.
pub fn tree(ui: &mut egui::Ui, info: &ModelInfo, state: &mut TreeState) {
    ui.horizontal(|ui| {
        let width = ui.available_width().min(296.0) - 3.0 * (26.0 + ui.spacing().item_spacing.x);
        ui.add(egui::TextEdit::singleline(&mut state.query).hint_text(t("tree.search")).desired_width(width - 8.0));
        if crate::widgets::icon_toggle(ui, 26.0, state.pipette, |p, c, color| pipette(p, c, color)).on_hover_text(t("tree.pipette")).clicked() {
            state.pipette = !state.pipette;
        }
        for (open, key) in [(false, "tree.collapse_all"), (true, "tree.expand_all")] {
            // two chevrons: towards each other to close, apart to open
            let resp = crate::widgets::icon_toggle(ui, 26.0, false, |p, c, color| {
                for side in [-1.0f32, 1.0] {
                    let tip = if open { side * 7.0 } else { side * 1.5 };
                    let base = if open { side * 3.0 } else { side * 5.5 };
                    let stroke = egui::Stroke::new(1.4, color);
                    p.line_segment([c + egui::vec2(-4.0, base), c + egui::vec2(0.0, tip)], stroke);
                    p.line_segment([c + egui::vec2(0.0, tip), c + egui::vec2(4.0, base)], stroke);
                }
            });
            if resp.on_hover_text(t(key)).clicked() {
                state.open_all(&info.nodes, open);
            }
        }
    });
    state.reveal_selection(&info.nodes);
    let view = crate::tree::view(info, state);
    // the colour filter, when there is one, and how many pieces the filter lets through
    if state.filtering() {
        ui.horizontal(|ui| {
            if let Some(code) = state.colour {
                let (rgb, name) = info.colors.get(&code).cloned().unwrap_or((0x808080, code.to_string()));
                let galley = ui.painter().layout_no_wrap(format!("{name} \u{d7}"), egui::FontId::proportional(12.0), ui.visuals().text_color());
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + 30.0, 22.0), egui::Sense::click());
                let amber = crate::tree::UNOFFICIAL_MARK;
                ui.painter().rect_stroke(rect, 11.0, egui::Stroke::new(1.0, amber), egui::StrokeKind::Inside);
                ui.painter().rect_filled(rect, 11.0, amber.gamma_multiply(if resp.hovered() { 0.22 } else { 0.1 }));
                let swatch = egui::Rect::from_center_size(egui::pos2(rect.left() + 13.0, rect.center().y), egui::Vec2::splat(10.0));
                ui.painter().rect_filled(swatch, 3.0, egui::Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8));
                ui.painter().galley(egui::pos2(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0), galley, ui.visuals().text_color());
                if resp.on_hover_text(t("tree.colour_clear")).clicked() {
                    state.set_colour(None);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.weak(tn("tree.parts", view.total, &[])));
        });
    }
    if info.unofficial_count > 0 && crate::tree::unofficial_band(ui, info.unofficial_count, &mut state.unofficial) {
        state.touch();
    }
    crate::tree::show(ui, info, &view, state, 420.0);
    // what to do with the selection, and the pieces out of the view
    let chosen = state.selected_count();
    if chosen > 0 {
        ui.horizontal(|ui| {
            ui.colored_label(crate::tree::UNOFFICIAL_MARK, tn("tree.chosen", chosen, &[]));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(t("tree.select_none")).clicked() {
                    state.clear_selection();
                }
                if ui.button(t("tree.hide")).clicked() {
                    state.hide_selected(info);
                }
                if ui.button(t("tree.isolate")).clicked() {
                    state.isolate(info);
                }
            });
        });
    } else if state.hidden.is_empty() {
        ui.weak(t("tree.hint"));
    }
    if !state.hidden.is_empty() {
        ui.horizontal(|ui| {
            ui.weak(tn("tree.hidden", state.hidden.len(), &[]));
            if ui.small_button(t("tree.show_all")).clicked() {
                state.show_all();
            }
        });
    }
}

/// What the Parts panel keeps: how it lists (rows or squares) and the small pictures of the parts.
#[derive(Default)]
pub struct PartsView {
    /// Large squares instead of rows.
    pub grid: bool,
    /// The picture of each part, drawn by the mode (a texture), by part.
    pub pictures: std::collections::HashMap<String, egui::TextureId>,
    /// The parts whose picture the panel showed or will show and does not have: the mode draws them.
    pub wanted: Vec<String>,
}

impl PartsView {
    fn picture(&mut self, part: &str) -> Option<egui::TextureId> {
        let found = self.pictures.get(part).copied();
        if found.is_none() && !self.wanted.iter().any(|w| w == part) {
            self.wanted.push(part.to_string());
        }
        found
    }
}

/// The comma-separated list of the parts shown: reference, description, count, origin.
pub fn parts_csv(info: &ModelInfo, filter: &str) -> String {
    let mut out = String::from("part,description,count,origin\n");
    for (part, n, _) in shown_parts(info, filter) {
        let desc = info.part_names.get(part).map_or("", String::as_str).replace('"', "\"\"");
        let origin = origin_of(info, part).0;
        out.push_str(&format!("{},\"{desc}\",{n},{origin}\n", part.trim_end_matches(".dat")));
    }
    out
}

fn shown_parts<'a>(info: &'a ModelInfo, filter: &str) -> Vec<(&'a String, usize, ())> {
    let wanted = filter.to_lowercase();
    info.parts
        .iter()
        .filter(|(p, _)| {
            wanted.is_empty() || p.to_lowercase().contains(&wanted) || info.part_names.get(p).is_some_and(|d| d.to_lowercase().contains(&wanted))
        })
        .map(|(p, n)| (p, *n, ()))
        .collect()
}

/// Where a part comes from: the name that goes in a file, the colour of its badge and its label.
fn origin_of(info: &ModelInfo, part: &str) -> (&'static str, egui::Color32, String) {
    if info.missing_parts.iter().any(|m| m.name == part) {
        ("missing", egui::Color32::from_rgb(0xE5, 0x57, 0x4F), t("parts.origin_missing"))
    } else if info.unofficial.contains(part) {
        ("unofficial", egui::Color32::from_rgb(0xFF, 0xB3, 0x00), t("parts.origin_unofficial"))
    } else {
        ("official", egui::Color32::from_rgb(0x4C, 0xAF, 0x7A), t("parts.origin_official"))
    }
}

fn badge(p: &egui::Painter, anchor_left_center: egui::Pos2, color: egui::Color32, label: String) {
    let galley = p.layout_no_wrap(label, egui::FontId::proportional(10.0), color);
    let rect = egui::Rect::from_min_size(egui::pos2(anchor_left_center.x, anchor_left_center.y - 8.0), egui::vec2(galley.size().x + 18.0, 16.0));
    p.rect_filled(rect, 8.0, color.gamma_multiply(0.18));
    p.circle_filled(rect.left_center() + egui::vec2(8.0, 0.0), 3.0, color);
    p.galley(egui::pos2(rect.left() + 14.0, rect.center().y - galley.size().y / 2.0), galley, color);
}

fn picture_box(p: &egui::Painter, rect: egui::Rect, texture: Option<egui::TextureId>) {
    p.rect_filled(rect, 6.0, egui::Color32::from_gray(0x4D));
    match texture {
        Some(id) => {
            p.image(id, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
        None => {
            p.circle_stroke(rect.center(), 6.0, egui::Stroke::new(1.5, egui::Color32::from_gray(0x80)));
        }
    }
}

/// The parts of the model, most used first, filtered by their reference or their description, as rows or squares.
pub fn parts(ui: &mut egui::Ui, info: &ModelInfo, filter: &mut String, view: &mut PartsView, export: &mut Option<bool>) {
    let amber = egui::Color32::from_rgb(0xFF, 0xB3, 0x00);
    let width = ui.available_width().min(312.0);
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(filter).hint_text(t("parts.filter")).desired_width(width - 40.0));
        // the view: a button with a menu
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 24.0), egui::Sense::click());
        ui.painter().rect_filled(rect, 6.0, if resp.hovered() { ui.visuals().widgets.hovered.bg_fill } else { ui.visuals().extreme_bg_color });
        let c = rect.center();
        let ink = ui.visuals().text_color();
        if view.grid {
            for (dx, dy) in [(-3.5, -3.5), (3.5, -3.5), (-3.5, 3.5), (3.5, 3.5)] {
                ui.painter().rect_filled(egui::Rect::from_center_size(c + egui::vec2(dx, dy), egui::vec2(5.0, 5.0)), 1.0, ink);
            }
        } else {
            for dy in [-4.0, 0.0, 4.0] {
                ui.painter().line_segment([c + egui::vec2(-6.0, dy), c + egui::vec2(6.0, dy)], egui::Stroke::new(1.6, ink));
            }
        }
        egui::Popup::menu(&resp).show(|ui| {
            if ui.selectable_label(!view.grid, t("parts.view_list")).clicked() {
                view.grid = false;
                ui.close();
            }
            if ui.selectable_label(view.grid, t("parts.view_grid")).clicked() {
                view.grid = true;
                ui.close();
            }
        });
        resp.on_hover_text(t("parts.view"));
    });
    let shown = shown_parts(info, filter);
    let pieces: usize = shown.iter().map(|p| p.1).sum();
    ui.horizontal(|ui| {
        ui.weak(format!("{} \u{b7} {pieces} {}", tn("view.references_count", shown.len(), &[]), t("tab.parts").to_lowercase()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let resp = ui.button(t("parts.export"));
            egui::Popup::menu(&resp).show(|ui| {
                if ui.button(t("parts.export_copy")).clicked() {
                    *export = Some(false);
                    ui.close();
                }
                if ui.button(t("parts.export_save")).clicked() {
                    *export = Some(true);
                    ui.close();
                }
            });
        });
    });
    let weak = ui.visuals().weak_text_color();
    let strong = ui.visuals().strong_text_color();
    if view.grid {
        let gap = 6.0;
        let cols = 2usize;
        let cell_w = (width - gap * (cols as f32 - 1.0)) / cols as f32;
        let cell_h = 112.0;
        let rows = shown.len().div_ceil(cols);
        egui::ScrollArea::vertical().id_salt("model_parts_grid").max_height(460.0).auto_shrink([false, true]).show_rows(ui, cell_h + gap, rows, |ui, range| {
            for r in range {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (part, n, _) in shown.iter().skip(r * cols).take(cols) {
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(cell_w, cell_h), egui::Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(rect, 8.0, ui.visuals().extreme_bg_color);
                        if resp.hovered() {
                            p.rect_stroke(rect, 8.0, egui::Stroke::new(1.0, amber), egui::StrokeKind::Inside);
                        }
                        let pic = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 40.0), egui::vec2(56.0, 56.0));
                        picture_box(p, pic, view.picture(part));
                        p.text(rect.right_top() + egui::vec2(-8.0, 8.0), egui::Align2::RIGHT_TOP, format!("\u{d7}{n}"), egui::FontId::proportional(10.5), weak);
                        p.text(egui::pos2(rect.center().x, rect.bottom() - 28.0), egui::Align2::CENTER_CENTER, part.trim_end_matches(".dat"), egui::FontId::proportional(12.0), strong);
                        let (_, color, label) = origin_of(info, part);
                        let galley_w = p.layout_no_wrap(label.clone(), egui::FontId::proportional(10.0), color).size().x + 18.0;
                        badge(p, egui::pos2(rect.center().x - galley_w / 2.0, rect.bottom() - 11.0), color, label);
                        if let Some(d) = info.part_names.get(*part) {
                            resp.on_hover_text(d);
                        }
                    }
                });
            }
        });
    } else {
        let row_h = 56.0;
        egui::ScrollArea::vertical().id_salt("model_parts").max_height(460.0).auto_shrink([false, true]).show_rows(ui, row_h + 4.0, shown.len(), |ui, rows| {
            for (part, n, _) in &shown[rows] {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, row_h), egui::Sense::hover());
                let p = ui.painter();
                p.rect_filled(rect, 8.0, ui.visuals().extreme_bg_color);
                if resp.hovered() {
                    p.rect_stroke(rect, 8.0, egui::Stroke::new(1.0, amber), egui::StrokeKind::Inside);
                }
                picture_box(p, egui::Rect::from_min_size(rect.left_top() + egui::vec2(6.0, 6.0), egui::vec2(44.0, 44.0)), view.picture(part));
                p.text(rect.left_top() + egui::vec2(58.0, 8.0), egui::Align2::LEFT_TOP, part.trim_end_matches(".dat"), egui::FontId::proportional(13.0), strong);
                let full = info.part_names.get(*part).map_or("", String::as_str);
                let mut desc: String = full.chars().take(36).collect();
                if desc.chars().count() < full.chars().count() {
                    desc.push('\u{2026}');
                }
                p.text(rect.left_top() + egui::vec2(58.0, 25.0), egui::Align2::LEFT_TOP, desc, egui::FontId::proportional(10.5), weak);
                p.text(rect.right_top() + egui::vec2(-8.0, 8.0), egui::Align2::RIGHT_TOP, format!("\u{d7}{n}"), egui::FontId::proportional(13.0), strong);
                let (_, color, label) = origin_of(info, part);
                badge(p, rect.left_bottom() + egui::vec2(58.0, -10.0), color, label);
                if let Some(d) = info.part_names.get(*part) {
                    resp.on_hover_text(d);
                }
            }
        });
    }
}
