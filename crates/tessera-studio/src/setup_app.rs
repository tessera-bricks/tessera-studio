//! The window that gets the LDraw library: shown at the first run when none is found, and as the
//! preferences of the library afterwards (`tessera-tools setup`). Desktop only.
//!
//! Three screens: Welcome (download, pick a folder, open the site), Progress (a download running
//! on its own thread, see [`crate::ldraw_setup::Job`]) and Preferences (folder, update, reinstall).

use crate::config::Settings;
use crate::gpu::Win;
use crate::host::{self, Flow, Mode};
use crate::i18n::{t, ta};
use crate::ldraw_setup::{self as setup, Job, Plan, Progress, Stage};
use crate::platform;
use crate::library::{find_ldraw, is_library};
use crate::shell::ModeId;
use egui::{Align, Color32, Layout, RichText};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use winit::event::WindowEvent;

const YELLOW: Color32 = tessera_studio_ui::tokens::ACCENT;
const YELLOW_TEXT: Color32 = tessera_studio_ui::tokens::text::ON_ACCENT;
const MUTED: Color32 = tessera_studio_ui::tokens::text::SECONDARY;
const GREEN: Color32 = tessera_studio_ui::tokens::state::OK;
const RED: Color32 = tessera_studio_ui::tokens::state::CRITICAL;
const CARD: Color32 = tessera_studio_ui::tokens::bg::PANEL;
const LINE: Color32 = tessera_studio_ui::tokens::border::PANEL;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Welcome,
    Progress,
    Prefs,
}

/// Looking for a newer release.
enum Check {
    Idle,
    Running(Receiver<Result<Vec<String>, String>>),
    Done(Result<Vec<String>, String>),
}

/// The pages of the settings, listed on the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    General,
    Performance,
    Library,
    Video,
    Rebrickable,
}

impl Tab {
    const ALL: [Tab; 5] = [Tab::General, Tab::Performance, Tab::Library, Tab::Video, Tab::Rebrickable];

    fn title(self) -> String {
        t(match self {
            Tab::General => "setup.tab_general",
            Tab::Performance => "quality.title",
            Tab::Library => "setup.section_library",
            Tab::Video => "setup.section_ffmpeg",
            Tab::Rebrickable => "setup.section_rb",
        })
    }
}

/// What a click asked for (applied after the frame is drawn).
enum Act {
    Download,
    Choose,
    Tab(Tab),
    Language(usize),
    InvertLook(bool),
    ClearRecent,
    RestartTutorial,
    ShotsChoose,
    ShotsReset,
    OpenSite,
    OpenFolder(PathBuf),
    Cancel,
    Back,
    Update,
    Reinstall,
    OpenApp,
    Close,
    Check(bool),
    FfmpegChoose,
    FfmpegDetect,
    FfmpegReset,
    FfmpegInstall,
    RebrickableChoose,
    RebrickableDownload,
    RebrickableCancel,
    RebrickableRemove,
    RebrickableSite,
    RebrickableMoulds(bool),
}

/// What the preferences know about `ffmpeg`.
struct Ffmpeg {
    /// The program that will be used (chosen, else detected) and its version line.
    found: Option<(PathBuf, String)>,
    /// A path was chosen but it does not start.
    bad: bool,
}

impl Ffmpeg {
    fn detect() -> Ffmpeg {
        let chosen = Settings::load().ffmpeg_path;
        let bad = chosen.as_ref().is_some_and(|p| !platform::ffmpeg_works(p));
        let path = chosen.filter(|_| !bad).or_else(platform::detect_ffmpeg);
        Ffmpeg { found: path.map(|p| { let v = platform::ffmpeg_version(&p).unwrap_or_default(); (p, v) }), bad }
    }
}

const FFMPEG_SITE: &str = "https://ffmpeg.org/download.html";

/// What is left to do once a system panel has answered.
type Then = Box<dyn FnOnce(&mut SetupMode) -> Flow + Send>;

pub struct SetupMode {
    tab: Tab,
    /// The system panel waited for.
    asked: crate::sysdialog::Ask<Then>,
    screen: Screen,
    first_run: bool,
    /// The arguments to start the studio again with, once the library is there.
    relaunch: Vec<String>,
    settings: Settings,
    library: Option<PathBuf>,
    job: Option<Job>,
    updating: bool,
    check: Check,
    message: Option<(String, Color32)>,
    last: Option<Progress>,
    ffmpeg: Ffmpeg,
    /// What the Rebrickable folder of the preferences gives, line by line (read when it changes, not at each frame).
    rebrickable_status: Vec<(String, Color32)>,
    /// The download of the Rebrickable files, while it runs; and how the last one ended.
    rb_job: Option<crate::rebrickable_dl::Job>,
    rb_last: Option<crate::rebrickable_dl::State>,
}

impl SetupMode {
    fn new(first_run: bool, relaunch: Vec<String>) -> SetupMode {
        let settings = Settings::load();
        let library = find_ldraw(None).ok();
        tessera_studio_ui::performance::load();
        let mut mode = SetupMode { tab: Tab::General, screen: if first_run { Screen::Welcome } else { Screen::Prefs }, first_run, relaunch, settings, library, job: None, updating: false, check: Check::Idle, message: None, last: None, ffmpeg: Ffmpeg::detect(), rebrickable_status: Vec::new(), rb_job: None, rb_last: None, asked: Default::default() };
        mode.refresh_rebrickable();
        if !first_run && mode.settings.check_updates {
            mode.start_check();
        }
        mode
    }

    /// Changes a preference and keeps it: read again first, the studio may have written since this window opened.
    fn change(&mut self, edit: impl FnOnce(&mut Settings)) {
        self.settings = Settings::load();
        edit(&mut self.settings);
        if let Err(e) = self.settings.save() {
            self.message = Some((e.to_string(), RED));
        }
    }

    fn start_check(&mut self) {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(setup::fetch_releases());
        });
        self.check = Check::Running(rx);
    }

    fn start_job(&mut self, job: Job, updating: bool) {
        self.job = Some(job);
        self.updating = updating;
        self.message = None;
        self.last = None;
        self.screen = Screen::Progress;
    }

    /// The library is in place: start the studio again (first run) or show the preferences.
    fn library_ready(&mut self, dir: PathBuf) -> Flow {
        self.library = Some(dir);
        self.settings = Settings::load();
        if self.first_run && !self.relaunch.is_empty() {
            return self.open_app();
        }
        self.screen = Screen::Prefs;
        self.check = Check::Idle;
        if self.settings.check_updates {
            self.start_check();
        }
        Flow::Redraw
    }

    fn open_app(&mut self) -> Flow {
        match std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(&self.relaunch).spawn()) {
            Ok(_) => Flow::Exit,
            Err(e) => {
                self.message = Some((format!("{e}"), RED));
                Flow::Redraw
            }
        }
    }

    /// Reads what the background work has finished.
    fn poll(&mut self) -> Flow {
        if let Check::Running(rx) = &self.check {
            if let Ok(result) = rx.try_recv() {
                self.check = Check::Done(result);
            }
        }
        let mut flow = Flow::Idle;
        if let Some(job) = &self.rb_job {
            let state = job.snapshot();
            let finished = state.finished;
            self.rb_last = Some(state.clone());
            flow = Flow::Redraw;
            if finished {
                self.rb_job = None;
                if state.error.is_none() && state.files.iter().all(|f| f.finished) {
                    if let Some(dir) = crate::rebrickable_dl::folder() {
                        self.change(|s| s.rebrickable_dir = Some(dir));
                        self.refresh_rebrickable();
                    }
                }
            }
        }
        let Some(job) = &self.job else { return flow };
        let p = job.snapshot();
        let finished = p.finished();
        self.last = Some(p.clone());
        if !finished {
            return Flow::Redraw;
        }
        match p.stage {
            Stage::Done => {
                self.job = None;
                let dir = p.installed.unwrap_or_default();
                return self.library_ready(dir);
            }
            Stage::Cancelled => {
                self.job = None;
                self.screen = if self.library.is_some() && !self.first_run { Screen::Prefs } else { Screen::Welcome };
            }
            _ => {} // a failure stays on screen until the user goes back
        }
        Flow::Redraw
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.settings.save() {
            self.message = Some((e, RED));
        }
    }

    fn apply(&mut self, act: Act) -> Flow {
        match act {
            Act::Download => self.start_job(Job::install(), false),
            Act::Reinstall => self.start_job(Job::install(), false),
            Act::Update => {
                if let Some(dir) = self.library.clone() {
                    self.start_job(Job::update(dir), true);
                }
            }
            Act::Choose => {
                let dialog = rfd::FileDialog::new().set_title(t("setup.have_title"));
                self.asked.start(move || {
                    let picked = dialog.pick_folder();
                    Box::new(move |m: &mut SetupMode| {
                        let Some(dir) = picked else { return Flow::Redraw };
                        if is_library(&dir) {
                            match setup::save_path(&dir) {
                                Ok(()) => return m.library_ready(dir),
                                Err(e) => m.message = Some((e, RED)),
                            }
                        } else {
                            m.message = Some((ta("setup.not_library", &[&dir.display().to_string()]), RED));
                        }
                        Flow::Redraw
                    }) as Then
                });
            }
            Act::Tab(tab) => {
                self.tab = tab;
                self.message = None;
                return Flow::Redraw;
            }
            Act::Language(i) => {
                tessera_studio_ui::i18n::set_language(i);
                self.change(|s| s.lang = Some(tessera_studio_ui::i18n::LANGUAGES[i].0.to_string()));
                self.refresh_rebrickable();
                return Flow::Redraw;
            }
            Act::InvertLook(on) => self.change(|s| s.invert_look = on),
            Act::ClearRecent => self.change(|s| s.recent.clear()),
            Act::RestartTutorial => self.change(|s| s.tutorial.clear()),
            Act::ShotsReset => self.change(|s| s.shots_dir = None),
            Act::ShotsChoose => {
                let dialog = rfd::FileDialog::new().set_title(t("setup.shots_pick_title"));
                self.asked.start(move || {
                    let picked = dialog.pick_folder();
                    Box::new(move |m: &mut SetupMode| {
                        if let Some(dir) = picked {
                            m.change(|s| s.shots_dir = Some(dir));
                        }
                        Flow::Redraw
                    }) as Then
                });
            }
            Act::OpenSite => setup::open_url(&setup::site()),
            Act::OpenFolder(dir) => {
                let _ = std::fs::create_dir_all(&dir);
                setup::open_path(&dir);
            }
            Act::Cancel => {
                if let Some(job) = &self.job {
                    job.cancel();
                }
            }
            Act::Back => {
                self.job = None;
                self.screen = if self.library.is_some() && !self.first_run { Screen::Prefs } else { Screen::Welcome };
            }
            Act::OpenApp => return self.open_app(),
            Act::Close => return Flow::Exit,
            Act::FfmpegChoose => {
                let dialog = rfd::FileDialog::new().set_title(t("setup.ffmpeg_pick_title"));
                self.asked.start(move || {
                    let picked = dialog.pick_file();
                    Box::new(move |m: &mut SetupMode| {
                        if let Some(file) = picked {
                            m.settings.ffmpeg_path = Some(file);
                            m.save_settings();
                            m.ffmpeg = Ffmpeg::detect();
                        }
                        Flow::Redraw
                    }) as Then
                });
            }
            Act::FfmpegDetect => self.ffmpeg = Ffmpeg::detect(),
            Act::FfmpegReset => {
                self.settings.ffmpeg_path = None;
                self.save_settings();
                self.ffmpeg = Ffmpeg::detect();
            }
            Act::FfmpegInstall => setup::open_url(FFMPEG_SITE),
            Act::RebrickableSite => setup::open_url(&crate::links::get().rebrickable_site),
            Act::RebrickableChoose => {
                let dialog = rfd::FileDialog::new().set_title(t("setup.rb_pick_title"));
                self.asked.start(move || {
                    let picked = dialog.pick_folder();
                    Box::new(move |m: &mut SetupMode| {
                        if let Some(dir) = picked {
                            m.settings.rebrickable_dir = Some(dir);
                            m.save_settings();
                            m.refresh_rebrickable();
                        }
                        Flow::Redraw
                    }) as Then
                });
            }
            Act::RebrickableDownload => {
                let waiting = crate::rebrickable_dl::folder().and_then(|d| crate::rebrickable_dl::wait(&d));
                if waiting.is_none() && self.rb_job.is_none() {
                    crate::update::refresh_links();
                    match crate::rebrickable_dl::start() {
                        Ok(job) => {
                            self.rb_job = Some(job);
                            self.rb_last = None;
                        }
                        Err(e) => self.message = Some((e, RED)),
                    }
                }
            }
            Act::RebrickableCancel => {
                if let Some(job) = &self.rb_job {
                    job.cancel();
                }
            }
            Act::RebrickableRemove => {
                self.settings.rebrickable_dir = None;
                self.save_settings();
                self.refresh_rebrickable();
            }
            Act::RebrickableMoulds(on) => {
                self.settings.rebrickable_moulds = on;
                self.save_settings();
                self.refresh_rebrickable();
            }
            Act::Check(on) => {
                self.settings.check_updates = on;
                if let Err(e) = self.settings.save() {
                    self.message = Some((e, RED));
                }
                if on && matches!(self.check, Check::Idle) {
                    self.start_check();
                }
            }
        }
        Flow::Redraw
    }
}

fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new().fill(CARD).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(tessera_studio_ui::tokens::radius::PANEL).inner_margin(16).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    }).inner
}

fn primary(ui: &mut egui::Ui, label: String) -> bool {
    ui.add(egui::Button::new(RichText::new(label).color(YELLOW_TEXT).strong()).fill(YELLOW).min_size(egui::vec2(200.0, 36.0))).clicked()
}

fn secondary(ui: &mut egui::Ui, label: String) -> bool {
    ui.add(egui::Button::new(label).min_size(egui::vec2(200.0, 36.0))).clicked()
}

/// A row of a card: title and description on the left, a button on the right.
fn action_row(ui: &mut egui::Ui, title: String, desc: String, button: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    let mut clicked = false;
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 240.0);
                ui.label(RichText::new(title).size(15.0).strong());
                ui.label(RichText::new(desc).color(MUTED));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| clicked = button(ui));
        });
    });
    ui.add_space(8.0);
    clicked
}

/// A small filled circle (the default font has no bullet glyph).
fn dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 14.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}

/// The folder link: clicking opens it in the file manager.
fn folder_link(ui: &mut egui::Ui, dir: &std::path::Path) -> bool {
    ui.add(egui::Label::new(RichText::new(dir.display().to_string()).color(YELLOW).underline()).sense(egui::Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(t("setup.open_folder"))
        .clicked()
}

/// The head of the first-run screens: the logo, the title and the steps of the set-up, centred.
fn header(ui: &mut egui::Ui, title: String, sub: Option<String>, step: usize) {
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(60.0, 40.0), egui::Sense::hover());
        let iso = tessera_studio_ui::brandart::Iso { origin: egui::pos2(rect.center().x, rect.top() + 24.0), u: 7.0 };
        tessera_studio_ui::brandart::wall(ui.painter(), &iso);
        ui.add_space(8.0);
        ui.label(RichText::new(title).size(30.0).strong().color(Color32::WHITE));
        if let Some(sub) = sub {
            ui.label(RichText::new(sub).size(14.0).color(MUTED));
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let labels = [t("setup.step_library"), t("setup.step_model")];
            let total: f32 = labels.len() as f32 * 168.0;
            ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
            for (i, label) in labels.into_iter().enumerate() {
                let on = i == step;
                let (rect, _) = ui.allocate_exact_size(egui::vec2(160.0, 26.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 13.0, if on { YELLOW } else { Color32::from_white_alpha(14) });
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(12.0), if on { YELLOW_TEXT } else { MUTED });
            }
        });
        ui.add_space(24.0);
    });
}

fn centered<R>(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) {
    let margin = ((ui.available_width() - width) / 2.0).max(16.0);
    ui.add_space(48.0);
    ui.horizontal_top(|ui| {
        ui.add_space(margin);
        ui.vertical(|ui| {
            ui.set_width(width.min(ui.available_width() - margin));
            add(ui);
        });
    });
}

impl SetupMode {
    fn draw_welcome(&self, ui: &mut egui::Ui) -> Option<Act> {
        let mut act = None;
        header(ui, t("setup.welcome"), Some(t("setup.missing")), 0);
        if action_row(ui, t("setup.dl_title"), t("setup.dl_desc"), |ui| primary(ui, t("setup.dl_button"))) {
            act = Some(Act::Download);
        }
        if action_row(ui, t("setup.have_title"), t("setup.have_desc"), |ui| secondary(ui, t("setup.have_button"))) {
            act = Some(Act::Choose);
        }
        if action_row(ui, t("setup.site_title"), t("setup.site_desc"), |ui| secondary(ui, t("setup.site_button"))) {
            act = Some(Act::OpenSite);
        }
        ui.add_space(8.0);
        if let Some(dir) = setup::install_dir() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("setup.install_dir")).color(MUTED));
                if folder_link(ui, &dir) {
                    act = Some(Act::OpenFolder(dir.clone()));
                }
            });
        }
        ui.label(RichText::new(t("setup.license")).size(12.0).color(MUTED));
        if let Some((m, c)) = &self.message {
            ui.add_space(8.0);
            ui.label(RichText::new(m).color(*c));
        }
        act
    }

    fn draw_progress(&self, ui: &mut egui::Ui) -> Option<Act> {
        let mut act = None;
        let p = self.last.clone().unwrap_or_else(|| self.job.as_ref().map(|j| j.snapshot()).unwrap_or_else(|| Progress { stage: Stage::Checking, item: String::new(), done: 0, total: 0, started: std::time::Instant::now(), release: None, installed: None }));
        let sub = p.release.as_ref().map(|r| ta("setup.version", &[&setup::release_label(r)]));
        header(ui, t(if self.updating { "setup.updating" } else { "setup.installing" }), sub, 0);
        if let Stage::Failed(e) = &p.stage {
            card(ui, |ui| {
                ui.label(RichText::new(ta("setup.failed", &[e])).color(RED));
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if primary(ui, t("setup.retry")) {
                    act = Some(if self.updating { Act::Update } else { Act::Download });
                }
                if secondary(ui, t("setup.back")) {
                    act = Some(Act::Back);
                }
            });
            return act;
        }
        card(ui, |ui| {
            let downloading = p.stage == Stage::Downloading;
            let line = if p.item.is_empty() { t("setup.step_download") } else { ta("setup.downloading", &[&p.item]) };
            ui.horizontal(|ui| {
                ui.label(RichText::new(line).size(15.0).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if downloading && p.total > 0 {
                        ui.label(RichText::new(format!("{} / {}   ·   {}/s", setup::format_bytes(p.done), setup::format_bytes(p.total), setup::format_bytes(p.speed() as u64))).color(MUTED));
                    }
                });
            });
            let fraction = match p.stage {
                Stage::Downloading if p.total > 0 => p.done as f32 / p.total as f32,
                Stage::Extracting if p.total > 0 => p.done as f32 / p.total as f32,
                Stage::Verifying | Stage::Done => 1.0,
                _ => 0.0,
            };
            ui.add(egui::ProgressBar::new(fraction.clamp(0.0, 1.0)).fill(YELLOW).desired_height(12.0));
        });
        ui.add_space(12.0);
        let current = match p.stage {
            Stage::Checking | Stage::Downloading | Stage::Idle => 0,
            Stage::Extracting => 1,
            Stage::Verifying => 2,
            _ => 4,
        };
        for (i, key) in ["setup.step_download", "setup.step_extract", "setup.step_verify", "setup.step_save"].into_iter().enumerate() {
            ui.horizontal(|ui| {
                let (color, state) = match i.cmp(&current) {
                    std::cmp::Ordering::Less => (GREEN, "setup.done"),
                    std::cmp::Ordering::Equal => (YELLOW, "setup.running"),
                    std::cmp::Ordering::Greater => (MUTED, "setup.pending"),
                };
                dot(ui, color);
                ui.label(RichText::new(t(key)).color(if i <= current { Color32::WHITE } else { MUTED }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(t(state)).color(MUTED)));
            });
            ui.add_space(4.0);
        }
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            if secondary(ui, t("setup.cancel")) {
                act = Some(Act::Cancel);
            }
            ui.label(RichText::new(t("setup.cancel_note")).size(12.0).color(MUTED));
        });
        act
    }

    fn refresh_rebrickable(&mut self) {
        let Some(dir) = self.settings.rebrickable_dir.clone() else {
            self.rebrickable_status = Vec::new();
            return;
        };
        let pool = self.settings.rebrickable_moulds;
        self.rebrickable_status = match crate::library::load_rebrickable(&dir, pool) {
            Err(_) => vec![(ta("setup.rb_elements_bad", &[&dir.display().to_string()]), RED)],
            Ok(r) => {
                let mut v = vec![(ta("setup.rb_elements_ok", &[&r.elements.parts().to_string(), &r.elements.pairs.to_string()]), GREEN)];
                v.push(match r.colors_mapped {
                    Some(n) => (ta("setup.rb_map_used", &[&n.to_string()]), GREEN),
                    None => (t("setup.rb_map_missing"), YELLOW),
                });
                v.push(match (r.links, r.pooled) {
                    (Some(n), true) => (ta("setup.rb_rel_used", &[&n.to_string()]), GREEN),
                    (Some(n), false) => (ta("setup.rb_rel_off", &[&n.to_string()]), MUTED),
                    (None, _) => (t("setup.rb_rel_missing"), MUTED),
                });
                v
            }
        };
    }

    /// The line under a page's name in the list, and the colour of its dot (none: nothing to watch).
    fn summary(&self, tab: Tab) -> (String, Option<Color32>) {
        match tab {
            Tab::General => (tessera_studio_ui::i18n::LANGUAGES[tessera_studio_ui::i18n::language()].1.to_string(), None),
            Tab::Performance => (tessera_studio_ui::performance::name(tessera_studio_ui::performance::current()), None),
            Tab::Library => match (self.library.as_deref().and_then(setup::installed_release), &self.library, &self.check) {
                (_, None, _) => (t("setup.invalid"), Some(RED)),
                (installed, _, Check::Done(Ok(releases))) if !matches!(setup::plan(installed.as_deref(), releases), Plan::UpToDate) => (t("setup.tab_update"), Some(YELLOW)),
                (installed, _, _) => (installed.as_deref().map(setup::release_label).unwrap_or_default(), Some(GREEN)),
            },
            Tab::Video => match &self.ffmpeg.found {
                Some(_) => ("ffmpeg".to_string(), Some(GREEN)),
                None => (t("setup.ffmpeg_missing"), Some(RED)),
            },
            Tab::Rebrickable => match &self.settings.rebrickable_dir {
                None => (t("setup.tab_off"), Some(MUTED)),
                Some(_) => {
                    let used = self.rebrickable_status.iter().filter(|(_, c)| *c == GREEN).count();
                    (ta("setup.tab_files", &[&used.to_string()]), Some(if used == 3 { GREEN } else if used == 0 { RED } else { YELLOW }))
                }
            },
        }
    }

    /// The settings (mock-up `33`/`34`): the list of pages on a panel along the left edge, the page on the right.
    fn draw_prefs(&self, ui: &mut egui::Ui) -> Option<Act> {
        let mut act = None;
        let full = ui.max_rect();
        let side = egui::Rect::from_min_size(full.min, egui::vec2(230.0, full.height()));
        ui.painter().rect_filled(side, 0.0, Color32::from_rgb(0x1C, 0x1D, 0x22));
        let mut list = ui.new_child(egui::UiBuilder::new().max_rect(side.shrink2(egui::vec2(10.0, 18.0))).layout(egui::Layout::top_down(Align::Min)));
        list.add_space(2.0);
        list.label(RichText::new(t("setup.title_prefs")).size(16.0).strong().color(Color32::WHITE));
        list.add_space(14.0);
        for tab in Tab::ALL {
            let (info, color) = self.summary(tab);
            let (row, resp) = list.allocate_exact_size(egui::vec2(210.0, 44.0), egui::Sense::click());
            let on = tab == self.tab;
            if on {
                list.painter().rect_filled(row, 8.0, Color32::from_rgb(0x2A, 0x2C, 0x33));
                list.painter().rect_stroke(row, 8.0, egui::Stroke::new(1.0, YELLOW), egui::StrokeKind::Inside);
            } else if resp.hovered() {
                list.painter().rect_filled(row, 8.0, Color32::from_white_alpha(10));
            }
            list.painter().text(row.left_top() + egui::vec2(16.0, 8.0), egui::Align2::LEFT_TOP, tab.title(), egui::FontId::proportional(13.0), if on { Color32::WHITE } else { Color32::from_rgb(0xD0, 0xD2, 0xDC) });
            list.painter().text(row.left_top() + egui::vec2(16.0, 27.0), egui::Align2::LEFT_TOP, info, egui::FontId::proportional(11.0), MUTED);
            if let Some(color) = color {
                list.painter().circle_filled(row.right_center() - egui::vec2(14.0, 0.0), 4.0, color);
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                act = Some(Act::Tab(tab));
            }
            list.add_space(8.0);
        }
        let page = egui::Rect::from_min_max(egui::pos2(full.left() + 262.0, full.top() + 24.0), egui::pos2((full.left() + 262.0 + 740.0).min(full.right() - 24.0), full.bottom() - 16.0));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(page).layout(egui::Layout::top_down(Align::Min)));
        let ui = &mut ui;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(self.tab.title()).size(20.0).strong().color(Color32::WHITE));
            ui.add_space(10.0);
            let asked = match self.tab {
                Tab::General => self.draw_general(ui),
                Tab::Performance => {
                    tessera_studio_ui::performance::controls(ui);
                    None
                }
                Tab::Library => self.draw_library(ui),
                Tab::Video => self.draw_video(ui),
                Tab::Rebrickable => self.draw_rebrickable(ui),
            };
            act = act.take().or(asked);
            if let Some((m, c)) = &self.message {
                ui.add_space(8.0);
                ui.label(RichText::new(m).color(*c));
            }
            let installed = self.library.as_deref().and_then(setup::installed_release);
            if self.first_run && self.library.is_some() {
                ui.add_space(12.0);
                ui.label(RichText::new(ta("setup.finished", &[&installed.as_deref().map(setup::release_label).unwrap_or_default()])).color(GREEN));
                ui.horizontal(|ui| {
                    if !self.relaunch.is_empty() && primary(ui, t("setup.open_app")) {
                        act = Some(Act::OpenApp);
                    }
                    if secondary(ui, t("setup.close")) {
                        act = Some(Act::Close);
                    }
                });
            }
        });
        act
    }

    fn draw_general(&self, ui: &mut egui::Ui) -> Option<Act> {
        use tessera_studio_ui::i18n::{language, LANGUAGES};
        let mut act = None;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(t("setup.language"));
                egui::ComboBox::from_id_salt("language").selected_text(LANGUAGES[language()].1).show_ui(ui, |ui| {
                    for (i, (_, name, _)) in LANGUAGES.iter().enumerate() {
                        if ui.selectable_label(i == language(), *name).clicked() {
                            act = Some(Act::Language(i));
                        }
                    }
                });
            });
            ui.add_space(8.0);
            let mut invert = self.settings.invert_look;
            if ui.checkbox(&mut invert, t("view.invert_look")).changed() {
                act = Some(Act::InvertLook(invert));
            }
            let mut check = self.settings.check_updates;
            if ui.checkbox(&mut check, t("setup.check_at_start")).changed() {
                act = Some(Act::Check(check));
            }
            ui.separator();
            act = self.draw_shots_dir(ui).or(act.take());
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(ta("setup.recent_count", &[&self.settings.recent.len().to_string()]));
                if ui.add_enabled(!self.settings.recent.is_empty(), egui::Button::new(t("setup.recent_clear"))).clicked() {
                    act = Some(Act::ClearRecent);
                }
            });
            ui.horizontal(|ui| {
                ui.label(ta("setup.tutorial_done", &[&self.settings.tutorial.iter().map(|(_, _, n)| n).sum::<usize>().to_string()]));
                if ui.add_enabled(!self.settings.tutorial.is_empty(), egui::Button::new(t("setup.tutorial_restart"))).clicked() {
                    act = Some(Act::RestartTutorial);
                }
            });
            ui.add_space(12.0);
            ui.label(RichText::new(t("setup.applies")).size(12.0).color(MUTED));
        });
        act
    }

    fn draw_shots_dir(&self, ui: &mut egui::Ui) -> Option<Act> {
        let mut act = None;
        let from_env = tessera_studio_ui::config::shots_dir_from_env().is_some();
        let folder = tessera_studio_ui::config::shots_dir_path();
        ui.label(t("setup.shots_folder"));
        ui.label(RichText::new(t("setup.shots_what")).size(12.0).color(MUTED));
        ui.horizontal(|ui| {
            let path = RichText::new(folder.display().to_string()).color(if from_env { MUTED } else { Color32::WHITE });
            egui::Frame::new().fill(tessera_studio_ui::tokens::bg::FIELD).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(6).inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
                ui.set_width(410.0);
                ui.add(egui::Label::new(path).truncate());
            });
            if ui.add_enabled(!from_env, egui::Button::new(t("setup.shots_choose"))).clicked() {
                act = Some(Act::ShotsChoose);
            }
            if ui.add_enabled(!from_env && self.settings.shots_dir.is_some(), egui::Button::new(t("setup.shots_default"))).clicked() {
                act = Some(Act::ShotsReset);
            }
            if ui.button(t("setup.shots_open")).clicked() {
                act = Some(Act::OpenFolder(folder.clone()));
            }
        });
        if from_env {
            ui.label(RichText::new(t("setup.shots_env")).size(12.0).color(YELLOW));
        } else {
            ui.label(RichText::new(t("setup.shots_hint")).size(12.0).color(MUTED));
        }
        act
    }

    fn draw_library(&self, ui: &mut egui::Ui) -> Option<Act> {
        let mut act = None;
        let installed = self.library.as_deref().and_then(setup::installed_release);
        ui.label(RichText::new(t("setup.license")).size(12.0).color(MUTED));
        if ui.link(RichText::new(&setup::site()).size(12.0)).clicked() {
            act = Some(Act::OpenSite);
        }
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - 200.0);
                    ui.label(RichText::new(t("setup.folder")).size(12.0).color(MUTED));
                    match &self.library {
                        Some(dir) => {
                            if folder_link(ui, dir) {
                                act = Some(Act::OpenFolder(dir.clone()));
                            }
                            let status = match &installed {
                                Some(r) => ta("setup.valid", &[&setup::release_label(r)]),
                                None => t("setup.valid_unknown"),
                            };
                            ui.horizontal(|ui| {
                                dot(ui, GREEN);
                                ui.label(RichText::new(status).size(12.0).color(GREEN));
                            });
                        }
                        None => {
                            ui.horizontal(|ui| {
                                dot(ui, RED);
                                ui.label(RichText::new(t("setup.invalid")).size(12.0).color(RED));
                            });
                        }
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary(ui, t("setup.change")) {
                        act = Some(Act::Choose);
                    }
                });
            });
        });
        ui.add_space(8.0);
        // Update
        let mut update_button = false;
        let (title, desc, color) = match &self.check {
            Check::Idle if !self.settings.check_updates => (String::new(), String::new(), MUTED),
            Check::Idle | Check::Running(_) => (t("setup.checking"), String::new(), MUTED),
            Check::Done(Err(e)) => (ta("setup.check_failed", &[e]), String::new(), RED),
            Check::Done(Ok(releases)) => match (&self.library, setup::plan(installed.as_deref(), releases)) {
                (_, Plan::UpToDate) => (ta("setup.up_to_date", &[&installed.as_deref().map(setup::release_label).unwrap_or_default()]), String::new(), GREEN),
                (Some(_), Plan::Incremental(missing)) => {
                    update_button = true;
                    let names: Vec<String> = missing.iter().map(|c| format!("lcad{c}.zip")).collect();
                    (ta("setup.update_avail", &[&releases.last().map(|c| setup::release_label(c)).unwrap_or_default()]), ta("setup.update_inc", &[&names.join(", ")]), Color32::WHITE)
                }
                (_, _) => {
                    update_button = self.library.is_some();
                    (ta("setup.update_avail", &[&releases.last().map(|c| setup::release_label(c)).unwrap_or_default()]), t("setup.update_full"), Color32::WHITE)
                }
            },
        };
        if !title.is_empty() {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 200.0);
                        ui.label(RichText::new(title).size(15.0).strong().color(color));
                        if !desc.is_empty() {
                            ui.label(RichText::new(desc).color(MUTED));
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if update_button && primary(ui, t("setup.update_btn")) {
                            act = Some(Act::Update);
                        }
                    });
                });
            });
            ui.add_space(8.0);
        }
        if action_row(ui, t("setup.reinstall_title"), t("setup.reinstall_desc"), |ui| secondary(ui, t("setup.reinstall_btn"))) {
            act = Some(Act::Reinstall);
        }
        let mut check = self.settings.check_updates;
        if ui.checkbox(&mut check, t("setup.check_at_start")).changed() {
            act = Some(Act::Check(check));
        }
        act
    }

    fn draw_video(&self, ui: &mut egui::Ui) -> Option<Act> {
        let mut act = None;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - 330.0);
                    match &self.ffmpeg.found {
                        Some((path, version)) => {
                            let custom = self.settings.ffmpeg_path.as_deref() == Some(path.as_path());
                            ui.horizontal(|ui| {
                                dot(ui, GREEN);
                                ui.label(RichText::new(if version.is_empty() { t("setup.ffmpeg_found").replace("{0}", "") } else { version.clone() }).color(GREEN));
                            });
                            let key = if custom { "setup.ffmpeg_custom" } else { "setup.ffmpeg_auto" };
                            let shown = if path.is_absolute() { path.display().to_string() } else { "PATH".to_string() };
                            ui.label(RichText::new(ta(key, &[&shown])).size(12.0).color(MUTED));
                        }
                        None => {
                            ui.horizontal(|ui| {
                                dot(ui, RED);
                                ui.label(RichText::new(t("setup.ffmpeg_missing")).color(RED));
                            });
                        }
                    }
                    if self.ffmpeg.bad {
                        let bad = self.settings.ffmpeg_path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                        ui.label(RichText::new(ta("setup.ffmpeg_bad", &[&bad])).size(12.0).color(RED));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.settings.ffmpeg_path.is_some() && ui.button(t("setup.ffmpeg_reset")).clicked() {
                        act = Some(Act::FfmpegReset);
                    }
                    if ui.button(t("setup.ffmpeg_detect")).clicked() {
                        act = Some(Act::FfmpegDetect);
                    }
                    if ui.button(t("setup.ffmpeg_choose")).clicked() {
                        act = Some(Act::FfmpegChoose);
                    }
                });
            });
        });
        if self.ffmpeg.found.is_none() {
            ui.add_space(8.0);
            let hint = t(if cfg!(target_os = "macos") { "setup.ffmpeg_hint_mac" } else if cfg!(windows) { "setup.ffmpeg_hint_win" } else { "setup.ffmpeg_hint_linux" });
            if action_row(ui, t("setup.ffmpeg_install"), ta("setup.ffmpeg_install_desc", &[&hint]), |ui| secondary(ui, t("setup.ffmpeg_install"))) {
                act = Some(Act::FfmpegInstall);
            }
        }
        act
    }

    fn draw_rebrickable(&self, ui: &mut egui::Ui) -> Option<Act> {
        let mut act = None;
        let folder = crate::rebrickable_dl::folder();
        let waiting = folder.as_deref().and_then(crate::rebrickable_dl::wait);
        card(ui, |ui| {
            ui.label(RichText::new(t("setup.rb_desc")).color(MUTED));
            ui.add_space(4.0);
            ui.label(RichText::new(t("setup.rb_unlocks")).color(MUTED));
            ui.add_space(10.0);
            if let Some(job) = &self.rb_job {
                let state = self.rb_last.clone().unwrap_or_else(|| job.snapshot());
                ui.label(RichText::new(t("setup.rb_running")).size(14.0).strong());
                ui.add_space(6.0);
                for f in &state.files {
                    ui.horizontal(|ui| {
                        dot(ui, if f.finished { GREEN } else { YELLOW });
                        ui.add_sized([210.0, 18.0], egui::Label::new(RichText::new(f.name).size(12.0)));
                        let fraction = if f.finished { 1.0 } else if f.total > 0 { f.done as f32 / f.total as f32 } else { 0.0 };
                        ui.add(egui::ProgressBar::new(fraction.clamp(0.0, 1.0)).fill(if f.finished { GREEN } else { YELLOW }).desired_height(8.0).desired_width(260.0));
                        let size = if f.total > 0 { format!("{} / {}", setup::format_bytes(f.done), setup::format_bytes(f.total)) } else { setup::format_bytes(f.done) };
                        ui.label(RichText::new(size).size(11.5).color(MUTED));
                    });
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if secondary(ui, t("setup.cancel")) {
                        act = Some(Act::RebrickableCancel);
                    }
                    ui.label(RichText::new(t("setup.cancel_note")).size(12.0).color(MUTED));
                });
            } else {
                // where the files are (or will be put by the download), as for the LDraw library
                let shown = self.settings.rebrickable_dir.clone().or_else(|| folder.clone());
                if let Some(dir) = &shown {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t("setup.install_dir")).color(MUTED));
                        if dir.is_dir() {
                            if folder_link(ui, dir) {
                                act = Some(Act::OpenFolder(dir.clone()));
                            }
                        } else {
                            ui.label(RichText::new(dir.display().to_string()).color(YELLOW));
                        }
                    });
                    ui.add_space(4.0);
                }
                match &self.settings.rebrickable_dir {
                    Some(_) => {
                        for (text, color) in &self.rebrickable_status {
                            ui.horizontal(|ui| {
                                dot(ui, *color);
                                ui.label(RichText::new(text).size(12.0).color(*color));
                            });
                        }
                        ui.add_space(6.0);
                        let mut pool = self.settings.rebrickable_moulds;
                        if ui.checkbox(&mut pool, t("setup.rb_moulds")).changed() {
                            act = Some(Act::RebrickableMoulds(pool));
                        }
                        ui.label(RichText::new(t("setup.rb_moulds_desc")).size(12.0).color(MUTED));
                    }
                    None => {
                        ui.horizontal(|ui| {
                            dot(ui, MUTED);
                            ui.label(RichText::new(t("setup.rb_off")).size(12.0).color(MUTED));
                        });
                    }
                }
                if let Some(e) = self.rb_last.as_ref().and_then(|s| s.error.as_ref()) {
                    ui.add_space(6.0);
                    ui.label(RichText::new(ta("setup.rb_failed", &[e])).size(12.0).color(RED));
                }
                ui.add_space(10.0);
                let downloaded = self.settings.rebrickable_dir.is_some() && folder.as_deref().and_then(crate::rebrickable_dl::last).is_some();
                ui.horizontal(|ui| {
                    let label = t(if downloaded { "setup.rb_refresh" } else { "setup.rb_download" });
                    let clicked = if waiting.is_some() {
                        ui.add_enabled(false, egui::Button::new(label).min_size(egui::vec2(200.0, 36.0))).clicked()
                    } else if downloaded {
                        secondary(ui, label)
                    } else {
                        primary(ui, label)
                    };
                    if clicked {
                        act = Some(Act::RebrickableDownload);
                    }
                    if secondary(ui, t("setup.rb_choose")) {
                        act = Some(Act::RebrickableChoose);
                    }
                    if self.settings.rebrickable_dir.is_some() && secondary(ui, t("setup.rb_remove")) {
                        act = Some(Act::RebrickableRemove);
                    }
                    if ui.link(t("setup.rb_site")).clicked() {
                        act = Some(Act::RebrickableSite);
                    }
                });
                let note = match (waiting, folder.as_deref().and_then(crate::rebrickable_dl::last)) {
                    (Some(left), Some(at)) => {
                        let ago = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()).saturating_sub(at) / 3600;
                        ta("setup.rb_wait", &[&ago.to_string(), &(left.as_secs() / 3600 + 1).to_string()])
                    }
                    _ => t("setup.rb_note"),
                };
                ui.add_space(4.0);
                ui.label(RichText::new(note).size(11.5).color(MUTED));
            }
            ui.add_space(8.0);
            ui.label(RichText::new(t("setup.rb_credit")).size(11.0).color(MUTED));
        });
        act
    }

}

/// A page of the settings drawn without a window, for a capture (`shot --window settings:N`).
pub(crate) fn preview(ui: &mut egui::Ui, page: usize) {
    let mut mode = SetupMode::new(false, Vec::new());
    mode.check = Check::Idle;
    mode.tab = Tab::ALL[page.min(Tab::ALL.len() - 1)];
    egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
        tessera_studio_ui::welcome_art::paint(ui.painter(), ui.max_rect());
        mode.draw_prefs(ui);
    });
}


impl Mode for SetupMode {
    fn title(&self) -> String {
        if self.screen == Screen::Prefs { t("setup.title_prefs") } else { t("setup.window") }
    }

    fn redraw(&mut self, win: &mut Win) -> Flow {
        let mut flow = self.poll();
        // a system panel answered: do what was waiting for it
        if let Some(then) = self.asked.take() {
            flow = then(self);
        }
        if flow == Flow::Exit {
            return flow;
        }
        let ctx = win.ui.ctx.clone();
        let raw = win.take_input();
        let mut act = None;
        let mut output = ctx.run_ui(raw, |ui| {
            let first = self.screen != Screen::Prefs;
            egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
                tessera_studio_ui::welcome_art::paint(ui.painter(), ui.max_rect());
                if !first {
                    act = self.draw_prefs(ui);
                    return;
                }
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    centered(ui, 760.0, |ui| {
                        act = match self.screen {
                            Screen::Welcome => self.draw_welcome(ui),
                            Screen::Progress => self.draw_progress(ui),
                            Screen::Prefs => self.draw_prefs(ui),
                        };
                    });
                });
            });
        });
        win.give_output(std::mem::take(&mut output.platform_output));
        let repaint_now = output.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.repaint_delay.is_zero());
        if let Some(tex) = win.acquire() {
            let view = tex.texture.create_view(&Default::default());
            let size = win.size();
            win.renderer.render(&view, size, [0.07, 0.07, 0.08], &[]);
            win.ui.paint(&win.device, win.renderer.queue(), &view, [size.0, size.1], output);
            win.present(tex);
        } else {
            win.ui.discard(&win.device, win.renderer.queue(), output);
            return Flow::Redraw;
        }
        if let Some(a) = act {
            flow = self.apply(a);
        }
        let busy = self.job.is_some() || self.rb_job.is_some() || matches!(self.check, Check::Running(_));
        if flow == Flow::Exit {
            Flow::Exit
        } else if busy || repaint_now || flow == Flow::Redraw {
            Flow::Redraw
        } else {
            Flow::Idle
        }
    }

    fn window_event(&mut self, _win: &mut Win, _event: &WindowEvent, _consumed: bool) -> Flow {
        Flow::Idle
    }
}

/// Opens the setup window. `first_run`: no library was found; `relaunch`: the arguments to start
/// the studio again with when the library is in place.
pub fn run(first_run: bool, relaunch: Vec<String>) -> Result<(), String> {
    let factory: host::Factory = Box::new(move |_id, _win, _proxy| Ok(Box::new(SetupMode::new(first_run, relaunch.clone()))));
    host::run(vec![ModeId::Viewer], ModeId::Viewer, factory)
}

/// `tessera-tools setup`: the preferences of the library (or the welcome screen if there is none).
pub fn run_command() -> Result<(), String> {
    run(find_ldraw(None).is_err(), Vec::new())
}
