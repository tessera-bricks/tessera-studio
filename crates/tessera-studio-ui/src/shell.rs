//! The frame around every mode: the menu bar and the mode selector. Each mode calls [`bar`] first
//! in its egui frame; a click on another mode only sets [`Shell::requested`], the host does the
//! switch.

use crate::i18n::t;
use egui::containers::menu::{MenuButton, MenuConfig};

/// The modes of the studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModeId {
    /// Look at the model: steps, model tree, view; the timeline (shooting cameras, keyframes) is a panel of it.
    Viewer,
    /// Edit a model or a part.
    Edit,
    Notice,
}

impl ModeId {
    pub const ALL: [ModeId; 3] = [ModeId::Viewer, ModeId::Edit, ModeId::Notice];

    /// The mode named on a command line or a page address (`viewer`, `edit`, `notice`; a few aliases; `animate` is the viewer, see [`ModeId::opens_timeline`]).
    pub fn parse(name: &str) -> Option<ModeId> {
        match name.to_ascii_lowercase().as_str() {
            "viewer" | "view" => Some(ModeId::Viewer),
            "edit" | "editor" => Some(ModeId::Edit),
            "animate" | "animator" => Some(ModeId::Viewer),
            "notice" => Some(ModeId::Notice),
            _ => None,
        }
    }

    /// Whether a name asks for the timeline to be open at the start (`animate`, the former mode).
    pub fn opens_timeline(name: &str) -> bool {
        matches!(name.to_ascii_lowercase().as_str(), "animate" | "animator")
    }

    /// Translation key of the mode's name.
    pub fn key(self) -> &'static str {
        match self {
            ModeId::Viewer => "mode.viewer",
            ModeId::Edit => "mode.edit",
            ModeId::Notice => "mode.notice",
        }
    }
}

/// Shared by the host and the modes.
#[derive(Debug, Clone)]
pub struct Shell {
    /// The mode being shown.
    pub mode: ModeId,
    /// Set by the selector; the host takes it and switches.
    pub requested: Option<ModeId>,
    /// The modes this build contains (the others are greyed out).
    pub available: Vec<ModeId>,
    /// Draw the bar at all (off in the single-mode windows and in captures that want none).
    pub enabled: bool,
    /// A command chosen in the menus: its id, taken by the active mode.
    pub command: Option<&'static str>,
    /// The shortcuts and About windows of the Help menu.
    pub help: HelpWindows,
    /// Help > LDraw library: the desktop host opens the library preferences (a window of its own).
    pub ldraw_settings: bool,
    /// Help > MCP server: the window, and what it asks of the host (which owns the server).
    pub mcp: crate::mcp_ui::McpPanel,
    /// File > Open...: the desktop host asks for a file.
    pub open_dialog: bool,
    /// A file chosen in File > Open recent (or by the dialog): the desktop host opens it in a window of its own.
    pub open_file: Option<std::path::PathBuf>,
    /// Commands the active mode cannot do right now: greyed in the menus (the part editor has no
    /// rotate / duplicate / delete).
    pub disabled: &'static [&'static str],
    /// A mode being built (its first use is heavy): its tab is lit and the bar says so.
    pub loading: Option<ModeId>,
    /// Which of the editor's two screens is showing: the model editor (`false`) or the part editor.
    pub part: bool,
    /// The names shown in the head, and whether each has changes not written. The mode shown sets its
    /// own before drawing the bar; the other side keeps what it said last.
    pub model_name: String,
    pub model_dirty: bool,
    /// The notice's settings changed since they were last saved (the Notice mode says so before drawing).
    pub notice_dirty: bool,
    pub part_name: String,
    pub part_dirty: bool,
    /// Set by the Model | Part selector; the host takes it and switches the editor's screen.
    pub part_requested: Option<bool>,
    /// Which of `[model, part]` this session can edit; `None` when the editor has only one screen
    /// (the selector is then not drawn).
    pub edit_targets: Option<[bool; 2]>,
    /// The start screen is showing (the application was opened on no model).
    pub start: bool,
    /// The start screen shows with no document behind it: Esc has nowhere to go back to.
    pub start_empty: bool,
    /// A document is being opened from the start screen: it says so while the work goes on.
    pub opening: bool,
    /// File > Close (or Cmd+W): the desktop host closes the document and shows the start screen.
    pub close_document: bool,
    /// File > Compare: the open file is to be reviewed against a file to pick, or the library.
    pub compare: Option<Against>,
    /// The window asking which part the part editor opens (a model is open); the host fills and answers it.
    pub part_picker: Option<crate::part_picker::PartPicker>,
    /// The part editor opened from a model asks to close its part and go back to the choice of the part.
    pub part_close: bool,
    /// What the window decided: `Some(None)` a new part, `Some(Some(choice))` that part. The host takes it when it builds the part editor.
    pub part_decided: Option<Option<crate::part_picker::Choice>>,
    /// File > Properties: the window, and the copy of what it edits.
    pub props: crate::properties_ui::Properties,
    /// The tutorials: the card, the chapters, and what the user asked of the application through them (the host answers).
    pub tutorial: crate::tutorial::card::Tutorial,
}

impl Shell {
    pub fn new(mode: ModeId) -> Shell {
        #[allow(unused_mut)]
        let mut shell = Shell { notice_dirty: false, mode, requested: None, available: ModeId::ALL.to_vec(), enabled: false, command: None, help: HelpWindows::default(), ldraw_settings: false, mcp: Default::default(), open_dialog: false, open_file: None, disabled: &[], loading: None, part: false, model_name: String::new(), model_dirty: false, part_name: String::new(), part_dirty: false, part_requested: None, edit_targets: None, start: crate::start::WANTED.load(std::sync::atomic::Ordering::Relaxed), start_empty: crate::start::WANTED.load(std::sync::atomic::Ordering::Relaxed), opening: false, close_document: false, compare: None, part_picker: None, part_close: false, part_decided: None, props: Default::default(), tutorial: Default::default() };
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(actions) = crate::report::take_crash() {
            shell.help.report.begin_after_crash(&actions);
        }
        shell
    }

    pub fn take_request(&mut self) -> Option<ModeId> {
        let mode = self.requested.take().filter(|m| *m != self.mode);
        if let Some(m) = mode {
            crate::report::record(&format!("mode {m:?}"));
        }
        mode
    }

    /// The command asked for, noted for the report of a problem.
    pub fn take_command(&mut self) -> Option<&'static str> {
        let command = self.command.take();
        if let Some(c) = command {
            crate::report::record(c);
        }
        command
    }
}

/// One menu entry.
pub enum Entry {
    /// A command the active mode carries out (greyed in the modes not listed).
    Cmd { label: &'static str, id: &'static str, shortcut: &'static str, modes: &'static [ModeId] },
    /// Opens a dock panel (greyed where the mode has no such panel).
    Panel { label: &'static str, panel: &'static str },
    /// A small title over a group of entries; `part`: only while a part is edited (else only the modes listed).
    Heading { label: &'static str, modes: &'static [ModeId], part: bool },
    /// A window of the shell itself (help).
    Window { label: &'static str, id: &'static str, shortcut: &'static str },
    /// File > Open a model (the viewer and the notice: the editor has its own `Cmd`); desktop only.
    OpenModel { label: &'static str, modes: &'static [ModeId] },
    /// File > New part: the part editor on an empty part (desktop only).
    NewPart { label: &'static str },
    /// File > Open recent: the models opened last; desktop only.
    Recent { label: &'static str },
    /// File > Close: leaves the document and goes back to the start screen; desktop only.
    CloseDocument { label: &'static str, shortcut: &'static str },
    Separator,
    /// Entries in a menu of their own; left out when none of them applies.
    Sub { label: &'static str, items: &'static [Entry] },
    /// Commands in a menu of their own, each with the name of the file it writes; desktop only.
    Files { label: &'static str, items: &'static [(&'static str, &'static str, &'static str)], modes: &'static [ModeId] },
}

/// A menu of the bar, shown in the listed modes.
pub struct Menu {
    pub title: &'static str,
    pub modes: &'static [ModeId],
    pub items: &'static [Entry],
}

use ModeId::{Edit, Notice, Viewer};
const ALL: &[ModeId] = &[Viewer, Edit, Notice];

/// The menus, the same five in every mode. An entry the mode shown has no use for is left out; one it cannot
/// do right now is greyed; a menu left with nothing is greyed whole.
pub const MENUS: &[Menu] = &[
    Menu {
        title: "menu.file",
        modes: ALL,
        items: &[
            Entry::Cmd { label: "menu.open", id: "file.open", shortcut: "Cmd+O", modes: &[Edit] },
            Entry::OpenModel { label: "menu.open", modes: &[Viewer, Notice] },
            Entry::NewPart { label: "menu.new_part" },
            Entry::Recent { label: "menu.recent" },
            Entry::CloseDocument { label: "menu.close_document", shortcut: "Cmd+W" },
            Entry::Separator,
            Entry::Cmd { label: "menu.save", id: "doc.save", shortcut: "Cmd+S", modes: &[Viewer] },
            Entry::Cmd { label: "menu.save", id: "file.save", shortcut: "Cmd+S", modes: &[Edit, Notice] },
            Entry::Cmd { label: "menu.save_as", id: "file.save_as", shortcut: "Shift+Cmd+S", modes: &[Edit, Viewer, Notice] },
            Entry::Cmd { label: "menu.properties", id: "file.properties", shortcut: "", modes: &[Edit, Viewer, Notice] },
            Entry::Separator,
            Entry::Cmd { label: "menu.scene_open", id: "scene.load", shortcut: "", modes: &[Viewer] },
            Entry::Cmd { label: "menu.import_elements", id: "file.import_elements", shortcut: "", modes: &[Viewer] },
            Entry::Cmd { label: "menu.import_stock", id: "file.import_stock", shortcut: "", modes: &[Edit] },
            Entry::Files { label: "menu.export", items: &[("menu.export_elements", "file.export_elements", ".tsra"), ("menu.element_media", "file.export_media", "PNG / MP4"), ("menu.element_animation", "file.export_animation", "animation.json"), ("menu.element_cameras", "file.export_cameras", "cameras.json"), ("menu.element_stage", "file.export_stage", "stage.json"), ("menu.element_model", "file.export_model", ".mpd / .ldr")], modes: &[Viewer] },
            Entry::Sub { label: "menu.compare", items: &[Entry::Cmd { label: "menu.compare_file", id: "file.compare", shortcut: "", modes: &[Edit, Viewer] }, Entry::Cmd { label: "menu.compare_library", id: "file.compare_library", shortcut: "", modes: &[Edit, Viewer] }] },
            Entry::Cmd { label: "menu.export_notice", id: "file.export", shortcut: "Cmd+E", modes: &[Notice] },
        ],
    },
    Menu {
        title: "menu.edit",
        modes: ALL,
        items: &[
            Entry::Cmd { label: "menu.undo", id: "edit.undo", shortcut: "Cmd+Z", modes: &[Edit] },
            Entry::Cmd { label: "menu.redo", id: "edit.redo", shortcut: "Shift+Cmd+Z", modes: &[Edit] },
            Entry::Separator,
            Entry::Cmd { label: "me.rotate", id: "edit.rotate", shortcut: "R", modes: &[Edit] },
            Entry::Cmd { label: "me.duplicate", id: "edit.duplicate", shortcut: "Cmd+D", modes: &[Edit] },
            Entry::Cmd { label: "sel.delete", id: "edit.delete", shortcut: "Del", modes: &[Edit] },
            Entry::Separator,
            Entry::Sub { label: "menu.placement", items: &[Entry::Cmd { label: "me.recenter", id: "edit.recenter", shortcut: "", modes: &[Edit] }, Entry::Cmd { label: "me.straighten", id: "edit.straighten", shortcut: "", modes: &[Edit] }, Entry::Cmd { label: "me.drop", id: "edit.floor", shortcut: "", modes: &[Edit] }, Entry::Cmd { label: "me.origin", id: "edit.origin", shortcut: "", modes: &[Edit] }, Entry::Cmd { label: "me.clean", id: "edit.clean", shortcut: "", modes: &[Edit] }] },
            Entry::Cmd { label: "me.take_reference", id: "edit.reference", shortcut: "K", modes: &[Edit] },
            Entry::Separator,
            Entry::Window { label: "menu.settings", id: "ldraw", shortcut: "Cmd+," },
        ],
    },
    // The View menu also lists the panels and the layouts: the bar adds them.
    Menu {
        title: "menu.view",
        modes: ALL,
        items: &[
            Entry::Cmd { label: "menu.frame", id: "view.frame", shortcut: "F", modes: ALL },
            Entry::Cmd { label: "menu.gizmos", id: "view.gizmos", shortcut: "G", modes: &[Viewer] },
            Entry::Cmd { label: "me.axes", id: "edit.axes", shortcut: "", modes: &[Edit] },
            Entry::Separator,
            Entry::Window { label: "menu.performance", id: "performance", shortcut: "" },
        ],
    },
    Menu {
        title: "menu.tools",
        modes: ALL,
        items: &[
            Entry::Heading { label: "mode.viewer", modes: &[Viewer], part: false },
            Entry::Panel { label: "view.shots", panel: "cameras" },
            Entry::Panel { label: "timeline.header", panel: "timeline" },
            Entry::Heading { label: "help.g.part", modes: &[Edit], part: true },
            Entry::Cmd { label: "tool.primgen", id: "part.primgen", shortcut: "", modes: &[Edit] },
            Entry::Cmd { label: "tool.edger", id: "part.edger", shortcut: "", modes: &[Edit] },
            Entry::Separator,
            Entry::Sub { label: "menu.repair", items: &[Entry::Cmd { label: "tool.rectifier", id: "part.rectifier", shortcut: "", modes: &[Edit] }, Entry::Cmd { label: "tool.unrectifier", id: "part.unrectifier", shortcut: "", modes: &[Edit] }, Entry::Cmd { label: "tool.merge", id: "part.merge", shortcut: "M", modes: &[Edit] }, Entry::Cmd { label: "tool.unificator", id: "part.unificator", shortcut: "", modes: &[Edit] }, Entry::Cmd { label: "tool.tjunction", id: "part.tjunction", shortcut: "", modes: &[Edit] }, Entry::Cmd { label: "tool.orient", id: "part.orient", shortcut: "", modes: &[Edit] }] },
            Entry::Cmd { label: "tool.origin", id: "part.origin", shortcut: "", modes: &[Edit] },
            Entry::Sub { label: "menu.cut", items: &[Entry::Cmd { label: "tool.split_quads", id: "part.split_quads", shortcut: "", modes: &[Edit] }, Entry::Cmd { label: "tool.split", id: "part.split", shortcut: "", modes: &[Edit] }] },
            Entry::Sub { label: "menu.shape", items: &[Entry::Cmd { label: "tool.extrude", id: "part.extrude", shortcut: "E", modes: &[Edit] }, Entry::Cmd { label: "tool.shell", id: "part.shell", shortcut: "", modes: &[Edit] }, Entry::Cmd { label: "tool.round", id: "part.round", shortcut: "", modes: &[Edit] }, Entry::Cmd { label: "tool.symmetry", id: "part.symmetry", shortcut: "", modes: &[Edit] }] },
            Entry::Separator,
            Entry::Cmd { label: "tool.readonly", id: "part.readonly", shortcut: "", modes: &[Edit] },
            Entry::Cmd { label: "dbg.menu", id: "edit.debugger", shortcut: "", modes: &[Edit] },
        ],
    },
    Menu {
        title: "menu.help",
        modes: ALL,
        items: &[
            Entry::Window { label: "menu.tutorial", id: "tutorial", shortcut: "" },
            Entry::Window { label: "menu.shortcuts", id: "shortcuts", shortcut: "" },
            Entry::Window { label: "menu.mcp", id: "mcp", shortcut: "" },
            Entry::Window { label: "menu.logs", id: "logs", shortcut: "" },
            Entry::Separator,
            Entry::Window { label: "menu.report", id: "report", shortcut: "Alt+Cmd+B" },
            Entry::Window { label: "menu.about", id: "about", shortcut: "" },
        ],
    },
];

/// The windows of the Help menu.
#[derive(Debug, Clone, Default)]
pub struct HelpWindows {
    pub shortcuts: crate::shortcuts_ui::ShortcutsUi,
    pub about: bool,
    pub logs: crate::logs_ui::LogsUi,
    pub report: crate::report::ReportUi,
}

/// What File > Compare reviews the open file against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Against {
    File,
    Library,
}

/// What the part editor has no use for, though the model editor does.
const MODEL_ONLY: [&str; 10] = ["edit.rotate", "edit.recenter", "edit.straighten", "edit.floor", "edit.origin", "edit.clean", "edit.reference", "edit.axes", "file.import_stock", "edit.debugger"];

/// Whether the screen shown has a use for an entry.
fn applies(shell: &Shell, entry: &Entry) -> bool {
    let part = shell.part && shell.mode == ModeId::Edit;
    match entry {
        Entry::Cmd { id, .. } if part && MODEL_ONLY.contains(id) => false,
        // the tools are the part editor's (the quality check is the model's)
        Entry::Cmd { id, .. } if !part && id.starts_with("part.") => false,
        Entry::Cmd { modes, .. } | Entry::OpenModel { modes, .. } | Entry::Files { modes, .. } => modes.contains(&shell.mode),
        Entry::Sub { items, .. } => items.iter().any(|e| applies(shell, e)),
        Entry::Heading { modes, part: only_part, .. } => modes.contains(&shell.mode) && (!only_part || shell.part),
        // the panels are the viewer's
        Entry::Panel { .. } => shell.mode == ModeId::Viewer,
        _ => true,
    }
}

/// The entries of a menu as they are shown now. On the start screen there is no document: only what opens one, the
/// settings and the help.
fn shown(shell: &Shell, menu: &Menu) -> Vec<&'static Entry> {
    menu.items.iter().filter(|e| applies(shell, e) && (!shell.start || menu.title == "menu.help" || matches!(e, Entry::Recent { .. } | Entry::NewPart { .. } | Entry::Cmd { id: "file.open", .. } | Entry::OpenModel { .. } | Entry::Window { id: "ldraw", .. }))).collect()
}

/// A shortcut as this system writes it: `Shift+Cmd+S` is `⇧⌘S` on macOS, `Ctrl+Shift+S` elsewhere.
pub fn keys(shortcut: &str) -> String {
    if cfg!(target_os = "macos") {
        shortcut.replace("Alt+", "\u{2325}").replace("Shift+", "\u{21e7}").replace("Cmd+", "\u{2318}").replace("Del", "\u{232b}")
    } else {
        shortcut.replace("Shift+Cmd+", "Ctrl+Shift+").replace("Cmd+", "Ctrl+")
    }
}

/// The shortcuts that are the same in every mode (the others belong to the mode shown).
fn common_keys(ctx: &egui::Context, shell: &mut Shell) {
    let pressed = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key));
    let desktop = !cfg!(target_arch = "wasm32");
    if desktop && pressed(egui::Key::O) {
        if shell.mode == ModeId::Edit && !shell.start {
            shell.command = Some("file.open");
        } else {
            shell.open_dialog = true;
        }
    }
    if desktop && !shell.start && pressed(egui::Key::W) {
        shell.close_document = true;
    }
    if desktop && pressed(egui::Key::Comma) {
        shell.ldraw_settings = true;
    }
    if desktop && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::ALT, egui::Key::B)) {
        shell.help.report.begin();
    }
    if !ctx.egui_wants_keyboard_input() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Questionmark) || i.consume_key(egui::Modifiers::SHIFT, egui::Key::Questionmark)) {
        shell.help.shortcuts.open = true;
    }
    if shell.mode == ModeId::Notice && !shell.start && pressed(egui::Key::E) {
        shell.command = Some("file.export");
    }
}

/// The entries of a menu or of a sub-menu, without a separator at an end or twice in a row.
fn entries(ui: &mut egui::Ui, shell: &mut Shell, list: &[&'static Entry], dock: &mut Option<&mut crate::dock::Dock>) {
                    // no separator at an end of the menu, or twice in a row once entries were left out
                    let mut ruled = true;
                    for (n, entry) in list.iter().enumerate() {
                        let separator = matches!(entry, Entry::Separator);
                        if separator && (ruled || list[n + 1..].iter().all(|e| matches!(e, Entry::Separator))) {
                            continue;
                        }
                        ruled = separator;
                        match *entry {
                            Entry::Sub { label, items } => {
                                let inner: Vec<&'static Entry> = items.iter().filter(|e| applies(shell, e)).collect();
                                ui.menu_button(t(label), |ui| entries(ui, shell, &inner, dock));
                            }
                            Entry::Separator => {
                                ui.separator();
                            }
                            Entry::Heading { label, .. } => {
                                ui.label(egui::RichText::new(t(label)).size(11.0).strong().color(crate::tokens::ACCENT));
                            }
                            // the browser has no file dialog: these are the desktop's
                            Entry::Cmd { id: "file.import_elements" | "file.import_stock", .. } if cfg!(target_arch = "wasm32") => {}
                            Entry::Files { label, items, modes } => {
                                if !cfg!(target_arch = "wasm32") {
                                    ui.add_enabled_ui(modes.contains(&shell.mode), |ui| {
                                        ui.menu_button(t(label), |ui| {
                                            for (name, id, file) in items.iter() {
                                                if ui.add_enabled(!shell.disabled.contains(id), egui::Button::new(t(name)).shortcut_text(*file)).clicked() {
                                                    shell.command = Some(id);
                                                    ui.close();
                                                }
                                            }
                                        });
                                    });
                                }
                            }
                            Entry::Cmd { label, id, shortcut, modes } => {
                                let on = modes.contains(&shell.mode) && !shell.disabled.contains(id);
                                if ui.add_enabled(on, egui::Button::new(t(label)).shortcut_text(keys(shortcut))).clicked() {
                                    match *id {
                                        "file.properties" => shell.props.open = true,
                                        "file.compare" => shell.compare = Some(Against::File),
                                        "file.compare_library" => shell.compare = Some(Against::Library),
                                        _ => shell.command = Some(id),
                                    }
                                    ui.close();
                                }
                            }
                            Entry::OpenModel { label, modes } => {
                                if !cfg!(target_arch = "wasm32") && ui.add_enabled(modes.contains(&shell.mode), egui::Button::new(t(label))).clicked() {
                                    shell.open_dialog = true;
                                    ui.close();
                                }
                            }
                            Entry::NewPart { label } => {
                                if !cfg!(target_arch = "wasm32") && ui.button(t(label)).clicked() {
                                    shell.part_requested = Some(true);
                                    ui.close();
                                }
                            }
                            Entry::CloseDocument { label, shortcut } => {
                                if !cfg!(target_arch = "wasm32") && ui.add_enabled(!shell.start, egui::Button::new(t(label)).shortcut_text(keys(shortcut))).clicked() {
                                    shell.close_document = true;
                                    ui.close();
                                }
                            }
                            Entry::Recent { label } => {
                                if !cfg!(target_arch = "wasm32") {
                                    let recent = crate::config::Settings::load().recent;
                                    ui.add_enabled_ui(!recent.is_empty(), |ui| {
                                        ui.menu_button(t(label), |ui| {
                                            for path in &recent {
                                                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
                                                if ui.button(name).on_hover_text(path.display().to_string()).clicked() {
                                                    shell.open_file = Some(path.clone());
                                                    ui.close();
                                                }
                                            }
                                        });
                                    });
                                }
                            }
                            Entry::Panel { label, panel } => {
                                let has = dock.as_deref().is_some_and(|d| d.items.iter().any(|i| i.id == *panel));
                                if ui.add_enabled(has, egui::Button::new(t(label))).clicked() {
                                    if let Some(d) = dock.as_deref_mut() {
                                        d.open(panel);
                                    }
                                    ui.close();
                                }
                            }
                            Entry::Window { id: "ldraw" | "mcp" | "logs" | "report", .. } if cfg!(target_arch = "wasm32") => {} // the browser reads the library from the server; no server there
                            Entry::Window { label, id, shortcut } => {
                                // the performance entry says which level is on
                                let note = if *id == "performance" { crate::performance::name(crate::performance::current()) } else { keys(shortcut) };
                                if ui.add(egui::Button::new(t(label)).shortcut_text(note)).clicked() {
                                    match *id {
                                        "performance" => crate::performance::open(),
                                        "shortcuts" => shell.help.shortcuts.open = true,
                                        "logs" => shell.help.logs.open = true,
                                        "report" => shell.help.report.begin(),
                                        "tutorial" => shell.tutorial.open_chapters(0),
                                        "ldraw" => shell.ldraw_settings = true,
                                        "mcp" => {
                                            shell.mcp.open = true;
                                            shell.mcp.loaded = false;
                                        }
                                        _ => shell.help.about = true,
                                    }
                                    ui.close();
                                }
                            }
                        }
                    }
}

/// A small amber tag: this is a beta version.
fn beta_tag(ui: &mut egui::Ui) {
    let galley = ui.painter().layout_no_wrap("BETA".to_owned(), egui::FontId::proportional(10.0), crate::tokens::text::ON_ACCENT);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + 14.0, 16.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 8.0, crate::tokens::ACCENT);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, crate::tokens::text::ON_ACCENT);
    resp.on_hover_text(t("beta.tip"));
}

/// The head of the window (see [`crate::header`]), as the top panels. Does nothing when `shell.enabled` is false.
pub fn bar(ui: &mut egui::Ui, shell: &mut Shell, mut dock: Option<&mut crate::dock::Dock>) {
    // back on the start screen: the tutorial is over (its card and ring would hang over the page); but not
    // while its own model is on the way in, which is how a tutorial starts from that screen
    if shell.start && shell.tutorial.player().is_some() && !shell.tutorial.loading() {
        shell.tutorial.quit();
    }
    common_keys(ui.ctx(), shell);
    // the tutorial draws over the whole window, whatever the bar does
    if !shell.start || shell.tutorial.loading() || shell.tutorial.player().is_none() {
        shell.tutorial.draw(ui.ctx());
    }
    if !shell.enabled {
        return;
    }
    crate::theme::apply(ui.ctx());
    // Cmd+W (Ctrl+W elsewhere): close the document
    #[cfg(not(target_arch = "wasm32"))]
    if !shell.start && ui.ctx().input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::W))) {
        shell.close_document = true;
    }
    let strip = egui::Frame::new().fill(crate::tokens::bg::WINDOW).inner_margin(egui::Margin::symmetric(10, 0));
    egui::Panel::top("shell").exact_size(crate::tokens::height::MENU_TIER).frame(strip).show_separator_line(false).show(ui, |ui| {
        ui.horizontal_centered(|ui| {
            // on the start screen: File (open, recent), Edit (the settings only) and Help; there is no document to show yet
            let minimal = shell.start;
            for menu in MENUS.iter().filter(|m| !minimal || matches!(m.title, "menu.file" | "menu.edit" | "menu.help")) {
                let shown = shown(shell, menu);
                // a menu with nothing for this screen is not there at all
                if shown.iter().all(|e| matches!(e, Entry::Separator)) && menu.title != "menu.view" {
                    continue;
                }
                // The menu stays open after a click inside (to toggle several panels in a row); an
                // entry that does something closes it itself.
                let config = MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                MenuButton::new(t(menu.title)).config(config).ui(ui, |ui| {
                    ui.set_min_width(210.0);
                    entries(ui, shell, &shown, &mut dock);
                    // The View menu also lists the panels, to show or hide each one, and the layouts.
                    if menu.title == "menu.view" {
                        if let Some(d) = dock.as_deref_mut() {
                            ui.separator();
                            ui.menu_button(t("menu.panels"), |ui| d.menu(ui));
                            ui.menu_button(t("menu.layout"), |ui| d.layout_menu(ui));
                        }
                    }
                });
            }
            // at the end of the bar: the BETA tag, and while the MCP server runs a pill that says so and opens its window
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                beta_tag(ui);
                if shell.mcp.info.running {
                    let pill = ui.button("     MCP").on_hover_text(t("mcp.listening"));
                    ui.painter().circle_filled(pill.rect.left_center() + egui::vec2(12.0, 0.0), 4.0, egui::Color32::from_rgb(0x4A, 0xDE, 0x80));
                    if pill.clicked() {
                        shell.mcp.open = true;
                        shell.mcp.loaded = false;
                    }
                }
            });
        });
    });
    if !shell.start {
        let row = egui::Frame::new().fill(crate::tokens::bg::BAR).inner_margin(egui::Margin::symmetric(10, 0));
        egui::Panel::top("shell_modes").exact_size(crate::header::MODE_ROW).frame(row).show_separator_line(false).show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, crate::tokens::border::BAR));
            ui.horizontal_centered(|ui| crate::header::mode_row(ui, shell));
        });
    }
    crate::shortcuts_ui::window(ui.ctx(), &mut shell.help.shortcuts, shell.mode, shell.part, shell.start);
    help_windows(ui.ctx(), &mut shell.help);
    crate::performance::window(ui.ctx());
    if let Some(picker) = shell.part_picker.as_mut() {
        match crate::part_picker::show(ui.ctx(), picker) {
            Some(crate::part_picker::Decision::Open(c)) => {
                shell.part_decided = Some(Some(c));
                shell.part_picker = None;
                shell.part_requested = Some(true);
            }
            Some(crate::part_picker::Decision::New) => {
                shell.part_decided = Some(None);
                shell.part_picker = None;
                shell.part_requested = Some(true);
            }
            Some(crate::part_picker::Decision::Cancel) => shell.part_picker = None,
            None => {}
        }
    }
    crate::mcp_ui::window(ui.ctx(), &mut shell.mcp);
    crate::properties_ui::window(ui.ctx(), &mut shell.props);
    #[cfg(not(target_arch = "wasm32"))]
    crate::logs_ui::window(ui.ctx(), &mut shell.help.logs);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (mode, document) = (format!("{:?}", shell.mode), if shell.part { shell.part_name.clone() } else { shell.model_name.clone() });
        crate::report::window(ui.ctx(), &mut shell.help.report, &crate::report::Context { mode: &mode, document: &document });
    }
    #[cfg(not(target_arch = "wasm32"))]
    crate::start::show(ui.ctx(), ui.available_rect_before_wrap(), shell);
}

/// A keyboard key drawn as a small cap.
pub(crate) fn keycap(ui: &mut egui::Ui, text: &str) {
    let st = crate::dock::CardStyle::of(ui.visuals());
    egui::Frame::NONE
        .fill(st.header)
        .stroke(egui::Stroke::new(1.0, st.border))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(12.0).color(st.title));
        });
}

fn help_windows(ctx: &egui::Context, help: &mut HelpWindows) {
    if help.about {
        crate::splash::about(ctx, &mut help.about);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_for_the_current_mode_is_not_a_switch() {
        let mut s = Shell::new(ModeId::Viewer);
        s.requested = Some(ModeId::Viewer);
        assert_eq!(s.take_request(), None);
        s.requested = Some(ModeId::Notice);
        assert_eq!(s.take_request(), Some(ModeId::Notice));
        assert_eq!(s.take_request(), None);
    }

    #[test]
    fn the_menus_are_the_same_in_every_mode_and_hide_what_does_not_apply() {
        let titles: Vec<&str> = MENUS.iter().map(|m| m.title).collect();
        assert_eq!(titles, ["menu.file", "menu.edit", "menu.view", "menu.tools", "menu.help"]);
        let count = |mode, part, start, title: &str| {
            let mut shell = Shell::new(mode);
            (shell.part, shell.start) = (part, start);
            let menu = MENUS.iter().find(|m| m.title == title).unwrap();
            shown(&shell, menu).iter().filter(|e| !matches!(e, Entry::Separator | Entry::Heading { .. })).count()
        };
        // the settings are there in every mode, and on the start screen
        assert_eq!(count(Viewer, false, false, "menu.edit"), 1);
        assert_eq!(count(Viewer, false, true, "menu.edit"), 1);
        assert_eq!(count(Viewer, false, false, "menu.tools"), 2, "the shooting cameras and the animation");
        assert_eq!(count(Edit, false, false, "menu.tools"), 1, "the quality check");
        assert!(count(Edit, true, false, "menu.tools") > 3);
        // the part editor offers no entry it would ignore
        assert!(count(Edit, true, false, "menu.edit") < count(Edit, false, false, "menu.edit"));
    }

    #[test]
    fn shortcuts_are_written_for_the_system() {
        let written = keys("Shift+Cmd+S");
        assert_eq!(written, if cfg!(target_os = "macos") { "\u{21e7}\u{2318}S" } else { "Ctrl+Shift+S" });
    }

    #[test]
    fn modes_are_found_by_name() {
        assert_eq!(ModeId::parse("Animate"), Some(ModeId::Viewer));
        assert!(ModeId::opens_timeline("Animate") && !ModeId::opens_timeline("viewer"));
        assert_eq!(ModeId::parse("EDITOR"), Some(ModeId::Edit));
        assert_eq!(ModeId::parse("nonsense"), None);
    }

    #[test]
    fn a_command_the_mode_cannot_do_is_not_offered() {
        let mut s = Shell::new(ModeId::Edit);
        assert!(s.disabled.is_empty());
        s.disabled = &["edit.rotate"];
        assert!(s.disabled.contains(&"edit.rotate") && !s.disabled.contains(&"edit.undo"));
        // the bar draws with it
        s.enabled = true;
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| bar(ui, &mut s, None));
        out.textures_delta.clear();
    }

    #[test]
    fn a_panel_entry_opens_its_panel() {
        let ctx = egui::Context::default();
        let mut s = Shell::new(ModeId::Viewer);
        s.enabled = true;
        let mut dock = crate::dock::viewer_factory();
        assert!(!dock.items.iter().any(|i| i.id == "lights" && i.open));
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| bar(ui, &mut s, Some(&mut dock)));
        out.textures_delta.clear();
    }

    #[test]
    fn the_bar_lays_out_and_a_disabled_shell_draws_nothing() {
        let ctx = egui::Context::default();
        let mut s = Shell::new(ModeId::Edit);
        s.enabled = true;
        s.available = vec![ModeId::Viewer, ModeId::Edit];
        let mut shown = 0.0;
        for _ in 0..2 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                bar(ui, &mut s, None);
                shown = ui.available_rect_before_wrap().min.y;
            });
            out.textures_delta.clear();
        }
        assert!(shown > 0.0, "the bar takes room at the top");
        s.enabled = false;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            bar(ui, &mut s, None);
            assert_eq!(ui.available_rect_before_wrap().min.y, 0.0);
        });
        out.textures_delta.clear();
    }

    #[test]
    fn the_modes_sit_in_a_row_and_a_greyed_one_does_not_answer() {
        let mut s = Shell::new(ModeId::Viewer);
        s.enabled = true;
        s.available = vec![ModeId::Viewer, ModeId::Edit];
        let mut screen = crate::testkit::Screen::new(900.0, 200.0);
        screen.show(|ui| bar(ui, &mut s, None));
        // by their second lines: "Edit" is also the name of a menu
        let (a, b, c) = (screen.find(&t("header.viewer_hint")), screen.find(&t("header.edit_hint")), screen.find(&t("header.notice_hint")));
        assert!(a.center().x < b.center().x && b.center().x < c.center().x);
        screen.click_at(c.center(), |ui| bar(ui, &mut s, None));
        assert_eq!(s.requested, None, "Notice is not in this build");
        screen.click_at(b.center(), |ui| bar(ui, &mut s, None));
        assert_eq!(s.requested, Some(ModeId::Edit));
    }

    #[test]
    fn the_row_shows_the_modes_of_a_model_or_the_part_editor_and_the_way_back() {
        let mut s = Shell::new(ModeId::Edit);
        s.enabled = true;
        (s.model_name, s.part_name) = ("car.ldr".into(), "3001.dat".into());
        s.edit_targets = Some([true, true]);
        let mut screen = crate::testkit::Screen::new(900.0, 200.0);
        screen.show(|ui| bar(ui, &mut s, None));
        assert!(screen.sees("car.ldr") && !screen.sees("3001.dat") && screen.sees(&t("header.edit_hint")));
        s.part = true;
        screen.show(|ui| bar(ui, &mut s, None));
        assert!(screen.sees("3001.dat") && screen.sees(&t("header.part_editor")) && !screen.sees(&t("header.edit_hint")));
        let back = screen.find(&t("header.back_to_model"));
        screen.click_at(back.center(), |ui| bar(ui, &mut s, None));
        assert_eq!(s.part_requested, Some(false));
        // a part file alone has no model to go back to
        s.edit_targets = Some([false, true]);
        screen.show(|ui| bar(ui, &mut s, None));
        assert!(!screen.sees(&t("header.back_to_model")));
    }
}
