//! Where the origin of the part goes: a corner, an edge or the middle of its box (and its top or
//! bottom), or the corner picked, so that the numbers of the part come out small.

use super::*;

pub(super) fn window(ctx: &egui::Context, open: &mut bool, extent: Option<plate::Extent>, vertex: Option<P3>, actions: &mut Vec<Action>) {
    if !*open {
        return;
    }
    let id = egui::Id::NULL.with("part_origin");
    // (column along X, row along Z, height): 0 low / 1 middle / 2 high; the height 1 leaves it as it is
    let (mut cx, mut cz, mut cy): (usize, usize, usize) = ctx.data(|d| d.get_temp(id)).unwrap_or((0, 0, 2));
    let mut keep = *open;
    let mut apply: Option<P3> = None;
    let title = t("origin.title");
    tessera_studio_ui::window_frame::show(ctx, &tessera_studio_ui::window_frame::Spec { id: "part_origin_win", title: &title, width: 340.0 }, &mut keep, |ui| {
        use tessera_studio_ui::window_frame as frame;
        frame::banner_text(ui, frame::Tone::Info, &t("origin.what"), None);
        frame::body(ui, |ui| {
                ui.strong(t("origin.on_box"));
                ui.weak(egui::RichText::new(t("origin.top_view")).size(11.0));
                egui::Grid::new("origin_grid").spacing([4.0, 4.0]).show(ui, |ui| {
                    for row in 0..3 {
                        for col in 0..3 {
                            let on = (cx, cz) == (col, row);
                            let (r, resp) = ui.allocate_exact_size(egui::vec2(34.0, 28.0), egui::Sense::click());
                            let fill = if on { tessera_studio_ui::tokens::ACCENT } else if resp.hovered() { tessera_studio_ui::tokens::bg::HOVER } else { ui.visuals().extreme_bg_color };
                            ui.painter().rect_filled(r, 5.0, fill);
                            // a corner, an edge or the middle: a dot where it is on the box
                            let dot = egui::pos2(r.left() + 7.0 + 10.0 * col as f32, r.top() + 6.0 + 8.0 * row as f32);
                            ui.painter().circle_filled(dot, 2.5, if on { egui::Color32::BLACK } else { tessera_studio_ui::tokens::text::SECONDARY });
                            if resp.clicked() {
                                (cx, cz) = (col, row);
                            }
                        }
                        ui.end_row();
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(t("origin.height"));
                    for (i, key) in ["origin.top", "origin.same", "origin.bottom"].into_iter().enumerate() {
                        if ui.selectable_label(cy == i, t(key)).clicked() {
                            cy = i;
                        }
                    }
                });
            ui.add_space(8.0);
            if vertex.is_none() {
                ui.weak(egui::RichText::new(t("origin.pick_hint")).size(11.0));
            }
            ui.weak(egui::RichText::new(t("origin.advice")).size(11.0));
        });
        let at = extent.map(|e| [[e.lo[0], (e.lo[0] + e.hi[0]) * 0.5, e.hi[0]][cx], [e.lo[1], 0.0, e.hi[1]][cy], [e.lo[2], (e.lo[2] + e.hi[2]) * 0.5, e.hi[2]][cz]]);
        // the vertex button is always there, and does nothing until a corner is picked: it shows that one can be picked by hand
        match frame::actions_plain(ui, &[&t("origin.on_vertex")], &t("origin.apply"), at.is_some()) {
            tessera_studio_ui::widgets::Footer::Main => apply = at,
            tessera_studio_ui::widgets::Footer::Cancel => match vertex {
                Some(v) => apply = Some(v),
                None => ui.ctx().request_repaint(),
            },
            _ => {}
        }
    });
    ctx.data_mut(|d| d.insert_temp(id, (cx, cz, cy)));
    if let Some(at) = apply {
        actions.push(Action::OriginAt(at));
        keep = false;
    }
    *open = keep;
}
