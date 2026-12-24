//! The panels of the notice: the pages, their settings and the inspector of a step.

use super::*;

/// All the panels. Touches only the notice, the step and the textures, never the window.
pub(super) fn draw(ui: &mut egui::Ui, shell: &mut tessera_studio_ui::shell::Shell, notice: &mut Notice, step: &mut u32, scope: &mut Scope, export: &mut ExportUi, v: &View, seen: &mut Seen) -> Actions {
    let mut act = Actions::default();
    // the page alone, the rest of the window put away (Esc or the same button brings it back)
    let full_id = egui::Id::NULL.with("notice_page_full");
    let mut full: bool = ui.data(|d| d.get_temp(full_id)).unwrap_or(false);
    if full && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        full = false;
        ui.data_mut(|d| d.insert_temp(full_id, false));
    }
    if shell.model_name.is_empty() {
        shell.model_name = v.model_name.to_string();
    }
    if !full {
    crate::shell::bar(ui, shell, None);
    }
    let n_steps = v.infos.len() as u32;
    let page_idx = v.page_idx;
    let page_of = |s: u32| v.map.page_of_step(s).unwrap_or(0);

    // Title line: the model and what the notice is.
    if !full {
    tessera_studio_ui::topbar::actions(ui, "title", |ui| {
        if !shell.enabled {
            tessera_studio_ui::topbar::title(ui, v.model_name);
        }
        tessera_studio_ui::topbar::muted(ui, ta("notice.title_count", &[&v.page_count.to_string()]));
        // the aids to place the blocks of a page laid out by hand
        if matches!(v.map.pages.get(page_idx), Some(PageKind::Custom(_))) {
            use tessera_studio_ui::icons::{button, Glyph};
            tessera_studio_ui::topbar::separator(ui);
            let mut a = place_ui::aids(ui.ctx());
            if button(ui, Glyph::Margins, a.margins || a.safe, &t("notice.aids_margins_tip")).clicked() {
                let on = !(a.margins || a.safe);
                (a.margins, a.safe) = (on, on);
            }
            if button(ui, Glyph::Grid, a.columns, &t("notice.aids_columns_tip")).clicked() {
                a.columns = !a.columns;
            }
            if button(ui, Glyph::Guides, a.magnets, &t("notice.aids_magnets_tip")).clicked() {
                a.magnets = !a.magnets;
            }
            place_ui::set_aids(ui.ctx(), a);
        }
    });
    }

    // Status bar.
    if !full {
    egui::Panel::bottom("status").exact_size(25.0).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            let reused = reused_sub_assemblies(v.infos);
            ui.spacing_mut().item_spacing.x = 8.0;
            status_pill(ui, ta("notice.pill_pages", &[&v.page_count.to_string(), &n_steps.to_string()]));
            status_pill(ui, ta("notice.pill_sub", &[&reused.to_string()]));
            status_pill(ui, ta("notice.pill_faded", &[&format!("{:.0}", notice.layout.fade * 100.0)]));
            if let Some(scale) = v.reduced {
                reduced_pill(ui, ta("notice.reduced_pill", &[&format!("{:.0}", scale * 100.0)]), t("notice.reduced_tip"));
            }
            if let Some((done, total)) = v.progress {
                status_pill(ui, ta("notice.building", &[&done.to_string(), &total.to_string()]));
            }
            if !v.status.is_empty() {
                ui.label(egui::RichText::new(v.status).size(11.0).color(MUTED));
            }
        });
    });
    }

    // Under the page: the strip of pages and the exports.
    if !full {
    egui::Panel::bottom("strip").exact_size(196.0).show(ui, |ui| {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            caption(ui, &t("notice.pages_strip"));
            if !v.selected.is_empty() {
                ui.label(egui::RichText::new(ta("notice.selected_pages", &[&v.selected.len().to_string()])).size(11.0).color(ACCENT));
            }
        });
        ui.add_space(6.0);
        let h = 106.0;
        // Pages are the size of the first thumbnail drawn (they are all alike).
        let aspect = v.thumbs.iter().flatten().next().map(|t| t.size_vec2().x / t.size_vec2().y).unwrap_or_else(|| {
            let [w, hh] = notice.layout.size();
            w as f32 / hh as f32
        });
        let (w, gap) = (h * aspect, 12.0);
        let pitch = w + gap;
        let area = egui::ScrollArea::horizontal().id_salt("strip").auto_shrink([false, false]).max_height(h + 14.0);
        area.show_viewport(ui, |ui, viewport| {
            ui.set_min_size(egui::vec2(v.page_count as f32 * pitch, h + 4.0));
            let first = (viewport.min.x / pitch).floor().max(0.0) as usize;
            let last = ((viewport.max.x / pitch).ceil() as usize + 1).min(v.page_count);
            if v.strip_page != page_idx {
                // The page on screen changed: scroll only if it is out of view (a click on a visible page
                // must not move the strip, even near the ends), and then bring it to the middle.
                let at = ui.min_rect().min + egui::vec2(page_idx as f32 * pitch, 2.0);
                let rect = egui::Rect::from_min_size(at, egui::vec2(w, h));
                let visible = page_idx as f32 * pitch >= viewport.min.x && page_idx as f32 * pitch + w <= viewport.max.x;
                if !visible {
                    ui.scroll_to_rect(rect, Some(egui::Align::Center));
                }
            }
            for i in first..last {
                seen.pages.push(i);
                let rect = egui::Rect::from_min_size(ui.min_rect().min + egui::vec2(i as f32 * pitch, 2.0), egui::vec2(w, h));
                let response = ui.interact(rect, ui.scope_id().with(("page", i)), egui::Sense::click());
                paint_thumb(ui, rect, v.thumbs.get(i).and_then(|t| t.as_ref()));
                let label = (i + 1).to_string();
                let font = egui::FontId::proportional(16.0);
                let galley = ui.painter().layout_no_wrap(label, font, egui::Color32::from_rgb(0x11, 0x11, 0x11));
                let at = rect.left_bottom() + egui::vec2(4.0, -4.0 - galley.size().y);
                ui.painter().rect_filled(egui::Rect::from_min_size(at - egui::vec2(2.0, 0.0), galley.size() + egui::vec2(8.0, 2.0)), 3.0, PAPER);
                ui.painter().galley(at + egui::vec2(2.0, 0.0), galley, egui::Color32::BLACK);
                if v.selected.contains(&i) {
                    // picked for an export: an amber frame and a tick
                    ui.painter().rect_stroke(rect.expand(1.0), 4.0, egui::Stroke::new(2.0, tessera_studio_ui::tokens::ACCENT), egui::StrokeKind::Outside);
                    let tick = egui::Rect::from_min_size(rect.right_top() + egui::vec2(-20.0, 4.0), egui::vec2(16.0, 16.0));
                    ui.painter().rect_filled(tick, 8.0, tessera_studio_ui::tokens::ACCENT);
                    tick_icon(ui.painter(), tick.shrink(2.0), egui::Stroke::new(1.8, egui::Color32::BLACK));
                }
                if i == page_idx {
                    ui.painter().rect_stroke(rect.expand(2.0), 6.0, egui::Stroke::new(2.0, ACCENT), egui::StrokeKind::Outside);
                }
                if response.clicked() {
                    let modifiers = ui.input(|input| input.modifiers);
                    if modifiers.command {
                        act.toggle_page = Some(i);
                    } else if modifiers.shift {
                        act.range_to = Some(i);
                    } else {
                        act.select = Some(Select::Page(i));
                    }
                }
            }
        });
        ui.add_space(4.0);
        ui.label(egui::RichText::new(t("notice.hint")).size(11.0).color(MUTED));
    });
    }

    // Left: the page settings (a tool panel that folds away), then pages and steps.
    if !full {
    egui::Panel::left("pages").exact_size(300.0).show(ui, |ui| {
        ui.add_space(8.0);
        egui::Frame::new().fill(widgets::CARD).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(10).inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // the folded body would draw a vertical rule down its left edge
            ui.visuals_mut().indent_has_left_vline = false;
            egui::CollapsingHeader::new(egui::RichText::new(t("notice.page_settings")).size(12.0).color(TEXT)).id_salt("page_settings").default_open(false).show(ui, |ui| {
                // the settings scroll when they are taller than the room they have, and leave the list some
                let room = (ui.ctx().content_rect().height() * 0.55).max(160.0);
                egui::ScrollArea::vertical().id_salt("page_settings_scroll").max_height(room).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    page_settings(ui, notice, &mut act);
                });
            });
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            caption(ui, &t("notice.pages_and_steps"));
            if !v.chapters.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if fold_button(ui, false, &t("notice.expand_all")) {
                        act.fold = Some(Fold::All(false));
                    }
                    if fold_button(ui, true, &t("notice.collapse_all")) {
                        act.fold = Some(Fold::All(true));
                    }
                });
            }
        });
        ui.add_space(6.0);
        ui.add_space(4.0);
        // The pages in order; a chapter's heading before its first page, its rows hidden when it is folded.
        let chapter_of = |s: u32| v.chapters.iter().position(|c| c.first_step <= s && s <= c.last_step);
        let mut rows: Vec<Row> = Vec::with_capacity(v.map.len() + v.chapters.len());
        let mut shown_heading = vec![false; v.chapters.len()];
        let mut shown_parts = false;
        for (p, kind) in v.map.pages.iter().enumerate() {
            match kind {
                PageKind::ChapterOpener { chapter, .. } => {
                    if !std::mem::replace(&mut shown_heading[*chapter], true) {
                        rows.push(Row::Chapter(*chapter));
                    }
                    if !v.collapsed.contains(chapter) {
                        rows.push(Row::Page(p));
                    }
                }
                PageKind::Steps(_) | PageKind::Attach { .. } => {
                    let list = match kind {
                        PageKind::Steps(list) => list.clone(),
                        PageKind::Attach { step, .. } => vec![*step],
                        _ => vec![],
                    };
                    // one row for the page, under its chapter
                    for s in list.into_iter().take(1) {
                        if let Some(c) = chapter_of(s) {
                            if !std::mem::replace(&mut shown_heading[c], true) {
                                rows.push(Row::Chapter(c));
                            }
                            if v.collapsed.contains(&c) {
                                continue;
                            }
                        }
                        rows.push(Row::Step(s));
                    }
                }
                // the pages of the parts list go under one heading that folds them
                PageKind::PartsList(_) => {
                    if !std::mem::replace(&mut shown_parts, true) {
                        rows.push(Row::Parts);
                    }
                    if !v.collapsed.contains(&PARTS_FOLD) {
                        rows.push(Row::Page(p));
                    }
                }
                _ => rows.push(Row::Page(p)),
            }
        }
        ui.spacing_mut().item_spacing.y = 6.0;
        let mut area = egui::ScrollArea::vertical().id_salt("list").auto_shrink([false, false]);
        if v.list_step != *step || v.list_page != page_idx {
            let at = rows.iter().position(|r| match r { Row::Step(s) => v.on_step_page && page_of(*s) == page_idx, Row::Page(p) => *p == page_idx && !v.on_step_page, _ => false }).unwrap_or(0);
            area = area.vertical_scroll_offset((at as f32 * 52.0 - 120.0).max(0.0));
        }
        let mut row_rects: Vec<(usize, egui::Rect)> = Vec::new();
        let list_top = ui.cursor().top();
        area.show_rows(ui, 46.0, rows.len(), |ui, range: Range<usize>| {
            ui.set_width(ui.available_width());
            let _ = list_top;
            for row in range {
                let row_top = ui.cursor().top();
                match rows[row] {
                    Row::Parts => {
                        let pages = v.map.pages.iter().filter(|k| matches!(k, PageKind::PartsList(_))).count();
                        let folded = v.collapsed.contains(&PARTS_FOLD);
                        let (body, arrow) = section_row(ui, &t("notice.parts_section"), &ta("notice.parts_section_detail", &[&pages.to_string()]), folded);
                        if arrow {
                            act.fold = Some(Fold::Toggle(PARTS_FOLD));
                        } else if body {
                            // the first page of the list
                            act.select = v.map.pages.iter().position(|k| matches!(k, PageKind::PartsList(_))).map(Select::Page);
                        }
                    }
                    Row::Chapter(c) => {
                        let chapter = &v.chapters[c];
                        let title = notice.chapter_titles.get(&chapter.first_step).cloned().unwrap_or_else(|| chapter.name.clone());
                        let (body, arrow) = chapter_row(ui, c + 1, &title, &ta("notice.chapter_row", &[&chapter.len().to_string()]), v.collapsed.contains(&c));
                        if arrow {
                            act.fold = Some(Fold::Toggle(c));
                        } else if body {
                            // its opener page when it has one, else its first step
                            let opener = v.map.pages.iter().position(|k| matches!(k, PageKind::ChapterOpener { chapter, .. } if *chapter == c));
                            act.select = Some(opener.map_or(Select::Step(chapter.first_step), Select::Page));
                        }
                    }
                    Row::Step(s) => {
                        let p = page_of(s);
                        seen.pages.push(p);
                        let steps: Vec<u32> = match v.map.pages.get(p) {
                            Some(PageKind::Steps(steps)) => steps.clone(),
                            _ => vec![s],
                        };
                        let last = steps.last().copied().unwrap_or(s);
                        let title = if last > s { ta("notice.row_steps", &[&s.to_string(), &last.to_string()]) } else { ta("notice.step", &[&s.to_string()]) };
                        let chosen = notice.pages.contains_key(&s) || notice.pages.get(&last).is_some_and(|c| c.attach.is_some() || c.attach_share.is_some());
                        let infos = steps.iter().filter_map(|&s| v.infos.get(s as usize - 1));
                        let mut detail = ta("notice.row_added", &[&infos.clone().map(|i| i.added.len()).sum::<usize>().to_string()]);
                        if let Some(m) = infos.flat_map(|i| i.sub_assemblies.iter().map(|s| s.count)).max().filter(|&m| m > 1) {
                            detail = format!("{detail} · ×{m}");
                        }
                        if chosen {
                            detail = format!("{detail} · {}", t("notice.row_chosen"));
                        }
                        let response = list_row(ui, v.thumbs.get(p).and_then(|t| t.as_ref()), &title, &detail, page_idx == p && v.on_step_page);
                        if chosen {
                            ui.painter().circle_filled(response.rect.right_center() - egui::vec2(14.0, 0.0), 4.0, egui::Color32::from_rgb(0xFF, 0xB3, 0x00));
                        }
                        if response.clicked() {
                            act.select = Some(Select::Step(s));
                        }
                    }
                    Row::Page(p) => {
                        seen.pages.push(p);
                        let title = match &v.map.pages[p] {
                            PageKind::Cover => t("notice.cover"),
                            PageKind::ChapterOpener { chapter, .. } => ta("notice.opener", &[&(chapter + 1).to_string()]),
                            PageKind::PartsList(k) => {
                                let total = v.map.pages.iter().filter(|k| matches!(k, PageKind::PartsList(_))).count();
                                if total > 1 { format!("{} {}/{}", t("notice.parts_list"), k + 1, total) } else { t("notice.parts_list") }
                            }
                            PageKind::Contents => t("notice.contents_page"),
                            PageKind::Credits => t("notice.credits_page"),
                            PageKind::Custom(j) => notice.custom.get(*j).map(|c| c.name.clone()).unwrap_or_default(),
                            PageKind::Steps(_) | PageKind::Attach { .. } => String::new(),
                        };
                        let detail = match &v.map.pages[p] {
                            PageKind::Custom(j) => notice.custom.get(*j).map(|c| ta("notice.custom_detail", &[&c.blocks.len().to_string()])).unwrap_or_default(),
                            _ => String::new(),
                        };
                        let response = list_row(ui, v.thumbs.get(p).and_then(|t| t.as_ref()), &title, &detail, page_idx == p && !v.on_step_page);
                        // a custom page is taken by its row and dropped where it should go
                        if let PageKind::Custom(j) = &v.map.pages[p] {
                            response.dnd_set_drag_payload(*j);
                        }
                        if response.clicked() {
                            act.select = Some(Select::Page(p));
                        }
                    }
                }
                row_rects.push((row, egui::Rect::from_x_y_ranges(ui.min_rect().x_range(), row_top..=ui.cursor().top())));
            }
            // between two rows, a yellow line and a "+": a page laid out by hand goes there
            if egui::DragAndDrop::payload::<usize>(ui.ctx()).is_none() {
                if let Some(pointer) = ui.ctx().pointer_hover_pos() {
                    let mut bounds: Vec<(usize, f32, egui::Rect)> = row_rects.iter().map(|(row, r)| (*row, r.top() - 3.0, *r)).collect();
                    if let Some((row, r)) = row_rects.last() {
                        bounds.push((*row + 1, r.bottom() + 3.0, *r));
                    }
                    if let Some((at, y, r)) = bounds.into_iter().find(|(_, y, r)| (pointer.y - y).abs() <= 7.0 && pointer.x >= r.left() && pointer.x <= r.right()) {
                        let line = egui::Stroke::new(2.0, ACCENT);
                        ui.painter().line_segment([egui::pos2(r.left() + 20.0, y), egui::pos2(r.right(), y)], line);
                        let centre = egui::pos2(r.left() + 10.0, y);
                        let hit = ui.interact(egui::Rect::from_center_size(centre, egui::vec2(20.0, 20.0)), ui.scope_id().with(("add_custom", at)), egui::Sense::click());
                        ui.painter().circle_filled(centre, 8.0, if hit.hovered() { ACCENT } else { widgets::CARD });
                        ui.painter().circle_stroke(centre, 8.0, egui::Stroke::new(1.5, ACCENT));
                        let ink = if hit.hovered() { egui::Color32::from_rgb(0x1A, 0x1A, 0x1F) } else { ACCENT };
                        ui.painter().line_segment([centre - egui::vec2(3.5, 0.0), centre + egui::vec2(3.5, 0.0)], egui::Stroke::new(1.6, ink));
                        ui.painter().line_segment([centre - egui::vec2(0.0, 3.5), centre + egui::vec2(0.0, 3.5)], egui::Stroke::new(1.6, ink));
                        hit.clone().on_hover_text(t("notice.custom_add_here"));
                        if hit.clicked() {
                            act.add_custom = Some(custom::place_before(&rows, at, v.map, v.chapters, notice).0);
                        }
                    }
                }
            }
            // while one is held: the line where it would land, and the drop
            if let Some(held) = egui::DragAndDrop::payload::<usize>(ui.ctx()) {
                if let Some(pointer) = ui.ctx().pointer_hover_pos() {
                    let hit = row_rects.iter().find(|(_, r)| r.y_range().contains(pointer.y)).copied();
                    if let Some((row, r)) = hit {
                        // above or below the middle of the row it is over
                        let before = pointer.y < r.center().y;
                        let t = if before { row } else { row + 1 };
                        let y = if before { r.top() - 2.0 } else { r.bottom() + 2.0 };
                        ui.painter().line_segment([egui::pos2(r.left(), y), egui::pos2(r.right(), y)], egui::Stroke::new(2.0, ACCENT));
                        if ui.input(|i| i.pointer.any_released()) {
                            let (place, order) = custom::place_before(&rows, t, v.map, v.chapters, notice);
                            act.move_custom = Some((*held, place, order));
                        }
                    }
                }
            }
        });
    });
    }

    // Right: the inspector of the step.
    if !full {
    egui::Panel::right("inspector").resizable(true).default_size(330.0).size_range(300.0..=520.0).show(ui, |ui| {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            caption(ui, &ta("notice.inspector", &[&step.to_string()]));
        });
        ui.add_space(6.0);
        // the panel keeps its width whatever the cards hold: they are drawn in a ui of their own, clipped to the panel
        let room = ui.available_rect_before_wrap();
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(room));
        body.set_clip_rect(room.intersect(ui.clip_rect()));
        ui.allocate_rect(room, egui::Sense::hover());
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut body, |ui| {
            // a long label wraps instead of widening the panel (the French words are longer than the English ones)
            ui.set_max_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            if v.on_step_page {
                page_card(ui, v, notice, &mut act);
            }
            if let Some(PageKind::Custom(i)) = v.map.pages.get(page_idx) {
                custom::custom_inspector(ui, v, notice, *i, &mut act);
            }
            // The cover: how the model is drawn, and what is behind it.
            if v.on_cover {
                card(ui, &t("notice.card_cover"), |ui| {
                    ui.label(egui::RichText::new(t("notice.cover_style")).size(12.0).color(MUTED));
                    let name = |s: tessera_stage::CoverStyle| t(match s {
                        tessera_stage::CoverStyle::Color | tessera_stage::CoverStyle::NoEdges => "notice.cover_style.color",
                        tessera_stage::CoverStyle::Clay => "notice.cover_style.clay",
                        tessera_stage::CoverStyle::Ghost => "notice.cover_style.ghost",
                    });
                    egui::ComboBox::from_id_salt("cover_style").width(280.0).selected_text(name(notice.cover_style)).show_ui(ui, |ui| {
                        for style in tessera_stage::CoverStyle::ALL {
                            if ui.selectable_label(notice.cover_style == style, name(style)).clicked() && notice.cover_style != style {
                                notice.cover_style = style;
                                act.changed = true;
                            }
                        }
                    });
                    // the edge lines of the model, each its own switch
                    let (mut edges, mut conditional) = (notice.cover_edges(), notice.cover_conditional());
                    let legacy = notice.cover_style == tessera_stage::CoverStyle::NoEdges;
                    let changed = ui.checkbox(&mut edges, t("notice.cover_edges")).changed() | ui.add_enabled(edges, egui::Checkbox::new(&mut conditional, t("notice.cover_conditional"))).changed();
                    if changed {
                        if legacy {
                            notice.cover_style = tessera_stage::CoverStyle::Color;
                        }
                        notice.cover_hide_edges = !edges;
                        notice.cover_hide_conditional = !conditional;
                        act.changed = true;
                    }
                    ui.label(egui::RichText::new(t("notice.cover_layout")).size(12.0).color(MUTED));
                    let current = (notice.cover_layout == tessera_stage::CoverLayout::Full) as usize;
                    if let Some(i) = segmented(ui, &[(&t("notice.cover_layout.framed"), true), (&t("notice.cover_layout.full"), true)], current) {
                        notice.cover_layout = if i == 1 { tessera_stage::CoverLayout::Full } else { tessera_stage::CoverLayout::Framed };
                        act.changed = true;
                    }
                    ui.label(egui::RichText::new(t("notice.cover_decor")).size(12.0).color(MUTED));
                    let decor = |d: &Option<String>| d.as_ref().map_or_else(|| t("notice.cover_decor_none"), |n| t(&format!("stage.preset.{n}")));
                    egui::ComboBox::from_id_salt("cover_decor").width(280.0).selected_text(decor(&notice.cover_stage)).show_ui(ui, |ui| {
                        if ui.selectable_label(notice.cover_stage.is_none(), t("notice.cover_decor_none")).clicked() && notice.cover_stage.is_some() {
                            notice.cover_stage = None;
                            act.changed = true;
                        }
                        for name in tessera_stage::PRESET_NAMES {
                            if ui.selectable_label(notice.cover_stage.as_deref() == Some(name), t(&format!("stage.preset.{name}"))).clicked() && notice.cover_stage.as_deref() != Some(name) {
                                notice.cover_stage = Some(name.to_string());
                                act.changed = true;
                            }
                        }
                    });
                });
            }
            let Some(info) = v.infos.get((*step as usize).saturating_sub(1)) else { return };
            if !v.chapters.is_empty() {
                let at = v.chapters.iter().position(|c| c.first_step <= *step && *step <= c.last_step);
                card(ui, &t("notice.card_chapters"), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let starts_here = at.is_some_and(|c| v.chapters[c].first_step == *step);
                        if !starts_here && widgets::tertiary_button(ui, &t("notice.chapter_split"), 134.0) {
                            act.chapter_edit = Some(ChapterEdit::Split);
                        }
                        if at.is_some_and(|c| c > 0) && widgets::tertiary_button(ui, &t("notice.chapter_merge"), 134.0) {
                            act.chapter_edit = Some(ChapterEdit::Merge);
                        }
                        if v.manual_chapters && widgets::secondary_button(ui, &t("notice.chapter_auto"), 134.0) {
                            act.chapter_edit = Some(ChapterEdit::Auto);
                        }
                    });
                    ui.label(egui::RichText::new(t(if v.manual_chapters { "notice.chapter_manual" } else { "notice.chapter_automatic" })).size(11.0).color(MUTED));
                });
            }
            card(ui, &t("notice.card_added"), |ui| {
                for l in &info.bom {
                    ui.horizontal(|ui| {
                        ui.add_sized([44.0, 16.0], egui::Label::new(egui::RichText::new(format!("{}x", l.count)).size(13.0).color(TEXT)));
                        ui.label(egui::RichText::new(l.part.trim_end_matches(".dat")).size(12.0).color(TEXT2));
                    });
                }
                if info.bom.is_empty() {
                    ui.label(egui::RichText::new(ta("notice.row_added", &["0"])).size(12.0).color(MUTED));
                }
            });
            // The view of the step: drag in the picture to turn it, then say how far the turn reaches.
            card(ui, &t(if v.on_mount { "notice.card_view_mount" } else { "notice.card_view" }), |ui| {
                // Custom is what the author turned; Auto is the default view, which is where Auto takes it back to
                if segmented(ui, &[(&t("notice.render_auto"), true), (&t("notice.render_custom"), v.custom)], v.custom as usize) == Some(0) {
                    act.apply = Some((Scope::Step, true));
                }
                let (mut yaw, mut pitch) = (v.orientation.yaw.to_degrees().rem_euclid(360.0), v.orientation.pitch.to_degrees());
                // While dragging only the preview follows (like turning in the picture); the pages are drawn again on release.
                let (mut touched, mut done) = (false, false);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(t("notice.yaw")).size(12.0).color(TEXT2));
                    let r = ui.add(egui::DragValue::new(&mut yaw).speed(0.5).range(0.0..=360.0).suffix("°").fixed_decimals(0));
                    touched |= r.changed();
                    done |= r.drag_stopped() || (r.changed() && !r.dragged());
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(t("notice.pitch")).size(12.0).color(TEXT2));
                    let r = ui.add(egui::DragValue::new(&mut pitch).speed(0.5).range(-85.0..=85.0).suffix("°").fixed_decimals(0));
                    touched |= r.changed();
                    done |= r.drag_stopped() || (r.changed() && !r.dragged());
                });
                // the usual views, one click each
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (key, y, p) in [("notice.view_34", 35.0_f64, 25.0_f64), ("notice.view_front", 0.0, 0.0), ("notice.view_right", 90.0, 0.0), ("notice.view_top", 0.0, 85.0)] {
                        if ui.small_button(t(key)).clicked() {
                            act.set_angles = Some((Orientation { yaw: y.to_radians(), pitch: p.to_radians() }, true));
                            touched = false;
                            done = false;
                        }
                    }
                });
                if touched || done {
                    act.set_angles = Some((Orientation { yaw: yaw.to_radians().rem_euclid(std::f64::consts::TAU), pitch: pitch.to_radians() }, done));
                }
                ui.label(egui::RichText::new(t("notice.view_hint")).size(11.0).color(MUTED));
                // the cover and the chapter openings are one page each: no scope to choose
                if v.on_step_page && !v.on_mount {
                    let choices = [Scope::Step, Scope::Following, Scope::Chapter];
                    let labels = [t("notice.scope_step"), t("notice.scope_following"), t("notice.scope_chapter")];
                    let current = choices.iter().position(|s| s == scope).unwrap_or(0);
                    if let Some(i) = segmented(ui, &[(&labels[0], true), (&labels[1], true), (&labels[2], true)], current) {
                        *scope = choices[i];
                    }
                }
                if v.has_prev && widgets::secondary_button(ui, &t("notice.copy_prev_view"), 276.0) {
                    act.copy_prev = true;
                }
                ui.horizontal(|ui| {
                    // the picture on the model is one of a kind: no reach to choose
                    let reach = if v.on_mount { Scope::Step } else { *scope };
                    if widgets::primary_button(ui, &t("notice.apply"), 134.0) {
                        act.apply = Some((reach, false));
                    }
                    if widgets::secondary_button(ui, &t("notice.reset_view"), 134.0) {
                        act.apply = Some((reach, true));
                    }
                });
            });
            let added = info.added.clone();
            let mut fade = notice.layout.fade * 100.0;
            let auto_arrows = notice.layout.auto_arrows;
            let mut fade_changed = false;
            let spec = notice.spec_mut(*step);
            card(ui, &t("notice.card_render"), |ui| {
                let mut highlighted = !spec.highlight.is_empty();
                if switch_row(ui, &t("notice.highlight_new"), &mut highlighted) {
                    spec.highlight = if highlighted { added } else { vec![] };
                    act.changed = true;
                }
                // What is drawn: the author's arrows, or else the helper arrows (unless this step has none).
                let mut arrows = !spec.no_arrows && (!spec.arrows.is_empty() || auto_arrows);
                if switch_row(ui, &t("notice.arrows_dashes"), &mut arrows) {
                    spec.no_arrows = !arrows;
                    if arrows {
                        // with no helper arrows the author's own start zero-length: the caller aims them at the step's parts
                        if !auto_arrows && spec.arrows.is_empty() {
                            spec.arrows = vec![tessera_stage::Arrow { from: [0.0; 3], to: [0.0; 3], dashed: false }];
                        }
                    } else {
                        spec.arrows.clear();
                    }
                    act.changed = true;
                }
                // the helper arrows are always dotted; the author's can be either
                if arrows && !spec.arrows.is_empty() {
                    let mut dashed = spec.arrows.iter().all(|a| a.dashed);
                    if switch_row(ui, &t("notice.dashed"), &mut dashed) {
                        spec.arrows.iter_mut().for_each(|a| a.dashed = dashed);
                        act.changed = true;
                    }
                }
                act.changed |= switch_row(ui, &t("notice.callout_parts"), &mut spec.callout);
                // The fade belongs to the whole notice, but it is the look of a step that it changes.
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(t("notice.fade_label")).size(12.0).color(MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(format!("{fade:.0} %")).size(11.0).color(TEXT));
                        ui.spacing_mut().slider_width = 110.0;
                        fade_changed = widgets::slider(ui, egui::Slider::new(&mut fade, 5.0..=100.0).show_value(false)).changed();
                    });
                });
            });
            if fade_changed {
                notice.layout.fade = fade / 100.0;
                act.changed = true;
            }
            let spec = notice.spec_mut(*step);
            card(ui, &t("notice.card_sub"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(t("notice.multiplier")).size(12.0).color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut mult = spec.multiplier.unwrap_or(1);
                        if ui.add(egui::DragValue::new(&mut mult).range(1..=99).prefix("×")).changed() {
                            spec.multiplier = (mult > 1).then_some(mult);
                            act.changed = true;
                        }
                    });
                });
                for s in &info.sub_assemblies {
                    ui.label(egui::RichText::new(ta("notice.sub_source", &[&s.name, &s.count.to_string()])).size(12.0).color(TEXT2));
                }
            });
            // The chapter the step is in, whose title the author can change.
            if let Some(c) = v.chapters.iter().find(|c| c.first_step <= *step && *step <= c.last_step) {
                card(ui, &t("notice.card_chapter"), |ui| {
                    ui.label(egui::RichText::new(ta("notice.chapter_steps", &[&c.first_step.to_string(), &c.last_step.to_string()])).size(12.0).color(MUTED));
                    let mut title = notice.chapter_titles.get(&c.first_step).cloned().unwrap_or_else(|| c.name.clone());
                    if ui.add(egui::TextEdit::singleline(&mut title).desired_width(f32::INFINITY)).changed() {
                        if title.trim().is_empty() || title == c.name {
                            notice.chapter_titles.remove(&c.first_step);
                        } else {
                            notice.chapter_titles.insert(c.first_step, title);
                        }
                        act.changed = true;
                    }
                });
            }
        });
    });
    }

    // Middle: the page, which can be zoomed and moved to look at it closely (only on screen: the pages themselves
    // are not changed). Ctrl + wheel or a pinch zooms where the pointer is, the wheel or a drag moves the page.
    egui::CentralPanel::default().frame(egui::Frame::new().fill(widgets::FIELD)).show(ui, |ui| {
        let zoom_id = ui.scope_id().with("page_zoom");
        let mut z: PageZoom = ui.data(|d| d.get_temp(zoom_id)).unwrap_or(PageZoom { level: 1.0, pan: egui::Vec2::ZERO, page: page_idx });
        if z.page != page_idx {
            z.pan = egui::Vec2::ZERO;
            z.page = page_idx;
        }
        let layout_id = ui.scope_id().with("page_layout");
        let mut mode: PageLayout = ui.data(|d| d.get_temp(layout_id)).unwrap_or(PageLayout::One);
        egui::Panel::top("page_head").exact_size(26.0).frame(egui::Frame::new().fill(tessera_studio_ui::tokens::bg::BAR).inner_margin(egui::Margin::symmetric(16, 0))).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if ui.add_enabled(page_idx > 0, egui::Button::new("‹").small()).on_hover_text(t("notice.page_prev")).clicked() {
                    act.select = Some(Select::Page(page_idx - 1));
                }
                ui.label(egui::RichText::new(ta("notice.page_of", &[&(page_idx + 1).to_string(), &v.page_count.to_string()])).size(11.0).color(MUTED));
                if ui.add_enabled(page_idx + 1 < v.page_count, egui::Button::new("›").small()).on_hover_text(t("notice.page_next")).clicked() {
                    act.select = Some(Select::Page(page_idx + 1));
                }
                ui.add_space(14.0);
                for (m, key) in [(PageLayout::One, "notice.layout_one"), (PageLayout::Two, "notice.layout_two"), (PageLayout::Grid, "notice.layout_grid")] {
                    if ui.selectable_label(mode == m, egui::RichText::new(t(key)).size(11.0)).clicked() {
                        mode = m;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("{} · {:.0} %", paper_label(notice), v.scale * 100.0)).size(11.0).color(MUTED));
                    ui.add_space(10.0);
                    if full_button(ui, full).on_hover_text(t(if full { "notice.full_off" } else { "notice.full_on" })).clicked() {
                        ui.data_mut(|d| d.insert_temp(full_id, !full));
                    }
                    ui.add_space(6.0);
                    if ui.small_button(t("notice.fit")).on_hover_text(t("notice.zoom_fit")).clicked() {
                        z.level = 1.0;
                        z.pan = egui::Vec2::ZERO;
                    }
                    ui.add_space(6.0);
                    if ui.small_button("+").on_hover_text(t("notice.zoom_in")).clicked() {
                        z.level = (z.level * 1.25).min(ZOOM_MAX);
                    }
                    if ui.small_button(format!("{:.0} %", z.level * 100.0)).on_hover_text(t("notice.zoom_fit")).clicked() {
                        z.level = 1.0;
                        z.pan = egui::Vec2::ZERO;
                    }
                    if ui.small_button("−").on_hover_text(t("notice.zoom_out")).clicked() {
                        z.level = (z.level / 1.25).max(ZOOM_MIN);
                    }
                    ui.add_space(10.0);
                    lang_ui::language_toggle(ui, &mut act);
                });
            });
        });
        ui.data_mut(|d| d.insert_temp(layout_id, mode));
        let area = ui.available_rect_before_wrap();
        lang_ui::missing_list(ui, area, notice, &v.map.pages, &mut act);
        if mode != PageLayout::One {
            // the zoom works here too: it sizes the pages (ctrl + wheel and pinch as well)
            if ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| area.contains(p)) {
                let delta = ui.input(|i| i.zoom_delta());
                if delta != 1.0 {
                    z.level = (z.level * delta).clamp(ZOOM_MIN, ZOOM_MAX);
                }
            }
            ui.data_mut(|d| d.insert_temp(zoom_id, z));
            several_pages(ui, area, mode, page_idx, v, notice, seen, &mut act, layout_id, z.level);
            return;
        }
        let avail = area.shrink(18.0);
        let painter = ui.painter().with_clip_rect(area);
        // the page's size, and how big it is at "100 %": the whole page in the window
        let page_size = match v.big {
            Some(tex) => tex.size_vec2(),
            None => {
                let [w, h] = notice.layout.size();
                egui::vec2(w as f32, h as f32)
            }
        };
        let fit = (avail.width() / page_size.x).min(avail.height() / page_size.y).max(0.05);
        // zoom (ctrl + wheel, pinch) round the pointer, move (wheel, drag with any button on the page's surround)
        let background = ui.interact(area, zoom_id.with("surround"), egui::Sense::click_and_drag());
        if let Some(pointer) = ui.input(|i| i.pointer.hover_pos()).filter(|p| area.contains(*p)) {
            let (zoom_delta, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
            if zoom_delta != 1.0 {
                let level = (z.level * zoom_delta).clamp(ZOOM_MIN, ZOOM_MAX);
                let ratio = level / z.level;
                let from_centre = pointer - avail.center();
                z.pan = from_centre - (from_centre - z.pan) * ratio;
                z.level = level;
            } else if scroll != egui::Vec2::ZERO {
                z.pan += scroll;
            }
        }
        if background.dragged() {
            z.pan += background.drag_delta();
        }
        if background.double_clicked() {
            z.level = 1.0;
            z.pan = egui::Vec2::ZERO;
        }
        // the page cannot be pushed out of sight
        let reach = (page_size * fit * z.level + avail.size()) / 2.0 - egui::vec2(40.0, 40.0);
        z.pan = egui::vec2(z.pan.x.clamp(-reach.x.max(0.0), reach.x.max(0.0)), z.pan.y.clamp(-reach.y.max(0.0), reach.y.max(0.0)));
        if z.level <= 1.001 {
            z.pan = egui::Vec2::ZERO;
        }
        let k = fit * z.level;
        let r = egui::Rect::from_center_size(avail.center() + z.pan, page_size * k);
        match v.big {
            Some(tex) => {
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                painter.image(tex.id(), r, uv, egui::Color32::WHITE);
                // The step's picture: dragging in it turns the view; while it does, the picture drawn from the new
                // orientation takes the place of the one on the page.
                let shown = v.pic_rect.map(|pr| (None, pr)).into_iter().chain(v.other_pics.iter().map(|&(s, pr)| (Some(s), pr)));
                // the rectangles are in the pixels of the pages the build kept (smaller than the page when the notice is big);
                // the picture on screen may be the page at full size
                let kept = notice.layout.size()[0] as f32 * v.scale;
                let to_tex = if kept > 0.0 { page_size.x / kept } else { 1.0 };
                for (other, pr) in shown {
                    let pic = egui::Rect::from_min_size(r.min + egui::vec2(pr[0] as f32, pr[1] as f32) * (k * to_tex), egui::vec2(pr[2] as f32, pr[3] as f32) * (k * to_tex));
                    if other.is_none() {
                        if let Some(preview) = v.preview {
                            painter.rect_filled(pic, 0.0, egui::Color32::WHITE);
                            painter.image(preview.id(), pic, uv, egui::Color32::WHITE);
                        }
                        // on a page of several, which step the panels speak of
                        if !v.other_pics.is_empty() {
                            painter.rect_stroke(pic, 4.0, egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(0xFF, 0xB3, 0x00, 0x50)), egui::StrokeKind::Inside);
                        }
                    }
                    let id = ui.scope_id().with(("step_picture", pr));
                    let response = ui.interact(pic.intersect(area), id, egui::Sense::click_and_drag());
                    let turning = response.dragged_by(egui::PointerButton::Primary);
                    if response.hovered() || turning {
                        ui.ctx().set_cursor_icon(if turning { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
                        painter.rect_stroke(pic, 4.0, egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(0xFF, 0xB3, 0x00, 0x90)), egui::StrokeKind::Inside);
                    }
                    if turning || response.clicked() {
                        act.pick = other;
                    }
                    if turning {
                        let d = response.drag_delta();
                        act.turn = Some((d.x as f64, d.y as f64));
                    }
                    if response.drag_stopped() {
                        act.turn_done = true;
                        act.pick = other;
                    }
                    // a drag with another button moves the page, even over the picture
                    if response.dragged_by(egui::PointerButton::Middle) || response.dragged_by(egui::PointerButton::Secondary) {
                        z.pan += response.drag_delta();
                    }
                }
            }
            None => {
                // The page is not drawn yet: the blank paper and a note, in the page's proportions.
                painter.rect_filled(r, 2.0, PAPER);
                painter.text(r.center(), egui::Align2::CENTER_CENTER, t("notice.drawing"), egui::FontId::proportional(14.0), egui::Color32::from_rgb(0x99, 0x99, 0x99));
            }
        }
        // a page laid out by hand: its blocks can be picked, moved and resized on the page itself
        if let Some(PageKind::Custom(ci)) = v.map.pages.get(page_idx) {
            custom::custom_overlay(ui, &painter, r, area, notice, *ci, v.block_pics, v.block_crops, &mut act);
        }
        // a floating hint under the page, while a picture of it can be turned
        if v.pic_rect.is_some() {
            let galley = painter.layout_no_wrap(t("notice.turn_hint_float"), egui::FontId::proportional(11.0), MUTED);
            let size = galley.size() + egui::vec2(24.0, 10.0);
            let pill = egui::Rect::from_center_size(egui::pos2(area.center().x, area.bottom() - 34.0), size);
            painter.rect_filled(pill, 10.0, egui::Color32::from_black_alpha(170));
            painter.galley(pill.center() - galley.size() / 2.0, galley, MUTED);
        }
        ui.data_mut(|d| d.insert_temp(zoom_id, z));
    });

    let _ = LINE;
    if let Some(card) = v.export_card {
        export_card(ui, card, &mut act);
    }
    export_window(ui.ctx(), export, v, &mut act);
    act
}

/// The pill that says the pages kept are smaller than asked: in the accent colour, with its reason when pointed at.
fn reduced_pill(ui: &mut egui::Ui, text: String, tip: String) {
    let galley = ui.painter().layout_no_wrap(text, egui::FontId::proportional(11.0), ACCENT);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + egui::vec2(18.0, 6.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 10.0, ACCENT.gamma_multiply(0.18));
    ui.painter().rect_stroke(rect, 10.0, egui::Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ACCENT);
    resp.on_hover_ui(|ui| {
        ui.set_max_width(280.0);
        ui.label(tip);
    });
}

/// The card over the page view while a PDF is written: where it is, and a button to stop.
fn export_card(ui: &mut egui::Ui, (done, total, lang): (usize, usize, &str), act: &mut Actions) {
    let area = ui.max_rect();
    egui::Area::new(egui::Id::NULL.with("export_card")).order(egui::Order::Foreground).fixed_pos(area.center() - egui::vec2(220.0, 90.0)).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).inner_margin(20.0).show(ui, |ui| {
            ui.set_width(440.0);
            ui.label(egui::RichText::new(t("notice.export_card_title")).size(16.0).strong());
            ui.label(egui::RichText::new(ta("notice.export_card_page", &[&done.to_string(), &total.to_string(), lang])).size(12.0).color(MUTED));
            ui.add_space(10.0);
            ui.add(egui::ProgressBar::new(done as f32 / total.max(1) as f32).fill(ACCENT).desired_height(10.0));
            ui.add_space(6.0);
            ui.label(egui::RichText::new(t("notice.export_card_note")).size(11.0).color(MUTED));
            ui.add_space(10.0);
            if ui.button(t("notice.export_cancel")).clicked() {
                act.cancel_export = true;
            }
        });
    });
}

/// One fact of the status bar, in a small rounded pill.
fn status_pill(ui: &mut egui::Ui, text: String) {
    let galley = ui.painter().layout_no_wrap(text, egui::FontId::proportional(11.0), MUTED);
    let (rect, _) = ui.allocate_exact_size(galley.size() + egui::vec2(18.0, 6.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 10.0, ui.visuals().widgets.inactive.bg_fill);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, MUTED);
}

/// How the middle of the page view shows the notice.
#[derive(Clone, Copy, PartialEq)]
enum PageLayout {
    One,
    Two,
    Grid,
}

/// Two pages side by side (the current one and the next), or every page of the notice in a grid. A double click on a
/// page of the grid opens it alone.
#[allow(clippy::too_many_arguments)]
fn several_pages(ui: &mut egui::Ui, area: egui::Rect, mode: PageLayout, page_idx: usize, v: &View, notice: &Notice, seen: &mut Seen, act: &mut Actions, layout_id: egui::Id, zoom: f32) {
    let [pw, ph] = notice.layout.size();
    let aspect = pw as f32 / ph as f32;
    let avail = area.shrink(18.0);
    let thumb = |i: usize| v.thumbs.get(i).and_then(|t| t.as_ref());
    if mode == PageLayout::Two {
        // the pair is the current page and the next
        seen.two = true;
        let k = ((avail.width() - 12.0) / 2.0 / pw as f32).min(avail.height() / ph as f32).max(0.05) * zoom;
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(area));
        ui.set_clip_rect(area);
        let size = egui::vec2(pw as f32, ph as f32) * k;
        let left = egui::Rect::from_center_size(avail.center() - egui::vec2(size.x / 2.0 + 6.0, 0.0), size);
        for (n, rect) in [left, left.translate(egui::vec2(size.x + 12.0, 0.0))].into_iter().enumerate() {
            let i = page_idx + n;
            if i >= v.page_count {
                break;
            }
            seen.pages.push(i);
            // the page on screen is drawn from its large picture, the other from its thumbnail
            paint_thumb(ui, rect, if i == page_idx { v.big.or(thumb(i)) } else { v.big_next.filter(|(p, _)| *p == i).map(|(_, t)| t).or(thumb(i)) });
            let response = ui.interact(rect, ui.scope_id().with(("two_page", i)), egui::Sense::click());
            if response.clicked() && i != page_idx {
                act.select = Some(Select::Page(i));
            }
            let current = i == page_idx;
            ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(if current { 2.0 } else { 0.0 }, ACCENT), egui::StrokeKind::Outside);
            ui.painter().text(rect.right_bottom() - egui::vec2(8.0, 6.0), egui::Align2::RIGHT_BOTTOM, (i + 1).to_string(), egui::FontId::proportional(14.0), egui::Color32::from_rgb(0x55, 0x55, 0x55));
        }
        return;
    }
    // the grid: columns that fill the width with pages about 150 px wide
    let columns = ((avail.width() / (162.0 / zoom)).floor() as usize).max(1);
    let w = (avail.width() - (columns as f32 - 1.0) * 12.0) / columns as f32;
    let h = w / aspect;
    let rows = v.page_count.div_ceil(columns);
    let mut scrolled = ui.new_child(egui::UiBuilder::new().max_rect(avail));
    egui::ScrollArea::vertical().id_salt("page_grid").auto_shrink([false, false]).show_rows(&mut scrolled, h + 12.0, rows, |ui, range| {
        for row in range {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for i in row * columns..((row + 1) * columns).min(v.page_count) {
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
                    seen.pages.push(i);
                    paint_thumb(ui, rect, thumb(i));
                    if i == page_idx {
                        ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(2.0, ACCENT), egui::StrokeKind::Outside);
                    }
                    ui.painter().text(rect.right_bottom() - egui::vec2(6.0, 4.0), egui::Align2::RIGHT_BOTTOM, (i + 1).to_string(), egui::FontId::proportional(12.0), egui::Color32::from_rgb(0x55, 0x55, 0x55));
                    if response.double_clicked() {
                        act.select = Some(Select::Page(i));
                        ui.data_mut(|d| d.insert_temp(layout_id, PageLayout::One));
                    } else if response.clicked() {
                        act.select = Some(Select::Page(i));
                    }
                }
            });
            ui.add_space(12.0);
        }
    });
}

/// The full-screen toggle, drawn (the default font has no such glyph): four corner marks, pointing out or in.
fn full_button(ui: &mut egui::Ui, on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(24.0, 18.0), egui::Sense::click());
    let fill = if response.hovered() { ui.visuals().widgets.hovered.bg_fill } else { ui.visuals().widgets.inactive.bg_fill };
    ui.painter().rect_filled(rect, 4.0, fill);
    let stroke = egui::Stroke::new(1.3, if on { ACCENT } else { MUTED });
    let c = rect.center();
    let (r, arm) = if on { (3.0, 3.5) } else { (5.0, 3.0) };
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let corner = c + egui::vec2(sx * r, sy * r);
        // out: the marks sit at the corners and open toward the middle; in: they turn to face it
        let d = if on { -1.0 } else { 1.0 };
        ui.painter().line_segment([corner, corner - egui::vec2(sx * arm * d, 0.0)], stroke);
        ui.painter().line_segment([corner, corner - egui::vec2(0.0, sy * arm * d)], stroke);
    }
    response
}
