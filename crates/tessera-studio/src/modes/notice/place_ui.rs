//! The inspector's cards for placing the blocks of a page laid out by hand (position and size, aligning, distributing,
//! the page's margins, the framing of a picture in its block) and the aids drawn over the page. The geometry is in
//! `place`.

use super::custom::selected_blocks;
use super::place::{self, AlignTo, Edge, Rect};
use super::*;

/// What is drawn over the page to help placing: the margins, the safe zone, the magnets, a grid. Kept while the studio is open.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Aids {
    pub margins: bool,
    pub safe: bool,
    pub magnets: bool,
    pub grid: bool,
    /// The columns and rows of the layout grid.
    pub columns: bool,
}

impl Default for Aids {
    fn default() -> Self {
        Aids { margins: true, safe: true, magnets: true, grid: false, columns: true }
    }
}

/// The grid's step, in millimetres.
pub(super) const GRID_MM: f32 = 5.0;

fn aids_id() -> egui::Id {
    egui::Id::NULL.with("notice_place_aids")
}

pub(super) fn set_aids(ctx: &egui::Context, a: Aids) {
    ctx.data_mut(|d| d.insert_temp(aids_id(), a));
}

pub(super) fn aids(ctx: &egui::Context) -> Aids {
    ctx.data(|d| d.get_temp(aids_id())).unwrap_or_default()
}

fn dim(t: String) -> egui::RichText {
    egui::RichText::new(t).size(12.0).color(MUTED)
}

/// A page's size in millimetres.
pub(super) fn page_mm(notice: &Notice) -> [f32; 2] {
    notice.layout.size_mm()
}

/// The pictogram of an alignment: a line and two bars lying against it.
fn align_icon(p: &egui::Painter, r: egui::Rect, edge: Edge, color: egui::Color32) {
    let c = r.center();
    let st = egui::Stroke::new(1.4, color);
    let gap = 1.5;
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| egui::Rect::from_min_max(egui::pos2(c.x + x0, c.y + y0), egui::pos2(c.x + x1, c.y + y1));
    let (line, bars) = match edge {
        Edge::Left => ([(-6.5, -7.0), (-6.5, 7.0)], [rect(-5.0, -5.0, 3.0, -2.0), rect(-5.0, 1.0, 0.0, 4.0)]),
        Edge::CentreH => ([(0.0, -7.0), (0.0, 7.0)], [rect(-5.0, -5.0, 5.0, -2.0), rect(-3.0, 1.0, 3.0, 4.0)]),
        Edge::Right => ([(6.5, -7.0), (6.5, 7.0)], [rect(-3.0, -5.0, 5.0, -2.0), rect(0.0, 1.0, 5.0, 4.0)]),
        Edge::Top => ([(-7.0, -6.5), (7.0, -6.5)], [rect(-5.0, -5.0 + gap, -2.0, 3.0), rect(1.0, -5.0 + gap, 4.0, 0.0)]),
        Edge::CentreV => ([(-7.0, 0.0), (7.0, 0.0)], [rect(-5.0, -5.0, -2.0, 5.0), rect(1.0, -3.0, 4.0, 3.0)]),
        Edge::Bottom => ([(-7.0, 6.5), (7.0, 6.5)], [rect(-5.0, -3.0, -2.0, 5.0), rect(1.0, 0.0, 4.0, 5.0)]),
    };
    p.line_segment([egui::pos2(c.x + line[0].0, c.y + line[0].1), egui::pos2(c.x + line[1].0, c.y + line[1].1)], st);
    for b in bars {
        p.rect_stroke(b, 1.0, egui::Stroke::new(1.2, color), egui::StrokeKind::Inside);
    }
}

/// A DragValue that shows its letter in front and its unit behind.
fn number(ui: &mut egui::Ui, value: &mut f32, label: &str, suffix: &str, width: f32, speed: f64, range: std::ops::RangeInclusive<f32>) -> bool {
    ui.add_sized([width, 26.0], egui::DragValue::new(value).speed(speed).prefix(format!("{label}  ")).suffix(format!(" {suffix}")).fixed_decimals(1).range(range)).changed()
}

/// The position, size, alignment and distribution of the blocks chosen, and the page's margins.
pub(super) fn placement_card(ui: &mut egui::Ui, notice: &mut Notice, i: usize, act: &mut Actions) {
    let ctx = ui.ctx().clone();
    let sel = selected_blocks(&ctx, &notice.custom[i]);
    let Some(&k) = sel.last() else { return };
    let page = page_mm(notice);
    let unit_id = egui::Id::NULL.with("notice_place_unit");
    let to_id = egui::Id::NULL.with("notice_place_align_to");
    let lock_id = egui::Id::NULL.with("notice_place_ratio");
    let gap_id = egui::Id::NULL.with("notice_place_gap");
    let mut unit: usize = ctx.data(|d| d.get_temp(unit_id)).unwrap_or(0);
    let mut to: usize = ctx.data(|d| d.get_temp(to_id)).unwrap_or(1);
    let mut lock: bool = ctx.data(|d| d.get_temp(lock_id)).unwrap_or(false);
    let mut gap_mm: f32 = ctx.data(|d| d.get_temp(gap_id)).unwrap_or(12.0);
    widgets::card(ui, &t("notice.place_title"), |ui| {
        // position and size of the block last picked
        ui.horizontal(|ui| {
            ui.label(dim(if sel.len() > 1 { ta("notice.place_of_n", &[&sel.len().to_string()]) } else { t("notice.place_block") }));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(c) = segmented(ui, &[("%", true), ("mm", true)], unit) {
                    unit = c;
                }
            });
        });
        let scale = if unit == 1 { page } else { [100.0, 100.0] };
        let suffix = if unit == 1 { "mm" } else { "%" };
        let r = notice.custom[i].blocks[k].rect;
        let (mut x, mut y, mut w, mut h) = (r[0] * scale[0], r[1] * scale[1], r[2] * scale[0], r[3] * scale[1]);
        let ratio = (r[2] * page[0]) / (r[3] * page[1]).max(1e-6);
        let half = (ui.available_width() - 8.0) / 2.0;
        let mut set: Option<Rect> = None;
        ui.horizontal(|ui| {
            let (lo, hi) = (-scale[0] * 0.5, scale[0] * 1.5);
            if number(ui, &mut x, "X", suffix, half, 0.1 * scale[0] as f64 / 100.0, lo..=hi) {
                set = Some([x / scale[0], r[1], r[2], r[3]]);
            }
            let (lo, hi) = (-scale[1] * 0.5, scale[1] * 1.5);
            if number(ui, &mut y, "Y", suffix, half, 0.1 * scale[1] as f64 / 100.0, lo..=hi) {
                set = Some([r[0], y / scale[1], r[2], r[3]]);
            }
        });
        ui.horizontal(|ui| {
            if number(ui, &mut w, "L", suffix, half, 0.1 * scale[0] as f64 / 100.0, 0.03 * scale[0]..=1.5 * scale[0]) {
                let nw = w / scale[0];
                let nh = if lock { nw * page[0] / ratio / page[1] } else { r[3] };
                set = Some([r[0], r[1], nw, nh]);
            }
            if number(ui, &mut h, "H", suffix, half, 0.1 * scale[1] as f64 / 100.0, 0.03 * scale[1]..=1.5 * scale[1]) {
                let nh = h / scale[1];
                let nw = if lock { nh * page[1] * ratio / page[0] } else { r[2] };
                set = Some([r[0], r[1], nw, nh]);
            }
        });
        if let Some(n) = set {
            notice.custom[i].blocks[k].rect = n;
            act.changed = true;
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut lock, t("notice.place_ratio"));
        });
        ui.separator();
        // alignment
        ui.label(egui::RichText::new(t("notice.align_title")).size(12.5).strong());
        if let Some(c) = segmented(ui, &[(&t("notice.align_page"), true), (&t("notice.align_margins"), true), (&t("notice.align_selection"), true)], to) {
            to = c;
        }
        let kinds = [(Edge::Left, "notice.align_left"), (Edge::CentreH, "notice.align_centre_h"), (Edge::Right, "notice.align_right"), (Edge::Top, "notice.align_top"), (Edge::CentreV, "notice.align_centre_v"), (Edge::Bottom, "notice.align_bottom")];
        let mut align_edge: Option<Edge> = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let bw = (ui.available_width() - 5.0 * 4.0) / 6.0;
            for (edge, tip) in kinds {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(bw, 32.0), egui::Sense::click());
                ui.painter().rect_filled(rect, 6.0, if resp.hovered() { widgets::LINE } else { widgets::FIELD });
                align_icon(ui.painter(), rect, edge, widgets::TEXT);
                if resp.on_hover_text(t(tip)).clicked() {
                    align_edge = Some(edge);
                }
            }
        });
        if let Some(edge) = align_edge {
            let mut rects: Vec<Rect> = sel.iter().map(|&b| notice.custom[i].blocks[b].rect).collect();
            let on = [AlignTo::Page, AlignTo::Margins, AlignTo::Selection][to.min(2)];
            let area = place::area(on, page, notice.layout.margin_mm, &rects);
            place::align(&mut rects, edge, area);
            for (&b, r) in sel.iter().zip(rects) {
                notice.custom[i].blocks[b].rect = r;
            }
            act.changed = true;
        }
        ui.separator();
        // distribution
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(t("notice.distribute_title")).size(12.5).strong());
            if sel.len() >= 3 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(dim(ta("notice.distribute_count", &[&sel.len().to_string()]))));
            }
        });
        let can = sel.len() >= 3;
        let mut spread: Option<(bool, Option<f32>)> = None;
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 6.0) / 2.0;
            if ui.add_enabled(can, egui::Button::new(t("notice.distribute_h")).min_size(egui::vec2(half, 28.0))).clicked() {
                spread = Some((true, None));
            }
            if ui.add_enabled(can, egui::Button::new(t("notice.distribute_v")).min_size(egui::vec2(half, 28.0))).clicked() {
                spread = Some((false, None));
            }
        });
        ui.horizontal(|ui| {
            number(ui, &mut gap_mm, &t("notice.distribute_gap"), "mm", 130.0, 0.2, 0.0..=200.0);
            if ui.add_enabled(sel.len() >= 2, egui::Button::new(t("notice.distribute_equal")).min_size(egui::vec2(ui.available_width(), 26.0))).clicked() {
                spread = Some((true, Some(gap_mm)));
            }
        });
        if !can {
            ui.label(dim(t("notice.distribute_hint")));
        }
        if let Some((horizontal, gap)) = spread {
            let mut rects: Vec<Rect> = sel.iter().map(|&b| notice.custom[i].blocks[b].rect).collect();
            let g = gap.map(|mm| place::from_mm(mm, if horizontal { page[0] } else { page[1] }));
            if place::distribute(&mut rects, horizontal, g).is_some() {
                for (&b, r) in sel.iter().zip(rects) {
                    notice.custom[i].blocks[b].rect = r;
                }
                act.changed = true;
            }
        }
        ui.separator();
        // the layout grid: the block's columns, and the blocks shared out over the grid
        let grid = place::Grid::new(page, notice.layout.margin_mm, notice.layout.grid_columns, notice.layout.gutter_mm);
        if let Some((a, b)) = grid.columns_of(notice.custom[i].blocks[k].rect) {
            ui.horizontal(|ui| {
                ui.label(dim(t("notice.grid_span")));
                let (mut from, mut to_col) = (a as u32 + 1, b as u32 + 1);
                let n = grid.cols.len() as u32;
                let c1 = ui.add(egui::DragValue::new(&mut from).range(1..=n).prefix(format!("{} ", t("notice.grid_from")))).changed();
                let c2 = ui.add(egui::DragValue::new(&mut to_col).range(1..=n).prefix(format!("{} ", t("notice.grid_to")))).changed();
                if c1 || c2 {
                    let r = notice.custom[i].blocks[k].rect;
                    notice.custom[i].blocks[k].rect = grid.span(r, from as usize - 1, to_col as usize - 1);
                    act.changed = true;
                }
            });
        }
        if ui.add_enabled(sel.len() >= 2 && grid.cols.len() >= sel.len(), egui::Button::new(ta("notice.grid_fill", &[&sel.len().to_string()])).min_size(egui::vec2(ui.available_width(), 28.0))).clicked() {
            let mut rects: Vec<Rect> = sel.iter().map(|&b| notice.custom[i].blocks[b].rect).collect();
            grid.fill(&mut rects);
            for (&b, r) in sel.iter().zip(rects) {
                notice.custom[i].blocks[b].rect = r;
            }
            act.changed = true;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 6.0) / 2.0;
            if ui.add(egui::Button::new(t("notice.place_centre")).min_size(egui::vec2(half, 28.0))).clicked() {
                let rects: Vec<Rect> = sel.iter().map(|&b| notice.custom[i].blocks[b].rect).collect();
                if let Some(b) = place::bounds(&rects) {
                    let c = place::centred(b);
                    for &id in &sel {
                        let r = &mut notice.custom[i].blocks[id].rect;
                        r[0] += c[0] - b[0];
                        r[1] += c[1] - b[1];
                    }
                    act.changed = true;
                }
            }
            if ui.add(egui::Button::new(t("notice.place_fill")).min_size(egui::vec2(half, 28.0))).clicked() {
                notice.custom[i].blocks[k].rect = place::fill_margins(page, notice.layout.margin_mm);
                act.changed = true;
            }
        });
    });
    ctx.data_mut(|d| {
        d.insert_temp(unit_id, unit);
        d.insert_temp(to_id, to);
        d.insert_temp(lock_id, lock);
        d.insert_temp(gap_id, gap_mm);
    });
    ui.add_space(8.0);
    page_card(ui, notice, act);
}

/// The page settings every page of the notice shares: the margins and the printing safe zone.
fn page_card(ui: &mut egui::Ui, notice: &mut Notice, act: &mut Actions) {
    widgets::card(ui, &t("notice.guides_title"), |ui| {
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 8.0) / 2.0;
            let (mut m, mut s) = (notice.layout.margin_mm, notice.layout.safe_mm);
            if number(ui, &mut m, &t("notice.guides_margin"), "mm", half, 0.1, 0.0..=40.0) {
                notice.layout.margin_mm = m;
                act.changed = true;
            }
            if number(ui, &mut s, &t("notice.guides_safe"), "mm", half, 0.1, 0.0..=20.0) {
                notice.layout.safe_mm = s;
                act.changed = true;
            }
        });
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 8.0) / 2.0;
            let (mut cols, mut gutter) = (notice.layout.grid_columns as f32, notice.layout.gutter_mm);
            if number(ui, &mut cols, &t("notice.guides_columns"), "", half, 0.1, 1.0..=24.0) {
                notice.layout.grid_columns = cols.round().max(1.0) as u32;
                act.changed = true;
            }
            if number(ui, &mut gutter, &t("notice.guides_gutter"), "mm", half, 0.1, 0.0..=20.0) {
                notice.layout.gutter_mm = gutter;
                act.changed = true;
            }
        });
        ui.label(dim(t("notice.guides_hint")));
    });
}

/// The framing of a picture in its block: where the subject sits and how large, the shooting camera untouched.
pub(super) fn crop_card(ui: &mut egui::Ui, notice: &mut Notice, i: usize, k: usize, act: &mut Actions) {
    let ctx = ui.ctx().clone();
    let mode_id = egui::Id::NULL.with(("notice_crop_mode", notice.custom[i].id));
    let mut mode: bool = ctx.data(|d| d.get_temp(mode_id)).unwrap_or(false);
    widgets::card(ui, &t("notice.crop_title"), |ui| {
        let crop = &mut notice.custom[i].blocks[k].crop;
        let half = (ui.available_width() - 8.0) / 3.0 - 2.0;
        let (mut dx, mut dy, mut zoom) = (crop.dx * 100.0, crop.dy * 100.0, crop.zoom);
        ui.horizontal(|ui| {
            if number(ui, &mut dx, "X", "%", half, 0.2, -300.0..=300.0) {
                crop.dx = dx / 100.0;
                act.changed = true;
            }
            if number(ui, &mut dy, "Y", "%", half, 0.2, -300.0..=300.0) {
                crop.dy = dy / 100.0;
                act.changed = true;
            }
            let (lo, hi) = tessera_stage::BlockCrop::ZOOM_RANGE;
            if ui.add_sized([half, 26.0], egui::DragValue::new(&mut zoom).speed(0.01).prefix(format!("{}  ", t("notice.crop_zoom"))).suffix(" ×").fixed_decimals(2).range(lo..=hi)).changed() {
                crop.zoom = zoom;
                act.changed = true;
            }
        });
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 6.0) / 2.0;
            if ui.add_enabled(!crop.is_default(), egui::Button::new(t("notice.crop_recentre")).min_size(egui::vec2(half, 28.0))).clicked() {
                *crop = tessera_stage::BlockCrop::default();
                act.changed = true;
            }
            let label = egui::RichText::new(t("notice.crop_mode")).color(if mode { egui::Color32::from_rgb(0x1A, 0x1A, 0x1F) } else { widgets::TEXT });
            let button = egui::Button::new(label).fill(if mode { ACCENT } else { widgets::FIELD }).min_size(egui::vec2(half, 28.0));
            if ui.add(button).clicked() {
                mode = !mode;
            }
        });
        ui.label(dim(t("notice.crop_locked")));
    });
    ctx.data_mut(|d| d.insert_temp(mode_id, mode));
}

/// True while the framing mode of this page's picture block is on.
pub(super) fn crop_mode(ctx: &egui::Context, page: u32) -> bool {
    ctx.data(|d| d.get_temp(egui::Id::NULL.with(("notice_crop_mode", page)))).unwrap_or(false)
}

pub(super) fn set_crop_mode(ctx: &egui::Context, page: u32, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with(("notice_crop_mode", page)), on));
}

/// The small window of placement aids, opened from a button at the corner of the page.
pub(super) fn aids_window(ui: &mut egui::Ui, area: egui::Rect) {
    let ctx = ui.ctx().clone();
    let open_id = egui::Id::NULL.with("notice_place_aids_open");
    let mut open: bool = ctx.data(|d| d.get_temp(open_id)).unwrap_or(false);
    let mut a = aids(&ctx);
    let button = egui::Rect::from_min_size(egui::pos2(area.right() - 118.0, area.top() + 8.0), egui::vec2(110.0, 26.0));
    let resp = ui.interact(button, open_id.with("button"), egui::Sense::click());
    let painter = ui.painter();
    painter.rect_filled(button, 7.0, if open || resp.hovered() { widgets::LINE } else { egui::Color32::from_black_alpha(150) });
    painter.text(button.center(), egui::Align2::CENTER_CENTER, t("notice.aids_button"), egui::FontId::proportional(12.0), widgets::TEXT);
    if resp.clicked() {
        open = !open;
    }
    if open {
        egui::Area::new(open_id.with("area")).order(egui::Order::Foreground).fixed_pos(egui::pos2(button.right() - 230.0, button.bottom() + 6.0)).show(&ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(214.0);
                ui.label(egui::RichText::new(t("notice.aids_title")).strong());
                ui.checkbox(&mut a.margins, t("notice.aids_margins"));
                ui.checkbox(&mut a.safe, t("notice.aids_safe"));
                ui.checkbox(&mut a.magnets, t("notice.aids_magnets"));
                ui.checkbox(&mut a.columns, t("notice.aids_columns"));
                ui.checkbox(&mut a.grid, t("notice.aids_grid"));
                ui.label(dim(t("notice.aids_hint")));
            });
        });
    }
    ctx.data_mut(|d| {
        d.insert_temp(open_id, open);
        d.insert_temp(aids_id(), a);
    });
}
