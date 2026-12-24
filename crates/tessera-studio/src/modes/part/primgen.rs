//! The generator of standard primitives, as a window (mockup « Générateur de primitives »): the kind
//! of primitive as tiles, the division and the resolution as pills, the options of the kind, a drawing
//! of what it makes, and two ways out: a line of type 1 in the part, or the file next to it.

use super::*;
use tessera_core::primgen::{build, Primitive, Shape, Spec, TorusKind};

const SHAPES: [(Shape, &str); 16] = [
    (Shape::Circle, "prim.circle"),
    (Shape::Cylinder, "prim.cylinder"),
    (Shape::Disc, "prim.disc"),
    (Shape::DiscNegative, "prim.disc_neg"),
    (Shape::Ring, "prim.ring"),
    (Shape::Cone, "prim.cone"),
    (Shape::Chord, "prim.chord"),
    (Shape::Torus, "prim.torus"),
    (Shape::DiscNegativeTruncated, "prim.disc_neg_trunc"),
    (Shape::TangentialRingSegment, "prim.tangent"),
    (Shape::CylinderWithoutConditionals, "prim.cylinder_nc"),
    (Shape::CylinderSloped, "prim.cyl_sloped"),
    (Shape::CylinderSlopedConvex, "prim.cyl_sloped_convex"),
    (Shape::CylinderHelical, "prim.cyl_helical"),
    (Shape::CylinderHelicalEdge, "prim.cyl_helical_edge"),
    (Shape::EightSphere, "prim.sphere8"),
];

const AMBER: egui::Color32 = egui::Color32::from_rgb(255, 179, 0);

pub(super) fn window(ctx: &egui::Context, open: &mut bool, actions: &mut Vec<Action>) {
    let mut keep = *open;
    let title = t("prim.window");
    tessera_studio_ui::window_frame::show(ctx, &tessera_studio_ui::window_frame::Spec { id: "part_primgen_win", title: &title, width: 640.0 }, &mut keep, |ui| body(ui, actions));
    *open = keep;
}

fn body(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    let id = egui::Id::NULL.with("part_primgen");
    let mut s: Spec = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| Spec::new(Shape::Cylinder, 16, 16));
    use tessera_studio_ui::window_frame as frame;
    let built = build(&s);
    // the path of what is built, above everything
    match &built {
        Ok(prim) => frame::banner_text(ui, frame::Tone::Info, &prim.path, Some(&prim.title)),
        Err(_) => frame::banner_text(ui, frame::Tone::Warn, &t("prim.invalid"), None),
    }
    frame::body(ui, |ui| {
    ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
    // search, then the kinds by family, as tiles
    let search_id = id.with("search");
    let mut query: String = ui.data(|d| d.get_temp(search_id)).unwrap_or_default();
    ui.add(egui::TextEdit::singleline(&mut query).hint_text(t("prim.search")).desired_width(f32::INFINITY));
    ui.data_mut(|d| d.insert_temp(search_id, query.clone()));
    let needle = query.trim().to_lowercase();
    let families: [(&str, &[Shape]); 3] = [
        ("prim.family_common", &[Shape::Cylinder, Shape::Circle, Shape::Disc, Shape::DiscNegative, Shape::Ring, Shape::Cone]),
        ("prim.family_other", &[Shape::Chord, Shape::Torus, Shape::DiscNegativeTruncated, Shape::TangentialRingSegment, Shape::CylinderWithoutConditionals, Shape::CylinderSloped]),
        ("prim.family_helical", &[Shape::CylinderSlopedConvex, Shape::CylinderHelical, Shape::CylinderHelicalEdge, Shape::EightSphere]),
    ];
    for (family, shapes) in families {
        let shown: Vec<(Shape, String)> = shapes.iter().filter_map(|sh| SHAPES.iter().find(|(x, _)| x == sh).map(|(x, k)| (*x, t(k)))).filter(|(_, name)| needle.is_empty() || name.to_lowercase().contains(&needle)).collect();
        if shown.is_empty() {
            continue;
        }
        ui.label(egui::RichText::new(t(family).to_uppercase()).size(10.0).color(tessera_studio_ui::tokens::text::SECONDARY));
        for row in shown.chunks(3) {
            ui.horizontal(|ui| {
                for (sh, name) in row {
                    let on = s.shape == *sh;
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(104.0, 60.0), egui::Sense::click());
                    let fill = if on { AMBER.gamma_multiply(0.22) } else if response.hovered() { ui.visuals().widgets.hovered.bg_fill } else { ui.visuals().extreme_bg_color };
                    ui.painter().rect_filled(rect, 7.0, fill);
                    ui.painter().rect_stroke(rect, 7.0, egui::Stroke::new(if on { 1.5 } else { 1.0 }, if on { AMBER } else { tessera_studio_ui::tokens::text::SECONDARY.gamma_multiply(0.3) }), egui::StrokeKind::Inside);
                    let ink = if on { AMBER } else { ui.visuals().text_color() };
                    shape_icon(ui.painter(), egui::pos2(rect.center().x, rect.top() + 17.0), *sh, ink);
                    let mut job = egui::text::LayoutJob::simple(name.clone(), egui::FontId::proportional(10.0), ink, rect.width() - 8.0);
                    job.wrap.max_rows = 2;
                    job.halign = egui::Align::Center;
                    let galley = ui.painter().layout_job(job);
                    ui.painter().galley(egui::pos2(rect.center().x, rect.bottom() - 4.0 - galley.size().y), galley, ink);
                    if response.clicked() {
                        s.shape = *sh;
                    }
                }
            });
        }
    }
    ui.separator();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(330.0);
            controls(ui, &mut s, built.as_ref().ok().is_some_and(|p| p.standard));
        });
        ui.vertical(|ui| {
            preview(ui, built.as_ref().ok());
        });
    });
    if let Ok(prim) = &built {
            egui::CollapsingHeader::new(t("prim.text")).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("primgen_text").max_height(140.0).show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&prim.text).monospace().size(10.5).color(tessera_studio_ui::tokens::text::SECONDARY)).extend());
                });
            });
    }
    });
    match &built {
        Ok(prim) => match frame::actions_plain(ui, &[&t("prim.save")], &t("prim.insert"), true) {
            tessera_studio_ui::widgets::Footer::Main => actions.push(Action::StartPlacing(prim.path.trim_start_matches('/').to_string(), Some(prim.text.clone()))),
            tessera_studio_ui::widgets::Footer::Cancel => actions.push(Action::SavePrim(prim.path.clone(), prim.text.clone())),
            _ => {}
        },
        Err(_) => {
            frame::actions_plain(ui, &[], &t("prim.insert"), false);
        }
    }
    ui.data_mut(|d| d.insert_temp(id, s));
}

/// The dial of the division: a disc with the part that is made in amber; a click or a drag sets how many of the `of` slices.
fn dial(ui: &mut egui::Ui, segments: &mut u32, of: u32) {
    ui.horizontal(|ui| {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::click_and_drag());
        let (c, r) = (rect.center(), 30.0);
        if response.clicked() || response.dragged() {
            if let Some(p) = response.interact_pointer_pos() {
                // from the top, clockwise
                let a = (p.x - c.x).atan2(c.y - p.y).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
                *segments = ((a * of as f32).round() as u32).clamp(1, of);
            }
        }
        let painter = ui.painter();
        painter.circle_filled(c, r, ui.visuals().extreme_bg_color);
        let n = (*segments).clamp(1, of);
        let sweep = std::f32::consts::TAU * n as f32 / of as f32;
        let mut pts = vec![c];
        let steps = ((sweep / std::f32::consts::TAU) * 48.0).ceil().max(2.0) as usize;
        for i in 0..=steps {
            let a = sweep * i as f32 / steps as f32;
            pts.push(c + egui::vec2(a.sin(), -a.cos()) * r);
        }
        if n >= of {
            painter.circle_filled(c, r, AMBER);
        } else {
            painter.add(egui::Shape::convex_polygon(pts, AMBER, egui::Stroke::NONE));
        }
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(format!("{n} / {of}")).strong());
            ui.weak(t("prim.dial_hint"));
        });
    });
}

/// A small drawing of a kind of primitive, centred on `c` (about 34 x 20).
fn shape_icon(p: &egui::Painter, c: egui::Pos2, shape: Shape, ink: egui::Color32) {
    let st = egui::Stroke::new(1.3, ink);
    let ell = |at: egui::Pos2, rx: f32, ry: f32| p.add(egui::Shape::ellipse_stroke(at, egui::vec2(rx, ry), st));
    let top = c - egui::vec2(0.0, 5.0);
    let bottom = c + egui::vec2(0.0, 5.0);
    match shape {
        Shape::Circle => {
            ell(c, 12.0, 5.5);
        }
        Shape::Disc => {
            ell(c, 12.0, 6.0);
            p.add(egui::Shape::convex_polygon(vec![c, c + egui::vec2(12.0, 0.0), c + egui::vec2(8.5, -4.2), c + egui::vec2(0.0, -6.0)], ink.gamma_multiply(0.35), st));
        }
        Shape::DiscNegative | Shape::DiscNegativeTruncated => {
            p.rect_stroke(egui::Rect::from_center_size(c, egui::vec2(26.0, 16.0)), 2.0, st, egui::StrokeKind::Middle);
            ell(c, 9.0, 4.5);
        }
        Shape::Ring => {
            ell(c, 12.0, 6.0);
            ell(c, 6.0, 3.0);
        }
        Shape::Cone => {
            ell(top + egui::vec2(0.0, 1.0), 4.0, 2.0);
            ell(bottom + egui::vec2(0.0, 1.0), 12.0, 4.0);
            p.line_segment([top + egui::vec2(-4.0, 1.0), bottom + egui::vec2(-12.0, 1.0)], st);
            p.line_segment([top + egui::vec2(4.0, 1.0), bottom + egui::vec2(12.0, 1.0)], st);
        }
        Shape::Torus => {
            ell(c, 13.0, 6.0);
            ell(c, 5.0, 2.0);
        }
        Shape::Chord | Shape::TangentialRingSegment => {
            p.add(egui::Shape::line(vec![c + egui::vec2(-12.0, 4.0), c + egui::vec2(-6.0, -3.0), c + egui::vec2(6.0, -3.0), c + egui::vec2(12.0, 4.0)], st));
        }
        Shape::EightSphere => {
            p.add(egui::Shape::line(vec![c + egui::vec2(-9.0, 7.0), c + egui::vec2(-9.0, -3.0), c + egui::vec2(0.0, -8.0), c + egui::vec2(9.0, 7.0), c + egui::vec2(-9.0, 7.0)], st));
        }
        // the cylinders: two ellipses and their sides
        _ => {
            let (a, b) = (top, bottom);
            ell(a, 11.0, 4.0);
            p.add(egui::Shape::line(vec![a + egui::vec2(-11.0, 0.0), b + egui::vec2(-11.0, 0.0)], st));
            p.add(egui::Shape::line(vec![a + egui::vec2(11.0, 0.0), b + egui::vec2(11.0, 0.0)], st));
            p.add(egui::Shape::line((0..=12).map(|i| { let t = std::f32::consts::PI * i as f32 / 12.0; b + egui::vec2(-t.cos() * 11.0, t.sin() * 4.0) }).collect(), st));
            if matches!(shape, Shape::CylinderSloped | Shape::CylinderSlopedConvex | Shape::CylinderHelical | Shape::CylinderHelicalEdge) {
                p.line_segment([a + egui::vec2(-11.0, 0.0), b + egui::vec2(11.0, 0.0)], egui::Stroke::new(1.0, ink.gamma_multiply(0.6)));
            }
        }
    }
}

/// The pills and fields on the left.
fn controls(ui: &mut egui::Ui, s: &mut Spec, standard: bool) {
    let pills = |ui: &mut egui::Ui, labels: &[&str], selected: usize, width: f32| {
        let choices: Vec<(&str, bool)> = labels.iter().map(|l| (*l, true)).collect();
        tessera_studio_ui::widgets::segmented_sized(ui, egui::vec2(width, 28.0), &choices, selected)
    };
    ui.label(egui::RichText::new(t("prim.division")).strong());
    let d = s.divisions.max(1);
    let quarter = (1..=4u32).find(|k| d.is_multiple_of(4) && s.segments * 4 == d * k).map_or(usize::MAX, |k| k as usize - 1);
    if let Some(i) = pills(ui, &["1-4", "2-4", "3-4", "4-4"], quarter, 240.0) {
        if d.is_multiple_of(4) {
            s.segments = d / 4 * (i as u32 + 1);
        }
    }
    dial(ui, &mut s.segments, d);
    ui.label(egui::RichText::new(t("prim.resolution")).strong());
    ui.horizontal(|ui| {
        let current = [8u32, 16, 48].iter().position(|n| *n == s.divisions).unwrap_or(usize::MAX);
        if let Some(i) = pills(ui, &["8", "16", "48"], current, 180.0) {
            let n = [8u32, 16, 48][i];
            // keep the same fraction of a turn
            s.segments = (s.segments * n / s.divisions.max(1)).clamp(1, n);
            s.divisions = n;
        }
        if standard {
            ui.colored_label(tessera_studio_ui::tokens::state::OK, egui::RichText::new(t("prim.standard.short")).small().strong());
        } else {
            ui.colored_label(tessera_studio_ui::tokens::state::WARN, egui::RichText::new(t("prim.not_standard")).small());
        }
    });
    if matches!(s.shape, Shape::Ring | Shape::Cone) {
        egui::Grid::new("primgen_ring").num_columns(2).show(ui, |ui| {
            ui.label(t("prim.size"));
            ui.add(egui::DragValue::new(&mut s.size).speed(0.1).range(0.0..=1000.0));
            ui.end_row();
            ui.label(t("prim.width"));
            ui.add(egui::DragValue::new(&mut s.width).speed(0.1).range(0.0..=1000.0));
            ui.end_row();
        });
    }
    if s.shape == Shape::Torus {
        ui.horizontal(|ui| {
            for (k, key) in [(TorusKind::Inside, "prim.torus.inside"), (TorusKind::Outside, "prim.torus.outside"), (TorusKind::Tube, "prim.torus.tube")] {
                ui.selectable_value(&mut s.torus, k, t(key));
            }
        });
        egui::Grid::new("primgen_torus").num_columns(2).show(ui, |ui| {
            ui.label(t("prim.torus.major"));
            ui.add(egui::DragValue::new(&mut s.major).speed(0.1).range(1.0..=1000.0));
            ui.end_row();
            ui.label(t("prim.torus.minor"));
            ui.add(egui::DragValue::new(&mut s.minor).speed(0.1).range(1.0..=1000.0));
            ui.end_row();
            ui.label(t("prim.torus.edges"));
            ui.add(egui::DragValue::new(&mut s.edges).range(0..=200));
            ui.end_row();
        });
    }
    ui.label(egui::RichText::new(t("prim.winding")).strong());
    if let Some(i) = pills(ui, &["CCW", "CW"], usize::from(!s.ccw), 120.0) {
        s.ccw = i == 0;
    }
    egui::CollapsingHeader::new(t("prim.author")).show(ui, |ui| {
        ui.add(egui::TextEdit::singleline(&mut s.real_name).hint_text(t("prim.author")).desired_width(200.0));
        ui.add(egui::TextEdit::singleline(&mut s.ldraw_name).hint_text(t("prim.user")).desired_width(200.0));
    });
}

/// What the file draws: its triangles, quads and lines seen from a corner, in a grey frame.
fn preview(ui: &mut egui::Ui, prim: Option<&Primitive>) {
    ui.label(egui::RichText::new(t("prim.preview")).strong());
    let (rect, response) = ui.allocate_exact_size(egui::vec2(300.0, 250.0), egui::Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 8.0, egui::Color32::from_rgb(156, 163, 166));
    // it turns by itself; a drag turns it by hand and stops it, a click sets it turning again
    let id = egui::Id::NULL.with("primgen_preview_turn");
    let (mut yaw, mut pitch, mut turning): (f32, f32, bool) = ui.data(|d| d.get_temp(id)).unwrap_or((0.7, 0.55, true));
    if response.dragged() {
        let d = response.drag_delta();
        yaw -= d.x * 0.01;
        pitch = (pitch + d.y * 0.01).clamp(-1.4, 1.4);
        turning = false;
    } else if response.clicked() {
        turning = !turning;
    }
    if turning && prim.is_some() {
        yaw += ui.input(|i| i.unstable_dt).min(0.1) * 0.6;
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(id, (yaw, pitch, turning)));
    response.on_hover_text(t("prim.preview_turn"));
    let Some(prim) = prim else { return };
    let mut cam = Camera::fit(Vec3::new(0.0, -0.4, 0.0), 1.9);
    cam.yaw = yaw;
    cam.pitch = pitch;
    let px = [rect.min.x, rect.min.y, rect.width(), rect.height()];
    let numbers = |l: &str| -> Vec<f64> { l.split_whitespace().skip(2).filter_map(|x| x.parse().ok()).collect() };
    let corners = |v: &[f64]| -> Option<Vec<egui::Pos2>> { v.chunks_exact(3).map(|c| project(&cam, px, [c[0], c[1], c[2]]).map(|s| egui::pos2(s[0], s[1]))).collect() };
    let ink = egui::Color32::from_rgb(30, 30, 30);
    let fill = egui::Color32::from_white_alpha(70);
    let mut mesh = egui::Mesh::default();
    let mut outlines: Vec<Vec<egui::Pos2>> = Vec::new();
    for line in prim.text.lines() {
        match line.split_whitespace().next() {
            Some("3" | "4") => {
                if let Some(poly) = corners(&numbers(line)) {
                    outlines.push(poly.clone());
                    // a face seen exactly edge-on has no area: filling it only smears a line, so it keeps its outline
                    let area: f32 = (0..poly.len()).map(|i| poly[i].x * poly[(i + 1) % poly.len()].y - poly[(i + 1) % poly.len()].x * poly[i].y).sum::<f32>() / 2.0;
                    if area.abs() < 1.0 {
                        continue;
                    }
                    // the fill is plain triangles (no feathering); the outline goes on top
                    let base = mesh.vertices.len() as u32;
                    for p in &poly {
                        mesh.colored_vertex(*p, fill);
                    }
                    mesh.add_triangle(base, base + 1, base + 2);
                    if poly.len() == 4 {
                        mesh.add_triangle(base, base + 2, base + 3);
                    }
                }
            }
            Some("2") => {
                if let Some(p) = corners(&numbers(line)) {
                    painter.line_segment([p[0], p[1]], egui::Stroke::new(1.4, ink));
                }
            }
            _ => {}
        }
    }
    painter.add(egui::Shape::mesh(mesh));
    for poly in outlines {
        super::layout::outline(&painter, &poly, egui::Stroke::new(0.6, egui::Color32::from_rgb(45, 125, 255)));
    }
}
