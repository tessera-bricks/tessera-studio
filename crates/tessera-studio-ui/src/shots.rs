//! Shooting cameras in the application: the panel of the "Cameras" tab. The cameras, looking through
//! one and taking pictures are `tessera_player::shots`, shared with every viewer; this file is the
//! egui panel and the saving of pictures to files.
//!
//! The *view* camera (the one you orbit while working) stays separate: looking through a shooting
//! camera parks it, and leaving gives it back untouched.

use crate::i18n::{t, ta};
use tessera_render::{Backdrop, Renderer, Scene};
use tessera_stage::{file_stem, ModelContext};

pub use tessera_player::shots::{blit, encode_png, render_camera, CaptureRequest, Shot, ShotState as ShotUi};

/// Output sizes offered in the panel.

/// The points of interest, global to the scene (not a camera's): named points to aim at. Made where the view looks, each is
/// renamed, locked (it then stays when dragged in the 3D view), placed by its numbers or by a click in the scene (they are
/// animated from the timeline as `pois/<id>/position`), sent as the aim of the selected camera, or deleted. Returns the index of the
/// one deleted, so that the caller can fix what it keeps (the gizmo's selection).
/// The Points of interest panel. `view`: who looks when no camera is chosen. `picked`: the point whose marker is selected
/// in the 3D view. Returns the point removed.
pub fn show_pois(s: &mut ShotUi, ui: &mut egui::Ui, stage: &mut tessera_stage::StageState, gv: Option<crate::light_gizmos::GizmoView>, view: &mut crate::view_menu::ViewMenu, picked: Option<usize>) -> Option<usize> {
    ui.set_max_width(ui.available_width().min(296.0));
    let st = crate::dock::CardStyle::of(ui.visuals());
    let memory = egui::Id::NULL.with("poi_choice");
    let (mut chosen, seen): (String, Option<usize>) = ui.data(|d| d.get_temp(memory)).unwrap_or_default();
    if picked != seen {
        if let Some(p) = picked.and_then(|i| stage.pois.get(i)) {
            chosen = p.id.clone();
        }
    }
    ui.horizontal(|ui| {
        crate::widgets::caption(ui, &ta("shots.poi_count", &[&stage.pois.len().to_string()]));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("+").on_hover_text(t("shots.poi_add_tip")).clicked() {
                let id = tessera_stage::next_poi_id(&stage.pois);
                let mut p = tessera_stage::PoiSpec::new(&id, &ta("shots.poi_name", &[&(stage.pois.len() + 1).to_string()]), [0.0; 3]);
                if let Some(gv) = gv {
                    let t = gv.camera.target;
                    p.set_world([t.x as f64, t.y as f64, t.z as f64], &gv.ctx);
                }
                chosen = id;
                stage.pois.push(p);
            }
        });
    });
    if stage.pois.is_empty() {
        ui.weak(t("shots.poi_none"));
    }
    // « go » and « aim » act on the chosen camera, else on the free view; not on a locked camera
    let camera = s.selected.filter(|&i| i < s.cameras.len());
    let movable = camera.map_or(!view.locked, |i| !s.cameras[i].locked);
    let (mut delete, mut act) = (None, None);
    for (i, p) in stage.pois.iter_mut().enumerate() {
        let on = p.id == chosen;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::click());
        let paint = ui.painter();
        paint.rect_filled(rect, 6.0, if on { st.active.gamma_multiply(0.18) } else { st.header });
        if on {
            paint.rect_stroke(rect, 6.0, egui::Stroke::new(1.0, st.active), egui::StrokeKind::Inside);
        }
        paint.circle_filled(egui::pos2(rect.left() + 14.0, rect.center().y), 4.5, if on { st.active } else { st.grip });
        paint.with_clip_rect(egui::Rect::from_min_max(rect.min, egui::pos2(rect.right() - 112.0, rect.bottom()))).text(egui::pos2(rect.left() + 28.0, rect.center().y), egui::Align2::LEFT_CENTER, &p.name, egui::FontId::proportional(12.0), st.title);
        if resp.clicked() {
            chosen = p.id.clone();
        }
        let at = egui::Rect::from_min_max(egui::pos2(rect.right() - 108.0, rect.top() + 4.0), egui::pos2(rect.right() - 4.0, rect.bottom() - 4.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::right_to_left(egui::Align::Center)).id_salt(("poi_buttons", i)));
        child.spacing_mut().item_spacing.x = 3.0;
        if child.small_button("\u{d7}").on_hover_text(t("shots.delete")).clicked() {
            delete = Some(i);
        }
        crate::widgets::lock_toggle(&mut child, &mut p.locked, &t("poi.lock_tip"), &t("poi.unlock_tip"));
        child.add_enabled_ui(movable, |ui| {
            if crate::widgets::icon_toggle(ui, 22.0, false, crate::widgets::crosshair).on_hover_text(t("shots.poi_aim_tip")).clicked() {
                act = Some((i, false));
            }
            // an arrow into a camera
            let go = crate::widgets::icon_toggle(ui, 22.0, false, |p, c, color| {
                let line = egui::Stroke::new(1.3, color);
                p.line_segment([c + egui::vec2(-8.0, 0.0), c + egui::vec2(-2.0, 0.0)], line);
                p.line_segment([c + egui::vec2(-4.5, -2.5), c + egui::vec2(-2.0, 0.0)], line);
                p.line_segment([c + egui::vec2(-4.5, 2.5), c + egui::vec2(-2.0, 0.0)], line);
                p.rect_stroke(egui::Rect::from_min_size(c + egui::vec2(0.0, -4.0), egui::vec2(6.0, 8.0)), 1.0, line, egui::StrokeKind::Middle);
                p.line_segment([c + egui::vec2(6.0, 0.0), c + egui::vec2(9.0, -3.0)], line);
                p.line_segment([c + egui::vec2(6.0, 0.0), c + egui::vec2(9.0, 3.0)], line);
            });
            if go.on_hover_text(t("shots.poi_go_tip")).clicked() {
                act = Some((i, true));
            }
        });
    }
    if let Some(p) = stage.pois.iter_mut().find(|p| p.id == chosen) {
        ui.separator();
        let renaming = egui::Id::NULL.with(("poi_rename", &p.id));
        let editing = ui.data(|d| d.get_temp::<bool>(renaming)).unwrap_or(false);
        ui.horizontal(|ui| {
            if editing {
                let field = crate::widgets::text_field(ui, &mut p.name);
                if field.lost_focus() {
                    ui.data_mut(|d| d.insert_temp(renaming, false));
                } else {
                    field.request_focus();
                }
            } else {
                ui.label(egui::RichText::new(&p.name).strong().color(st.active));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t("shots.rename")).clicked() {
                        ui.data_mut(|d| d.insert_temp(renaming, true));
                    }
                });
            }
        });
        let space = p.space;
        crate::widgets::vec3_pick(ui, &format!("poi/{}", p.id), &t("stage.position"), &mut p.position, 0.05, |w, ctx| crate::light_gizmos::from_world(w, space, ctx));
    }
    if let (Some((i, go)), Some(gv)) = (act, gv) {
        let at = stage.pois[i].world(&gv.ctx);
        match camera.and_then(|i| s.cameras.get_mut(i)) {
            // going there keeps the direction and the distance: the eye moves with the point it looks at
            Some(c) if go => {
                let p = crate::light_gizmos::from_world(at, c.space, &gv.ctx);
                c.position = [0, 1, 2].map(|k| p[k] + c.position[k] - c.target[k]);
                c.target = p;
                // looking through this camera, the view must take the new pose (else it overwrites it)
                s.pose_edited |= s.looking == s.selected;
            }
            Some(c) => {
                c.aim_world(at, &gv.ctx);
                s.pose_edited |= s.looking == s.selected;
            }
            None => view.request(crate::view_menu::Request::Look { go, point: at.map(|v| v as f32) }),
        }
    }
    if let Some(i) = delete {
        stage.pois.remove(i);
    }
    ui.data_mut(|d| d.insert_temp(memory, (chosen, picked)));
    delete
}

/// A line of the camera list: the dot of the one looked through, the name, what is on the right. True when clicked.
fn camera_row(ui: &mut egui::Ui, name: &str, info: &str, looked: bool, selected: bool) -> (egui::Response, egui::Rect) {
    let st = crate::dock::CardStyle::of(ui.visuals());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(296.0), 30.0), egui::Sense::click());
    let p = ui.painter();
    let lit = looked || selected;
    p.rect_filled(rect, 6.0, if lit { st.active.gamma_multiply(0.18) } else { st.header });
    if looked {
        p.rect_stroke(rect, 6.0, egui::Stroke::new(1.0, st.active), egui::StrokeKind::Inside);
    }
    let c = egui::pos2(rect.left() + 14.0, rect.center().y);
    p.circle_stroke(c, 5.0, egui::Stroke::new(1.3, if looked { st.active } else { st.grip }));
    if looked {
        p.circle_filled(c, 2.2, st.active);
    }
    p.with_clip_rect(egui::Rect::from_min_max(rect.min, egui::pos2(rect.right() - 142.0, rect.bottom()))).text(egui::pos2(rect.left() + 28.0, rect.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(12.0), st.title);
    p.text(egui::pos2(rect.right() - 70.0, rect.center().y), egui::Align2::RIGHT_CENTER, info, egui::FontId::proportional(10.0), st.grip);
    (resp, rect)
}

/// The Cameras panel: the list, then the groups of the chosen camera. True when the take's settings are asked for.
pub fn show(s: &mut ShotUi, ui: &mut egui::Ui) -> bool {
    let st = crate::dock::CardStyle::of(ui.visuals());
    let mut settings = false;
    ui.set_max_width(ui.available_width().min(296.0));
    ui.horizontal(|ui| {
        crate::widgets::caption(ui, &t("tab.cameras"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Aim mode: the camera's aim goes to the next thing clicked (a part, a light, a point of interest, the ground)
            let aiming = s.aiming;
            if crate::widgets::icon_toggle(ui, 24.0, aiming, crate::widgets::crosshair).on_hover_text(t("shots.aim_mode_tip")).clicked() {
                s.aiming = !aiming;
            }
            if ui.button(t("shots.add_short")).on_hover_text(t("shots.add_tip")).clicked() {
                s.request_add();
            }
        });
    });
    // One choice: the view of the application, or looking through one of the cameras. Looking
    // through a camera, the mouse reframes it unless the padlock of the View chip is closed.
    let mut delete = None;
    let mut look: Option<Option<usize>> = None;
    let free = s.looking.is_none() && s.looking_comp.is_none();
    if camera_row(ui, &t("shots.view_row_short"), "", free, false).0.on_hover_text(t("shots.view_row_tip")).clicked() {
        look = Some(None);
    }
    for i in 0..s.cameras.len() {
        let c = &s.cameras[i];
        let mm = format!("{:.0} mm", tessera_stage::focal_of_fov(c.fov));
        let info = if c.dof.is_none() { format!("{mm} \u{b7} {}", t("shots.sharp")) } else { mm };
        let (resp, rect) = camera_row(ui, &c.name, &info, s.looking == Some(i), s.selected == Some(i));
        if resp.on_hover_text(format!("{}\n{}", t("shots.look_tip"), t("shots.locked_hint"))).clicked() {
            look = Some(Some(i));
        }
        let at = egui::Rect::from_min_max(egui::pos2(rect.right() - 50.0, rect.top() + 4.0), egui::pos2(rect.right() - 4.0, rect.bottom() - 4.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::right_to_left(egui::Align::Center)).id_salt(("camera_buttons", i)));
        if child.small_button("\u{d7}").on_hover_text(t("shots.delete")).clicked() {
            delete = Some(i);
        }
        // read-only: looked through, this camera no longer moves with the mouse
        crate::widgets::lock_toggle(&mut child, &mut s.cameras[i].locked, &t("shots.lock_tip"), &t("shots.unlock_tip"));
    }
    // The split screen of `--split` at start-up can still be left.
    if s.split {
        ui.checkbox(&mut s.split, t("shots.split")).on_hover_text(t("shots.split_tip"));
    }
    // Back to the view keeps it where the camera had it (no jump back to where it was before).
    match look {
        Some(Some(i)) => s.look(Some(i)),
        Some(None) => s.leave_in_place(),
        None => {}
    }
    if let Some(i) = delete {
        s.delete(i);
    }
    if s.cameras.is_empty() {
        ui.weak(t("shots.none"));
    }
    let mut edited = false;
    if let Some(c) = s.selected.and_then(|i| s.cameras.get_mut(i)) {
        ui.separator();
        // the name is changed on demand: a button, then a field until Enter or leaving it
        let renaming = egui::Id::NULL.with(("camera_rename", &c.id));
        let editing = ui.data(|d| d.get_temp::<bool>(renaming)).unwrap_or(false);
        ui.horizontal(|ui| {
            if editing {
                let field = crate::widgets::text_field(ui, &mut c.name);
                if field.lost_focus() {
                    ui.data_mut(|d| d.insert_temp(renaming, false));
                } else {
                    field.request_focus();
                }
            } else {
                ui.label(egui::RichText::new(&c.name).strong().color(st.active));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t("shots.rename")).clicked() {
                        ui.data_mut(|d| d.insert_temp(renaming, true));
                    }
                });
            }
        });
        // Placement: where the camera stands and what it looks at. Two points; nothing else decides the framing.
        let space = c.space;
        crate::stage_panel::group(ui, "camera_place", &t("shots.placement"), true, None, |ui| {
            let model = crate::pick::model_context(ui.ctx());
            // what it aims by: a point, or a heading (the weight mixes the two and is animated like any number)
            let by_point = c.aim_weight > 0.0;
            let picked = crate::widgets::segmented(ui, &[(&t("shots.aim_point"), true), (&t("shots.aim_direction"), true)], usize::from(!by_point));
            if let (Some(pick), Some(m)) = (picked, model.as_ref()) {
                // from one to the other the picture does not move: the heading is the way to the point, and the point is where the heading goes
                if pick == 1 && by_point {
                    c.sync_look(m);
                    c.aim_weight = 0.0;
                } else if pick == 0 && !by_point {
                    c.point_from_look(m);
                }
                edited = true;
            }
            // looking through this camera, the view must take what is typed (else it overwrites it)
            edited |= crate::widgets::vec3_pick(ui, &format!("camera/{}/eye", c.id), &t("shots.eye"), &mut c.position, 0.05, |w, ctx| crate::light_gizmos::from_world(w, space, ctx));
            if by_point {
                edited |= crate::widgets::vec3_pick(ui, &format!("camera/{}/aim", c.id), &t("shots.aim"), &mut c.target, 0.05, |w, ctx| crate::light_gizmos::from_world(w, space, ctx));
                let gap = [0, 1, 2].map(|k| c.position[k] - c.target[k]);
                ui.weak(ta("shots.aim_distance", &[&format!("{:.2}", (gap[0] * gap[0] + gap[1] * gap[1] + gap[2] * gap[2]).sqrt())]));
            } else {
                // Never clamp what is not touched: the slider would round a value it is shown (the animation's, with its decimals) and
                // report it as an edit, which the auto-key then records as a move.
                for (i, label, range) in [(0, "shots.heading", -360.0..=360.0), (1, "shots.tilt", -89.0..=89.0)] {
                    edited |= crate::widgets::labeled_slider(ui, &t(label), egui::Slider::new(&mut c.look[i], range).max_decimals(1).clamping(egui::SliderClamping::Never).suffix("\u{b0}")).changed();
                }
                ui.weak(t("shots.heading_hint"));
            }
            edited |= crate::widgets::labeled_slider(ui, &t("shots.aim_weight"), egui::Slider::new(&mut c.aim_weight, 0.0..=1.0).max_decimals(2).clamping(egui::SliderClamping::Never)).on_hover_text(t("shots.aim_weight_tip")).changed();
        });
        // Kept out of the ground: the picture lifts the eye out of the relief of the setting, the keys stay as they are.
        ui.checkbox(&mut c.above_ground, t("shots.above_ground")).on_hover_text(t("shots.above_ground_tip"));
        // Optics: the lens, in millimetres like a real one. It changes the framing and nothing about the placement.
        crate::stage_panel::group(ui, "camera_lens", &t("shots.lens"), true, None, |ui| {
            let mut focal = tessera_stage::focal_of_fov(c.fov);
            let changed = crate::widgets::labeled_slider(ui, &t("shots.focal"), egui::Slider::new(&mut focal, 8.0..=180.0).logarithmic(true).max_decimals(0).clamping(egui::SliderClamping::Never).suffix(" mm")).changed();
            ui.horizontal(|ui| {
                // eight equal pills, whatever the width of the panel
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().button_padding.x = 0.0;
                let w = (ui.available_width() - 14.0) / 8.0;
                for p in tessera_stage::FOCAL_PRESETS {
                    let on = (focal - p).abs() < 0.5;
                    if ui.add_sized([w, 20.0], egui::Button::selectable(on, egui::RichText::new(format!("{p:.0}")).size(11.0))).on_hover_text(ta("shots.preset_tip", &[&format!("{:.0}", tessera_stage::fov_of_focal(p))])).clicked() {
                        focal = p;
                        c.fov = tessera_stage::fov_of_focal(p);
                    }
                }
            });
            if changed {
                c.fov = tessera_stage::fov_of_focal(focal).clamp(crate::view_menu::MIN_FOV, crate::view_menu::MAX_FOV);
            }
            ui.weak(ta("shots.aov", &[&format!("{:.0}", c.fov)]));
        });
        // depth of field: this camera's own; the free view is always infinite
        crate::stage_panel::group(ui, "camera_focus", &t("shots.sharpness"), true, None, |ui| {
            let choices = [t("shots.all_sharp"), t("shots.dof_on")];
            let cells: Vec<(&str, bool)> = choices.iter().map(|c| (c.as_str(), true)).collect();
            match crate::widgets::segmented(ui, &cells, usize::from(c.dof.is_some())) {
                Some(0) => c.dof = None,
                Some(_) if c.dof.is_none() => c.dof = Some(Default::default()),
                _ => {}
            }
            if let Some(d) = &mut c.dof {
                crate::widgets::labeled_slider(ui, &t("view.dof_focus"), egui::Slider::new(&mut d.focus, 0.15..=4.0).logarithmic(true).custom_formatter(|v, _| format!("{:.0} %", v * 100.0))).on_hover_text(t("shots.dof_tip"));
                crate::widgets::labeled_slider(ui, &t("view.dof_aperture"), egui::Slider::new(&mut d.aperture, 4.0..=40.0)).on_hover_text(t("shots.dof_animate"));
            }
        });
    }
    s.pose_edited |= edited && s.looking == s.selected;

    ui.separator();
    // the camera chosen is photographed from here; the size and the other takes are in their own panel
    let chosen = s.looking.or(s.selected).filter(|&i| i < s.cameras.len());
    ui.horizontal(|ui| {
        let can = !cfg!(target_arch = "wasm32") && chosen.is_some();
        let width = (ui.available_width().min(296.0) - 90.0).max(80.0);
        if ui.add_enabled_ui(can, |ui| crate::widgets::primary_button(ui, &t("shots.one"), width)).inner {
            s.request = chosen.map(CaptureRequest::One);
        }
        settings = ui.button(t("shots.settings")).clicked();
    });
    if !s.status.is_empty() {
        ui.weak(&s.status);
    }
    settings
}

/// "Take a picture": what to take (a camera or a composition), its size, and the buttons.
pub fn take_panel(s: &mut ShotUi, compositions: &[tessera_stage::Composition], ui: &mut egui::Ui) {
    ui.set_max_width(ui.available_width().min(296.0));
    // what is chosen, else what is looked at, else the selected camera
    let known = |id: &String| s.cameras.iter().any(|c| c.id == *id) || compositions.iter().any(|c| c.id == *id);
    let source = s.take.clone().filter(&known).or_else(|| s.looking_comp.clone().filter(&known)).or_else(|| s.looking.or(s.selected).and_then(|i| s.cameras.get(i)).map(|c| c.id.clone())).or_else(|| s.cameras.first().map(|c| c.id.clone()));
    let comp_label = |c: &tessera_stage::Composition| ta("compose.in_list", &[&c.name]);
    let name = source.as_ref().and_then(|id| s.cameras.iter().find(|c| c.id == *id).map(|c| c.name.clone()).or_else(|| compositions.iter().find(|c| c.id == *id).map(comp_label)));
    ui.horizontal(|ui| {
        ui.label(t("compose.source"));
        let mut chosen = None;
        egui::ComboBox::from_id_salt("take_source").width(ui.available_width() - 12.0).selected_text(name.unwrap_or_default()).show_ui(ui, |ui| {
            for (id, label) in s.cameras.iter().map(|c| (c.id.clone(), c.name.clone())).chain(compositions.iter().map(|c| (c.id.clone(), comp_label(c)))) {
                if ui.selectable_label(source.as_ref() == Some(&id), label).clicked() {
                    chosen = Some(id);
                }
            }
        });
        if chosen.is_some() {
            s.take = chosen;
        }
    });
    ui.horizontal(|ui| {
        ui.label(t("shots.format"));
        let formats = [("720p", (1280, 720)), ("1080p", (1920, 1080)), ("4K", (3840, 2160)), ("1:1", (1080, 1080)), ("4:5", (1080, 1350))];
        let cells: Vec<(&str, bool)> = formats.iter().map(|f| (f.0, true)).collect();
        if let Some(i) = crate::widgets::segmented(ui, &cells, formats.iter().position(|f| f.1 == s.output).unwrap_or(usize::MAX)) {
            s.output = formats[i].1;
        }
    });
    ui.horizontal(|ui| {
        ui.label(t("shots.size"));
        ui.add(egui::DragValue::new(&mut s.output.0).range(64..=8192).speed(8));
        ui.label("×");
        ui.add(egui::DragValue::new(&mut s.output.1).range(64..=8192).speed(8));
    });
    // Reading pixels back from the GPU waits for it: not possible in a browser.
    let can = !cfg!(target_arch = "wasm32");
    ui.add_enabled_ui(can, |ui| {
        let request = source.as_ref().and_then(|id| s.cameras.iter().position(|c| c.id == *id).map(CaptureRequest::One).or_else(|| compositions.iter().position(|c| c.id == *id).map(CaptureRequest::Composition)));
        let width = ui.available_width() - 2.0;
        if ui.add_enabled_ui(request.is_some(), |ui| crate::widgets::primary_button(ui, &t("shots.one"), width)).inner {
            s.request = request;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(!s.cameras.is_empty(), egui::Button::new(t("shots.each"))).clicked() {
                s.request = Some(CaptureRequest::Each);
            }
            if ui.add_enabled(!compositions.is_empty(), egui::Button::new(t("shots.each_comp"))).clicked() {
                s.request = Some(CaptureRequest::Compositions);
            }
        });
    });
    if !can {
        ui.weak(t("shots.no_web"));
    }
    if !s.status.is_empty() {
        ui.weak(&s.status);
    }
}

/// Carries out a capture request. Files go to `dir/<model>-<camera>.png` (or `-sheet`); returns
/// their paths.
#[allow(clippy::too_many_arguments)]
pub fn capture(
    shots: &ShotUi,
    request: CaptureRequest,
    renderer: &mut Renderer,
    scenes: &[&Scene],
    backdrop: Option<Backdrop>,
    ctx: &ModelContext,
    model: &str,
    dir: &str,
    background: [f64; 3],
    compositions: &[tessera_stage::Composition],
    view: &tessera_render::Camera,
) -> Result<Vec<String>, String> {
    let stem = file_stem(model);
    let mut saved = Vec::new();
    for shot in tessera_player::shots::capture(shots, request, renderer, scenes, backdrop, ctx, background, compositions, view)? {
        saved.push(crate::platform::save_bytes(&format!("{dir}/{stem}-{}.png", shot.name), &shot.png)?);
    }
    Ok(saved)
}

/// The message for the panel after a capture.
pub fn describe(result: &Result<Vec<String>, String>) -> String {
    match result {
        Ok(files) => ta("shots.saved", &[&files.len().to_string(), files.last().map_or("", String::as_str)]),
        Err(e) => ta("shots.failed", &[e]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_render::Camera;
    use crate::stage_panel::StageUi;

    fn ctx() -> ModelContext {
        ModelContext { center: [0.0, 100.0, 0.0], radius: 200.0, ground_y: 0.0 }
    }

    #[test]
    fn the_panel_lays_out_with_cameras() {
        let ctx_egui = egui::Context::default();
        let mut ui_state = ShotUi::default();
        let view = Camera::fit(glam::Vec3::ZERO, 100.0);
        ui_state.add_from_view(&view, &ctx());
        ui_state.add_from_view(&view, &ctx());
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 700.0))), ..Default::default() };
        let mut stage = tessera_stage::preset("plateau").unwrap();
        stage.pois.push(tessera_stage::PoiSpec::new("poi1", "Porte", [0.0; 3]));
        let mut st = StageUi { state: stage.clone(), ..Default::default() };
        crate::compose_ui::new_composition(&mut st, &mut ui_state);
        for _ in 0..2 {
            let out = ctx_egui.run_ui(input.clone(), |ui| {
                show(&mut ui_state, ui);
                take_panel(&mut ui_state, &st.state.compositions, ui);
                show_pois(&mut ui_state, ui, &mut st.state, None, &mut Default::default(), Some(0));
            });
            out.drop_without_applying_deltas();
        }
    }
}
