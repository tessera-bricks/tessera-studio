//! The panels of the part editor and what is drawn over the part.

use super::*;
use tessera_core::partedit::drag::Held;

/// Display name of a colour: the two special codes are translated, the others use the name from
/// the LDraw colour table (which is data, not translated).
pub(super) fn color_name(code: i32, name: &str) -> String {
    match code {
        16 => t("color.main"),
        24 => t("color.edge"),
        _ => name.replace('_', " "),
    }
}

/// What a drag takes along, in the colours of the markers: what shares a corner, or only what is picked.
const LINKED: egui::Color32 = egui::Color32::from_rgb(255, 179, 0);
const ALONE: egui::Color32 = egui::Color32::from_rgb(53, 199, 208);

/// The outline of a face, side by side. egui's closed path joins its sides with an unbounded mitre:
/// where a face is seen nearly edge-on, the corner shoots hundreds of points across the view.
pub(super) fn outline(painter: &egui::Painter, poly: &[egui::Pos2], stroke: egui::Stroke) {
    for (i, a) in poly.iter().enumerate() {
        painter.line_segment([*a, poly[(i + 1) % poly.len()]], stroke);
    }
}

/// A convex face, filled and outlined. The fill is a plain mesh, for the same reason as `outline`
/// (egui's anti-aliasing of a filled path has the same corners).
fn face(painter: &egui::Painter, poly: &[egui::Pos2], fill: egui::Color32, stroke: egui::Stroke) {
    let mut mesh = egui::Mesh::default();
    for at in poly {
        mesh.colored_vertex(*at, fill);
    }
    for i in 2..poly.len() as u32 {
        mesh.add_triangle(0, i - 1, i);
    }
    painter.add(egui::Shape::mesh(mesh));
    outline(painter, poly, stroke);
}

fn diamond(painter: &egui::Painter, at: egui::Pos2, r: f32, stroke: egui::Stroke) {
    let points = vec![at + egui::vec2(0.0, -r), at + egui::vec2(r, 0.0), at + egui::vec2(0.0, r), at + egui::vec2(-r, 0.0)];
    painter.add(egui::Shape::convex_polygon(points, egui::Color32::from_gray(30), stroke));
}

/// The marker of a picked corner: the shape says as much as the colour.
fn picked_dot(painter: &egui::Painter, at: egui::Pos2, alone: bool) {
    if alone {
        diamond(painter, at, 9.0, egui::Stroke::new(2.4, ALONE));
    } else {
        painter.circle_stroke(at, 11.0, egui::Stroke::new(1.2, LINKED));
        painter.circle_filled(at, 6.5, LINKED);
        painter.circle_stroke(at, 6.5, egui::Stroke::new(1.5, egui::Color32::from_gray(30)));
    }
}

/// Linked or alone, a disc or a diamond. The choice shown when ⌥ is held is the one in force.
fn scope_switch(ui: &mut egui::Ui, alone: bool) -> Option<bool> {
    use tessera_studio_ui::tokens;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(170.0, 28.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 7.0, ui.visuals().extreme_bg_color);
    let mut clicked = None;
    for (i, (value, key, colour, tip)) in [(false, "scope.linked", LINKED, "scope.linked_tip"), (true, "scope.alone", ALONE, "scope.alone_tip")].into_iter().enumerate() {
        let r = egui::Rect::from_min_size(rect.min + egui::vec2(2.0 + 83.0 * i as f32, 2.0), egui::vec2(83.0, 24.0));
        let response = ui.interact(r, ui.scope_id().with(("part_scope", i)), egui::Sense::click()).on_hover_text(t(tip));
        let on = alone == value;
        if on {
            ui.painter().rect_filled(r, 5.0, colour);
        }
        let ink = if on { egui::Color32::from_rgb(26, 26, 31) } else { tokens::text::SECONDARY };
        let mark = r.left_center() + egui::vec2(16.0, 0.0);
        if value {
            let points = vec![mark + egui::vec2(0.0, -5.0), mark + egui::vec2(5.0, 0.0), mark + egui::vec2(0.0, 5.0), mark + egui::vec2(-5.0, 0.0)];
            ui.painter().add(egui::Shape::closed_line(points, egui::Stroke::new(1.6, ink)));
        } else {
            ui.painter().circle_filled(mark, 4.5, ink);
        }
        ui.painter().text(r.left_center() + egui::vec2(28.0, 0.0), egui::Align2::LEFT_CENTER, t(key), egui::FontId::proportional(12.0), ink);
        if response.clicked() && !on {
            clicked = Some(value);
        }
    }
    clicked
}

/// How many faces and how many lines stand where the picked corners are.
fn shared_counts(shared: &[Held]) -> (usize, usize) {
    let faces = shared.iter().filter(|h| matches!(h.prim, Prim::Tri { .. } | Prim::Quad { .. })).count();
    (faces, shared.len() - faces)
}

/// What a drag of the picked corner or side will take, in words.
fn scope_note(alone: bool, shared: &[Held]) -> String {
    if alone {
        return t("scope.alone_note");
    }
    match shared_counts(shared) {
        (faces, 0) => ta("scope.linked_faces", &[&faces.to_string()]),
        (faces, lines) => ta("scope.linked_note", &[&faces.to_string(), &lines.to_string()]),
    }
}

/// The bar over the view while a file is being placed.
fn placing_bar(ctx: &egui::Context, area: egui::Rect, placing: &super::place::Placing, actions: &mut Vec<Action>) {
    use super::place::AXES;
    egui::Area::new(egui::Id::NULL.with("part_placing")).pivot(egui::Align2::CENTER_TOP).fixed_pos(egui::pos2(area.center().x, area.top() + 44.0)).order(egui::Order::Middle).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).stroke(egui::Stroke::new(1.0, LINKED)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(ta("place.title", &[&placing.file])).strong());
                ui.add_space(12.0);
                ui.weak(t("place.axis"));
                let labels = [t("place.axis_face"), "X".into(), "Y".into(), "Z".into()];
                let choices: Vec<(&str, bool)> = labels.iter().map(|l| (l.as_str(), true)).collect();
                let current = AXES.iter().position(|a| *a == placing.axis).unwrap_or(0);
                if let Some(i) = tessera_studio_ui::widgets::segmented_sized(ui, egui::vec2(150.0, 26.0), &choices, current) {
                    actions.push(Action::PlaceAxis(AXES[i]));
                }
                ui.add_space(8.0);
                ui.label(ta("place.size", &[&placing.radius.to_string(), &placing.height.to_string()]));
                ui.add_space(12.0);
                if ui.button(t("place.cancel")).clicked() {
                    actions.push(Action::CancelPlacing);
                }
            });
        });
    });
}

/// The overlay of every view of the part, the labels of the views and the chips to change the layout.
pub(super) fn overlay(ui: &egui::Ui, rect: egui::Rect, p: &Panels, ppp: f32, actions: &mut Vec<Action>) {
    let all = [rect.min.x * ppp, rect.min.y * ppp, rect.width() * ppp, rect.height() * ppp];
    let layout = if p.comparing { ViewLayout::Compare } else { p.layout };
    for (i, slot) in view_slots(layout, p.views, p.camera, all).into_iter().enumerate() {
        let r = egui::Rect::from_min_size(egui::pos2(slot.rect[0] / ppp, slot.rect[1] / ppp), egui::vec2(slot.rect[2] / ppp, slot.rect[3] / ppp));
        match p.draft.filter(|_| p.comparing) {
            Some(draft) => compare_view(ui, r, draft, &slot.camera, ppp, i == 1),
            None => {
                super::guides_ui::picture(ui, r, p, slot.kind, &slot.camera, ppp, actions);
                overlay_view(ui, r, p, &slot.camera, slot.kind, ppp);
                if *p.rulers {
                    super::guides_ui::rulers(ui, r, p, &slot.camera, ppp);
                }
                super::guides_ui::view_menu(ui, r, i, slot.kind, actions);
                if *p.plate && slot.kind == ViewKind::Persp {
                    super::plate::badge(ui, r, p.extent);
                }
            }
        }
        if layout != ViewLayout::One {
            ui.painter().rect_stroke(r, 0.0, egui::Stroke::new(1.0, egui::Color32::from_white_alpha(40)), egui::StrokeKind::Inside);
            if p.comparing {
                ui.painter_at(r).text(r.left_bottom() + egui::vec2(10.0, -8.0), egui::Align2::LEFT_BOTTOM, t(slot.label), egui::FontId::proportional(12.0), egui::Color32::from_gray(235));
            }
        }
    }
    if p.comparing {
        return;
    }
    // the layout chips, top right of the whole area
    let layouts = [(ViewLayout::One, "1"), (ViewLayout::Two, "1 | 2"), (ViewLayout::Quad, "2 x 2")];
    let choices: Vec<(&str, bool)> = layouts.iter().map(|(_, l)| (*l, true)).collect();
    let current = layouts.iter().position(|(l, _)| *l == p.layout).unwrap_or(0);
    egui::Area::new(egui::Id::NULL.with("part_layout")).fixed_pos(egui::pos2((rect.right() - 200.0).max(rect.left() + 8.0), rect.top() + if *p.rulers { 24.0 } else { 8.0 })).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        if let Some(i) = tessera_studio_ui::widgets::segmented_sized(ui, egui::vec2(190.0, 26.0), &choices, current) {
            actions.push(Action::SetLayout(layouts[i].0));
        }
    });
}

/// What differs, outlined: on the saved side what goes, on the draft side what comes.
fn compare_view(ui: &egui::Ui, rect: egui::Rect, draft: &crate::recovery::Draft, cam: &Camera, ppp: f32, drafted: bool) {
    let painter = ui.painter_at(rect);
    let px = [rect.min.x * ppp, rect.min.y * ppp, rect.width() * ppp, rect.height() * ppp];
    let at = |q: &P3| project(cam, px, *q).map(|s| egui::pos2(s[0] / ppp, s[1] / ppp));
    let colour = if drafted { egui::Color32::from_rgb(61, 187, 97) } else { egui::Color32::from_rgb(229, 72, 77) };
    let lines: Vec<&str> = draft.diff.iter().map(|c| if drafted { c.new.as_str() } else { c.old.as_str() }).filter(|l| !l.is_empty()).collect();
    for (_, prim) in PartDoc::from_text(&lines.join("\n")).prims() {
        let Some(poly) = prim.points().iter().map(at).collect::<Option<Vec<_>>>() else { continue };
        match prim {
            Prim::Tri { .. } | Prim::Quad { .. } => {
                face(&painter, &poly, colour.gamma_multiply(0.25), egui::Stroke::new(2.0, colour));
            }
            Prim::Line { .. } | Prim::Cond { .. } => {
                painter.line_segment([poly[0], poly[1]], egui::Stroke::new(2.5, colour));
            }
            Prim::Ref { matrix, .. } => {
                if let Some(o) = at(&[matrix[3], matrix[7], matrix[11]]) {
                    painter.circle_stroke(o, 9.0, egui::Stroke::new(2.5, colour));
                }
            }
        }
    }
}

/// The lines that differ, under the two views.
fn differences(ui: &mut egui::Ui, draft: &crate::recovery::Draft) {
    use crate::recovery::Sign;
    ui.label(egui::RichText::new(ta("recover.differences", &[&draft.summary()])).strong());
    egui::ScrollArea::vertical().id_salt("draft_diff").auto_shrink([false, false]).show_rows(ui, 18.0, draft.diff.len(), |ui, rows| {
        for c in &draft.diff[rows] {
            let (mark, colour, text) = match c.sign {
                Sign::Added => ("+", egui::Color32::from_rgb(61, 187, 97), c.new.clone()),
                Sign::Removed => ("−", egui::Color32::from_rgb(229, 72, 77), c.old.clone()),
                Sign::Changed => ("~", egui::Color32::from_rgb(255, 179, 0), format!("{}   →   {}", c.old, c.new)),
            };
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(mark).monospace().color(colour));
                ui.add(egui::Label::new(egui::RichText::new(text).monospace().size(11.0)).truncate());
            });
        }
    });
}

/// The banner over the views: the draft waiting, the draft being looked at, or looking only.
fn banners(ctx: &egui::Context, area: egui::Rect, p: &Panels, actions: &mut Vec<Action>) {
    use crate::recovery::{banner, Tone};
    let name = p.title.split(" · ").next().unwrap_or_default().trim_end_matches(" *");
    match p.draft {
        Some(draft) if p.comparing => {
            let buttons = [t("recover.yes"), t("recover.discard"), t("recover.close")];
            match banner(ctx, area, Tone::Preview, &t("recover.preview"), &t("recover.preview_text"), &buttons, Some(0)) {
                Some(0) => actions.push(Action::TakeDraft),
                Some(1) => actions.push(Action::IgnoreDraft),
                Some(2) => actions.push(Action::CompareDraft(false)),
                _ => {}
            }
            let _ = draft;
        }
        Some(draft) => {
            let text = ta("recover.banner_text", &[&draft.age(), &draft.summary()]);
            let buttons = [t("recover.look"), t("recover.yes"), t("recover.no")];
            match banner(ctx, area, Tone::Draft, &ta("recover.banner", &[name]), &text, &buttons, Some(1)) {
                Some(0) => actions.push(Action::CompareDraft(true)),
                Some(1) => actions.push(Action::TakeDraft),
                Some(2) => actions.push(Action::IgnoreDraft),
                _ => {}
            }
        }
        None if p.locked && banner(ctx, area, Tone::Locked, &t("lock.banner"), &t("lock.text"), &[t("lock.allow")], None).is_some() => actions.push(Action::SetLocked(false)),
        None => {}
    }
}

/// The line being drawn: its points, the stretch to the cursor and what the cursor catches.
fn drawing_view(painter: &egui::Painter, draw: &super::drawing::Draw, cam: &Camera, px: [f32; 4], ppp: f32) {
    use super::drawing::Snap;
    let amber = egui::Color32::from_rgb(255, 179, 0);
    let at = |q: P3| project(cam, px, q).map(|s| egui::pos2(s[0] / ppp, s[1] / ppp));
    let placed: Vec<egui::Pos2> = draw.points.iter().filter_map(|q| at(*q)).collect();
    let mut path = placed.clone();
    let hover = draw.hover.and_then(|(q, kind)| at(q).map(|s| (s, kind)));
    path.extend(hover.map(|(s, _)| s));
    let stroke = egui::Stroke::new(1.8, amber);
    if draw.code == 5 && path.len() > 2 {
        // the edge, then its two control points
        painter.line_segment([path[0], path[1]], stroke);
        for c in &path[2..] {
            painter.line_segment([path[0].lerp(path[1], 0.5), *c], egui::Stroke::new(1.0, amber.gamma_multiply(0.6)));
        }
    } else {
        for w in path.windows(2) {
            painter.line_segment([w[0], w[1]], stroke);
        }
        if draw.needed() > 2 && path.len() > 2 {
            painter.line_segment([path[path.len() - 1], path[0]], egui::Stroke::new(1.0, amber.gamma_multiply(0.6)));
        }
    }
    for s in &placed {
        painter.circle_filled(*s, 4.5, amber);
    }
    match hover {
        Some((s, Snap::Corner)) => {
            painter.circle_stroke(s, 9.0, egui::Stroke::new(2.0, amber));
        }
        Some((s, Snap::Edge)) => {
            painter.rect_stroke(egui::Rect::from_center_size(s, egui::vec2(11.0, 11.0)), 0.0, egui::Stroke::new(2.0, amber), egui::StrokeKind::Middle);
        }
        Some((s, Snap::Grid)) => {
            painter.line_segment([s - egui::vec2(7.0, 0.0), s + egui::vec2(7.0, 0.0)], egui::Stroke::new(1.0, egui::Color32::WHITE));
            painter.line_segment([s - egui::vec2(0.0, 7.0), s + egui::vec2(0.0, 7.0)], egui::Stroke::new(1.0, egui::Color32::WHITE));
        }
        // the middle of an edge: a triangle
        Some((s, Snap::Middle)) => {
            painter.add(egui::Shape::closed_line(vec![s + egui::vec2(0.0, -8.0), s + egui::vec2(7.0, 5.0), s + egui::vec2(-7.0, 5.0)], egui::Stroke::new(2.0, amber)));
        }
        // the middle of a face or of a sub-file: a ringed cross
        Some((s, Snap::Centre)) => {
            painter.circle_stroke(s, 7.0, egui::Stroke::new(1.5, amber));
            painter.line_segment([s - egui::vec2(10.0, 0.0), s + egui::vec2(10.0, 0.0)], egui::Stroke::new(1.0, amber));
            painter.line_segment([s - egui::vec2(0.0, 10.0), s + egui::vec2(0.0, 10.0)], egui::Stroke::new(1.0, amber));
        }
        Some((s, Snap::Guide)) => {
            painter.circle_stroke(s, 5.0, egui::Stroke::new(2.0, egui::Color32::from_rgb(79, 195, 247)));
        }
        None => {}
    }
}

/// The length of each stretch of a path, written at its middle. A stretch seen end on, or hidden
/// behind another of the same place on screen, is left out.
fn lengths(painter: &egui::Painter, path: &[P3], cam: &Camera, px: [f32; 4], ppp: f32) {
    let mut taken: Vec<egui::Pos2> = Vec::new();
    for w in path.windows(2) {
        let (Some(a), Some(b)) = (project(cam, px, w[0]), project(cam, px, w[1])) else { continue };
        if (a[0] - b[0]).hypot(a[1] - b[1]) / ppp < 30.0 {
            continue;
        }
        let at = egui::pos2((a[0] + b[0]) * 0.5 / ppp, (a[1] + b[1]) * 0.5 / ppp);
        if taken.iter().any(|t| t.distance(at) < 18.0) {
            continue;
        }
        taken.push(at);
        let l: f64 = (0..3).map(|k| (w[1][k] - w[0][k]).powi(2)).sum::<f64>().sqrt();
        let text = painter.layout_no_wrap(format!("{}", (l * 100.0).round() / 100.0), egui::FontId::proportional(12.0), egui::Color32::WHITE);
        let r = egui::Rect::from_center_size(at, text.size() + egui::vec2(8.0, 4.0));
        painter.rect_filled(r, 4.0, egui::Color32::from_black_alpha(190));
        painter.galley(r.min + egui::vec2(4.0, 2.0), text, egui::Color32::WHITE);
    }
}

/// Above this many corners the unselected ones are drawn lightly.
const CROWDED: usize = 3000;
/// Size, in points, of the screen square that holds one dot of a crowded part.
const DOT_SPOT: f32 = 6.0;

fn overlay_view(ui: &egui::Ui, rect: egui::Rect, p: &Panels, cam: &Camera, kind: ViewKind, ppp: f32) {
    let painter = ui.painter_at(rect);
    let px = [rect.min.x * ppp, rect.min.y * ppp, rect.width() * ppp, rect.height() * ppp];
    let to_ui = |s: [f32; 2]| egui::pos2(s[0] / ppp, s[1] / ppp);
    let amber = egui::Color32::from_rgb(255, 179, 0);
    let seen = super::occlude::Occlusion::new(cam, px, &p.surfaces);
    if *p.plate {
        super::plate::paint(ui, rect, p.extent, cam, ppp, kind, &seen);
    }
    // the origin, 0/0/0: three short axes of a fixed size on screen (Y up is -Y in LDraw) and a dot
    if let Some(o) = project(cam, px, [0.0; 3]) {
        let o_ui = to_ui(o);
        let colours = [egui::Color32::from_rgb(0xFF, 0x6B, 0x6B), egui::Color32::from_rgb(0x5C, 0xD6, 0x8A), egui::Color32::from_rgb(0x64, 0xA8, 0xFF)];
        for (k, colour) in colours.into_iter().enumerate() {
            let mut unit = [0.0; 3];
            unit[k] = if k == 1 { -10.0 } else { 10.0 };
            if let Some(q) = project(cam, px, unit) {
                let d = egui::vec2(q[0] - o[0], q[1] - o[1]);
                if d.length() > 1e-3 {
                    let end = o_ui + d.normalized() * 26.0;
                    painter.line_segment([o_ui, end], egui::Stroke::new(2.0, colour));
                    painter.circle_filled(end, 2.5, colour);
                }
            }
        }
        painter.circle_filled(o_ui, 4.5, egui::Color32::WHITE);
        painter.circle_stroke(o_ui, 4.5, egui::Stroke::new(1.2, egui::Color32::from_gray(30)));
    }
    if let Some(d) = p.tool.as_ref() {
        // the tool's preview: what goes in red, what comes in green
        let (red, green) = (egui::Color32::from_rgb(235, 87, 87), egui::Color32::from_rgb(76, 217, 100));
        for (prims, colour, width) in [(&d.preview.gone, red, 2.0), (&d.preview.new, green, 2.5)] {
            for prim in prims {
                let Some(poly) = prim.points().iter().map(|q| project(cam, px, *q).map(to_ui)).collect::<Option<Vec<_>>>() else { continue };
                match prim {
                    Prim::Tri { .. } | Prim::Quad { .. } => {
                        face(&painter, &poly, colour.gamma_multiply(0.18), egui::Stroke::new(width, colour));
                    }
                    Prim::Line { .. } | Prim::Cond { .. } => {
                        painter.line_segment([poly[0], poly[1]], egui::Stroke::new(width, colour));
                    }
                    Prim::Ref { .. } => {}
                }
            }
        }
    }
    if let Some(draw) = p.draw {
        drawing_view(&painter, draw, cam, px, ppp);
        let mut path = draw.points.clone();
        path.extend(draw.hover.map(|(q, _)| q));
        // the two control points of a conditional line have no length to tell
        if draw.code == 5 {
            path.truncate(2);
        }
        if path.len() > 2 && path.len() == draw.needed() {
            path.push(path[0]);
        }
        lengths(&painter, &path, cam, px, ppp);
        if let Some(at) = draw.hover.filter(|_| !draw.typed.is_empty()).and_then(|(q, _)| project(cam, px, q)) {
            let text = painter.layout_no_wrap(format!("{} LDU", draw.typed), egui::FontId::proportional(13.0), egui::Color32::WHITE);
            let r = egui::Rect::from_min_size(egui::pos2(at[0] / ppp + 14.0, at[1] / ppp + 12.0), text.size() + egui::vec2(14.0, 8.0));
            painter.rect_filled(r, 5.0, egui::Color32::from_black_alpha(215));
            painter.rect_stroke(r, 5.0, egui::Stroke::new(1.5, amber), egui::StrokeKind::Inside);
            painter.galley(r.min + egui::vec2(7.0, 4.0), text, egui::Color32::WHITE);
        }
    } else if let Some(prim) = p.selected.filter(|_| p.also.is_empty()).and_then(|id| p.doc.get(id)) {
        let mut path = prim.points();
        match prim {
            Prim::Line { .. } | Prim::Cond { .. } => path.truncate(2),
            Prim::Tri { .. } | Prim::Quad { .. } => path.push(path[0]),
            Prim::Ref { .. } => path.clear(),
        }
        lengths(&painter, &path, cam, px, ppp);
    }
    // what the dragged part is level with: a line from its middle to the origin or the corner
    let magenta = egui::Color32::from_rgb(255, 64, 200);
    for g in p.align {
        if let (Some(a), Some(b)) = (project(cam, px, g[0]), project(cam, px, g[1])) {
            painter.line_segment([to_ui(a), to_ui(b)], egui::Stroke::new(1.5, magenta));
            for end in [a, b] {
                painter.circle_filled(to_ui(end), 3.5, magenta);
            }
        }
    }
    if let Some(m) = p.marquee {
        let r = egui::Rect::from_two_pos(to_ui([m[0], m[1]]), to_ui([m[2], m[3]]));
        painter.rect_filled(r, 0.0, amber.gamma_multiply(0.12));
        painter.rect_stroke(r, 0.0, egui::Stroke::new(1.0, amber), egui::StrokeKind::Inside);
    }
    // A large part has tens of thousands of corners: a circle for each is millions of vertices a
    // frame. There the unselected ones are small squares of one mesh, one for each spot of the
    // screen, and what is selected is drawn over them.
    let crowded = p.doc.prims().map(|(_, q)| q.points().len()).sum::<usize>() > CROWDED;
    if crowded {
        let mut taken = std::collections::HashSet::new();
        let mut dots = egui::Mesh::default();
        for (id, prim) in p.doc.prims().filter(|(id, _)| !p.hidden.contains(id)) {
            if Some(id) == p.selected || p.also.contains(&id) {
                continue;
            }
            for q in prim.points() {
                let Some(at) = project(cam, px, q).map(to_ui).filter(|at| rect.contains(*at) && seen.shows(q)) else { continue };
                if taken.insert(((at.x / DOT_SPOT) as i32, (at.y / DOT_SPOT) as i32)) {
                    dots.add_colored_rect(egui::Rect::from_center_size(at, egui::vec2(3.0, 3.0)), egui::Color32::from_rgb(235, 235, 235));
                }
            }
        }
        painter.add(dots);
    }
    for (id, prim) in p.doc.prims() {
        if p.hidden.contains(&id) {
            continue;
        }
        if p.shading == Shading::Wire && matches!(prim, Prim::Tri { .. } | Prim::Quad { .. }) {
            // wireframe: the surfaces are not drawn, so their outlines are
            if let Some(poly) = prim.points().iter().map(|q| project(cam, px, *q).map(to_ui)).collect::<Option<Vec<_>>>() {
                outline(&painter, &poly, egui::Stroke::new(1.0, egui::Color32::from_gray(225)));
            }
        }
        let sel = Some(id) == p.selected || p.also.contains(&id);
        // what stands where the picked corner or side is, and will follow
        let follows = !p.alone && !sel && p.shared.iter().any(|h| h.id == id);
        if follows && matches!(prim, Prim::Tri { .. } | Prim::Quad { .. }) {
            if let Some(poly) = prim.points().iter().map(|q| project(cam, px, *q).map(to_ui)).collect::<Option<Vec<_>>>() {
                outline(&painter, &poly, egui::Stroke::new(1.0, LINKED.gamma_multiply(0.7)));
            }
        }
        if crowded && !sel {
            continue;
        }
        let pts = prim.points();
        let screen: Vec<Option<egui::Pos2>> = pts.iter().map(|q| project(cam, px, *q).map(to_ui)).collect();
        let side = p.side.filter(|_| sel);
        if sel {
            if let Some(poly) = screen.iter().copied().collect::<Option<Vec<_>>>() {
                let amber = if p.alone { ALONE } else { amber };
                match prim {
                    // a side picked: that side alone is lit
                    Prim::Tri { .. } | Prim::Quad { .. } if side.is_some() => {
                        let i = side.unwrap_or(0) % poly.len();
                        outline(&painter, &poly, egui::Stroke::new(1.0, amber.gamma_multiply(0.6)));
                        painter.line_segment([poly[i], poly[(i + 1) % poly.len()]], egui::Stroke::new(5.0, amber));
                    }
                    Prim::Tri { .. } | Prim::Quad { .. } => {
                        // among the colours of the facets a veil would not be seen
                        let (fill, line) = if p.shading == Shading::Facets { (amber, egui::Stroke::new(2.4, egui::Color32::WHITE)) } else { (amber.gamma_multiply(0.25), egui::Stroke::new(2.0, amber)) };
                        face(&painter, &poly, fill, line);
                    }
                    Prim::Line { .. } => {
                        painter.line_segment([poly[0], poly[1]], egui::Stroke::new(2.5, amber));
                    }
                    Prim::Cond { .. } => {
                        painter.line_segment([poly[0], poly[1]], egui::Stroke::new(2.5, amber));
                        for c in &poly[2..] {
                            painter.line_segment([poly[0].lerp(poly[1], 0.5), *c], egui::Stroke::new(1.0, amber.gamma_multiply(0.6)));
                        }
                    }
                    Prim::Ref { .. } => {}
                }
            }
        }
        for (i, s) in screen.iter().enumerate() {
            let Some(s) = s else { continue };
            // behind the surfaces, only the selected line keeps its handles
            if !sel && !seen.shows(pts[i]) {
                continue;
            }
            let control = matches!(prim, Prim::Cond { .. }) && i >= 2;
            // the picked corner, or an end of the picked side
            let picked = sel && (p.vertex == Some(i) || side.is_some_and(|k| i == k || i == (k + 1) % pts.len()));
            let (r, fill) = if sel { (4.5, if p.alone { ALONE } else { amber }) } else { (2.5, egui::Color32::from_rgb(235, 235, 235)) };
            if picked {
                picked_dot(&painter, *s, p.alone);
            } else if control {
                painter.rect_filled(egui::Rect::from_center_size(*s, egui::vec2(r * 1.6, r * 1.6)), 0.0, fill);
            } else {
                painter.circle_filled(*s, r, fill);
                painter.circle_stroke(*s, r, egui::Stroke::new(1.0, egui::Color32::from_gray(30)));
            }
            if sel {
                painter.text(*s + egui::vec2(8.0, -8.0), egui::Align2::LEFT_BOTTOM, i.to_string(), egui::FontId::proportional(12.0), egui::Color32::WHITE);
            }
        }
    }
    // what a drag of the picked corner or side will take, said beside it
    if let (Some(id), true) = (p.selected, p.vertex.is_some() || p.side.is_some()) {
        let i = p.vertex.or(p.side).unwrap_or(0);
        if let Some(at) = p.doc.get(id).and_then(|q| q.points().get(i).copied()).and_then(|q| project(cam, px, q)).map(to_ui) {
            super::place::note(&painter, at, scope_note(p.alone, &p.shared), if p.alone { ALONE } else { LINKED });
        }
    }
    super::edges::paint(&painter, p, cam, px, ppp);
    if let Some(placing) = p.placing {
        super::place::draw(&painter, ppp, cam, px, placing);
    }
    if let Some((tool, gizmo, Some(at))) = p.manipulator {
        if tool == super::manipulate::Manip::Scale {
            super::manipulate::draw_handles(&painter, ppp, cam, px, at);
        } else {
            let view = super::manipulate::gizmo_view(*cam, px);
            crate::part_gizmo::draw(&painter, ppp, &view, super::manipulate::world(at), gizmo);
        }
    }
}

/// Lays the panels out. Returns the actions requested and the free area for the 3D view (points).
pub(super) fn draw(ctx: &egui::Context, input: egui::RawInput, p: &mut Panels) -> (egui::FullOutput, Vec<Action>, [f32; 4]) {
    let mut actions = Vec::new();
    let mut viewport = [0.0; 4];
    let ppp = ctx.pixels_per_point();
    let output = ctx.run_ui(input, |ui| {
        crate::perf::overlay(ui.ctx());
        let headed = p.shell.as_ref().is_some_and(|s| s.enabled);
        if let Some(sh) = p.shell.as_deref_mut() {
            // the part editor edits lines and points, not placed parts
            sh.disabled = &["edit.rotate"];
            // the title carries the file's name, then ` *` when unsaved, then a lock
            sh.part_name = p.title.split(" · ").next().unwrap_or_default().trim_end_matches(" *").to_string();
            sh.part_dirty = p.title.split(" · ").next().is_some_and(|n| n.ends_with(" *"));
            crate::shell::bar(ui, sh, Some(&mut *p.dock));
        }
        use tessera_studio_ui::topbar as bar;
        bar::actions(ui, "top", |ui| {
            if !headed {
                bar::title(ui, &p.title);
            }
            if let Some((origin, what)) = p.origin {
                let col = origin.colour();
                let label = t(origin.tag_key());
                egui::Frame::new().fill(col.gamma_multiply(0.19)).corner_radius(10.0).inner_margin(egui::Margin::symmetric(8, 1)).show(ui, |ui| {
                    ui.label(egui::RichText::new(format!("●  {label}")).size(10.5).strong().color(col));
                });
                bar::muted(ui, what.as_str());
                // a part chosen from a model: close it, and the choice of the part comes back
                if bar::button(ui, &t("part.change"), true, false) {
                    if let Some(sh) = p.shell.as_deref_mut() {
                        sh.part_close = true;
                    }
                }
            }
            bar::separator(ui);
            if bar::button(ui, &t("top.undo"), p.can_undo, false) {
                actions.push(Action::Undo);
            }
            if bar::button(ui, &t("top.redo"), p.can_redo, false) {
                actions.push(Action::Redo);
            }
            if cfg!(target_arch = "wasm32") && bar::button(ui, &t("top.open"), true, false) {
                actions.push(Action::Open);
            }
            if !headed && bar::button(ui, &t("top.save"), true, true) {
                actions.push(Action::Save);
            }
            bar::separator(ui);
            bar::muted(ui, tn("top.lines", p.doc.len(), &[]));
            let problems = p.issues.len() + if p.read_only { 0 } else { p.doc.unreadable().len() };
            if problems > 0 {
                ui.colored_label(egui::Color32::LIGHT_RED, tn("top.problems", problems, &[]));
            }
            bar::right(ui, |ui| {
                egui::ComboBox::from_id_salt("lang").selected_text(i18n::LANGUAGES[i18n::language()].1).show_ui(ui, |ui| {
                    for (i, l) in i18n::LANGUAGES.iter().enumerate() {
                        if ui.selectable_label(i18n::language() == i, l.1).clicked() {
                            i18n::set_language(i);
                        }
                    }
                });
                bar::caption(ui, &t("lang.label"));
            });
        });
        bar::options(ui, "part_options", |ui| {
            // what a click or a rectangle catches, as in the mockup's toolbar (keys 0 to 4)
            // a narrow window: shorter segments, no captions, so that nothing is cut off
            let narrow = ui.ctx().content_rect().width() < 1600.0;
            let gap = if narrow { 8.0 } else { 16.0 };
            let modes = [(PickMode::Auto, "pick.short.auto"), (PickMode::Vertex, "pick.short.vertex"), (PickMode::Edge, "pick.short.edge"), (PickMode::Face, "pick.short.face"), (PickMode::Sub, "pick.short.sub")];
            let pick_icons: [fn(&egui::Painter, egui::Pos2, egui::Color32); 5] = [icon_auto, icon_vertex, icon_edge, icon_face, icon_sub];
            let tips: Vec<String> = modes.iter().map(|(_, k)| t(k)).collect();
            let current = modes.iter().position(|(m, _)| *m == p.pick_mode).unwrap_or(0);
            if let Some(i) = icon_group(ui, &pick_icons, &tips, current) {
                actions.push(Action::PickMode(modes[i].0));
            }
            ui.add_space(gap);
            if !narrow {
                bar::caption(ui, &t("top.move"));
            }
            if let Some(alone) = scope_switch(ui, p.alone) {
                actions.push(Action::SetAlone(alone));
            }
            ui.add_space(gap);
            if !narrow {
                bar::caption(ui, &t("top.render"));
            }
            let modes = [(Shading::Solid, "top.render.solid"), (Shading::Wire, "top.render.wire"), (Shading::Bfc, "top.render.bfc"), (Shading::Facets, "top.render.facets")];
            let render_icons: [fn(&egui::Painter, egui::Pos2, egui::Color32); 4] = [icon_solid, icon_wire, icon_bfc, icon_facets];
            let tips: Vec<String> = modes.iter().map(|(_, k)| t(k)).collect();
            let current = modes.iter().position(|(m, _)| *m == p.shading).unwrap_or(0);
            if let Some(i) = icon_group(ui, &render_icons, &tips, current) {
                actions.push(Action::SetShading(modes[i].0));
            }
            let outlined = p.outlines || p.shading == Shading::Wire;
            let lit = outlined;
            if ui.add_enabled_ui(p.shading != Shading::Wire, |ui| tessera_studio_ui::widgets::icon_toggle(ui, 28.0, lit, icon_outlines).on_hover_text(t("top.outlines"))).inner.clicked() {
                actions.push(Action::SetOutlines(!outlined));
            }
            ui.add_space(gap);
            if !narrow {
                bar::caption(ui, &t("top.grid"));
            }
            let grid_text = |g: f64| if g > 0.0 { ta("top.grid_value", &[&g.to_string()]) } else { t("top.grid_free") };
            egui::ComboBox::from_id_salt("grid").selected_text(grid_text(*p.grid)).show_ui(ui, |ui| {
                for g in GRIDS {
                    ui.selectable_value(p.grid, g, grid_text(g));
                }
            });
            ui.add_space(gap.min(10.0));
            if tessera_studio_ui::widgets::icon_toggle(ui, 28.0, *p.snapping, icon_magnet).on_hover_text(format!("{} · {}", t("top.snap"), t("top.snap_tip"))).clicked() {
                *p.snapping = !*p.snapping;
            }
            ui.menu_button(t("top.magnets"), |ui| {
                let m = &mut *p.magnets;
                for (on, key) in [(&mut m.corner, "magnet.corner"), (&mut m.middle, "magnet.middle"), (&mut m.face, "magnet.face"), (&mut m.piece, "magnet.piece"), (&mut m.edge, "magnet.edge"), (&mut m.guides, "magnet.guides")] {
                    ui.checkbox(on, t(key));
                }
                ui.separator();
                ui.checkbox(p.rulers, t("top.rulers"));
            });
            // the plate under the part: none, its lines through 0/0/0 (corner), or 0/0/0 in the middle of a cell
            let labels = [t("plate.none"), t("plate.origin_corner"), t("plate.origin_centre")];
            let choices = [(labels[0].as_str(), true), (labels[1].as_str(), true), (labels[2].as_str(), true)];
            let now = if !*p.plate { 0 } else if super::plate::centred() { 2 } else { 1 };
            if let Some(i) = tessera_studio_ui::widgets::segmented_sized(ui, egui::vec2(210.0, 28.0), &choices, now) {
                *p.plate = i != 0;
                if i != 0 {
                    super::plate::set_centred(i == 2);
                }
            }
        });
        // the bar of the chosen tool, under the general one (mockup 33)
        let manipulating = p.manipulator.map(|(m, ..)| m);
        if !p.locked && (p.draw.is_some() || manipulating.is_some()) {
            use super::manipulate::Manip;
            bar::options(ui, "part_tool_options", |ui| {
                let (key, hint) = match (manipulating, p.draw) {
                    (Some(Manip::Move), _) => ("part.tool_move", None),
                    (Some(Manip::Rotate), _) => ("part.tool_rotate", None),
                    (Some(Manip::Scale), _) => ("part.tool_scale", None),
                    (None, Some(d)) => (d.name(), Some(ta("draw.point_of", &[&(d.points.len() + 1).to_string(), &d.needed().to_string()]))),
                    _ => return,
                };
                let name = t(key);
                bar::title(ui, name.split(" (").next().unwrap_or(&name).split(" · ").next().unwrap_or(&name));
                ui.add_space(14.0);
                if let Some(h) = hint {
                    ui.label(egui::RichText::new(h).size(12.0).color(egui::Color32::from_rgb(0x6C, 0xA6, 0xFF)));
                } else {
                ui.add_space(10.0);
                {
                bar::caption(ui, &t("top.pivot"));
            }
            let pivot_text = |origin: bool| t(if origin { "top.pivot_origin" } else { "top.pivot_selection" });
            egui::ComboBox::from_id_salt("pivot").selected_text(pivot_text(*p.origin_pivot)).show_ui(ui, |ui| {
                for origin in [false, true] {
                    ui.selectable_value(p.origin_pivot, origin, pivot_text(origin));
                }
            });
                    if manipulating == Some(Manip::Rotate) {
                        bar::caption(ui, &t("top.angle"));
                        egui::ComboBox::from_id_salt("ring_step").selected_text(format!("{}°", p.ring_step)).width(70.0).show_ui(ui, |ui| {
                            for a in [1.0, 5.0, 15.0, 30.0, 45.0, 90.0] {
                                ui.selectable_value(p.ring_step, a, format!("{a}°"));
                            }
                        });
                        ui.add_space(10.0);
                    }
                    bar::muted(ui, t(match manipulating { Some(Manip::Rotate) => "part.tool_hint_rotate", Some(Manip::Scale) => "part.tool_hint_scale", _ => "part.tool_hint_move" }));
                }
            });
        }
        super::primgen::window(ui.ctx(), p.primgen_open, &mut actions);
        let corner = p.selected.zip(p.vertex).and_then(|(id, i)| p.doc.get(id).and_then(|q| q.points().get(i).copied()));
        super::origin::window(ui.ctx(), p.origin_open, p.extent, corner, &mut actions);
        if let Some(dialog) = p.tool.as_mut() {
            let (apply, close) = super::ops::window(ui.ctx(), dialog, p.doc, &p.selection, p.revision);
            if apply {
                actions.push(Action::RunTool);
            }
            if close {
                actions.push(Action::CloseTool);
            }
        }
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                // the facts, as pills (a click on the problems opens their panel)
                let picked = p.selection.prims.len();
                if picked > 0 {
                    status_pill(ui, tn("part.status_selection", picked, &[]), None);
                }
                if *p.grid > 0.0 {
                    status_pill(ui, ta("part.status_grid", &[&p.grid.to_string()]), None);
                }
                let problems = p.issues.len() + if p.read_only { 0 } else { p.doc.unreadable().len() };
                if problems > 0 && status_pill(ui, tn("top.problems", problems, &[]), Some(tessera_studio_ui::tokens::state::WARN)) {
                    p.dock.open("problems");
                }
                status_pill(ui, tn("top.lines", p.doc.len(), &[]), None);
                ui.label(egui::RichText::new(match p.draw {
                    _ if p.placing.is_some() => t("place.hint"),
                    Some(draw) => ta("draw.hint", &[&t(draw.name()), &(draw.points.len() + 1).to_string(), &draw.needed().to_string()]),
                    None if p.status.is_empty() => t("status.hint"),
                    None => p.status.to_string(),
                }).size(11.0).color(tessera_studio_ui::tokens::text::SECONDARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), crate::perf::status_item);
            });
        });
        if let Some(draft) = p.draft.filter(|_| p.comparing) {
            // looking at the draft: the two views and what differs, nothing else
            egui::Panel::bottom("draft_diff_panel").resizable(true).default_size(180.0).show(ui, |ui| differences(ui, draft));
        } else if p.read_only {
            egui::Panel::right("side").size_range(280.0..=640.0).default_size(340.0).show(ui, |ui| {
                ui.heading(t("model.heading"));
                ui.label(t("model.readonly"));
                ui.weak(tn("top.lines", p.doc.len(), &[]));
            });
        } else {
            // the panels live in the dock, like the model editor's: the tree and the text on the left, the rest on the right
            if !p.locked {
                tool_rail(ui, p, &mut actions);
            }
            let mut dock = std::mem::replace(p.dock, crate::dock::Dock::new(Vec::new()));
            if p.force_header {
                dock.open("header");
            }
            dock.show(ui, |ui, id| {
                // looking only: the tree stays usable, what edits is greyed
                if p.locked && id != "contents" {
                    ui.disable();
                }
                panel(ui, id, p, &mut actions)
            });
            *p.dock = dock;
        }
        let r = ui.available_rect_before_wrap();
        viewport = [r.min.x, r.min.y, r.width(), r.height()];
        p.view.show(ui, r, None);
        if r.width() > 1.0 && r.height() > 1.0 && !p.read_only {
            overlay(ui, r, p, ppp, &mut actions);
            if let Some(placing) = p.placing {
                placing_bar(ui.ctx(), r, placing, &mut actions);
            }
            banners(ui.ctx(), r, p, &mut actions);
        }
    });
    (output, actions, viewport)
}

/// What the part's panels show: one arm per dock item (see `dock::part_dock`).
fn panel(ui: &mut egui::Ui, id: &str, p: &mut Panels, actions: &mut Vec<Action>) {
    match id {
        "size" => super::plate::panel(ui, p.extent),
        "contents" => contents(ui, p, actions),
        "props" => properties(ui, p, actions),
        "subfile" => subfile(ui, p, actions),
        "refimage" => super::guides_ui::reference(ui, p, actions),
        "header" => header_tabs(ui, p, actions),
        "ops" => operations(ui, actions),
        "problems" => problems(ui, p, actions),
        "text" => text_panel(ui, p, actions),
        "primgen" if ui.button(t("tab.part_primgen")).clicked() => *p.primgen_open = true,
        _ => {}
    }
}

/// The file panel's three tabs (mockup 32): the card, the text and the problems, the last two as in their own panels.
fn header_tabs(ui: &mut egui::Ui, p: &mut Panels, actions: &mut Vec<Action>) {
    let id = egui::Id::NULL.with("part_file_tab");
    let tab: usize = ui.data(|d| d.get_temp(id)).unwrap_or(0);
    let count = p.issues.len() + p.header_issues.len() + if p.read_only { 0 } else { p.doc.unreadable().len() };
    let names = [t("header.tab_card"), t("header.tab_text"), if count > 0 { ta("header.tab_problems_n", &[&count.to_string()]) } else { t("header.tab_problems") }];
    let choices: Vec<(&str, bool)> = names.iter().map(|n| (n.as_str(), true)).collect();
    if let Some(i) = tessera_studio_ui::widgets::segmented_sized(ui, egui::vec2(ui.available_width().min(300.0), 28.0), &choices, tab) {
        ui.data_mut(|d| d.insert_temp(id, i));
    }
    ui.add_space(6.0);
    match tab {
        1 => text_panel(ui, p, actions),
        2 => problems(ui, p, actions),
        _ => header(ui, p, actions),
    }
}

/// A row of the list of lines: a fold, or a line.
enum Row<'a> {
    Fold { key: String, label: String, count: usize, open: bool },
    Line { id: u64, prim: &'a Prim, name: String, indent: bool },
}

const ROW_HEIGHT: f32 = 24.0;

/// The mark of a kind of line: 0 a sub-file (a cube), 1 a face, 2 an edge.
fn kind_icon(p: &egui::Painter, c: egui::Pos2, kind: u8, color: egui::Color32) {
    let line = egui::Stroke::new(1.3, color);
    let at = |x: f32, y: f32| c + egui::vec2(x, y);
    let path = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(points.iter().map(|q| at(q.0, q.1)).collect(), line));
    };
    match kind {
        0 => {
            path(&[(0.0, -6.0), (6.0, -3.0), (6.0, 3.0), (0.0, 6.0), (-6.0, 3.0), (-6.0, -3.0), (0.0, -6.0)]);
            path(&[(-6.0, -3.0), (0.0, 0.0), (6.0, -3.0)]);
            path(&[(0.0, 0.0), (0.0, 6.0)]);
        }
        1 => path(&[(-6.0, -4.5), (6.0, -4.5), (6.0, 4.5), (-6.0, 4.5), (-6.0, -4.5)]),
        _ => path(&[(-6.0, 5.0), (6.0, -5.0)]),
    }
}

fn kind_of(prim: &Prim) -> u8 {
    match prim {
        Prim::Ref { .. } => 0,
        Prim::Tri { .. } | Prim::Quad { .. } => 1,
        Prim::Line { .. } | Prim::Cond { .. } => 2,
    }
}

/// What the part is made of, and what of it shows.
fn contents(ui: &mut egui::Ui, p: &mut Panels, actions: &mut Vec<Action>) {
    ui.set_max_width(ui.available_width().min(296.0));
    let tab_id = egui::Id::NULL.with("part_contents_tab");
    let mut view: bool = ui.data(|d| d.get_temp(tab_id)).unwrap_or(false);
    ui.horizontal(|ui| {
        if ui.selectable_label(!view, format!("{} · {}", t("part.tab_lines"), p.doc.len())).clicked() {
            view = false;
        }
        if ui.selectable_label(view, t("part.tab_display")).clicked() {
            view = true;
        }
        if !p.hidden.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(ta("part.show_all", &[&p.hidden.len().to_string()])).clicked() {
                    actions.push(Action::ShowAll);
                }
            });
        }
    });
    ui.data_mut(|d| d.insert_temp(tab_id, view));
    if view {
        super::groups::section(ui, p, actions);
    } else {
        lines(ui, p, actions);
    }
}

fn lines(ui: &mut egui::Ui, p: &mut Panels, actions: &mut Vec<Action>) {
    // which kinds the list leaves out, and which folds are closed (or opened, for the sub-files)
    let kinds_id = egui::Id::NULL.with("part_kinds_off");
    let folds_id = egui::Id::NULL.with("part_folds");
    let mut off: [bool; 3] = ui.data(|d| d.get_temp(kinds_id)).unwrap_or_default();
    let mut toggled: std::collections::BTreeSet<String> = ui.data(|d| d.get_temp(folds_id)).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut *p.tree_filter).hint_text(t("part.filter")).desired_width((ui.available_width() - 90.0).max(60.0)));
        for (k, key) in ["part.kind_refs", "part.kind_faces", "part.kind_edges"].into_iter().enumerate() {
            if tessera_studio_ui::widgets::icon_toggle(ui, 24.0, !off[k], |painter, c, color| kind_icon(painter, c, k as u8, color)).on_hover_text(t(key)).clicked() {
                off[k] = !off[k];
            }
        }
    });
    let q = p.tree_filter.to_lowercase();
    let color_name = |code: i32| p.colors.iter().find(|c| c.0 == code).map(|c| color_name(code, &c.1).to_lowercase());
    let matches = |id: u64, prim: &Prim| {
        !off[kind_of(prim) as usize] && (q.is_empty() || format!("#{id} {} {} {}", summary(prim), prim.color(), color_name(prim.color()).unwrap_or_default()).to_lowercase().contains(&q))
    };
    let mut files: std::collections::BTreeMap<&str, Vec<(u64, &Prim)>> = Default::default();
    let (mut faces, mut edges) = (Vec::new(), Vec::new());
    for (id, prim) in p.doc.prims() {
        if !matches(id, prim) {
            continue;
        }
        match prim {
            Prim::Ref { file, .. } => files.entry(file).or_default().push((id, prim)),
            Prim::Tri { .. } | Prim::Quad { .. } => faces.push((id, prim)),
            _ => edges.push((id, prim)),
        }
    }
    // a search shows what it finds, whatever is folded
    let open = |key: &str, by_default: bool| !q.is_empty() || by_default != toggled.contains(key);
    let mut rows: Vec<Row> = Vec::new();
    for (file, list) in &files {
        if let [(id, prim)] = list[..] {
            rows.push(Row::Line { id, prim, name: file.to_string(), indent: false });
            continue;
        }
        let shown = open(file, false);
        rows.push(Row::Fold { key: file.to_string(), label: format!("{file} × {}", list.len()), count: list.len(), open: shown });
        if shown {
            let stem = file.rsplit_once('.').map_or(*file, |s| s.0);
            rows.extend(list.iter().enumerate().map(|(n, &(id, prim))| Row::Line { id, prim, name: format!("{stem} {}", n + 1), indent: true }));
        }
    }
    for (key, list) in [("part.kind_faces", faces), ("part.kind_edges", edges)] {
        if list.is_empty() {
            continue;
        }
        let shown = open(key, true);
        rows.push(Row::Fold { key: key.to_string(), label: t(key), count: list.len(), open: shown });
        if shown {
            rows.extend(list.into_iter().map(|(id, prim)| Row::Line { id, prim, name: summary(prim), indent: true }));
        }
    }
    let mut picked: std::collections::BTreeSet<u64> = p.also.clone();
    picked.extend(p.selected);
    let bottom = crate::dock::body_bottom(ui).unwrap_or_else(|| ui.ctx().content_rect().bottom());
    let height = (bottom - ui.cursor().top() - 40.0).max(180.0);
    ui.spacing_mut().item_spacing.y = 1.0;
    egui::ScrollArea::vertical().id_salt("part_tree").auto_shrink([false, true]).max_height(height).show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
        for row in &rows[range] {
            line_row(ui, p, row, &picked, &mut toggled, actions);
        }
    });
    ui.data_mut(|d| {
        d.insert_temp(kinds_id, off);
        d.insert_temp(folds_id, toggled);
    });
    if picked.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        let ids: Vec<u64> = picked.iter().copied().collect();
        ui.label(ta("part.chosen", &[&ids.len().to_string()]));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if tessera_studio_ui::icons::button(ui, tessera_studio_ui::icons::Glyph::Trash, false, &t("part.delete")).clicked() {
                actions.push(Action::Delete);
            }
            group_menu(ui, p, actions);
            if ui.small_button(t("part.isolate")).clicked() {
                actions.push(Action::Isolate(ids));
            }
        });
    });
}

/// « Add to group » with the groups there are; a new one is named in the Display tab.
fn group_menu(ui: &mut egui::Ui, p: &Panels, actions: &mut Vec<Action>) {
    let groups = p.doc.groups();
    ui.add_enabled_ui(!groups.is_empty(), |ui| {
        ui.menu_button(t("part.to_group"), |ui| {
            for g in &groups {
                if ui.button(&g.name).clicked() {
                    actions.push(Action::AddToGroup(g.name.clone()));
                    ui.close();
                }
            }
        })
        .response
        .on_disabled_hover_text(t("part.no_group"));
    });
}

fn line_row(ui: &mut egui::Ui, p: &Panels, row: &Row, picked: &std::collections::BTreeSet<u64>, toggled: &mut std::collections::BTreeSet<String>, actions: &mut Vec<Action>) {
    use tessera_studio_ui::icons::Glyph;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_HEIGHT), egui::Sense::click());
    let visuals = ui.visuals().clone();
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if resp.hovered() {
        painter.rect_filled(rect, 5.0, visuals.widgets.hovered.weak_bg_fill);
    }
    let font = egui::FontId::proportional(12.0);
    match row {
        Row::Fold { key, label, count, open } => {
            // a chevron, drawn: the font has no glyph for it
            let c = rect.left_center() + egui::vec2(9.0, 0.0);
            let tip = if *open { [c + egui::vec2(-4.0, -2.0), c + egui::vec2(0.0, 2.0), c + egui::vec2(4.0, -2.0)] } else { [c + egui::vec2(-2.0, -4.0), c + egui::vec2(2.0, 0.0), c + egui::vec2(-2.0, 4.0)] };
            painter.add(egui::Shape::line(tip.to_vec(), egui::Stroke::new(1.4, visuals.text_color())));
            painter.text(rect.left_center() + egui::vec2(20.0, 0.0), egui::Align2::LEFT_CENTER, label, font.clone(), visuals.strong_text_color());
            painter.text(rect.right_center() - egui::vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, count.to_string(), font, visuals.weak_text_color());
            if resp.clicked() && !toggled.remove(key) {
                toggled.insert(key.clone());
            }
        }
        Row::Line { id, prim, name, indent } => {
            let (id, hidden) = (*id, p.hidden.contains(id));
            let on = picked.contains(&id);
            if on {
                painter.rect_filled(rect, 5.0, egui::Color32::from_rgb(0xFF, 0xB3, 0x00).gamma_multiply(0.18));
                painter.rect_stroke(rect, 5.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(0xFF, 0xB3, 0x00)), egui::StrokeKind::Inside);
            }
            let text = if hidden { tessera_studio_ui::tokens::text::DIM } else { visuals.text_color() };
            let x = if *indent { 24.0 } else { 6.0 };
            kind_icon(&painter, rect.left_center() + egui::vec2(x + 7.0, 0.0), kind_of(prim), text);
            painter.text(rect.left_center() + egui::vec2(x + 20.0, 0.0), egui::Align2::LEFT_CENTER, name, font.clone(), text);
            let eye = egui::Rect::from_center_size(rect.right_center() - egui::vec2(12.0, 0.0), egui::Vec2::splat(20.0));
            let swatch = egui::Rect::from_center_size(rect.right_center() - egui::vec2(33.0, 0.0), egui::Vec2::splat(12.0));
            if let Some(c) = p.colors.iter().find(|c| c.0 == prim.color()) {
                painter.rect_filled(swatch, 3.0, egui::Color32::from_rgb((c.2 >> 16) as u8, (c.2 >> 8) as u8, c.2 as u8));
            }
            painter.text(rect.right_center() - egui::vec2(46.0, 0.0), egui::Align2::RIGHT_CENTER, format!("#{id}"), egui::FontId::proportional(10.0), visuals.weak_text_color());
            let eye_click = ui.interact(eye, ui.scope_id().with(("eye", id)), egui::Sense::click()).on_hover_text(t(if hidden { "part.show" } else { "part.hide" }));
            let glyph = if hidden { Glyph::EyeOff } else { Glyph::Eye };
            tessera_studio_ui::icons::paint(&painter, eye.center(), 14.0, glyph, if eye_click.hovered() { visuals.strong_text_color() } else { visuals.weak_text_color() });
            if eye_click.clicked() {
                actions.push(Action::ToggleHidden(id));
                return;
            }
            if resp.clicked() {
                if ui.input(|i| i.modifiers.command) {
                    let mut ids = picked.clone();
                    if !ids.remove(&id) {
                        ids.insert(id);
                    }
                    actions.push(Action::SelectLines(ids.into_iter().collect()));
                } else {
                    actions.push(Action::Select(id));
                }
            }
            resp.context_menu(|ui| {
                // on a line outside the selection, the menu is about that line
                let ids: Vec<u64> = if on { picked.iter().copied().collect() } else { vec![id] };
                let choose = |actions: &mut Vec<Action>| {
                    if !on {
                        actions.push(Action::Select(id));
                    }
                };
                if ui.button(t("part.isolate")).clicked() {
                    choose(actions);
                    actions.push(Action::Isolate(ids.clone()));
                    ui.close();
                }
                if let Prim::Ref { file, .. } = prim {
                    if ui.button(ta("part.select_file", &[file])).clicked() {
                        let same = p.doc.prims().filter(|(_, o)| matches!(o, Prim::Ref { file: f, .. } if f == file)).map(|(i, _)| i).collect();
                        actions.push(Action::SelectLines(same));
                        ui.close();
                    }
                }
                choose_group(ui, p, actions, on, id);
                ui.separator();
                if ui.button(egui::RichText::new(t("part.delete")).color(tessera_studio_ui::tokens::state::CRITICAL)).clicked() {
                    choose(actions);
                    actions.push(Action::Delete);
                    ui.close();
                }
            });
        }
    }
}

fn choose_group(ui: &mut egui::Ui, p: &Panels, actions: &mut Vec<Action>, on: bool, id: u64) {
    let groups = p.doc.groups();
    if groups.is_empty() {
        return;
    }
    ui.menu_button(t("part.to_group"), |ui| {
        for g in &groups {
            if ui.button(&g.name).clicked() {
                if !on {
                    actions.push(Action::Select(id));
                }
                actions.push(Action::AddToGroup(g.name.clone()));
                ui.close();
            }
        }
    });
}

const PART_AMBER: egui::Color32 = egui::Color32::from_rgb(0xFF, 0xB3, 0x00);

/// A large swatch that opens the colours as a grid; returns the one picked.
fn color_button(ui: &mut egui::Ui, p: &Panels, current: i32) -> Option<i32> {
    let rgb = |v: u32| egui::Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::splat(26.0), egui::Sense::click());
    let found = p.colors.iter().find(|c| c.0 == current);
    ui.painter().rect_filled(rect, 6.0, found.map_or(egui::Color32::GRAY, |c| rgb(c.2)));
    ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.0, ui.visuals().weak_text_color()), egui::StrokeKind::Inside);
    let resp = resp.on_hover_text(found.map_or_else(|| current.to_string(), |c| format!("{} · {current}", color_name(c.0, &c.1))));
    let mut picked = None;
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_width(232.0);
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                for (code, name, value) in p.colors {
                    let (r, one) = ui.allocate_exact_size(egui::Vec2::splat(20.0), egui::Sense::click());
                    ui.painter().rect_filled(r, 4.0, rgb(*value));
                    if *code == current {
                        ui.painter().rect_stroke(r, 4.0, egui::Stroke::new(2.0, PART_AMBER), egui::StrokeKind::Inside);
                    }
                    if one.on_hover_text(format!("{} · {code}", color_name(*code, name))).clicked() {
                        picked = Some(*code);
                        ui.close();
                    }
                }
            });
        });
    });
    picked
}

fn title_row(ui: &mut egui::Ui, p: &mut Panels, current: i32, title: String, under: String, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        if let Some(code) = color_button(ui, p, current) {
            *p.color = code;
            if p.selected.is_some() {
                actions.push(Action::SetColor(code));
            }
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.strong(title);
            ui.label(egui::RichText::new(under).weak().size(11.0));
        });
    });
}

/// An action of the selected line, as an icon with its name in the tooltip.
fn action_icon(ui: &mut egui::Ui, tip: String, draw: &str) -> bool {
    tessera_studio_ui::widgets::icon_toggle(ui, 28.0, false, |painter, c, color| {
        let line = egui::Stroke::new(1.4, color);
        let at = |x: f32, y: f32| c + egui::vec2(x, y);
        let path = |points: &[(f32, f32)]| {
            painter.add(egui::Shape::line(points.iter().map(|q| at(q.0, q.1)).collect(), line));
        };
        match draw {
            "flip" => {
                path(&[(-6.0, -3.0), (6.0, -3.0), (3.0, -6.0)]);
                path(&[(6.0, 3.0), (-6.0, 3.0), (-3.0, 6.0)]);
            }
            "copy" => {
                path(&[(-6.0, -2.0), (2.0, -2.0), (2.0, 6.0), (-6.0, 6.0), (-6.0, -2.0)]);
                path(&[(-2.0, -2.0), (-2.0, -6.0), (6.0, -6.0), (6.0, 2.0), (2.0, 2.0)]);
            }
            "delete" => tessera_studio_ui::icons::paint(painter, c, 15.0, tessera_studio_ui::icons::Glyph::Trash, color),
            command => op_icon(painter, egui::Rect::from_center_size(c, egui::Vec2::splat(20.0)), color, command),
        }
    })
    .on_hover_text(tip.trim_end_matches('…'))
    .clicked()
}

/// The selected line: its colour, its points or its place, and what can be done to it.
fn properties(ui: &mut egui::Ui, p: &mut Panels, actions: &mut Vec<Action>) {
    ui.set_max_width(ui.available_width().min(296.0));
    let Some((id, prim)) = p.selected.and_then(|id| p.doc.get(id).map(|pr| (id, pr.clone()))) else {
        ui.weak(t("sel.none"));
        ui.horizontal(|ui| {
            ui.label(t("part.new_color"));
            if let Some(code) = color_button(ui, p, *p.color) {
                *p.color = code;
            }
        });
        return;
    };
    if !p.also.is_empty() {
        let n = p.also.len() + 1;
        title_row(ui, p, prim.color(), ta("part.several", &[&n.to_string()]), t("part.several_under"), actions);
        super::guides_ui::lining(ui, p, actions);
        ui.separator();
        ui.horizontal(|ui| {
            if action_icon(ui, t("me.duplicate"), "copy") {
                actions.push(Action::Duplicate);
            }
            if action_icon(ui, t("sel.delete"), "delete") {
                actions.push(Action::Delete);
            }
        });
        return;
    }
    let name = match &prim {
        Prim::Ref { file, .. } => format!("{file} #{id}"),
        other => format!("{} #{id}", summary(other)),
    };
    title_row(ui, p, prim.color(), name, ta("part.color_code", &[&prim.color().to_string()]), actions);
    super::guides_ui::measures(ui, p, &prim, actions);
    egui::CollapsingHeader::new(t("part.mirror")).id_salt("part_mirror").default_open(true).show(ui, |ui| {
        let copy_id = egui::Id::NULL.with("part_mirror_copy");
        let mut copy: bool = ui.data(|d| d.get_temp(copy_id)).unwrap_or(false);
        ui.horizontal(|ui| {
            for (axis, name) in ["X", "Y", "Z"].iter().enumerate() {
                if ui.button(*name).on_hover_text(t("part.mirror_tip")).clicked() {
                    actions.push(Action::Mirror { axis, copy: copy || ui.input(|i| i.modifiers.shift) });
                }
            }
            ui.checkbox(&mut copy, t("part.as_copy"));
        });
        ui.data_mut(|d| d.insert_temp(copy_id, copy));
    });
    if let (Some(linear), Some(mat)) = (p.doc.ref_linear(id), p.matrix) {
        ui.horizontal(|ui| {
            ui.label(t("sel.rotate_by"));
            ui.add(egui::DragValue::new(p.angle).speed(0.5).suffix("°"));
            for (axis, name) in ["X", "Y", "Z"].iter().enumerate() {
                if ui.button(*name).clicked() {
                    actions.push(Action::RotateRef(axis, *p.angle));
                }
            }
        });
        if tessera_core::math::det(&mat) < 0.0 {
            ui.colored_label(tessera_studio_ui::tokens::state::WARN, t("sel.mirrored"));
        }
        egui::CollapsingHeader::new(t("part.matrix_advanced")).id_salt("part_matrix").show(ui, |ui| {
            let mut m = linear;
            let mut changed = false;
            egui::Grid::new("matrix").num_columns(3).show(ui, |ui| {
                for (k, v) in m.iter_mut().enumerate() {
                    changed |= ui.add(egui::DragValue::new(v).speed(0.01).max_decimals(5)).changed();
                    if k % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
            if changed {
                actions.push(Action::SetLinear(m));
            }
            if ui.button(t("sel.reset")).clicked() {
                actions.push(Action::SetLinear([1., 0., 0., 0., 1., 0., 0., 0., 1.]));
            }
        });
    }
    if p.vertex.is_some() || p.side.is_some() {
        ui.colored_label(if p.alone { ALONE } else { LINKED }, scope_note(p.alone, &p.shared));
        let others: Vec<String> = p.shared.iter().filter(|h| !h.picked).take(8).map(|h| format!("#{}", h.id)).collect();
        if !p.alone && !others.is_empty() {
            ui.weak(others.join("  "));
        }
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let face = matches!(prim, Prim::Tri { .. } | Prim::Quad { .. });
        if face && action_icon(ui, t("sel.flip"), "flip") {
            actions.push(Action::Flip);
        }
        if face && action_icon(ui, t("tool.orient"), "part.orient") {
            actions.push(Action::OpenTool("part.orient"));
        }
        if matches!(prim, Prim::Ref { .. }) && action_icon(ui, t("sel.rotate90"), "part.orient") {
            actions.push(Action::Rotate);
        }
        if action_icon(ui, t("me.duplicate"), "copy") {
            actions.push(Action::Duplicate);
        }
        // the tool asks which diagonal; the old shortcut took the first one without asking
        if matches!(prim, Prim::Quad { .. }) && action_icon(ui, t("sel.split"), "part.split_quads") {
            actions.push(Action::OpenTool("part.split_quads"));
        }
        if action_icon(ui, t("sel.round"), "part.round") {
            actions.push(Action::OpenTool("part.round"));
        }
        if action_icon(ui, t("sel.merge"), "part.merge") {
            actions.push(Action::OpenTool("part.merge"));
        }
        if action_icon(ui, t("sel.delete"), "delete") {
            actions.push(Action::Delete);
        }
    });
}

/// The families of primitives, and how a file name tells which it is.
const FAMILIES: [(&str, fn(&str) -> bool); 7] = [
    ("part.family_studs", |n| n.starts_with("stu")),
    ("part.family_cylinders", |n| n.contains("cyl")),
    ("part.family_circles", |n| n.contains("edge") && !n.starts_with("stu")),
    ("part.family_discs", |n| n.contains("disc")),
    ("part.family_rings", |n| n.contains("ring") || (n.contains('-') && n.contains("ri"))),
    ("part.family_boxes", |n| n.starts_with("box")),
    ("part.family_subparts", |n| n.starts_with("s\\") || n.starts_with("s/")),
];

/// The sub-file search: a primitive or a sub-part to add as a line of type 1.
fn subfile(ui: &mut egui::Ui, p: &mut Panels, actions: &mut Vec<Action>) {
    ui.set_max_width(ui.available_width().min(296.0));
    ui.add(egui::TextEdit::singleline(&mut *p.filter).hint_text(ta("sub.count", &[&p.subs.len().to_string()])).desired_width(f32::INFINITY));
    // the family chosen (none: every file), the last ones placed, the file picked and the axis
    let family_id = egui::Id::NULL.with("part_sub_family");
    let recent_id = egui::Id::NULL.with("part_sub_recent");
    let picked_id = egui::Id::NULL.with("part_sub_picked");
    let axis_id = egui::Id::NULL.with("part_sub_axis");
    let mut family: Option<usize> = ui.data(|d| d.get_temp::<Option<usize>>(family_id)).unwrap_or(Some(0));
    let mut recent: Vec<String> = ui.data(|d| d.get_temp(recent_id)).unwrap_or_default();
    let mut picked: Option<String> = ui.data(|d| d.get_temp(picked_id));
    let mut axis: usize = ui.data(|d| d.get_temp(axis_id)).unwrap_or(0);
    const RECENT: usize = FAMILIES.len();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
        for (k, key) in std::iter::once((RECENT, "part.family_recent")).chain(FAMILIES.iter().enumerate().map(|(k, f)| (k, f.0))) {
            if ui.selectable_label(family == Some(k), t(key)).clicked() {
                family = (family != Some(k)).then_some(k);
            }
        }
    });
    let words: Vec<String> = p.filter.to_lowercase().split_whitespace().map(String::from).collect();
    let in_family = |name: &str| match family {
        Some(RECENT) => recent.iter().any(|r| r == name),
        Some(k) => (FAMILIES[k].1)(&name.to_lowercase()),
        None => true,
    };
    let shown: Vec<usize> = if words.is_empty() && family.is_none() { Vec::new() } else { (0..p.subs.len()).filter(|&i| words.iter().all(|w| p.sub_hay[i].contains(w.as_str())) && in_family(&p.subs[i].0)).collect() };
    if !words.is_empty() {
        ui.weak(tn("sub.results", shown.len(), &[]));
    }
    let mut place = None;
    let columns = 3usize;
    let side = ((ui.available_width() - 2.0 * 4.0 - 8.0) / columns as f32).floor().max(60.0);
    egui::ScrollArea::vertical().id_salt("subs").max_height(232.0).auto_shrink([false, true]).show_rows(ui, 70.0, shown.len().div_ceil(columns), |ui, rows| {
        for row in rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for &i in shown.iter().skip(row * columns).take(columns) {
                    let (name, desc) = &p.subs[i];
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(side, 70.0), egui::Sense::click());
                    let visuals = ui.visuals().clone();
                    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                    painter.rect_filled(rect, 6.0, if resp.hovered() { visuals.widgets.hovered.weak_bg_fill } else { visuals.extreme_bg_color });
                    if picked.as_deref() == Some(name.as_str()) {
                        painter.rect_stroke(rect, 6.0, egui::Stroke::new(1.2, PART_AMBER), egui::StrokeKind::Inside);
                    }
                    painter.text(rect.center_top() + egui::vec2(0.0, 22.0), egui::Align2::CENTER_CENTER, desc.chars().take(14).collect::<String>(), egui::FontId::proportional(10.0), visuals.strong_text_color());
                    painter.text(rect.center_bottom() - egui::vec2(0.0, 12.0), egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(9.0), visuals.weak_text_color());
                    let resp = resp.on_hover_text(format!("{name}\n{desc}"));
                    if resp.clicked() {
                        picked = Some(name.clone());
                    }
                    if resp.double_clicked() {
                        place = Some(name.clone());
                    }
                }
            });
        }
    });
    if let Some(name) = picked.clone().filter(|n| p.subs.iter().any(|(s, _)| s == n)) {
        ui.add_space(4.0);
        ui.strong(&name);
        ui.horizontal(|ui| {
            ui.label(t("place.axis"));
            for (k, label) in [t("place.axis_face"), "X".to_string(), "Y".to_string(), "Z".to_string()].into_iter().enumerate() {
                if ui.selectable_label(axis == k, label).clicked() {
                    axis = k;
                }
            }
        });
        if tessera_studio_ui::widgets::primary_button(ui, &t("place.start"), ui.available_width()) {
            place = Some(name);
        }
        ui.weak(egui::RichText::new(t("place.double_click")).size(10.0));
    }
    if let Some(name) = place {
        recent.retain(|r| *r != name);
        recent.insert(0, name.clone());
        recent.truncate(12);
        actions.push(Action::StartPlacing(name, None));
        actions.push(Action::PlaceAxis(super::place::AXES[axis.min(3)]));
    }
    ui.data_mut(|d| {
        d.insert_temp(family_id, family);
        d.insert_temp(recent_id, recent);
        d.insert_temp(axis_id, axis);
        if let Some(name) = picked {
            d.insert_temp(picked_id, name);
        }
    });
}

fn header(ui: &mut egui::Ui, p: &mut Panels, actions: &mut Vec<Action>) {
    use tessera_core::partedit::HeaderIssue;
    // a name that is not the file's: one click takes the file's
    if let Some(file) = p.header_issues.iter().find_map(|m| if let HeaderIssue::NameMismatch { file, .. } = m { Some(file.clone()) } else { None }) {
        egui::Frame::new().fill(egui::Color32::from_rgb(0x3A, 0x2E, 0x18)).corner_radius(8.0).inner_margin(8.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(ta("header.fix_name", &[&p.header[1], &file])).size(11.5).color(tessera_studio_ui::tokens::state::WARN));
            if ui.button(t("header.fix_name_button")).clicked() {
                p.header[1] = file.clone();
                actions.push(Action::SetHeader(1, file));
            }
        });
    }
    let commit = |i: usize, value: String, header: &mut [String], actions: &mut Vec<Action>| {
        header[i] = value.clone();
        actions.push(Action::SetHeader(i, value));
    };
    egui::Grid::new("header").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
        for (i, label) in HEADER_LABELS.iter().enumerate() {
            ui.label(egui::RichText::new(t(label)).size(11.5).color(tessera_studio_ui::tokens::text::SECONDARY));
            match i {
                3 => {
                    // « Unofficial_Part 2026-01 »: the kind in plain words, the rest kept
                    let current = p.header[3].clone();
                    let (word, rest) = current.split_once(' ').map_or((current.as_str(), ""), |(w, r)| (w, r));
                    let (official, kind) = word.strip_prefix("Unofficial_").map_or((true, word), |k| (false, k));
                    let kinds = [("Part", "header.kind_part"), ("Subpart", "header.kind_subpart"), ("Primitive", "header.kind_primitive"), ("Shortcut", "header.kind_shortcut")];
                    let shown = kinds.iter().find(|(k, _)| *k == kind).map_or_else(|| current.clone(), |(_, key)| t(key));
                    egui::ComboBox::from_id_salt("header_org").width(180.0).selected_text(shown).show_ui(ui, |ui| {
                        for (k, key) in kinds {
                            if ui.selectable_label(k == kind, format!("{}  ·  {}{}", t(key), if official { "" } else { "Unofficial_" }, k)).clicked() {
                                let word = format!("{}{}", if official { "" } else { "Unofficial_" }, k);
                                commit(3, if rest.is_empty() { word } else { format!("{word} {rest}") }, p.header, actions);
                            }
                        }
                    });
                }
                4 => {
                    let licenses = [("Redistributable under CCAL version 2.0 : see CAreadme.txt", "header.license_ccal"), ("Not redistributable : see NonCAreadme.txt", "header.license_non")];
                    let current = p.header[4].clone();
                    let shown = licenses.iter().find(|(v, _)| *v == current).map_or_else(|| if current.is_empty() { t("header.to_choose") } else { current.clone() }, |(_, key)| t(key));
                    egui::ComboBox::from_id_salt("header_license").width(180.0).selected_text(shown).show_ui(ui, |ui| {
                        for (v, key) in licenses {
                            if ui.selectable_label(v == current, t(key)).clicked() {
                                commit(4, v.to_string(), p.header, actions);
                            }
                        }
                    });
                }
                5 => {
                    const CATEGORIES: [&str; 12] = ["Brick", "Plate", "Tile", "Slope", "Technic", "Wheel", "Window", "Door", "Hinge", "Minifig", "Plant", "Panel"];
                    let current = p.header[5].clone();
                    egui::ComboBox::from_id_salt("header_category").width(180.0).selected_text(current.clone()).show_ui(ui, |ui| {
                        for c in CATEGORIES {
                            if ui.selectable_label(c == current, c).clicked() {
                                commit(5, c.to_string(), p.header, actions);
                            }
                        }
                    });
                }
                6 => {
                    // the keywords as pills, with one more to add
                    let words: Vec<String> = p.header[6].split(',').map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect();
                    ui.horizontal_wrapped(|ui| {
                        ui.set_max_width(180.0);
                        for (k, w) in words.iter().enumerate() {
                            let galley = ui.painter().layout_no_wrap(w.clone(), egui::FontId::proportional(11.0), tessera_studio_ui::tokens::text::MAIN);
                            let (rect, response) = ui.allocate_exact_size(galley.size() + egui::vec2(26.0, 6.0), egui::Sense::click());
                            ui.painter().rect_filled(rect, 10.0, ui.visuals().extreme_bg_color);
                            ui.painter().galley(rect.left_center() + egui::vec2(8.0, -galley.size().y / 2.0), galley, tessera_studio_ui::tokens::text::MAIN);
                            let c = rect.right_center() - egui::vec2(9.0, 0.0);
                            let ink = if response.hovered() { tessera_studio_ui::tokens::state::WARN } else { tessera_studio_ui::tokens::text::SECONDARY };
                            ui.painter().line_segment([c - egui::vec2(3.0, 3.0), c + egui::vec2(3.0, 3.0)], egui::Stroke::new(1.2, ink));
                            ui.painter().line_segment([c - egui::vec2(3.0, -3.0), c + egui::vec2(3.0, -3.0)], egui::Stroke::new(1.2, ink));
                            if response.clicked() {
                                let rest: Vec<&str> = words.iter().enumerate().filter(|(j, _)| *j != k).map(|(_, w)| w.as_str()).collect();
                                commit(6, rest.join(", "), p.header, actions);
                            }
                        }
                        let id = egui::Id::NULL.with("header_new_keyword");
                        let mut draft: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
                        let r = ui.add(egui::TextEdit::singleline(&mut draft).hint_text("+").desired_width(60.0));
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !draft.trim().is_empty() {
                            let mut all = words.clone();
                            all.push(draft.trim().to_string());
                            commit(6, all.join(", "), p.header, actions);
                            draft.clear();
                        }
                        ui.data_mut(|d| d.insert_temp(id, draft));
                    });
                }
                _ => {
                    let r = ui.add(egui::TextEdit::singleline(&mut p.header[i]).desired_width(180.0));
                    // Committed on Enter or when the field loses focus, not on every key.
                    if r.lost_focus() {
                        actions.push(Action::SetHeader(i, p.header[i].clone()));
                    }
                }
            }
            ui.end_row();
        }
    });
    // the faces' winding: the file's own BFC statement
    ui.add_space(6.0);
    ui.label(egui::RichText::new(t("header.bfc")).size(11.5).color(tessera_studio_ui::tokens::text::SECONDARY));
    let windings = [Some(true), Some(false), None];
    let names = [t("header.bfc_ccw"), t("header.bfc_cw"), t("header.bfc_none")];
    let choices: Vec<(&str, bool)> = names.iter().map(|n| (n.as_str(), true)).collect();
    let current = windings.iter().position(|w| *w == p.doc.bfc_winding()).unwrap_or(2);
    if let Some(i) = tessera_studio_ui::widgets::segmented_sized(ui, egui::vec2(260.0, 28.0), &choices, current) {
        actions.push(Action::SetBfc(windings[i]));
    }
    ui.add_space(4.0);
    for m in p.header_issues {
        if matches!(m, HeaderIssue::NameMismatch { .. }) {
            continue;
        }
        let args = m.args();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        ui.colored_label(tessera_studio_ui::tokens::state::WARN, format!("• {}", ta(m.code(), &args)));
    }
    // what the form has no field for, folded: help and history, then the other comments
    let extras = p.doc.header_extras();
    ui.add_space(4.0);
    for (id, key, lines) in [("header_help_history", "header.help_history", [extras.help.as_slice(), extras.history.as_slice()].concat()), ("header_other", "header.other", extras.other.clone())] {
        let head = egui::CollapsingHeader::new(egui::RichText::new(t(key)).strong()).id_salt(id).default_open(false);
        head.show(ui, |ui| {
            if lines.is_empty() {
                ui.weak(t("header.none"));
            }
            for l in &lines {
                ui.label(egui::RichText::new(l).monospace().size(11.0).color(tessera_studio_ui::tokens::text::SECONDARY));
            }
        });
    }
}

/// The small drawing of an operation, in a square of 24.
fn op_icon(p: &egui::Painter, rect: egui::Rect, color: egui::Color32, command: &str) {
    let c = rect.center();
    let line = egui::Stroke::new(1.4, color);
    let at = |x: f32, y: f32| c + egui::vec2(x, y);
    let seg = |a: (f32, f32), b: (f32, f32)| {
        p.line_segment([at(a.0, a.1), at(b.0, b.1)], line);
    };
    let path = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(points.iter().map(|q| at(q.0, q.1)).collect(), line));
    };
    let square = || path(&[(-7.0, -7.0), (7.0, -7.0), (7.0, 7.0), (-7.0, 7.0), (-7.0, -7.0)]);
    match command {
        "part.extrude" => {
            path(&[(-7.0, 1.0), (-7.0, 7.0), (7.0, 7.0), (7.0, 1.0)]);
            seg((0.0, 2.0), (0.0, -7.0));
            path(&[(-3.5, -3.5), (0.0, -7.0), (3.5, -3.5)]);
        }
        "part.edger" => {
            path(&[(0.0, -7.0), (8.0, 6.0), (-8.0, 6.0), (0.0, -7.0)]);
            seg((0.0, -7.0), (0.0, 6.0));
        }
        "part.rectifier" => {
            square();
            seg((-7.0, 7.0), (7.0, -7.0));
        }
        "part.unrectifier" => {
            square();
            seg((0.0, -7.0), (0.0, 7.0));
            seg((-7.0, 0.0), (7.0, 0.0));
        }
        "part.merge" => {
            path(&[(-6.0, -7.0), (0.0, 0.0), (6.0, -7.0)]);
            seg((0.0, 0.0), (0.0, 7.0));
        }
        "part.split" => {
            seg((-8.0, 0.0), (8.0, 0.0));
            seg((-2.5, -4.0), (-2.5, 4.0));
            seg((2.5, -4.0), (2.5, 4.0));
        }
        "part.split_quads" => {
            square();
            seg((-7.0, -7.0), (7.0, 7.0));
        }
        "part.unificator" => {
            p.circle_stroke(at(-4.0, 0.0), 4.0, line);
            p.circle_stroke(at(4.0, 0.0), 4.0, line);
        }
        "part.symmetry" => {
            seg((0.0, -8.0), (0.0, 8.0));
            path(&[(-3.0, -5.0), (-8.0, 0.0), (-3.0, 5.0), (-3.0, -5.0)]);
            path(&[(3.0, -5.0), (8.0, 0.0), (3.0, 5.0), (3.0, -5.0)]);
        }
        "part.shell" => {
            square();
            path(&[(-3.5, -3.5), (3.5, -3.5), (3.5, 3.5), (-3.5, 3.5), (-3.5, -3.5)]);
        }
        "part.orient" => {
            path(&[(-6.0, -2.0), (-3.0, -6.0), (3.0, -6.0), (7.0, -1.0), (5.0, 5.0), (-1.0, 7.0)]);
            path(&[(-7.0, -7.0), (-6.0, -2.0), (-1.0, -2.0)]);
        }
        "part.tjunction" => {
            seg((-7.0, -6.0), (7.0, -6.0));
            seg((0.0, -6.0), (0.0, 7.0));
        }
        _ => path(&[(-7.0, 7.0), (-7.0, 0.0), (-5.0, -5.0), (0.0, -7.0), (7.0, -7.0)]),
    }
}

/// The treatments of the geometry, found by their name; each opens its window over the view.
fn operations(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    ui.set_max_width(ui.available_width().min(296.0));
    let id = egui::Id::NULL.with("ops_search");
    let mut search: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    ui.add(egui::TextEdit::singleline(&mut search).hint_text(t("part.ops_search")).desired_width(f32::INFINITY));
    ui.data_mut(|d| d.insert_temp(id, search.clone()));
    let q = search.to_lowercase();
    for (group, tools) in [
        ("part.ops_edges", &[("part.extrude", "tool.extrude"), ("part.edger", "tool.edger")][..]),
        ("part.ops_quads", &[("part.rectifier", "tool.rectifier"), ("part.unrectifier", "tool.unrectifier"), ("part.merge", "tool.merge")]),
        ("part.ops_mesh", &[("part.split", "tool.split"), ("part.split_quads", "tool.split_quads"), ("part.unificator", "tool.unificator"), ("part.symmetry", "tool.symmetry"), ("part.shell", "tool.shell")]),
        ("part.ops_repair", &[("part.orient", "tool.orient"), ("part.tjunction", "tool.tjunction"), ("part.round", "tool.round")]),
    ] {
        let found: Vec<(&'static str, String, String)> = tools
            .iter()
            .map(|(command, label)| (*command, t(label).trim_end_matches('…').to_string(), t(&format!("{command}_desc"))))
            .filter(|(_, name, what)| q.is_empty() || name.to_lowercase().contains(&q) || what.to_lowercase().contains(&q))
            .collect();
        if found.is_empty() {
            continue;
        }
        ui.label(egui::RichText::new(t(group)).weak().size(11.0));
        for (command, name, what) in found {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.0), egui::Sense::click());
            let visuals = ui.visuals();
            let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            if resp.hovered() {
                p.rect_filled(rect, 6.0, visuals.widgets.hovered.weak_bg_fill);
            }
            op_icon(&p, egui::Rect::from_center_size(rect.left_center() + egui::vec2(16.0, 0.0), egui::Vec2::splat(24.0)), visuals.text_color(), command);
            p.text(rect.left_top() + egui::vec2(36.0, 5.0), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(12.5), visuals.strong_text_color());
            p.text(rect.left_top() + egui::vec2(36.0, 21.0), egui::Align2::LEFT_TOP, what, egui::FontId::proportional(10.0), visuals.weak_text_color());
            if resp.clicked() {
                actions.push(Action::OpenTool(command));
            }
        }
    }
}

/// What is wrong with the part, by kind: a way to each line, what puts it right, and everything at once.
fn problems(ui: &mut egui::Ui, p: &mut Panels, actions: &mut Vec<Action>) {
    use tessera_core::partedit::ops::{repaired, Repaired};
    use tessera_core::partedit::Overlap;
    use tessera_studio_ui::tokens::state;
    ui.set_max_width(ui.available_width().min(296.0));
    let junctions = p.junctions.unwrap_or_default();
    let unreadable = if p.read_only { Vec::new() } else { p.doc.unreadable() };
    let lines: Vec<(u64, &str, egui::Color32, Option<&str>)> = p
        .issues
        .iter()
        .filter_map(|issue| {
            let prim = p.doc.get(issue.prim)?;
            let fix = match repaired(prim, issue.kind) {
                Repaired::Remove => Some("part.fix_delete"),
                Repaired::Triangle(_) => Some("part.fix_triangle"),
                Repaired::Split(_) => Some("part.fix_split"),
                Repaired::None => None,
            };
            Some((issue.prim, issue.kind.code(), if issue.kind.is_error() { state::CRITICAL } else { state::WARN }, fix))
        })
        .collect();
    let errors = unreadable.len() + lines.iter().filter(|l| l.2 == state::CRITICAL).count();
    let warnings = lines.len() + unreadable.len() - errors + junctions.len() + p.overlaps.len() + p.header_issues.len();
    ui.horizontal(|ui| {
        if errors + warnings == 0 {
            ui.colored_label(state::OK, t("part.no_problem"));
        } else {
            ui.strong(format!("{} · {}", tn("dbg.errors", errors, &[]), tn("dbg.warnings", warnings, &[])));
        }
    });
    if ui.button(t("part.check_all")).clicked() {
        actions.push(Action::CheckAll);
    }
    if p.junctions.is_none() {
        ui.weak(t("part.junctions_unchecked"));
    }
    if errors + warnings == 0 {
        return;
    }
    // 0: everything, 1: the errors, 2: the warnings
    let id = egui::Id::NULL.with("part_problem_filter");
    let mut filter: u8 = ui.data(|d| d.get_temp(id)).unwrap_or(0);
    ui.horizontal(|ui| {
        for (n, key, count) in [(0, "part.all_problems", errors + warnings), (1, "part.errors_only", errors), (2, "part.warnings_only", warnings)] {
            if ui.selectable_label(filter == n, format!("{} {count}", t(key))).clicked() {
                filter = n;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, filter));
    let shows = |colour: egui::Color32| filter == 0 || (filter == 1) == (colour == state::CRITICAL);
    /// The most rows a group lays out: a large part has thousands of junctions.
    const ROWS: usize = 100;
    // a dot, the line as a link, and the button of its repair when there is one
    let row = |ui: &mut egui::Ui, colour: egui::Color32, id: u64, what: String, repair: Option<(String, Action)>, actions: &mut Vec<Action>| {
        ui.horizontal_wrapped(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 14.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 4.0, colour);
            if ui.link(format!("#{id}  {what}")).clicked() {
                actions.push(Action::Select(id));
            }
            if let Some((fix, repair)) = repair {
                if ui.small_button(fix).clicked() {
                    actions.push(Action::Select(id));
                    actions.push(repair);
                }
            }
        });
    };
    let group = |ui: &mut egui::Ui, key: &str, count: usize, open: bool, body: &mut dyn FnMut(&mut egui::Ui)| {
        if count > 0 {
            egui::CollapsingHeader::new(format!("{}  {count}", t(key))).id_salt(key).default_open(open).show(ui, |ui| {
                body(ui);
                if count > ROWS {
                    ui.weak(ta("issues.more", &[&(count - ROWS).to_string()]));
                }
            });
        }
    };
    let of_lines = lines.iter().filter(|l| shows(l.2)).count() + if shows(state::CRITICAL) { unreadable.len() } else { 0 };
    group(ui, "part.problem_lines", of_lines, true, &mut |ui| {
        // lines that cannot be read have no place in the part: only the text shows them
        if shows(state::CRITICAL) {
            for (n, line) in unreadable.iter().take(ROWS) {
                ui.colored_label(state::CRITICAL, ta("issue.unreadable", &[&n.to_string()])).on_hover_text(*line);
            }
        }
        for (id, code, colour, fix) in lines.iter().filter(|l| shows(l.2)).take(ROWS) {
            row(ui, *colour, *id, t(code), fix.map(|k| (t(k), Action::Repair(*id))), actions);
        }
    });
    if shows(state::WARN) {
        group(ui, "part.problem_junctions", junctions.len(), false, &mut |ui| {
            for &id in junctions.iter().take(ROWS) {
                row(ui, state::WARN, id, t("issue.t_junction"), Some((t("part.fix_join"), Action::JoinJunction(id))), actions);
            }
        });
        group(ui, "part.problem_overlaps", p.overlaps.len(), false, &mut |ui| {
            for found in p.overlaps.iter().take(ROWS) {
                match *found {
                    Overlap::Duplicate { of, extra } => row(ui, state::WARN, extra, ta("issue.duplicate", &[&of.to_string()]), Some((t("part.fix_delete"), Action::DropDuplicate(extra))), actions),
                    Overlap::Covering { a, b } => row(ui, state::WARN, a, ta("issue.covering", &[&b.to_string()]), Some((t("part.fix_show"), Action::SelectPair(a, b))), actions),
                }
            }
        });
        // the header's alerts are the same problems: they show here too, as in the header panel
        group(ui, "part.problem_header", p.header_issues.len(), false, &mut |ui| {
            for m in p.header_issues {
                let args = m.args();
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                ui.label(ta(m.code(), &args));
            }
        });
    }
    ui.add_space(6.0);
    let fixable = [lines.iter().filter(|l| l.3.is_some()).count(), p.overlaps.iter().filter(|o| matches!(o, Overlap::Duplicate { .. })).count(), junctions.len()];
    let total: usize = fixable.iter().sum();
    let asking = egui::Id::NULL.with("part_repair_all");
    let mut choice: Option<[bool; 3]> = ui.data(|d| d.get_temp(asking));
    match &mut choice {
        Some(kinds) => {
            let mut done = false;
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.strong(ta("part.repair_ask", &[&total.to_string()]));
                for (k, key) in ["part.repair_lines", "part.repair_duplicates", "part.repair_junctions"].into_iter().enumerate() {
                    if fixable[k] > 0 {
                        ui.checkbox(&mut kinds[k], ta(key, &[&fixable[k].to_string()]));
                    }
                }
                ui.weak(t("part.repair_one_undo"));
                ui.horizontal(|ui| {
                    if ui.button(t("part.repair")).clicked() {
                        actions.push(Action::RepairAll { lines: kinds[0], duplicates: kinds[1], junctions: kinds[2] });
                        done = true;
                    }
                    if ui.button(t("compose.cancel")).clicked() {
                        done = true;
                    }
                });
            });
            if done {
                choice = None;
            }
        }
        None => {
            ui.horizontal(|ui| {
                let button = egui::Button::new(egui::RichText::new(ta("part.repair_all", &[&total.to_string()])).strong().color(egui::Color32::BLACK)).fill(egui::Color32::from_rgb(0xFF, 0xB3, 0x00));
                if ui.add_enabled(total > 0 && !p.read_only, button).clicked() {
                    choice = Some([true; 3]);
                }
                if ui.button(t("part.copy_problems")).clicked() {
                    let mut report: Vec<String> = unreadable.iter().map(|(n, _)| ta("issue.unreadable", &[&n.to_string()])).collect();
                    report.extend(lines.iter().map(|l| format!("#{}  {}", l.0, t(l.1))));
                    report.extend(junctions.iter().map(|id| format!("#{id}  {}", t("issue.t_junction"))));
                    report.extend(p.overlaps.iter().map(|o| match *o {
                        Overlap::Duplicate { of, extra } => format!("#{extra}  {}", ta("issue.duplicate", &[&of.to_string()])),
                        Overlap::Covering { a, b } => format!("#{a}  {}", ta("issue.covering", &[&b.to_string()])),
                    }));
                    ui.ctx().copy_text(report.join("\n"));
                }
            });
        }
    }
    ui.data_mut(|d| match choice {
        Some(c) => {
            d.insert_temp(asking, c);
        }
        None => d.remove::<[bool; 3]>(asking),
    });
}

/// What the text panel remembers: the edit buffer, the revision it was read at, the search and replacement.
#[derive(Clone, Default)]
struct TextState {
    buf: String,
    rev: Option<u32>,
    editing: bool,
    replacing: bool,
    find: String,
    replace: String,
    /// The line last brought into sight, and the problem the card is on.
    followed: Option<u64>,
    problem: usize,
}

/// A line of the text with something wrong: where it is, the primitive when it is one, what and how bad.
struct LineProblem {
    line: usize,
    prim: Option<u64>,
    title: String,
    colour: egui::Color32,
    fixable: bool,
}

/// For each line of `text`, the primitive it writes: the n-th readable line of types 1 to 5 is the n-th one.
fn lines_of<'a>(text: &'a str, doc: &PartDoc) -> Vec<(&'a str, Option<u64>)> {
    let unreadable: std::collections::HashSet<usize> = doc.unreadable().iter().map(|u| u.0).collect();
    let mut ids = doc.prims().map(|(i, _)| i);
    text.lines()
        .enumerate()
        .map(|(n, l)| {
            let geometry = l.trim_start().chars().next().is_some_and(|c| ('1'..='5').contains(&c)) && !unreadable.contains(&(n + 1));
            (l, geometry.then(|| ids.next()).flatten())
        })
        .collect()
}

/// The LDraw text of the part, linked to the view; editable, with search and replace.
fn text_panel(ui: &mut egui::Ui, p: &mut Panels, actions: &mut Vec<Action>) {
    ui.set_max_width(ui.available_width().min(296.0));
    let id = egui::Id::NULL.with("part_text_state");
    let mut st: TextState = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    if st.rev != Some(p.revision) && !st.editing {
        st.buf = p.doc.to_text();
        st.rev = Some(p.revision);
    }
    if st.editing {
        edit_text(ui, p, &mut st, actions);
    } else {
        read_text(ui, p, &mut st, actions);
    }
    ui.data_mut(|d| d.insert_temp(id, st));
}

fn edit_text(ui: &mut egui::Ui, p: &Panels, st: &mut TextState, actions: &mut Vec<Action>) {
    let amber = egui::Color32::from_rgb(0xFF, 0xB3, 0x00);
    ui.horizontal(|ui| {
        let half = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        ui.add(egui::TextEdit::singleline(&mut st.find).hint_text(t("part.find")).desired_width(half - 8.0));
        ui.add(egui::TextEdit::singleline(&mut st.replace).hint_text(t("part.replace")).desired_width(half - 8.0));
    });
    ui.horizontal(|ui| {
        let n = if st.find.is_empty() { 0 } else { st.buf.matches(st.find.as_str()).count() };
        ui.weak(tn("part.matches", n, &[]));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(n > 0, egui::Button::new(t("part.replace_all"))).clicked() {
                st.buf = st.buf.replace(st.find.as_str(), &st.replace);
            }
        });
    });
    let bottom = crate::dock::body_bottom(ui).unwrap_or_else(|| ui.ctx().content_rect().bottom());
    let tall = (bottom - ui.cursor().top() - 80.0).max(160.0);
    let field = egui::ScrollArea::both().id_salt("part_text_edit").auto_shrink([false, false]).max_height(tall).show(ui, |ui| {
        let r = ui.add(egui::TextEdit::multiline(&mut st.buf).code_editor().desired_width(f32::INFINITY).desired_rows(12));
        // room under the last line so the scroll bar never covers it
        ui.add_space(18.0);
        r
    }).inner;
    // what the text as typed does not say: the first line that cannot be read
    let typed = PartDoc::from_text(&st.buf);
    if let Some((n, line)) = typed.unreadable().first() {
        ui.colored_label(tessera_studio_ui::tokens::state::CRITICAL, ta("issue.unreadable", &[&n.to_string()])).on_hover_text(*line);
    }
    let changed = st.buf != p.doc.to_text();
    let apply_keys = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
    let escape = (field.has_focus() || field.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Escape));
    ui.horizontal(|ui| {
        if changed {
            ui.colored_label(amber, t("part.text_changed"));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let apply = egui::Button::new(egui::RichText::new(t("part.apply_text")).strong().color(egui::Color32::BLACK)).fill(amber);
            if ui.add_enabled(changed, apply).clicked() || (apply_keys && changed) {
                actions.push(Action::SetText(st.buf.clone()));
                st.editing = false;
                st.rev = None;
            }
            if ui.button(t("place.cancel")).clicked() || escape {
                st.editing = false;
                st.rev = None;
            }
        });
    });
    ui.weak(egui::RichText::new(t("part.text_keys")).size(10.0));
}

fn read_text(ui: &mut egui::Ui, p: &Panels, st: &mut TextState, actions: &mut Vec<Action>) {
    use tessera_core::partedit::ops::{repaired, Repaired};
    use tessera_studio_ui::tokens::{state, text};
    let amber = egui::Color32::from_rgb(0xFF, 0xB3, 0x00);
    // the buttons first, from the right: the search takes what they leave
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 24.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let edit = egui::Button::new(egui::RichText::new(t("part.edit_text")).strong().color(egui::Color32::BLACK)).fill(amber);
        if ui.add_enabled(!p.read_only, edit).clicked() {
            st.editing = true;
        }
        if ui.selectable_label(st.replacing, t("part.replace_short")).clicked() {
            st.replacing = !st.replacing;
        }
        ui.add(egui::TextEdit::singleline(&mut st.find).hint_text(t("part.find")).desired_width(ui.available_width()));
    });
    // replacing is editing: the field opens the edit of the text with what it says
    if st.replacing {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut st.replace).hint_text(t("part.replace")).desired_width((ui.available_width() - 110.0).max(60.0)));
            let n = if st.find.is_empty() { 0 } else { st.buf.matches(st.find.as_str()).count() };
            if ui.add_enabled(n > 0 && !p.read_only, egui::Button::new(t("part.replace_all"))).on_hover_text(tn("part.matches", n, &[])).clicked() {
                st.buf = st.buf.replace(st.find.as_str(), &st.replace);
                st.editing = true;
            }
        });
    }
    let lines = lines_of(&st.buf, p.doc);
    let mut problems: Vec<LineProblem> = p.doc.unreadable().iter().map(|(n, _)| LineProblem { line: n.saturating_sub(1), prim: None, title: ta("issue.unreadable", &[&n.to_string()]), colour: state::CRITICAL, fixable: false }).collect();
    // « Open the line » of a comparison: that line is selected, and the list follows it
    {
        let asked = crate::modes::compare::OPEN_AT_LINE.lock().unwrap().take();
        if let Some(id) = asked.and_then(|n| lines.get(n.saturating_sub(1))).and_then(|l| l.1) {
            actions.push(Action::Select(id));
        }
    }
    let line_of: std::collections::HashMap<u64, usize> = lines.iter().enumerate().filter_map(|(i, l)| l.1.map(|id| (id, i))).collect();
    for issue in p.issues {
        let (Some(&line), Some(prim)) = (line_of.get(&issue.prim), p.doc.get(issue.prim)) else { continue };
        let colour = if issue.kind.is_error() { state::CRITICAL } else { state::WARN };
        problems.push(LineProblem { line, prim: Some(issue.prim), title: t(issue.kind.code()), colour, fixable: !matches!(repaired(prim, issue.kind), Repaired::None) });
    }
    problems.sort_by_key(|x| x.line);
    if let Some(k) = p.selected.and_then(|s| problems.iter().position(|x| x.prim == Some(s))) {
        st.problem = k;
    }
    st.problem = st.problem.min(problems.len().saturating_sub(1));
    let q = st.find.to_lowercase();
    let shown: Vec<usize> = (0..lines.len()).filter(|&i| q.is_empty() || lines[i].0.to_lowercase().contains(&q)).collect();
    let bottom = crate::dock::body_bottom(ui).unwrap_or_else(|| ui.ctx().content_rect().bottom());
    let below = if problems.is_empty() { 32.0 } else { 120.0 };
    let tall = (bottom - ui.cursor().top() - below).max(140.0);
    const ROW: f32 = 18.0;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        // long lines scroll sideways instead of being cut at the panel edge
        let widest = lines.iter().map(|l| l.0.chars().count()).max().unwrap_or(0) as f32 * 6.7 + 56.0;
        let mut area = egui::ScrollArea::both().id_salt("part_text_scroll").auto_shrink([false, true]).max_height(tall);
        // picked in the view: brought into sight here
        if p.selected != st.followed {
            st.followed = p.selected;
            if let Some(at) = p.selected.and_then(|s| line_of.get(&s)).and_then(|l| shown.iter().position(|i| i == l)) {
                area = area.vertical_scroll_offset((at as f32 * ROW - tall / 2.0).max(0.0));
            }
        }
        area.show_rows(ui, ROW, shown.len(), |ui, rows| {
            for &i in &shown[rows] {
                let (line, prim) = lines[i];
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(widest), ROW), egui::Sense::click());
                let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                let on = prim.is_some_and(|id| p.selected == Some(id) || p.also.contains(&id));
                let wrong = problems.iter().find(|x| x.line == i);
                // after a rectangle in vertex mode: only the numbers of the corners caught, not the whole line
                let corners: Option<&Vec<usize>> = prim.filter(|_| on).and_then(|id| p.caught.iter().find(|c| c.0 == id)).map(|c| &c.1).filter(|k| !k.is_empty());
                let all_caught = corners.is_some() && p.selected.into_iter().chain(p.also.iter().copied()).all(|id| p.caught.iter().any(|c| c.0 == id));
                if on && !all_caught {
                    painter.rect_filled(rect, 3.0, amber.gamma_multiply(0.20));
                } else if on {
                    painter.rect_filled(rect, 3.0, amber.gamma_multiply(0.05));
                } else if let Some(x) = wrong {
                    painter.rect_filled(rect, 3.0, x.colour.gamma_multiply(0.16));
                }
                if let Some(x) = wrong {
                    painter.circle_filled(rect.left_center() + egui::vec2(6.0, 0.0), 3.0, x.colour);
                }
                painter.text(rect.left_center() + egui::vec2(34.0, 0.0), egui::Align2::RIGHT_CENTER, (i + 1).to_string(), egui::FontId::monospace(10.0), text::DIM);
                let colour = if on { amber } else if line.trim_start().starts_with('0') { text::SECONDARY } else { text::MAIN };
                // a sub-file line ("1 colour x y z a..i file"): the file name is the link, in blue
                let split = if line.trim_start().starts_with("1 ") { line.match_indices(char::is_whitespace).filter(|(_, w)| !w.is_empty()).nth(13).map(|(k, _)| k + 1).filter(|k| *k < line.len()) } else { None };
                let at = rect.left_center() + egui::vec2(42.0, 0.0);
                match split {
                    Some(k) => {
                        let font = egui::FontId::monospace(11.0);
                        let head = painter.text(at, egui::Align2::LEFT_CENTER, &line[..k], font.clone(), colour);
                        painter.text(egui::pos2(head.right(), at.y), egui::Align2::LEFT_CENTER, &line[k..], font, if on { amber } else { egui::Color32::from_rgb(0x6C, 0xA6, 0xFF) });
                    }
                    None => {
                        painter.text(at, egui::Align2::LEFT_CENTER, line, egui::FontId::monospace(11.0), colour);
                    }
                }
                if let Some(ks) = corners.filter(|_| all_caught) {
                    // the numbers of a corner: three words after the colour (the type and colour come first)
                    let font = egui::FontId::monospace(11.0);
                    let words: Vec<(usize, usize)> = {
                        let mut v = Vec::new();
                        let mut start = None;
                        for (i, c) in line.char_indices().chain(std::iter::once((line.len(), ' '))) {
                            match (c.is_whitespace(), start) {
                                (false, None) => start = Some(i),
                                (true, Some(b)) => {
                                    v.push((b, i));
                                    start = None;
                                }
                                _ => {}
                            }
                        }
                        v
                    };
                    for &k in ks {
                        if let (Some(&(b, _)), Some(&(_, e))) = (words.get(2 + 3 * k), words.get(4 + 3 * k)) {
                            let x0 = painter.layout_no_wrap(line[..b].to_owned(), font.clone(), colour).size().x;
                            let x1 = painter.layout_no_wrap(line[..e].to_owned(), font.clone(), colour).size().x;
                            let r = egui::Rect::from_min_max(egui::pos2(at.x + x0 - 1.0, rect.top() + 1.0), egui::pos2(at.x + x1 + 1.0, rect.bottom() - 1.0));
                            painter.rect_filled(r, 2.0, amber.gamma_multiply(0.45));
                        }
                    }
                    // drawn over the highlight, so the numbers stay readable
                    painter.text(at, egui::Align2::LEFT_CENTER, line, font, text::MAIN);
                }
                let resp = resp.on_hover_text(line);
                if let Some(id) = prim {
                    if resp.clicked() {
                        if ui.input(|i| i.modifiers.command) {
                            let mut ids: std::collections::BTreeSet<u64> = p.also.clone();
                            ids.extend(p.selected);
                            if !ids.remove(&id) {
                                ids.insert(id);
                            }
                            actions.push(Action::SelectLines(ids.into_iter().collect()));
                        } else {
                            actions.push(Action::Select(id));
                        }
                        // picked here: the list stays where it is
                        st.followed = Some(id);
                    }
                }
            }
        });
    });
    if let Some(x) = problems.get(st.problem) {
        let n = problems.len();
        let mut go = None;
        egui::Frame::group(ui.style()).stroke(egui::Stroke::new(1.0, x.colour)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_sized([(ui.available_width() - 80.0).max(60.0), 16.0], egui::Label::new(egui::RichText::new(&x.title).strong()).truncate());
                if ui.small_button("<").clicked() {
                    go = Some((st.problem + n - 1) % n);
                }
                ui.label(format!("{}/{n}", st.problem + 1));
                if ui.small_button(">").clicked() {
                    go = Some((st.problem + 1) % n);
                }
            });
            ui.weak(ta("part.on_line", &[&(x.line + 1).to_string()]));
            if let Some(id) = x.prim {
                ui.horizontal_wrapped(|ui| {
                    if x.fixable && ui.button(t("part.repair")).clicked() {
                        actions.push(Action::Repair(id));
                    }
                    if ui.button(t("part.show_line")).clicked() {
                        actions.push(Action::Select(id));
                    }
                    if ui.add_enabled(!p.read_only, egui::Button::new(t("dbg.delete_line"))).clicked() {
                        actions.push(Action::Select(id));
                        actions.push(Action::Delete);
                    }
                });
            }
        });
        if let Some(k) = go {
            st.problem = k;
            if let Some(id) = problems[k].prim {
                actions.push(Action::Select(id));
            }
        }
    }
    ui.horizontal(|ui| {
        ui.weak(ta("dbg.lines", &[&lines.len().to_string()]));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // the chosen lines, or the whole text when none is
            if ui.button(t("part.copy_problems")).clicked() {
                let chosen: Vec<&str> = lines.iter().filter(|l| l.1.is_some_and(|id| p.selected == Some(id) || p.also.contains(&id))).map(|l| l.0).collect();
                ui.ctx().copy_text(if chosen.is_empty() { st.buf.clone() } else { chosen.join("\n") });
            }
        });
    });
}

/// The strip of tools at the left edge: the lines to add, and the tools panel.
fn tool_rail(ui: &mut egui::Ui, p: &mut Panels, actions: &mut Vec<Action>) {
    use tessera_studio_ui::icons::{button, Glyph};
    egui::Panel::left("part_tools").exact_size(40.0).resizable(false).show(ui, |ui| {
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            use super::manipulate::Manip;
            let manipulating = p.manipulator.map(|(m, ..)| m);
            if button(ui, Glyph::Cursor, p.draw.is_none() && manipulating.is_none(), &t("part.tool_select")).clicked() {
                actions.push(Action::Tool(None));
            }
            for (glyph, mode, key) in [(Glyph::Move, Manip::Move, "part.tool_move"), (Glyph::Rotate, Manip::Rotate, "part.tool_rotate"), (Glyph::Scale, Manip::Scale, "part.tool_scale")] {
                if button(ui, glyph, manipulating == Some(mode), &t(key)).clicked() {
                    actions.push(Action::Manipulate(Some(mode)));
                }
            }
            ui.separator();
            for (glyph, key, code) in [(Glyph::Face, "part.tool_tri", 3u8), (Glyph::Grid, "part.tool_quad", 4), (Glyph::Line, "part.tool_line", 2), (Glyph::Pen, "part.tool_cond", 5)] {
                if button(ui, glyph, p.draw.is_some_and(|d| d.code == code), &t(key)).clicked() {
                    actions.push(Action::Tool(Some(code)));
                }
            }
            ui.separator();
            // the two operations used most: the same as the keys E and M
            if button(ui, Glyph::Extrude, false, &format!("{}  E", t("tool.extrude"))).clicked() {
                actions.push(Action::OpenTool("part.extrude"));
            }
            if button(ui, Glyph::Merge, false, &format!("{}  M", t("tool.merge"))).clicked() {
                actions.push(Action::OpenTool("part.merge"));
            }
            ui.separator();
            if button(ui, Glyph::Gear, false, &t("part.tool_ops")).clicked() {
                p.dock.open("ops");
            }
            if button(ui, Glyph::Page, false, &t("tab.part_primgen")).clicked() {
                *p.primgen_open = true;
            }
        });
    });
}

#[cfg(test)]
mod outline_tests {
    use super::*;

    #[test]
    fn a_face_seen_edge_on_draws_no_spike() {
        let sliver = [egui::pos2(100.0, 100.0), egui::pos2(400.0, 101.0), egui::pos2(250.0, 100.6)];
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            face(ui.painter(), &sliver, egui::Color32::RED, egui::Stroke::new(2.0, egui::Color32::WHITE));
        });
        out.textures_delta.clear();
        let bounds = egui::Rect::from_points(&sliver).expand(4.0);
        for clipped in ctx.tessellate(out.shapes, out.pixels_per_point) {
            let egui::epaint::Primitive::Mesh(mesh) = clipped.primitive else { continue };
            assert!(mesh.vertices.iter().all(|v| bounds.contains(v.pos)));
        }
    }
}

#[cfg(test)]
mod text_tests {
    use super::*;

    #[test]
    fn each_geometry_line_of_the_text_is_tied_to_its_primitive() {
        let text = "0 Part\n2 24 0 0 0 10 0 0\n4 16 bad\n0 BFC\n2 24 0 0 0 0 0 10\n";
        let doc = PartDoc::from_text(text);
        let ids: Vec<u64> = doc.prims().map(|(i, _)| i).collect();
        let tied: Vec<Option<u64>> = lines_of(text, &doc).iter().map(|l| l.1).collect();
        assert_eq!(tied, vec![None, Some(ids[0]), None, None, Some(ids[1])]);
    }
}

/// One fact of the status bar, in a small pill; true when it was clicked.
fn status_pill(ui: &mut egui::Ui, text: String, tint: Option<egui::Color32>) -> bool {
    let ink = tint.unwrap_or(tessera_studio_ui::tokens::text::SECONDARY);
    let galley = ui.painter().layout_no_wrap(text, egui::FontId::proportional(11.0), ink);
    let (rect, response) = ui.allocate_exact_size(galley.size() + egui::vec2(18.0, 6.0), egui::Sense::click());
    let fill = if response.hovered() { ui.visuals().widgets.hovered.bg_fill } else { ui.visuals().widgets.inactive.bg_fill };
    ui.painter().rect_filled(rect, 10.0, fill);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
    response.clicked()
}

type Paint = fn(&egui::Painter, egui::Pos2, egui::Color32);

/// A row of icon toggles in one rounded track (one is on); the index clicked, if it is not the current one.
fn icon_group(ui: &mut egui::Ui, icons: &[Paint], tips: &[String], current: usize) -> Option<usize> {
    let size = 28.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size * icons.len() as f32 + 4.0, size), egui::Sense::hover());
    ui.painter().rect_filled(rect, 7.0, ui.visuals().extreme_bg_color);
    let mut chosen = None;
    for (i, paint) in icons.iter().enumerate() {
        let cell = egui::Rect::from_min_size(rect.min + egui::vec2(2.0 + size * i as f32, 2.0), egui::vec2(size - 0.0, size - 4.0));
        let response = ui.interact(cell, ui.scope_id().with(("icon_group", icons.len(), i)), egui::Sense::click()).on_hover_text(&tips[i]);
        let on = i == current;
        if on {
            ui.painter().rect_filled(cell, 5.0, egui::Color32::from_rgb(0xFF, 0xB3, 0x00));
        }
        let ink = if on { egui::Color32::from_rgb(26, 26, 31) } else if response.hovered() { tessera_studio_ui::tokens::text::MAIN } else { tessera_studio_ui::tokens::text::SECONDARY };
        paint(ui.painter(), cell.center(), ink);
        if response.clicked() && !on {
            chosen = Some(i);
        }
    }
    chosen
}

fn icon_auto(p: &egui::Painter, c: egui::Pos2, k: egui::Color32) {
    let st = egui::Stroke::new(1.5, k);
    for (dx, dy) in [(0.0, 6.0), (6.0, 0.0)] {
        p.line_segment([c - egui::vec2(dx, dy), c + egui::vec2(dx, dy)], st);
    }
    for (dx, dy) in [(3.5, 3.5), (3.5, -3.5)] {
        p.line_segment([c - egui::vec2(dx, dy), c + egui::vec2(dx, dy)], egui::Stroke::new(1.0, k));
    }
}
fn icon_vertex(p: &egui::Painter, c: egui::Pos2, k: egui::Color32) {
    p.rect_filled(egui::Rect::from_center_size(c, egui::Vec2::splat(5.0)), 1.0, k);
}
fn icon_edge(p: &egui::Painter, c: egui::Pos2, k: egui::Color32) {
    p.line_segment([c + egui::vec2(-6.0, 5.0), c + egui::vec2(6.0, -5.0)], egui::Stroke::new(1.6, k));
    p.circle_filled(c + egui::vec2(-6.0, 5.0), 1.8, k);
    p.circle_filled(c + egui::vec2(6.0, -5.0), 1.8, k);
}
fn icon_face(p: &egui::Painter, c: egui::Pos2, k: egui::Color32) {
    p.rect_stroke(egui::Rect::from_center_size(c, egui::vec2(12.0, 9.0)), 1.5, egui::Stroke::new(1.5, k), egui::StrokeKind::Middle);
}
fn hexagon(c: egui::Pos2, r: f32) -> Vec<egui::Pos2> {
    (0..6).map(|i| {
        let a = std::f32::consts::FRAC_PI_3 * i as f32 - std::f32::consts::FRAC_PI_2;
        c + egui::vec2(a.cos(), a.sin()) * r
    }).collect()
}
fn icon_sub(p: &egui::Painter, c: egui::Pos2, k: egui::Color32) {
    let h = hexagon(c, 7.0);
    p.add(egui::Shape::closed_line(h.clone(), egui::Stroke::new(1.3, k)));
    for i in [1, 3, 5] {
        p.line_segment([c, h[i]], egui::Stroke::new(1.0, k));
    }
}
fn icon_solid(p: &egui::Painter, c: egui::Pos2, k: egui::Color32) {
    p.add(egui::Shape::convex_polygon(hexagon(c, 7.0), k, egui::Stroke::NONE));
}
fn icon_wire(p: &egui::Painter, c: egui::Pos2, k: egui::Color32) {
    icon_sub(p, c, k);
}
fn icon_bfc(p: &egui::Painter, c: egui::Pos2, k: egui::Color32) {
    let h = hexagon(c, 7.0);
    p.add(egui::Shape::closed_line(h.clone(), egui::Stroke::new(1.3, k)));
    p.add(egui::Shape::convex_polygon(vec![h[0], h[1], h[2], h[3]], k, egui::Stroke::NONE));
}
fn icon_facets(p: &egui::Painter, c: egui::Pos2, k: egui::Color32) {
    let h = hexagon(c, 7.0);
    p.add(egui::Shape::closed_line(h.clone(), egui::Stroke::new(1.3, k)));
    p.add(egui::Shape::closed_line(vec![h[0], h[2], h[4]], egui::Stroke::new(1.0, k)));
}
/// A horseshoe magnet.
fn icon_magnet(p: &egui::Painter, c: egui::Pos2, k: egui::Color32) {
    let st = egui::Stroke::new(1.6, k);
    let pts: Vec<egui::Pos2> = (0..=12).map(|i| { let a = std::f32::consts::PI * i as f32 / 12.0; c + egui::vec2(-a.cos() * 5.0, -1.0 - a.sin() * 5.5) }).collect();
    p.add(egui::Shape::line(pts, st));
    p.line_segment([c + egui::vec2(-5.0, -1.0), c + egui::vec2(-5.0, 5.0)], st);
    p.line_segment([c + egui::vec2(5.0, -1.0), c + egui::vec2(5.0, 5.0)], st);
}

fn icon_outlines(p: &egui::Painter, c: egui::Pos2, k: egui::Color32) {
    p.rect_stroke(egui::Rect::from_center_size(c, egui::vec2(12.0, 10.0)), 2.0, egui::Stroke::new(1.5, k), egui::StrokeKind::Middle);
}
