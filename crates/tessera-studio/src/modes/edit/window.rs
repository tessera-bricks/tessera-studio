//! The editor in its window: pointer, keys and each frame.

use super::*;

/// Which way along `axis` (drawn world) "right / up" goes; `None` for up / down on a lying axis.
pub(super) fn arrow_sign(axis: Vec3, yaw: f32, up_down: bool) -> Option<f32> {
    if axis.y.abs() > 0.8 {
        return Some(axis.y.signum());
    }
    if up_down {
        return None;
    }
    let (sin, cos) = yaw.sin_cos();
    // pointing at the viewer, right means away
    let mut across = axis.x * cos - axis.z * sin;
    if across.abs() < 0.2 {
        across = -axis.x * sin - axis.z * cos;
    }
    Some(if across >= 0.0 { 1.0 } else { -1.0 })
}

/// The pointer moved while a pin or an axle is dragged: a hole under it catches the part, shown
/// there as a ghost. Returns false when none does: the drag then goes on as for any part.
/// Whether the pointer is over one of the selected parts: there a press is for the part before a handle's shaft.
fn over_selected_part(d: &mut Data, l: &Live) -> bool {
    let (o, dir) = cursor_ray(l);
    d.ws.pick(o, dir).is_some_and(|(id, _)| d.ws.is_selected(id))
}

pub(super) fn catch(d: &mut Data, l: &mut Live, ppp: f32) -> bool {
    let (Some(gv), Some(catching), Drag::Move { starts, .. }) = (l.gizmo_view, &l.catching, &l.drag) else { return false };
    let cursor = [l.cursor.x as f32, l.cursor.y as f32];
    // a click that wobbles catches nothing; Cmd / Ctrl held places freely
    let travelled = l.press.is_none_or(|(p, _)| (p.x - l.cursor.x).hypot(p.y - l.cursor.y) > 6.0);
    let free = l.mods.super_key() || l.mods.control_key();
    // the closest on screen; of two at the same place, the one in front
    let found = catching
        .mouths
        .iter()
        .enumerate()
        .filter(|_| travelled && !free)
        .filter_map(|(i, m)| {
            let (p, depth) = mouth_on_screen(d, &gv, m)?;
            let mut away = (p[0] - cursor[0]).hypot(p[1] - cursor[1]);
            // anywhere along a pin or an axle
            if onto(m) {
                if let Some((p, q)) = shaft_on_screen(d, &gv, m) {
                    away = crate::gizmo::dist_to_segment(cursor, p, q);
                }
            }
            (away <= CATCH * ppp).then_some((i, ((away / (8.0 * ppp)) as i32, depth)))
        })
        .min_by(|a, b| a.1 .0.cmp(&b.1 .0).then(a.1 .1.total_cmp(&b.1 .1)))
        .map(|f| f.0);
    // a hole picked by its mark keeps the part while the pointer stays near; Alt takes the other face
    let forced_now = catching.forced.filter(|(_, at)| !free && (at[0] - cursor[0]).hypot(at[1] - cursor[1]) <= FORCED * ppp).map(|f| f.0);
    let found = forced_now.or(found).map(|i| if catching.swap { partner(&catching.mouths, i).unwrap_or(i) } else { i });
    let held = starts.clone();
    let before = catching.caught;
    // where along an axle the pointer is
    let along = found
        .map(|i| catching.mouths[i])
        .filter(|m| m.kind == tessera_core::connect::ConnectorKind::Axle)
        .and_then(|m| shaft_on_screen(d, &gv, &m).map(|(p, q)| {
            let (v, w) = ([q[0] - p[0], q[1] - p[1]], [cursor[0] - p[0], cursor[1] - p[1]]);
            f64::from(((v[0] * w[0] + v[1] * w[1]) / (v[0] * v[0] + v[1] * v[1]).max(1e-6)).clamp(0.0, 1.0)) * m.length
        }));
    let mut moved_along = false;
    if let Some(catching) = &mut l.catching {
        if forced_now.is_none() {
            catching.forced = None;
        }
        if found != before {
            (catching.caught, catching.choice, catching.turn, catching.deeper) = (found, 0, 0, 0.0);
        }
        if let Some(along) = along {
            moved_along = (along / 10.0).round() != (catching.along / 10.0).round();
            catching.along = along;
        }
    }
    match found {
        Some(_) => {
            if found != before || moved_along {
                pose_caught(d, l);
            }
            l.readout = l.catching.as_ref().map(|c| c.label.clone()).filter(|text| !text.is_empty());
            true
        }
        None => {
            // let go by the hole: back to where it was before moving it on the floor again
            if before.is_some() {
                for (id, m) in &held {
                    d.ws.ed.doc.set_matrix(*id, *m);
                }
                d.ws.ghost_preview.clear();
                d.status.clear();
                l.readout = None;
                l.stale_sel = true;
            }
            false
        }
    }
}

/// Shows what is dragged in the hole that has caught it.
pub(super) fn pose_caught(d: &mut Data, l: &mut Live) {
    let (Some(catching), Drag::Move { starts, moved, .. }) = (&mut l.catching, &mut l.drag) else { return };
    let Some(mouth) = catching.caught.map(|i| catching.mouths[i]) else { return };
    // a pin side is a part with holes going onto it; anything else, a pin or axle into a hole
    let poses = match mouth.kind {
        tessera_core::connect::ConnectorKind::Pin => d.ws.onto_poses(starts, &mouth, catching.grab, catching.choice, catching.turn, d.angle),
        tessera_core::connect::ConnectorKind::Axle => d.ws.axle_poses(starts, &mouth, catching.grab, catching.along, catching.choice, catching.turn, d.angle),
        tessera_core::connect::ConnectorKind::Ball | tessera_core::connect::ConnectorKind::BallSocket => d.ws.ball_poses(starts, &mouth, catching.turn, d.angle),
        _ => d.ws.thread_poses_deep(starts, &mouth, Some(catching.grab), catching.choice, catching.turn, d.angle, catching.deeper),
    };
    let is_ball = super::ball(&mouth);
    // say which side is presented, and what T does
    let kinds = match mouth.kind {
        _ if onto(&mouth) || is_ball => None,
        _ => d.ws.thread_kinds(starts, &mouth, Some(catching.grab), catching.choice),
    };
    let side = |k| t(if k == tessera_core::connect::ConnectorKind::Axle { "me.side_axle" } else { "me.side_pin" });
    catching.label = match kinds {
        _ if is_ball => t("me.ball_label"),
        Some((now, next)) if now != next => ta("me.thread_side", &[&side(now), &side(next)]),
        _ => t("me.thread_flip"),
    };
    let filled = catching.caught.map(|i| catching.filled[i].clone()).unwrap_or_default();
    let occupant = filled.first().and_then(|&o| d.ws.ed.doc.get(o)).map(|p| p.part.trim_end_matches(".dat").to_string());
    let full = poses.is_none();
    // the lines as they would be, to look for twins
    let placed: Option<Vec<_>> = poses.map(|poses| starts.iter().zip(poses).filter_map(|(&(id, start), m)| d.ws.ed.doc.get(id).map(|line| (tessera_core::edit::Placed { matrix: start, ..line.clone() }, m))).collect());
    match placed {
        // over a filled hole it may well land on its twin: that is the one it would replace
        Some(group) if occupant.is_some() || !d.ws.would_double(&group) => {
            for (line, m) in &group {
                d.ws.ed.doc.set_matrix(line.id, *m);
            }
            d.ws.ghost_preview = group.iter().map(|g| g.0.id).collect();
            d.status = t(match (is_ball, d.ws.ball_pair) {
                (true, crate::workspace::BallPair::Both) => "me.ball_pair",
                (true, crate::workspace::BallPair::TooFar) => "me.ball_far",
                (true, _) => "me.ball_hint",
                _ => "me.thread_hint",
            });
            *moved = true;
        }
        // the same part is there, or the pin side is full: stay where the drag began
        _ => {
            for (id, start) in starts.iter() {
                d.ws.ed.doc.set_matrix(*id, *start);
            }
            d.ws.ghost_preview.clear();
            d.status = t(match (full, mouth.kind) {
                (true, tessera_core::connect::ConnectorKind::Axle) => "me.axle_full",
                (true, _) => "me.pin_full",
                _ => "me.twin",
            });
        }
    }
    if filled.iter().any(|&id| d.ws.is_group(id)) {
        catching.label = t("me.filled_group");
        d.status = t("me.filled_group");
    } else if let Some(occupant) = occupant {
        catching.label = ta("me.thread_filled", &[&occupant]);
        d.status = t("me.filled_hint");
    }
    l.readout = Some(catching.label.clone());
    l.stale_sel = true;
}

/// The part in hand: once the pointer is over the view, the part is put there for real and dragged
/// along with it (so it clicks onto studs and holes as any drag does), drawn as a ghost.
pub(super) fn carry_step(d: &mut Data, l: &mut Live, ppp: f32) {
    let Some(part) = d.hold.clone() else { return };
    if l.carry_id.is_none() && inside(l.view_rect, l.cursor) && matches!(l.drag, Drag::None) {
        let (o, dir) = cursor_ray(l);
        let at = match d.ws.pick(o, dir) {
            Some((_, t)) => Some([o[0] + dir[0] * t, o[1] + dir[1] * t, o[2] + dir[2] * t]),
            None => tessera_core::edit::ray_plane_y(o, dir, 0.0),
        };
        let Some(p) = at else { return };
        let Some(id) = d.ws.add(&part, d.color, p[0], p[2]) else {
            d.status = ta("me.part_failed", &[&part]);
            d.hold = None;
            return;
        };
        let starts = d.ws.selection_starts();
        d.ws.ed.checkpoint(); // the whole follow is one undo step
        (l.catching, l.copying) = (catching_for(d, &starts, p), Copying::No);
        l.drag = Drag::Move { starts, clicked: id, plane_y: p[1], p0: p, moved: false };
        l.carry_id = Some(id);
        l.stale_all = true;
    }
    if let Some(id) = l.carry_id {
        move_drag(d, l, ppp);
        // drawn see-through: it is not down yet
        d.ws.ghost_preview = vec![id];
    }
}

/// A turn (or any other change of the parts) while they are dragged or in hand: the drag goes on from the parts as they are now,
/// else the next move would put them back as they were when it began (a beam turned upright lying on its back again).
fn rebase_drag(d: &mut Data, l: &mut Live) {
    let Drag::Move { plane_y, .. } = l.drag else { return };
    let (o, dir) = cursor_ray(l);
    let Some(p) = tessera_core::edit::ray_plane_y(o, dir, plane_y).filter(|_| dir[1].abs() > 0.08) else { return };
    let now = d.ws.selection_starts();
    if let Drag::Move { starts, p0, .. } = &mut l.drag {
        if now.iter().zip(starts.iter()).any(|(a, b)| a.1 != b.1) {
            (*starts, *p0) = (now, p);
        }
    }
}

/// A click puts the part in hand down; with Shift it stays in hand for the next one.
fn carry_drop(d: &mut Data, l: &mut Live, ppp: f32) {
    if !filled_under(l).is_empty() {
        return;
    }
    end_catching(d, l);
    d.ws.guide_lines.clear();
    l.readout = None;
    if let Drag::Move { moved: false, .. } = l.drag {
        d.ws.ed.cancel_checkpoint();
    }
    d.ws.ghost_preview.clear();
    if let Some(part) = d.hold.clone() {
        d.parts_panel.used(&part);
    }
    d.placed_from_stock();
    (l.drag, l.carry_id, l.press, l.copying) = (Drag::None, None, None, Copying::No);
    l.stale_all = true;
    if l.mods.shift_key() {
        // the next one follows at once
        carry_step(d, l, ppp);
    } else {
        d.hold = None;
    }
}

/// Escape or the right button: the part in hand is let go, and the ghost goes.
pub(super) fn carry_cancel(d: &mut Data, l: &mut Live) {
    if l.carry_id.is_some() {
        if let Drag::Move { moved, .. } = l.drag {
            if moved {
                d.ws.undo();
            } else {
                d.ws.ed.cancel_checkpoint();
            }
        }
        // and the part itself, which was added when the ghost appeared
        d.ws.undo();
        end_catching(d, l);
        d.ws.guide_lines.clear();
        d.ws.ghost_preview.clear();
        (l.drag, l.carry_id, l.press, l.readout, l.copying) = (Drag::None, None, None, None, Copying::No);
        l.stale_all = true;
    }
    d.hold = None;
}

/// The dragged parts follow the pointer: into the hole that catches them, else across the floor.
pub(super) fn move_drag(d: &mut Data, l: &mut Live, ppp: f32) {
    // the copy is not there yet: the original does not move
    if l.copying == Copying::Wanted {
        return;
    }
    // a hole under the cursor takes the pin or axle being dragged
    if catch(d, l, ppp) {
        return;
    }
    let (o, dir) = cursor_ray(l);
    // Shift places several parts while one is in hand: it does not constrain the move then
    let straight = l.mods.shift_key() && l.carry_id.is_none();
    let Drag::Move { starts, plane_y, p0, moved, .. } = &mut l.drag else { return };
    // looking almost level, the floor runs away: the parts would jump far
    let Some(p) = tessera_core::edit::ray_plane_y(o, dir, *plane_y).filter(|_| dir[1].abs() > 0.08) else { return };
    let (mut dx, mut dz) = (p[0] - p0[0], p[2] - p0[2]);
    // Shift: along one axis only
    if straight {
        if dx.abs() >= dz.abs() {
            dz = 0.0;
        } else {
            dx = 0.0;
        }
    }
    // A click wobbles the mouse by a pixel or two: do nothing until the drag crosses a grid cell
    // (and keep following once it has).
    let cell = tessera_core::edit::snap_delta;
    let step = d.ws.grid.max(2.0);
    let crossed = cell(dx, step) != 0.0 || cell(dz, step) != 0.0;
    // Blocked by another part: it stays at the last free spot.
    // the studs under take the parts, unless ⌘ asks for a free place
    let magnet = d.ws.snap_connections && !l.mods.super_key();
    d.ws.free_drag = l.mods.super_key();
    // Y is down: a ray that climbs comes from under the model
    d.ws.from_below = dir[1] < 0.0;
    if (crossed || *moved) && d.ws.drag_group(starts, dx, dz, magnet) {
        *moved = true;
        // Only the dragged parts change: the rest is untouched.
        l.stale_sel = true;
        l.readout = travel(d, starts);
    }
}

/// One frame of that slide, when parts are being dragged. True while the view slides.
pub(super) fn slide_at_edge(d: &mut Data, l: &mut Live, ppp: f32, dt: f32) -> bool {
    if !matches!(l.drag, Drag::Move { .. }) || l.copying == Copying::Wanted || l.view_rect[3] <= 0.0 {
        return false;
    }
    // not on a mere press near the edge
    if l.press.is_some_and(|(p, _)| (p.x - l.cursor.x).hypot(p.y - l.cursor.y) < 6.0) {
        return false;
    }
    let [x, y] = edge_push(l.view_rect, [l.cursor.x as f32, l.cursor.y as f32], ppp);
    if x == 0.0 && y == 0.0 {
        return false;
    }
    // a long frame must not throw the view away
    let dt = f64::from(dt.min(0.05));
    d.view.pan(&mut l.camera, f64::from(x) * dt, f64::from(y) * dt, l.view_rect[3]);
    move_drag(d, l, ppp);
    true
}

/// The rings of the holes near the cursor that take the dragged part, and the axis of the one that
/// has caught it.
/// The key of a mark was pressed during a drag: the hole it names, on the part under the pointer,
/// takes the dragged part.
fn thread_by_mark(d: &mut Data, l: &mut Live, mark: &str, ppp: f32) {
    let (Some(gv), Some(catching)) = (l.gizmo_view, &l.catching) else { return };
    let cursor = [l.cursor.x as f32, l.cursor.y as f32];
    let Some(part) = marked_part(d, &gv, catching, cursor, ppp) else { return };
    let Some(front) = hole_marks(d, &gv, &catching.mouths, part).into_iter().find(|(_, m)| m == mark).map(|f| f.0) else { return };
    if let Some(catching) = &mut l.catching {
        let target = if catching.swap { partner(&catching.mouths, front).unwrap_or(front) } else { front };
        catching.forced = Some((front, cursor));
        (catching.caught, catching.choice, catching.turn) = (Some(target), 0, 0);
    }
    pose_caught(d, l);
}

/// Alt: the part goes in by the other face of the hole.
fn flip_face(d: &mut Data, l: &mut Live) {
    if let Some(catching) = &mut l.catching {
        catching.swap = !catching.swap;
        if let Some(c) = catching.caught {
            catching.caught = Some(partner(&catching.mouths, c).unwrap_or(c));
        }
    }
    pose_caught(d, l);
}

pub(super) fn thread_overlay(d: &Data, l: &Live, ppp: f32) -> ThreadOverlay {
    let mut out = ThreadOverlay::default();
    if let (Some(gv), true) = (l.gizmo_view, matches!(l.drag, Drag::Move { .. })) {
        for (a, b) in &d.ws.guide_lines {
            let (a, b) = (d.ws.drawn(*a), d.ws.drawn(*b));
            if let Some((p, q)) = crate::light_gizmos::project(&gv.camera, gv.rect, a.to_array().map(f64::from)).zip(crate::light_gizmos::project(&gv.camera, gv.rect, b.to_array().map(f64::from))) {
                out.guides.push((p, q));
            }
        }
    }
    if let (Some(gv), Some(at)) = (l.gizmo_view, l.pivot) {
        out.pivot = crate::light_gizmos::project(&gv.camera, gv.rect, d.ws.drawn(at).to_array().map(f64::from));
        // the other places it could turn about
        if matches!(d.tool, Tool::Move | Tool::Rotate) {
            for o in &l.pivot_options {
                if norm3(sub3(*o, at)) < 1.0 {
                    continue;
                }
                if let Some(p) = crate::light_gizmos::project(&gv.camera, gv.rect, d.ws.drawn(*o).to_array().map(f64::from)) {
                    out.pivot_options.push(p);
                }
            }
        }
    }
    let (Some(gv), Some(catching)) = (l.gizmo_view, &l.catching) else { return out };
    if l.mods.super_key() || l.mods.control_key() {
        return out;
    }
    let cursor = [l.cursor.x as f32, l.cursor.y as f32];
    let screen = |p: Vec3| crate::light_gizmos::project(&gv.camera, gv.rect, p.to_array().map(f64::from));
    for (i, m) in catching.mouths.iter().enumerate() {
        let caught = catching.caught == Some(i);
        // pins and axles are lit whole, wherever the pointer is
        if onto(m) {
            if let Some((p, q)) = shaft_on_screen(d, &gv, m) {
                out.shafts.push((p, q, caught));
            }
            if caught {
                let at = d.ws.drawn(m.at);
                let inward = (d.ws.drawn(add3(m.at, m.inward)) - at).normalize_or_zero();
                out.axis = screen(at - inward * 40.0).zip(screen(at + inward * (m.length as f32 + 40.0)));
            }
            continue;
        }
        // the mouth held by the other face looks away from the camera: it is seen through the part
        let Some(p) = mouth_on_screen(d, &gv, m).map(|f| f.0).or_else(|| caught.then(|| screen(d.ws.drawn(m.at))).flatten()) else { continue };
        if !caught && (p[0] - cursor[0]).hypot(p[1] - cursor[1]) > LIT * ppp {
            continue;
        }
        let ring_of = |m: &Mouth| {
            let at = d.ws.drawn(m.at);
            let inward = (d.ws.drawn(add3(m.at, m.inward)) - at).normalize_or_zero();
            let side = inward.any_orthonormal_vector();
            let other = inward.cross(side);
            (0..=20)
                .filter_map(|k| {
                    let a = k as f32 / 20.0 * std::f32::consts::TAU;
                    screen(at + (side * a.cos() + other * a.sin()) * 9.0)
                })
                .collect::<Vec<_>>()
        };
        let at = d.ws.drawn(m.at);
        let inward = (d.ws.drawn(add3(m.at, m.inward)) - at).normalize_or_zero();
        out.rings.push((ring_of(m), caught, !catching.filled[i].is_empty()));
        // the other face of the hole that holds the part, seen through it
        if caught {
            if let Some(j) = partner(&catching.mouths, i) {
                out.far_rings.push(ring_of(&catching.mouths[j]));
            }
        }
        if caught {
            out.axis = screen(at - inward * 90.0).zip(screen(at + inward * m.length as f32));
        }
    }
    // the marks of the holes of the part under the pointer
    if let Some(part) = marked_part(d, &gv, catching, cursor, ppp) {
        for (k, mark) in hole_marks(d, &gv, &catching.mouths, part) {
            let Some((p, _)) = mouth_on_screen(d, &gv, &catching.mouths[k]) else { continue };
            let held = catching.caught == Some(k) || partner(&catching.mouths, k).is_some_and(|j| catching.caught == Some(j));
            out.flags.push((p, mark, held));
        }
    }
    out
}

pub(super) fn draw_threading(painter: &egui::Painter, ppp: f32, overlay: &ThreadOverlay) {
    let point = |p: [f32; 2]| egui::pos2(p[0] / ppp, p[1] / ppp);
    for (a, b) in &overlay.guides {
        painter.extend(egui::Shape::dashed_line(&[point(*a), point(*b)], egui::Stroke::new(1.5, egui::Color32::from_rgb(0xFF, 0x3D, 0xCB)), 7.0, 4.0));
    }
    let amber = tessera_studio_ui::tokens::ACCENT;
    // the pivot of the selected part: a ring and a dot
    if let Some(p) = overlay.pivot {
        let c = point(p);
        painter.circle_stroke(c, 11.0, egui::Stroke::new(3.0, egui::Color32::BLACK.gamma_multiply(0.6)));
        painter.circle_stroke(c, 11.0, egui::Stroke::new(2.0, amber));
        painter.circle_filled(c, 3.5, amber);
    }
    // the other places it could turn about: a click takes one
    for p in &overlay.pivot_options {
        let c = point(*p);
        painter.circle_filled(c, 5.5, egui::Color32::BLACK.gamma_multiply(0.6));
        painter.circle_filled(c, 4.0, amber.gamma_multiply(0.55));
    }
    for (a, b, caught) in &overlay.shafts {
        let glow = egui::Color32::from_rgba_unmultiplied(0xFF, 0xB3, 0x00, if *caught { 170 } else { 105 });
        painter.line_segment([point(*a), point(*b)], egui::Stroke::new(if *caught { 11.0 } else { 7.0 }, glow));
    }
    if let Some((a, b)) = overlay.axis {
        painter.extend(egui::Shape::dashed_line(&[point(a), point(b)], egui::Stroke::new(2.0, amber), 8.0, 6.0));
    }
    let red = egui::Color32::from_rgb(0xE5, 0x48, 0x4D);
    for (ring, caught, filled) in &overlay.rings {
        let color = if *filled { red } else { amber };
        let points: Vec<egui::Pos2> = ring.iter().map(|&p| point(p)).collect();
        if *caught {
            painter.add(egui::Shape::line(points.clone(), egui::Stroke::new(5.5, egui::Color32::WHITE)));
        }
        painter.add(egui::Shape::line(points, egui::Stroke::new(if *caught { 3.0 } else { 1.8 }, color)));
    }
    // the other face of the hole that holds the part, in light blue: no need to turn the part
    let cyan = egui::Color32::from_rgb(0x4F, 0xC3, 0xF7);
    for ring in &overlay.far_rings {
        let points: Vec<egui::Pos2> = ring.iter().map(|&p| point(p)).collect();
        painter.add(egui::Shape::convex_polygon(points.clone(), cyan.gamma_multiply(0.14), egui::Stroke::NONE));
        painter.extend(egui::Shape::dashed_line(&points, egui::Stroke::new(2.2, cyan), 4.0, 3.0));
    }
    // the marks above the holes
    let dark = tessera_studio_ui::tokens::bg::FIELD;
    for (at, mark, held) in &overlay.flags {
        let c = point(*at) - egui::vec2(0.0, 22.0);
        let (fill, line, ink) = if *held { (amber, amber, tessera_studio_ui::tokens::text::ON_ACCENT) } else { (dark, tessera_studio_ui::tokens::text::SECONDARY, tessera_studio_ui::tokens::text::MAIN) };
        let r = egui::Rect::from_center_size(c, egui::vec2(20.0, 17.0));
        painter.add(egui::Shape::convex_polygon(vec![c + egui::vec2(-4.0, 8.0), c + egui::vec2(4.0, 8.0), c + egui::vec2(0.0, 14.0)], fill, egui::Stroke::new(1.0, line)));
        painter.rect(r, 4.0, fill, egui::Stroke::new(1.0, line), egui::StrokeKind::Inside);
        painter.text(c, egui::Align2::CENTER_CENTER, mark, egui::FontId::proportional(11.0), ink);
    }
    let colour = |c: u8| match c & 7 {
        super::align::AXIS_X => tessera_studio_ui::tokens::state::CRITICAL,
        super::align::AXIS_Y => egui::Color32::from_rgb(0x4C, 0xD9, 0x64),
        super::align::AXIS_Z | super::align::FROM => egui::Color32::from_rgb(0x4C, 0x8D, 0xFF),
        _ => amber,
    };
    for (points, c) in &overlay.marks {
        let (bold, faded) = (c & super::align::BOLD != 0, c & super::align::FADED != 0);
        let kind = c & 7;
        match points[..] {
            [p] => {
                painter.circle(point(p), 5.5, colour(kind), egui::Stroke::new(2.0, egui::Color32::WHITE));
            }
            _ => {
                let width = if bold { 5.0 } else if kind == super::align::UNDER || kind == super::align::FROM { 3.0 } else { 1.8 };
                let ink = if faded { colour(kind).gamma_multiply(0.3) } else { colour(kind) };
                let line: Vec<egui::Pos2> = points.iter().map(|&p| point(p)).collect();
                if bold {
                    painter.add(egui::Shape::line(line.clone(), egui::Stroke::new(width + 3.0, egui::Color32::from_white_alpha(150))));
                }
                painter.add(egui::Shape::line(line, egui::Stroke::new(width, ink)));
            }
        }
    }
    for (at, text) in &overlay.labels {
        let galley = painter.layout_no_wrap(text.clone(), egui::FontId::proportional(12.0), egui::Color32::WHITE);
        let rect = egui::Rect::from_min_size(point(*at) + egui::vec2(8.0, -20.0), galley.size() + egui::vec2(8.0, 4.0));
        painter.rect_filled(rect, 4.0, egui::Color32::from_black_alpha(180));
        painter.galley(rect.min + egui::vec2(4.0, 2.0), galley, egui::Color32::WHITE);
    }
}

impl EditMode {
    /// The `.tsra` the model was opened from: saving writes back into it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn with_archive_file(mut self, file: Option<PathBuf>) -> Self {
        if let Some(file) = file {
            self.data.bind_archive(file);
        }
        self
    }

    /// Shares the model with the other modes of the studio window.
    pub(crate) fn with_project(mut self, p: crate::project::SharedProject) -> Self {
        self.project = Some(p);
        self
    }

    pub(crate) fn new(win: &mut Win, mut d: Data, proxy: EventLoopProxy<AppEvent>) -> Result<EditMode, String> {
        // In the browser the model's library files may not be here yet: show nothing, fetch them, and
        // build when they arrive (`check_missing` is on from the start).
        let ready = d.missing_model().is_empty();
        let (scene, sel, primary) = if ready { d.scenes(&mut win.renderer)? } else { d.empty_scenes(&mut win.renderer)? };
        d.check_missing = !ready;
        let refit_after_build = !ready;
        let camera = fit_camera(&scene, &sel, 1.4);
        d.camera_target = camera.target;
        let live = Live {
            gizmo_view: None,
            bounds: None,
            content: None,
            grid: None,
            scene,
            sel,
            primary,
            camera,
            view_rect: [0.0; 4],
            cursor: PhysicalPosition::new(0.0, 0.0),
            drag: Drag::None,
            press: None,
            to_select: None,
            space: false,
            last_click: None,
            readout: None,
            catching: None,
            copying: Copying::No,
            mods: ModifiersState::empty(),
            refit: true,
            pan_depth: 0.0,
            pivot: None,
            pivot_options: Vec::new(),
            frame_selection: false,
            stale_all: !ready,
            stale_sel: false,
            split_ctx: None,
            picture: None,
            draft_scene: None,
            draft_for: None,
            focus_cur: None,
            focus_draft: None,
            halved: false,
            tutorial_cam: None,
            carry_id: None,
        };
        Ok(EditMode { proxy, fetching: false, refit_after_build, data: d, live, project: None })
    }

    fn draw(&mut self, win: &mut Win) -> Flow {
        let (d, l) = (&mut self.data, &mut self.live);
        d.poll_palette();
        d.make_room_for_stock();
        if std::mem::take(&mut d.ws.refused_double) {
            d.status = t("me.twin");
        }
        let ctx = win.ui.ctx.clone();
        if win.ui.state.shell.tutorial.active() {
            let snapshot = tutorial_snapshot(d, l);
            win.ui.state.shell.tutorial.observe(snapshot);
        }
        // the part the tutorial's step asks for, grey where it goes
        let wanted: Vec<(String, tessera_core::math::Mat)> = match win.ui.state.shell.tutorial.player() {
            Some(pl) if !pl.current_step().slots.is_empty() => {
                // the parts the user put down are not exactly where the pack drew them: the ghosts follow the
                // first part of the chapter (its plate), as the rest of the build hangs on it
                let first = pl.current_chapter().steps.first().and_then(|s| s.slots.first());
                let on_first = pl.step > 0;
                let offset = first.filter(|_| on_first).and_then(|f| {
                    let name = f.part.trim_end_matches(".dat").to_lowercase();
                    d.ed_lines().into_iter().find(|p| p.part.trim_end_matches(".dat").to_lowercase() == name).map(|p| [p.matrix[3] - f.at[0], p.matrix[7] - f.at[1], p.matrix[11] - f.at[2]])
                }).unwrap_or([0.0; 3]);
                pl.current_step()
                    .slots
                    .iter()
                    .map(|s| {
                        let o = s.orient.unwrap_or([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
                        let m = [o[0], o[1], o[2], s.at[0] + offset[0], o[3], o[4], o[5], s.at[1] + offset[1], o[6], o[7], o[8], s.at[2] + offset[2]];
                        (format!("{}.dat", s.part.trim_end_matches(".dat")), m)
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        if wanted != d.ws.target_ghosts {
            // a new step: the view is brought to where the part goes (once; the user is free to move it after)
            if !wanted.is_empty() {
                let n = wanted.len() as f32;
                let mut c = glam::Vec3::ZERO;
                for (_, m) in &wanted {
                    c += glam::Vec3::new(m[3] as f32, -m[7] as f32, -m[11] as f32) / n;
                }
                d.view.aim_at(&mut l.camera, c);
                l.camera.distance = l.camera.distance.clamp(160.0, 420.0);
            }
            d.ws.target_ghosts = wanted;
            l.stale_all = true;
        }
        let raw = win.egui_state.take_egui_input(&win.window);
        let title = d.title();
        if d.parts_panel.tab == parts::Tab::Parts {
            d.parts_panel.held = d.hold.clone();
            d.parts_panel.model = d.model_parts();
        }
        d.parts_panel.rebrickable = d.panels.elements_key.as_ref().is_some_and(|k| k.0.is_some());
        let overlap = if d.ws.avoid_overlaps { 0 } else { d.ws.selection_overlaps() };
        d.poll_settings(false);
        let part_centre = gizmo_centre(d, l);
        let mut threading = thread_overlay(d, l, win.ui.ctx.pixels_per_point());
        super::align::overlay(d, l, &mut threading);
        let ppp = win.ui.ctx.pixels_per_point();
        let live = Overlays {
            shell: Some(&mut win.ui.state.shell),
            save: Some(&mut win.ui.state.archive),
            overlap,
            gizmo_view: l.gizmo_view,
            bounds: l.bounds,
            hand: l.space,
            readout: l.readout.clone().map(|text| (text, [(l.cursor.x as f32) / ppp, (l.cursor.y as f32) / ppp])),
            gizmo_centre: part_centre.filter(|_| l.catching.is_none()),
            threading,
        };
        let mut panels = d.panels(live);
        let (mut out, actions, vp_pts) = draw(&ctx, raw, &mut panels);
        win.egui_state.handle_platform_output(&win.window, std::mem::take(&mut out.platform_output));
        // Commands from the menu bar.
        let mut actions = actions;
        match win.ui.state.shell.take_command() {
            Some("file.open") => actions.push(Action::Open),
            Some("file.save") => actions.push(Action::Save),
            Some("file.save_as") => actions.push(Action::SaveAs),
            Some("edit.undo") => actions.push(Action::Undo),
            Some("edit.redo") => actions.push(Action::Redo),
            Some("edit.rotate") => actions.push(Action::Rotate),
            Some("edit.duplicate") => actions.push(Action::Duplicate),
            Some("edit.delete") => actions.push(Action::Delete),
            Some("edit.recenter") => actions.push(Action::Recenter),
            Some("edit.straighten") => actions.push(Action::Straighten),
            Some("edit.floor") => actions.push(Action::DropToFloor),
            Some("edit.origin") => actions.push(Action::GroupOrigin),
            Some("edit.clean") => actions.push(Action::CleanCoordinates),
            Some("edit.reference") => actions.push(Action::TakeReference),
            Some("edit.axes") => actions.push(Action::ToggleAxes),
            Some("edit.debugger") => actions.push(Action::Analyze),
            Some("file.import_stock") => actions.push(Action::ImportStock),
            Some("view.frame") => l.refit = true,
            _ => {}
        }
        // The View chip: angle fades, looking through a shooting camera, lock.
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let fading = d.view.drive(&mut l.camera, Some(&mut d.shots), Some(&mut d.dock), dt);
        // egui settles its layout and uploads fonts over a couple of passes: when it asks to be
        // repainted right away, do so (otherwise the first frame stays empty).
        let repaint_now = fading || out.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.repaint_delay.is_zero());
        let ppp = out.pixels_per_point;
        l.view_rect = vp_pts.map(|v| v * ppp);
        win.window.set_title(&crate::host::window_title(&title));
        // parts held near an edge of the view: it slides that way, frame after frame
        if slide_at_edge(d, l, ppp, dt) {
            win.window.request_redraw();
        }

        d.camera_target = l.camera.target;
        if actions.contains(&Action::Open) {
            crate::gpu::open_dialog(&self.proxy, &mut win.ui.state.shell);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if std::mem::take(&mut d.ask_save) {
                win.ui.state.archive.open_with(d.save_offer());
                win.window.request_redraw();
            }
            if std::mem::take(&mut win.ui.state.archive.browse) {
                let dialog = rfd::FileDialog::new();
                d.asked.start(move || {
                    let picked = dialog.pick_folder();
                    Box::new(move |d: &mut Data| d.picked_folder = picked) as Then
                });
            }
            if let Some(folder) = d.picked_folder.take() {
                win.ui.state.archive.set_folder(folder.display().to_string());
            }
            if let Some(request) = win.ui.state.archive.request.take() {
                let path = request.path();
                let current = d.archive.as_deref().or(d.path.as_deref());
                if path.exists() && !request.replace && current != Some(path.as_path()) {
                    let lost = crate::archive_io::lost(&path, request.include);
                    win.ui.state.archive.confirm_replace(request, lost);
                } else {
                    d.save_picked(&request);
                }
                win.window.request_redraw();
            }
        }
        // a system panel answered: do what was waiting for it
        if let Some(then) = d.asked.take() {
            then(d);
            l.stale_all = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let import = actions.contains(&Action::ImportStock);
        #[cfg(not(target_arch = "wasm32"))]
        let from_file = actions.iter().find_map(|a| if let Action::LinkFile(i) = a { Some(*i) } else { None });
        #[cfg(not(target_arch = "wasm32"))]
        let find = actions.contains(&Action::FindParts);
        // a draft taken or looked at from the start screen: the document comes to the front
        if actions.iter().any(|a| matches!(a, Action::TakeDraft | Action::CompareDraft(true))) {
            win.ui.state.shell.start = false;
        }
        if d.apply(actions) {
            l.stale_all = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(id) = d.asked_part.take() {
            let doc = &d.ws.ed.doc;
            if let Some(name) = doc.get(id).map(|p| p.part.clone()) {
                // a part written inside the model's own file: its section opens as a copy (saved elsewhere)
                let embedded = doc.section_of(&name).map(|f| doc.file_lines_of(f).iter().map(|l| l.text.as_str()).filter(|l| !l.trim_start().to_uppercase().starts_with("0 FILE")).collect::<Vec<_>>().join("\n") + "\n");
                let copy = embedded.and_then(|text| {
                    let dir = std::env::temp_dir().join(format!("tessera-embedded-{}", std::process::id()));
                    std::fs::create_dir_all(&dir).ok()?;
                    let file = dir.join(name.replace(['/', '\\'], "_"));
                    std::fs::write(&file, text).ok()?;
                    Some(file)
                });
                if doc.section_of(&name).is_some() && copy.is_none() {
                    win.ui.state.toast.show(ta("me.part_embedded", &[&name]));
                } else {
                    let count = (0..doc.file_names().len()).flat_map(|f| doc.parts_of(f)).filter(|p| p.part == name).count();
                    let shell = &mut win.ui.state.shell;
                    shell.part_decided = Some(Some(tessera_studio_ui::part_picker::Choice { origin: tessera_studio_ui::part_picker::Origin::Model, name, description: String::new(), count, path: copy }));
                    shell.part_requested = Some(true);
                    win.window.request_redraw();
                }
            }
        }
        // the Frame button: the selection, else the whole model (the F key does the same)
        if std::mem::take(&mut d.want_frame) {
            if d.ws.selection().is_empty() {
                l.refit = true;
            } else {
                l.frame_selection = true;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if import {
            let mut dialog = rfd::FileDialog::new().add_filter(t("me.stock_filter"), &["csv", "pbg", "bsx", "xml"]).add_filter("CSV", &["csv"]).add_filter("LDCad", &["pbg"]).add_filter("BrickStore", &["bsx", "xml"]).set_title(t("me.stock_import"));
            if let Some(dir) = d.folder() {
                dialog = dialog.set_directory(dir);
            }
            d.asked.start(move || {
                let file = dialog.pick_file();
                Box::new(move |d: &mut Data| {
                    if let Some(file) = file {
                        d.import_stock(&file);
                    }
                }) as Then
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(i) = from_file {
            let mut dialog = rfd::FileDialog::new().add_filter("LDraw", &["dat", "mpd", "ldr"]).set_title(t("me.stock_file"));
            if let Some(dir) = d.folder() {
                dialog = dialog.set_directory(dir);
            }
            d.asked.start(move || {
                let file = dialog.pick_file();
                Box::new(move |d: &mut Data| {
                    if let Some(file) = file {
                        d.part_from_file(i, &file);
                    }
                }) as Then
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        if find {
            let mut dialog = rfd::FileDialog::new().add_filter("LDraw", &["mpd", "ldr", "dat"]).set_title(t("me.stock_file"));
            if let Some(dir) = d.folder() {
                dialog = dialog.set_directory(dir);
            }
            d.asked.start(move || {
                let file = dialog.pick_file();
                Box::new(move |d: &mut Data| {
                    if let Some(file) = file {
                        let found = d.find_parts_in(&file);
                        d.status = tn("me.stock_found", found, &[]);
                    }
                }) as Then
            });
        }
        // An action asked for library files (adding a part): fetch them, then it is applied again.
        if !d.to_fetch.is_empty() {
            let names = std::mem::take(&mut d.to_fetch);
            if !self.fetching {
                self.fetching = true;
                d.fetch(names, &self.proxy);
            }
        }
        // While files are on their way, do not look again: finding what is missing builds the whole
        // model, which is slow for a big one.
        let mut ready = !self.fetching;
        if ready && l.stale_all && d.check_missing {
            let missing = d.missing_model();
            if !missing.is_empty() {
                self.fetching = true;
                ready = false;
                d.fetch(missing, &self.proxy);
            }
            d.check_missing = false;
        }
        let mut rebuilt = false;
        if ready && (l.stale_all || l.stale_sel) {
            match d.scenes(&mut win.renderer) {
                Ok((s, sel, primary)) => {
                    l.scene = s;
                    l.sel = sel;
                    l.primary = primary;
                    rebuilt = true;
                    if std::mem::take(&mut self.refit_after_build) {
                        l.refit = true;
                    }
                }
                Err(e) => d.status = e,
            }
            l.stale_all = false;
            l.stale_sel = false;
        }
        if rebuilt && matches!(l.drag, Drag::None) {
            let id = pinned_selection(d);
            l.pivot = id.and_then(|id| d.ws.pivot_pin(id)).map(|p| p.0);
            l.pivot_options = id.map(|id| d.ws.pivot_options(id)).unwrap_or_default().into_iter().map(|o| o.0).collect();
        }
        if rebuilt {
            if let Some(p) = &self.project {
                let mut p = p.borrow_mut();
                p.revision += 1;
                p.text = Some(d.ws.ed.doc.to_text());
            }
        }
        // pictures of parts for the panel: drawn without the setting, which the sync below puts back
        let mut picturing = false;
        if ready && d.thumbs.wants() && d.stage.enabled {
            win.renderer.set_stage(None);
            d.stage.mark_changed();
        }
        if ready {
            picturing = d.thumbs.pump(&win.ui.ctx, &mut win.renderer, &win.device, &mut d.ws);
        }
        // The setting is built around the model: it follows the model's size when parts come and go.
        if rebuilt && d.stage.enabled {
            d.stage.mark_changed();
        }
        // No decor in the editor: a plain floor with the placement grid (see `ground`).
        if d.stage.enabled {
            d.stage.enabled = false;
            d.stage.mark_changed();
        }
        // The box of the content, and the plane of the grid for the way positions are counted (the world, the group being
        // edited, the reference part, the part itself). The box is measured again when the pictures are rebuilt.
        if rebuilt || l.content.is_none() {
            l.content = d.ws.content_box();
        }
        l.bounds = l.content.map(render_box);
        l.grid = l.content.map(|c| d.ws.grid_frame(d.base, f64::from(GRID_MARGIN), c));
        if d.stage.take_changed() {
            if d.stage.enabled {
                let (lo, hi) = bounds_of(&l.scene, &l.sel);
                // The editor's floor is LDraw's y = 0; a model that goes below it (a file not made for
                // this editor) gets the ground under its lowest part instead of being buried.
                let mut ctx = crate::stage_panel::stage_context(lo, hi);
                ctx.ground_y = ctx.ground_y.min(0.0);
                ctx.radius = ctx.radius.max(100.0);
                win.renderer.sync_stage_pictures(&d.stage.pictures);
                win.renderer.set_stage(Some((&d.stage.state, &ctx)));
            } else {
                win.renderer.set_stage(None);
            }
        }
        {
            let (lo, hi) = bounds_of(&l.scene, &l.sel);
            let mut ctx = crate::stage_panel::stage_context(lo, hi);
            ctx.ground_y = ctx.ground_y.min(0.0);
            ctx.radius = ctx.radius.max(100.0);
            let backdrop = Some(ground(&l.scene, &l.sel, &d.panels.placement, l.grid.as_ref()));
            let name = d.path.as_ref().and_then(|p| p.file_stem()).map_or("model".to_string(), |n| n.to_string_lossy().into_owned());
            // Everything the viewers share: floor, shooting cameras, animation, split screen, staging.
            let input = tessera_player::frame::FrameInput { ctx, scenes: &[&l.scene, &l.sel, &l.primary], backdrop, view_rect: l.view_rect, model: &name, background: BACKGROUND };
            d.timeline.s.montage = d.view.montage;
            let out = crate::live::frame(&mut d.stage, &mut d.shots, &mut d.timeline, &mut win.renderer, &mut l.camera, &input, None);
            if let Some(request) = out.capture {
                let result = crate::shots::capture(&d.shots, request, &mut win.renderer, &[&l.scene, &l.sel], backdrop, &ctx, &name, "tessera-shots", BACKGROUND, &d.stage.state.compositions, &l.camera);
                d.shots.status = crate::shots::describe(&result);
            }
            // No gizmos in the split screen or a composition (they would be drawn for the view camera).
            l.gizmo_view = if out.cells.is_empty() && out.picture.is_none() { Some(crate::light_gizmos::GizmoView { camera: l.camera, rect: l.view_rect, ctx }) } else { None };
            if let (Some(gv), Some(centre), Some(extent)) = (l.gizmo_view, d.ws.selected_centre(), d.ws.selected_extent()) {
                d.part_gizmo.size_for(&gv, centre, extent);
            }
            l.split_ctx = Some(ctx);
            crate::pick::set_context(&win.ui.ctx, ctx);
            l.picture = out.picture;
        }
        // The realistic look has no edge lines.
        for sc in [&mut l.scene, &mut l.sel] {
            sc.set_edges(!d.stage.enabled && !d.panels.hide_edges);
            win.renderer.set_look(tessera_render::Look::from_number(d.panels.look));
            win.renderer.set_clay_color(tessera_studio_ui::model_panels::clay_color(&win.ui.ctx));
            sc.set_conditional(!d.stage.enabled && !d.panels.hide_conditional);
        }
        if std::mem::take(&mut l.frame_selection) && l.view_rect[3] > 0.0 && !l.sel.fit_points().is_empty() {
            // The camera then turns around what was framed.
            l.camera.fit_to_points(l.sel.fit_points(), l.view_rect[2] / l.view_rect[3]);
            win.window.request_redraw();
        }
        if std::mem::take(&mut d.focus_scenes) {
            (l.focus_cur, l.focus_draft) = d.focus_outlines(&mut win.renderer);
        }
        if !d.comparing || d.focus.is_none() {
            (l.focus_cur, l.focus_draft) = (None, None);
        }
        l.halved = d.comparing && l.draft_scene.is_some();
        // a part of the list of differences was chosen: the camera turns about it
        if std::mem::take(&mut d.focus_camera) {
            if let Some(at) = d.focus.and_then(|i| d.changes.0.get(i)).and_then(|c| c.at).map(|at| d.ws.to_world(at)) {
                l.camera.target = glam::Vec3::new(at[0] as f32, -at[1] as f32, -at[2] as f32);
                // closer, from where the camera was the first time (choosing again does not zoom more and more)
                let home = *d.focus_distance.get_or_insert(l.camera.distance);
                l.camera.distance = (home * 0.4).max(120.0).min(home);
                win.window.request_redraw();
            }
        }
        // the draft shows the file the saved model shows: built again when it changes
        if d.comparing && l.draft_for != Some(d.ws.ed.doc.active()) {
            l.draft_scene = None;
        }
        // the draft, when it is being compared: built once, from its text
        match d.draft.as_ref().filter(|_| d.comparing).map(|x| x.text.clone()) {
            Some(text) if l.draft_scene.is_none() => match d.draft_scene(&mut win.renderer, &text) {
                Ok(s) => {
                    l.draft_scene = Some(s);
                    l.draft_for = Some(d.ws.ed.doc.active());
                    l.refit = true;
                    win.window.request_redraw();
                }
                Err(e) => {
                    d.status = e;
                    d.comparing = false;
                }
            },
            Some(_) => {}
            None => l.draft_scene = None,
        }
        if std::mem::take(&mut l.refit) && l.view_rect[3] > 0.0 {
            // two views side by side while comparing: each is half as wide
            let halves = if d.comparing { 0.5 } else { 1.0 };
            l.camera = fit_camera(&l.scene, &l.sel, halves * l.view_rect[2] / l.view_rect[3]);
            // The frame was drawn with the old camera: draw again (a browser only redraws on events).
            win.window.request_redraw();
        }

        if let Some(tex) = win.acquire() {
            let view = tex.texture.create_view(&Default::default());
            let size = win.size();
            let rect = Some(l.view_rect);
            let back = Some(ground(&l.scene, &l.sel, &d.panels.placement, l.grid.as_ref()));
            let cells = d.shots.split_cells(l.view_rect);
            if let Some(p) = &l.picture {
                tessera_player::compose::draw_plan(&mut win.renderer, &[&l.scene, &l.sel], back, &p.plan, &p.poses, BACKGROUND, &view, p.frame, Some([0.006, 0.006, 0.007]));
            } else if let (true, Some(draft)) = (d.comparing, l.draft_scene.as_ref()) {
                // the model on the left, the draft on the right, one camera
                let [x, y, w, h] = l.view_rect;
                let (left, right) = (Some([x, y, w / 2.0, h]), Some([x + w / 2.0, y, w / 2.0, h]));
                let views = [View { scene: &l.scene, camera: &l.camera, rect: left, backdrop: back }, View { scene: draft, camera: &l.camera, rect: right, backdrop: back }];
                d.view.render(&win.ui.ctx, &mut win.renderer, &view, size, BACKGROUND, &views, Some(&d.shots));
                // the chosen part is outlined in each view that has it
                let scale = win.window.scale_factor() as f32;
                for (scene, mark, rect) in [(&l.scene, l.focus_cur.as_ref(), left), (draft, l.focus_draft.as_ref(), right)] {
                    if let Some(mark) = mark {
                        win.renderer.outline(&view, size, &Outline { occluders: &[scene], selected: mark, primary: mark, camera: &l.camera, rect, scale });
                    }
                }
            } else if cells.is_empty() {
                let views = [View { scene: &l.scene, camera: &l.camera, rect, backdrop: back }, View { scene: &l.sel, camera: &l.camera, rect, backdrop: None }];
                d.view.render(&win.ui.ctx, &mut win.renderer, &view, size, BACKGROUND, &views, Some(&d.shots));
                if d.view.stereo.mode == tessera_render::StereoMode::Off {
                    let scale = win.window.scale_factor() as f32;
                    win.renderer.outline(&view, size, &Outline { occluders: &[&l.scene, &l.sel], selected: &l.sel, primary: &l.primary, camera: &l.camera, rect, scale });
                    // the reference part keeps its outline while positions are counted from it
                    if let (Some(r), true) = (d.reference_scene.as_ref(), d.ws.reference_line().is_some()) {
                        win.renderer.outline(&view, size, &Outline { occluders: &[&l.scene, &l.sel], selected: r, primary: r, camera: &l.camera, rect, scale });
                    }
                }
            } else {
                let ctx = l.split_ctx.unwrap_or_default();
                let cams: Vec<Camera> = cells.iter().map(|(i, _)| d.shots.camera_of(*i, &ctx)).collect();
                let mut views: Vec<View> = Vec::new();
                // each cell is blurred by its own camera's depth of field (two views per cell: model, selection)
                let mut dofs = Vec::new();
                for ((i, r), c) in cells.iter().zip(&cams) {
                    views.push(View { scene: &l.scene, camera: c, rect: Some(*r), backdrop: back });
                    views.push(View { scene: &l.sel, camera: c, rect: Some(*r), backdrop: None });
                    dofs.extend([d.shots.dof_of(*i), d.shots.dof_of(*i)]);
                }
                win.renderer.set_view_dofs(dofs);
                crate::performance::draw(&win.ui.ctx, &mut win.renderer, &view, size, BACKGROUND, &views, &Default::default());
                let scale = win.window.scale_factor() as f32;
                for ((_, r), c) in cells.iter().zip(&cams) {
                    win.renderer.outline(&view, size, &Outline { occluders: &[&l.scene, &l.sel], selected: &l.sel, primary: &l.primary, camera: c, rect: Some(*r), scale });
                }
            }
            win.ui.paint(&win.device, win.renderer.queue(), &view, [size.0, size.1], out);
            win.present(tex);
        } else {
            win.ui.discard(&win.device, win.renderer.queue(), out);
        }
        if repaint_now || d.timeline.playing || d.timeline.job.is_some() || d.timeline.finished.is_some() || d.palette_job.is_some() || picturing  {
            return Flow::Redraw;
        }
        Flow::Idle
    }

    /// A turn of the selection asked from the keyboard.
    fn turn_key(&mut self, win: &mut Win, axis: usize) -> Flow {
        let (d, l) = (&mut self.data, &mut self.live);
        if d.apply(vec![Action::Tool(Tool::Rotate), Action::Turn { axis, degrees: d.angle }]) {
            l.stale_all = true;
        }
        rebase_drag(d, l);
        win.window.request_redraw();
        Flow::Redraw
    }

    fn key(&mut self, win: &mut Win, key: Key) -> Flow {
        let (d, l) = (&mut self.data, &mut self.live);
        let cmd = l.mods.control_key() || l.mods.super_key();
        let mut actions = Vec::new();
        match key {
            Key::Named(NamedKey::Escape) if d.comparing => actions.push(Action::CompareDraft(false)),
            Key::Named(NamedKey::Escape) if d.hold.is_some() => {
                carry_cancel(d, l);
                win.window.request_redraw();
            }
            // Escape during a drag puts the parts back.
            Key::Named(NamedKey::Escape) if matches!(l.drag, Drag::Move { .. } | Drag::PartGizmo { .. } | Drag::Swing { .. }) => {
                if let Drag::Move { moved, .. } | Drag::PartGizmo { moved, .. } | Drag::Swing { moved, .. } = l.drag {
                    if moved {
                        d.ws.undo();
                    } else {
                        d.ws.ed.cancel_checkpoint();
                    }
                }
                d.part_gizmo.release();
                end_catching(d, l);
                (l.drag, l.press, l.readout, l.copying) = (Drag::None, None, None, Copying::No);
                l.stale_all = true;
            }
            // Over a filled hole: Enter takes what is in it out and puts the dragged part there.
            Key::Named(NamedKey::Enter) if matches!(l.drag, Drag::Move { .. }) && !filled_under(l).is_empty() && !filled_under(l).iter().any(|&id| d.ws.is_group(id)) => {
                let filled = filled_under(l);
                match &l.drag {
                    // one part takes the step of what it replaces
                    Drag::Move { starts, .. } if starts.len() == 1 => d.ws.replace_occupants(starts[0].0, &filled),
                    _ => d.ws.remove_lines(&filled),
                }
                d.ws.ghost_preview.clear();
                (l.drag, l.press, l.readout, l.copying, l.catching) = (Drag::None, None, None, Copying::No, None);
                d.status = t("me.replaced");
                l.stale_all = true;
            }
            // Dragging a pin or an axle: the mark of a hole (a digit, a letter) threads it there.
            Key::Character(ref c) if !cmd && matches!(l.drag, Drag::Move { .. }) && l.catching.is_some() && holes::mark_of_key(c).is_some() => {
                if let Some(mark) = holes::mark_of_key(c) {
                    thread_by_mark(d, l, &mark, win.ui.ctx.pixels_per_point());
                }
            }
            // Alt in the same drag: the other face of the hole that holds the part.
            Key::Named(NamedKey::Alt) if matches!(l.drag, Drag::Move { .. }) && l.catching.as_ref().is_some_and(|c| c.caught.is_some()) => flip_face(d, l),
            // While a hole holds the part: T puts the other end first, R turns it about the axis.
            Key::Character(ref c) if matches!(l.drag, Drag::Move { .. }) && l.catching.as_ref().is_some_and(|c| c.caught.is_some()) && matches!(c.to_lowercase().as_str(), "t" | "r") => {
                let back = l.mods.shift_key();
                if let Some(catching) = &mut l.catching {
                    if c.eq_ignore_ascii_case("t") {
                        catching.choice += 1;
                    } else {
                        catching.turn += if back { -1 } else { 1 };
                    }
                }
                pose_caught(d, l);
            }
            // While a hole holds a pin or an axle: the arrows push it further in or draw it out (Shift: five steps).
            Key::Named(arrow @ (NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::ArrowUp | NamedKey::ArrowDown))
                if !cmd && matches!(l.drag, Drag::Move { .. }) && l.catching.as_ref().and_then(|c| c.caught.and_then(|i| c.mouths.get(i))).is_some_and(|m| !onto(m) && !super::ball(m)) =>
            {
                let step = 10.0 * if l.mods.shift_key() { 5.0 } else { 1.0 };
                let sign = if matches!(arrow, NamedKey::ArrowRight | NamedKey::ArrowUp) { 1.0 } else { -1.0 };
                if let Some(catching) = &mut l.catching {
                    catching.deeper += sign * step;
                }
                pose_caught(d, l);
            }
            // A part on a pin or an axle by its holes: R (or Cmd+R) turns it about that pin, with what is attached to it
            // (Shift: the other way).
            Key::Character(ref c) if c.eq_ignore_ascii_case("r") && matches!(l.drag, Drag::None) && pinned_selection(d).is_some() => {
                if let Some(id) = pinned_selection(d) {
                    let turns = if l.mods.shift_key() { -1 } else { 1 };
                    l.stale_all |= d.ws.roll_on_pin(id, turns, d.angle);
                }
            }
            // B: the next place the part turns about; with a chain, which side of it turns.
            Key::Character(ref c) if !cmd && c.eq_ignore_ascii_case("b") && matches!(l.drag, Drag::None) && pinned_selection(d).is_some() => {
                if let Some(id) = pinned_selection(d) {
                    if let Some(n) = d.ws.next_pivot(id) {
                        d.status = ta("me.pivot_next", &[&n.to_string()]);
                        l.stale_all = true;
                    }
                }
            }
            // The same on a part already threaded.
            Key::Character(ref c) if !cmd && matches!(c.to_lowercase().as_str(), "t" | "r") && threaded_selection(d).is_some() => {
                if let Some(id) = threaded_selection(d) {
                    let turns = if l.mods.shift_key() { -1 } else { 1 };
                    let done = if c.eq_ignore_ascii_case("t") { d.ws.flip_threaded(id) } else { d.ws.roll_threaded(id, turns, d.angle) };
                    l.stale_all |= done;
                }
            }
            // Left / right on a threaded part: along its axis, as seen on screen (Shift: five steps).
            Key::Named(arrow @ (NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::ArrowUp | NamedKey::ArrowDown)) if !cmd && !l.mods.alt_key() && slide_way(d, l.camera.yaw, arrow).is_some() => {
                if let Some((id, way)) = slide_way(d, l.camera.yaw, arrow) {
                    let step = if d.ws.grid > 1.0 { 10.0 } else { 1.0 } * if l.mods.shift_key() { 5.0 } else { 1.0 };
                    if d.ws.slide_threaded(id, step * way) {
                        d.status.clear();
                        l.stale_all = true;
                    }
                }
            }
            // Alt + up / down: the selection by a plate in height (Shift: five).
            Key::Named(arrow @ (NamedKey::ArrowUp | NamedKey::ArrowDown)) if !cmd && l.mods.alt_key() => {
                let step = if d.ws.grid > 1.0 { PLATE_HEIGHT } else { 1.0 } * if l.mods.shift_key() { 5.0 } else { 1.0 };
                // LDraw's Y is down
                let dy = if arrow == NamedKey::ArrowUp { -step } else { step };
                if d.ws.nudge_selected(dy) {
                    d.status.clear();
                    l.stale_all = true;
                } else if !d.ws.selection().is_empty() {
                    d.status = t("me.cannot_move_vertically");
                }
            }
            // Arrows: the selection by a step of the grid, as seen on screen (Shift: five); with
            // nothing selected they slide the view.
            Key::Named(arrow @ (NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::ArrowUp | NamedKey::ArrowDown)) if !cmd && !l.mods.alt_key() => {
                let (sin, cos) = l.camera.yaw.sin_cos();
                let (right, ahead) = ([cos, -sin], [-sin, -cos]);
                let (dir, slide) = match arrow {
                    NamedKey::ArrowLeft => ([-right[0], -right[1]], (24.0, 0.0)),
                    NamedKey::ArrowRight => (right, (-24.0, 0.0)),
                    NamedKey::ArrowUp => (ahead, (0.0, 24.0)),
                    _ => ([-ahead[0], -ahead[1]], (0.0, -24.0)),
                };
                if d.ws.selection().is_empty() {
                    d.view.pan(&mut l.camera, slide.0, slide.1, l.view_rect[3].max(1.0));
                } else if d.ws.step_selected(dir, if l.mods.shift_key() { 5.0 } else { 1.0 }) {
                    d.status.clear();
                    l.stale_all = true;
                } else {
                    d.status = t("me.cannot_slide");
                }
            }
            Key::Named(NamedKey::Escape) => {
                // The start of an alignment, a part in hand, replacing, selection, the group entered, then full screen.
                if d.align.from.take().is_some() {
                    d.status.clear();
                } else if d.parts_panel.linking.take().is_some() {
                    d.parts_panel.tab = parts::Tab::Stock;
                } else if d.panels.replacing {
                    d.panels.replacing = false;
                } else if d.parts_panel.taken.take().is_some() {
                    d.tool = Tool::Move;
                    d.part_gizmo.mode = crate::gizmo::Mode::Move;
                    d.status.clear();
                } else if !d.ws.selection().is_empty() {
                    d.ws.select_only(None);
                    l.stale_all = true;
                } else if !d.ws.entered().is_empty() {
                    d.ws.leave_to(d.ws.entered().len() - 1);
                    l.stale_all = true;
                } else {
                    return crate::host::escape(&win.window);
                }
            }
            Key::Named(NamedKey::Delete | NamedKey::Backspace) => actions.push(Action::Delete),
            Key::Named(key @ (NamedKey::PageUp | NamedKey::PageDown)) => {
                let dy = if key == NamedKey::PageUp { -PLATE_HEIGHT } else { PLATE_HEIGHT };
                if d.ws.nudge_selected(dy) {
                    d.status.clear();
                    l.stale_all = true;
                } else if !d.ws.selection().is_empty() {
                    d.status = t("me.cannot_move_vertically");
                }
            }
            Key::Character(c) => match c.to_lowercase().as_str() {
                // R: the rotate tool; again, a turn about the vertical. Shift + R: about X.
                "r" if !cmd && l.mods.shift_key() && !d.ws.selection().is_empty() => actions.extend([Action::Tool(Tool::Rotate), Action::Turn { axis: 0, degrees: d.angle }]),
                "r" if !cmd && d.tool == Tool::Rotate => actions.push(Action::Turn { axis: 1, degrees: d.angle }),
                "r" if !cmd => actions.push(Action::Tool(Tool::Rotate)),
                "v" if !cmd => actions.push(Action::Tool(Tool::Select)),
                "a" if !cmd => actions.push(Action::Tool(Tool::Add)),
                "p" if !cmd => actions.push(Action::Tool(Tool::Paint)),
                "e" if !cmd => actions.push(Action::Tool(Tool::Eyedropper)),
                "m" if !cmd => actions.push(Action::Tool(Tool::Align)),
                "k" if !cmd => actions.push(Action::TakeReference),
                "x" if !cmd && d.tool == Tool::Align => super::align::lock(d, 0),
                "y" if !cmd && d.tool == Tool::Align => super::align::lock(d, 1),
                "z" if !cmd && d.tool == Tool::Align => super::align::lock(d, 2),
                "h" if !cmd && !l.mods.alt_key() => {
                    let changed = if l.mods.shift_key() { d.ws.hide_others() } else { d.ws.hide_selected() };
                    l.stale_all |= changed;
                }
                "g" if !cmd => actions.push(Action::Tool(Tool::Move)),
                // F: the selection if there is one; Shift + F (or nothing selected): the model.
                "f" if !cmd && !l.mods.shift_key() && !d.ws.selection().is_empty() => l.frame_selection = true,
                "f" if !cmd => l.refit = true,
                "c" if cmd => actions.push(Action::Copy),
                "x" if cmd => actions.push(Action::Cut),
                "v" if cmd => {
                    d.paste_point = if inside(l.view_rect, l.cursor) { point_under(d, l).map(|p| [p.x as f64, -p.y as f64, -p.z as f64]) } else { None };
                    actions.push(Action::Paste);
                }
                "d" if cmd => actions.push(Action::Duplicate),
                "g" if cmd => actions.push(Action::Group),
                "s" if cmd && l.mods.shift_key() => actions.push(Action::SaveAs),
                "s" if cmd => actions.push(Action::Save),
                "z" if cmd && l.mods.shift_key() => actions.push(Action::Redo),
                "z" if cmd => actions.push(Action::Undo),
                "y" if cmd => actions.push(Action::Redo),
                _ => return Flow::Idle,
            },
            _ => return Flow::Idle,
        }
        if d.apply(actions) {
            l.stale_all = true;
        }
        rebase_drag(d, l);
        Flow::Redraw
    }
}

impl Mode for EditMode {
    fn file_on_disk(&self) -> Option<std::path::PathBuf> {
        self.data.path.clone().filter(|p| p.is_file())
    }

    fn part_sources(&self) -> Option<(Option<std::path::PathBuf>, Vec<(String, usize)>)> {
        let doc = &self.data.ws.ed.doc;
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for file in 0..doc.file_names().len() {
            for placed in doc.parts_of(file) {
                // a sub-model of the model is not a part to edit here
                if self.data.ws.group_named(&placed.part).is_none() {
                    *counts.entry(placed.part.clone()).or_default() += 1;
                }
            }
        }
        let mut parts: Vec<(String, usize)> = counts.into_iter().collect();
        parts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Some((self.data.path.clone(), parts))
    }

    fn title(&self) -> String {
        self.data.title()
    }

    fn redraw(&mut self, win: &mut Win) -> Flow {
        self.draw(win)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn autosave(&mut self) {
        self.data.autosave();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn recover(&mut self) {
        self.data.recover();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn drop_autosave(&mut self) {
        self.data.kept.drop_copy();
    }

    fn unsaved(&self) -> Option<String> {
        self.data.dirty().then(|| self.data.title().trim_end_matches(" *").to_string())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save_panel(&self) -> Option<crate::host::SavePanel> {
        self.data.closing_panel()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save_unsaved(&mut self, place: Option<std::path::PathBuf>) -> bool {
        self.data.save_before_closing(place)
    }

    fn activate(&mut self, win: &mut Win, _as_id: ModeId) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let state = &win.ui.state;
            let parts = tessera_player::archive::Include { model: false, notice: false, ..tessera_player::archive::Include::ALL };
            self.data.live_composition = state.composed.then(|| tessera_player::archive::Archive::capture("", None, None, None, &state.stage, &state.shots, &state.timeline.s, parts));
        }
        // No decor in the editor: the setting the Viewer left in the renderer goes away (it is put back on the way back).
        win.renderer.set_stage(None);
        self.live.refit = true;
        self.live.stale_all = true;
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn mcp(&mut self, win: &mut Win, tool: &str, args: &serde_json::Value) -> Result<crate::mcp::McpReply, String> {
        self.mcp_exec(win, tool, args)
    }

    fn user_event(&mut self, win: &mut Win, event: &AppEvent) -> Flow {
        match event {
            AppEvent::LibraryReady => {
                self.fetching = false;
                let (d, l) = (&mut self.data, &mut self.live);
                d.ws.forget_misses();
                d.check_missing = true;
                // An action that was waiting for these files goes through now (or asks for more).
                if let Some(action) = d.pending.take() {
                    d.apply(vec![action]);
                }
                l.stale_all = true;
            }
            AppEvent::Opened { name, text } => {
                self.data.load_text(name, text);
                self.live.stale_all = true;
                self.refit_after_build = true;
            }
            #[cfg(not(target_arch = "wasm32"))]
            AppEvent::Mcp(_) => return Flow::Idle,
            AppEvent::Gpu(_) => return Flow::Idle,
        }
        let _ = win;
        Flow::Redraw
    }

    fn window_event(&mut self, win: &mut Win, event: &WindowEvent, consumed: bool) -> Flow {
        let (d, l) = (&mut self.data, &mut self.live);
        let event = event.clone();
        match event {
            WindowEvent::ModifiersChanged(m) => l.mods = m.state(),
            WindowEvent::KeyboardInput { ref event, .. } if event.physical_key == PhysicalKey::Code(KeyCode::Space) => {
                l.space = event.state == ElementState::Pressed && !consumed;
                return Flow::Redraw;
            }
            WindowEvent::Focused(false) => l.space = false,
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } if !consumed && inside(l.view_rect, l.cursor) && d.hold.is_some() && matches!(button, MouseButton::Left | MouseButton::Right) => {
                if button == MouseButton::Left && l.carry_id.is_some() {
                    carry_drop(d, l, win.ui.ctx.pixels_per_point());
                } else if button == MouseButton::Right {
                    carry_cancel(d, l);
                }
                win.window.request_redraw();
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } if !consumed && inside(l.view_rect, l.cursor) => match button {
                // looking at a draft: nothing is picked nor moved; the camera still turns
                MouseButton::Left if d.comparing => {
                    l.press = None;
                    l.to_select = None;
                    l.drag = Drag::Orbit { pivot: pivot(d, l) };
                }
                // Space held: the view slides, whatever is under the cursor.
                MouseButton::Left if l.space => {
                    l.press = None;
                    l.pan_depth = pan_depth_at(d, l);
                    l.drag = Drag::Pan;
                }
                // Align: a click on a place; Alt turns as well. Anywhere else turns the view.
                MouseButton::Left if d.tool == Tool::Align && !l.mods.super_key() && !l.mods.control_key() && !l.mods.shift_key() => {
                    super::align::hover(d, l, win.ui.ctx.pixels_per_point());
                    if d.align.hover.is_some() {
                        l.press = None;
                        super::align::click(d, l, l.mods.alt_key());
                    } else {
                        l.press = Some((l.cursor, true));
                        l.drag = Drag::Orbit { pivot: pivot(d, l) };
                    }
                }
                // Alt + drag takes a copy of the part away; anywhere else it turns the view.
                MouseButton::Left if l.mods.alt_key() => {
                    let (o, dir) = cursor_ray(l);
                    l.press = Some((l.cursor, false));
                    match d.ws.pick(o, dir).filter(|_| d.tool == Tool::Move) {
                        Some((id, t)) => {
                            if d.ws.is_selected(id) {
                                d.ws.make_primary(id);
                            } else {
                                d.ws.select_only(Some(id));
                            }
                            let p0 = [o[0] + dir[0] * t, o[1] + dir[1] * t, o[2] + dir[2] * t];
                            d.ws.ed.checkpoint(); // copy and drag are one undo step
                            (l.catching, l.copying) = (None, Copying::Wanted);
                            l.drag = Drag::Move { starts: d.ws.selection_starts(), clicked: id, plane_y: p0[1], p0, moved: false };
                            l.stale_all = true;
                        }
                        None => l.drag = Drag::Orbit { pivot: pivot(d, l) },
                    }
                }
                // Cmd / Ctrl + click: adds to the selection or takes out of it.
                MouseButton::Left if l.mods.super_key() || l.mods.control_key() => {
                    let (o, dir) = cursor_ray(l);
                    if let Some((id, _)) = d.ws.pick(o, dir) {
                        d.ws.toggle_selected(id);
                        l.stale_all = true;
                    }
                }
                // A dot of another place to turn about: it becomes the pivot.
                MouseButton::Left if matches!(d.tool, Tool::Move | Tool::Rotate) && l.pivot.is_some() && l.gizmo_view.is_some() && {
                    let (gv, ppp) = (l.gizmo_view.unwrap(), win.ui.ctx.pixels_per_point());
                    let here = l.pivot.unwrap();
                    let cursor = [l.cursor.x as f32, l.cursor.y as f32];
                    let near = l.pivot_options.iter().copied().filter(|o| norm3(sub3(*o, here)) >= 1.0).filter_map(|o| {
                        let p = crate::light_gizmos::project(&gv.camera, gv.rect, d.ws.drawn(o).to_array().map(f64::from))?;
                        let away = (p[0] - cursor[0]).hypot(p[1] - cursor[1]);
                        (away <= 10.0 * ppp).then_some((o, away))
                    }).min_by(|a, b| a.1.total_cmp(&b.1));
                    match (near, pinned_selection(d)) {
                        (Some((o, _)), Some(id)) => {
                            d.ws.choose_pivot(id, o);
                            true
                        }
                        _ => false,
                    }
                } => {
                    l.stale_all = true;
                    d.status = t("me.pivot_chosen");
                }
                // An arrow or a ring of the selected part: not the part behind it.
                MouseButton::Left if matches!(d.tool, Tool::Move | Tool::Rotate) && !d.ws.selection().is_empty() && l.gizmo_view.is_some() && {
                    d.part_gizmo.over_body = over_selected_part(d, l);
                    let centre = gizmo_centre(d, l);
                    let gv = l.gizmo_view;
                    matches!((centre, gv), (Some(c), Some(gv)) if d.part_gizmo.press(&gv, c, [l.cursor.x as f32, l.cursor.y as f32]))
                } => {
                    let starts = d.ws.selection_starts();
                    d.ws.ed.checkpoint(); // the whole drag is one undo step
                    l.drag = Drag::PartGizmo { starts, moved: false };
                }
                // Add: the part last taken from the palette goes where the click is.
                MouseButton::Left if d.tool == Tool::Add => {
                    let (o, dir) = cursor_ray(l);
                    let at = match d.ws.pick(o, dir) {
                        Some((_, t)) => Some([o[0] + dir[0] * t, o[1] + dir[1] * t, o[2] + dir[2] * t]),
                        None => tessera_core::edit::ray_plane_y(o, dir, 0.0),
                    };
                    match (d.last_part.clone(), at) {
                        (Some(part), Some(p)) => {
                            // seen from below, on a part: the new one clips under it
                            let under = if dir[1] < 0.0 { d.ws.add_under(&part, d.color, p) } else { None };
                            if under.or_else(|| d.ws.add(&part, d.color, p[0], p[2])).is_none() {
                                d.status = ta("me.part_failed", &[&part]);
                            } else {
                                d.placed_from_stock();
                            }
                            l.stale_all = true;
                        }
                        (None, _) => d.status = t("me.add_nothing"),
                        _ => {}
                    }
                }
                MouseButton::Left => {
                    let (o, dir) = cursor_ray(l);
                    let previous = d.ws.selection().to_vec();
                    l.press = Some((l.cursor, false));
                    l.to_select = None;
                    match d.ws.pick(o, dir) {
                        // Not selected yet: a drag turns the view, a click (seen on release) selects.
                        // Paint and Eyedropper act on the part clicked, but a drag still turns the view
                        Some((id, _)) if matches!(d.tool, Tool::Paint | Tool::Eyedropper) => {
                            l.to_select = Some(id);
                            l.drag = Drag::Orbit { pivot: pivot(d, l) };
                        }
                        Some((id, _)) if !d.ws.is_selected(id) => {
                            l.to_select = Some(id);
                            l.drag = Drag::Orbit { pivot: pivot(d, l) };
                        }
                        Some((id, t)) => {
                            // A part already selected keeps the others, to drag them together.
                            d.ws.make_primary(id);
                            // only the Move tool drags parts: with the others a drag turns the view
                            if d.tool != Tool::Move {
                                l.drag = Drag::Orbit { pivot: pivot(d, l) };
                            } else {
                                let p0 = [o[0] + dir[0] * t, o[1] + dir[1] * t, o[2] + dir[2] * t];
                                let starts = d.ws.selection_starts();
                                // a part that sits on a pin, an axle or a ball only swings about it
                                let swing = (pinned_selection(d) == Some(id)).then(|| d.ws.swing_start(id, p0)).flatten();
                                d.ws.ed.checkpoint(); // the whole drag is one undo step
                                match swing {
                                    Some(swing) => (l.catching, l.copying, l.drag) = (None, Copying::No, Drag::Swing { swing, moved: false }),
                                    None => {
                                        (l.catching, l.copying) = (catching_for(d, &starts, p0), Copying::No);
                                        l.drag = Drag::Move { starts, clicked: id, plane_y: p0[1], p0, moved: false };
                                    }
                                }
                            }
                        }
                        // Nothing there: a drag turns the view, a click (seen on release) deselects.
                        None => {
                            l.press = Some((l.cursor, true));
                            l.drag = Drag::Orbit { pivot: pivot(d, l) };
                        }
                    }
                    if d.ws.selection() != previous {
                        l.stale_all = true;
                    }
                }
                // Right and middle drags slide the view; a left drag on nothing turns it.
                MouseButton::Right | MouseButton::Middle => {
                    l.pan_depth = pan_depth_at(d, l);
                    l.drag = Drag::Pan;
                }
                _ => {}
            },
            WindowEvent::MouseInput { state: ElementState::Released, button, .. } => {
                // A press and release almost in the same place is a click, not a drag.
                if button == MouseButton::Left {
                    let click = l.press.take().filter(|(p, _)| (p.x - l.cursor.x).hypot(p.y - l.cursor.y) < 4.0);
                    if let Some(id) = l.to_select.take().filter(|_| click.is_some()) {
                        d.ws.select_only(Some(id));
                        match d.tool {
                            Tool::Paint => {
                                d.ws.set_color_selected(d.color);
                            }
                            Tool::Eyedropper => {
                                if let Some(color) = d.ws.ed.doc.get(id).map(|p| p.color) {
                                    d.color = color;
                                    let name = d.colors.iter().find(|c| c.0 == color).map_or_else(|| color.to_string(), |c| format!("{} ({})", c.1, c.0));
                                    d.status = format!("{}: {name}", t("me.tool_eyedropper"));
                                }
                            }
                            _ => {}
                        }
                        l.stale_all = true;
                    }
                    if let Some((_, on_nothing)) = click {
                        let now = win.ui.ctx.input(|i| i.time);
                        let double = l.last_click.is_some_and(|(at, p)| now - at < 0.4 && (p.x - l.cursor.x).hypot(p.y - l.cursor.y) < 6.0);
                        l.last_click = if double { None } else { Some((now, l.cursor)) };
                        let hit = if double {
                            let (o, dir) = cursor_ray(l);
                            d.ws.pick(o, dir).map(|hit| hit.0)
                        } else {
                            None
                        };
                        // a sub-model is entered, a part opens in the part editor, anything else is aimed at
                        if let Some(id) = hit.filter(|&id| d.ws.is_group(id)) {
                            l.stale_all |= d.ws.enter(id);
                        } else if let Some(id) = hit.filter(|_| cfg!(not(target_arch = "wasm32"))) {
                            d.asked_part = Some(id);
                            win.window.request_redraw();
                        } else if double {
                            // the camera aims at what is there: it is what it turns about from now on
                            if let Some(point) = point_under(d, l) {
                                d.view.aim_at(&mut l.camera, point);
                            }
                        } else if on_nothing && !d.ws.selection().is_empty() {
                            d.ws.select_only(None);
                            l.stale_all = true;
                        }
                    }
                }
                l.readout = None;
                d.ws.guide_lines.clear();
                // let go over a filled hole without Enter: back to where it was
                if !filled_under(l).is_empty() {
                    let copied = l.copying == Copying::Made;
                    if let Drag::Move { starts, moved, .. } = &mut l.drag {
                        for (id, start) in starts.iter() {
                            d.ws.ed.doc.set_matrix(*id, *start);
                        }
                        // nothing happened: no undo step (a copy is dropped below)
                        *moved = copied;
                    }
                }
                // let go: a part shown in a hole stays there
                end_catching(d, l);
                // a copy let go exactly on its original is not wanted
                if let Drag::Move { starts, .. } = &l.drag {
                    if l.copying == Copying::Made && starts.iter().all(|(id, m)| d.ws.ed.doc.get(*id).is_some_and(|p| p.matrix == *m)) {
                        d.ws.undo();
                    }
                }
                l.copying = Copying::No;
                if let Drag::Move { moved: false, clicked, .. } = l.drag {
                    d.ws.select_only(Some(clicked));
                }
                if let Drag::Move { moved, .. } | Drag::PartGizmo { moved, .. } | Drag::Swing { moved, .. } = l.drag {
                    if !moved {
                        d.ws.ed.cancel_checkpoint();
                    }
                    l.stale_all = true;
                }
                d.part_gizmo.release();
                l.drag = Drag::None;
                win.window.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (dx, dy) = (position.x - l.cursor.x, position.y - l.cursor.y);
                l.cursor = position;
                if d.tool == Tool::Align && matches!(l.drag, Drag::None) && super::align::hover(d, l, win.ui.ctx.pixels_per_point()) {
                    win.window.request_redraw();
                }
                let h = l.view_rect[3].max(1.0);
                // an Alt + drag: the copy appears when the pointer really leaves the press
                if l.copying == Copying::Wanted && l.press.is_none_or(|(p, _)| (p.x - position.x).hypot(p.y - position.y) > 6.0) {
                    if let Drag::Move { starts, clicked, moved, p0, .. } = &mut l.drag {
                        let copies = d.ws.copy_for_drag();
                        if let Some(first) = copies.first() {
                            *clicked = d.ws.selection().last().copied().unwrap_or(first.0);
                            *starts = copies;
                            *moved = true;
                            l.catching = catching_for(d, starts, *p0);
                            l.copying = Copying::Made;
                            l.stale_all = true;
                        }
                    }
                }
                if d.hold.is_some() {
                    carry_step(d, l, win.ui.ctx.pixels_per_point());
                    win.window.request_redraw();
                } else if matches!(l.drag, Drag::Move { .. }) {
                    move_drag(d, l, win.ui.ctx.pixels_per_point());
                }
                match &mut l.drag {
                    Drag::Orbit { pivot } => d.view.orbit_about(&mut l.camera, *pivot, dx, dy),
                    Drag::Pan => d.view.pan_at(&mut l.camera, dx, dy, h, l.pan_depth),
                    // done above
                    Drag::Move { .. } => {}
                    Drag::Swing { .. } => {
                        // Cmd (or Ctrl) held: the part is let go of its pivot and moves freely instead
                        if l.mods.super_key() || l.mods.control_key() {
                            if let Drag::Swing { swing, .. } = std::mem::replace(&mut l.drag, Drag::None) {
                                d.ws.swing_undo(&swing);
                                let starts = d.ws.selection_starts();
                                let clicked = d.ws.selection().last().copied().unwrap_or(0);
                                l.catching = catching_for(d, &starts, swing.grab);
                                l.drag = Drag::Move { starts, clicked, plane_y: swing.grab[1], p0: swing.grab, moved: false };
                            }
                        } else if let Drag::Swing { swing, moved } = &l.drag {
                            let (o, dir) = cursor_ray(l);
                            let swing = swing.clone();
                            if let Some(degrees) = d.ws.swing_to(&swing, o, dir, l.mods.shift_key()) {
                                l.readout = Some(format!("{degrees:+.0}°"));
                                let _ = moved;
                                if let Drag::Swing { moved, .. } = &mut l.drag {
                                    *moved = true;
                                }
                                l.stale_all = true;
                                d.status = t(if swing.ball { "me.swing_ball" } else { "me.swing_pin" });
                            }
                        }
                    }
                    Drag::PartGizmo { .. } => {
                        if let (Some(gv), Drag::PartGizmo { starts, moved }) = (l.gizmo_view, &mut l.drag) {
                            if let Some(mv) = d.part_gizmo.drag_to(&gv, [position.x as f32, position.y as f32]) {
                                let applied = match mv {
                                    crate::part_gizmo::PartMove::Slide { axis, delta } => d.ws.slide_group(starts, axis, delta),
                                    crate::part_gizmo::PartMove::Turn { axis, degrees } => d.ws.turn_group_degrees(starts, axis, degrees),
                                };
                                if applied {
                                    l.readout = match mv {
                                        crate::part_gizmo::PartMove::Slide { .. } => travel(d, starts),
                                        crate::part_gizmo::PartMove::Turn { axis, degrees } => Some(format!("{} {degrees:+}°", ["X", "Y", "Z"][axis])),
                                    };
                                    *moved = true;
                                    l.stale_sel = true;
                                    d.status.clear();
                                } else {
                                    // say why the arrow or ring does nothing
                                    d.status = t(match mv {
                                        crate::part_gizmo::PartMove::Turn { .. } => "me.cannot_rotate",
                                        crate::part_gizmo::PartMove::Slide { .. } => "me.cannot_slide",
                                    });
                                }
                            }
                        }
                    }
                    Drag::None => {
                        // light up the arrow or ring that a press would grab
                        let centre = gizmo_centre(d, l).filter(|_| matches!(d.tool, Tool::Move | Tool::Rotate));
                        d.part_gizmo.over_body = centre.is_some() && over_selected_part(d, l);
                        if l.gizmo_view.is_some_and(|gv| d.part_gizmo.hover(&gv, centre, [position.x as f32, position.y as f32])) {
                            win.window.request_redraw();
                        }
                    }
                }
                if !matches!(l.drag, Drag::None) {
                    win.window.request_redraw();
                }
            }
            WindowEvent::PinchGesture { delta, .. } if !consumed && inside(l.view_rect, l.cursor) => {
                let point = point_under(d, l).unwrap_or(l.camera.target);
                d.view.zoom_toward(&mut l.camera, point, (1.0 - delta as f32).clamp(0.5, 2.0));
                win.window.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } if !consumed && inside(l.view_rect, l.cursor) => {
                let lines = crate::gpu::wheel_lines(&delta);
                {
                    {
                        let command = l.mods.super_key() || l.mods.control_key();
                        // On the desktop only a trackpad scrolls by pixels (a browser does for a mouse
                        // wheel too, which keeps zooming there).
                        let fingers = match delta {
                            winit::event::MouseScrollDelta::PixelDelta(p) if !cfg!(target_arch = "wasm32") => Some((p.x, p.y)),
                            _ => None,
                        };
                        match fingers {
                            // two fingers turn the view, with Shift they slide it
                            Some((dx, dy)) if !command && !l.mods.alt_key() => {
                                if l.mods.shift_key() {
                                    let depth = pan_depth_at(d, l);
                                    d.view.pan_at(&mut l.camera, dx, dy, l.view_rect[3].max(1.0), depth);
                                } else {
                                    let about = pivot(d, l);
                                    d.view.orbit_about(&mut l.camera, about, dx, dy);
                                }
                            }
                            _ if !command && !l.mods.alt_key() && !l.mods.shift_key() => {
                                let point = point_under(d, l).unwrap_or(l.camera.target);
                                d.view.zoom_toward(&mut l.camera, point, 0.9f32.powf(lines));
                            }
                            _ => d.view.wheel(&mut l.camera, Some(&mut d.shots), l.mods.shift_key(), l.mods.alt_key(), command, lines),
                        }
                    }
                }
                win.window.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !consumed => {
                // Alt + H shows everything: by the key's place, since Alt changes the character typed.
                if l.mods.alt_key() && event.physical_key == PhysicalKey::Code(KeyCode::KeyH) {
                    l.stale_all |= d.ws.show_all();
                    return Flow::Redraw;
                }
                // Alt + R turns about Z: by the key's place too.
                let cmd = l.mods.control_key() || l.mods.super_key();
                if l.mods.alt_key() && !cmd && event.physical_key == PhysicalKey::Code(KeyCode::KeyR) && !d.ws.selection().is_empty() && matches!(l.drag, Drag::None) {
                    return self.turn_key(win, 2);
                }
                return self.key(win, event.logical_key.clone());
            }
            _ => {}
        }
        Flow::Idle
    }
}

/// What the tutorials may look at: the tool, the selection, the parts placed in the file being edited, whether the view moved.
fn tutorial_snapshot(d: &mut Data, l: &mut Live) -> tessera_studio_ui::tutorial::check::Snapshot {
    use tessera_studio_ui::tutorial::check::Snapshot;
    let mut s = Snapshot { mode: Some(ModeId::Edit), ..Default::default() };
    s.tool = Some(
        match d.tool {
            Tool::Select => "select",
            Tool::Move => "move",
            Tool::Rotate => "rotate",
            Tool::Add => "add",
            Tool::Align => "align",
            Tool::Paint => "paint",
            Tool::Eyedropper => "eyedropper",
        }
        .to_string(),
    );
    for p in d.ed_lines().into_iter().filter(|p| Some(p.id) != l.carry_id) {
        *s.placed.entry(p.part.clone()).or_default() += 1;
        if d.ws.is_selected(p.id) {
            s.selected.push(p.part.clone());
        }
    }
    let c = &l.camera;
    let now = [c.yaw, c.pitch, c.distance, c.target.x, c.target.y, c.target.z];
    s.camera_moved = l.tutorial_cam.is_some_and(|before| before.iter().zip(&now).any(|(a, b)| (a - b).abs() > 1e-4));
    if let Some(before) = l.tutorial_cam {
        let moved = |range: std::ops::Range<usize>| range.into_iter().any(|i| (before[i] - now[i]).abs() > 1e-4);
        // a turn may carry the target with it: a pan is a move of the target with no turn
        let orbited = moved(0..2);
        (s.camera_orbited, s.camera_panned, s.camera_zoomed) = (orbited, !orbited && moved(3..6), moved(2..3));
    }
    l.tutorial_cam = Some(now);
    s
}
