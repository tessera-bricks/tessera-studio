//! The "Logs" window (Help menu, desktop): the two log files, filtered by level and text. Mock-up: validated sheet 45.

use crate::applog::{Level, Log};
#[cfg(not(target_arch = "wasm32"))]
use crate::i18n::t;

/// How much of the end of a file the window reads.
#[cfg(not(target_arch = "wasm32"))]
const SHOWN_BYTES: u64 = 256 * 1024;

// the browser has no log files: there the window is never drawn
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[derive(Debug, Clone)]
pub struct LogsUi {
    pub open: bool,
    log: Log,
    /// The least serious level shown.
    level: Level,
    filter: String,
    text: String,
    /// When the file was last read (egui's clock).
    read_at: Option<f64>,
}

impl Default for LogsUi {
    fn default() -> Self {
        LogsUi { open: false, log: Log::App, level: Level::Debug, filter: String::new(), text: String::new(), read_at: None }
    }
}

/// The lines of `text` at `level` or more serious that hold `filter` (case ignored). A line without a level (the rest of a
/// message) is kept when the filter finds it.
pub fn shown<'a>(text: &'a str, level: Level, filter: &str) -> Vec<&'a str> {
    let filter = filter.to_lowercase();
    text.lines().filter(|l| Level::of_line(l).is_none_or(|x| x <= level) && (filter.is_empty() || l.to_lowercase().contains(&filter))).collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn level_name(level: Level) -> String {
    t(match level {
        Level::Error => "logs.level_error",
        Level::Warn => "logs.level_warn",
        Level::Info => "logs.level_info",
        Level::Debug => "logs.level_all",
    })
}

/// Opens a file or a folder with the program the system has for it.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn open_in_system(path: &std::path::Path) {
    let program = if cfg!(target_os = "macos") { "open" } else if cfg!(windows) { "explorer" } else { "xdg-open" };
    if let Err(e) = std::process::Command::new(program).arg(path).spawn() {
        crate::applog::error(&format!("cannot open {}: {e}", path.display()));
    }
}

/// Draws the window (when it is open).
#[cfg(not(target_arch = "wasm32"))]
pub fn window(ctx: &egui::Context, s: &mut LogsUi) {
    if !s.open {
        return;
    }
    let now = ctx.input(|i| i.time);
    // the file is read again every second while the window is up
    if s.read_at.is_none_or(|at| now - at >= 1.0) {
        s.text = crate::applog::tail(s.log, SHOWN_BYTES);
        s.read_at = Some(now);
    }
    ctx.request_repaint_after(std::time::Duration::from_secs(1));
    let mut open = true;
    let title = t("logs.title");
    crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "logs", title: &title, width: 760.0 }, &mut open, |ui| {
        use crate::window_frame as frame;
        let lines = shown(&s.text, s.level, &s.filter).join("\n");
        // what to show of the file, above the tabs that choose the file
        frame::band(ui, |ui| {
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("logs_level").selected_text(level_name(s.level)).show_ui(ui, |ui| {
                    for l in [Level::Debug, Level::Info, Level::Warn, Level::Error] {
                        ui.selectable_value(&mut s.level, l, level_name(l));
                    }
                });
                ui.add(egui::TextEdit::singleline(&mut s.filter).hint_text(t("logs.filter")).desired_width(ui.available_width()));
            });
        });
        let files = [Log::App, Log::Mcp];
        let labels = files.map(|l| l.file_name().to_string());
        let mut current = files.iter().position(|l| *l == s.log).unwrap_or(0);
        if frame::tabs(ui, &labels, &mut current) {
            s.log = files[current];
            s.read_at = None;
        }
        frame::body(ui, |ui| {
            egui::ScrollArea::both().auto_shrink([false, false]).max_height(340.0).stick_to_bottom(true).show(ui, |ui| {
                if lines.is_empty() {
                    ui.weak(t("logs.empty"));
                }
                // one text, so a selection runs across lines like in any editor
                let mut job = egui::text::LayoutJob::default();
                for line in lines.lines() {
                    let color = match Level::of_line(line) {
                        Some(Level::Error) => egui::Color32::from_rgb(0xF8, 0x71, 0x71),
                        Some(Level::Warn) => egui::Color32::from_rgb(0xFF, 0x9F, 0x40),
                        _ => ui.visuals().text_color(),
                    };
                    job.append(line, 0.0, egui::TextFormat { font_id: egui::FontId::monospace(11.0), color, ..Default::default() });
                    job.append("\n", 0.0, egui::TextFormat { font_id: egui::FontId::monospace(11.0), ..Default::default() });
                }
                ui.add(egui::Label::new(job).extend().selectable(true));
            });
        });
        let folder = crate::applog::dir();
        let mut others = vec![];
        if folder.is_some() {
            others.push(t("logs.folder"));
        }
        others.push(t("logs.save"));
        let others: Vec<&str> = others.iter().map(String::as_str).collect();
        let (mut save, mut copy) = (false, false);
        match frame::actions_plain(ui, &others, &t("logs.copy"), true) {
            crate::widgets::Footer::Main => copy = true,
            crate::widgets::Footer::Cancel => match &folder {
                Some(dir) => open_in_system(dir),
                None => save = true,
            },
            crate::widgets::Footer::Other(_) => save = true,
            crate::widgets::Footer::None => {}
        }
        if copy {
            ui.ctx().copy_text(lines.clone());
        }
        let name = s.log.file_name();
        let ask = move || rfd::FileDialog::new().set_file_name(name).save_file();
        if let Some(Some(path)) = crate::sysdialog::picked(ui.ctx(), ui.scope_id().with("logs.save"), save, ask) {
            if let Err(e) = std::fs::write(&path, &lines) {
                crate::applog::error(&format!("cannot save {}: {e}", path.display()));
            }
        }
    });
    s.open = open;
    if !open {
        s.read_at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_filtered_by_level_and_text() {
        let text = "2026-12-17 14:30:02 INFO opened Car.mpd\n2026-12-17 14:30:03 WARN 3 parts missing\n2026-12-17 14:30:04 ERROR export failed";
        assert_eq!(shown(text, Level::Warn, "").len(), 2);
        assert_eq!(shown(text, Level::Debug, "car"), ["2026-12-17 14:30:02 INFO opened Car.mpd"]);
        assert!(shown(text, Level::Error, "missing").is_empty());
    }
}
