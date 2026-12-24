//! The guidance card, the list of chapters and the end of a chapter (mock-ups `tuto_A`, `tuto_B`, `tuto_C`, `tuto_D` of figcraft).
//!
//! [`Tutorial`] owns what is shown; the host feeds it a [`Snapshot`] every frame ([`Tutorial::observe`]) and takes what the user asked
//! of the application ([`Tutorial::take_requests`]: a mode to switch to, the model to open).

use super::anchors;
use super::check::Snapshot;
use super::pack::Pack;
use super::player::{Phase, Player};
use crate::i18n::{t, ta};
use crate::shell::ModeId;
use crate::theme::INTER_BOLD_FAMILY;
use crate::tokens::{bg, border, radius, state, text, ACCENT};
use egui::{Align2, Color32, Context, FontFamily, FontId, Order, Pos2, Rect, RichText, Stroke, Vec2};
use std::collections::HashMap;
use std::sync::Arc;

/// What the user asked of the application through the tutorial.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Switch to a mode (`part`: the part editor).
    Mode { mode: ModeId, part: bool },
    /// Open the model of the pack `pack` in a copy of work (the original is never touched).
    /// `chapter`: the model of that chapter rather than the pack's.
    OpenModel { pack: usize, chapter: Option<usize> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    None,
    Chapters,
}

#[derive(Debug, Clone)]
pub struct Tutorial {
    packs: Vec<Arc<Pack>>,
    /// Which pack `player` plays.
    pack: usize,
    player: Option<Player>,
    screen: Screen,
    snapshot: Snapshot,
    requests: Vec<Request>,
    /// Chapters finished, by `(pack id, chapter id)`, and how many of their steps were passed.
    progress: HashMap<(String, String), usize>,
    /// The chapter asked for is waiting for the right mode (and the model).
    waiting_model: bool,
}

impl Default for Tutorial {
    fn default() -> Tutorial {
        Tutorial::new(Pack::bundled())
    }
}

impl Tutorial {
    pub fn new(packs: Vec<Pack>) -> Tutorial {
        let mut t = Tutorial::empty(packs);
        t.progress = load_progress();
        // for development and the captures: `TESSERA_TUTORIAL=<chapter number>` plays that chapter at once, on the model already open
        if let Some(n) = std::env::var("TESSERA_TUTORIAL").ok().and_then(|v| v.parse::<usize>().ok()) {
            if let Some(p) = t.packs.first().cloned() {
                let mut player = Player::new(p);
                player.start_chapter(n.saturating_sub(1));
                t.player = Some(player);
            }
        }
        t
    }

    fn empty(packs: Vec<Pack>) -> Tutorial {
        Tutorial { packs: packs.into_iter().map(Arc::new).collect(), pack: 0, player: None, screen: Screen::None, snapshot: Snapshot::default(), requests: Vec::new(), progress: HashMap::new(), waiting_model: false }
    }

    /// Whether any tutorial window or card is on screen.
    pub fn active(&self) -> bool {
        self.player.is_some() || self.screen != Screen::None
    }

    pub fn packs(&self) -> &[Arc<Pack>] {
        &self.packs
    }

    /// Opens the list of chapters of pack `pack` (Help > Tutorial).
    pub fn open_chapters(&mut self, pack: usize) {
        if pack < self.packs.len() {
            self.pack = pack;
            self.screen = Screen::Chapters;
        }
    }

    /// Plays chapter `chapter` of pack `pack`. The model of the pack is asked for (the host opens it in a copy); the card shows once it is there.
    pub fn start(&mut self, pack: usize, chapter: usize) {
        let Some(p) = self.packs.get(pack) else { return };
        self.pack = pack;
        let mut player = Player::new(p.clone());
        player.start_chapter(chapter);
        player.go_to(self.resume_step(&p, chapter));
        self.player = Some(player);
        self.screen = Screen::None;
        // an editing chapter begins on a fresh (empty) copy; a chapter of the viewer or the notice goes on
        // with the model open (the one the editing chapters built), unless none is
        // a chapter with a model of its own (the notice needs parts) always begins on a copy of it
        let own = p.chapters.get(chapter).is_some_and(|c| c.model.is_some());
        let fresh = own || p.chapters.get(chapter).is_some_and(|c| c.mode == ModeId::Edit) || self.snapshot.mode.is_none();
        if (p.model.is_some() || own) && fresh {
            self.waiting_model = true;
            self.requests.push(Request::OpenModel { pack, chapter: own.then_some(chapter) });
        }
        // a chapter of the part editor begins on a new part, from the start screen too
        if p.chapters.get(chapter).is_some_and(|c| c.part) && !(self.snapshot.mode == Some(ModeId::Edit) && self.snapshot.part_editor) {
            self.requests.push(Request::Mode { mode: ModeId::Edit, part: true });
        }
    }

    /// The step to resume a chapter at: the first one not passed (0 for a chapter never begun or finished).
    fn resume_step(&self, pack: &Pack, chapter: usize) -> usize {
        let Some(c) = pack.chapters.get(chapter) else { return 0 };
        let done = self.progress.get(&(pack.manifest.id.clone(), c.id.clone())).copied().unwrap_or(0);
        if done < c.steps.len() { done } else { 0 }
    }

    /// How far each chapter of `pack` is: `(steps passed, steps in all)`.
    pub fn progress_of(&self, pack: &Pack) -> Vec<(usize, usize)> {
        pack.chapters.iter().map(|c| (self.progress.get(&(pack.manifest.id.clone(), c.id.clone())).copied().unwrap_or(0), c.steps.len())).collect()
    }

    /// Opens the model of pack `pack` for the user to work on, with no tutorial playing ("Open the model").
    pub fn open_model_only(&mut self, pack: usize) {
        if self.packs.get(pack).is_some_and(|p| p.model.is_some()) {
            self.requests.push(Request::OpenModel { pack, chapter: None });
        }
    }

    /// The model asked for is open.
    pub fn model_opened(&mut self) {
        self.waiting_model = false;
    }

    /// Stops the tutorial. The work stays: nothing is lost.
    pub fn quit(&mut self) {
        self.player = None;
        self.screen = Screen::None;
        self.waiting_model = false;
        anchors::set_playing(false);
    }

    /// A tutorial's model is being opened: the start screen is on its way out, not a way back.
    pub fn loading(&self) -> bool {
        self.waiting_model
    }

    pub fn player(&self) -> Option<&Player> {
        self.player.as_ref()
    }

    /// What the host sees of the application this frame.
    pub fn observe(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// Draws what is to be drawn and moves the tutorial on. Call once per frame, after the panels (the anchors are those of the frame).
    pub fn draw(&mut self, ctx: &Context) {
        anchors::set_playing(self.active());
        if !self.active() {
            return;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1) as f64;
        // the shortcuts pressed in this frame (the mode knows the rest)
        self.snapshot.keys = ctx.input(|i| i.events.iter().filter_map(|e| match e { egui::Event::Key { key, pressed: true, repeat: false, .. } => Some(key.name().to_string()), _ => None }).collect());
        if let Some(player) = &mut self.player {
            if !self.waiting_model {
                player.update(&self.snapshot, dt);
            }
        }
        if self.screen == Screen::Chapters {
            self.chapters_window(ctx);
        }
        if self.player.is_some() && !self.waiting_model {
            if self.player.as_ref().is_some_and(|p| p.finished.is_some()) {
                self.finished_window(ctx);
            } else {
                self.card(ctx);
            }
        }
        ctx.request_repaint();
    }

    // ------------------------------------------------------------ the card

    fn card(&mut self, ctx: &Context) {
        let Some(player) = &mut self.player else { return };
        let pack = player.pack.clone();
        let chapter = player.current_chapter().clone();
        let step = player.current_step().clone();
        let phase = player.phase();
        let wrong_mode = self.snapshot.mode.is_some_and(|m| m != chapter.mode) || (chapter.mode == ModeId::Edit && self.snapshot.mode == Some(ModeId::Edit) && self.snapshot.part_editor != chapter.part);
        let width = 430.0;
        let screen = ctx.content_rect();
        let mut close = false;
        let mut go: Option<Go> = None;
        let mut switch: Option<Request> = None;
        let mut open_hint = false;
        let mut hide_hint = false;

        // the highlight of what the step points at, under the card
        anchors::set_focus(if wrong_mode { &[] } else { &step.focus });
        if !wrong_mode {
            highlight(ctx, &step.focus, step.bubble.as_ref().map(|b| (b.anchor.as_str(), pack.text(&b.text))));
        }

        let frame = egui::Frame::new().fill(bg::PANEL).stroke(Stroke::new(1.0, ACCENT)).corner_radius(radius::PANEL).inner_margin(egui::Margin::symmetric(16, 14)).shadow(egui::epaint::Shadow { offset: [0, 10], blur: 28, spread: 0, color: Color32::from_black_alpha(140) });
        let card = egui::Window::new("tutorial_card")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .order(Order::Foreground)
            .frame(frame)
            .fixed_size([width, 0.0])
            .default_pos(Pos2::new(screen.center().x - width / 2.0, screen.bottom() - 330.0))
            .show(ctx, |ui| {
                ui.set_width(width);
                // the head: the badge, the name of the tutorial, close
                ui.horizontal(|ui| {
                    badge(ui, &t("tuto.badge"));
                    ui.label(RichText::new(pack.text(&pack.manifest.title)).size(11.0).color(text::SECONDARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("\u{00D7}").size(16.0).color(text::SECONDARY)).frame(false)).on_hover_text(t("tuto.close")).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} \u{00B7} {}", player.chapter + 1, pack.text(&chapter.title)).to_uppercase()).size(9.5).color(text::DIM));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(ta("tuto.step_of", &[&(player.step + 1).to_string(), &chapter.steps.len().to_string()])).size(10.5).color(text::SECONDARY));
                    });
                });
                progress(ui, chapter.steps.len(), player.step, if step.checks.is_empty() { 0.0 } else { (0..step.checks.len()).filter(|i| player.is_done(*i)).count() as f32 / step.checks.len() as f32 }, phase == Phase::Done);
                ui.add_space(8.0);

                if wrong_mode {
                    let name = if chapter.part { t("mode.edit") } else { t(chapter.mode.key()) };
                    ui.label(RichText::new(ta("tuto.switch_mode", &[&name])).size(12.0).color(text::SOFT));
                    ui.add_space(8.0);
                    if crate::widgets::primary_button(ui, &ta("tuto.switch", &[&name]), 0.0) {
                        switch = Some(Request::Mode { mode: chapter.mode, part: chapter.part });
                    }
                    return;
                }

                ui.label(RichText::new(pack.text(&step.title)).font(FontId::new(15.0, FontFamily::Name(INTER_BOLD_FAMILY.into()))).color(text::MAIN));
                ui.add_space(3.0);
                ui.label(RichText::new(pack.text(&step.text)).size(12.0).color(text::SECONDARY));
                if !step.checks.is_empty() {
                    ui.add_space(8.0);
                    for (i, c) in step.checks.iter().enumerate() {
                        if let Some(label) = &c.label {
                            ui.horizontal(|ui| {
                                tick(ui, player.is_done(i));
                                let count = c.condition.progress(&self.snapshot).filter(|_| !player.is_done(i)).map_or_else(String::new, |(n, all)| format!("  ({n}/{all})"));
                                ui.label(RichText::new(format!("{}{count}", pack.text(label))).size(12.0).color(if player.is_done(i) { text::SOFT } else { text::SECONDARY }));
                            });
                        }
                    }
                }
                if phase == Phase::Hint {
                    if let Some(h) = &step.hint {
                        ui.add_space(8.0);
                        egui::Frame::new().fill(Color32::from_rgba_unmultiplied(0xFF, 0xB3, 0x00, 28)).stroke(Stroke::new(1.0, ACCENT.gamma_multiply(0.5))).corner_radius(radius::CARD).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                            ui.set_width(width - 52.0);
                            ui.label(RichText::new(pack.text(h)).size(11.5).color(text::MAIN));
                        });
                    }
                }
                if !step.focus.is_empty() && step.focus.iter().all(|a| anchors::find(ctx, a).is_none()) {
                    ui.add_space(6.0);
                    ui.label(RichText::new(t("tuto.anchor_missing")).size(11.0).color(state::WARN));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if step.hint.is_some() {
                        let (label, on) = if phase == Phase::Hint { (t("tuto.hint_hide"), true) } else { (t("tuto.hint_show"), false) };
                        if ui.add(egui::Button::new(RichText::new(label).size(11.5).color(ACCENT)).frame(false)).clicked() {
                            if on {
                                hide_hint = true;
                            } else {
                                open_hint = true;
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if player.can_next() {
                            if crate::widgets::primary_button(ui, &format!("{} \u{2192}", t("tuto.next")), 0.0) {
                                go = Some(Go::Next);
                            }
                        } else if crate::widgets::tertiary_button(ui, &t("tuto.skip"), 0.0) {
                            go = Some(Go::Skip);
                        }
                        if player.step > 0 && crate::widgets::tertiary_button(ui, &format!("\u{2190} {}", t("tuto.prev")), 0.0) {
                            go = Some(Go::Previous);
                        }
                    });
                });
            });
        // above the pulsing ring of the control it points at
        if let Some(r) = card {
            ctx.move_to_top(r.response.layer_id);
        }

        if open_hint {
            player.open_hint();
        }
        if hide_hint {
            player.hint_open = false;
        }
        match go {
            Some(Go::Next | Go::Skip) => {
                let steps_before = player.step + 1;
                let key = (pack.manifest.id.clone(), chapter.id.clone());
                let e = self.progress.entry(key).or_insert(0);
                *e = (*e).max(steps_before);
                save_progress(&self.progress);
                player.next();
            }
            Some(Go::Previous) => player.previous(),
            None => {}
        }
        if let Some(r) = switch {
            self.requests.push(r);
        }
        if close {
            self.quit();
        }
    }

    // ------------------------------------------------------------ chapters

    fn chapters_window(&mut self, ctx: &Context) {
        let Some(pack) = self.packs.get(self.pack).cloned() else { return };
        // the veil under the window
        let screen = ctx.content_rect();
        ctx.layer_painter(egui::LayerId::new(Order::Middle, super::id("tessera_tutorial_veil"))).rect_filled(screen, 0.0, Color32::from_black_alpha(150));
        let mut start: Option<usize> = None;
        let mut again: Option<usize> = None;
        let mut quit = false;
        let mut restart = false;
        let mut close = false;
        let frame = egui::Frame::new().fill(bg::PANEL).stroke(Stroke::new(1.0, border::PANEL)).corner_radius(radius::DIALOG).inner_margin(egui::Margin::same(18)).shadow(egui::epaint::Shadow { offset: [0, 12], blur: 36, spread: 0, color: Color32::from_black_alpha(160) });
        egui::Window::new("tutorial_chapters").title_bar(false).resizable(false).collapsible(false).order(Order::Foreground).frame(frame).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size([560.0, 0.0]).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.horizontal(|ui| {
                badge(ui, &t("tuto.badge"));
                ui.label(RichText::new(pack.text(&pack.manifest.title)).font(FontId::new(16.0, FontFamily::Name(INTER_BOLD_FAMILY.into()))).color(text::MAIN));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("\u{00D7}").size(16.0).color(text::SECONDARY)).frame(false)).clicked() {
                        close = true;
                    }
                    ui.label(RichText::new(ta("tuto.steps_total", &[&pack.step_count().to_string()])).size(11.0).color(text::SECONDARY));
                });
            });
            ui.add_space(2.0);
            ui.label(RichText::new(format!("{}  \u{00B7}  {}", pack.text(&pack.manifest.summary), ta("tuto.minutes", &[&pack.manifest.minutes.to_string()]))).size(11.5).color(text::SECONDARY));
            ui.add_space(10.0);
            for (i, c) in pack.chapters.iter().enumerate() {
                let done = self.progress.get(&(pack.manifest.id.clone(), c.id.clone())).copied().unwrap_or(0);
                let all = done >= c.steps.len();
                let current = self.player.as_ref().is_some_and(|p| p.chapter == i && p.finished.is_none());
                let row = egui::Frame::new().fill(if current { Color32::from_rgba_unmultiplied(0xFF, 0xB3, 0x00, 20) } else { bg::HEADER }).stroke(Stroke::new(1.0, if current { ACCENT } else { Color32::TRANSPARENT })).corner_radius(radius::PANEL).inner_margin(egui::Margin::symmetric(14, 10));
                row.show(ui, |ui| {
                    ui.set_width(560.0 - 36.0 - 28.0);
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
                        if all {
                            ui.painter().circle_filled(rect.center(), 11.0, state::OK);
                            check_mark(ui.painter(), rect.center(), 5.0, text::ON_ACCENT);
                        } else {
                            ui.painter().circle_stroke(rect.center(), 10.5, Stroke::new(1.0, text::DIM));
                            ui.painter().text(rect.center(), Align2::CENTER_CENTER, (i + 1).to_string(), FontId::proportional(11.0), text::SECONDARY);
                        }
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(pack.text(&c.title)).size(13.0).strong().color(text::MAIN));
                                mode_badge(ui, &if c.part { t("mode.edit") } else { t(c.mode.key()) });
                            });
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 4.0), egui::Sense::hover());
                            segments(ui.painter(), rect, c.steps.len(), done);
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let label = if all { t("tuto.review") } else if done > 0 || current { t("tuto.resume") } else { t("tuto.start") };
                            let clicked = if current || (done > 0 && !all) { crate::widgets::primary_button(ui, &label, 92.0) } else { crate::widgets::tertiary_button(ui, &label, 92.0) };
                            if clicked {
                                start = Some(i);
                            }
                            // a chapter begun or finished can be played again from its first step, on a fresh model
                            if (done > 0 || current) && ui.add(egui::Button::new(RichText::new(t("tuto.restart_chapter")).size(11.5).color(text::SECONDARY)).frame(false)).on_hover_text(t("tuto.restart_chapter_tip")).clicked() {
                                again = Some(i);
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if let Some(url) = &pack.manifest.doc_url {
                    if ui.add(egui::Button::new(RichText::new(t("tuto.docs")).size(11.5).color(ACCENT)).frame(false)).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.player.is_some() {
                        if ui.add(egui::Button::new(RichText::new(t("tuto.quit")).size(11.5).color(text::SECONDARY)).frame(false)).clicked() {
                            quit = true;
                        }
                    }
                    if ui.add(egui::Button::new(RichText::new(t("tuto.restart")).size(11.5).color(text::SECONDARY)).frame(false)).clicked() {
                        restart = true;
                    }
                });
            });
        });
        if let Some(i) = again {
            if let Some(c) = pack.chapters.get(i) {
                self.progress.remove(&(pack.manifest.id.clone(), c.id.clone()));
                save_progress(&self.progress);
            }
            self.start(self.pack, i);
        }
        if let Some(i) = start {
            // a chapter of another mode: the card asks for the switch itself
            let at = self.resume_step(&pack, i);
            // a chapter begun from its first step starts on a fresh copy of the model (empty): what an earlier chapter put there is gone
            if at > 0 && self.player.as_ref().is_some_and(|p| Arc::ptr_eq(&p.pack, &pack)) && self.snapshot.mode.is_some() {
                if let Some(p) = &mut self.player {
                    p.start_chapter(i);
                    p.go_to(at);
                }
                self.screen = Screen::None;
            } else {
                self.start(self.pack, i);
            }
        }
        if restart {
            self.progress.retain(|k, _| k.0 != pack.manifest.id);
            save_progress(&self.progress);
            self.start(self.pack, 0);
        }
        if quit {
            self.quit();
        }
        if close {
            self.screen = Screen::None;
        }
    }

    // ------------------------------------------------------------ end of a chapter

    fn finished_window(&mut self, ctx: &Context) {
        let Some(player) = &self.player else { return };
        let Some(summary) = player.finished else { return };
        let pack = player.pack.clone();
        let chapter = player.current_chapter().clone();
        let next = player.next_chapter();
        let key = (pack.manifest.id.clone(), chapter.id.clone());
        self.progress.insert(key, chapter.steps.len());
        save_progress(&self.progress);
        let mut to_next = false;
        let mut to_list = false;
        let frame = egui::Frame::new().fill(bg::PANEL).stroke(Stroke::new(1.0, border::PANEL)).corner_radius(radius::DIALOG).inner_margin(egui::Margin::same(22)).shadow(egui::epaint::Shadow { offset: [0, 12], blur: 36, spread: 0, color: Color32::from_black_alpha(160) });
        egui::Window::new("tutorial_done").title_bar(false).resizable(false).collapsible(false).order(Order::Foreground).frame(frame).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size([380.0, 0.0]).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), egui::Sense::hover());
                ui.painter().circle_stroke(rect.center(), 21.0, Stroke::new(2.0, state::OK));
                check_mark(ui.painter(), rect.center(), 9.0, state::OK);
                ui.add_space(6.0);
                ui.label(RichText::new(t("tuto.done_title")).font(FontId::new(17.0, FontFamily::Name(INTER_BOLD_FAMILY.into()))).color(text::MAIN));
                ui.label(RichText::new(pack.text(&chapter.title)).size(11.5).color(text::SECONDARY));
            });
            ui.add_space(12.0);
            egui::Frame::new().fill(bg::FIELD).corner_radius(radius::CARD).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(380.0 - 44.0 - 28.0);
                ui.columns(3, |c| {
                    stat(&mut c[0], &t("tuto.stat_steps"), &format!("{0} / {0}", summary.steps));
                    stat(&mut c[1], &t("tuto.stat_time"), &format!("{} min {:02}", (summary.seconds / 60.0) as u32, (summary.seconds % 60.0) as u32));
                    stat(&mut c[2], &t("tuto.stat_hints"), &summary.hints.to_string());
                });
            });
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if crate::widgets::tertiary_button(ui, &t("tuto.all_chapters"), 0.0) {
                    to_list = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if next.is_some() && crate::widgets::primary_button(ui, &format!("{} \u{2192}", t("tuto.next_chapter")), 0.0) {
                        to_next = true;
                    }
                });
            });
        });
        if to_next {
            if let Some(i) = next {
                self.start(self.pack, i);
            }
        }
        if to_list {
            self.screen = Screen::Chapters;
            if let Some(p) = &mut self.player {
                p.finished = None;
            }
            self.player = None;
        }
    }
}

enum Go {
    Next,
    Skip,
    Previous,
}

// ---------------------------------------------------------------- pieces

fn badge(ui: &mut egui::Ui, label: &str) {
    egui::Frame::new().fill(ACCENT).corner_radius(3).inner_margin(egui::Margin::symmetric(5, 1)).show(ui, |ui| {
        ui.label(RichText::new(label.to_uppercase()).size(8.5).strong().color(text::ON_ACCENT));
    });
}

fn mode_badge(ui: &mut egui::Ui, label: &str) {
    egui::Frame::new().fill(Color32::from_rgba_unmultiplied(0x8E, 0xA2, 0xFF, 36)).corner_radius(3).inner_margin(egui::Margin::symmetric(5, 1)).show(ui, |ui| {
        ui.label(RichText::new(label.to_uppercase()).size(8.0).strong().color(border::FLOAT));
    });
}

fn stat(ui: &mut egui::Ui, caption: &str, value: &str) {
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(caption.to_uppercase()).size(8.5).color(text::DIM));
        ui.label(RichText::new(value).size(15.0).strong().color(text::MAIN));
    });
}

/// A round tick box: a ring, or a green disc with a tick.
fn tick(ui: &mut egui::Ui, done: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
    if done {
        ui.painter().circle_filled(rect.center(), 7.5, state::OK);
        check_mark(ui.painter(), rect.center(), 3.5, text::ON_ACCENT);
    } else {
        ui.painter().circle_stroke(rect.center(), 7.0, Stroke::new(1.2, text::DIM));
    }
}

/// A tick drawn with two segments (the default font has no tick).
fn check_mark(p: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let s = Stroke::new((r * 0.38).max(1.4), color);
    let a = c + Vec2::new(-r * 0.9, r * 0.05);
    let b = c + Vec2::new(-r * 0.25, r * 0.7);
    let d = c + Vec2::new(r * 0.95, -r * 0.6);
    p.line_segment([a, b], s);
    p.line_segment([b, d], s);
}

/// The bar of a chapter: one segment per step, amber for the ones passed, the current one filled as far as its conditions are validated.
fn progress(ui: &mut egui::Ui, steps: usize, current: usize, fraction: f32, ready: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), egui::Sense::hover());
    let gap = 4.0;
    let w = (rect.width() - gap * (steps as f32 - 1.0)) / steps as f32;
    for i in 0..steps {
        let r = Rect::from_min_size(Pos2::new(rect.left() + i as f32 * (w + gap), rect.top()), Vec2::new(w, 4.0));
        ui.painter().rect_filled(r, 2.0, Color32::from_rgb(0x3A, 0x3D, 0x47));
        let fill = if i < current { 1.0 } else if i == current { if ready { 1.0 } else { fraction * 0.5 } } else { 0.0 };
        if fill > 0.0 {
            ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(w * fill, 4.0)), 2.0, ACCENT);
        }
    }
}

/// The same bar, small, for the list of chapters.
fn segments(p: &egui::Painter, rect: Rect, steps: usize, done: usize) {
    let gap = 3.0;
    let w = (rect.width() - gap * (steps as f32 - 1.0)) / steps as f32;
    for i in 0..steps {
        let r = Rect::from_min_size(Pos2::new(rect.left() + i as f32 * (w + gap), rect.top()), Vec2::new(w, rect.height()));
        p.rect_filled(r, 2.0, if i < done { ACCENT } else { Color32::from_rgb(0x3A, 0x3D, 0x47) });
    }
}

/// The pulsing ring on what the step points at, and the bubble beside it.
fn highlight(ctx: &Context, focus: &[String], bubble: Option<(&str, String)>) {
    let t = ctx.input(|i| i.time) as f32;
    let pulse = (t * 3.2).sin() * 0.5 + 0.5;
    // a real area (not a bare layer): its place in the stack is kept, and the card is moved above it
    egui::Area::new(super::id("tessera_tutorial_highlight")).order(Order::Foreground).fixed_pos(Pos2::ZERO).interactable(false).show(ctx, |ui| {
    ui.set_clip_rect(ctx.content_rect());
    let painter = ui.painter().clone();
    for name in focus {
        if let Some(rect) = anchors::find(ctx, name) {
            let r = rect.expand(3.0 + pulse * 2.0);
            painter.rect_stroke(r, radius::BUTTON + 2, Stroke::new(2.0, ACCENT.gamma_multiply(0.55 + 0.45 * pulse)), egui::StrokeKind::Outside);
        }
    }
    if let Some((anchor, text_)) = bubble {
        if let Some(rect) = anchors::find(ctx, anchor) {
            let font = FontId::proportional(11.5);
            let galley = painter.layout_no_wrap(text_, font, text::ON_ACCENT);
            let size = galley.size() + Vec2::new(20.0, 12.0);
            let screen = ctx.content_rect();
            // beside the element, inside the window
            let at = Pos2::new((rect.center().x - size.x / 2.0).clamp(screen.left() + 8.0, screen.right() - size.x - 8.0), (rect.top() + 14.0).clamp(screen.top() + 8.0, screen.bottom() - size.y - 8.0));
            let b = Rect::from_min_size(at, size);
            painter.rect_filled(b, 6.0, ACCENT);
            painter.galley(b.min + Vec2::new(10.0, 6.0), galley, text::ON_ACCENT);
        }
    }
    });
}

// ---------------------------------------------------------------- progress

/// The steps passed in each chapter, as the preferences kept them (nothing in a browser).
fn load_progress() -> HashMap<(String, String), usize> {
    crate::config::Settings::load().tutorial.into_iter().map(|(pack, chapter, n)| ((pack, chapter), n)).collect()
}

/// Keeps the progress in the preferences, next to what they already hold.
fn save_progress(progress: &HashMap<(String, String), usize>) {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    let mut settings = crate::config::Settings::load();
    let mut all: Vec<(String, String, usize)> = progress.iter().map(|((p, c), n)| (p.clone(), c.clone(), *n)).collect();
    all.sort();
    settings.tutorial = all;
    let _ = settings.save();
}
