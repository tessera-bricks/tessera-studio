//! The one window of the studio: it owns the GPU surface and the event loop, and shows one [`Mode`]
//! at a time. Modes stay alive when the user switches, so a half-edited document is not lost.

#[cfg(not(target_arch = "wasm32"))]
mod leave;
#[cfg(not(target_arch = "wasm32"))]
mod splash;

use crate::pacing::Pacer;
use winit::event_loop::ControlFlow;
use crate::gpu::{AppEvent, Win};
use crate::shell::ModeId;
use std::collections::HashMap;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::window::WindowId;

/// What serves a mode: its object, and for the editor which of its two screens (model or part).
type Slot = (ModeId, bool);

/// The object that serves `id`; the part editor is its own object next to the model editor.
fn slot(id: ModeId, part: bool) -> Slot {
    (id, part && id == ModeId::Edit)
}

/// What a mode asks the host to do after an event or a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Idle,
    /// Draw another frame.
    Redraw,
    Exit,
}

/// What Escape does: leave full screen when the window is in it. It never quits.
#[cfg(not(target_arch = "wasm32"))]
pub fn escape(window: &winit::window::Window) -> Flow {
    if window.fullscreen().is_some() {
        window.set_fullscreen(None);
        Flow::Redraw
    } else {
        Flow::Idle
    }
}
#[cfg(target_arch = "wasm32")]
pub fn escape(_: &winit::window::Window) -> Flow {
    Flow::Idle
}

/// A blocking save panel, ready to be shown.
#[cfg(not(target_arch = "wasm32"))]
pub type SavePanel = Box<dyn FnOnce() -> Option<std::path::PathBuf> + Send>;

/// One screen of the studio (viewer, model editor, part editor, instructions).
pub trait Mode {
    /// Window title.
    fn title(&self) -> String;
    /// Lays out and draws one frame into the window. The shell bar (menus, mode selector) is
    /// `win.ui.state.shell`, drawn by the mode at the top of its egui frame.
    fn redraw(&mut self, win: &mut Win) -> Flow;
    /// A window event egui did not turn into a repaint request. `consumed`: an egui widget took it.
    fn window_event(&mut self, win: &mut Win, event: &WindowEvent, consumed: bool) -> Flow;
    /// Work that goes on one frame at a time (a video export, pictures being made): the frame rate limit waits.
    fn working(&self, _win: &Win) -> bool {
        false
    }
    /// The model this mode edits, for the part editor's picker: its file, and the parts it places with how many times each.
    fn part_sources(&self) -> Option<(Option<std::path::PathBuf>, Vec<(String, usize)>)> {
        None
    }
    /// The file on disk this mode shows, if any: what File > Compare reviews.
    fn file_on_disk(&self) -> Option<std::path::PathBuf> {
        None
    }
    /// Called when the mode becomes the visible one.
    /// `as_id` is the mode asked for: a mode object can serve several (kept for a mode object that serves several).
    fn activate(&mut self, _win: &mut Win, _as_id: ModeId) {}
    /// A user event that is not about the GPU (library files arrived, a file was opened).
    fn user_event(&mut self, _win: &mut Win, _event: &AppEvent) -> Flow {
        Flow::Idle
    }
    /// The name of the document when it has changes not written to disk.
    fn unsaved(&self) -> Option<String> {
        None
    }
    /// The panel that asks where to write them, for a document never saved.
    #[cfg(not(target_arch = "wasm32"))]
    fn save_panel(&self) -> Option<SavePanel> {
        None
    }
    /// Writes them, to `place` when [`Mode::save_panel`] asked for one. False: they are still unsaved.
    #[cfg(not(target_arch = "wasm32"))]
    fn save_unsaved(&mut self, _place: Option<std::path::PathBuf>) -> bool {
        true
    }
    /// Keeps a copy of unsaved work aside (or removes it once saved), for a crash.
    fn autosave(&mut self) {}
    /// Offers back the unsaved work of an earlier run on this document.
    fn recover(&mut self) {}
    /// The window is closing as asked: nothing is to be offered back.
    fn drop_autosave(&mut self) {}
    /// A tool of the MCP server, run on the main thread. Modes with no scene to drive say so.
    #[cfg(not(target_arch = "wasm32"))]
    fn mcp(&mut self, _win: &mut Win, _tool: &str, _args: &serde_json::Value) -> Result<crate::mcp::McpReply, String> {
        Err("this mode has nothing for the MCP to drive: switch to Viewer or Edit".to_string())
    }
}

/// What a window shows for one document: the modes it offers, the one to start on and how each is built.
pub struct Plan {
    pub available: Vec<ModeId>,
    pub first: ModeId,
    pub part: bool,
    pub targets: Option<[bool; 2]>,
    pub factory: Factory,
    /// What the splash screen says of the model: its file name, empty for a new one.
    pub label: String,
}

/// Names the tab of the document just opened.
fn name_tab(shell: &mut tessera_studio_ui::shell::Shell, part: bool, name: &str) {
    let (mine, other) = if part { (name, "") } else { ("", name) };
    (shell.part_name, shell.model_name) = (mine.to_string(), other.to_string());
    (shell.model_dirty, shell.part_dirty) = (false, false);
}

/// Makes the [`Plan`] of another file, so the window can switch to it without a new one opening.
pub type Opener = Box<dyn Fn(Option<&std::path::Path>, ModeId) -> Result<Plan, String>>;

/// Makes a mode the first time it is shown.
pub type Factory = Box<dyn FnMut(ModeId, &mut Win, &EventLoopProxy<AppEvent>) -> Result<Box<dyn Mode>, String>>;

struct Host {
    proxy: EventLoopProxy<AppEvent>,
    requested: bool,
    win: Option<Win>,
    modes: HashMap<Slot, Box<dyn Mode>>,
    factory: Factory,
    /// How to open another file in this window (desktop).
    opener: Option<Opener>,
    /// A file chosen in the window, taken between two events.
    reopen_with: Option<(Option<std::path::PathBuf>, ModeId)>,
    /// The mode the next file opens in, when not the one in use: a tutorial's empty model is for the editor.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    open_in: Option<ModeId>,
    /// The File > Open panel, until it answers.
    #[cfg(not(target_arch = "wasm32"))]
    opening: crate::sysdialog::Ask<Option<std::path::PathBuf>>,
    /// File > Compare with a file: the panel, and the file to be reviewed.
    #[cfg(not(target_arch = "wasm32"))]
    reference: crate::sysdialog::Ask<Option<std::path::PathBuf>>,
    #[cfg(not(target_arch = "wasm32"))]
    comparing: Option<std::path::PathBuf>,
    /// A document asked for on the start screen waits one frame, so that the screen can say it is opening.
    #[cfg(not(target_arch = "wasm32"))]
    start_held: Option<(Option<std::path::PathBuf>, Option<bool>)>,
    /// The language in the preferences when last looked at: the settings window is another process, which changes it.
    #[cfg(not(target_arch = "wasm32"))]
    seen_lang: Option<String>,
    /// A document is being left: the questions about unsaved work.
    #[cfg(not(target_arch = "wasm32"))]
    leaving: Option<leave::Leaving>,
    /// The splash screen being shown, and what it says of the model (None: no splash).
    #[cfg(not(target_arch = "wasm32"))]
    splash: Option<splash::Run>,
    #[cfg(not(target_arch = "wasm32"))]
    splash_label: Option<String>,
    available: Vec<ModeId>,
    first: ModeId,
    /// The first screen of the editor is the part editor.
    first_part: bool,
    /// The part of the model the part screen was opened for.
    opened_part: Option<String>,
    /// The file's name, for the document's tab (empty for a new one).
    name: String,
    edit_targets: Option<[bool; 2]>,
    frames: u32,
    exit_after: Option<u32>,
    /// Smoke-test hook: `TESSERA_AUTO_SWITCH=notice,view` asks for those modes one per 3 frames.
    auto_switch: Vec<ModeId>,
    /// A mode whose first build waits for one frame that says "loading".
    pending: Option<ModeId>,
    error: Option<String>,
    pacer: Pacer,
    /// When to keep a copy of unsaved work: a little after the first input since the last one.
    autosave_at: Option<web_time::Instant>,
}

impl Host {
    fn show(&mut self, id: ModeId) -> Result<(), String> {
        let win = self.win.as_mut().ok_or("no window")?;
        let slot = slot(id, win.ui.state.shell.part);
        if !self.modes.contains_key(&slot) {
            let t0 = web_time::Instant::now();
            #[allow(unused_mut)]
            let mut mode = (self.factory)(slot.0, win, &self.proxy)?;
            // not in a smoke test, which has nobody to answer
            if self.exit_after.is_none() {
                mode.recover();
            }
            if std::env::var_os("TESSERA_TIMING").is_some() {
                crate::applog::info(&format!("built {slot:?} in {:?}", t0.elapsed()));
            }
            self.modes.insert(slot, mode);
        }
        win.ui.state.shell.mode = id;
        let m = self.modes.get_mut(&slot).expect("just made");
        m.activate(win, id);
        win.window.set_title(&window_title(&m.title()));
        win.window.request_redraw();
        self.pacer.touched();
        Ok(())
    }

    /// Replaces what the window shows by `file`: the modes are made again from its plan, the window stays.
    /// `file` is `None` to go back to the start screen.
    fn reopen(&mut self, file: Option<std::path::PathBuf>, mode: ModeId) {
        let Some(opener) = &self.opener else { return };
        let shown = file.as_ref().map_or_else(|| "(start)".to_string(), |f| f.display().to_string());
        let plan = match opener(file.as_deref(), mode) {
            Ok(p) => p,
            Err(e) => {
                crate::applog::error(&format!("cannot open {shown}: {e}"));
                if let Some(w) = &mut self.win {
                    w.ui.state.toast.show(e);
                }
                return;
            }
        };
        crate::applog::info(&format!("open {shown}"));
        self.modes.clear();
        self.opened_part = None;
        self.pending = None;
        self.factory = plan.factory;
        self.available = plan.available;
        self.first = plan.first;
        self.first_part = plan.part;
        self.edit_targets = plan.targets;
        if let Some(win) = &mut self.win {
            win.ui.state.forget_document();
            let shell = &mut win.ui.state.shell;
            shell.available = self.available.clone();
            name_tab(shell, plan.part, &plan.label);
            win.ui.state.composed = false;
            shell.part = plan.part;
            shell.edit_targets = plan.targets;
            shell.start = file.is_none();
            shell.start_empty = file.is_none();
            shell.loading = None;
        }
        if let Err(e) = self.show(plan.first) {
            crate::applog::error(&format!("cannot open {shown}: {e}"));
            if let Some(w) = &mut self.win {
                w.ui.state.toast.show(e);
            }
        }
        // a tutorial that asked for this model goes on (it stops waiting even if the model could not be shown)
        if let Some(w) = &mut self.win {
            w.ui.state.shell.tutorial.model_opened();
        }
    }

    /// Something was done that may have changed a document.
    fn autosave_soon(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.autosave_at.get_or_insert_with(|| web_time::Instant::now() + crate::recovery::DELAY);
    }

    /// Another frame, soon.
    fn next_frame(&self) {
        if let Some(w) = &self.win {
            if self.pacer.want(w.hidden) {
                w.window.request_redraw();
            }
        }
    }

    fn fail(&mut self, e: String, event_loop: &ActiveEventLoop) {
        self.error = Some(e);
        event_loop.exit();
    }
}

impl ApplicationHandler<AppEvent> for Host {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.win.is_none() && !self.requested {
            self.requested = true;
            #[cfg(not(target_arch = "wasm32"))]
            let splash = self.splash_label.is_some();
            #[cfg(target_arch = "wasm32")]
            let splash = false;
            let size = if splash { (tessera_studio_ui::splash::DESIGN.x as u32, tessera_studio_ui::splash::DESIGN.y as u32) } else { (1500, 900) };
            if let Err(e) = Win::request_with(event_loop, &self.proxy, "Tessera", size, 1, splash) {
                self.fail(e, event_loop);
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: AppEvent) {
        let result = match event {
            AppEvent::Gpu(result) => result,
            #[cfg(not(target_arch = "wasm32"))]
            AppEvent::Mcp(call) => {
                let Some(win) = &mut self.win else {
                    let _ = call.reply.send(Err("no window yet".to_string()));
                    return;
                };
                let id = win.ui.state.shell.mode;
                let answer = match self.modes.get_mut(&slot(id, win.ui.state.shell.part)) {
                    Some(m) => m.mcp(win, &call.tool, &call.args),
                    None => Err("no mode is showing".to_string()),
                };
                // what an agent changes is shown: the start screen gives way to the document
                let looks = matches!(call.tool.as_str(), "app_state" | "edit_list" | "edit_find_parts" | "list_params" | "get_params");
                if answer.is_ok() && !looks {
                    win.ui.state.shell.start = false;
                }
                let _ = call.reply.send(answer);
                self.pacer.touched();
                win.window.request_redraw();
                self.autosave_soon();
                return;
            }
            other => {
                let Some(win) = &mut self.win else { return };
                let id = win.ui.state.shell.mode;
                if let Some(m) = self.modes.get_mut(&slot(id, win.ui.state.shell.part)) {
                    if m.user_event(win, &other) != Flow::Idle {
                        self.pacer.touched();
                        win.window.request_redraw();
                    }
                }
                return;
            }
        };
        match result {
            Ok(mut win) => {
                #[cfg(target_os = "macos")]
                crate::quit::ask_before_quitting();
                self.pacer.follow(&win.ui.ctx);
                win.ui.state.shell.enabled = true;
                win.ui.state.shell.available = self.available.clone();
                win.ui.state.shell.part = self.first_part;
                win.ui.state.shell.edit_targets = self.edit_targets;
                name_tab(&mut win.ui.state.shell, self.first_part, &self.name);
                win.ui.state.composed = false;
                // « start with the studio » in Help > MCP server
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let prefs = tessera_studio_ui::config::Settings::load();
                    if prefs.mcp_autostart && crate::mcp::http_running().is_none() {
                        let port = crate::mcp::info(None).port;
                        let info = crate::mcp::apply(tessera_studio_ui::mcp_ui::McpAction::Start(port), &self.proxy);
                        win.ui.state.shell.mcp.set_info(info);
                    }
                }
                self.win = Some(win);
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(label) = self.splash_label.take() {
                    self.begin_splash(&label);
                    return;
                }
                if let Err(e) = self.show(self.first) {
                    self.fail(e, event_loop);
                }
            }
            Err(e) => self.fail(e, event_loop),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some((file, mode)) = self.reopen_with.take() {
            self.reopen(file, mode);
        }
        if matches!(event, WindowEvent::KeyboardInput { .. } | WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } | WindowEvent::Ime(_)) {
            self.autosave_soon();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.splash.is_some() && self.splash_event(event_loop, &event) {
            return;
        }
        let Some(win) = &mut self.win else { return };
        // back from the settings window: it may have changed the language
        #[cfg(not(target_arch = "wasm32"))]
        if matches!(event, WindowEvent::Focused(true)) {
            let lang = crate::config::Settings::load().lang;
            if lang != self.seen_lang {
                if let Some(i) = tessera_studio_ui::i18n::LANGUAGES.iter().position(|l| Some(l.0) == lang.as_deref()) {
                    tessera_studio_ui::i18n::set_language(i);
                    self.pacer.touched();
                    win.window.request_redraw();
                }
                self.seen_lang = lang;
            }
        }
        let resp = win.egui_state.on_window_event(&win.window, &event);
        // egui answers "repaint" to the redraw itself: obeying would draw for ever
        let drawing = matches!(event, WindowEvent::RedrawRequested);
        if resp.repaint && !drawing {
            self.pacer.touched();
            win.window.request_redraw();
        }
        let id = win.ui.state.shell.mode;
        if drawing {
            let working = self.modes.get(&slot(id, win.ui.state.shell.part)).is_some_and(|m| m.working(win));
            if self.pacer.early(if working { None } else { crate::performance::frame_interval() }) {
                return;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let mut leave: Option<leave::Leave> = None;
        let flow = match &event {
            WindowEvent::CloseRequested => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    leave = Some(leave::Leave::Exit);
                    Flow::Idle
                }
                #[cfg(target_arch = "wasm32")]
                Flow::Exit
            }
            // nothing was drawn while it was hidden
            WindowEvent::Occluded(hidden) => {
                win.hidden = *hidden;
                if *hidden {
                    Flow::Idle
                } else {
                    Flow::Redraw
                }
            }
            WindowEvent::Resized(s) => {
                win.resize(s.width, s.height);
                win.window.request_redraw();
                Flow::Idle
            }
            WindowEvent::RedrawRequested => {
                let flow = match self.modes.get_mut(&slot(id, win.ui.state.shell.part)) {
                    Some(m) => m.redraw(win),
                    None => Flow::Idle,
                };
                win.ui.state.sync_properties();
                // Help > Report a problem: the model on disk and the scene, asked once when the window opens
                if std::mem::take(&mut win.ui.state.shell.help.report.collect) {
                    if let Some(m) = self.modes.get(&slot(id, win.ui.state.shell.part)) {
                        win.ui.state.shell.help.report.model = m.file_on_disk();
                        win.ui.state.shell.help.report.scene = (!win.ui.state.shell.part).then(|| win.ui.state.scene_json(&m.title()));
                    }
                }
                self.frames += 1;
                if self.frames.is_multiple_of(3) {
                    if let Some(next) = self.auto_switch.first().copied() {
                        self.auto_switch.remove(0);
                        win.ui.state.shell.requested = Some(next);
                    }
                }
                // Help > MCP server: the window asks, the server (owned here) answers.
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let panel = &mut win.ui.state.shell.mcp;
                    if panel.open && !panel.loaded {
                        panel.set_info(crate::mcp::info(None));
                    }
                    if let Some(action) = panel.action.take() {
                        let info = crate::mcp::apply(action, &self.proxy);
                        win.ui.state.shell.mcp.set_info(info);
                    }
                }
                // « About » of the macOS application menu: the studio's own About window
                #[cfg(target_os = "macos")]
                if crate::quit::take_about_request() {
                    win.ui.state.shell.help.about = true;
                    win.window.request_redraw();
                }
                // Help > LDraw library: the preferences are a window of their own (another process).
                #[cfg(not(target_arch = "wasm32"))]
                if std::mem::take(&mut win.ui.state.shell.ldraw_settings) {
                    // The tools binary sits next to the studio; without it (a `cargo run` of the studio alone), the studio's own `setup`.
                    let launched = std::env::current_exe().and_then(|exe| {
                        let tools = exe.with_file_name(format!("tessera-tools{}", std::env::consts::EXE_SUFFIX));
                        if tools.is_file() { std::process::Command::new(tools).arg("setup").spawn() } else { std::process::Command::new(exe).arg("setup").spawn() }
                    });
                    if let Err(e) = launched {
                        crate::applog::error(&format!("cannot open the library preferences: {e}"));
                    }
                }
                // From the start screen, opening takes a while: one frame shows the wait first, then the work starts
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let shell = &mut win.ui.state.shell;
                    if let Some((file, part)) = self.start_held.take() {
                        (shell.open_file, shell.part_requested) = (file, part);
                        shell.opening = false;
                    } else if shell.start && (shell.open_file.is_some() || shell.part_requested.is_some()) {
                        self.start_held = Some((shell.open_file.take(), shell.part_requested.take()));
                        shell.opening = true;
                        win.window.request_redraw();
                    }
                }
                // File > Open...: a window of its own on the chosen model (this one closes), as for a recent file.
                #[cfg(not(target_arch = "wasm32"))]
                {
                    // what the user asked through the tutorial: a mode to be in, the model of the pack to open (a copy of work)
                    for request in win.ui.state.shell.tutorial.take_requests() {
                        match request {
                            tessera_studio_ui::tutorial::card::Request::Mode { mode, part } => {
                                if mode == ModeId::Edit {
                                    win.ui.state.shell.part_requested = Some(part);
                                }
                                win.ui.state.shell.requested = Some(mode);
                            }
                            tessera_studio_ui::tutorial::card::Request::OpenModel { pack, chapter } => {
                                let copy = win.ui.state.shell.tutorial.packs().get(pack).map(|p| crate::tutorial_files::work_copy(p, chapter));
                                match copy {
                                    Some(Ok(path)) => {
                                        // a chapter with a model of its own opens it in the mode it is played in
                                        let mode = chapter.and_then(|c| win.ui.state.shell.tutorial.packs().get(pack).and_then(|p| p.chapters.get(c))).map(|c| c.mode).unwrap_or(ModeId::Edit);
                                        self.open_in = Some(mode);
                                        win.ui.state.shell.open_file = Some(path);
                                    }
                                    Some(Err(e)) => {
                                        win.ui.state.toast.show(e);
                                        win.ui.state.shell.tutorial.quit();
                                    }
                                    None => win.ui.state.shell.tutorial.quit(),
                                }
                            }
                        }
                    }
                    if std::mem::take(&mut win.ui.state.shell.open_dialog) {
                        let mut d = rfd::FileDialog::new().add_filter("LDraw / Tessera", &["mpd", "ldr", "dat", "tsra"]);
                        if let Some(dir) = crate::config::Settings::load().last_dir {
                            d = d.set_directory(dir);
                        }
                        self.opening.start(move || d.pick_file());
                    }
                    if let Some(Some(file)) = self.opening.take() {
                        win.ui.state.shell.open_file = Some(file);
                    }
                    // File > Compare: the same file opened again, as a review
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        if let Some(against) = win.ui.state.shell.compare.take() {
                            let shown = self.modes.get(&slot(win.ui.state.shell.mode, win.ui.state.shell.part)).and_then(|m| m.file_on_disk());
                            match (shown, against) {
                                (None, _) => win.ui.state.toast.show(crate::i18n::t("review.save_first")),
                                (Some(file), tessera_studio_ui::shell::Against::Library) if !crate::modes::is_part_file(&file.to_string_lossy()) => win.ui.state.toast.show(crate::i18n::t("review.library_parts_only")),
                                (Some(file), tessera_studio_ui::shell::Against::Library) => {
                                    crate::studio::compare_next("library".to_string());
                                    win.ui.state.shell.open_file = Some(file);
                                }
                                (Some(file), tessera_studio_ui::shell::Against::File) => {
                                    self.comparing = Some(file);
                                    let mut d = rfd::FileDialog::new().add_filter("LDraw", &["mpd", "ldr", "dat"]);
                                    if let Some(dir) = crate::config::Settings::load().last_dir {
                                        d = d.set_directory(dir);
                                    }
                                    self.reference.start(move || d.pick_file());
                                }
                            }
                        }
                        if let Some(picked) = self.reference.take() {
                            if let (Some(reference), Some(file)) = (picked, self.comparing.take()) {
                                crate::studio::compare_next(reference.to_string_lossy().into_owned());
                                win.ui.state.shell.open_file = Some(file);
                            }
                        }
                    }
                    // opening another model: this window switches to it, once unsaved work is dealt with
                    if let Some(file) = win.ui.state.shell.open_file.take() {
                        // « Compare » on the start screen: the model opens in the editor, on its comparison with the draft
                        if tessera_studio_ui::start::COMPARE_NEXT.load(std::sync::atomic::Ordering::Relaxed) {
                            self.open_in = Some(ModeId::Edit);
                        }
                        leave = Some(leave::Leave::Open(file));
                    }
                    // File > Close: the document goes, the start screen comes back
                    if std::mem::take(&mut win.ui.state.shell.close_document) {
                        leave = Some(leave::Leave::Close);
                    }
                }
                // A mode switch asked for in the menu bar happens between two frames.
                let next = match self.pending.take() {
                    Some(p) => {
                        win.ui.state.shell.loading = None;
                        Some(p)
                    }
                    None => match win.ui.state.shell.take_request() {
                        // a mode never built is heavy to start: one frame shows the wait first
                        Some(n) if !self.modes.contains_key(&slot(n, win.ui.state.shell.part)) => {
                            self.pending = Some(n);
                            win.ui.state.shell.loading = Some(n);
                            win.window.request_redraw();
                            None
                        }
                        other => other,
                    },
                };
                // Model | Part: the editor's other screen (each keeps its own work, so nothing is lost)
                // the window of the picker: the library is searched for what is typed
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(picker) = win.ui.state.shell.part_picker.as_mut() {
                    if picker.lib_for.as_deref() != Some(picker.filter.as_str()) {
                        picker.lib_for = Some(picker.filter.clone());
                        if let Ok(ldraw) = crate::library::find_ldraw(None) {
                            picker.lib = crate::library::search_parts(&ldraw, &picker.filter, 40)
                                .into_iter()
                                .map(|(name, description)| tessera_studio_ui::part_picker::Choice { origin: tessera_studio_ui::part_picker::Origin::Lib, name, description, count: 0, path: None })
                                .collect();
                        }
                        picker.selected = picker.selected.filter(|(o, i)| *o != tessera_studio_ui::part_picker::Origin::Lib || *i < picker.lib.len());
                    }
                }
                // a part asked for while another is open: the screen is built again for it
                #[cfg(not(target_arch = "wasm32"))]
                if win.ui.state.shell.part_requested == Some(true) && !win.ui.state.shell.part {
                    if let Some(Some(name)) = win.ui.state.shell.part_decided.as_ref().map(|d| d.as_ref().map(|c| c.name.clone())) {
                        let part = slot(ModeId::Edit, true);
                        if self.modes.contains_key(&part) && self.opened_part.as_ref() == Some(&name) {
                            win.ui.state.shell.part_decided = None;
                        } else if let Some(unsaved) = self.modes.get(&part).and_then(|m| m.unsaved()) {
                            win.ui.state.toast.show(crate::i18n::ta("part.change_unsaved", &[&unsaved]));
                            win.ui.state.shell.part_decided = None;
                            win.ui.state.shell.part_requested = None;
                        } else {
                            self.modes.remove(&part);
                            self.opened_part = Some(name);
                        }
                    }
                }
                // Model > Part for the first time on a model: which part? (the model's, a file, the library's, or a new one)
                #[cfg(not(target_arch = "wasm32"))]
                if win.ui.state.shell.part_requested == Some(true) && !win.ui.state.shell.part && win.ui.state.shell.part_decided.is_none() {
                    let model_open = win.ui.state.shell.edit_targets.is_some_and(|t| t[0]);
                    if model_open && !self.modes.contains_key(&slot(ModeId::Edit, true)) {
                        win.ui.state.shell.part_requested = None;
                        if let Some((path, parts)) = self.modes.get(&slot(ModeId::Edit, false)).and_then(|m| m.part_sources()) {
                            win.ui.state.shell.part_picker = Some(crate::part_sources::picker(path, parts));
                        } else {
                            win.ui.state.shell.part_decided = Some(None);
                            win.ui.state.shell.part_requested = Some(true);
                        }
                    }
                }
                // Part > "Change the part": the part editor closes, the model comes back with the choice of the part
                #[allow(unused_mut)]
                let mut ask_again = false;
                #[cfg(not(target_arch = "wasm32"))]
                if std::mem::take(&mut win.ui.state.shell.part_close) {
                    if let Some(name) = self.modes.get(&slot(ModeId::Edit, true)).and_then(|m| m.unsaved()) {
                        win.ui.state.toast.show(crate::i18n::ta("part.change_unsaved", &[&name]));
                    } else {
                        self.modes.remove(&slot(ModeId::Edit, true));
                        self.opened_part = None;
                        win.ui.state.shell.part_requested = Some(false);
                        win.ui.state.shell.part_name.clear();
                        win.ui.state.shell.part_dirty = false;
                        ask_again = true;
                    }
                }
                if let Some(part) = win.ui.state.shell.part_requested.take().filter(|p| *p != win.ui.state.shell.part) {
                    win.ui.state.shell.part = part;
                    let shown = self.show(ModeId::Edit);
                    if shown.is_ok() {
                        if let Some(w) = &mut self.win {
                            w.ui.state.shell.start = false;
                        }
                    }
                    if let Err(e) = shown {
                        if let Some(w) = &mut self.win {
                            w.ui.state.shell.part = !part;
                        }
                        crate::applog::error(&format!("cannot open the screen: {e}"));
                        self.opened_part = None;
                        if let Some(w) = &mut self.win {
                            w.ui.state.toast.show(e);
                        }
                    }
                }
                if ask_again {
                    if let Some(w) = &mut self.win {
                        w.ui.state.shell.part_requested = Some(true);
                    }
                }
                if let Some(next) = next {
                    if let Err(e) = self.show(next) {
                        // a mode that cannot start leaves the current one in place
                        if let Some(w) = &mut self.win {
                            w.ui.state.shell.mode = id;
                        }
                        crate::applog::error(&format!("cannot open the mode: {e}"));
                    }
                }
                if self.exit_after.is_some_and(|n| self.frames >= n) {
                    Flow::Exit
                } else if self.exit_after.is_some() {
                    Flow::Redraw
                } else {
                    flow
                }
            }
            other => match self.modes.get_mut(&slot(id, win.ui.state.shell.part)) {
                // Esc belongs to the popin on top: the mode does not also react to it
                Some(m) => m.window_event(win, other, resp.consumed || (matches!(other, WindowEvent::KeyboardInput { ref event, .. } if event.state == winit::event::ElementState::Pressed && event.logical_key == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape)) && tessera_studio_ui::popin::owns_escape(win.egui_state.egui_ctx()))),
                None => Flow::Idle,
            },
        };
        let owed = drawing && self.pacer.drawn();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(then) = leave {
            self.leave(then, event_loop);
        }
        match flow {
            Flow::Exit => event_loop.exit(),
            Flow::Redraw => self.next_frame(),
            Flow::Idle if owed => self.next_frame(),
            Flow::Idle => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_leaving(event_loop);
        // a system panel answered: the next frame takes the answer
        if crate::sysdialog::answered() {
            if let Some(win) = &self.win {
                win.window.request_redraw();
            }
        }
        if self.autosave_at.is_some_and(|at| web_time::Instant::now() >= at) {
            self.autosave_at = None;
            self.modes.values_mut().for_each(|m| m.autosave());
        }
        let Some(win) = &self.win else { return };
        let (now, at) = self.pacer.due(win.hidden);
        if now {
            win.window.request_redraw();
        }
        // nothing wakes the loop when the panel answers: it is looked at ten times a second
        let look = crate::sysdialog::waiting().then(|| web_time::Instant::now() + std::time::Duration::from_millis(100));
        let at = [at, self.autosave_at, look].into_iter().flatten().min();
        event_loop.set_control_flow(at.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}

/// Opens the studio window on `first`; `factory` builds each mode on first use.
pub fn run(available: Vec<ModeId>, first: ModeId, factory: Factory) -> Result<(), String> {
    run_with(available, first, false, None, factory, None)
}

/// [`run`] for a studio whose editor has a model and a part screen: `part` is the one to start on,
/// `targets` which of the two this session can edit.
pub fn run_with(available: Vec<ModeId>, first: ModeId, part: bool, targets: Option<[bool; 2]>, factory: Factory, opener: Option<Opener>) -> Result<(), String> {
    run_with_splash(available, first, part, targets, factory, opener, None)
}

/// [`run_with`] with a splash screen first (desktop): `label` is what it says of the model to open, empty for a new one.
pub fn run_with_splash(available: Vec<ModeId>, first: ModeId, part: bool, targets: Option<[bool; 2]>, factory: Factory, opener: Option<Opener>, label: Option<String>) -> Result<(), String> {
    crate::performance::load();
    // the name of the application in the menu bar, before winit builds its menu
    #[cfg(target_os = "macos")]
    crate::quit::set_app_name("Tessera Studio");
    let event_loop = EventLoop::<AppEvent>::with_user_event().build().map_err(|e| e.to_string())?;
    #[cfg(not(target_arch = "wasm32"))]
    crate::mcp::start_all(&event_loop.create_proxy());
    #[allow(unused_mut)] // the browser build hands `host` over without touching it
    let mut host = Host {
        proxy: event_loop.create_proxy(),
        requested: false,
        win: None,
        modes: HashMap::new(),
        factory,
        opener,
        reopen_with: None,
        open_in: None,
        #[cfg(not(target_arch = "wasm32"))]
        opening: Default::default(),
        #[cfg(not(target_arch = "wasm32"))]
        reference: Default::default(),
        #[cfg(not(target_arch = "wasm32"))]
        comparing: None,
        #[cfg(not(target_arch = "wasm32"))]
        start_held: None,
        #[cfg(not(target_arch = "wasm32"))]
        seen_lang: crate::config::Settings::load().lang,
        #[cfg(not(target_arch = "wasm32"))]
        leaving: None,
        available,
        first,
        first_part: part,
        opened_part: None,
        name: label.clone().unwrap_or_default(),
        edit_targets: targets,
        frames: 0,
        // Smoke-test hook: render N frames then quit.
        exit_after: std::env::var("TESSERA_EXIT_AFTER_FRAMES").ok().and_then(|v| v.parse().ok()),
        pending: None,
        auto_switch: std::env::var("TESSERA_AUTO_SWITCH")
            .map(|v| v.split(',').filter_map(|n| ModeId::ALL.into_iter().find(|m| format!("{m:?}").eq_ignore_ascii_case(n))).collect())
            .unwrap_or_default(),
        error: None,
        pacer: Pacer::default(),
        autosave_at: None,
        #[cfg(not(target_arch = "wasm32"))]
        splash: None,
        // not for a smoke test, which counts frames, nor when asked (TESSERA_NO_SPLASH)
        #[cfg(not(target_arch = "wasm32"))]
        splash_label: label.filter(|_| std::env::var_os("TESSERA_EXIT_AFTER_FRAMES").is_none() && std::env::var_os("TESSERA_NO_SPLASH").is_none()),
    };
    #[cfg(target_arch = "wasm32")]
    let _ = label;
    #[cfg(not(target_arch = "wasm32"))]
    {
        event_loop.run_app(&mut host).map_err(|e| e.to_string())?;
        host.error.map_or(Ok(()), Err)
    }
    // In the browser the event loop lives in the page: this returns at once.
    #[cfg(target_arch = "wasm32")]
    {
        use winit::platform::web::EventLoopExtWebSys;
        event_loop.spawn_app(host);
        Ok(())
    }
}

/// The title of a window: `Tessera` while the document has no name, else `Tessera - <document>`.
pub fn window_title(doc: &str) -> String {
    let untitled = crate::i18n::t("title.untitled");
    if doc.trim().is_empty() || doc.starts_with(untitled.as_str()) {
        "Tessera".to_string()
    } else {
        format!("Tessera - {doc}")
    }
}
