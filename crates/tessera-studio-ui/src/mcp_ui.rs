//! The "MCP server" window (Help menu, desktop): turns the HTTP form of the MCP server on and off, shows its address, its token and
//! the command that gives it to an assistant, and edits the folders the server may read and write. The window only holds data and
//! asks for things through [`McpAction`]; the host (which owns the server) carries them out and hands back a fresh [`McpInfo`].

use crate::i18n::{t, ta};
use crate::widgets::{caption, switch, LINE, MUTED, TEXT, TEXT2};
use egui::{Align, Layout, RichText};
use std::path::PathBuf;

/// What the server is doing now, for the window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct McpInfo {
    pub running: bool,
    pub port: u16,
    pub token: String,
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
    /// The server starts with the studio.
    pub autostart: bool,
    /// Why the last action failed (a port already taken…).
    pub error: Option<String>,
}

/// What the window asks the host for.
#[derive(Debug, Clone, PartialEq)]
pub enum McpAction {
    Start(u16),
    Stop,
    /// A new token (the old one stops working; a running server restarts with it).
    NewToken,
    /// The folders it may read, and those it may also write to.
    SetFolders { read: Vec<PathBuf>, write: Vec<PathBuf> },
    Autostart(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Connection,
    Folders,
    Activity,
}

#[derive(Debug, Clone, Default)]
pub struct McpPanel {
    pub open: bool,
    pub info: McpInfo,
    /// The host has filled [`McpPanel::info`] since the window opened.
    pub loaded: bool,
    port_text: String,
    pub tab: Tab,
    show_token: bool,
    /// The assistant's configuration is given as JSON rather than as Claude Code's command.
    json: bool,
    /// The last lines of `mcp.log`, and when they were read.
    log: String,
    read_at: f64,
    pub action: Option<McpAction>,
}

/// The token as shown: its ends only.
pub fn masked(token: &str) -> String {
    if token.len() > 14 {
        format!("{}…{}", &token[..8], &token[token.len() - 4..])
    } else {
        token.to_string()
    }
}

/// What to type in a terminal to give the assistant the server (Claude Code).
pub fn command(port: u16, token: &str) -> String {
    format!("claude mcp add --transport http tessera http://127.0.0.1:{port}/mcp --header \"Authorization: Bearer {token}\"")
}

impl McpPanel {
    /// Shows the window as the host hands over fresh information.
    pub fn set_info(&mut self, info: McpInfo) {
        self.port_text = info.port.to_string();
        self.info = info;
        self.loaded = true;
    }
}

fn button(ui: &mut egui::Ui, label: String, primary: bool) -> bool {
    let b = if primary { egui::Button::new(RichText::new(label).color(crate::widgets::ON_ACCENT).strong()).fill(crate::theme::ACCENT) } else { egui::Button::new(label) };
    ui.add(b.min_size(egui::vec2(0.0, 26.0))).clicked()
}

fn mono_box(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new().fill(crate::widgets::FIELD).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(6).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(text).monospace().size(11.0).color(TEXT2)).wrap());
    });
}

/// The same server for an assistant configured by a file.
pub fn json_config(port: u16, token: &str) -> String {
    format!("{{\"mcpServers\":{{\"tessera\":{{\"type\":\"http\",\"url\":\"http://127.0.0.1:{port}/mcp\",\"headers\":{{\"Authorization\":\"Bearer {token}\"}}}}}}}}")
}

/// Every folder with whether it may also be written to: the two lists as one.
pub fn merged(read: &[PathBuf], write: &[PathBuf]) -> Vec<(PathBuf, bool)> {
    let mut all: Vec<(PathBuf, bool)> = read.iter().map(|p| (p.clone(), write.contains(p))).collect();
    all.extend(write.iter().filter(|p| !read.contains(p)).map(|p| (p.clone(), true)));
    all
}

fn folders_action(list: &[(PathBuf, bool)]) -> McpAction {
    McpAction::SetFolders { read: list.iter().map(|f| f.0.clone()).collect(), write: list.iter().filter(|f| f.1).map(|f| f.0.clone()).collect() }
}

fn folders(ui: &mut egui::Ui, info: &McpInfo) -> Option<McpAction> {
    let mut out = None;
    let list = merged(&info.read, &info.write);
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("mcp.open_model_folder")).color(MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(t("mcp.read")).size(11.0).color(MUTED)));
    });
    for (i, (path, writes)) in list.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.add_sized([280.0, 16.0], egui::Label::new(RichText::new(path.display().to_string()).monospace().size(11.0).color(TEXT2)).truncate());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(egui::Label::new(RichText::new("\u{d7}").size(14.0).color(MUTED)).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    let mut l = list.clone();
                    l.remove(i);
                    out = Some(folders_action(&l));
                }
                let mut chosen = *writes;
                egui::ComboBox::from_id_salt(("mcp.rights", i)).selected_text(t(if *writes { "mcp.read_write" } else { "mcp.read" })).show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, false, t("mcp.read"));
                    ui.selectable_value(&mut chosen, true, t("mcp.read_write"));
                });
                if chosen != *writes {
                    let mut l = list.clone();
                    l[i].1 = chosen;
                    out = Some(folders_action(&l));
                }
            });
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let clicked = button(ui, t("mcp.add_folder"), false);
        let title = t("mcp.tab_folders");
        let ask = move || rfd::FileDialog::new().set_title(title).pick_folder();
        if let Some(Some(dir)) = crate::sysdialog::picked(ui.ctx(), ui.scope_id().with("mcp.folder"), clicked, ask) {
            if !list.iter().any(|f| f.0 == dir) {
                let mut l = list.clone();
                l.push((dir, false));
                out = Some(folders_action(&l));
            }
        }
    }
    out
}

/// A line of `mcp.log` (`date time LEVEL text`) as the activity list shows it: the time, the text, the level.
fn call_of(line: &str) -> Option<(&str, &str, &str)> {
    let mut words = line.splitn(4, ' ');
    let (_, time, level, text) = (words.next()?, words.next()?, words.next()?, words.next()?);
    Some((time, text, level))
}

/// Draws the window (when it is open).
pub fn window(ctx: &egui::Context, panel: &mut McpPanel) {
    if !panel.open {
        return;
    }
    let now = ctx.input(|i| i.time);
    if panel.read_at == 0.0 || now - panel.read_at > 1.0 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            panel.log = crate::applog::tail(crate::applog::Log::Mcp, 8_000);
        }
        panel.read_at = now.max(f64::MIN_POSITIVE);
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }
    let mut open = true;
    let mut action = None;
    let mut close = false;
    let title = t("mcp.title");
    crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "mcp", title: &title, width: 520.0 }, &mut open, |ui| {
        use crate::window_frame as frame;
        if !panel.loaded {
            frame::body(ui, |ui| ui.weak("…"));
            return;
        }
        let info = panel.info.clone();
        let green = egui::Color32::from_rgb(0x4A, 0xDE, 0x80);
        // the server's state and its switch: above the tabs
        frame::band(ui, |ui| {
            ui.horizontal(|ui| {
                let (label, color) = if info.running { (t("mcp.listening"), green) } else { (t("mcp.stopped"), MUTED) };
                let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 14.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 4.0, color);
                ui.vertical(|ui| {
                    ui.label(RichText::new(label).strong().color(color));
                    ui.horizontal(|ui| {
                        if info.running {
                            ui.label(RichText::new(format!("127.0.0.1:{}", info.port)).monospace().size(11.0).color(TEXT));
                        }
                        if let Some((time, ..)) = panel.log.lines().rev().find_map(call_of) {
                            ui.label(RichText::new(ta("mcp.last_call", &[time])).size(11.0).color(MUTED));
                        }
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut on = info.running;
                    if switch(ui, &mut on) {
                        action = Some(if on { McpAction::Start(panel.port_text.trim().parse().unwrap_or(info.port)) } else { McpAction::Stop });
                    }
                });
            });
            ui.label(RichText::new(t("mcp.what")).size(11.0).color(MUTED));
            if let Some(e) = &info.error {
                ui.label(RichText::new(e).size(11.0).color(egui::Color32::from_rgb(0xF8, 0x71, 0x71)));
            }
        });
        let all = [Tab::Connection, Tab::Folders, Tab::Activity];
        let labels = ["mcp.tab_connection", "mcp.tab_folders", "mcp.tab_activity"].map(t);
        let mut current = all.iter().position(|t| *t == panel.tab).unwrap_or(0);
        if frame::tabs(ui, &labels, &mut current) {
            panel.tab = all[current];
        }
        frame::body(ui, |ui| {
            match panel.tab {
                Tab::Connection => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t("mcp.assistant")).color(MUTED));
                        egui::ComboBox::from_id_salt("mcp.assistant").selected_text(if panel.json { t("mcp.other_assistant") } else { "Claude Code".into() }).show_ui(ui, |ui| {
                            ui.selectable_value(&mut panel.json, false, "Claude Code");
                            ui.selectable_value(&mut panel.json, true, t("mcp.other_assistant"));
                        });
                        ui.add_space(12.0);
                        ui.label(RichText::new(t("mcp.port")).color(MUTED));
                        ui.add_enabled(!info.running, egui::TextEdit::singleline(&mut panel.port_text).desired_width(52.0));
                    });
                    let given = |token: &str| if panel.json { json_config(info.port, token) } else { command(info.port, token) };
                    mono_box(ui, &given(&masked(&info.token)));
                    if button(ui, t("mcp.copy_command"), true) {
                        ui.ctx().copy_text(given(&info.token));
                    }
                    ui.add_space(6.0);
                    caption(ui, &t("mcp.token"));
                    ui.horizontal(|ui| {
                        mono_box_inline(ui, &if panel.show_token { info.token.clone() } else { masked(&info.token) });
                    });
                    ui.horizontal(|ui| {
                        if button(ui, t(if panel.show_token { "mcp.hide" } else { "mcp.show" }), false) {
                            panel.show_token = !panel.show_token;
                        }
                        if button(ui, t("mcp.copy"), false) {
                            ui.ctx().copy_text(info.token.clone());
                        }
                        if button(ui, t("mcp.new_token"), false) {
                            action = Some(McpAction::NewToken);
                        }
                    });
                    let mut auto = info.autostart;
                    if ui.checkbox(&mut auto, t("mcp.autostart")).changed() {
                        action = Some(McpAction::Autostart(auto));
                    }
                    ui.label(RichText::new(ta("mcp.warning", &[])).size(11.0).color(crate::theme::ACCENT));
                }
                Tab::Folders => {
                    if let Some(a) = folders(ui, &info) {
                        action = Some(a);
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new(t("mcp.folders_note")).size(10.5).color(crate::widgets::LABEL));
                }
                Tab::Activity => {
                    egui::ScrollArea::vertical().max_height(220.0).stick_to_bottom(true).auto_shrink([false, true]).show(ui, |ui| {
                        let calls: Vec<_> = panel.log.lines().filter_map(call_of).collect();
                        if calls.is_empty() {
                            ui.weak(t("mcp.no_call"));
                        }
                        for (time, text, level) in calls {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(time).monospace().size(10.5).color(MUTED));
                                let color = match level {
                                    "ERROR" => egui::Color32::from_rgb(0xF8, 0x71, 0x71),
                                    "WARN" => egui::Color32::from_rgb(0xFF, 0x9F, 0x40),
                                    _ => TEXT,
                                };
                                ui.add(egui::Label::new(RichText::new(text).size(11.5).color(color)).wrap());
                            });
                        }
                    });
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(dir) = crate::applog::dir() {
                        if button(ui, t("mcp.open_log"), false) {
                            crate::logs_ui::open_in_system(&dir.join(crate::applog::Log::Mcp.file_name()));
                        }
                    }
                }
            }
        });
        if frame::actions_plain(ui, &[], &t("win.close"), true) == crate::widgets::Footer::Main {
            close = true;
        }
    });
    if close {
        open = false;
    }
    panel.open = open;
    if action.is_some() {
        panel.action = action;
    }
}

fn mono_box_inline(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new().fill(crate::widgets::FIELD).stroke(egui::Stroke::new(1.0, LINE)).corner_radius(6).inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
        ui.label(RichText::new(text).monospace().size(11.0).color(TEXT2));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_folder_lists_read_as_one_and_a_log_line_as_a_call() {
        let (a, b) = (PathBuf::from("/a"), PathBuf::from("/b"));
        assert_eq!(merged(&[a.clone()], &[a.clone(), b.clone()]), [(a, true), (b, true)]);
        assert_eq!(call_of("2026-12-17 14:32:10 INFO get_model: ok (3 ms)"), Some(("14:32:10", "get_model: ok (3 ms)", "INFO")));
        assert_eq!(call_of("short line"), None);
    }

    #[test]
    fn the_token_is_shown_by_its_ends_and_the_command_carries_the_whole_of_it() {
        let t = "0123456789abcdef0123456789abcdef";
        assert_eq!(masked(t), "01234567…cdef");
        assert!(command(7878, t).contains(&format!("Bearer {t}\"")) && command(7878, t).contains("127.0.0.1:7878/mcp"));
        assert_eq!(masked("short"), "short");
    }
}
