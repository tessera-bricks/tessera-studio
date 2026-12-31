//! The pages the author lays out: the list's drag and drop, the inspector's cards, the handles drawn on the page,
//! and the pictures of the picture blocks (a camera, a composition or a view of a step), which the build only places.

use super::*;
use super::lang_ui;
use super::place;
use super::place_ui;
use tessera_stage::{Block, BlockArrow, BlockBackground, BlockKind, BlockLook, LookStyle, BlockShape, CustomPage, CustomPlace, ImageSource, TextBlock};

/// Where a dropped page goes among the custom pages that have the same place.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Order {
    Before(usize),
    After(usize),
    Last,
}

/// The place right after the page `p` of the plan.
fn after_page(map: &PageMap, p: usize, notice: &Notice) -> (CustomPlace, Order) {
    match &map.pages[p] {
        PageKind::Cover => (CustomPlace::AfterCover, Order::Last),
        PageKind::Contents => (CustomPlace::AfterContents, Order::Last),
        PageKind::ChapterOpener { first_step, .. } => (CustomPlace::AfterOpener(*first_step), Order::Last),
        PageKind::Steps(s) => (CustomPlace::AfterStep(s.last().copied().unwrap_or(1)), Order::Last),
        PageKind::Attach { step, .. } => (CustomPlace::AfterStep(*step), Order::Last),
        PageKind::PartsList(_) | PageKind::Credits => (CustomPlace::End, Order::Last),
        PageKind::Custom(j) => (notice.custom[*j].place, Order::After(*j)),
    }
}

/// The place a page dropped just before the row `t` of the list takes.
pub(super) fn place_before(rows: &[Row], t: usize, map: &PageMap, chapters: &[Chapter], notice: &Notice) -> (CustomPlace, Order) {
    let after_previous = || -> (CustomPlace, Order) {
        match t.checked_sub(1).map(|k| rows[k]) {
            None => (CustomPlace::Start, Order::Last),
            Some(Row::Chapter(c)) => (CustomPlace::BeforeChapter(chapters[c].first_step), Order::Last),
            Some(Row::Parts) => (CustomPlace::BeforeParts, Order::Last),
            Some(Row::Page(p)) => after_page(map, p, notice),
            Some(Row::Step(s)) => (CustomPlace::AfterStep(s), Order::Last),
        }
    };
    match rows.get(t).copied() {
        None => (CustomPlace::End, Order::Last),
        Some(Row::Chapter(c)) => (CustomPlace::BeforeChapter(chapters[c].first_step), Order::Last),
        Some(Row::Parts) => (CustomPlace::BeforeParts, Order::Last),
        Some(Row::Step(_)) => after_previous(),
        Some(Row::Page(p)) => match &map.pages[p] {
            PageKind::Cover => (CustomPlace::Start, Order::Last),
            PageKind::Contents => (CustomPlace::AfterCover, Order::Last),
            PageKind::ChapterOpener { first_step, .. } => (CustomPlace::BeforeChapter(*first_step), Order::Last),
            PageKind::PartsList(_) => (CustomPlace::BeforeParts, Order::Last),
            PageKind::Credits => (CustomPlace::End, Order::Last),
            PageKind::Custom(j) => (notice.custom[*j].place, Order::Before(*j)),
            PageKind::Steps(_) | PageKind::Attach { .. } => after_previous(),
        },
    }
}

/// Moves the custom page `idx` to `place`, among the others of that place as `order` says. Gives its new index.
pub(super) fn move_page(notice: &mut Notice, idx: usize, place: CustomPlace, order: Order) -> usize {
    if idx >= notice.custom.len() {
        return idx;
    }
    let mut page = notice.custom.remove(idx);
    page.place = place;
    let shift = |j: usize| if j > idx { j - 1 } else { j };
    let at = match order {
        Order::Before(j) => shift(j),
        Order::After(j) => shift(j) + 1,
        Order::Last => notice.custom.len(),
    };
    let at = at.min(notice.custom.len());
    notice.custom.insert(at, page);
    at
}

fn sel_id(page: u32) -> egui::Id {
    egui::Id::NULL.with(("custom_block", page))
}

/// The blocks chosen, the one last picked at the end (the inspector speaks of it; the others move and align with it).
pub(super) fn selected_blocks(ctx: &egui::Context, page: &CustomPage) -> Vec<usize> {
    let s: Vec<usize> = ctx.data(|d| d.get_temp(sel_id(page.id))).unwrap_or_default();
    let mut out: Vec<usize> = Vec::new();
    for i in s {
        if i < page.blocks.len() && !out.contains(&i) {
            out.push(i);
        }
    }
    out
}

pub(super) fn selected_block(ctx: &egui::Context, page: &CustomPage) -> Option<usize> {
    selected_blocks(ctx, page).last().copied()
}

pub(super) fn select_blocks(ctx: &egui::Context, page: u32, blocks: Vec<usize>) {
    ctx.data_mut(|d| d.insert_temp(sel_id(page), blocks));
}

pub(super) fn select_block(ctx: &egui::Context, page: u32, block: Option<usize>) {
    select_blocks(ctx, page, block.into_iter().collect());
}

fn rgb_of(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

fn of_rgb(c: [u8; 3]) -> u32 {
    (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32
}

/// The inspector of a custom page: its name, its blocks and the block chosen.
pub(super) fn custom_inspector(ui: &mut egui::Ui, v: &View, notice: &mut Notice, i: usize, act: &mut Actions) {
    let ctx = ui.ctx().clone();
    let dim = |t: String| egui::RichText::new(t).size(12.0).color(MUTED);
    widgets::card(ui, &t("notice.custom_page"), |ui| {
        ui.label(dim(t("notice.custom_name")));
        let page = &mut notice.custom[i];
        if ui.add(egui::TextEdit::singleline(&mut page.name).desired_width(f32::INFINITY)).changed() {
            act.changed = true;
        }
        act.changed |= switch_row(ui, &t("notice.custom_in_contents"), &mut page.in_contents);
        ui.add_space(4.0);
        if widgets::secondary_button(ui, &t("notice.custom_delete"), 276.0) {
            act.delete_custom = Some(i);
        }
    });
    ui.add_space(8.0);
    let sel = selected_block(&ctx, &notice.custom[i]);
    let sel_all = selected_blocks(&ctx, &notice.custom[i]);
    widgets::card(ui, &t("notice.custom_blocks"), |ui| {
        ui.horizontal(|ui| {
            if widgets::secondary_button(ui, &t("notice.custom_add_image"), 130.0) {
                let source = v.shots.first().map(|(id, _, _)| ImageSource::Shot(id.clone())).unwrap_or(ImageSource::Step { step: 1, orientation: None });
                let k = notice.custom[i].add(BlockKind::Image(source), [0.07, 0.1, 0.86, 0.4]);
                select_block(&ctx, notice.custom[i].id, Some(k));
                act.changed = true;
            }
            if widgets::secondary_button(ui, &t("notice.custom_add_text"), 130.0) {
                let mut text = TextBlock::default();
                text.text.insert(LANGUAGES[notice_lang()].0.to_string(), t("notice.custom_text_default"));
                let k = notice.custom[i].add(BlockKind::Text(text), [0.12, 0.55, 0.5, 0.2]);
                select_block(&ctx, notice.custom[i].id, Some(k));
                act.changed = true;
            }
        });
        ui.add_space(4.0);
        // the front block first; a row is dragged to another place to change the stacking
        let n = notice.custom[i].blocks.len();
        let mut rows: Vec<(usize, egui::Rect)> = Vec::new();
        for k in (0..n).rev() {
            let (icon, label) = match &notice.custom[i].blocks[k].kind {
                BlockKind::Image(ImageSource::Shot(id)) => {
                    let comp = v.shots.iter().any(|(s, _, c)| s == id && *c);
                    (if comp { Icon::Composition } else { Icon::Camera }, v.shots.iter().find(|(s, _, _)| s == id).map_or(t("notice.custom_no_shot"), |(_, n, _)| n.clone()))
                }
                BlockKind::Image(ImageSource::Step { step, .. }) => (Icon::Image, ta("notice.custom_step_n", &[&step.to_string()])),
                BlockKind::Text(tb) => (Icon::Text, tessera_stage::plain_text(tb.words(LANGUAGES[notice_lang()].0)).chars().take(26).collect::<String>()),
            };
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), egui::Sense::click_and_drag());
            let on = sel_all.contains(&k);
            ui.painter().rect_filled(rect, 6.0, if on { egui::Color32::from_rgb(0x3A, 0x2E, 0x10) } else if resp.hovered() { widgets::LINE } else { widgets::FIELD });
            if on {
                ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
            }
            // the grip
            for dy in [-4.0, 0.0, 4.0] {
                for dx in [-2.0, 2.0] {
                    ui.painter().circle_filled(egui::pos2(rect.left() + 10.0 + dx, rect.center().y + dy), 1.0, MUTED);
                }
            }
            draw_icon(ui.painter(), icon, egui::Rect::from_center_size(egui::pos2(rect.left() + 32.0, rect.center().y), egui::vec2(16.0, 16.0)), if on { ACCENT } else { widgets::TEXT });
            ui.painter().text(egui::pos2(rect.left() + 48.0, rect.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(12.0), widgets::TEXT);
            resp.dnd_set_drag_payload(k);
            if resp.clicked() {
                if ui.input(|i| i.modifiers.command || i.modifiers.shift) {
                    let mut now = selected_blocks(&ctx, &notice.custom[i]);
                    if let Some(at) = now.iter().position(|&b| b == k) {
                        now.remove(at);
                    } else {
                        now.push(k);
                    }
                    select_blocks(&ctx, notice.custom[i].id, now);
                } else {
                    select_block(&ctx, notice.custom[i].id, Some(k));
                }
            }
            rows.push((k, rect));
        }
        if let Some(held) = egui::DragAndDrop::payload::<usize>(&ctx) {
            if let Some(pointer) = ctx.pointer_hover_pos() {
                if let Some((k, r)) = rows.iter().find(|(_, r)| r.y_range().contains(pointer.y)).copied() {
                    // rows run front to back, top to bottom
                    let above = pointer.y < r.center().y;
                    let y = if above { r.top() - 1.0 } else { r.bottom() + 1.0 };
                    ui.painter().line_segment([egui::pos2(r.left(), y), egui::pos2(r.right(), y)], egui::Stroke::new(2.0, ACCENT));
                    if ui.input(|i| i.pointer.any_released()) {
                        // above the row: in front of it
                        let mut to = if above { k + 1 } else { k };
                        if *held < to {
                            to -= 1;
                        }
                        if to != *held {
                            let now = notice.custom[i].move_block(*held, to);
                            select_block(&ctx, notice.custom[i].id, Some(now));
                            act.changed = true;
                        }
                    }
                }
            }
        }
        if notice.custom[i].blocks.is_empty() {
            ui.label(dim(t("notice.custom_empty")));
        } else {
            ui.label(dim(t("notice.select_hint")));
        }
        // Cmd/Ctrl + A chooses every block of the page
        if ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A)) {
            select_blocks(&ctx, notice.custom[i].id, (0..notice.custom[i].blocks.len()).collect());
        }
    });
    if let Some(k) = sel {
        ui.add_space(8.0);
        place_ui::placement_card(ui, notice, i, act);
        if notice.custom[i].blocks[k].is_image() {
            ui.add_space(8.0);
            place_ui::crop_card(ui, notice, i, k, act);
        }
        ui.add_space(8.0);
        block_card(ui, v, notice, i, k, act);
    }
}

fn block_card(ui: &mut egui::Ui, v: &View, notice: &mut Notice, i: usize, k: usize, act: &mut Actions) {
    let ctx = ui.ctx().clone();
    let dim = |t: String| egui::RichText::new(t).size(12.0).color(MUTED);
    let page_id = notice.custom[i].id;
    let title = if notice.custom[i].blocks[k].is_image() { t("notice.custom_block_image") } else { t("notice.custom_block_text") };
    widgets::card(ui, &title, |ui| {
        let n = notice.custom[i].blocks.len();
        match &mut notice.custom[i].blocks[k].kind {
            BlockKind::Image(source) => {
                let is_shot = matches!(source, ImageSource::Shot(_));
                ui.label(dim(t("notice.custom_source")));
                if let Some(c) = segmented(ui, &[(&t("notice.custom_src_shot"), true), (&t("notice.custom_src_step"), true)], if is_shot { 0 } else { 1 }) {
                    *source = if c == 0 {
                        ImageSource::Shot(v.shots.first().map(|(id, _, _)| id.clone()).unwrap_or_default())
                    } else {
                        ImageSource::Step { step: v.infos.len().max(1) as u32, orientation: None }
                    };
                    act.changed = true;
                }
                match source {
                    ImageSource::Shot(id) => {
                        ui.label(dim(t("notice.custom_shot")));
                        for (sid, name, comp) in v.shots {
                            let on = sid == id;
                            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), egui::Sense::click());
                            ui.painter().rect_filled(rect, 6.0, if on { egui::Color32::from_rgb(0x3A, 0x2E, 0x10) } else if resp.hovered() { widgets::LINE } else { widgets::FIELD });
                            if on {
                                ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
                            }
                            draw_icon(ui.painter(), if *comp { Icon::Composition } else { Icon::Camera }, egui::Rect::from_center_size(egui::pos2(rect.left() + 16.0, rect.center().y), egui::vec2(16.0, 16.0)), if on { ACCENT } else { widgets::TEXT });
                            ui.painter().text(egui::pos2(rect.left() + 32.0, rect.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(12.0), widgets::TEXT);
                            if resp.clicked() {
                                *id = sid.clone();
                                act.changed = true;
                            }
                        }
                        if v.shots.is_empty() {
                            ui.label(dim(t("notice.custom_no_shots")));
                        }
                    }
                    ImageSource::Step { step, orientation } => {
                        ui.label(dim(t("notice.custom_step")));
                        let mut s = *step;
                        if ui.add(egui::DragValue::new(&mut s).range(1..=v.infos.len().max(1) as u32)).changed() {
                            *step = s;
                            act.changed = true;
                        }
                        let mut own = orientation.is_some();
                        if switch_row(ui, &t("notice.custom_own_view"), &mut own) {
                            *orientation = own.then_some(Orientation::DEFAULT);
                            act.changed = true;
                        }
                        ui.label(dim(ta("notice.custom_turn_hint", &[alt_name(ui)])));
                        if let Some(o) = orientation {
                            let (mut yaw, mut pitch) = (o.yaw.to_degrees(), o.pitch.to_degrees());
                            ui.horizontal(|ui| {
                                ui.label(dim(t("notice.yaw")));
                                let a = ui.add(egui::DragValue::new(&mut yaw).speed(1.0).suffix("°").range(-180.0..=180.0)).changed();
                                ui.label(dim(t("notice.pitch")));
                                let b = ui.add(egui::DragValue::new(&mut pitch).speed(1.0).suffix("°").range(-89.0..=89.0)).changed();
                                if a || b {
                                    *o = Orientation { yaw: yaw.to_radians(), pitch: pitch.to_radians() };
                                    act.changed = true;
                                }
                            });
                        }
                    }
                }
            }
            BlockKind::Text(tb) => {
                let id = egui::Id::NULL.with("custom_text_lang");
                let mut lang = ui.data_mut(|d| *d.get_temp_mut_or(id, notice_lang())).min(LANGUAGES.len() - 1);
                ui.label(dim(t("notice.custom_words")));
                if LANGUAGES.len() > 1 {
                    let names: Vec<String> = LANGUAGES.iter().map(|l| l.0.to_uppercase()).collect();
                    let chips: Vec<(&str, bool)> = names.iter().map(|n| (n.as_str(), true)).collect();
                    if let Some(c) = segmented(ui, &chips, lang) {
                        lang = c;
                        ui.data_mut(|d| d.insert_temp(id, c));
                    }
                }
                let code = LANGUAGES[lang].0;
                let mut words = tb.text.get(code).cloned().unwrap_or_default();
                let flagged = lang_ui::is_missing(&tb.text, code);
                if flagged {
                    ui.label(egui::RichText::new(ta("notice.missing_here", &[&code.to_uppercase()])).size(11.5).color(lang_ui::MISSING));
                }
                if lang_ui::flag_missing(ui, flagged, |ui| rich_editor(ui, egui::Id::NULL.with(("custom_words", page_id, k, lang)), &mut words)) {
                    if words.is_empty() { tb.text.remove(code); } else { tb.text.insert(code.to_string(), words); }
                    act.changed = true;
                }
                ui.label(dim(t("notice.custom_size")));
                let r = ui.add(egui::Slider::new(&mut tb.size, 0.01..=0.12).show_value(false));
                act.changed |= r.changed();
                act.live |= r.dragged();
                ui.horizontal(|ui| {
                    let mut ink = rgb_of(tb.ink);
                    ui.label(dim(t("notice.custom_ink")));
                    if ui.color_edit_button_srgb(&mut ink).changed() {
                        tb.ink = of_rgb(ink);
                        act.changed = true;
                    }
                    let mut filled = tb.fill.is_some();
                    if ui.checkbox(&mut filled, t("notice.custom_fill")).changed() {
                        tb.fill = filled.then_some(0xFFB300);
                        act.changed = true;
                    }
                    if let Some(f) = &mut tb.fill {
                        let mut c = rgb_of(*f);
                        if ui.color_edit_button_srgb(&mut c).changed() {
                            *f = of_rgb(c);
                            act.changed = true;
                        }
                    }
                });
                if tb.fill.is_some() {
                    let mut pct = tb.fill_alpha as f32 / 255.0 * 100.0;
                    let r = ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix(" %").text(t("notice.custom_opacity")));
                    if r.changed() {
                        tb.fill_alpha = (pct / 100.0 * 255.0).round() as u8;
                        act.changed = true;
                    }
                    act.live |= r.dragged();
                }
                if let Some(a) = segmented(ui, &[(&t("notice.custom_left"), true), (&t("notice.custom_centre"), true), (&t("notice.custom_right"), true)], tb.align as usize) {
                    tb.align = a as u8;
                    act.changed = true;
                }
                if let Some(a) = segmented(ui, &[(&t("notice.custom_top"), true), (&t("notice.custom_middle"), true), (&t("notice.custom_bottom"), true)], tb.valign as usize) {
                    tb.valign = a as u8;
                    act.changed = true;
                }
            }
        }
        // how the model is drawn
        if notice.custom[i].blocks[k].is_image() {
            let block = &mut notice.custom[i].blocks[k];
            let is_shot = matches!(block.kind, BlockKind::Image(ImageSource::Shot(_)));
            ui.add_space(4.0);
            ui.label(dim(t("notice.custom_look")));
            let cur = match block.look.style {
                LookStyle::Color => 0,
                LookStyle::Clay => 1,
                LookStyle::Wireframe => 2,
            };
            if let Some(c) = segmented(ui, &[(&t("notice.custom_look_color"), true), (&t("notice.custom_look_clay"), true), (&t("notice.custom_look_wire"), true)], cur) {
                block.look.style = [LookStyle::Color, LookStyle::Clay, LookStyle::Wireframe][c];
                act.changed = true;
            }
            act.changed |= switch_row(ui, &t("notice.custom_look_edges"), &mut block.look.edges);
            if is_shot {
                act.changed |= switch_row(ui, &t("notice.custom_look_decor"), &mut block.look.decor);
            }
            // a backdrop of its own where there is no staging
            if !is_shot || !block.look.decor {
                ui.label(dim(t("notice.custom_bg")));
                let cur = match block.look.background {
                    BlockBackground::Auto => 0,
                    BlockBackground::Color(_) => 1,
                    BlockBackground::Transparent => 2,
                };
                if let Some(c) = segmented(ui, &[(&t("notice.custom_bg_auto"), true), (&t("notice.custom_bg_color"), true), (&t("notice.custom_bg_clear"), true)], cur) {
                    block.look.background = match c {
                        0 => BlockBackground::Auto,
                        1 => BlockBackground::Color(if let BlockBackground::Color(c) = block.look.background { c } else { 0xFFFFFF }),
                        _ => BlockBackground::Transparent,
                    };
                    act.changed = true;
                }
                if let BlockBackground::Color(c) = &mut block.look.background {
                    let mut rgb = rgb_of(*c);
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        *c = of_rgb(rgb);
                        act.changed = true;
                    }
                    let mut pct = block.look.background_alpha as f32 / 255.0 * 100.0;
                    let r = ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix(" %").text(t("notice.custom_opacity")));
                    if r.changed() {
                        block.look.background_alpha = (pct / 100.0 * 255.0).round() as u8;
                        act.changed = true;
                    }
                    act.live |= r.dragged();
                }
            }
        }
        // the outline
        let block = &mut notice.custom[i].blocks[k];
        ui.add_space(4.0);
        ui.label(dim(t("notice.custom_shape")));
        let current = match block.shape {
            BlockShape::Rect { .. } => 0,
            BlockShape::Ellipse => 1,
            BlockShape::Polygon(_) => 2,
        };
        if let Some(c) = segmented(ui, &[(&t("notice.custom_rect"), true), (&t("notice.custom_ellipse"), true), (&t("notice.custom_polygon"), true)], current) {
            block.shape = match c {
                0 => BlockShape::default(),
                1 => BlockShape::Ellipse,
                _ => BlockShape::new_polygon(),
            };
            act.changed = true;
        }
        match &mut block.shape {
            BlockShape::Rect { radius } => {
                if ui.add(egui::Slider::new(radius, 0.0..=0.5).show_value(false)).on_hover_text(t("notice.custom_radius")).changed() {
                    act.changed = true;
                }
            }
            BlockShape::Polygon(points) => {
                ui.horizontal(|ui| {
                    if widgets::secondary_button(ui, &t("notice.custom_add_point"), 130.0) && points.len() >= 2 {
                        // a point in the middle of the longest side
                        let n = points.len();
                        let (mut at, mut best) = (0, -1.0f32);
                        for a in 0..n {
                            let (p, q) = (points[a], points[(a + 1) % n]);
                            let d = (p[0] - q[0]).hypot(p[1] - q[1]);
                            if d > best {
                                (at, best) = (a, d);
                            }
                        }
                        let (p, q) = (points[at], points[(at + 1) % n]);
                        points.insert(at + 1, [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]);
                        act.changed = true;
                    }
                    if widgets::secondary_button(ui, &t("notice.custom_remove_point"), 130.0) && points.len() > 3 {
                        points.pop();
                        act.changed = true;
                    }
                });
            }
            BlockShape::Ellipse => {}
        }
        // the outline
        ui.add_space(4.0);
        let mut has_outline = block.outline.is_some();
        if switch_row(ui, &t("notice.custom_outline"), &mut has_outline) {
            block.outline = has_outline.then(tessera_stage::BlockOutline::default);
            act.changed = true;
        }
        if let Some(o) = &mut block.outline {
            ui.horizontal(|ui| {
                let mut c = rgb_of(o.color);
                if ui.color_edit_button_srgb(&mut c).changed() {
                    o.color = of_rgb(c);
                    act.changed = true;
                }
                if ui.add(egui::Slider::new(&mut o.width, 1.0..=30.0).show_value(false)).on_hover_text(t("notice.custom_outline_width")).changed() {
                    act.changed = true;
                }
            });
        }
        // the arrow
        ui.add_space(4.0);
        let mut has_arrow = block.arrow.is_some();
        if switch_row(ui, &t("notice.custom_arrow"), &mut has_arrow) {
            block.arrow = has_arrow.then(|| {
                let [x, y, w, h] = block.rect;
                BlockArrow { to: [(x + w / 2.0 + 0.2).min(0.95), (y + h + 0.1).min(0.95)], dashed: false, bend: 0.25 }
            });
            act.changed = true;
        }
        if let Some(a) = &mut block.arrow {
            if let Some(c) = segmented(ui, &[(&t("notice.custom_solid"), true), (&t("notice.custom_dashed"), true)], a.dashed as usize) {
                a.dashed = c == 1;
                act.changed = true;
            }
            ui.label(dim(t("notice.custom_bend")));
            if ui.add(egui::Slider::new(&mut a.bend, -0.8..=0.8).show_value(false)).changed() {
                act.changed = true;
            }
            ui.label(dim(t("notice.custom_arrow_hint")));
        }
        // the stacking
        ui.add_space(6.0);
        ui.label(dim(t("notice.custom_order")));
        ui.horizontal_wrapped(|ui| {
            let moves: [(&str, bool, usize); 4] = [("notice.custom_front", k + 1 < n, n.saturating_sub(1)), ("notice.custom_forward", k + 1 < n, k + 1), ("notice.custom_backward", k > 0, k.saturating_sub(1)), ("notice.custom_back", k > 0, 0)];
            for (key, enabled, to) in moves {
                if ui.add_enabled(enabled, egui::Button::new(egui::RichText::new(t(key)).size(11.5))).clicked() {
                    let now = notice.custom[i].move_block(k, to);
                    select_block(&ctx, page_id, Some(now));
                    act.changed = true;
                }
            }
        });
        if widgets::secondary_button(ui, &t("notice.custom_delete_block"), 276.0) {
            notice.custom[i].blocks.remove(k);
            select_block(&ctx, page_id, None);
            act.changed = true;
        }
    });
}

/// What a drag on the page holds.
#[derive(Clone, Copy, PartialEq)]
enum Grab {
    Move,
    /// The subject of a picture block moved inside the block (framing mode).
    Crop,
    /// A rectangle drawn on the empty page to choose the blocks it touches.
    Marquee,
    /// The view of a step picture is turned (Alt + drag).
    Turn,
}

/// Where a drag began: the pointer, and the rectangles it holds at that moment.
#[derive(Clone)]
struct DragStart {
    pointer: egui::Pos2,
    rects: Vec<(usize, place::Rect)>,
}

/// The guides the magnets drew during the current drag, and the pointer to put a bubble at.
#[derive(Clone, Default)]
struct Drawn {
    guides: Vec<place::Guide>,
    bubble: Option<(egui::Pos2, String)>,
}

const PINK: egui::Color32 = egui::Color32::from_rgb(0xFF, 0x4D, 0xA6);
const SAFE_BLUE: egui::Color32 = egui::Color32::from_rgb(0x3A, 0x8D, 0xDE);
const MARGIN_RED: egui::Color32 = egui::Color32::from_rgb(0xE0, 0x45, 0x7B);

/// The margins, the safe zone and the grid, drawn over the page.
fn draw_aids(painter: &egui::Painter, r: egui::Rect, notice: &Notice, aids: place_ui::Aids, grid: &place::Grid) {
    let page = place_ui::page_mm(notice);
    let (kx, ky) = (r.width() / page[0], r.height() / page[1]);
    if aids.columns {
        let band = SAFE_BLUE.gamma_multiply(0.10);
        let line = egui::Stroke::new(1.0, SAFE_BLUE.gamma_multiply(0.22));
        for c in &grid.cols {
            let (x0, x1) = (r.left() + c[0] * r.width(), r.left() + c[1] * r.width());
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(x0, r.top()), egui::pos2(x1, r.bottom())), 0.0, band);
        }
        for w in &grid.rows {
            for y in w {
                let y = r.top() + y * r.height();
                painter.line_segment([egui::pos2(r.left(), y), egui::pos2(r.right(), y)], line);
            }
        }
    }
    if aids.grid {
        let faint = egui::Stroke::new(1.0, egui::Color32::from_black_alpha(26));
        let mut x = place_ui::GRID_MM;
        while x < page[0] {
            painter.line_segment([egui::pos2(r.left() + x * kx, r.top()), egui::pos2(r.left() + x * kx, r.bottom())], faint);
            x += place_ui::GRID_MM;
        }
        let mut y = place_ui::GRID_MM;
        while y < page[1] {
            painter.line_segment([egui::pos2(r.left(), r.top() + y * ky), egui::pos2(r.right(), r.top() + y * ky)], faint);
            y += place_ui::GRID_MM;
        }
    }
    let s = notice.layout.safe_mm.max(0.0);
    if aids.safe && s > 0.0 {
        let tint = SAFE_BLUE.gamma_multiply(0.16);
        let (sx, sy) = (s * kx, s * ky);
        painter.rect_filled(egui::Rect::from_min_max(r.min, egui::pos2(r.right(), r.top() + sy)), 0.0, tint);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(r.left(), r.bottom() - sy), r.max), 0.0, tint);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(r.left(), r.top() + sy), egui::pos2(r.left() + sx, r.bottom() - sy)), 0.0, tint);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(r.right() - sx, r.top() + sy), egui::pos2(r.right(), r.bottom() - sy)), 0.0, tint);
    }
    let m = notice.layout.margin_mm.max(0.0);
    if aids.margins && m > 0.0 {
        let inner = egui::Rect::from_min_max(egui::pos2(r.left() + m * kx, r.top() + m * ky), egui::pos2(r.right() - m * kx, r.bottom() - m * ky));
        let corners = [inner.left_top(), inner.right_top(), inner.right_bottom(), inner.left_bottom(), inner.left_top()];
        painter.extend(egui::Shape::dashed_line(&corners, egui::Stroke::new(1.0, MARGIN_RED), 5.0, 4.0));
    }
}

/// The guides of the last magnets, over the page.
fn draw_guides(painter: &egui::Painter, r: egui::Rect, drawn: &Drawn) {
    let stroke = egui::Stroke::new(1.2, PINK);
    for g in &drawn.guides {
        match g {
            place::Guide::Line { vertical, at, .. } => {
                let (a, b) = if *vertical {
                    let x = r.left() + at * r.width();
                    (egui::pos2(x, r.top()), egui::pos2(x, r.bottom()))
                } else {
                    let y = r.top() + at * r.height();
                    (egui::pos2(r.left(), y), egui::pos2(r.right(), y))
                };
                painter.line_segment([a, b], stroke);
            }
            place::Guide::Gap { vertical, from, to, cross, mm } => {
                // `vertical` says the gap runs down the page (the blocks are above one another)
                let (p, q, tick, text_at) = if *vertical {
                    let x = r.left() + cross * r.width();
                    let (y0, y1) = (r.top() + from * r.height(), r.top() + to * r.height());
                    (egui::pos2(x, y0), egui::pos2(x, y1), egui::vec2(5.0, 0.0), egui::pos2(x + 8.0, (y0 + y1) / 2.0))
                } else {
                    let y = r.top() + cross * r.height();
                    let (x0, x1) = (r.left() + from * r.width(), r.left() + to * r.width());
                    (egui::pos2(x0, y), egui::pos2(x1, y), egui::vec2(0.0, 5.0), egui::pos2((x0 + x1) / 2.0, y + 14.0))
                };
                painter.line_segment([p, q], stroke);
                painter.line_segment([p - tick, p + tick], stroke);
                painter.line_segment([q - tick, q + tick], stroke);
                painter.text(text_at, if *vertical { egui::Align2::LEFT_CENTER } else { egui::Align2::CENTER_CENTER }, format!("{:.0} mm", mm), egui::FontId::proportional(11.0), PINK);
            }
        }
    }
    if let Some((at, text)) = &drawn.bubble {
        let galley = painter.layout_no_wrap(text.clone(), egui::FontId::proportional(11.5), widgets::TEXT);
        let rect = egui::Rect::from_min_size(*at + egui::vec2(14.0, -34.0), galley.size() + egui::vec2(16.0, 10.0));
        painter.rect_filled(rect, 7.0, egui::Color32::from_rgb(0x10, 0x11, 0x16));
        painter.rect_stroke(rect, 7.0, egui::Stroke::new(1.0, egui::Color32::from_white_alpha(40)), egui::StrokeKind::Inside);
        painter.galley(rect.min + egui::vec2(8.0, 5.0), galley, widgets::TEXT);
    }
}

/// While a block is being framed, its last picture is moved and scaled on screen to show the new framing at once; the
/// picture drawn for it replaces this a moment later (the scene past the old frame is only there then).
fn preview_crops(ctx: &egui::Context, painter: &egui::Painter, r: egui::Rect, notice: &Notice, i: usize, pics: &HashMap<(u32, u32), (u64, tessera_render::Picture)>, crops: &HashMap<(u32, u32), tessera_stage::BlockCrop>) {
    let page = &notice.custom[i];
    for b in page.blocks.iter().filter(|b| b.is_image()) {
        let (Some((_, pic)), Some(shown)) = (pics.get(&(page.id, b.id)), crops.get(&(page.id, b.id))) else { continue };
        if *shown == b.crop || pic.w == 0 || pic.h == 0 {
            continue;
        }
        let tex_id = egui::Id::NULL.with(("crop_preview", page.id, b.id));
        let bits = [shown.dx.to_bits(), shown.dy.to_bits(), shown.zoom.to_bits(), pic.w, pic.h];
        let cached: Option<([u32; 5], egui::TextureHandle)> = ctx.data(|d| d.get_temp(tex_id));
        let tex = match cached {
            Some((k, t)) if k == bits => t,
            _ => {
                let image = egui::ColorImage::from_rgba_unmultiplied([pic.w as usize, pic.h as usize], &pic.px);
                let t = ctx.load_texture(format!("crop_preview_{}_{}", page.id, b.id), image, egui::TextureOptions::LINEAR);
                ctx.data_mut(|d| d.insert_temp(tex_id, (bits, t.clone())));
                t
            }
        };
        let block = egui::Rect::from_min_max(egui::pos2(r.left() + b.rect[0] * r.width(), r.top() + b.rect[1] * r.height()), egui::pos2(r.left() + (b.rect[0] + b.rect[2]) * r.width(), r.top() + (b.rect[1] + b.rect[3]) * r.height()));
        // where the picture drawn with `shown` falls with the framing now asked: scaled about the middle by the ratio of the zooms and moved
        let k = b.crop.zoom / shown.zoom.max(1e-3);
        let a = |now: f32, was: f32| 0.5 + now + k * (-0.5 - was);
        let (u0, v0) = (a(b.crop.dx, shown.dx), a(b.crop.dy, shown.dy));
        let dest = egui::Rect::from_min_size(egui::pos2(block.left() + u0 * block.width(), block.top() + v0 * block.height()), egui::vec2(k * block.width(), k * block.height()));
        let clipped = painter.with_clip_rect(block.intersect(painter.clip_rect()));
        clipped.rect_filled(block, 0.0, egui::Color32::from_rgb(0xF2, 0xF2, 0xF4));
        clipped.image(tex.id(), dest, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    }
}

fn is_step(block: &Block) -> bool {
    matches!(block.kind, BlockKind::Image(ImageSource::Step { .. }))
}

/// The name of the Alt key, as this system writes it.
fn alt_name(ui: &egui::Ui) -> &'static str {
    if !cfg!(target_os = "macos") {
        "Alt"
    } else if ui.fonts_mut(|f| f.has_glyph(&egui::FontId::proportional(11.0), '⌥')) {
        "⌥"
    } else {
        "Option"
    }
}

/// `from` turned by a drag of (`dx`, `dy`) pixels, the yaw kept between -180 and 180 degrees like the panel's field.
fn turned(from: Orientation, dx: f32, dy: f32) -> Orientation {
    let mut o = from.dragged(dx as f64, dy as f64);
    if o.yaw > std::f64::consts::PI {
        o.yaw -= std::f64::consts::TAU;
    }
    o
}

/// The handles and the mouse work on a custom page shown at `r` (the page's rectangle on screen).
pub(super) fn custom_overlay(ui: &mut egui::Ui, painter: &egui::Painter, r: egui::Rect, area: egui::Rect, notice: &mut Notice, i: usize, pics: &HashMap<(u32, u32), (u64, tessera_render::Picture)>, crops: &HashMap<(u32, u32), tessera_stage::BlockCrop>, act: &mut Actions) {
    let ctx = ui.ctx().clone();
    let page_id = notice.custom[i].id;
    let to_page = |p: egui::Pos2| ((p.x - r.min.x) / r.width(), (p.y - r.min.y) / r.height());
    let to_screen = |x: f32, y: f32| egui::pos2(r.min.x + x * r.width(), r.min.y + y * r.height());
    let grab_id = ui.scope_id().with(("custom_grab", page_id));
    let start_id = ui.scope_id().with(("custom_start", page_id));
    let aids = place_ui::aids(&ctx);
    let page_mm = place_ui::page_mm(notice);
    let grid = place::Grid::new(page_mm, notice.layout.margin_mm, notice.layout.grid_columns, notice.layout.gutter_mm);
    let (col_edges, row_edges) = if aids.columns { (grid.col_edges(), grid.row_edges()) } else { (Vec::new(), Vec::new()) };
    let targets = place::Targets { page: true, margins: aids.margins.then(|| place::margin_rect(page_mm, notice.layout.margin_mm)), cols: &col_edges, rows: &row_edges };
    let near = [6.0 / r.width(), 6.0 / r.height()];
    let (shift, command, alt) = ui.input(|i| (i.modifiers.shift, i.modifiers.command, i.modifiers.alt));
    // Cmd/Ctrl or Shift + click adds a block to the selection or takes it out
    let multi = command || shift;
    draw_aids(painter, r, notice, aids, &grid);
    preview_crops(&ctx, painter, r, notice, i, pics, crops);
    // the text blocks that have no words in the language shown get a red dashed outline
    let shown = LANGUAGES[notice_lang()].0;
    for b in &notice.custom[i].blocks {
        if let BlockKind::Text(tb) = &b.kind {
            if lang_ui::is_missing(&tb.text, shown) {
                let rc = egui::Rect::from_min_max(to_screen(b.rect[0], b.rect[1]), to_screen(b.rect[0] + b.rect[2], b.rect[1] + b.rect[3]));
                let c = [rc.left_top(), rc.right_top(), rc.right_bottom(), rc.left_bottom(), rc.left_top()];
                painter.extend(egui::Shape::dashed_line(&c, egui::Stroke::new(2.0, lang_ui::MISSING), 7.0, 4.0));
            }
        }
    }
    let mut sel = selected_blocks(&ctx, &notice.custom[i]);
    let framing = place_ui::crop_mode(&ctx, page_id) && sel.last().is_some_and(|&k| notice.custom[i].blocks[k].is_image());
    // the page itself: a click picks a block, a drag moves the ones chosen (or, framing, the picture inside the block)
    let body = ui.interact(r.intersect(area), ui.scope_id().with(("custom_body", page_id)), egui::Sense::click_and_drag());
    if body.drag_started_by(egui::PointerButton::Primary) || body.clicked() {
        if let Some(p) = body.interact_pointer_pos() {
            let (x, y) = to_page(p);
            let hit = notice.custom[i].block_at(x, y);
            let started = body.drag_started_by(egui::PointerButton::Primary);
            // Alt + drag on a step picture turns its view, framing or not
            let turn = hit.filter(|&h| started && alt && matches!(notice.custom[i].blocks[h].kind, BlockKind::Image(ImageSource::Step { .. })));
            if let Some(h) = turn {
                if framing && sel.last() != Some(&h) {
                    place_ui::set_crop_mode(&ctx, page_id, false);
                }
                sel = vec![h];
                ctx.data_mut(|d| d.insert_temp(grab_id, Grab::Turn));
            } else if framing {
                // framing: the block chosen keeps the picture; a click elsewhere leaves the mode
                if hit == sel.last().copied() && started {
                    ctx.data_mut(|d| d.insert_temp(grab_id, Grab::Crop));
                } else if hit != sel.last().copied() {
                    place_ui::set_crop_mode(&ctx, page_id, false);
                    sel = hit.into_iter().collect();
                }
            } else {
                match hit {
                    Some(h) if multi => {
                        if !started {
                            if let Some(at) = sel.iter().position(|&b| b == h) {
                                sel.remove(at);
                            } else {
                                sel.push(h);
                            }
                        } else if !sel.contains(&h) {
                            sel.push(h);
                        }
                    }
                    // a drag on a block already chosen moves them all; a plain click chooses that one
                    Some(h) if started && sel.contains(&h) => {
                        sel.retain(|&b| b != h);
                        sel.push(h);
                    }
                    Some(h) => sel = vec![h],
                    None if !multi => sel.clear(),
                    None => {}
                }
                if started && sel.last().is_some_and(|&k| hit == Some(k)) {
                    ctx.data_mut(|d| {
                        d.insert_temp(grab_id, Grab::Move);
                        d.insert_temp(start_id, DragStart { pointer: p, rects: sel.iter().map(|&b| (b, notice.custom[i].blocks[b].rect)).collect() });
                    });
                }
            }
            // a drag that begins on empty paper draws a rectangle that chooses the blocks it touches
            if started && turn.is_none() && hit.is_none() && !framing {
                ctx.data_mut(|d| {
                    d.insert_temp(grab_id, Grab::Marquee);
                    d.insert_temp(start_id, DragStart { pointer: p, rects: if multi { sel.iter().map(|&b| (b, notice.custom[i].blocks[b].rect)).collect() } else { Vec::new() } });
                });
            }
            select_blocks(&ctx, page_id, sel.clone());
        }
    }
    if ctx.data(|d| d.get_temp::<Grab>(grab_id)) == Some(Grab::Marquee) {
        let start: Option<DragStart> = ctx.data(|d| d.get_temp(start_id));
        if let (Some(start), Some(ptr)) = (start, body.interact_pointer_pos()) {
            let band = egui::Rect::from_two_pos(start.pointer, ptr);
            let accent = egui::Color32::from_rgb(0xFF, 0xB3, 0x00);
            painter.rect_filled(band, 0.0, accent.gamma_multiply(0.12));
            painter.rect_stroke(band, 0.0, egui::Stroke::new(1.0, accent), egui::StrokeKind::Inside);
            let mut hits: Vec<usize> = start.rects.iter().map(|(b, _)| *b).collect();
            for (n, b) in notice.custom[i].blocks.iter().enumerate() {
                let rc = egui::Rect::from_min_max(to_screen(b.rect[0], b.rect[1]), to_screen(b.rect[0] + b.rect[2], b.rect[1] + b.rect[3]));
                if rc.intersects(band) && !hits.contains(&n) {
                    hits.push(n);
                }
            }
            select_blocks(&ctx, page_id, hits.clone());
            sel = hits;
        }
        if body.drag_stopped() {
            ctx.data_mut(|d| {
                d.remove::<Grab>(grab_id);
                d.remove::<DragStart>(start_id);
            });
        }
    }
    place_ui::aids_window(ui, area);
    // the keyboard: delete takes the blocks away; Escape leaves the framing mode
    if framing && ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        place_ui::set_crop_mode(&ctx, page_id, false);
    }
    if !sel.is_empty() && ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)) {
        let mut gone = sel.clone();
        gone.sort_unstable_by(|a, b| b.cmp(a));
        for k in gone {
            notice.custom[i].blocks.remove(k);
        }
        select_block(&ctx, page_id, None);
        act.changed = true;
        return;
    }
    let Some(&k) = sel.last() else { return };
    let rect_of = |b: &Block| egui::Rect::from_min_max(to_screen(b.rect[0], b.rect[1]), to_screen(b.rect[0] + b.rect[2], b.rect[1] + b.rect[3]));
    let accent = egui::Color32::from_rgb(0xFF, 0xB3, 0x00);
    let grab: Option<Grab> = ctx.data(|d| d.get_temp(grab_id));
    let mut drawn: Drawn = Drawn::default();
    if body.dragged_by(egui::PointerButton::Primary) && grab == Some(Grab::Move) {
        let start: Option<DragStart> = ctx.data(|d| d.get_temp(start_id));
        if let (Some(start), Some(ptr)) = (start, body.interact_pointer_pos()) {
            let total = [(ptr.x - start.pointer.x) / r.width(), (ptr.y - start.pointer.y) / r.height()];
            let primary = start.rects.iter().find(|(b, _)| *b == k).map(|(_, rc)| *rc).unwrap_or(notice.custom[i].blocks[k].rect);
            let raw = [primary[0] + total[0], primary[1] + total[1], primary[2], primary[3]];
            let others: Vec<place::Rect> = notice.custom[i].blocks.iter().enumerate().filter(|(b, _)| !sel.contains(b)).map(|(_, bl)| bl.rect).collect();
            let (mut delta, guides) = if aids.magnets && !shift { place::snap_move(raw, &others, targets, near, page_mm) } else { ([0.0; 2], Vec::new()) };
            if aids.grid && !shift {
                // the grid takes the axes the magnets left alone
                for ax in 0..2 {
                    let caught = guides.iter().any(|g| match g {
                        place::Guide::Line { vertical, .. } => *vertical == (ax == 0),
                        place::Guide::Gap { vertical, .. } => *vertical == (ax == 1),
                    });
                    if !caught {
                        let step = place_ui::GRID_MM / page_mm[ax];
                        delta[ax] = (raw[ax] / step).round() * step - raw[ax];
                    }
                }
            }
            drawn.guides = guides;
            for (b, rc) in &start.rects {
                let size = (rc[2], rc[3]);
                let blk = &mut notice.custom[i].blocks[*b];
                blk.rect[0] = (rc[0] + total[0] + delta[0]).clamp(-size.0 * 0.8, 1.0 - size.0 * 0.2);
                blk.rect[1] = (rc[1] + total[1] + delta[1]).clamp(-size.1 * 0.8, 1.0 - size.1 * 0.2);
            }
            let now = notice.custom[i].blocks[k].rect;
            drawn.bubble = Some((ptr, format!("X {:.1} %  ·  Y {:.1} %", now[0] * 100.0, now[1] * 100.0)));
        }
    }
    if body.dragged_by(egui::PointerButton::Primary) && grab == Some(Grab::Crop) {
        let d = body.drag_delta();
        let rc = notice.custom[i].blocks[k].rect;
        let crop = &mut notice.custom[i].blocks[k].crop;
        crop.dx += d.x / (r.width() * rc[2]);
        crop.dy += d.y / (r.height() * rc[3]);
    }
    if body.dragged_by(egui::PointerButton::Primary) && grab == Some(Grab::Turn) {
        let d = body.drag_delta();
        if let BlockKind::Image(ImageSource::Step { step, orientation }) = notice.custom[i].blocks[k].kind.clone() {
            let shown = orientation.or(notice.spec(step).orientation).unwrap_or(Orientation::DEFAULT);
            let o = turned(shown, d.x, d.y);
            if d != egui::Vec2::ZERO {
                notice.custom[i].blocks[k].kind = BlockKind::Image(ImageSource::Step { step, orientation: Some(o) });
                act.redraw = true;
            }
            act.live = true;
            if let Some(p) = body.interact_pointer_pos() {
                let now = if d != egui::Vec2::ZERO { o } else { shown };
                let angle = |key: &str, rad: f64| format!("{} {:.0}°", t(key), rad.to_degrees());
                drawn.bubble = Some((p, format!("{}  ·  {}", angle("notice.yaw", now.yaw), angle("notice.pitch", now.pitch))));
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
    }
    if body.drag_stopped() && grab.is_some() {
        ctx.data_mut(|d| {
            d.remove::<Grab>(grab_id);
            d.remove::<DragStart>(start_id);
        });
        act.changed = true;
    }
    let block = notice.custom[i].blocks[k].clone();
    let screen = rect_of(&block);
    if framing {
        // the wheel magnifies the subject inside the block
        if body.hovered() && ui.input(|i| screen.contains(i.pointer.hover_pos().unwrap_or(egui::Pos2::ZERO))) {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0.0 {
                let (lo, hi) = tessera_stage::BlockCrop::ZOOM_RANGE;
                let crop = &mut notice.custom[i].blocks[k].crop;
                crop.zoom = (crop.zoom * (wheel * 0.003).exp()).clamp(lo, hi);
                act.changed = true;
            }
        }
        painter.rect_stroke(screen, 2.0, egui::Stroke::new(2.5, accent), egui::StrokeKind::Outside);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        let words = if is_step(&block) { ta("notice.crop_hint_turn", &[alt_name(ui)]) } else { t("notice.crop_hint") };
        let label = painter.layout_no_wrap(words, egui::FontId::proportional(11.0), widgets::TEXT);
        let pill = egui::Rect::from_min_size(egui::pos2(screen.left() + 8.0, screen.bottom() - 30.0), label.size() + egui::vec2(16.0, 10.0));
        painter.rect_filled(pill, 6.0, egui::Color32::from_rgba_unmultiplied(0x10, 0x11, 0x16, 0xE0));
        painter.galley(pill.min + egui::vec2(8.0, 5.0), label, widgets::TEXT);
        return;
    }
    // say that the view can be turned, while the step picture is chosen and no gesture is going on
    if is_step(&block) && sel.len() == 1 && grab.is_none() {
        let label = painter.layout_no_wrap(ta("notice.turn_block_hint", &[alt_name(ui)]), egui::FontId::proportional(11.0), widgets::TEXT);
        let size = label.size() + egui::vec2(16.0, 10.0);
        let pill = egui::Rect::from_center_size(egui::pos2(screen.center().x, screen.bottom() + 10.0 + size.y / 2.0), size);
        painter.rect_filled(pill, 6.0, egui::Color32::from_rgba_unmultiplied(0x10, 0x11, 0x16, 0xE0));
        painter.galley(pill.min + egui::vec2(8.0, 5.0), label, widgets::TEXT);
    }
    // the other blocks chosen, lighter
    for &b in sel.iter().filter(|&&b| b != k) {
        painter.rect_stroke(rect_of(&notice.custom[i].blocks[b]), 2.0, egui::Stroke::new(1.5, accent.gamma_multiply(0.7)), egui::StrokeKind::Outside);
    }
    painter.rect_stroke(screen, 2.0, egui::Stroke::new(1.5, accent), egui::StrokeKind::Outside);
    // eight handles resize: the corners and the middle of the sides
    let handles = [(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (0.0, 0.5), (1.0, 0.5), (0.0, 1.0), (0.5, 1.0), (1.0, 1.0)];
    let resize_id = ui.scope_id().with(("custom_resize", page_id));
    for (c, &(hx, hy)) in handles.iter().enumerate() {
        let pos = egui::pos2(screen.left() + hx * screen.width(), screen.top() + hy * screen.height());
        let hit = egui::Rect::from_center_size(pos, egui::vec2(14.0, 14.0));
        let resp = ui.interact(hit, ui.scope_id().with(("custom_corner", page_id, c)), egui::Sense::drag());
        painter.rect_filled(egui::Rect::from_center_size(pos, egui::vec2(9.0, 9.0)), 2.0, accent);
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(match (hx, hy) {
                (0.5, _) => egui::CursorIcon::ResizeVertical,
                (_, 0.5) => egui::CursorIcon::ResizeHorizontal,
                (x, y) if x == y => egui::CursorIcon::ResizeNwSe,
                _ => egui::CursorIcon::ResizeNeSw,
            });
        }
        if resp.drag_started() {
            if let Some(p) = resp.interact_pointer_pos() {
                ctx.data_mut(|d| d.insert_temp(resize_id, DragStart { pointer: p, rects: vec![(k, notice.custom[i].blocks[k].rect)] }));
            }
        }
        if resp.dragged() {
            let start: Option<DragStart> = ctx.data(|d| d.get_temp(resize_id));
            if let (Some(start), Some(ptr)) = (start, resp.interact_pointer_pos()) {
                let r0 = start.rects[0].1;
                let (dx, dy) = ((ptr.x - start.pointer.x) / r.width(), (ptr.y - start.pointer.y) / r.height());
                let (left, right, top, bottom) = (hx == 0.0, hx == 1.0, hy == 0.0, hy == 1.0);
                let [mut x0, mut y0, mut x1, mut y1] = [r0[0], r0[1], r0[0] + r0[2], r0[1] + r0[3]];
                if left {
                    x0 += dx;
                    if alt {
                        x1 -= dx;
                    }
                }
                if right {
                    x1 += dx;
                    if alt {
                        x0 -= dx;
                    }
                }
                if top {
                    y0 += dy;
                    if alt {
                        y1 -= dy;
                    }
                }
                if bottom {
                    y1 += dy;
                    if alt {
                        y0 -= dy;
                    }
                }
                let mut next = [x0, y0, x1 - x0, y1 - y0];
                let moving = [left || (alt && right), top || (alt && bottom), right || (alt && left), bottom || (alt && top)];
                if aids.magnets && !shift {
                    let others: Vec<place::Rect> = notice.custom[i].blocks.iter().enumerate().filter(|(b, _)| *b != k).map(|(_, bl)| bl.rect).collect();
                    let (snapped, guides) = place::snap_resize(next, moving, &others, targets, near);
                    next = snapped;
                    drawn.guides = guides;
                }
                let min = 0.03;
                if next[2] >= min && next[3] >= min {
                    notice.custom[i].blocks[k].rect = next;
                }
                drawn.bubble = Some((ptr, format!("L {:.1} %  ·  H {:.1} %", next[2] * 100.0, next[3] * 100.0)));
            }
        }
        if resp.drag_stopped() {
            ctx.data_mut(|d| d.remove::<DragStart>(resize_id));
            act.changed = true;
        }
    }
    draw_guides(painter, r, &drawn);
    // the points of a polygon
    if let BlockShape::Polygon(points) = &block.shape {
        for (n, p) in points.iter().enumerate() {
            let pos = egui::pos2(screen.left() + p[0] * screen.width(), screen.top() + p[1] * screen.height());
            let resp = ui.interact(egui::Rect::from_center_size(pos, egui::vec2(14.0, 14.0)), ui.scope_id().with(("custom_point", page_id, n)), egui::Sense::drag());
            painter.circle_filled(pos, 5.0, egui::Color32::WHITE);
            painter.circle_stroke(pos, 5.0, egui::Stroke::new(1.5, accent));
            if resp.dragged() {
                let d = resp.drag_delta();
                if let BlockShape::Polygon(pts) = &mut notice.custom[i].blocks[k].shape {
                    pts[n][0] = (pts[n][0] + d.x / screen.width()).clamp(-0.2, 1.2);
                    pts[n][1] = (pts[n][1] + d.y / screen.height()).clamp(-0.2, 1.2);
                }
            }
            if resp.drag_stopped() {
                act.changed = true;
            }
        }
    }
    // the tip of the arrow
    if let Some(a) = &block.arrow {
        let tip = to_screen(a.to[0], a.to[1]);
        let resp = ui.interact(egui::Rect::from_center_size(tip, egui::vec2(18.0, 18.0)), ui.scope_id().with(("custom_tip", page_id)), egui::Sense::drag());
        painter.circle_stroke(tip, 8.0, egui::Stroke::new(1.5, accent));
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if resp.dragged() {
            let d = resp.drag_delta();
            if let Some(a) = &mut notice.custom[i].blocks[k].arrow {
                a.to = [(a.to[0] + d.x / r.width()).clamp(0.0, 1.0), (a.to[1] + d.y / r.height()).clamp(0.0, 1.0)];
            }
        }
        if resp.drag_stopped() {
            act.changed = true;
        }
    }
}

/// A picture block drawn and on its way back from the GPU.
pub(super) struct PendingBlock {
    key: u64,
    size: (u32, u32),
    pending: tessera_render::PendingPicture,
    /// A transparent background is drawn twice, on black and on white, and told apart (see [`matte`]).
    second: Option<tessera_render::PendingPicture>,
    /// The framing it is drawn with.
    crop: tessera_stage::BlockCrop,
    /// What the browser has got so far (it cannot wait for both).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    first_px: Option<Vec<u8>>,
    /// A colour and its opacity to put behind the picture.
    backdrop: Option<([u8; 3], u8)>,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    second_px: Option<Vec<u8>>,
}

/// `px` (RGBA, see-through where nothing is drawn) with a colour of the given opacity behind it.
fn under(mut px: Vec<u8>, backdrop: Option<([u8; 3], u8)>) -> Vec<u8> {
    let Some((rgb, alpha)) = backdrop else { return px };
    let a_bg = alpha as f32 / 255.0;
    for p in px.chunks_exact_mut(4) {
        let a = p[3] as f32 / 255.0;
        let out = a + a_bg * (1.0 - a);
        if out <= 0.0 {
            continue;
        }
        for k in 0..3 {
            p[k] = ((p[k] as f32 * a + rgb[k] as f32 * a_bg * (1.0 - a)) / out).round().clamp(0.0, 255.0) as u8;
        }
        p[3] = (out * 255.0).round() as u8;
    }
    px
}

/// The picture of something drawn on black (`black`) and on white (`white`), with the see-through parts made
/// transparent: where the two differ the model does not cover. Both are RGBA of the same size.
pub(super) fn matte(black: &[u8], white: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(black.len());
    for (b, w) in black.chunks_exact(4).zip(white.chunks_exact(4)) {
        let gap = (0..3).map(|k| w[k] as f32 - b[k] as f32).sum::<f32>() / 3.0;
        let alpha = (1.0 - gap / 255.0).clamp(0.0, 1.0);
        if alpha < 1.0 / 255.0 {
            out.extend([0, 0, 0, 0]);
        } else {
            // drawn on black, a pixel is the colour times its cover
            out.extend([0, 1, 2].map(|k| (b[k] as f32 / alpha).round().clamp(0.0, 255.0) as u8));
            out.push((alpha * 255.0).round() as u8);
        }
    }
    out
}

impl NoticeMode {
    /// The pictures of the picture blocks of the custom pages, drawn now (or kept from last time when nothing they
    /// show changed): by (page id, block id).
    pub(super) fn custom_pictures(&mut self, win: &mut Win) -> HashMap<(u32, u32), tessera_render::Picture> {
        use std::hash::{Hash, Hasher};
        let mut out = HashMap::new();
        let [pw, ph] = self.notice.layout.size();
        let jobs: Vec<(u32, Block)> = self.notice.custom.iter().flat_map(|p| p.blocks.iter().filter(|b| b.is_image()).map(move |b| (p.id, b.clone()))).collect();
        for (page, b) in jobs {
            let BlockKind::Image(source) = &b.kind else { continue };
            let size = (((b.rect[2] * pw as f32) as u32).clamp(16, 1800), ((b.rect[3] * ph as f32) as u32).clamp(16, 1800));
            // what the picture depends on, to know whether it is still good
            let st = &win.ui.state;
            let mut h = std::collections::hash_map::DefaultHasher::new();
            size.hash(&mut h);
            (b.look.style as u8, b.look.edges, b.look.decor).hash(&mut h);
            (b.crop.dx.to_bits(), b.crop.dy.to_bits(), b.crop.zoom.to_bits()).hash(&mut h);
            b.look.background_alpha.hash(&mut h);
            match b.look.background {
                BlockBackground::Auto => 0u64,
                BlockBackground::Color(c) => 1 << 32 | c as u64,
                BlockBackground::Transparent => 2 << 32,
            }
            .hash(&mut h);
            match source {
                ImageSource::Shot(id) => {
                    id.hash(&mut h);
                    if let Some(c) = st.shots.cameras.iter().find(|c| c.id == *id) {
                        serde_json::to_string(c).unwrap_or_default().hash(&mut h);
                    }
                    if let Some(c) = st.stage.state.compositions.iter().find(|c| c.id == *id) {
                        serde_json::to_string(c).unwrap_or_default().hash(&mut h);
                        for cell in &c.cells {
                            if let tessera_stage::CameraSource::Shot(cid) = &cell.source {
                                if let Some(cam) = st.shots.cameras.iter().find(|c| c.id == *cid) {
                                    serde_json::to_string(cam).unwrap_or_default().hash(&mut h);
                                }
                            }
                        }
                    }
                    serde_json::to_string(&st.stage.state).unwrap_or_default().hash(&mut h);
                }
                ImageSource::Step { step, orientation } => {
                    step.hash(&mut h);
                    let o = orientation.or(self.notice.spec(*step).orientation).unwrap_or(Orientation::DEFAULT);
                    (o.yaw.to_bits(), o.pitch.to_bits()).hash(&mut h);
                }
            }
            let key = h.finish();
            if let Some((k, p)) = self.custom_cache.get(&(page, b.id)) {
                if *k == key {
                    out.insert((page, b.id), p.clone());
                    continue;
                }
            }
            // already on its way (the browser): the pages are built again when it arrives
            if self.custom_pending.get(&(page, b.id)).is_some_and(|p| p.key == key) {
                continue;
            }
            // a backdrop of its own only where there is no staging
            let plain = !matches!(source, ImageSource::Shot(_)) || !b.look.decor;
            let (first_bg, second_bg) = match if plain { b.look.background } else { BlockBackground::Auto } {
                BlockBackground::Auto => (None, None),
                // a colour that lets the page through is drawn like a transparent one, then put behind
                BlockBackground::Color(_) if b.look.background_alpha < 255 => (Some([0.0; 3]), Some([1.0; 3])),
                BlockBackground::Color(c) => (Some(BlockBackground::linear(c)), None),
                BlockBackground::Transparent => (Some([0.0; 3]), Some([1.0; 3])),
            };
            let backdrop = match (plain, b.look.background) {
                (true, BlockBackground::Color(c)) if b.look.background_alpha < 255 => Some((rgb_of(c), b.look.background_alpha)),
                _ => None,
            };
            let started = self.start_block(win, source, size, b.look, b.crop, first_bg).and_then(|first| {
                let second = match second_bg {
                    Some(bg) => Some(self.start_block(win, source, size, b.look, b.crop, Some(bg))?),
                    None => None,
                };
                Ok((first, second))
            });
            match started {
                Ok((pending, second)) => {
                    self.custom_pending.insert((page, b.id), PendingBlock { key, size, pending, second, crop: b.crop, first_px: None, second_px: None, backdrop });
                    // the desktop waits for it now; the browser cannot, `advance_custom` picks it up
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        self.advance_custom(win);
                        if let Some((k, p)) = self.custom_cache.get(&(page, b.id)) {
                            if *k == key {
                                out.insert((page, b.id), p.clone());
                            }
                        }
                    }
                }
                Err(e) => self.status = e,
            }
        }
        out
    }

    /// Takes the pictures that arrived (on the desktop: waits for them); the pages are built again with them.
    /// True while some are still on their way.
    pub(super) fn advance_custom(&mut self, win: &mut Win) -> bool {
        let ids: Vec<(u32, u32)> = self.custom_pending.keys().copied().collect();
        let mut arrived = false;
        for id in ids {
            #[cfg(not(target_arch = "wasm32"))]
            let result = {
                let job = self.custom_pending.remove(&id).expect("pending block");
                let device = win.renderer.device();
                let r = job.pending.wait(device).and_then(|a| match job.second {
                    Some(second) => second.wait(device).map(|b| matte(&a, &b)),
                    None => Ok(a),
                });
                (job.key, job.size, job.crop, r.map(|px| under(px, job.backdrop)))
            };
            #[cfg(target_arch = "wasm32")]
            let result = {
                let Some(job) = self.custom_pending.get_mut(&id) else { continue };
                let mut failed = None;
                if job.first_px.is_none() {
                    match job.pending.poll(win.renderer.device()) {
                        Some(Ok(px)) => job.first_px = Some(px),
                        Some(Err(e)) => failed = Some(e),
                        None => {}
                    }
                }
                if let (Some(second), None) = (&job.second, &job.second_px) {
                    match second.poll(win.renderer.device()) {
                        Some(Ok(px)) => job.second_px = Some(px),
                        Some(Err(e)) => failed = Some(e),
                        None => {}
                    }
                }
                let done = job.first_px.is_some() && (job.second.is_none() || job.second_px.is_some());
                if failed.is_none() && !done {
                    continue;
                }
                let job = self.custom_pending.remove(&id).expect("pending block");
                let r = match (failed, job.first_px, job.second_px) {
                    (Some(e), _, _) => Err(e),
                    (None, Some(a), Some(b)) => Ok(matte(&a, &b)),
                    (None, Some(a), None) => Ok(a),
                    _ => Err("the picture did not arrive".to_string()),
                };
                (job.key, job.size, job.crop, r.map(|px| under(px, job.backdrop)))
            };
            match result {
                (key, size, crop, Ok(px)) => {
                    self.custom_crop.insert(id, crop);
                    self.custom_cache.insert(id, (key, tessera_render::Picture { w: size.0, h: size.1, px }));
                    arrived = true;
                }
                (_, _, _, Err(e)) => self.status = e,
            }
        }
        #[cfg(target_arch = "wasm32")]
        if arrived {
            self.dirty_since = Some(Instant::now() - SETTLE);
        }
        let _ = arrived;
        !self.custom_pending.is_empty()
    }

    fn start_block(&mut self, win: &mut Win, source: &ImageSource, size: (u32, u32), look: BlockLook, crop: tessera_stage::BlockCrop, background: Option<[f64; 3]>) -> Result<tessera_render::PendingPicture, String> {
        let mut kept: Vec<_> = match source {
            ImageSource::Step { step, .. } => self.loaded.model.instances.iter().filter(|i| i.step <= *step).cloned().collect(),
            ImageSource::Shot(_) => self.loaded.model.instances.clone(),
        };
        if look.style == LookStyle::Clay {
            for i in &mut kept {
                i.color = tessera_render::direct_code(0xD9D5CC);
            }
        }
        let model = tessera_core::ModelData { groups: tessera_core::model::group_instances(&kept), instances: kept, ..self.loaded.model.clone() };
        let mut scene = win.renderer.build_scene(&mut self.loaded.builder, &self.loaded.colors, &model)?;
        scene.set_edges(look.edges);
        scene.set_faces(look.style != LookStyle::Wireframe);
        let (lo, hi) = scene.bounds().ok_or("the model has no geometry")?;
        let ctx = crate::stage_panel::stage_context(lo, hi);
        let mut view = tessera_render::Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
        let pending = match source {
            ImageSource::Step { step, orientation } => {
                let o = orientation.or(self.notice.spec(*step).orientation).unwrap_or(Orientation::DEFAULT);
                view.yaw = o.yaw as f32;
                view.pitch = o.pitch as f32;
                view.fit_to_points(scene.fit_points(), size.0 as f32 / size.1 as f32);
                view.window = crop.window();
                win.renderer.render_to_rgba_start(size, background.unwrap_or([1.0, 1.0, 1.0]), &[tessera_render::View { scene: &scene, camera: &view, rect: None, backdrop: None }])
            }
            ImageSource::Shot(id) => {
                let st = &win.ui.state;
                let plan = tessera_player::compose::picture_plan(&st.stage.state.compositions, &st.shots.cameras, id, None).ok_or("no such camera or composition")?;
                view.fit_to_points(scene.fit_points(), size.0 as f32 / size.1 as f32);
                let mut poses = tessera_player::compose::plan_poses(&plan, &st.shots.cameras, &view, &ctx);
                if let Some([cx, cy, sx, sy]) = crop.window() {
                    // the camera itself stays; its picture is moved and magnified inside the block, the scene goes on past its frame
                    for (cam, _) in &mut poses {
                        cam.window = Some(match cam.window {
                            Some([x, y, a, b]) => [x + cx * a, y + cy * b, a * sx, b * sy],
                            None => [cx, cy, sx, sy],
                        });
                    }
                }
                let backdrop = if look.decor { scene.backdrop() } else { None };
                win.renderer.set_stage(look.decor.then_some((&st.stage.state, &ctx)));
                let started = tessera_player::compose::start_plan(&mut win.renderer, &[&scene], backdrop, &plan, &poses, size, background.unwrap_or(crate::modes::view::BACKGROUND));
                win.renderer.set_stage(None);
                started
            }
        };
        Ok(pending)
    }
}

#[derive(Clone, Copy)]
enum Icon {
    Text,
    Image,
    Camera,
    Composition,
}

/// Small line icons, drawn (the default font has no such glyphs).
fn draw_icon(p: &egui::Painter, icon: Icon, r: egui::Rect, color: egui::Color32) {
    let st = egui::Stroke::new(1.4, color);
    let c = r.center();
    match icon {
        Icon::Text => {
            p.text(c, egui::Align2::CENTER_CENTER, "T", egui::FontId::proportional(15.0), color);
        }
        Icon::Image => {
            p.rect_stroke(r.shrink(1.0), 2.0, st, egui::StrokeKind::Inside);
            p.circle_filled(egui::pos2(r.left() + 5.5, r.top() + 5.5), 1.6, color);
            p.add(egui::Shape::line(vec![egui::pos2(r.left() + 2.0, r.bottom() - 3.0), egui::pos2(r.left() + 6.5, r.center().y + 1.0), egui::pos2(r.left() + 9.5, r.bottom() - 5.0), egui::pos2(r.right() - 2.0, r.bottom() - 3.0)], st));
        }
        Icon::Camera => {
            let body = egui::Rect::from_min_max(egui::pos2(r.left() + 0.5, r.top() + 4.0), egui::pos2(r.right() - 0.5, r.bottom() - 2.0));
            p.rect_stroke(body, 2.0, st, egui::StrokeKind::Inside);
            p.add(egui::Shape::line(vec![egui::pos2(r.left() + 4.0, r.top() + 4.0), egui::pos2(r.left() + 6.0, r.top() + 1.5), egui::pos2(r.right() - 6.0, r.top() + 1.5), egui::pos2(r.right() - 4.0, r.top() + 4.0)], st));
            p.circle_stroke(body.center(), 3.0, st);
        }
        Icon::Composition => {
            let h = r.shrink(1.0);
            let (mx, my) = (h.center().x, h.center().y);
            p.rect_stroke(egui::Rect::from_min_max(h.min, egui::pos2(mx - 1.0, my - 1.0)), 1.0, st, egui::StrokeKind::Inside);
            p.rect_stroke(egui::Rect::from_min_max(egui::pos2(mx + 1.0, h.top()), egui::pos2(h.right(), my - 1.0)), 1.0, st, egui::StrokeKind::Inside);
            p.rect_stroke(egui::Rect::from_min_max(egui::pos2(h.left(), my + 1.0), egui::pos2(h.right(), h.bottom())), 1.0, st, egui::StrokeKind::Inside);
        }
    }
}

/// A rich text being edited: the letters, and how each one looks. The marks (`[b]`…) only exist in what is kept.
struct RichBuf {
    text: String,
    looks: Vec<tessera_stage::Look>,
}

impl RichBuf {
    fn from_markup(src: &str) -> RichBuf {
        let mut b = RichBuf { text: String::new(), looks: Vec::new() };
        for span in tessera_stage::parse_rich(src) {
            for ch in span.text.chars() {
                b.text.push(ch);
                b.looks.push(span.look);
            }
        }
        b
    }

    /// The text with its marks, runs of the same look written once.
    fn to_markup(&self) -> String {
        let mut out = String::new();
        let chars: Vec<char> = self.text.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let look = self.looks[i];
            let mut j = i;
            while j < chars.len() && self.looks[j] == look {
                j += 1;
            }
            let (mut open, mut close) = (String::new(), String::new());
            if look.bold {
                open.push_str("[b]");
                close.insert_str(0, "[/b]");
            }
            if look.italic {
                open.push_str("[i]");
                close.insert_str(0, "[/i]");
            }
            if look.underline {
                open.push_str("[u]");
                close.insert_str(0, "[/u]");
            }
            if let Some(c) = look.color {
                open.push_str(&format!("[c={c:06X}]"));
                close.insert_str(0, "[/c]");
            }
            if (look.scale - 1.0).abs() > 1e-3 {
                open.push_str(&format!("[s={}]", (look.scale * 100.0).round() / 100.0));
                close.insert_str(0, "[/s]");
            }
            out.push_str(&open);
            out.extend(&chars[i..j]);
            out.push_str(&close);
            i = j;
        }
        out
    }

    fn change(&mut self, (a, b): (usize, usize), edit: impl Fn(&mut tessera_stage::Look)) {
        for look in self.looks.iter_mut().take(b).skip(a) {
            edit(look);
        }
    }

    fn all(&self, (a, b): (usize, usize), test: impl Fn(&tessera_stage::Look) -> bool) -> bool {
        b > a && self.looks.iter().take(b).skip(a).all(test)
    }
}

impl egui::TextBuffer for RichBuf {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        &self.text
    }

    fn insert_text(&mut self, text: &str, char_index: egui::text::CharIndex) -> usize {
        let char_index: usize = char_index.into();
        let at = self.text.char_indices().nth(char_index).map_or(self.text.len(), |(i, _)| i);
        self.text.insert_str(at, text);
        // what is typed looks like the letter before it
        let like = if char_index > 0 { self.looks.get(char_index - 1) } else { self.looks.first() }.copied().unwrap_or_default();
        let n = text.chars().count();
        for _ in 0..n {
            self.looks.insert(char_index.min(self.looks.len()), like);
        }
        n
    }

    fn delete_char_range(&mut self, range: std::ops::Range<egui::text::CharIndex>) {
        let range = usize::from(range.start)..usize::from(range.end);
        let byte = |n: usize| self.text.char_indices().nth(n).map_or(self.text.len(), |(i, _)| i);
        let (a, b) = (byte(range.start), byte(range.end));
        self.text.replace_range(a..b, "");
        let end = range.end.min(self.looks.len());
        if range.start < end {
            self.looks.drain(range.start..end);
        }
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<RichBuf>()
    }
}

/// A small rich-text field: a bar (bold, italic, underline, size, colour) over a text that shows the look of its letters.
/// The bar acts on the selection. What is kept is the text with its marks (`[b]…[/b]`), which the field never shows.
fn rich_editor(ui: &mut egui::Ui, id: egui::Id, words: &mut String) -> bool {
    let ctx = ui.ctx().clone();
    let mut buf = RichBuf::from_markup(words);
    let mut changed = false;
    let focused = ctx.memory(|m| m.has_focus(id));
    let range = egui::TextEdit::load_state(&ctx, id).and_then(|s| s.cursor.char_range()).map(|r| {
        let (p, q): (usize, usize) = (r.primary.index.into(), r.secondary.index.into());
        (p.min(q), p.max(q))
    });
    #[derive(Clone, Copy)]
    enum Do {
        Bold,
        Italic,
        Underline,
        Size(f32),
        Color(u32),
    }
    let mut apply: Option<Do> = None;
    if focused {
        for (key, what) in [(egui::Key::B, Do::Bold), (egui::Key::I, Do::Italic), (egui::Key::U, Do::Underline)] {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key)) {
                apply = Some(what);
            }
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(3.0, 4.0);
        let mut mark = |ui: &mut egui::Ui, text: egui::RichText, tip: String, what: Do| {
            if ui.add(egui::Button::new(text).min_size(egui::vec2(26.0, 24.0))).on_hover_text(tip).clicked() {
                apply = Some(what);
            }
        };
        mark(ui, egui::RichText::new("B").strong(), t("notice.rich_bold"), Do::Bold);
        mark(ui, egui::RichText::new("I").italics(), t("notice.rich_italic"), Do::Italic);
        mark(ui, egui::RichText::new("U").underline(), t("notice.rich_underline"), Do::Underline);
        ui.add_space(4.0);
        for (label, scale) in [("S", 0.7), ("M", 1.0), ("L", 1.5), ("XL", 2.0)] {
            if ui.add(egui::Button::new(egui::RichText::new(label).size(11.0)).min_size(egui::vec2(24.0, 24.0))).on_hover_text(ta("notice.rich_size", &[&format!("{scale}")])).clicked() {
                apply = Some(Do::Size(scale));
            }
        }
        ui.add_space(4.0);
        for c in [0x1A1A1F_u32, 0xFFFFFF, 0xD32F2F, 0xFFB300, 0x2E9E4F, 0x3A8DDE, 0x7E57C2] {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
            let [r, g, b] = rgb_of(c);
            ui.painter().rect_filled(rect, 4.0, egui::Color32::from_rgb(r, g, b));
            ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(1.0, MUTED), egui::StrokeKind::Inside);
            if resp.on_hover_text(t("notice.rich_color")).clicked() {
                apply = Some(Do::Color(c));
            }
        }
    });
    if let (Some(what), Some(sel)) = (apply, range) {
        match what {
            Do::Bold => {
                let on = !buf.all(sel, |l| l.bold);
                buf.change(sel, |l| l.bold = on);
            }
            Do::Italic => {
                let on = !buf.all(sel, |l| l.italic);
                buf.change(sel, |l| l.italic = on);
            }
            Do::Underline => {
                let on = !buf.all(sel, |l| l.underline);
                buf.change(sel, |l| l.underline = on);
            }
            Do::Size(s) => buf.change(sel, |l| l.scale = s),
            Do::Color(c) => buf.change(sel, |l| l.color = Some(c)),
        }
        changed = true;
    }
    // each letter in the look it will have
    let looks = buf.looks.clone();
    let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = wrap;
        let base = 13.0;
        let chars: Vec<char> = text.as_str().chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let l = looks.get(i).copied().unwrap_or_default();
            let mut j = i;
            while j < chars.len() && looks.get(j).copied().unwrap_or_default() == l {
                j += 1;
            }
            let color = l.color.map_or(widgets::TEXT, |c| {
                let [r, g, b] = rgb_of(c);
                egui::Color32::from_rgb(r, g, b)
            });
            let mut fmt = egui::TextFormat::simple(egui::FontId::proportional((base * l.scale.clamp(0.7, 2.0)).round()), color);
            fmt.italics = l.italic;
            if l.underline {
                fmt.underline = egui::Stroke::new(1.0, color);
            }
            if l.bold {
                // no bold face in the default font: a light band behind the letters stands for it
                fmt.background = egui::Color32::from_white_alpha(28);
            }
            job.append(&chars[i..j].iter().collect::<String>(), 0.0, fmt);
            i = j;
        }
        if job.sections.is_empty() {
            // an empty text still needs a row, or the field has no height to draw its caret with
            job.append("", 0.0, egui::TextFormat::simple(egui::FontId::proportional(base), widgets::TEXT));
        }
        ui.fonts_mut(|f| f.layout_job(job))
    };
    // a caret that shows on the dark field
    ui.visuals_mut().text_cursor.stroke = egui::Stroke::new(2.0, egui::Color32::from_rgb(0xFF, 0xB3, 0x00));
    let before = buf.text.clone();
    let out = egui::TextEdit::multiline(&mut buf).id(id).desired_rows(5).desired_width(f32::INFINITY).layouter(&mut layouter).show(ui);
    changed |= out.response.changed() || buf.text != before;
    if changed {
        *words = buf.to_markup();
    }
    changed
}

#[cfg(test)]
mod rich_tests {
    use super::*;
    use egui::text::CharIndex;
    use egui::TextBuffer;

    #[test]
    fn typing_and_deleting_keep_the_looks_with_their_letters() {
        let mut b = RichBuf::from_markup("a [b]bold[/b] z");
        assert_eq!(b.text, "a bold z");
        // typed inside the bold word: bold too
        b.insert_text("XX", CharIndex(4));
        assert_eq!(b.to_markup(), "a [b]boXXld[/b] z");
        // the bold word's letters are removed: no mark is left behind
        b.delete_char_range(CharIndex(2)..CharIndex(8));
        assert_eq!(b.to_markup(), "a  z");
        // a colour and a size round trip
        let c = RichBuf::from_markup("[c=D32F2F][s=1.5]hi[/s][/c]!");
        assert_eq!(c.to_markup(), "[c=D32F2F][s=1.5]hi[/s][/c]!");
    }
}

#[cfg(test)]
mod turn_tests {
    use super::{turned, Orientation};

    #[test]
    fn a_turned_view_keeps_its_yaw_in_the_range_of_the_field() {
        let back = Orientation { yaw: 3.1, pitch: 0.4 };
        let o = turned(back, -20.0, 0.0);
        assert!((o.yaw - (3.3 - std::f64::consts::TAU)).abs() < 1e-9, "{}", o.yaw);
        assert_eq!(o.pitch, 0.4);
        assert!(turned(Orientation { yaw: -0.5, pitch: 0.4 }, 0.0, 0.0).yaw < 0.0);
    }
}

#[cfg(test)]
mod matte_tests {
    use super::matte;

    #[test]
    fn what_the_model_does_not_cover_becomes_transparent_and_half_covered_pixels_get_half_alpha() {
        // pixel 0: nothing there (black on black, white on white); 1: solid red; 2: half covered by white-ish red
        let black = [0, 0, 0, 255, 200, 0, 0, 255, 100, 0, 0, 255];
        let white = [255, 255, 255, 255, 200, 0, 0, 255, 227, 127, 127, 255];
        let out = matte(&black, &white);
        assert_eq!(&out[0..4], &[0, 0, 0, 0]);
        assert_eq!(&out[4..8], &[200, 0, 0, 255]);
        assert!((out[11] as i32 - 127).abs() <= 2, "{}", out[11]);
        assert!((out[8] as i32 - 200).abs() <= 3, "the colour is the one the model has: {}", out[8]);
    }
}
