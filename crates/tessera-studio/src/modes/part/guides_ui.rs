//! What `guides` puts on screen: the reference picture, the rulers and guides of a flat view, the
//! menu of its name, and the parts of the panels about places, lengths and lining up.

use super::guides::{self, Axes, To, ViewKind, AXIS_NAMES};
use super::*;

const AMBER: egui::Color32 = egui::Color32::from_rgb(255, 179, 0);
const GUIDE: egui::Color32 = egui::Color32::from_rgb(79, 195, 247);
const STRIP: f32 = 18.0;

fn pixels(rect: egui::Rect, ppp: f32) -> [f32; 4] {
    [rect.min.x * ppp, rect.min.y * ppp, rect.width() * ppp, rect.height() * ppp]
}

fn number(v: f64) -> String {
    let v = (v * 100.0).round() / 100.0;
    format!("{}", v + 0.0)
}

/// The reference picture of the view, dragged when unlocked, pointed at when being sized.
pub(super) fn picture(ui: &egui::Ui, rect: egui::Rect, p: &Panels, kind: ViewKind, cam: &Camera, ppp: f32, actions: &mut Vec<Action>) {
    let Some(axes) = Axes::of(cam, pixels(rect, ppp)) else { return };
    let sizing = p.calibrating.as_ref().filter(|c| c.view == kind);
    if let Some(image) = p.refs.get(&kind).filter(|r| !r.hidden) {
        if let Some(texture) = &image.texture {
            let at = axes.screen(image.centre[0], image.centre[1]);
            let size = egui::vec2(image.width as f32 * axes.per_h.abs(), image.height() as f32 * axes.per_v.abs()) / ppp;
            let shown = egui::Rect::from_center_size(egui::pos2(at[0] / ppp, at[1] / ppp), size);
            ui.painter_at(rect).image(texture.id(), shown, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), egui::Color32::from_white_alpha((image.opacity.clamp(0.0, 1.0) * 255.0) as u8));
            if !image.locked && sizing.is_none() {
                let hold = shown.intersect(rect.shrink(STRIP));
                if hold.is_positive() {
                    let r = ui.interact(hold, egui::Id::NULL.with(("part_ref_drag", kind)), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
                    let d = r.drag_delta() * ppp;
                    if d != egui::Vec2::ZERO {
                        actions.push(Action::DragImage(kind, [(d.x / axes.per_h) as f64, (d.y / axes.per_v) as f64]));
                    }
                }
            }
        }
    }
    if let Some(c) = sizing {
        let r = ui.interact(rect.shrink(STRIP), egui::Id::NULL.with(("part_ref_size", kind)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::Crosshair);
        if let Some(at) = r.clicked().then(|| r.interact_pointer_pos()).flatten() {
            let (h, v) = axes.value(at.x * ppp, at.y * ppp);
            actions.push(Action::CalibPoint(kind, [h, v]));
        }
        if let Some(first) = c.first {
            let s = axes.screen(first[0], first[1]);
            ui.painter_at(rect).circle_stroke(egui::pos2(s[0] / ppp, s[1] / ppp), 5.0, egui::Stroke::new(2.0, AMBER));
        }
        ui.painter_at(rect).text(rect.center_top() + egui::vec2(0.0, STRIP + 8.0), egui::Align2::CENTER_TOP, t(if c.first.is_none() { "ref.pick_first" } else { "ref.pick_second" }), egui::FontId::proportional(12.0), AMBER);
    }
}

/// The distance between two graduations that carry a number: at least `room` points apart.
fn step(per: f32) -> f64 {
    [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0].into_iter().find(|s| *s as f32 * per.abs() >= 34.0).unwrap_or(1000.0)
}

/// The rulers along the top and the left, the pointer marked on both, and the guides it is level with.
pub(super) fn rulers(ui: &egui::Ui, rect: egui::Rect, p: &Panels, cam: &Camera, ppp: f32) {
    if !guides::is_flat(cam) {
        return;
    }
    let Some(axes) = Axes::of(cam, pixels(rect, ppp)) else { return };
    let painter = ui.painter_at(rect);
    let (per_h, per_v) = (axes.per_h / ppp, axes.per_v / ppp);
    let origin = egui::pos2(axes.origin[0] / ppp, axes.origin[1] / ppp);
    let x_of = |v: f64| origin.x + (v - axes.at[axes.h]) as f32 * per_h;
    let y_of = |v: f64| origin.y + (v - axes.at[axes.v]) as f32 * per_v;

    // what the point being placed is level with
    let hover = p.draw.and_then(|d| d.hover).map(|h| h.0).or_else(|| p.placing.and_then(|pl| pl.spot.map(|s| s.at)));
    if let Some(at) = hover.filter(|_| p.magnets.guides && *p.snapping) {
        let mut others = guides::anchors(p.doc, p.hidden);
        others.extend(p.draw.into_iter().flat_map(|d| d.points.iter().copied()));
        let dashed = |a: egui::Pos2, b: egui::Pos2| painter.extend(egui::Shape::dashed_line(&[a, b], egui::Stroke::new(1.0, GUIDE), 5.0, 4.0));
        if others.iter().any(|q| (q[axes.h] - at[axes.h]).abs() < 1e-6) {
            dashed(egui::pos2(x_of(at[axes.h]), rect.top()), egui::pos2(x_of(at[axes.h]), rect.bottom()));
        }
        if others.iter().any(|q| (q[axes.v] - at[axes.v]).abs() < 1e-6) {
            dashed(egui::pos2(rect.left(), y_of(at[axes.v])), egui::pos2(rect.right(), y_of(at[axes.v])));
        }
    }

    let back = ui.visuals().panel_fill;
    let (ink, dim) = (ui.visuals().text_color(), ui.visuals().weak_text_color());
    let font = egui::FontId::proportional(9.5);
    let top = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), STRIP));
    let left = egui::Rect::from_min_size(rect.min, egui::vec2(STRIP + 8.0, rect.height()));
    painter.rect_filled(top, 0.0, back);
    painter.rect_filled(left, 0.0, back);
    for (horizontal, per) in [(true, per_h), (false, per_v)] {
        let big = step(per);
        let small = big / 5.0;
        let edge = if horizontal { [left.right(), rect.right()] } else { [top.bottom(), rect.bottom()] };
        let zero = if horizontal { x_of(0.0) } else { y_of(0.0) };
        let (a, b) = (((edge[0] - zero) / per) as f64, ((edge[1] - zero) / per) as f64);
        let (from, to) = (a.min(b), a.max(b));
        let mut i = (from / small).ceil() as i64;
        while (i as f64) * small <= to {
            let v = i as f64 * small;
            let at = zero + v as f32 * per;
            let major = i % 5 == 0;
            let long = if major { 8.0 } else { 4.0 };
            let line = egui::Stroke::new(1.0, dim);
            if horizontal {
                painter.line_segment([egui::pos2(at, top.bottom() - long), egui::pos2(at, top.bottom())], line);
                if major {
                    painter.text(egui::pos2(at + 2.0, top.top() + 1.0), egui::Align2::LEFT_TOP, number(v), font.clone(), dim);
                }
            } else {
                painter.line_segment([egui::pos2(left.right() - long, at), egui::pos2(left.right(), at)], line);
                if major {
                    painter.text(egui::pos2(left.left() + 2.0, at - 1.0), egui::Align2::LEFT_BOTTOM, number(v), font.clone(), dim);
                }
            }
            i += 1;
        }
    }
    painter.rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(left.width(), STRIP)), 0.0, back);
    // which way each axis runs
    let arrow = |forward: bool, across: bool| match (across, forward) {
        (true, true) => "→",
        (true, false) => "←",
        (false, true) => "↓",
        (false, false) => "↑",
    };
    painter.text(egui::pos2(rect.right() - 6.0, top.center().y), egui::Align2::RIGHT_CENTER, format!("{} {}", AXIS_NAMES[axes.h], arrow(per_h > 0.0, true)), egui::FontId::proportional(11.0), AMBER);
    painter.text(egui::pos2(left.left() + 3.0, rect.bottom() - 4.0), egui::Align2::LEFT_BOTTOM, format!("{} {}", AXIS_NAMES[axes.v], arrow(per_v > 0.0, false)), egui::FontId::proportional(11.0), AMBER);

    let Some(pointer) = ui.ctx().pointer_latest_pos().filter(|q| rect.contains(*q)) else { return };
    // the point that would be placed when there is one, else where the pointer is
    let (h, v) = hover.map_or_else(|| axes.value(pointer.x * ppp, pointer.y * ppp), |q| (q[axes.h], q[axes.v]));
    let (x, y) = (x_of(h), y_of(v));
    let tag = |at: egui::Pos2, text: String| {
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(10.0), egui::Color32::BLACK);
        let r = egui::Rect::from_center_size(at, galley.size() + egui::vec2(8.0, 4.0));
        painter.rect_filled(r, 3.0, AMBER);
        painter.galley(r.min + egui::vec2(4.0, 2.0), galley, egui::Color32::BLACK);
    };
    painter.line_segment([egui::pos2(x, top.bottom()), egui::pos2(x, pointer.y)], egui::Stroke::new(0.5, AMBER.gamma_multiply(0.6)));
    painter.line_segment([egui::pos2(left.right(), y), egui::pos2(pointer.x, y)], egui::Stroke::new(0.5, AMBER.gamma_multiply(0.6)));
    tag(egui::pos2(x, top.center().y), number(h));
    tag(egui::pos2(left.center().x, y), number(v));
    // how long the side being drawn is
    let mut said = format!("{} {}   {} {}", AXIS_NAMES[axes.h].to_lowercase(), number(h), AXIS_NAMES[axes.v].to_lowercase(), number(v));
    if let (Some(at), Some(last)) = (hover, p.draw.and_then(|d| d.points.last())) {
        said = format!("{said}   ·   {} LDU", number(distance(*last, at)));
    }
    let galley = painter.layout_no_wrap(said, egui::FontId::proportional(11.0), ink);
    let r = egui::Rect::from_min_size(pointer + egui::vec2(14.0, 14.0), galley.size() + egui::vec2(12.0, 6.0));
    painter.rect_filled(r, 4.0, back);
    painter.galley(r.min + egui::vec2(6.0, 3.0), galley, ink);
}

/// The name of the view of a cell, as a menu to show another one there.
pub(super) fn view_menu(ui: &egui::Ui, rect: egui::Rect, cell: usize, kind: ViewKind, actions: &mut Vec<Action>) {
    // inside the rulers, at the bottom left
    egui::Area::new(egui::Id::NULL.with(("part_view_menu", cell))).fixed_pos(egui::pos2(rect.left() + STRIP + 14.0, rect.bottom() - 30.0)).order(egui::Order::Middle).show(ui.ctx(), |ui| {
        let mut chosen = kind;
        egui::ComboBox::from_id_salt(("part_view", cell)).selected_text(t(kind.label())).width(96.0).show_ui(ui, |ui| {
            for v in ViewKind::ALL {
                ui.selectable_value(&mut chosen, v, t(v.label()));
            }
        });
        if chosen != kind {
            actions.push(Action::SetView(cell, chosen));
        }
    });
}

fn distance(a: P3, b: P3) -> f64 {
    (0..3).map(|k| (a[k] - b[k]) * (a[k] - b[k])).sum::<f64>().sqrt()
}

/// A length that can be typed or dragged, in LDraw units and millimetres.
fn side_field(ui: &mut egui::Ui, label: &str, side: usize, now: f64, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.label(label);
        let mut l = (now * 1e4).round() / 1e4;
        // typed lengths apply on Enter: "4" on the way to "40" must not squash the face
        if ui.add(egui::DragValue::new(&mut l).speed(0.5).range(0.01..=100_000.0).max_decimals(4).update_while_editing(false).suffix(" LDU")).changed() {
            actions.push(Action::SetSide(side, l));
        }
        // a unit is 0.4 mm
        ui.weak(format!("{} mm", number(l * 0.4)));
    });
}

/// X, Y and Z of a place or a size on one row; true when one was changed.
fn xyz(ui: &mut egui::Ui, label: &str, values: &mut [f64; 3], speed: f64, lit: bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let text = egui::RichText::new(label).size(11.0);
        ui.add_sized([50.0, 16.0], egui::Label::new(if lit { text.color(AMBER) } else { text.weak() }).truncate());
        let colours = [egui::Color32::from_rgb(0xFF, 0x6B, 0x6B), egui::Color32::from_rgb(0x5C, 0xD6, 0x8A), egui::Color32::from_rgb(0x64, 0xA8, 0xFF)];
        for ((axis, value), colour) in AXIS_NAMES.iter().zip(values.iter_mut()).zip(colours) {
            ui.label(egui::RichText::new(*axis).color(colour).size(11.0));
            changed |= ui.add_sized([52.0, 18.0], egui::DragValue::new(value).speed(speed).max_decimals(4)).changed();
        }
    });
    changed
}

/// Position and sizes of a sub-file; corners and lengths of a line, a triangle or a quad.
pub(super) fn measures(ui: &mut egui::Ui, p: &Panels, prim: &Prim, actions: &mut Vec<Action>) {
    if let Prim::Ref { matrix, .. } = prim {
        egui::CollapsingHeader::new(t("part.placement")).id_salt("part_placement").default_open(true).show(ui, |ui| {
            let mut at = [matrix[3], matrix[7], matrix[11]];
            if xyz(ui, &t("sel.position"), &mut at, 0.25, false) {
                actions.push(Action::SetPosition(at));
            }
            let mut size = guides::scales(matrix);
            if xyz(ui, &t("sel.sizes"), &mut size, 0.05, false) {
                actions.push(Action::SetScale(size));
            }
        });
        return;
    }
    let mut corners = prim.points();
    if matches!(prim, Prim::Cond { .. }) {
        corners.truncate(2);
    }
    let n = corners.len();
    egui::CollapsingHeader::new(t("part.vertices")).id_salt("part_vertices").default_open(true).show(ui, |ui| {
        // the link sits in the middle of the corners, a short line to each: with it on, the numbers of
        // one corner move the others of the figure by as much
        let left = ui.cursor().min.x;
        let mut middles = Vec::new();
        ui.indent("part_vertex_rows", |ui| {
            for (i, mut c) in corners.clone().into_iter().enumerate() {
                let top = ui.cursor().min.y;
                if xyz(ui, &i.to_string(), &mut c, 0.25, p.vertex == Some(i)) {
                    actions.push(Action::PickCorner(i));
                    actions.push(if p.follow { Action::MoveCorner(i, c) } else { Action::SetVertex(c) });
                }
                middles.push((top + ui.cursor().min.y - ui.spacing().item_spacing.y) * 0.5);
            }
        });
        if n > 1 {
            let x = left + 10.0;
            let (first, last) = (middles[0], middles[n - 1]);
            let on = p.follow;
            let ink = if on { tessera_studio_ui::tokens::ACCENT } else { tessera_studio_ui::tokens::text::ICON_OFF };
            let painter = ui.painter();
            painter.line_segment([egui::pos2(x, first), egui::pos2(x, last)], egui::Stroke::new(1.5, ink));
            for y in &middles {
                painter.line_segment([egui::pos2(x, *y), egui::pos2(x + 8.0, *y)], egui::Stroke::new(1.5, ink));
            }
            let centre = egui::pos2(x, (first + last) * 0.5);
            let rect = egui::Rect::from_center_size(centre, egui::vec2(22.0, 22.0));
            let response = ui.interact(rect, ui.scope_id().with("part_follow"), egui::Sense::click()).on_hover_text(t(if on { "part.follow_on" } else { "part.follow_off" }));
            let fill = if on { tessera_studio_ui::tokens::ACCENT_VEIL } else if response.hovered() { tessera_studio_ui::tokens::bg::HOVER } else { tessera_studio_ui::tokens::bg::WINDOW };
            ui.painter().circle_filled(centre, 11.0, fill);
            tessera_studio_ui::icons::paint(ui.painter(), centre, 14.0, tessera_studio_ui::icons::Glyph::Link, ink);
            if response.clicked() {
                actions.push(Action::SetFollow(!on));
            }
        }
        if p.vertex.is_none() && p.side.is_none() {
            ui.weak(egui::RichText::new(t("sel.vertex_hint")).size(10.0));
        }
    });
    egui::CollapsingHeader::new(t("part.sides")).id_salt("part_sides").default_open(true).show(ui, |ui| {
        if let Some(i) = p.side.filter(|_| n > 2) {
            let (a, b) = (corners[i % n], corners[(i + 1) % n]);
            ui.strong(ta("sel.side", &[&i.to_string()]));
            side_field(ui, &t("sel.length"), i, distance(a, b), actions);
            let at = |q: P3| q.map(number).join("  ");
            ui.weak(format!("{} {}", t("sel.from"), at(a)));
            ui.weak(format!("{} {}", t("sel.to"), at(b)));
            ui.weak(format!("{} {}", t("sel.middle"), at(std::array::from_fn(|k| (a[k] + b[k]) * 0.5))));
        } else if n == 2 {
            side_field(ui, &t("sel.length"), 0, distance(corners[0], corners[1]), actions);
        } else {
            for i in 0..n {
                side_field(ui, &ta("sel.side_n", &[&i.to_string()]), i, distance(corners[i], corners[(i + 1) % n]), actions);
            }
        }
    });
}

/// Lining up the lines of a multiple selection.
pub(super) fn lining(ui: &mut egui::Ui, p: &mut Panels, actions: &mut Vec<Action>) {
    if p.also.is_empty() {
        return;
    }
    let ids: Vec<u64> = p.selected.into_iter().chain(p.also.iter().copied()).collect();
    ui.separator();
    ui.strong(ta("align.title", &[&ids.len().to_string()]));
    for (axis, name) in AXIS_NAMES.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(*name);
            for (key, to) in [("align.min", To::Min), ("align.middle", To::Middle), ("align.max", To::Max)] {
                if ui.button(t(key)).clicked() {
                    actions.push(Action::Rewrite(guides::align(p.doc, &ids, axis, to)));
                }
            }
        });
    }
    if ui.button(t("align.on_rest")).on_hover_text(t("align.on_rest_tip")).clicked() {
        actions.push(Action::Rewrite(guides::centre_on_rest(p.doc, &ids)));
    }
    ui.horizontal(|ui| {
        ui.label(t("align.steps"));
        ui.add(egui::DragValue::new(&mut p.spread[0]).speed(0.5).prefix("X "));
        ui.add(egui::DragValue::new(&mut p.spread[1]).speed(0.5).prefix("Z "));
        if ui.button(t("align.spread")).clicked() {
            actions.push(Action::Rewrite(guides::distribute(p.doc, &ids, *p.spread)));
        }
    });
}

/// The panel of the reference pictures: one for each of the six flat views.
pub(super) fn reference(ui: &mut egui::Ui, p: &mut Panels, actions: &mut Vec<Action>) {
    use tessera_studio_ui::icons::{self, Glyph};
    ui.set_max_width(ui.available_width().min(296.0));
    let amber = egui::Color32::from_rgb(0xFF, 0xB3, 0x00);
    let texture_of = |ctx: &egui::Context, image: &mut RefImage| image.texture.get_or_insert_with(|| ctx.load_texture(image.name.clone(), image.pixels.clone(), egui::TextureOptions::LINEAR)).id();
    let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    // the largest rectangle of the picture's shape inside `room`
    let inside = |room: egui::Rect, image: &RefImage| {
        let shape = egui::vec2(image.pixels.size[0] as f32, image.pixels.size[1] as f32).max(egui::Vec2::splat(1.0));
        egui::Rect::from_center_size(room.center(), shape * (room.width() / shape.x).min(room.height() / shape.y))
    };
    // the six views, each with a small copy of its picture
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let side = ((ui.available_width() - 15.0) / 6.0).floor().max(30.0);
        for v in &ViewKind::ALL[1..] {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(side, 42.0), egui::Sense::click());
            let on = *p.ref_view == *v;
            let visuals = ui.visuals().clone();
            ui.painter().rect_filled(rect, 5.0, visuals.extreme_bg_color);
            if on {
                ui.painter().rect_stroke(rect, 5.0, egui::Stroke::new(1.2, amber), egui::StrokeKind::Inside);
            }
            let room = egui::Rect::from_min_max(rect.min + egui::vec2(3.0, 3.0), rect.max - egui::vec2(3.0, 15.0));
            match p.refs.get_mut(v) {
                Some(image) => {
                    let id = texture_of(ui.ctx(), image);
                    ui.painter().image(id, inside(room, image), whole, egui::Color32::WHITE);
                }
                None => {
                    ui.painter().text(room.center(), egui::Align2::CENTER_CENTER, "+", egui::FontId::proportional(14.0), visuals.weak_text_color());
                }
            }
            ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).text(rect.center_bottom() - egui::vec2(0.0, 3.0), egui::Align2::CENTER_BOTTOM, t(v.label()), egui::FontId::proportional(8.5), if on { amber } else { visuals.weak_text_color() });
            if resp.on_hover_text(t(v.label())).clicked() {
                *p.ref_view = *v;
            }
        }
    });
    let view = *p.ref_view;
    let choose = !cfg!(target_arch = "wasm32");
    // how wide the part is, seen from this view
    let span = p.extent.map(|e| {
        let k = if matches!(view, ViewKind::Left | ViewKind::Right) { 2 } else { 0 };
        e.hi[k] - e.lo[k]
    });
    let Some(image) = p.refs.get_mut(&view) else {
        ui.add_space(4.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(14.0);
                ui.weak(t("ref.none"));
                if choose && ui.add(egui::Button::new(egui::RichText::new(t("ref.choose")).strong().color(egui::Color32::BLACK)).fill(amber)).clicked() {
                    actions.push(Action::PickImage(view));
                }
                ui.add_space(14.0);
            });
        });
        return;
    };
    let (room, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 140.0), egui::Sense::hover());
    ui.painter().rect_filled(room, 6.0, egui::Color32::from_gray(232));
    let id = texture_of(ui.ctx(), image);
    let alpha = if image.hidden { 0.25 } else { 1.0 };
    ui.painter().image(id, inside(room.shrink(6.0), image), whole, egui::Color32::WHITE.gamma_multiply(alpha));
    // what can be done to it, on the picture
    let mut at = room.right_top() + egui::vec2(-15.0, 15.0);
    let mut icon = |ui: &mut egui::Ui, glyph: Glyph, on: bool, tip: &str| {
        let rect = egui::Rect::from_center_size(at, egui::Vec2::splat(22.0));
        at.x -= 25.0;
        let resp = ui.interact(rect, ui.scope_id().with(("ref_icon", tip)), egui::Sense::click());
        ui.painter().rect_filled(rect, 5.0, if on { amber } else { egui::Color32::from_black_alpha(if resp.hovered() { 210 } else { 160 }) });
        icons::paint(ui.painter(), rect.center(), 14.0, glyph, if on { egui::Color32::BLACK } else { egui::Color32::WHITE });
        resp.on_hover_text(t(tip)).clicked()
    };
    if icon(ui, Glyph::Trash, false, "ref.remove") {
        actions.push(Action::RemoveImage(view));
    }
    if icon(ui, Glyph::Scale, false, "ref.fit") {
        if let Some(span) = span.filter(|s| *s > 0.0) {
            image.width = span;
        }
    }
    if icon(ui, if image.hidden { Glyph::EyeOff } else { Glyph::Eye }, false, if image.hidden { "part.show" } else { "part.hide" }) {
        image.hidden = !image.hidden;
    }
    if icon(ui, if image.locked { Glyph::Lock } else { Glyph::Unlock }, image.locked, "ref.locked") {
        image.locked = !image.locked;
    }
    ui.horizontal(|ui| {
        let size = format!("{} · {} × {}", image.name, image.pixels.size[0], image.pixels.size[1]);
        ui.add_sized([(ui.available_width() - 90.0).max(60.0), 16.0], egui::Label::new(egui::RichText::new(size).weak().size(11.0)).truncate());
        if choose && ui.link(t("ref.replace")).clicked() {
            actions.push(Action::PickImage(view));
        }
    });
    let mut percent = image.opacity * 100.0;
    ui.spacing_mut().slider_width = (ui.available_width() - 130.0).max(60.0);
    if ui.add(egui::Slider::new(&mut percent, 5.0..=100.0).text(t("ref.opacity")).suffix(" %").fixed_decimals(0)).changed() {
        image.opacity = percent / 100.0;
    }
    egui::Grid::new("ref_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
        ui.label(t("ref.width"));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut image.width).speed(0.5).range(1.0..=10000.0).suffix(" LDU"));
            let sizing = p.calibrating.as_ref().is_some_and(|c| c.view == view);
            if ui.selectable_label(sizing, t("ref.calibrate")).on_hover_text(t("ref.calibrate_tip")).clicked() {
                *p.calibrating = (!sizing).then_some(Calibration { view, first: None, length: 80.0 });
            }
        });
        ui.end_row();
        ui.label(t("ref.centre"));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut image.centre[0]).speed(0.5));
            ui.add(egui::DragValue::new(&mut image.centre[1]).speed(0.5));
            if ui.button(t("ref.recentre")).clicked() {
                image.centre = [0.0, 0.0];
            }
        });
        ui.end_row();
        ui.label(t("ref.rotation"));
        ui.horizontal(|ui| {
            ui.label(format!("{}°", u32::from(image.turns) * 90));
            if ui.button("+90°").clicked() {
                image.rotate();
            }
            if ui.selectable_label(image.mirrored, t("ref.mirror")).clicked() {
                image.mirror();
            }
        });
        ui.end_row();
    });
    let mut stop = false;
    if let Some(c) = p.calibrating.as_mut().filter(|c| c.view == view) {
        egui::Frame::group(ui.style()).stroke(egui::Stroke::new(1.0, amber)).show(ui, |ui| {
            ui.colored_label(amber, t("ref.calibrate_tip"));
            ui.horizontal(|ui| {
                ui.label(t("ref.apart"));
                ui.add(egui::DragValue::new(&mut c.length).speed(0.5).range(1.0..=10000.0).suffix(" LDU"));
                stop = ui.button(t("place.cancel")).clicked();
            });
        });
    }
    if stop {
        *p.calibrating = None;
    }
}
