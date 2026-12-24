//! The rows, icons and menus the panels are made of.

use super::*;

/// A small copy of a page, `height` pixels tall, each pixel the average of the ones it stands for
/// (so the text stays legible in a list).
pub(super) fn small(c: &Canvas, height: u32) -> egui::ColorImage {
    let h = height.min(c.h).max(1);
    let w = ((c.w as f32 * h as f32 / c.h as f32).round() as u32).max(1);
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let (y0, y1) = (y * c.h / h, ((y + 1) * c.h / h).max(y * c.h / h + 1).min(c.h));
        for x in 0..w {
            let (x0, x1) = (x * c.w / w, ((x + 1) * c.w / w).max(x * c.w / w + 1).min(c.w));
            let mut sum = [0u32; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let o = ((sy * c.w + sx) * 4) as usize;
                    for k in 0..4 {
                        sum[k] += c.px[o + k] as u32;
                    }
                }
            }
            let n = (y1 - y0) * (x1 - x0);
            px.extend(sum.map(|s| (s / n) as u8));
        }
    }
    egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px)
}

/// Draws a page's small texture in `rect`, or the blank paper while the page is not drawn yet.
pub(super) fn paint_thumb(ui: &egui::Ui, rect: egui::Rect, tex: Option<&egui::TextureHandle>) {
    ui.painter().rect_filled(rect, 4.0, PAPER);
    if let Some(tex) = tex {
        // keep the page's proportions inside the box
        let s = tex.size_vec2();
        let k = (rect.width() / s.x).min(rect.height() / s.y);
        let r = egui::Rect::from_center_size(rect.center(), s * k);
        ui.painter().image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    }
}

/// "A4 landscape", or the size in pixels for a custom page.
pub(super) fn paper_label(notice: &Notice) -> String {
    let [w, h] = notice.layout.size();
    if notice.layout.page_size == [1240, 1754] {
        format!("A4 {}", t(if notice.layout.landscape { "notice.landscape" } else { "notice.portrait" }))
    } else {
        format!("{w}×{h}")
    }
}

/// How many sub-assemblies the notice reuses (distinct sub-models placed more than once).
pub(super) fn reused_sub_assemblies(infos: &[StepInfo]) -> usize {
    let mut seen = HashSet::new();
    infos.iter().flat_map(|i| i.sub_assemblies.iter()).filter(|s| s.count > 1).filter(|s| seen.insert(s.name.clone())).count()
}

/// One row of the left list: the page's thumbnail, a title, a detail. The selected row has the accent frame.
pub(super) fn list_row(ui: &mut egui::Ui, tex: Option<&egui::TextureHandle>, title: &str, detail: &str, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.0), egui::Sense::click_and_drag());
    if selected {
        ui.painter().rect_filled(rect, 8.0, egui::Color32::from_rgba_unmultiplied(0xFF, 0xB3, 0x00, 0x2E));
        ui.painter().rect_stroke(rect, 8.0, egui::Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 8.0, widgets::CARD_HEAD);
    }
    let aspect = tex.map(|t| t.size_vec2().x / t.size_vec2().y).unwrap_or(0.7);
    let box_w = (34.0 * aspect).clamp(20.0, 52.0);
    paint_thumb(ui, egui::Rect::from_min_size(rect.min + egui::vec2(8.0 + (52.0 - box_w) / 2.0, 6.0), egui::vec2(box_w, 34.0)), tex);
    let x = rect.left() + 70.0;
    ui.painter().text(egui::pos2(x, rect.top() + 14.0), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(12.0), if selected { TEXT } else { TEXT2 });
    ui.painter().text(egui::pos2(x, rect.top() + 31.0), egui::Align2::LEFT_CENTER, detail, egui::FontId::proportional(10.0), MUTED);
    response
}

/// The heading of the parts list's pages: a fold arrow, a list glyph, its title, how many pages it has.
/// Returns (the heading was clicked, the arrow was clicked).
pub(super) fn section_row(ui: &mut egui::Ui, title: &str, detail: &str, collapsed: bool) -> (bool, bool) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.0), egui::Sense::click());
    ui.painter().rect_filled(rect, 8.0, if response.hovered() { widgets::CARD } else { widgets::CARD_HEAD });
    let arrow = egui::Rect::from_min_size(rect.min, egui::vec2(26.0, 46.0));
    let arrow_response = ui.interact(arrow, ui.scope_id().with(("fold", PARTS_FOLD)), egui::Sense::click());
    let c = arrow.center();
    let pts = if collapsed {
        vec![c + egui::vec2(-2.5, -4.0), c + egui::vec2(3.0, 0.0), c + egui::vec2(-2.5, 4.0)]
    } else {
        vec![c + egui::vec2(-4.0, -2.5), c + egui::vec2(4.0, -2.5), c + egui::vec2(0.0, 3.0)]
    };
    ui.painter().add(egui::Shape::convex_polygon(pts, if arrow_response.hovered() { TEXT } else { MUTED }, egui::Stroke::NONE));
    // the glyph of a list in the badge's place: three lines, each with its bullet
    let badge = egui::Rect::from_min_size(rect.min + egui::vec2(28.0, 9.0), egui::vec2(28.0, 28.0));
    ui.painter().rect_filled(badge, 6.0, widgets::LINE);
    for k in 0..3 {
        let y = badge.top() + 8.0 + k as f32 * 6.0;
        ui.painter().circle_filled(egui::pos2(badge.left() + 7.0, y), 1.3, ACCENT);
        ui.painter().line_segment([egui::pos2(badge.left() + 11.0, y), egui::pos2(badge.right() - 6.0, y)], egui::Stroke::new(1.5, TEXT2));
    }
    let x = rect.left() + 66.0;
    ui.painter().text(egui::pos2(x, rect.top() + 15.0), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(13.0), TEXT);
    ui.painter().text(egui::pos2(x, rect.top() + 32.0), egui::Align2::LEFT_CENTER, detail, egui::FontId::proportional(10.0), MUTED);
    (response.clicked() && !arrow_response.clicked(), arrow_response.clicked())
}

/// The heading of a chapter in the list: a fold arrow, its number, its title, how many steps it has.
/// Returns (the heading was clicked, the arrow was clicked).
pub(super) fn chapter_row(ui: &mut egui::Ui, number: usize, title: &str, detail: &str, collapsed: bool) -> (bool, bool) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.0), egui::Sense::click());
    ui.painter().rect_filled(rect, 8.0, if response.hovered() { widgets::CARD } else { widgets::CARD_HEAD });
    // the arrow: right when folded, down when open
    let arrow = egui::Rect::from_min_size(rect.min, egui::vec2(26.0, 46.0));
    let arrow_response = ui.interact(arrow, ui.scope_id().with(("fold", number)), egui::Sense::click());
    let c = arrow.center();
    let pts = if collapsed {
        vec![c + egui::vec2(-2.5, -4.0), c + egui::vec2(3.0, 0.0), c + egui::vec2(-2.5, 4.0)]
    } else {
        vec![c + egui::vec2(-4.0, -2.5), c + egui::vec2(4.0, -2.5), c + egui::vec2(0.0, 3.0)]
    };
    ui.painter().add(egui::Shape::convex_polygon(pts, if arrow_response.hovered() { TEXT } else { MUTED }, egui::Stroke::NONE));
    let badge = egui::Rect::from_min_size(rect.min + egui::vec2(28.0, 9.0), egui::vec2(28.0, 28.0));
    ui.painter().rect_filled(badge, 6.0, ACCENT);
    ui.painter().text(badge.center(), egui::Align2::CENTER_CENTER, number.to_string(), egui::FontId::proportional(13.0), widgets::ON_ACCENT);
    let x = rect.left() + 66.0;
    ui.painter().text(egui::pos2(x, rect.top() + 15.0), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(13.0), TEXT);
    ui.painter().text(egui::pos2(x, rect.top() + 32.0), egui::Align2::LEFT_CENTER, detail, egui::FontId::proportional(10.0), MUTED);
    (response.clicked() && !arrow_response.clicked(), arrow_response.clicked())
}

/// A card of the settings that folds, its summary after the title.
fn card(ui: &mut egui::Ui, id: &str, title: &str, summary: &str, open: bool, body: impl FnOnce(&mut egui::Ui)) {
    let head = if summary.is_empty() { title.to_string() } else { format!("{title}  ·  {summary}") };
    egui::Frame::new().fill(widgets::CARD).corner_radius(8.0).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::CollapsingHeader::new(egui::RichText::new(head).strong().size(12.5)).id_salt(("notice_card", id)).default_open(open).show(ui, |ui| {
            ui.add_space(2.0);
            body(ui);
            ui.add_space(4.0);
        });
    });
    ui.add_space(4.0);
}

/// The choice of how many steps a page holds: a small drawing of the page cut in 1 to 4.
fn steps_thumbs(ui: &mut egui::Ui, value: &mut u32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        for n in 1..=4u32 {
            ui.vertical(|ui| {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(40.0, 52.0), egui::Sense::click());
                let on = *value == n;
                let ink = if on { ACCENT } else { MUTED };
                ui.painter().rect_filled(rect, 4.0, widgets::CARD_HEAD);
                ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(if on { 1.6 } else { 1.0 }, ink), egui::StrokeKind::Inside);
                let inner = rect.shrink(5.0);
                let fill = ink.gamma_multiply(0.35);
                let cells: Vec<egui::Rect> = match n {
                    1 => vec![inner],
                    2 => (0..2).map(|i| egui::Rect::from_min_size(inner.min + egui::vec2(0.0, i as f32 * inner.height() / 2.0), egui::vec2(inner.width(), inner.height() / 2.0 - 2.0))).collect(),
                    3 => (0..3).map(|i| egui::Rect::from_min_size(inner.min + egui::vec2(0.0, i as f32 * inner.height() / 3.0), egui::vec2(inner.width(), inner.height() / 3.0 - 2.0))).collect(),
                    _ => (0..4).map(|i| egui::Rect::from_min_size(inner.min + egui::vec2((i % 2) as f32 * inner.width() / 2.0, (i / 2) as f32 * inner.height() / 2.0), egui::vec2(inner.width() / 2.0 - 2.0, inner.height() / 2.0 - 2.0))).collect(),
                };
                for c in cells {
                    ui.painter().rect_filled(c, 2.0, fill);
                }
                if response.clicked() && !on {
                    *value = n;
                    changed = true;
                }
                ui.label(egui::RichText::new(n.to_string()).size(11.0).color(ink));
            });
        }
    });
    changed
}

/// The page settings: what the whole notice looks like, in cards that fold (the mock-up's panel).
pub(super) fn page_settings(ui: &mut egui::Ui, notice: &mut Notice, act: &mut Actions) {
    ui.spacing_mut().item_spacing.y = 6.0;
    let l = notice.layout.clone();
    // Page
    card(ui, "page", &t("notice.card_page"), &t(if l.landscape { "notice.landscape" } else { "notice.portrait" }), true, |ui| {
        let current = notice.layout.landscape as usize;
        if let Some(i) = segmented(ui, &[(&t("notice.portrait"), true), (&t("notice.landscape"), true)], current) {
            notice.layout.landscape = i == 1;
            act.changed = true;
        }
    });
    // Steps
    card(ui, "steps", &t("notice.card_steps"), &l.steps_per_page.to_string(), true, |ui| {
        act.changed |= steps_thumbs(ui, &mut notice.layout.steps_per_page);
        if notice.layout.steps_per_page == 2 {
            ui.label(egui::RichText::new(t("notice.split")).size(12.0).color(MUTED));
            const SPLITS: [PageSplit; 3] = [PageSplit::Auto, PageSplit::Stacked, PageSplit::Side];
            let current = SPLITS.iter().position(|s| *s == notice.layout.split).unwrap_or(0);
            if let Some(i) = segmented(ui, &[(&t("notice.split.auto"), true), (&t("notice.split.stacked"), true), (&t("notice.split.side"), true)], current) {
                notice.layout.split = SPLITS[i];
                act.changed = true;
            }
        }
        act.changed |= switch_row(ui, &t("notice.fit_step"), &mut notice.layout.fit_step);
        act.changed |= switch_row(ui, &t("notice.auto_arrows"), &mut notice.layout.auto_arrows);
    });
    // Chapters
    card(ui, "chapters", &t("notice.card_chapters"), &t(if l.chapters { "notice.on" } else { "notice.off" }), true, |ui| {
        act.changed |= switch_row(ui, &t("notice.chapters"), &mut notice.layout.chapters);
        act.changed |= switch_row(ui, &t("notice.chapter_pages_switch"), &mut notice.layout.chapter_pages);
        act.changed |= switch_row(ui, &t("notice.contents_switch"), &mut notice.layout.contents);
        act.changed |= switch_row(ui, &t("notice.credits_switch"), &mut notice.layout.credits);
        if notice.layout.chapters {
            ui.label(egui::RichText::new(t("notice.min_chapter")).size(12.0).color(MUTED));
            act.changed |= widgets::slider(ui, egui::Slider::new(&mut notice.layout.min_chapter_steps, 1..=20)).changed();
            act.changed |= switch_row(ui, &t("notice.block_only"), &mut notice.layout.block_only);
        }
    });
    // Sub-assemblies shown in place
    if l.chapters {
        card(ui, "attach", &t("notice.card_attach"), if l.attach { if l.attach_share == AttachShare::Half { "1/2 · 1/2" } else { "1/3 · 2/3" } } else { "" }, false, |ui| {
            act.changed |= switch_row(ui, &t("notice.attach"), &mut notice.layout.attach);
            if notice.layout.attach {
                ui.label(egui::RichText::new(t("notice.attach_share")).size(12.0).color(MUTED));
                let current = (notice.layout.attach_share == AttachShare::Half) as usize;
                if let Some(i) = segmented(ui, &[("1/2 · 1/2", true), ("1/3 · 2/3", true)], 1 - current) {
                    notice.layout.attach_share = if i == 0 { AttachShare::Half } else { AttachShare::Third };
                    act.changed = true;
                }
            }
        });
    }
    // The parts list
    let list_summary = if !l.parts_list { t("notice.off") } else if l.parts_table { format!("{} · {}", t("notice.parts_style.table"), l.parts_rows) } else { format!("{} · {}", t("notice.parts_style.grid"), l.parts_per_page) };
    card(ui, "list", &t("notice.card_list"), &list_summary, false, |ui| {
        act.changed |= switch_row(ui, &t("notice.parts_list_switch"), &mut notice.layout.parts_list);
        if notice.layout.parts_list {
            let current = notice.layout.parts_table as usize;
            if let Some(i) = segmented(ui, &[(&t("notice.parts_style.grid"), true), (&t("notice.parts_style.table"), true)], current) {
                notice.layout.parts_table = i == 1;
                act.changed = true;
            }
            if notice.layout.parts_table {
                ui.label(egui::RichText::new(t("notice.parts_columns")).size(12.0).color(MUTED));
                let auto = t("notice.parts_columns.auto");
                if let Some(i) = segmented(ui, &[(&auto, true), ("1", true), ("2", true), ("3", true)], notice.layout.parts_columns.min(3) as usize) {
                    notice.layout.parts_columns = i as u32;
                    act.changed = true;
                }
            }
            ui.label(egui::RichText::new(t("notice.parts_density")).size(12.0).color(MUTED));
            act.changed |= if notice.layout.parts_table {
                widgets::slider(ui, egui::Slider::new(&mut notice.layout.parts_rows, 10..=80)).changed()
            } else {
                widgets::slider(ui, egui::Slider::new(&mut notice.layout.parts_per_page, 4..=48)).changed()
            };
        }
    });
    // The dressing: cover, banner, scale bars, rotation arrow
    let on = [l.cover, l.banner, l.scale_bars, l.wrap_arrow].iter().filter(|b| **b).count();
    card(ui, "dress", &t("notice.card_dress"), &ta("notice.n_on", &[&on.to_string()]), false, |ui| {
        act.changed |= switch_row(ui, &t("notice.cover_switch"), &mut notice.layout.cover);
        act.changed |= switch_row(ui, &t("notice.banner"), &mut notice.layout.banner);
        act.changed |= switch_row(ui, &t("notice.scale_bars"), &mut notice.layout.scale_bars);
        act.changed |= switch_row(ui, &t("notice.wrap_arrow"), &mut notice.layout.wrap_arrow);
    });
}

/// A chevron (a "V" open towards `up` or down) of half-width `r` centred on `c`.
pub(super) fn chevron(painter: &egui::Painter, c: egui::Pos2, r: f32, up: bool, stroke: egui::Stroke) {
    let d = if up { -1.0 } else { 1.0 };
    painter.add(egui::Shape::line(vec![c + egui::vec2(-r, -r * 0.5 * d), c + egui::vec2(0.0, r * 0.5 * d), c + egui::vec2(r, -r * 0.5 * d)], stroke));
}

/// A tick inside `rect`.
pub(super) fn tick_icon(painter: &egui::Painter, rect: egui::Rect, stroke: egui::Stroke) {
    let (w, h) = (rect.width(), rect.height());
    painter.add(egui::Shape::line(vec![rect.min + egui::vec2(w * 0.24, h * 0.52), rect.min + egui::vec2(w * 0.43, h * 0.7), rect.min + egui::vec2(w * 0.76, h * 0.3)], stroke));
}

/// A small square button with a painted icon: `up` is "fold everything" (chevrons up), else "unfold everything".
pub(super) fn fold_button(ui: &mut egui::Ui, up: bool, tip: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, widgets::CARD_HEAD);
    }
    let stroke = egui::Stroke::new(1.6, if response.hovered() { TEXT } else { MUTED });
    let c = rect.center();
    chevron(ui.painter(), c + egui::vec2(0.0, -3.5), 4.5, up, stroke);
    chevron(ui.painter(), c + egui::vec2(0.0, 3.5), 4.5, up, stroke);
    response.on_hover_text(tip).clicked()
}

/// The export window: what is made (a banner), PDF or PNG (tabs), which pages and languages, then Export.
pub(super) fn export_window(ctx: &egui::Context, export: &mut ExportUi, v: &View, act: &mut Actions) {
    use tessera_studio_ui::window_frame as frame;
    if !export.open {
        return;
    }
    let pages = export_pages(export.scope, &export.range, v.page_idx, v.page_count, v.selected);
    let langs = export.languages();
    let (n_pages, n_langs) = (pages.len().to_string(), langs.len().to_string());
    let files = if export.pdf { langs.len() } else { pages.len() * langs.len() };
    let (summary, detail) = if export.pdf {
        (ta("notice.export_sum_pdf", &[&n_pages, &n_langs, &files.to_string()]), t("notice.export_sub_pdf"))
    } else {
        (ta("notice.export_sum_png", &[&n_pages, &n_langs, &files.to_string()]), t("notice.export_sub_png"))
    };
    let title = t("notice.export_title");
    let mut open = true;
    let mut go = false;
    frame::show(ctx, &frame::Spec { id: "notice_export", title: &title, width: 480.0 }, &mut open, |ui| {
        frame::banner_text(ui, frame::Tone::Info, &summary, Some(&detail));
        let mut tab = (!export.pdf) as usize;
        if frame::tabs(ui, &["PDF".to_string(), "PNG".to_string()], &mut tab) {
            export.pdf = tab == 0;
        }
        frame::body(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
            ui.spacing_mut().interact_size.y = 24.0;
            // which pages: one aligned column of choices
            caption(ui, &t("notice.export_pages"));
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.radio_value(&mut export.scope, ExportScope::All, ta("notice.export_all", &[&v.page_count.to_string()]));
            ui.radio_value(&mut export.scope, ExportScope::Current, ta("notice.export_current", &[&(v.page_idx + 1).to_string()]));
            ui.add_enabled_ui(!v.selected.is_empty(), |ui| {
                ui.radio_value(&mut export.scope, ExportScope::Selection, ta("notice.export_selection", &[&v.selected.len().to_string()]));
            });
            ui.horizontal(|ui| {
                ui.radio_value(&mut export.scope, ExportScope::Range, t("notice.export_range"));
                let edit = ui.add(egui::TextEdit::singleline(&mut export.range).hint_text("1-5, 12, 20-25").desired_width(ui.available_width()));
                if edit.changed() || edit.gained_focus() {
                    export.scope = ExportScope::Range;
                }
            });
            if export.scope == ExportScope::Selection && v.selected.is_empty() {
                export.scope = ExportScope::All;
            }
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
            // the languages: the application's first, and at least one stays ticked
            caption(ui, &t("notice.export_languages"));
            let mut ticked = export.languages();
            let order = std::iter::once(notice_lang()).chain((0..LANGUAGES.len()).filter(|&i| i != notice_lang()));
            for i in order {
                let mut on = ticked.contains(&i);
                let name = if i == notice_lang() { ta("notice.export_app_lang", &[LANGUAGES[i].1]) } else { LANGUAGES[i].1.to_string() };
                if ui.checkbox(&mut on, name).changed() && (on || ticked.len() > 1) {
                    if on {
                        ticked.push(i);
                    } else {
                        ticked.retain(|&l| l != i);
                    }
                    export.langs = ticked.iter().copied().collect();
                }
            }
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
            // what will be written
            caption(ui, &t(if export.pdf { "notice.export_files_pdf" } else { "notice.export_files_png" }));
            if let (Some(&first), Some(&last)) = (pages.first(), pages.last()) {
                let all = pages.len() == v.page_count;
                for &l in &langs {
                    let tag = (langs.len() > 1).then(|| LANGUAGES[l].0);
                    let mut name = export_name(&v.export_stem, tag, export.pdf, first, last, all);
                    if !export.pdf && pages.len() > 1 {
                        name = format!("{name} … {}", export_name(&v.export_stem, tag, false, last, last, all));
                    }
                    ui.label(egui::RichText::new(name).size(11.5).monospace().color(TEXT2));
                }
            }
            if export.pdf {
                ui.add(egui::Label::new(egui::RichText::new(t("notice.export_select_hint")).size(11.0).color(MUTED)).wrap());
            } else {
                ui.label(egui::RichText::new(t("notice.export_in_folder")).size(11.0).color(MUTED));
            }
        });
        if frame::actions_plain(ui, &[&t("notice.export_cancel")], &t("notice.export_go"), !pages.is_empty()) == tessera_studio_ui::widgets::Footer::Main {
            go = true;
        }
    });
    if go {
        act.export = Some(ExportRequest { pdf: export.pdf, scope: export.scope, range: export.range.clone(), langs });
        open = false;
    }
    export.open = open;
}

/// The card of the page on screen: how many steps it holds, how it is cut, its picture on the model. What is
/// set here takes the place of the general settings for this page only.
pub(super) fn page_card(ui: &mut egui::Ui, v: &View, notice: &mut Notice, act: &mut Actions) {
    let (steps, attached) = match v.map.pages.get(v.page_idx) {
        Some(PageKind::Steps(steps)) => (steps.clone(), false),
        Some(PageKind::Attach { step, .. }) => (vec![*step], true),
        _ => return,
    };
    let (Some(&first), Some(&last)) = (steps.first(), steps.last()) else { return };
    let choice = notice.choice(first);
    let dim = |t: String| egui::RichText::new(t).size(12.0).color(MUTED);
    widgets::card(ui, &t("notice.this_page"), |ui| {
        let page = (v.page_idx + 1).to_string();
        ui.label(dim(if last > first { ta("notice.page_range", &[&page, &first.to_string(), &last.to_string()]) } else { ta("notice.page_one", &[&page, &first.to_string()]) }));
        if !attached {
            ui.label(dim(t("notice.steps_on_page")));
            let auto = ta("notice.auto_n", &[&notice.layout.steps_per_page.to_string()]);
            if let Some(i) = segmented(ui, &[(&auto, true), ("1", true), ("2", true), ("3", true), ("4", true)], choice.steps.unwrap_or(0).min(4) as usize) {
                notice.choose(first, |c| {
                    c.steps = (i > 0).then_some(i as u32);
                    // a grid is for three or four steps
                    if c.split.is_some() && (i == 1 || i == 2 && c.split == Some(PageSplit::Grid)) {
                        c.split = None;
                    }
                });
                act.changed = true;
            }
        }
        if attached || steps.len() == 2 {
            split_row(ui, notice, first, &[PageSplit::Stacked, PageSplit::Side], ["notice.split.stacked", "notice.split.side"], act);
        } else if steps.len() > 2 {
            split_row(ui, notice, first, &[PageSplit::Stacked, PageSplit::Grid], ["notice.split.bands", "notice.split.grid"], act);
        } else if v.pose != Some(last) {
            ui.label(dim(t("notice.one_step_uncut")));
        }
        if let Some(pose) = v.pose {
            let mut on = notice.attach_at(pose);
            if switch_row(ui, &t("notice.attach_here"), &mut on) {
                let general = notice.layout.attach;
                notice.choose(pose, |c| c.attach = (on != general).then_some(on));
                act.changed = true;
            }
            if on {
                ui.label(dim(t("notice.share")));
                let current = (notice.share_at(pose) == AttachShare::Third) as usize;
                if let Some(i) = segmented(ui, &[("1/2 · 1/2", true), ("1/3 · 2/3", true)], current) {
                    let share = if i == 0 { AttachShare::Half } else { AttachShare::Third };
                    let general = notice.layout.attach_share;
                    notice.choose(pose, |c| c.attach_share = (share != general).then_some(share));
                    act.changed = true;
                }
            }
        }
        // the free text under the page, in the language picked by the chips
        ui.add_space(4.0);
        ui.label(dim(t("notice.page_note")));
        let id = egui::Id::NULL.with("notice_note_lang");
        let mut lang = ui.data_mut(|d| *d.get_temp_mut_or(id, notice_lang())).min(LANGUAGES.len() - 1);
        let names: Vec<(String, bool)> = LANGUAGES.iter().map(|l| (l.0.to_uppercase(), true)).collect();
        if names.len() > 1 {
            let chips: Vec<(&str, bool)> = names.iter().map(|(n, e)| (n.as_str(), *e)).collect();
            if let Some(i) = segmented(ui, &chips, lang) {
                lang = i;
                ui.data_mut(|d| d.insert_temp(id, i));
            }
        }
        let code = LANGUAGES[lang].0;
        let mut text = notice.notes.get(&first).and_then(|by| by.get(code)).cloned().unwrap_or_default();
        let missing_note = notice.notes.get(&first).is_some_and(|by| lang_ui::is_missing(by, code));
        if missing_note {
            ui.label(egui::RichText::new(ta("notice.missing_here", &[&code.to_uppercase()])).size(11.5).color(lang_ui::MISSING));
        }
        if lang_ui::flag_missing(ui, missing_note, |ui| ui.add(egui::TextEdit::multiline(&mut text).desired_rows(4).desired_width(f32::INFINITY).id_salt(("note", first, lang))).changed()) {
            notice.set_note(first, code, &text);
            act.changed = true;
        }
        ui.label(egui::RichText::new(t("notice.page_note_help")).size(11.0).color(MUTED));
        let posed = v.pose.is_some_and(|p| { let c = notice.choice(p); c.attach.is_some() || c.attach_share.is_some() });
        if (choice != PageChoice::default() || posed || notice.notes.contains_key(&first)) && widgets::secondary_button(ui, &t("notice.page_reset"), 276.0) {
            notice.pages.remove(&first);
            notice.notes.remove(&first);
            if let Some(pose) = v.pose {
                notice.choose(pose, |c| (c.attach, c.attach_share) = (None, None));
            }
            act.changed = true;
        }
    });
}

/// The cut of the page beginning at `first`: the general one, or one of two.
fn split_row(ui: &mut egui::Ui, notice: &mut Notice, first: u32, values: &[PageSplit; 2], keys: [&str; 2], act: &mut Actions) {
    ui.label(egui::RichText::new(t("notice.split_page")).size(12.0).color(MUTED));
    let current = notice.choice(first).split.and_then(|s| values.iter().position(|v| *v == s)).map_or(0, |i| i + 1);
    if let Some(i) = segmented(ui, &[(&t("notice.split.auto"), true), (&t(keys[0]), true), (&t(keys[1]), true)], current) {
        let split = (i > 0).then(|| values[i - 1]);
        notice.choose(first, |c| c.split = split);
        act.changed = true;
    }
}
