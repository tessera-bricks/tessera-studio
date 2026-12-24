//! The compositions (multi-camera pictures) in the studio: the "Composition" panel, and the handles of
//! the selected layer over the 3D view. The data is `tessera_stage::Composition`; the picture itself is
//! drawn by `tessera_player::compose`.

use crate::i18n::{t, ta};
use crate::shots::ShotUi;
use crate::theme::ACCENT;
use crate::widgets::{CARD_HEAD, FIELD, MUTED, ON_ACCENT, TEXT, TEXT2};
use crate::timeline_ui::TimelineUi;
use crate::widgets;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use tessera_stage::{next_composition_id, CameraSource, Cell, Composition, Framing, LayoutPreset, MaskImage, ModelContext, Shape, ShotCamera, BUILTIN_MASKS};
#[cfg(not(target_arch = "wasm32"))]
use tessera_stage::MASK_MAX;

use crate::stage_panel::StageUi;

/// Makes a composition showing the scene's cameras and looks at it.
pub fn new_composition(stage: &mut StageUi, shots: &mut ShotUi) {
    let list = &mut stage.state.compositions;
    let id = next_composition_id(list);
    let name = ta("compose.default_name", &[id.trim_start_matches("comp")]);
    // the selected camera first, then the others
    let mut cameras: Vec<String> = shots.cameras.iter().map(|c| c.id.clone()).collect();
    if let Some(i) = shots.selected.filter(|i| *i < cameras.len()) {
        cameras.rotate_left(i);
    }
    let mut c = Composition::new(&id, &name, LayoutPreset::Diagonal, &cameras);
    name_layers(&mut c.cells);
    shots.selected_layer = c.cells.last().map(|c| c.id.clone());
    list.push(c);
    shots.look_composition(Some(&id));
}

fn name_layers(cells: &mut [Cell]) {
    for (i, c) in cells.iter_mut().enumerate() {
        c.name = ta("compose.layer_name", &[&(i + 1).to_string()]);
    }
}

fn source_name(source: &CameraSource, cameras: &[ShotCamera]) -> String {
    match source {
        CameraSource::View => t("compose.view"),
        CameraSource::Shot(id) => cameras.iter().find(|c| c.id == *id).map_or_else(|| t("compose.missing"), |c| c.name.clone()),
    }
}

fn preset_icon(p: &egui::Painter, r: Rect, preset: LayoutPreset, color: Color32) {
    let s = Stroke::new(1.4, color);
    let at = |x: f32, y: f32| Pos2::new(r.left() + r.width() * x, r.top() + r.height() * y);
    p.rect_stroke(r, 2.0, s, egui::StrokeKind::Middle);
    let line = |a: (f32, f32), b: (f32, f32)| {
        p.line_segment([at(a.0, a.1), at(b.0, b.1)], s);
    };
    match preset {
        LayoutPreset::SideBySide => line((0.5, 0.0), (0.5, 1.0)),
        LayoutPreset::Stacked => line((0.0, 0.5), (1.0, 0.5)),
        LayoutPreset::Diagonal => line((0.68, 0.0), (0.32, 1.0)),
        LayoutPreset::Slices => {
            for x in [0.34, 0.59, 0.84] {
                line((x, 0.0), (x - 0.16, 1.0));
            }
        }
        LayoutPreset::PictureInPicture => {
            p.rect_stroke(Rect::from_min_max(at(0.52, 0.48), at(0.9, 0.86)), 1.0, s, egui::StrokeKind::Middle);
        }
        LayoutPreset::Grid => {
            line((0.5, 0.0), (0.5, 1.0));
            line((0.0, 0.5), (1.0, 0.5));
        }
    }
}

fn color_row(ui: &mut egui::Ui, label: &str, color: &mut u32) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).color(TEXT2));
        let mut rgb = [(*color >> 16) as u8, (*color >> 8) as u8, *color as u8];
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                *color = u32::from(rgb[0]) << 16 | u32::from(rgb[1]) << 8 | u32::from(rgb[2]);
            }
        });
    });
}

fn percent_slider(ui: &mut egui::Ui, label: &str, v: &mut f64) {
    widgets::labeled_slider(ui, label, egui::Slider::new(v, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)).custom_parser(|s| s.trim().trim_end_matches('%').trim().replace(',', ".").parse::<f64>().ok().map(|v| v / 100.0)));
}

/// A line of the list of compositions. True when clicked; `delete` when its cross is.
fn composition_row(ui: &mut egui::Ui, c: &Composition, on: bool, delete: &mut bool) -> bool {
    let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
    let p = ui.painter().clone();
    p.rect(r, 7.0, if on { Color32::from_rgb(0x3A, 0x2F, 0x10) } else { CARD_HEAD }, Stroke::new(1.0, if on { ACCENT } else { CARD_HEAD }), egui::StrokeKind::Inside);
    let dot = Pos2::new(r.left() + 14.0, r.center().y);
    p.circle_stroke(dot, 5.0, Stroke::new(1.3, if on { ACCENT } else { MUTED }));
    if on {
        p.circle_filled(dot, 2.2, ACCENT);
    }
    p.with_clip_rect(Rect::from_min_max(r.min, Pos2::new(r.right() - 100.0, r.bottom()))).text(Pos2::new(r.left() + 28.0, r.center().y), Align2::LEFT_CENTER, &c.name, FontId::proportional(12.0), TEXT);
    p.text(Pos2::new(r.right() - 30.0, r.center().y), Align2::RIGHT_CENTER, ta("compose.layer_count", &[&c.cells.len().to_string()]), FontId::proportional(10.0), MUTED);
    let close = Rect::from_center_size(Pos2::new(r.right() - 13.0, r.center().y), Vec2::new(20.0, 22.0));
    let x = ui.interact(close, ui.scope_id().with(("delete_composition", &c.id)), Sense::click()).on_hover_text(t("shots.delete"));
    p.text(close.center(), Align2::CENTER_CENTER, "\u{d7}", FontId::proportional(15.0), if x.hovered() { TEXT } else { MUTED });
    *delete = x.clicked();
    response.clicked()
}

/// The arrangements as named pictures, two by two. Returns the one clicked.
fn preset_tiles(ui: &mut egui::Ui) -> Option<LayoutPreset> {
    let mut picked = None;
    let w = (ui.available_width() - 6.0) / 2.0;
    let sample = ["a".to_string(), "b".to_string(), "c".to_string(), "d".to_string()];
    for pair in LayoutPreset::ALL.chunks(2) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for &preset in pair {
                let (r, response) = ui.allocate_exact_size(Vec2::new(w, 66.0), Sense::click());
                ui.painter().rect_filled(r, 7.0, if response.hovered() { CARD_HEAD } else { FIELD });
                let picture = Rect::from_min_max(r.min + Vec2::new(6.0, 6.0), Pos2::new(r.right() - 6.0, r.bottom() - 22.0));
                preset_icon(ui.painter(), picture, preset, if response.hovered() { ACCENT } else { TEXT2 });
                let y = r.bottom() - 11.0;
                ui.painter().with_clip_rect(Rect::from_min_max(r.min, Pos2::new(r.right() - 18.0, r.bottom()))).text(Pos2::new(r.left() + 6.0, y), Align2::LEFT_CENTER, t(&format!("compose.preset.{}", preset.name())), FontId::proportional(10.5), TEXT);
                ui.painter().text(Pos2::new(r.right() - 6.0, y), Align2::RIGHT_CENTER, preset.cells(&sample).len().to_string(), FontId::proportional(10.0), MUTED);
                if response.clicked() {
                    picked = Some(preset);
                }
            }
        });
    }
    picked
}

/// The corners of the layer in the frame: drag a point.
fn corner_map(ui: &mut egui::Ui, cell: &mut Cell) {
    let width = ui.available_width() - 16.0;
    let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), width * 9.0 / 16.0 + 16.0), Sense::hover());
    let frame = Rect::from_center_size(area.center(), Vec2::new(width, width * 9.0 / 16.0));
    let at = |c: [f64; 2]| Pos2::new(frame.left() + frame.width() * c[0] as f32, frame.top() + frame.height() * c[1] as f32);
    ui.painter().rect_filled(frame, 4.0, FIELD);
    let points: Vec<Pos2> = cell.corners.iter().map(|&c| at(c)).collect();
    ui.painter().add(egui::Shape::convex_polygon(points.clone(), ACCENT.gamma_multiply(0.3), Stroke::new(1.2, ACCENT)));
    for (k, point) in points.into_iter().enumerate() {
        let grab = ui.interact(Rect::from_center_size(point, Vec2::splat(14.0)), ui.scope_id().with(("corner_map", k)), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
        ui.painter().circle_filled(point, if grab.hovered() || grab.dragged() { 5.5 } else { 4.0 }, ACCENT);
        if grab.dragged() {
            if let Some(pos) = ui.ctx().pointer_interact_pos() {
                let v = (pos - frame.min) / frame.size();
                cell.move_corner(k, [f64::from(v.x.clamp(0.0, 1.0)), f64::from(v.y.clamp(0.0, 1.0))]);
            }
        }
    }
}

/// The "Composition" panel: the compositions, then the arrangements, the layers and the chosen layer.
pub fn show(stage: &mut StageUi, shots: &mut ShotUi, timeline: &mut TimelineUi, ui: &mut egui::Ui) {
    ui.set_max_width(ui.available_width().min(296.0));
    let width = ui.available_width();
    if stage.state.compositions.is_empty() {
        ui.weak(t("compose.none"));
        if widgets::primary_button(ui, &t("compose.new"), width) {
            new_composition(stage, shots);
        }
        return;
    }
    // the composition edited: the one looked at, else the one chosen, else the first
    let list = &stage.state.compositions;
    let index = shots.looking_comp.as_ref().or(shots.selected_comp.as_ref()).and_then(|id| list.iter().position(|c| c.id == *id)).unwrap_or(0);
    let id = list[index].id.clone();
    shots.selected_comp = Some(id.clone());
    let (mut add, mut look, mut gone) = (false, None, None);
    ui.horizontal(|ui| {
        widgets::caption(ui, &t("compose.list"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| add = ui.button("+").on_hover_text(t("compose.new")).clicked());
    });
    for (i, c) in list.iter().enumerate() {
        let mut delete = false;
        // choosing a composition looks at it
        if composition_row(ui, c, c.id == id, &mut delete) {
            look = Some(c.id.clone());
        }
        if delete {
            gone = Some(i);
        }
    }
    if add {
        new_composition(stage, shots);
        return;
    }
    if let Some(i) = gone {
        let removed = stage.state.compositions.remove(i).id;
        if shots.looking_comp.as_deref() == Some(removed.as_str()) {
            shots.looking_comp = None;
        }
        if shots.selected_comp.as_deref() == Some(removed.as_str()) {
            shots.selected_comp = None;
        }
        return;
    }
    if let Some(c) = look {
        shots.selected_comp = Some(c.clone());
        shots.look_composition(Some(&c));
        return;
    }
    let cameras = shots.cameras.clone();
    let mut selected = shots.selected_layer.clone();
    let mut add_key = false;
    let comp = &mut stage.state.compositions[index];
    let renaming = egui::Id::NULL.with(("composition_rename", &comp.id));
    let editing = ui.data(|d| d.get_temp::<bool>(renaming)).unwrap_or(false);
    ui.horizontal(|ui| {
        if editing {
            let field = widgets::text_field(ui, &mut comp.name);
            if field.lost_focus() {
                ui.data_mut(|d| d.insert_temp(renaming, false));
            } else {
                field.request_focus();
            }
        } else {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(t("shots.rename")).clicked() {
                    ui.data_mut(|d| d.insert_temp(renaming, true));
                }
            });
        }
    });

    // the starting arrangements; replacing layers that exist is asked first
    let asked = egui::Id::NULL.with("composition_replace");
    crate::stage_panel::group(ui, "comp_model", &t("compose.presets"), true, None, |ui| {
        let mut apply = None;
        if let Some(p) = preset_tiles(ui) {
            if comp.cells.is_empty() {
                apply = Some(p);
            } else {
                ui.data_mut(|d| d.insert_temp(asked, p.name().to_string()));
            }
        }
        if let Some(name) = ui.data(|d| d.get_temp::<String>(asked)) {
            ui.label(egui::RichText::new(t("compose.replace_ask")).strong());
            ui.weak(t("compose.replace_lost"));
            ui.horizontal(|ui| {
                let replace = ui.button(t("compose.replace")).clicked();
                if replace {
                    apply = LayoutPreset::ALL.into_iter().find(|p| p.name() == name);
                }
                if replace || ui.button(t("compose.cancel")).clicked() {
                    ui.data_mut(|d| d.remove::<String>(asked));
                }
            });
        }
        if let Some(p) = apply {
            // the cameras the layers already show, else the scene's
            let mut ids: Vec<String> = Vec::new();
            for c in comp.cameras().map(str::to_string).chain(cameras.iter().map(|c| c.id.clone())) {
                if !ids.contains(&c) {
                    ids.push(c);
                }
            }
            comp.cells = p.cells(&ids);
            name_layers(&mut comp.cells);
            selected = comp.cells.last().map(|c| c.id.clone());
        }
        color_row(ui, &t("compose.background"), &mut comp.background);
    });

    ui.add_space(4.0);
    // the layers, the topmost first
    ui.add_space(4.0);
    widgets::caption(ui, &t("compose.layers"));
    let mut remove = None;
    let mut rows: Vec<(usize, Rect)> = Vec::new();
    let mut dropped: Option<(usize, f32)> = None;
    for i in (0..comp.cells.len()).rev() {
        let on = selected.as_deref() == Some(comp.cells[i].id.as_str());
        let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
        rows.push((i, r));
        let p = ui.painter().clone();
        p.rect(r, 7.0, if on { Color32::from_rgb(0x3A, 0x2F, 0x10) } else { CARD_HEAD }, Stroke::new(1.0, if on { ACCENT } else { CARD_HEAD }), egui::StrokeKind::Inside);
        let salt = comp.cells[i].id.clone();
        let grip = Rect::from_center_size(Pos2::new(r.left() + 12.0, r.center().y), Vec2::new(16.0, 24.0));
        let drag = ui.interact(grip, ui.scope_id().with(("grip", &salt)), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
        for k in -1..=1 {
            p.line_segment([grip.center() + Vec2::new(-5.0, k as f32 * 4.0), grip.center() + Vec2::new(5.0, k as f32 * 4.0)], Stroke::new(1.2, MUTED));
        }
        if drag.drag_stopped() {
            if let Some(pos) = ui.ctx().pointer_interact_pos() {
                dropped = Some((i, pos.y));
            }
        }
        let eye = Rect::from_center_size(Pos2::new(r.left() + 32.0, r.center().y), Vec2::new(20.0, 22.0));
        if ui.interact(eye, ui.scope_id().with(("eye", &salt)), Sense::click()).clicked() {
            comp.cells[i].visible = !comp.cells[i].visible;
        }
        widgets::eye(&p, eye.center(), comp.cells[i].visible, TEXT2);
        let close = Rect::from_center_size(Pos2::new(r.right() - 13.0, r.center().y), Vec2::new(20.0, 22.0));
        let delete = ui.interact(close, ui.scope_id().with(("delete", &salt)), Sense::click()).on_hover_text(t("shots.delete"));
        p.text(close.center(), Align2::CENTER_CENTER, "\u{d7}", FontId::proportional(15.0), if delete.hovered() { TEXT } else { MUTED });
        if delete.clicked() {
            remove = Some(i);
        }
        let name_clip = Rect::from_min_max(Pos2::new(r.left() + 46.0, r.top()), Pos2::new(r.right() - 90.0, r.bottom()));
        p.with_clip_rect(name_clip.intersect(p.clip_rect())).text(Pos2::new(name_clip.left(), r.center().y), Align2::LEFT_CENTER, &comp.cells[i].name, FontId::proportional(12.0), if on { ACCENT } else { TEXT });
        p.text(Pos2::new(r.right() - 28.0, r.center().y), Align2::RIGHT_CENTER, source_name(&comp.cells[i].source, &cameras), FontId::proportional(11.0), MUTED);
        if response.clicked() {
            selected = Some(salt);
        }
    }
    if let Some((from, y)) = dropped {
        if let Some((to, _)) = rows.iter().min_by(|a, b| (a.1.center().y - y).abs().total_cmp(&(b.1.center().y - y).abs())) {
            let cell = comp.cells.remove(from);
            comp.cells.insert((*to).min(comp.cells.len()), cell);
        }
    }
    if let Some(i) = remove {
        comp.cells.remove(i);
    }
    ui.horizontal(|ui| {
        if widgets::secondary_button(ui, &t("compose.add_layer"), (width - 8.0) * 0.6) {
            let source = cameras.get(comp.cells.len() % cameras.len().max(1)).map_or(CameraSource::View, |c| CameraSource::Shot(c.id.clone()));
            let mut cell = Cell::rect(&comp.free_cell_id(), source, 0.34, 0.34, 0.32, 0.32);
            cell.shape = Shape::Rect;
            cell.framing = Framing::Fill;
            cell.border = 4.0;
            cell.name = ta("compose.layer_name", &[&(comp.cells.len() + 1).to_string()]);
            selected = Some(cell.id.clone());
            comp.cells.push(cell);
        }
        let current = comp.cells.iter().position(|c| selected.as_deref() == Some(c.id.as_str()));
        ui.add_enabled_ui(current.is_some(), |ui| {
            if widgets::tertiary_button(ui, &t("compose.duplicate"), (width - 8.0) * 0.4) {
                if let Some(i) = current {
                    let mut cell = comp.cells[i].clone();
                    cell.id = comp.free_cell_id();
                    cell.name = ta("compose.copy", &[&cell.name]);
                    cell.translate(0.03, 0.03);
                    selected = Some(cell.id.clone());
                    comp.cells.insert(i + 1, cell);
                }
            }
        });
    });

    // the selected layer
    if let Some(cell) = comp.cells.iter_mut().find(|c| selected.as_deref() == Some(c.id.as_str())) {
        ui.add_space(4.0);
        layer_controls(ui, cell, &cameras);
        if widgets::primary_button(ui, &ta("compose.add_key", &[&cell.name]), ui.available_width()) {
            add_key = true;
        }
        ui.weak(t("compose.key_hint"));
    }
    shots.selected_layer = selected;
    if add_key {
        timeline.add_key(stage, shots);
    }
}

fn layer_controls(ui: &mut egui::Ui, cell: &mut Cell, cameras: &[ShotCamera]) {
    crate::stage_panel::group(ui, "layer_picture", &t("compose.image"), true, None, |ui| {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(t("compose.layer")).color(TEXT2));
        widgets::text_field(ui, &mut cell.name);
    });
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(t("compose.source")).color(TEXT2));
        egui::ComboBox::from_id_salt("layer_source").width(ui.available_width() - 12.0).selected_text(source_name(&cell.source, cameras)).show_ui(ui, |ui| {
            ui.selectable_value(&mut cell.source, CameraSource::View, t("compose.view"));
            for c in cameras {
                ui.selectable_value(&mut cell.source, CameraSource::Shot(c.id.clone()), &c.name);
            }
        });
    });
    ui.label(egui::RichText::new(t("compose.picture")).color(TEXT2));
    let framings = [t("compose.fill"), t("compose.mask")];
    if let Some(i) = widgets::segmented(ui, &[(&framings[0], true), (&framings[1], true)], usize::from(cell.framing == Framing::Mask)) {
        cell.framing = if i == 0 { Framing::Fill } else { Framing::Mask };
    }
    ui.label(egui::RichText::new(t("compose.shape")).color(TEXT2));
    const SHAPES: [Shape; 4] = [Shape::Quad, Shape::Rect, Shape::Ellipse, Shape::Image];
    let shapes = [t("compose.quad"), t("compose.rect"), t("compose.ellipse"), t("compose.image")];
    let choices: Vec<(&str, bool)> = shapes.iter().map(|s| (s.as_str(), true)).collect();
    if let Some(i) = widgets::segmented(ui, &choices, SHAPES.iter().position(|s| *s == cell.shape).unwrap_or(0)) {
        cell.shape = SHAPES[i];
        // an upright shape takes the rectangle that held the corners
        if cell.is_upright() {
            let b = cell.bounds();
            cell.corners = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]];
        }
        if cell.shape == Shape::Image && cell.mask.is_empty() {
            cell.mask = BUILTIN_MASKS[0].to_string();
            cell.progress = 0.5;
        }
    }
    if cell.shape == Shape::Image {
        mask_controls(ui, "layer_mask", &mut cell.mask, &mut cell.mask_image);
        percent_slider(ui, &t("compose.progress"), &mut cell.progress);
        percent_slider(ui, &t("compose.mask_soft"), &mut cell.mask_soft);
        widgets::switch_row(ui, &t("compose.invert"), &mut cell.invert);
        ui.weak(t("compose.mask_hint"));
    }
    });
    crate::stage_panel::group(ui, "layer_corners", &t("compose.corners"), true, None, |ui| {
    for (k, key) in ["compose.top_left", "compose.top_right", "compose.bottom_right", "compose.bottom_left"].into_iter().enumerate() {
        ui.horizontal(|ui| {
            let w = ui.available_width();
            ui.allocate_ui_with_layout(Vec2::new(w * 0.36, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_width(w * 0.36);
                ui.label(egui::RichText::new(t(key)).color(TEXT2));
            });
            let mut p = cell.corners[k];
            let mut changed = false;
            for (axis, name) in [(0, "X "), (1, "Y ")] {
                let mut v = p[axis] * 100.0;
                if ui.add_sized(Vec2::new(w * 0.28, 20.0), egui::DragValue::new(&mut v).speed(0.2).prefix(name).suffix(" %").max_decimals(1)).changed() {
                    p[axis] = v / 100.0;
                    changed = true;
                }
            }
            if changed {
                cell.move_corner(k, p);
            }
        });
    }
    corner_map(ui, cell);
    });
    crate::stage_panel::group(ui, "layer_look", &t("compose.look_group"), true, None, |ui| {
    percent_slider(ui, &t("compose.opacity"), &mut cell.opacity);
    widgets::labeled_slider(ui, &t("compose.feather"), egui::Slider::new(&mut cell.feather, 0.0..=200.0).suffix(" px").max_decimals(0));
    widgets::labeled_slider(ui, &t("compose.border"), egui::Slider::new(&mut cell.border, 0.0..=40.0).suffix(" px").max_decimals(0));
    color_row(ui, &t("compose.border_color"), &mut cell.border_color);
    });
}

/// The choice of a grey-level mask: a built-in one or an imported picture, with a preview.
pub fn mask_controls(ui: &mut egui::Ui, salt: &str, mask: &mut String, image: &mut Option<MaskImage>) {
    let builtin = |name: &str| t(&format!("compose.mask.{name}"));
    let current = image.as_ref().map_or_else(|| builtin(mask), |m| m.name.clone());
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(t("compose.mask_label")).color(TEXT2));
        egui::ComboBox::from_id_salt(salt).width(ui.available_width() - 12.0).selected_text(current).show_ui(ui, |ui| {
            for name in BUILTIN_MASKS {
                if ui.selectable_label(image.is_none() && mask == name, builtin(name)).clicked() {
                    *mask = name.to_string();
                    *image = None;
                }
            }
        });
    });
    preview(ui, salt, mask, image.as_ref());
    #[cfg(not(target_arch = "wasm32"))]
    {
    let clicked = widgets::tertiary_button(ui, &t("compose.import_mask"), ui.available_width());
    if let Some(picked) = crate::sysdialog::picked(ui.ctx(), ui.scope_id().with((salt, "ask")), clicked, import_mask) {
        let failed = ui.scope_id().with((salt, "failed"));
        match picked {
            Ok(Some(m)) => {
                *image = Some(m);
                ui.data_mut(|d| {
                    d.remove::<String>(failed);
                });
            }
            Ok(None) => {}
            Err(e) => {
                ui.data_mut(|d| d.insert_temp(failed, e));
            }
        }
    }
    }
    if let Some(e) = ui.data(|d| d.get_temp::<String>(ui.scope_id().with((salt, "failed")))) {
        ui.colored_label(Color32::from_rgb(0xFF, 0x7A, 0x70), e);
    }
}

fn preview(ui: &mut egui::Ui, salt: &str, mask: &str, image: Option<&MaskImage>) {
    let id = ui.scope_id().with((salt, "preview"));
    // the texture is remade only when the mask changes
    let key = image.map_or_else(|| mask.to_string(), |m| format!("{}:{}x{}:{}", m.name, m.width, m.height, m.data.len()));
    let cached = ui.data(|d| d.get_temp::<(String, egui::TextureHandle)>(id)).filter(|(k, _)| *k == key);
    let texture = match cached {
        Some((_, tex)) => tex,
        None => {
            let plane = tessera_player::compose::mask_plane(mask, image);
            let pixels = egui::ColorImage::from_gray([plane.width as usize, plane.height as usize], &plane.pixels);
            let tex = ui.ctx().load_texture("mask-preview", pixels, egui::TextureOptions::LINEAR);
            ui.data_mut(|d| d.insert_temp(id, (key, tex.clone())));
            tex
        }
    };
    let size = Vec2::new(ui.available_width(), ui.available_width() * 9.0 / 16.0);
    let size = if size.y > 110.0 { Vec2::new(110.0 * 16.0 / 9.0, 110.0) } else { size };
    ui.image((texture.id(), size));
}

/// Asks for a picture and makes a grey-level mask of it.
#[cfg(not(target_arch = "wasm32"))]
fn import_mask() -> Result<Option<MaskImage>, String> {
    let Some(path) = rfd::FileDialog::new().add_filter("PNG / JPEG", &["png", "jpg", "jpeg"]).pick_file() else { return Ok(None) };
    let img = image::open(&path).map_err(|e| ta("stage.image_unreadable_why", &[&e.to_string()]))?;
    let img = if img.width() > MASK_MAX || img.height() > MASK_MAX { img.resize(MASK_MAX, MASK_MAX, image::imageops::FilterType::Triangle) } else { img };
    let grey = img.to_luma8();
    let name = path.file_stem().map_or_else(|| "mask".to_string(), |n| n.to_string_lossy().into_owned());
    Ok(Some(MaskImage::from_pixels(&name, grey.width(), grey.height(), grey.as_raw())))
}

#[derive(Clone, Copy)]
enum Grab {
    Corner(usize),
    Zone,
    /// Alt: the camera of the layer is reframed.
    Camera,
}

/// The frame of the composition inside the 3D area `view` (points).
fn frame_rect(view: Rect, aspect: f32, ppp: f32) -> Rect {
    let f = tessera_player::compose::fit_frame([view.min.x * ppp, view.min.y * ppp, view.width() * ppp, view.height() * ppp], aspect);
    Rect::from_min_size(Pos2::new(f[0] / ppp, f[1] / ppp), Vec2::new(f[2] / ppp, f[3] / ppp))
}

/// Over the 3D view while a composition is looked at: the names of its layers, the corners of the selected
/// one, and the mouse (drag a corner or the zone; Shift keeps to one axis; Alt reframes the layer's camera,
/// the wheel with Alt zooms it).
pub fn handles(ui: &mut egui::Ui, view: Rect, stage: &mut StageUi, shots: &mut ShotUi, model: Option<ModelContext>, playing: bool) {
    let Some(id) = shots.looking_comp.clone() else { return };
    let aspect = shots.aspect();
    let selected = shots.selected_layer.clone();
    let Some(comp) = stage.state.compositions.iter_mut().find(|c| c.id == id) else { return };
    if playing {
        return;
    }
    let frame = frame_rect(view, aspect, ui.ctx().pixels_per_point());
    let at = |p: [f64; 2]| Pos2::new(frame.left() + p[0] as f32 * frame.width(), frame.top() + p[1] as f32 * frame.height());
    let to_fraction = |p: Pos2| [f64::from((p.x - frame.left()) / frame.width()), f64::from((p.y - frame.top()) / frame.height())];
    let area = ui.interact(view, ui.scope_id().with("composition_view"), Sense::click_and_drag());
    let grab_id = ui.scope_id().with("composition_grab");
    let (alt, shift) = ui.input(|i| (i.modifiers.alt, i.modifiers.shift));
    let mut selected = selected;

    if area.drag_started() || area.clicked() {
        let origin = ui.input(|i| i.pointer.press_origin()).or_else(|| area.interact_pointer_pos());
        if let Some(pos) = origin {
            let corner = comp.cells.iter().find(|c| selected.as_deref() == Some(c.id.as_str())).and_then(|c| c.corners.iter().position(|k| at(*k).distance(pos) < 12.0));
            let grab = match corner {
                Some(k) if !alt => Some(Grab::Corner(k)),
                _ => comp.hit(to_fraction(pos)).map(|i| {
                    selected = Some(comp.cells[i].id.clone());
                    if alt { Grab::Camera } else { Grab::Zone }
                }),
            };
            if area.drag_started() {
                if let (Some(g), Some(c)) = (grab, comp.cells.iter().find(|c| selected.as_deref() == Some(c.id.as_str()))) {
                    ui.data_mut(|d| d.insert_temp(grab_id, (g, pos, c.corners)));
                }
            }
        }
    }
    let grab = ui.data(|d| d.get_temp::<(Grab, Pos2, [[f64; 2]; 4])>(grab_id));
    let mut camera_move = None;
    if let (Some((g, from, start)), true, Some(pos)) = (grab, area.dragged(), area.interact_pointer_pos()) {
        if let Some(c) = comp.cells.iter_mut().find(|c| selected.as_deref() == Some(c.id.as_str())) {
            let mut d = [f64::from((pos.x - from.x) / frame.width()), f64::from((pos.y - from.y) / frame.height())];
            if shift {
                let k = usize::from((pos.x - from.x).abs() >= (pos.y - from.y).abs());
                d[k] = 0.0;
            }
            // corners stick to the sides and the middle of the frame
            let snap = |v: f64| [0.0, 0.5, 1.0].into_iter().find(|s| (v - s).abs() < 0.012).unwrap_or(v);
            match g {
                Grab::Corner(k) => {
                    c.corners = start;
                    c.move_corner(k, [snap((start[k][0] + d[0]).clamp(0.0, 1.0)), snap((start[k][1] + d[1]).clamp(0.0, 1.0))]);
                }
                Grab::Zone => {
                    c.corners = start;
                    c.translate(d[0], d[1]);
                }
                Grab::Camera => camera_move = Some((c.source.clone(), area.drag_delta(), 0.0)),
            }
        }
    }
    if area.drag_stopped() {
        ui.data_mut(|d| {
            d.remove::<(Grab, Pos2, [[f64; 2]; 4])>(grab_id);
        });
    }
    let scroll = ui.input(|i| i.smooth_scroll_delta);
    if area.hovered() && alt && scroll != Vec2::ZERO {
        if let Some(i) = area.hover_pos().and_then(|p| comp.hit(to_fraction(p))) {
            selected = Some(comp.cells[i].id.clone());
            camera_move = Some((comp.cells[i].source.clone(), Vec2::ZERO, scroll.y + scroll.x));
        }
    }

    // outlines, handles and names
    let p = ui.painter_at(view);
    for (i, c) in comp.cells.iter().enumerate() {
        let on = selected.as_deref() == Some(c.id.as_str());
        let corners: Vec<Pos2> = c.corners.iter().map(|k| at(*k)).collect();
        if on {
            p.add(egui::Shape::closed_line(corners.clone(), Stroke::new(1.6, ACCENT)));
            for k in &corners {
                p.circle(*k, 6.0, ACCENT, Stroke::new(1.6, ON_ACCENT));
            }
        }
        if c.visible {
            let b = c.bounds();
            let text = format!("{} · {}", i + 1, source_name(&c.source, &shots.cameras));
            let galley = p.layout_no_wrap(text, FontId::proportional(11.0), if on { ON_ACCENT } else { TEXT });
            // inside the zone's top left corner, clear of its handle
            let r = Rect::from_min_size(at([b[0].max(0.0), b[1].max(0.0)]) + Vec2::new(10.0, 10.0), galley.size() + Vec2::new(14.0, 8.0));
            p.rect_filled(r, 6.0, if on { ACCENT } else { Color32::from_black_alpha(170) });
            p.galley(r.min + Vec2::new(7.0, 4.0), galley, TEXT);
        }
    }
    p.text(Pos2::new(view.center().x, view.bottom() - 12.0), Align2::CENTER_CENTER, t("compose.view_hint"), FontId::proportional(11.0), MUTED);
    shots.selected_layer = selected;

    let (Some((source, drag, wheel)), Some(ctx)) = (camera_move, model) else { return };
    let CameraSource::Shot(camera) = source else { return };
    let Some(c) = shots.cameras.iter_mut().find(|c| c.id == camera && !c.locked) else { return };
    let mut orbit = tessera_player::shots::orbit_camera(c, &ctx);
    if wheel != 0.0 {
        orbit.zoom((-wheel * 0.004).exp());
    } else {
        let k = std::f32::consts::PI / frame.height().max(1.0);
        orbit.orbit(-drag.x * k, drag.y * k);
    }
    let fov = c.fov;
    let t = orbit.target;
    c.set_orbit([t.x as f64, t.y as f64, t.z as f64], orbit.distance as f64, orbit.yaw as f64, orbit.pitch as f64, &ctx);
    c.fov = fov;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_and_the_handles_lay_out() {
        let ctx = egui::Context::default();
        let mut stage = StageUi::default();
        let mut shots = ShotUi::default();
        let mut timeline = TimelineUi::default();
        let view = tessera_render::Camera::fit(glam::Vec3::ZERO, 100.0);
        let model = ModelContext { center: [0.0, 100.0, 0.0], radius: 200.0, ground_y: 0.0 };
        shots.add_from_view(&view, &model);
        shots.add_from_view(&view, &model);
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 900.0))), ..Default::default() };
        let mut frame = |stage: &mut StageUi, shots: &mut ShotUi| {
            ctx.run_ui(input.clone(), |ui| {
                show(stage, shots, &mut timeline, ui);
                handles(ui, Rect::from_min_size(Pos2::new(300.0, 0.0), Vec2::new(600.0, 600.0)), stage, shots, Some(model), false);
            })
            .drop_without_applying_deltas();
        };
        frame(&mut stage, &mut shots);
        new_composition(&mut stage, &mut shots);
        let c = &stage.state.compositions[0];
        assert_eq!((c.id.as_str(), c.cells.len(), shots.looking_comp.as_deref()), ("comp1", 2, Some("comp1")));
        for shape in [Shape::Quad, Shape::Image] {
            stage.state.compositions[0].cells[1].shape = shape;
            frame(&mut stage, &mut shots);
            frame(&mut stage, &mut shots);
        }
    }
}
