//! « Report a problem » (Help menu, desktop; mock-up `tessera-ecrans.figcraft`, page 35). Three steps: what went wrong, which
//! data to attach (nothing leaves without a tick, each line can be previewed), how to send it: a prefilled GitHub issue, an
//! archive to save, or the text to copy. The last actions are kept in a ring ([`record`]) so the steps to reproduce are
//! already written.

#![cfg_attr(target_arch = "wasm32", allow(dead_code, unused_imports))]

use crate::i18n::t;
use crate::tokens::{bg, text, ACCENT};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

/// How many actions are remembered.
const JOURNAL: usize = 50;
/// The issues of the project.
const ISSUES: &str = "https://github.com/tessera-bricks/tessera-studio/issues/new";
/// What a prefilled issue may hold (the address of a page is limited to a few thousand characters).
const BODY_LIMIT: usize = 5000;
/// The end of the log that goes in the report.
const TRACE_BYTES: u64 = 24 * 1024;

/// Frames still to wait before the window is photographed: the menu that was clicked has closed by then.
static COUNTDOWN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// The picture taken: the PNG, or `None` inside when it could not be.
static CAPTURE: Mutex<Option<Option<Vec<u8>>>> = Mutex::new(None);
/// The widest the picture kept is.
const CAPTURE_WIDTH: u32 = 1600;

/// Asks for a picture of the window, a few frames from now.
fn request_capture() {
    *CAPTURE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    COUNTDOWN.store(3, std::sync::atomic::Ordering::SeqCst);
}

/// Called once per frame, as it is about to be shown: is this the one to photograph?
pub fn capture_due() -> bool {
    use std::sync::atomic::Ordering;
    match COUNTDOWN.load(Ordering::SeqCst) {
        0 => false,
        1 => {
            COUNTDOWN.store(0, Ordering::SeqCst);
            true
        }
        n => {
            COUNTDOWN.store(n - 1, Ordering::SeqCst);
            false
        }
    }
}

/// The frame asked for, as RGBA (`None`: it could not be read). It is made smaller and kept as a PNG.
pub fn capture_done(frame: Option<(u32, u32, Vec<u8>)>) {
    let png = frame.and_then(|(w, h, rgba)| {
        let image = image::RgbaImage::from_raw(w, h, rgba)?;
        let image = if w > CAPTURE_WIDTH { image::imageops::resize(&image, CAPTURE_WIDTH, h * CAPTURE_WIDTH / w, image::imageops::FilterType::Triangle) } else { image };
        let mut out = std::io::Cursor::new(Vec::new());
        image.write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some(out.into_inner())
    });
    *CAPTURE.lock().unwrap_or_else(|e| e.into_inner()) = Some(png);
}

static ACTIONS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

/// Notes an action (a command, a change of mode) for the report.
pub fn record(what: &str) {
    let mut a = ACTIONS.lock().unwrap_or_else(|e| e.into_inner());
    if a.back().is_some_and(|l| l == what) {
        return;
    }
    if a.len() == JOURNAL {
        a.pop_front();
    }
    a.push_back(what.to_string());
}

/// The actions remembered, oldest first.
pub fn actions() -> Vec<String> {
    ACTIONS.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
}

/// What the last actions were, kept for the next start: a crash is offered as a report then.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_crash(dir: &std::path::Path) {
    let _ = std::fs::write(dir.join("crash-actions.txt"), actions().join("\n"));
}

/// The actions before the last crash, once (the file is removed).
#[cfg(not(target_arch = "wasm32"))]
pub fn take_crash() -> Option<Vec<String>> {
    let file = crate::applog::dir()?.join("crash-actions.txt");
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    Some(text.lines().map(String::from).collect())
}

/// The kinds of problem: (key, slug of the label, colour).
const CATEGORIES: [(&str, &str, [u8; 3]); 9] = [
    ("graphics", "graphics", [0x8B, 0x5C, 0xF6]),
    ("manipulation", "manipulation", [0xF2, 0x8C, 0x1E]),
    ("files", "files", [0x2F, 0x6F, 0xE0]),
    ("parts", "parts", [0x1F, 0xB5, 0x7A]),
    ("animation", "animation", [0x8B, 0x5C, 0xF6]),
    ("notice", "notice", [0xF2, 0x8C, 0x1E]),
    ("performance", "performance", [0x2F, 0x6F, 0xE0]),
    ("crash", "crash", [0xFF, 0x7B, 0x7B]),
    ("other", "other", [0x9A, 0x9D, 0xAB]),
];
const SEVERITIES: [(&str, [u8; 3]); 4] = [("low", [0x1F, 0xB5, 0x7A]), ("medium", [0xFF, 0xB3, 0x00]), ("high", [0xF2, 0x8C, 0x1E]), ("critical", [0xFF, 0x7B, 0x7B])];
/// The data that can be attached.
const DATA: [&str; 6] = ["platform", "actions", "trace", "scene", "model", "capture"];
const CRASH: usize = 7;

/// What the window needs to know of the application.
pub struct Context<'a> {
    pub mode: &'a str,
    pub document: &'a str,
}

/// The picture shown as a texture (a handle has no `Debug`).
#[derive(Clone, Default)]
struct Picture(Option<egui::TextureHandle>);

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "Picture(..)" } else { "Picture(none)" })
    }
}

#[derive(Debug, Clone)]
pub struct ReportUi {
    pub open: bool,
    /// The host fills `model` and `scene` before the data step.
    pub collect: bool,
    pub model: Option<PathBuf>,
    pub scene: Option<String>,
    step: u8,
    category: usize,
    severity: usize,
    title: String,
    what: String,
    steps: String,
    include: [bool; 6],
    /// Remove the author's name and the user's folder from the model.
    strip: bool,
    shown: usize,
    sizes: [usize; 6],
    note: String,
    /// The window is being photographed: the report opens when the picture is there.
    waiting: Option<f64>,
    capture: Option<Vec<u8>>,
    texture: Picture,
}

impl Default for ReportUi {
    fn default() -> Self {
        ReportUi { open: false, collect: false, model: None, scene: None, step: 0, category: 1, severity: 1, title: String::new(), what: String::new(), steps: String::new(), include: [true, true, true, false, false, false], strip: true, shown: 0, sizes: [0; 6], note: String::new(), waiting: None, capture: None, texture: Picture(None) }
    }
}

impl ReportUi {
    /// Opens the window on a blank report, the steps already written from the last actions.
    pub fn begin(&mut self) {
        *self = ReportUi { collect: true, steps: numbered(&actions(), 8), waiting: Some(f64::NAN), ..Default::default() };
        #[cfg(not(target_arch = "wasm32"))]
        request_capture();
    }

    /// After a crash: the same window, on the category and the data a crash needs.
    pub fn begin_after_crash(&mut self, actions: &[String]) {
        *self = ReportUi { open: true, collect: true, category: CRASH, severity: 3, steps: numbered(actions, 8), title: t("report.crash_title"), ..Default::default() };
    }

    fn data(&self, i: usize, cx: &Context, crash: &[String]) -> Option<Vec<u8>> {
        let _ = crash;
        match i {
            0 => Some(platform(cx).into_bytes()),
            1 => Some(numbered_all(&actions()).into_bytes()),
            2 => Some(trace().into_bytes()),
            3 => self.scene.clone().map(String::into_bytes),
            4 => {
                let path = self.model.as_ref()?;
                let bytes = std::fs::read(path).ok()?;
                match (self.strip, String::from_utf8(bytes)) {
                    (true, Ok(text)) => Some(strip_private(&text, home().as_deref()).into_bytes()),
                    (_, Ok(text)) => Some(text.into_bytes()),
                    (_, Err(e)) => Some(e.into_bytes()),
                }
            }
            5 => self.capture.clone(),
            _ => None,
        }
    }

    /// The report as written for people: what the user said, and the platform if it goes with it.
    fn markdown(&self, cx: &Context) -> String {
        let (cat, sev) = (CATEGORIES[self.category].0, SEVERITIES[self.severity].0);
        let mut m = format!("**{}** · {} · {}\n\n{}\n\n### {}\n{}\n", self.title, t(&format!("report.cat.{cat}")), t(&format!("report.sev.{sev}")), self.what.trim(), t("report.steps"), self.steps.trim());
        if self.include[0] {
            m.push_str(&format!("\n### {}\n```\n{}\n```\n", t("report.data.platform"), platform(cx)));
        }
        m
    }

    /// The files of the archive: name and content.
    fn files(&self, cx: &Context) -> Vec<(String, Vec<u8>)> {
        let mut files = vec![("report.md".to_string(), self.markdown(cx).into_bytes())];
        let names = ["platform.txt", "actions.txt", "trace.txt", "scene.json", "", "capture.png"];
        for i in 0..6 {
            if self.include[i] {
                if let Some(bytes) = self.data(i, cx, &[]) {
                    let name = if i == 4 { self.model.as_ref().and_then(|p| p.file_name()).map_or("model.mpd".into(), |n| n.to_string_lossy().into_owned()) } else { names[i].to_string() };
                    files.push((name, bytes));
                }
            }
        }
        files
    }

    fn refresh(&mut self, cx: &Context) {
        for i in 0..6 {
            self.sizes[i] = self.data(i, cx, &[]).map_or(0, |d| d.len());
        }
    }

    fn github_url(&self, cx: &Context) -> String {
        let (cat, sev) = (CATEGORIES[self.category].1, SEVERITIES[self.severity].0);
        let mut body = self.markdown(cx);
        if body.len() > BODY_LIMIT {
            let mut cut = BODY_LIMIT;
            while !body.is_char_boundary(cut) {
                cut -= 1;
            }
            body.truncate(cut);
            body.push_str("\n…\n");
        }
        format!("{ISSUES}?title={}&body={}&labels={}", encode(&self.title), encode(&body), encode(&format!("bug,area:{cat},severity:{sev}")))
    }
}

/// `1. a` `2. b`, the last `n` lines.
fn numbered(lines: &[String], n: usize) -> String {
    let from = lines.len().saturating_sub(n);
    lines[from..].iter().enumerate().map(|(i, l)| format!("{}. {l}", i + 1)).collect::<Vec<_>>().join("\n")
}

fn numbered_all(lines: &[String]) -> String {
    numbered(lines, usize::MAX)
}

fn home() -> Option<String> {
    std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).ok()
}

/// What the system and the program are.
fn platform(cx: &Context) -> String {
    let mut lines = vec![format!("OS: {} {} {}", std::env::consts::OS, std::env::consts::ARCH, os_version())];
    lines.push(format!("{}: {}", t("report.mode"), cx.mode));
    lines.push(format!("{}: {}", t("report.document"), cx.document));
    lines.push(format!("language: {}", crate::i18n::LANGUAGES[crate::i18n::language()].0));
    lines.push(crate::perf::diagnostic());
    lines.join("\n")
}

fn os_version() -> String {
    #[cfg(target_os = "macos")]
    if let Ok(o) = std::process::Command::new("sw_vers").arg("-productVersion").output() {
        return String::from_utf8_lossy(&o.stdout).trim().to_string();
    }
    String::new()
}

/// The end of the application's log (the lines are already free of tokens and of the user's folder).
fn trace() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    return crate::applog::tail(crate::applog::Log::App, TRACE_BYTES);
    #[cfg(target_arch = "wasm32")]
    String::new()
}

/// A model without the author's name and the user's folder.
pub fn strip_private(model: &str, home: Option<&str>) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in model.lines() {
        let mut line = line.to_string();
        if let Some(home) = home.filter(|h| h.len() > 1) {
            line = line.replace(home, "~");
        }
        if line.trim_start().to_ascii_lowercase().starts_with("0 author:") {
            line = "0 Author: (removed)".to_string();
        }
        out.push(line);
    }
    out.join("\n") + "\n"
}

/// `text` for an address.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn zip(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    use std::io::Write as _;
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut out);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in files {
            z.start_file(name.as_str(), options).map_err(|e| e.to_string())?;
            z.write_all(bytes).map_err(|e| e.to_string())?;
        }
        z.finish().map_err(|e| e.to_string())?;
    }
    Ok(out.into_inner())
}

fn size_text(bytes: usize) -> String {
    if bytes == 0 {
        "—".into()
    } else if bytes < 1024 * 1024 {
        format!("{} {}", bytes.div_ceil(1024), t("report.kb"))
    } else {
        format!("{:.1} {}", bytes as f64 / 1_048_576.0, t("report.mb"))
    }
}

fn tint(c: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(c[0], c[1], c[2])
}

/// A box to choose in: `true` when it was clicked.
fn choice(ui: &mut egui::Ui, width: f32, on: bool, color: egui::Color32, title: &str, sub: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 48.0), egui::Sense::click());
    let p = ui.painter();
    let fill = if on { color.gamma_multiply(0.18) } else if resp.hovered() { bg::HOVER } else { bg::BUTTON };
    p.rect_filled(rect, 10.0, fill);
    p.rect_stroke(rect, 10.0, egui::Stroke::new(if on { 1.4 } else { 1.0 }, if on { color } else { crate::tokens::border::PANEL }), egui::StrokeKind::Inside);
    p.circle_filled(rect.left_center() + egui::vec2(18.0, 0.0), 5.0, color);
    p.text(rect.left_top() + egui::vec2(36.0, 15.0), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(13.5), text::MAIN);
    p.text(rect.left_top() + egui::vec2(36.0, 33.0), egui::Align2::LEFT_CENTER, sub, egui::FontId::proportional(10.5), text::SECONDARY);
    resp.clicked()
}

fn primary(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    ui.add_enabled(enabled, egui::Button::new(egui::RichText::new(label).color(crate::tokens::text::ON_ACCENT).strong()).fill(ACCENT).min_size(egui::vec2(140.0, 32.0))).clicked()
}

fn plain(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(egui::Button::new(label).min_size(egui::vec2(140.0, 32.0))).clicked()
}

/// Draws the window (when it is open).
#[cfg(not(target_arch = "wasm32"))]
pub fn window(ctx: &egui::Context, r: &mut ReportUi, cx: &Context) {
    if let Some(since) = r.waiting {
        // the picture of the window comes first: the window itself must not be in it
        ctx.request_repaint();
        let now = ctx.input(|i| i.time);
        let since = if since.is_nan() { now } else { since };
        r.waiting = Some(since);
        let taken = CAPTURE.lock().unwrap_or_else(|e| e.into_inner()).take();
        if taken.is_some() || now - since > 2.0 {
            r.capture = taken.flatten();
            r.waiting = None;
            r.open = true;
        }
        return;
    }
    if !r.open {
        return;
    }
    let mut open = true;
    let title = t("report.title");
    let steps = ["report.step1", "report.step2", "report.step3"].map(t).to_vec();
    crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "report", title: &title, width: 900.0 }, &mut open, |ui| {
        use crate::window_frame as frame;
        use crate::widgets::Footer;
        // the three steps: those behind can be gone back to
        if let Some(i) = frame::breadcrumb(ui, &steps, r.step as usize) {
            r.step = i as _;
        }
        frame::body(ui, |ui| match r.step {
            0 => step_problem(ui, r),
            1 => step_data(ui, r, cx),
            _ => step_send(ui, r, cx),
        });
        match r.step {
            0 => {
                let ready = !r.title.trim().is_empty();
                let cancel = t("report.cancel");
                let left = |ui: &mut egui::Ui| {
                    ui.label(egui::RichText::new(t("report.nothing_sent")).size(12.0).color(text::SECONDARY));
                };
                match frame::actions(ui, left, &[&cancel], &t("report.next"), ready) {
                    Footer::Main => r.step = 1,
                    Footer::Cancel => r.open = false,
                    _ => {}
                }
            }
            1 => {
                let count = (0..6).filter(|&i| r.include[i] && r.sizes[i] > 0).count();
                let summary = format!("{}: {count} · {}", t("report.to_send"), size_text(r.sizes.iter().enumerate().filter(|(i, _)| r.include[*i]).map(|(_, s)| *s).sum()));
                let back = t("report.back");
                let mut untick = false;
                let left = |ui: &mut egui::Ui| {
                    ui.label(egui::RichText::new(summary).strong());
                    untick = ui.button(t("report.untick")).clicked();
                };
                let pick = frame::actions(ui, left, &[&back], &t("report.next"), true);
                if untick {
                    r.include = [false; 6];
                }
                match pick {
                    Footer::Main => r.step = 2,
                    Footer::Cancel => r.step = 0,
                    _ => {}
                }
            }
            _ => {
                let back = t("report.back");
                let note = if r.note.is_empty() { t("report.no_account") } else { r.note.clone() };
                let left = |ui: &mut egui::Ui| {
                    ui.label(egui::RichText::new(note).size(12.0).color(text::SECONDARY));
                };
                match frame::actions(ui, left, &[&back], &t("report.done"), true) {
                    Footer::Main => r.open = false,
                    Footer::Cancel => r.step = 1,
                    _ => {}
                }
            }
        }
    });
    if !open {
        r.open = false;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn step_problem(ui: &mut egui::Ui, r: &mut ReportUi) {
    // the application is in beta: the reports are asked to stay on what matters
    egui::Frame::new().fill(ACCENT.gamma_multiply(0.12)).stroke(egui::Stroke::new(1.0, ACCENT.gamma_multiply(0.5))).corner_radius(10.0).inner_margin(10.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(egui::Button::new(egui::RichText::new("BETA").size(10.0).strong().color(crate::tokens::text::ON_ACCENT)).fill(ACCENT).corner_radius(10.0).sense(egui::Sense::hover()));
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(t("report.beta1")).strong().color(egui::Color32::from_rgb(0xFF, 0xE3, 0xA3)));
                ui.label(egui::RichText::new(t("report.beta2")).size(12.0).color(egui::Color32::from_rgb(0xE6, 0xD9, 0xB8)));
            });
        });
    });
    ui.add_space(8.0);
    ui.label(egui::RichText::new(t("report.kind")).size(11.5).color(text::SECONDARY).strong());
    let gap = 8.0;
    let w = (ui.available_width() - gap * 2.0) / 3.0;
    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
    for row in CATEGORIES.chunks(3).enumerate() {
        ui.horizontal(|ui| {
            for (j, (key, _, color)) in row.1.iter().enumerate() {
                let i = row.0 * 3 + j;
                if choice(ui, w, r.category == i, tint(*color), &t(&format!("report.cat.{key}")), &t(&format!("report.cat.{key}.sub"))) {
                    r.category = i;
                }
            }
        });
    }
    ui.label(egui::RichText::new(t("report.severity")).size(11.5).color(text::SECONDARY).strong());
    let w = (ui.available_width() - gap * 3.0) / 4.0;
    ui.horizontal(|ui| {
        for (i, (key, color)) in SEVERITIES.iter().enumerate() {
            if choice(ui, w, r.severity == i, tint(*color), &t(&format!("report.sev.{key}")), &t(&format!("report.sev.{key}.sub"))) {
                r.severity = i;
            }
        }
    });
    ui.label(egui::RichText::new(t("report.short_title")).size(11.5).color(text::SECONDARY).strong());
    ui.add(egui::TextEdit::singleline(&mut r.title).desired_width(f32::INFINITY));
    ui.label(egui::RichText::new(t("report.what")).size(11.5).color(text::SECONDARY).strong());
    ui.add(egui::TextEdit::multiline(&mut r.what).desired_rows(4).desired_width(f32::INFINITY));
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(t("report.repro")).size(11.5).color(text::SECONDARY).strong());
        ui.label(egui::RichText::new(t("report.repro_auto")).size(11.0).color(egui::Color32::from_rgb(0x7B, 0xE0, 0xB4)));
    });
    ui.add(egui::TextEdit::multiline(&mut r.steps).desired_rows(5).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
}

#[cfg(not(target_arch = "wasm32"))]
fn step_data(ui: &mut egui::Ui, r: &mut ReportUi, cx: &Context) {
    if r.sizes == [0; 6] {
        r.refresh(cx);
    }
    ui.label(egui::RichText::new(t("report.data_intro")).color(text::SECONDARY));
    ui.add_space(6.0);
    let mut changed = false;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(470.0);
            for (i, key) in DATA.iter().enumerate() {
                // a capture of the window is not made yet; a scene or a model needs something open
                let available = match i {
                    3 => r.scene.is_some(),
                    4 => r.model.is_some(),
                    5 => r.capture.is_some(),
                    _ => true,
                };
                let frame = egui::Frame::new().fill(bg::PANEL).corner_radius(10.0).inner_margin(10.0).stroke(egui::Stroke::new(if r.shown == i { 1.4 } else { 1.0 }, if r.shown == i { ACCENT } else { crate::tokens::border::PANEL }));
                let resp = frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(available, |ui| {
                            // the box is drawn with an outline, to be seen on the dark card
                            ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.2, text::SECONDARY);
                            if ui.checkbox(&mut r.include[i], egui::RichText::new(t(&format!("report.data.{key}"))).strong()).changed() {
                                changed = true;
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(if available { size_text(r.sizes[i]) } else { t("report.unavailable") }).size(12.0).color(text::SECONDARY));
                        });
                    });
                    ui.label(egui::RichText::new(t(&format!("report.data.{key}.sub"))).size(11.5).color(text::SECONDARY));
                });
                // the row is chosen by a click anywhere in it; a response made over the box would take the clicks of its checkbox
                if ui.input(|inp| inp.pointer.primary_clicked() && inp.pointer.interact_pos().is_some_and(|p| resp.response.rect.contains(p))) {
                    r.shown = i;
                }
            }
        });
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(format!("{} {}", t("report.preview"), t(&format!("report.data.{}", DATA[r.shown])))).strong());
            if r.shown == 5 && r.capture.is_some() {
                if r.texture.0.is_none() {
                    if let Some(image) = r.capture.as_deref().and_then(|b| image::load_from_memory(b).ok()) {
                        let image = image.to_rgba8();
                        let size = [image.width() as usize, image.height() as usize];
                        r.texture.0 = Some(ui.ctx().load_texture("report_capture", egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()), Default::default()));
                    }
                }
                if let Some(texture) = &r.texture.0 {
                    let w = ui.available_width();
                    ui.add(egui::Image::new(texture).max_width(w).corner_radius(8.0));
                }
            }
            let preview = match r.data(r.shown, cx, &[]).filter(|_| r.shown != 5) {
                Some(bytes) => {
                    let text = String::from_utf8_lossy(&bytes);
                    let mut head: String = text.lines().take(14).collect::<Vec<_>>().join("\n");
                    if text.lines().count() > 14 {
                        head.push_str(&format!("\n… {}", text.lines().count() - 14));
                    }
                    head
                }
                None if r.shown == 5 && r.capture.is_some() => String::new(),
                None => t("report.nothing"),
            };
            egui::Frame::new().fill(bg::FIELD).corner_radius(10.0).inner_margin(10.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(230.0);
                ui.add(egui::Label::new(egui::RichText::new(preview).monospace().size(11.0)).wrap());
            });
            if r.shown == 4 && r.model.is_some() {
                egui::Frame::new().fill(egui::Color32::from_rgb(0xF2, 0x8C, 0x1E).gamma_multiply(0.12)).corner_radius(10.0).inner_margin(8.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(egui::RichText::new(t("report.model_private")).size(12.0).strong().color(egui::Color32::from_rgb(0xFF, 0xD2, 0xA0)));
                    if ui.checkbox(&mut r.strip, t("report.strip")).changed() {
                        changed = true;
                    }
                });
            }
        });
    });
    if changed {
        r.refresh(cx);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn step_send(ui: &mut egui::Ui, r: &mut ReportUi, cx: &Context) {
    ui.label(egui::RichText::new(t("report.ready")).color(text::SECONDARY));
    ui.add_space(6.0);
    let card = |ui: &mut egui::Ui, strong: bool, title: &str, sub: &str, button: &str| -> bool {
        let mut clicked = false;
        egui::Frame::new().fill(bg::PANEL).corner_radius(12.0).inner_margin(14.0).stroke(egui::Stroke::new(if strong { 1.4 } else { 1.0 }, if strong { ACCENT } else { crate::tokens::border::PANEL })).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(title).size(15.0).strong());
                    ui.label(egui::RichText::new(sub).size(12.0).color(text::SECONDARY));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clicked = if strong { primary(ui, button, true) } else { plain(ui, button) };
                });
            });
        });
        clicked
    };
    if card(ui, true, &t("report.github"), &t("report.github.sub"), &t("report.github.button")) {
        ui.ctx().open_url(egui::OpenUrl::new_tab(r.github_url(cx)));
        r.note = t("report.github.done");
    }
    let save = card(ui, false, &t("report.zip"), &t("report.zip.sub"), &t("report.zip.button"));
    let ask = || rfd::FileDialog::new().set_file_name("tessera-report.zip").save_file();
    if let Some(Some(path)) = crate::sysdialog::picked(ui.ctx(), ui.scope_id().with("report.zip"), save, ask) {
        r.note = match zip(&r.files(cx)).and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string())) {
            Ok(()) => t("report.zip.done"),
            Err(e) => format!("{}: {e}", t("report.failed")),
        };
    }
    if card(ui, false, &t("report.copy"), &t("report.copy.sub"), &t("report.copy.button")) {
        ui.ctx().copy_text(r.markdown(cx));
        r.note = t("report.copy.done");
    }
    ui.add_space(6.0);
    ui.label(egui::RichText::new(t("report.archive")).size(11.5).color(text::SECONDARY).strong());
    egui::Frame::new().fill(bg::FIELD).corner_radius(10.0).inner_margin(10.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for (name, bytes) in r.files(cx) {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(name).monospace().size(12.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(size_text(bytes.len())).size(11.5).color(text::SECONDARY)));
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_are_kept_in_order_and_only_the_last_ones() {
        for i in 0..60 {
            record(&format!("action {i}"));
        }
        record("action 59");
        let a = actions();
        assert!(a.len() <= JOURNAL);
        assert_eq!(a.last().map(String::as_str), Some("action 59"));
        assert_eq!(numbered(&["a".into(), "b".into(), "c".into()], 2), "1. b\n2. c");
    }

    #[test]
    fn a_model_loses_its_author_and_the_users_folder() {
        let out = strip_private("0 FILE car.mpd\n0 Author: Jane Doe\n0 !LDRAW_ORG at /Users/jane/x\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat", Some("/Users/jane"));
        assert!(out.contains("0 Author: (removed)") && !out.contains("Jane") && !out.contains("/Users/jane") && out.contains("~/x") && out.contains("3001.dat"));
    }

    #[test]
    fn the_issue_address_is_encoded_and_the_archive_is_made() {
        assert_eq!(encode("a b&c/é"), "a%20b%26c%2F%C3%A9");
        let r = ReportUi { title: "T".into(), what: "w".into(), include: [false; 6], ..Default::default() };
        let cx = Context { mode: "Viewer", document: "x.mpd" };
        let url = r.github_url(&cx);
        assert!(url.starts_with(ISSUES) && url.contains("labels=bug%2Carea%3Amanipulation%2Cseverity%3Amedium"));
        let bytes = zip(&r.files(&cx)).unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(z.len(), 1);
        assert!(z.by_name("report.md").is_ok());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_three_steps_draw() {
        let ctx = egui::Context::default();
        let cx = Context { mode: "Edit", document: "x.mpd" };
        let mut r = ReportUi::default();
        r.begin();
        r.model = Some(std::env::temp_dir().join("tessera-report-test-model.mpd"));
        std::fs::write(r.model.as_ref().unwrap(), "0 Author: me\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n").unwrap();
        r.title = "t".into();
        for step in 0..3 {
            r.step = step;
            for _ in 0..2 {
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| window(ui.ctx(), &mut r, &cx));
                out.textures_delta.clear();
            }
        }
        assert!(r.files(&cx).len() >= 2);
        std::fs::remove_file(r.model.as_ref().unwrap()).unwrap();
    }
}
