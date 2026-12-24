//! What the panels are given, and the top and status bars around them.

use super::*;

/// Lays the panels out. Returns the actions requested and the free area for the 3D view (points).
pub(super) fn draw(ctx: &egui::Context, input: egui::RawInput, p: &mut Panels) -> (egui::FullOutput, Vec<Action>, [f32; 4]) {
    let mut actions = Vec::new();
    let mut viewport = [0.0; 4];
    let output = ctx.run_ui(input, |ui| {
        crate::perf::overlay(ui.ctx());
        // with a head over the window, the name and Save are there; without one (a single-mode window) they are here
        let headed = p.shell.as_ref().is_some_and(|s| s.enabled);
        if let Some(sh) = p.shell.as_deref_mut() {
            sh.disabled = &[];
            sh.model_name = p.title.trim_end_matches(" *").to_string();
            sh.model_dirty = p.title.ends_with(" *");
            crate::shell::bar(ui, sh, Some(&mut *p.dock));
        }
        if let Some(save) = p.save.as_deref_mut() {
            save.window(ui.ctx());
        }
        tessera_studio_ui::topbar::actions(ui, "top", |ui| {
            {
                if !headed {
                    tessera_studio_ui::topbar::title(ui, &p.title);
                    tessera_studio_ui::topbar::separator(ui);
                }
                if tessera_studio_ui::topbar::button(ui, &t("top.undo"), p.can_undo, false) {
                    actions.push(Action::Undo);
                }
                if tessera_studio_ui::topbar::button(ui, &t("top.redo"), p.can_redo, false) {
                    actions.push(Action::Redo);
                }
                if cfg!(target_arch = "wasm32") && tessera_studio_ui::topbar::button(ui, &t("top.open"), true, false) {
                    actions.push(Action::Open);
                }
                if !headed && tessera_studio_ui::topbar::button(ui, &t("top.save"), true, true) {
                    actions.push(Action::Save);
                }
                tessera_studio_ui::topbar::muted(ui, tn("me.parts", p.parts, &[]));
                if let Some((file, mut text)) = p.state.renaming.take() {
                    let field = ui.add(egui::TextEdit::singleline(&mut text).desired_width(180.0));
                    let confirmed = tessera_studio_ui::topbar::button(ui, "OK", true, true) || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    if confirmed {
                        actions.push(Action::Rename(file, text));
                    } else if !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        field.request_focus();
                        p.state.renaming = Some((file, text));
                    }
                }
                // the parts the model brings with it are not files to edit
                let part = |n: &str| n.to_lowercase().ends_with(".dat");
                if p.files.iter().filter(|n| !part(n)).count() > 1 {
                    tessera_studio_ui::topbar::separator(ui);
                    let name = |i: usize| if i == 0 || p.files[i].is_empty() { t("me.main_model") } else { p.files[i].clone() };
                    let here = p.file_diffs.get(p.active_file).copied().unwrap_or(0);
                    let selected = if here > 0 { format!("{}  ·  {here}", name(p.active_file)) } else { name(p.active_file) };
                    egui::ComboBox::from_id_salt("file").selected_text(selected).show_ui(ui, |ui| {
                        for i in (0..p.files.len()).filter(|&i| !part(&p.files[i])) {
                            let label = if p.unplaced.contains(&i) { ta("me.unplaced", &[&name(i)]) } else { name(i) };
                            ui.horizontal(|ui| {
                                if ui.selectable_label(i == p.active_file, label).clicked() && i != p.active_file {
                                    actions.push(Action::SetFile(i));
                                }
                                // the differences with the draft this file holds
                                if let Some(n) = p.file_diffs.get(i).copied().filter(|&n| n > 0) {
                                    ui.label(egui::RichText::new(n.to_string()).small().strong().color(egui::Color32::from_rgb(0xFF, 0xB3, 0x00)));
                                }
                                // rename: a pencil, not for the parts, and not while the draft is compared
                                let named = i > 0 || p.files.first().is_some_and(|n| !n.is_empty());
                                if named {
                                    let pencil = ui.add_enabled(!p.comparing, egui::Button::new("").frame(false).min_size(egui::vec2(18.0, 18.0))).on_hover_text(t("me.rename"));
                                    let (c, w) = (pencil.rect.center(), if pencil.hovered() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() });
                                    ui.painter().line_segment([c + egui::vec2(-4.5, 4.5), c + egui::vec2(3.5, -3.5)], egui::Stroke::new(2.5, w));
                                    ui.painter().line_segment([c + egui::vec2(-5.5, 5.5), c + egui::vec2(-4.5, 4.5)], egui::Stroke::new(1.5, w));
                                    if pencil.clicked() {
                                        let name = p.files.get(i).map_or(String::new(), |n| n.trim_end_matches(".ldr").to_string());
                                        p.state.renaming = Some((i, name));
                                        ui.close();
                                    }
                                }
                                if p.placeable.contains(&i) && ui.small_button("+").on_hover_text(t("me.place_file")).clicked() {
                                    actions.push(Action::PlaceFile(i));
                                }
                                if p.unplaced.contains(&i) && ui.small_button("×").on_hover_text(t("me.remove_file")).clicked() {
                                    actions.push(Action::RemoveFile(i));
                                }
                            });
                        }
                        let unused = p.unplaced.iter().filter(|&&i| !part(&p.files[i])).count();
                        if unused > 0 {
                            ui.separator();
                            if ui.button(ta("me.remove_unused", &[&unused.to_string()])).clicked() {
                                actions.push(Action::RemoveUnused);
                            }
                        }
                    });
                    if p.copies > 1 && p.crumbs.is_none() {
                        ui.colored_label(egui::Color32::LIGHT_YELLOW, tn("me.copies", p.copies, &[]));
                    }
                }
            }
        });
        // looking at the draft: the two views and what differs, nothing else
        if let Some(draft) = p.draft.filter(|_| p.comparing) {
            // opaque: the 3D view is drawn behind the egui panels, and must not show through them
            let solid = |ui: &egui::Ui| egui::Frame::new().fill(ui.visuals().window_fill).inner_margin(egui::Margin::symmetric(10, 6));
            egui::Panel::bottom("status").frame(solid(ui)).show(ui, |ui| {
                ui.label(t("compare.hint"));
            });
            let most = (ui.ctx().content_rect().height() * 0.6).max(120.0);
            let diff = egui::Panel::bottom("draft_diff_panel").frame(solid(ui)).resizable(true).default_size(200.0).size_range(80.0..=most).show(ui, |ui| differences(ui, p.changes, draft, p.focus, &mut actions));
            p.timeline.not_shown();
            // the 3D area ends where the panel starts *now*: while its edge is dragged, the layout may be a frame behind
            let mut r = ui.available_rect_before_wrap();
            r.max.y = r.max.y.min(diff.response.rect.min.y).max(r.min.y + 1.0);
            if ui.ctx().input(|i| i.pointer.any_down()) {
                ui.ctx().request_repaint();
            }
            viewport = [r.min.x, r.min.y, r.width(), r.height()];
            let halves = [egui::Rect::from_min_size(r.min, egui::vec2(r.width() / 2.0, r.height())), egui::Rect::from_min_size(egui::pos2(r.center().x, r.min.y), egui::vec2(r.width() / 2.0, r.height()))];
            let amber = egui::Color32::from_rgb(0xFF, 0xB3, 0x00);
            let hover = ui.ctx().pointer_hover_pos();
            for ((half, key), colour) in halves.iter().zip(["compare.current", "compare.draft"]).zip([egui::Color32::from_gray(200), amber]) {
                let painter = ui.painter_at(*half);
                let date = if key == "compare.current" { &p.dates.0 } else { &p.dates.1 };
                let text = if date.is_empty() { t(key) } else { format!("{} · {date}", t(key)) };
                // a small label with the date: which moment each view shows
                let galley = painter.layout_no_wrap(text, egui::FontId::proportional(12.0), colour);
                let tag = egui::Rect::from_min_size(half.left_bottom() + egui::vec2(10.0, -34.0), galley.size() + egui::vec2(22.0, 8.0));
                painter.rect(tag, 11.0, egui::Color32::from_black_alpha(170), egui::Stroke::new(1.0, colour), egui::StrokeKind::Inside);
                painter.circle_filled(tag.left_center() + egui::vec2(10.0, 0.0), 3.5, colour);
                painter.galley(tag.left_center() + egui::vec2(19.0, -galley.size().y / 2.0), galley, colour);
                // the view under the cursor is outlined
                if hover.is_some_and(|h| half.contains(h)) {
                    painter.rect_stroke(half.shrink(1.0), 0.0, egui::Stroke::new(2.0, colour), egui::StrokeKind::Inside);
                }
            }
            if let Some((c, gv)) = p.focus.and_then(|i| p.changes.0.get(i)).zip(p.gizmo_view) {
                if let Some(at) = c.at.and(p.focus_world) {
                    let ppp = ui.ctx().pixels_per_point();
                    for half in &halves {
                        focus_ring(&ui.painter_at(*half), &gv.camera, *half, ppp, at, sign_look(c.sign).1);
                    }
                }
            }
            // the origin of the model's world in both halves: a slid model shows against it
            if let Some(gv) = p.gizmo_view {
                let ppp = ui.ctx().pixels_per_point();
                for half in &halves {
                    origin_axes(&ui.painter_at(*half), &gv.camera, *half, ppp, gv.ctx.radius.max(100.0) as f64 * 0.35);
                }
            }
            ui.painter().line_segment([egui::pos2(r.center().x, r.min.y), egui::pos2(r.center().x, r.max.y)], egui::Stroke::new(1.0, egui::Color32::from_white_alpha(50)));
            // the choices sit on the views: the draft is dropped from the current one, taken from its own
            for (i, (half, key)) in halves.iter().zip(["recover.discard", "compare.take"]).enumerate() {
                let label = t(key);
                let w = 24.0 + label.chars().count() as f32 * 7.0;
                let at = egui::pos2(half.right() - 12.0 - w, half.top() + 12.0);
                egui::Area::new(egui::Id::NULL.with(("compare_choice", i))).order(egui::Order::Middle).fixed_pos(at).show(ui.ctx(), |ui| {
                    let button = if i == 1 { egui::Button::new(egui::RichText::new(&label).color(egui::Color32::BLACK)).fill(amber) } else { egui::Button::new(&label) };
                    if ui.add(button.min_size(egui::vec2(w, 28.0))).clicked() {
                        actions.push(if i == 1 { Action::TakeDraft } else { Action::IgnoreDraft });
                    }
                });
            }
            return;
        }
        // the options of the tools, on a bar of their own
        tessera_studio_ui::topbar::options(ui, "edit_options", |ui| {
            {
                panels::grid_options(ui, &p.editor, &mut actions);
                ui.separator();
                panels::placement_toggles(ui, p.snap, p.gravity, p.avoid, p.guides);
                if p.editor.tool == panels::Tool::Rotate && p.selected >= 1 {
                    ui.separator();
                    panels::rotation_buttons(ui, p.editor.angle, p.selected, &mut actions);
                }
                if p.editor.tool == panels::Tool::Move {
                    if let Some(props) = &p.editor.props {
                        ui.separator();
                        panels::base_choice(ui, props, &mut actions);
                    }
                    if p.selected >= 2 {
                        ui.separator();
                        panels::align_buttons(ui, p.selected, &mut actions);
                    }
                }
                if p.editor.tool == panels::Tool::Paint {
                    ui.separator();
                    panels::paint_options(ui, p.colors, *p.color, &p.state.recent, &mut actions);
                }
            }
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                if p.hidden > 0 {
                    // a click brings everything back
                    let chip = egui::RichText::new(format!("{} · {}", tn("me.hidden", p.hidden, &[]), t("me.see"))).color(egui::Color32::LIGHT_YELLOW);
                    if ui.button(chip).clicked() {
                        actions.push(Action::ShowAll);
                    }
                    ui.separator();
                }
                if p.overlap > 0 {
                    ui.colored_label(egui::Color32::LIGHT_RED, tn("me.overlap", p.overlap, &[]));
                    ui.separator();
                }
                ui.label(if p.status.is_empty() {
                    t(if cfg!(target_arch = "wasm32") { "me.hint" } else { "me.hint_part" })
                } else {
                    p.status.to_string()
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), crate::perf::status_item);
            });
        });
        p.timeline.not_shown();
        if p.hand && !ui.ctx().is_pointer_over_egui() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        if let Some((text, [x, y])) = &p.readout {
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("edit_readout")));
            let galley = painter.layout_no_wrap(text.clone(), egui::FontId::proportional(12.0), egui::Color32::WHITE);
            let rect = egui::Rect::from_min_size(egui::pos2(x + 16.0, y + 16.0), galley.size() + egui::vec2(16.0, 8.0));
            painter.rect_filled(rect, 4.0, egui::Color32::from_black_alpha(190));
            painter.galley(rect.min + egui::vec2(8.0, 4.0), galley, egui::Color32::WHITE);
        }
        panels::tool_bar(ui, &p.editor, p.selected, &mut actions);
        {
            use crate::dock::{HeaderTab, TabIcon};
            let tabs = [
                HeaderTab { icon: TabIcon::List, key: "me.tab_library" },
                HeaderTab { icon: TabIcon::Cube, key: "me.tab_parts" },
                HeaderTab { icon: TabIcon::Recent, key: "me.tab_recent" },
                HeaderTab { icon: TabIcon::Favorites, key: "me.tab_favorites" },
                HeaderTab { icon: TabIcon::Stock, key: "me.tab_stock" },
            ];
            let active = match p.parts_panel.tab {
                parts::Tab::Library => 0,
                parts::Tab::Parts => 1,
                parts::Tab::Recent => 2,
                parts::Tab::Favorites => 3,
                parts::Tab::Stock => 4,
            };
            p.dock.set_header_tabs("parts", &tabs, active);
            let colour_tabs = [
                HeaderTab { icon: TabIcon::Cube, key: "me.tab_model" },
                HeaderTab { icon: TabIcon::Recent, key: "me.tab_recent" },
                HeaderTab { icon: TabIcon::Favorites, key: "me.tab_favorites" },
                HeaderTab { icon: TabIcon::Palette, key: "me.tab_official" },
            ];
            p.dock.set_header_tabs("palette", &colour_tabs, p.state.palette.tab.index());
        }
        let files = p.files.clone();
        p.dock.show(ui, |ui, id| match id {
                "tree" => panels::tree(ui, &p.editor, p.state, &mut actions),
                "history" => panels::history(ui, p.state, &mut actions),
                "steps" => panels::steps(ui, &p.editor, &mut actions),
                "model" => {
                    let (mut look, mut edges, mut cond) = (p.state.look, f64::from(u8::from(!p.state.hide_edges)), f64::from(u8::from(!p.state.hide_conditional)));
                    tessera_studio_ui::model_panels::model_card(ui, p.editor.counts, &mut look, &mut edges, &mut cond, Some(&mut p.state.placement));
                    (p.state.look, p.state.hide_edges, p.state.hide_conditional) = (look, edges < 0.5, cond < 0.5);
                }
                "header" => panels::file_panel(ui, &p.editor, &files, p.active_file, p.state, &mut actions),
                "properties" => panels::properties(ui, &p.editor, p.state, p.colors, *p.color, &mut actions),
                "palette" => {
                    let shown = p.editor.props.as_ref().map_or(*p.color, |q| q.color);
                    let mut view = palette::PaletteView { colors: p.colors, kinds: &p.state.color_kinds, counts: &p.editor.colors_used, counts_sel: &p.editor.colors_sel, shown, elements: p.state.elements.as_deref(), has_selection: p.editor.props.is_some(), part: p.editor.props.as_ref().filter(|x| x.count == 1).map(|x| x.part.trim_end_matches(".dat").to_string()), can_fix: p.state.elements.is_some(), recent: &p.state.recent, favorites: &mut p.parts_panel.color_favorites, state: &mut p.state.palette };
                    if palette::show(ui, &mut view, &mut actions) {
                        p.parts_panel.save();
                    }
                }
                "parts" => {
                    let mut view = parts::PartsView { palette: p.palette, haystack: p.haystack, filter: &mut *p.filter, state: &mut *p.parts_panel, thumbs: &mut *p.thumbs };
                    parts::show(ui, &mut view, &mut actions);
                }
                _ => {}
        });
        if let Some(n) = p.dock.take_tab_click("palette") {
            p.state.palette.tab = palette::Tab::ALL[n.min(3)];
        }
        if let Some(n) = p.dock.take_tab_click("parts") {
            p.parts_panel.tab = [parts::Tab::Library, parts::Tab::Parts, parts::Tab::Recent, parts::Tab::Favorites, parts::Tab::Stock][n.min(4)];
        }
        if p.state.debug_open {
            panels::debugger(ui, &p.editor, &files, p.active_file, p.colors, p.state, &mut actions);
        }
        // the breadcrumb bar comes before the 3D area is measured: the area starts right under it
        if let Some(c) = &p.crumbs {
            panels::breadcrumb(ui, c, p.editor.ghost_rest, &mut actions);
        }
        let r = ui.available_rect_before_wrap();
        viewport = [r.min.x, r.min.y, r.width(), r.height()];
        tessera_studio_ui::tutorial::anchor(ui.ctx(), "edit.viewport", r);
        p.view.composition = p.shots.looking_comp.as_ref().and_then(|id| p.stage.state.compositions.iter().find(|c| c.id == *id)).map(|c| c.name.clone());
        p.view.show(ui, r, Some(&*p.shots));
        if let Some(draft) = p.draft {
            let text = ta("recover.banner_text", &[&draft.age(), &draft.summary()]);
            let name = p.title.trim_end_matches(" *");
            let buttons = [t("compare.open"), t("recover.yes"), t("recover.no")];
            match crate::recovery::banner(ui.ctx(), r, crate::recovery::Tone::Draft, &ta("recover.banner", &[name]), &text, &buttons, Some(0)) {
                Some(0) => actions.push(Action::CompareDraft(true)),
                Some(1) => actions.push(Action::TakeDraft),
                Some(2) => actions.push(Action::IgnoreDraft),
                _ => {}
            }
        }
        if let Some(gv) = p.gizmo_view.filter(|_| p.shots.looking_comp.is_none()) {
            let ppp = ui.ctx().pixels_per_point();
            if let Some((lo, hi)) = p.bounds {
                tessera_studio_ui::placement_overlay::draw(&ui.painter_at(r), ppp, &gv, lo, hi, &p.state.placement);
            }
            draw_threading(&ui.painter_at(r), ppp, &p.threading);
            if let Some((centre, pg)) = p.part_gizmo {
                crate::part_gizmo::draw(&ui.painter_at(r), ppp, &gv, centre, pg);
            }
        }
    });
    (output, actions, viewport)
}

impl Data {
    /// What the panels show and change.
    pub(super) fn panels<'a>(&'a mut self, over: Overlays<'a>) -> Panels<'a> {
        let file_diffs = self.file_diffs();
        let focus_world = self.focus.and_then(|i| self.changes.0.get(i)).and_then(|c| c.at).map(|at| self.ws.to_world(at));
        let crumbs = self.crumbs();
        let title = self.title();
        let editor = self.editor_view();
        let (selected, hidden) = (self.ws.selection().len(), self.ws.hidden_count());
        let (unplaced, placeable) = (self.ws.ed.doc.unused_files(), self.ws.placeable_files());
        let handles = matches!(self.tool, Tool::Move | Tool::Rotate);
        Panels {
            crumbs,
            file_diffs,
            parts_panel: &mut self.parts_panel,
            thumbs: &mut self.thumbs,
            shell: over.shell,
            save: over.save,
            title,
            palette: &self.palette,
            haystack: &self.haystack,
            colors: &self.colors,
            filter: &mut self.filter,
            color: &mut self.color,
            parts: self.ws.ed.doc.len(),
            files: self.ws.ed.doc.file_names(),
            unplaced,
            placeable,
            active_file: self.ws.ed.doc.active(),
            copies: self.ws.ed.doc.instances_of(self.ws.ed.doc.active()).len(),
            can_undo: self.ws.ed.can_undo(),
            can_redo: self.ws.ed.can_redo(),
            avoid: &mut self.ws.avoid_overlaps,
            gravity: &mut self.ws.gravity,
            snap: &mut self.ws.snap_connections,
            guides: &mut self.ws.guides,
            overlap: over.overlap,
            editor,
            state: &mut self.panels,
            selected,
            hidden,
            status: &self.status,
            stage: &mut self.stage,
            gizmo_view: over.gizmo_view,
            bounds: over.bounds,
            hand: over.hand,
            readout: over.readout,
            part_gizmo: over.gizmo_centre.filter(|_| handles).map(|c| (c, &self.part_gizmo)),
            threading: over.threading,
            dock: &mut self.dock,
            shots: &mut self.shots,
            timeline: &mut self.timeline,
            view: &mut self.view,
            draft: self.draft.as_ref(),
            comparing: self.comparing && self.draft.is_some(),
            changes: &self.changes,
            focus: self.focus,
            focus_world,
            dates: &self.dates,
        }
    }
}

/// The parts that differ in the draft, under the two views: green came, amber changed, red went.
fn differences(ui: &mut egui::Ui, changes: &(Vec<crate::recovery::PieceChange>, usize), draft: &crate::recovery::Draft, focus: Option<usize>, actions: &mut Vec<Action>) {
    use crate::recovery::Sign;
    let (pieces, others) = changes;
    let count = |s: Sign| pieces.iter().filter(|c| c.sign == s).count();
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(t("compare.differences")).strong());
        for (sign, key, colour) in [(Sign::Added, "compare.n_added", egui::Color32::from_rgb(0x3D, 0xDC, 0x84)), (Sign::Changed, "compare.n_changed", egui::Color32::from_rgb(0xFF, 0xB3, 0x00)), (Sign::Removed, "compare.n_removed", egui::Color32::from_rgb(0xFF, 0x6B, 0x6B))] {
            let n = count(sign);
            if n > 0 {
                ui.colored_label(colour, tn(key, n, &[]));
            }
        }
        if *others > 0 {
            ui.weak(tn("compare.others", *others, &[]));
        }
    });
    let _ = draft;
    // everything moved the same way: say it once
    if let Some(d) = crate::recovery::whole_shift(pieces) {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(ta("compare.whole_shift", &[&format!("{:.0}", d[0]), &format!("{:.0}", d[1]), &format!("{:.0}", d[2])])).color(egui::Color32::from_rgb(0xFF, 0xB3, 0x00)));
        ui.weak(t("compare.whole_shift_hint"));
        return;
    }
    egui::ScrollArea::vertical().id_salt("draft_diff").auto_shrink([false, false]).show_rows(ui, 24.0, pieces.len(), |ui, rows| {
        for i in rows {
            let c = &pieces[i];
            let (mark, colour) = sign_look(c.sign);
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), egui::Sense::click());
            let chosen = focus == Some(i);
            if chosen {
                ui.painter().rect(rect, 6.0, colour.gamma_multiply(0.13), egui::Stroke::new(1.0, colour), egui::StrokeKind::Inside);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect, 6.0, egui::Color32::from_white_alpha(10));
            }
            let font = egui::FontId::proportional(12.5);
            ui.painter().text(rect.left_center() + egui::vec2(14.0, 0.0), egui::Align2::CENTER_CENTER, mark, egui::FontId::monospace(13.0), colour);
            ui.painter().text(rect.left_center() + egui::vec2(34.0, 0.0), egui::Align2::LEFT_CENTER, &c.part, font.clone(), ui.visuals().strong_text_color());
            ui.painter().text(rect.left_center() + egui::vec2(150.0, 0.0), egui::Align2::LEFT_CENTER, &c.what, font.clone(), ui.visuals().weak_text_color());
            // the file it is in, when there are several
            if !c.file.is_empty() {
                ui.painter().text(rect.right_center() - egui::vec2(44.0, 0.0), egui::Align2::RIGHT_CENTER, c.file.trim_end_matches(".ldr"), font, egui::Color32::from_rgb(0xFF, 0xB3, 0x00));
            }
            // the little target: frame this part in both views
            if c.at.is_some() {
                let tr = egui::Rect::from_center_size(rect.right_center() - egui::vec2(18.0, 0.0), egui::vec2(20.0, 20.0));
                let hover = ui.rect_contains_pointer(tr);
                target_icon(ui.painter(), tr.center(), if hover || chosen { colour } else { ui.visuals().weak_text_color() });
                if hover {
                    resp.clone().on_hover_text(t("compare.frame"));
                }
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && c.at.is_some() {
                actions.push(Action::FocusPiece(i));
            }
        }
    });
}

fn sign_look(sign: crate::recovery::Sign) -> (&'static str, egui::Color32) {
    use crate::recovery::Sign;
    match sign {
        Sign::Added => ("+", egui::Color32::from_rgb(0x3D, 0xDC, 0x84)),
        Sign::Removed => ("−", egui::Color32::from_rgb(0xFF, 0x6B, 0x6B)),
        Sign::Changed => ("→", egui::Color32::from_rgb(0xFF, 0xB3, 0x00)),
    }
}

/// A target: a ring and four ticks.
fn target_icon(painter: &egui::Painter, c: egui::Pos2, colour: egui::Color32) {
    let stroke = egui::Stroke::new(1.5, colour);
    painter.circle_stroke(c, 5.0, stroke);
    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        painter.line_segment([c + egui::vec2(dx * 7.0, dy * 7.0), c + egui::vec2(dx * 10.0, dy * 10.0)], stroke);
    }
    painter.circle_filled(c, 1.5, colour);
}

/// The ring that marks the chosen part in a view.
fn focus_ring(painter: &egui::Painter, cam: &Camera, rect: egui::Rect, ppp: f32, at: [f64; 3], colour: egui::Color32) {
    let px = [rect.min.x * ppp, rect.min.y * ppp, rect.width() * ppp, rect.height() * ppp];
    let Some(s) = tessera_studio_ui::light_gizmos::project(cam, px, [at[0], -at[1], -at[2]]) else { return };
    let c = egui::pos2(s[0] / ppp, s[1] / ppp);
    painter.circle_stroke(c, 22.0, egui::Stroke::new(3.0, egui::Color32::BLACK.gamma_multiply(0.6)));
    painter.circle_stroke(c, 22.0, egui::Stroke::new(2.0, colour));
    target_icon(painter, c, colour);
}

/// The three axes of LDraw at the origin (X red, Y green, Z blue; Y points down in LDraw), so a model that slid can be seen against them.
fn origin_axes(painter: &egui::Painter, cam: &Camera, rect: egui::Rect, ppp: f32, length: f64) {
    let px = [rect.min.x * ppp, rect.min.y * ppp, rect.width() * ppp, rect.height() * ppp];
    let at = |p: [f64; 3]| tessera_studio_ui::light_gizmos::project(cam, px, p).map(|s| egui::pos2(s[0] / ppp, s[1] / ppp));
    let Some(o) = at([0.0; 3]) else { return };
    for (name, to, col) in [("X", [length, 0.0, 0.0], egui::Color32::from_rgb(0xE5, 0x48, 0x4D)), ("Y", [0.0, -length, 0.0], egui::Color32::from_rgb(0x3D, 0xDC, 0x84)), ("Z", [0.0, 0.0, -length], egui::Color32::from_rgb(0x4C, 0x7D, 0xFF))] {
        let Some(e) = at(to) else { continue };
        painter.line_segment([o, e], egui::Stroke::new(2.0, col));
        painter.text(e + (e - o).normalized() * 8.0, egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(11.0), col);
    }
    painter.circle_filled(o, 4.0, egui::Color32::WHITE);
    painter.circle_stroke(o, 4.0, egui::Stroke::new(1.0, egui::Color32::BLACK));
}
