//! The performance bubble: frames per second, frame times, what was drawn, memory.
//!
//! F3 (or `--perf`) shows it in any window. Frames are recorded where they are presented
//! ([`crate::gpu::Win::present`]), so every mode that uses `Win` feeds it; each egui layout calls
//! [`overlay`] once to draw it. While it is on, the window redraws continuously: that is the only
//! way to read a frame rate off an application that otherwise redraws on events.
//!
//! GPU time per frame is not measured (that needs timestamp queries); "CPU" is the time spent
//! encoding and submitting the frame, not waiting for the display.

use crate::i18n::{t, ta};
use tessera_render::{FrameStats, GpuMemory, Renderer};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use web_time::Instant;

static ENABLED: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<State> = Mutex::new(State::new());

/// Frames older than this no longer count.
const WINDOW: Duration = Duration::from_secs(10);
/// A gap longer than this is the window being idle or hidden, not a slow frame.
const IDLE_GAP: Duration = Duration::from_secs(1);
/// Memory is read about once a second (it is a system call).
const RSS_PERIOD: Duration = Duration::from_secs(1);

struct State {
    /// (when, milliseconds since the previous frame), oldest first.
    frames: VecDeque<(Instant, f64)>,
    last: Option<Instant>,
    cpu_ms: f64,
    drawn: FrameStats,
    gpu: GpuMemory,
    rss: Option<u64>,
    rss_at: Option<Instant>,
    gpu_name: String,
    size: (u32, u32),
}

impl State {
    const fn new() -> State {
        State {
            frames: VecDeque::new(),
            last: None,
            cpu_ms: 0.0,
            drawn: FrameStats { draw_calls: 0, triangles: 0, segments: 0, instances: 0 },
            gpu: GpuMemory { parts: 0, scenes: 0 },
            rss: None,
            rss_at: None,
            gpu_name: String::new(),
            size: (0, 0),
        }
    }
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn toggle() {
    ENABLED.fetch_xor(true, Ordering::Relaxed);
}

/// Resident memory of the process; the browser does not tell.
#[cfg(not(target_arch = "wasm32"))]
fn process_memory() -> Option<u64> {
    memory_stats::memory_stats().map(|m| m.physical_mem as u64)
}

#[cfg(target_arch = "wasm32")]
fn process_memory() -> Option<u64> {
    None
}

pub fn set_gpu(name: String) {
    STATE.lock().unwrap().gpu_name = name;
}

/// Records one presented frame. `cpu` is the time spent producing it.
pub fn frame(renderer: &Renderer, size: (u32, u32), cpu: Duration) {
    let now = Instant::now();
    let mut s = STATE.lock().unwrap();
    if let Some(last) = s.last {
        let gap = now - last;
        if gap < IDLE_GAP {
            s.frames.push_back((now, gap.as_secs_f64() * 1000.0));
        }
    }
    s.last = Some(now);
    while s.frames.front().is_some_and(|(t, _)| now - *t > WINDOW) {
        s.frames.pop_front();
    }
    let cpu_ms = cpu.as_secs_f64() * 1000.0;
    s.cpu_ms = if s.cpu_ms == 0.0 { cpu_ms } else { s.cpu_ms * 0.9 + cpu_ms * 0.1 };
    s.drawn = renderer.stats();
    s.gpu = renderer.gpu_memory();
    s.size = size;
    // Only read memory while someone looks at it.
    if enabled() && s.rss_at.is_none_or(|t| now - t >= RSS_PERIOD) {
        s.rss = process_memory();
        s.rss_at = Some(now);
    }
}

// ------------------------------------------------------------------ numbers

/// What a series of frame times (milliseconds) comes to.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub frames: usize,
    pub fps: f64,
    pub avg_ms: f64,
    pub worst_ms: f64,
    /// 99th percentile frame time (nearest rank): "1 % lows" are the frame rate of that frame.
    pub p99_ms: f64,
    pub low1_fps: f64,
}

impl Summary {
    pub fn of(ms: &[f64]) -> Option<Summary> {
        if ms.is_empty() {
            return None;
        }
        let avg_ms = ms.iter().sum::<f64>() / ms.len() as f64;
        let mut sorted = ms.to_vec();
        sorted.sort_by(f64::total_cmp);
        let rank = ((sorted.len() as f64 * 0.99).ceil() as usize).clamp(1, sorted.len());
        let p99_ms = sorted[rank - 1];
        Some(Summary {
            frames: ms.len(),
            fps: 1000.0 / avg_ms.max(1e-6),
            avg_ms,
            worst_ms: *sorted.last().unwrap(),
            p99_ms,
            low1_fps: 1000.0 / p99_ms.max(1e-6),
        })
    }
}

/// `999`, `1.2 k`, `3.4 M`.
pub fn compact(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{:.1} k", n as f64 / 1e3),
        _ => format!("{:.1} M", n as f64 / 1e6),
    }
}

/// `48 KB`, `312 MB`, or `1.4 GB` from 1024 MB.
pub fn megabytes(b: u64) -> String {
    let mb = b as f64 / 1_048_576.0;
    if b < 1_048_576 {
        format!("{:.0} KB", b as f64 / 1024.0)
    } else if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else if mb >= 10.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{mb:.1} MB")
    }
}

// ------------------------------------------------------------------ bubble

struct Snapshot {
    series: Vec<f64>,
    summary: Option<Summary>,
    cpu_ms: f64,
    drawn: FrameStats,
    gpu: GpuMemory,
    rss: Option<u64>,
    gpu_name: String,
    size: (u32, u32),
}

fn snapshot() -> Snapshot {
    let s = STATE.lock().unwrap();
    let series: Vec<f64> = s.frames.iter().map(|f| f.1).collect();
    Snapshot {
        summary: Summary::of(&series),
        series,
        cpu_ms: s.cpu_ms,
        drawn: s.drawn,
        gpu: s.gpu,
        rss: s.rss,
        gpu_name: s.gpu_name.clone(),
        size: s.size,
    }
}

/// Colour of a frame time: green up to 60 fps, amber up to 30, red below.
fn heat(ms: f64) -> egui::Color32 {
    if ms <= 17.5 {
        crate::tokens::state::OK
    } else if ms <= 34.0 {
        crate::tokens::state::WARN
    } else {
        crate::tokens::state::CRITICAL
    }
}

/// The Perf button of a status bar (put it in a right-to-left layout): off, a plain "Perf"; on, the
/// frame rate and time in the colour of their health. A click shows or hides the bubble (F3).
pub fn status_item(ui: &mut egui::Ui) {
    let on = enabled();
    let (text, color) = match (on, snapshot().summary) {
        (true, Some(m)) => (ta("perf.status", &[&format!("{:.0}", m.fps), &format!("{:.1}", m.avg_ms)]), heat(m.avg_ms)),
        (true, None) => (t("perf.waiting"), ui.visuals().weak_text_color()),
        (false, _) => (t("perf.status_off"), ui.visuals().weak_text_color()),
    };
    let button = egui::Button::new(egui::RichText::new(text).monospace().size(12.0).color(color)).small().frame(on);
    if ui.add(button).on_hover_text(t("perf.tip")).clicked() {
        toggle();
    }
}

/// The frame rate and time of the last frames, with the colour of their health.
pub fn live() -> Option<(String, egui::Color32)> {
    snapshot().summary.map(|m| (ta("perf.status", &[&format!("{:.0}", m.fps), &format!("{:.1}", m.avg_ms)]), heat(m.avg_ms)))
}

/// What to paste into a report of slowness: the graphics card, the picture, the frame times, the memory.
/// The machine in one line: the graphics card and the size of what is drawn (empty until the first frame).
pub fn machine() -> String {
    let s = STATE.lock().unwrap();
    if s.gpu_name.is_empty() {
        return String::new();
    }
    format!("{} \u{b7} {} \u{d7} {} px", s.gpu_name, s.size.0, s.size.1)
}

pub fn diagnostic() -> String {
    let (gpu, size, instances) = {
        let s = STATE.lock().unwrap();
        (s.gpu_name.clone(), s.size, s.drawn.instances)
    };
    let mut lines = vec![format!("Tessera {}", env!("CARGO_PKG_VERSION")), gpu, format!("{} × {} px, {instances} instances", size.0, size.1)];
    if let Some(m) = snapshot().summary {
        lines.push(format!("{:.0} fps, {:.1} ms avg, {:.1} ms worst, {} frames", m.fps, m.avg_ms, m.worst_ms, m.frames));
    }
    if let Some(bytes) = process_memory() {
        lines.push(format!("memory {}", megabytes(bytes)));
    }
    lines.push(format!("performance: {}", crate::performance::current().to_text()));
    lines.join("\n")
}

/// Handles F3 and draws the bubble when it is on. Call once per egui layout.
pub fn overlay(ctx: &egui::Context) {
    if ctx.input(|i| i.key_pressed(egui::Key::F3)) {
        toggle();
    }
    if !enabled() {
        return;
    }
    let snap = snapshot();
    egui::Area::new(egui::Id::unique("perf_bubble"))
        // above the Perf button of the status bar
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-10.0, -34.0))
        .order(egui::Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            use crate::tokens::{bg, border, radius, text};
            egui::Frame::new().fill(bg::PANEL).stroke(egui::Stroke::new(1.0, border::PANEL)).corner_radius(radius::PANEL).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                ui.set_width(264.0);
                let mono = |s: String| egui::RichText::new(s).monospace().size(11.5).color(text::SOFT);
                match &snap.summary {
                    Some(m) => {
                        ui.horizontal(|ui| {
                            tile(ui, "FPS", &format!("{:.0}", m.fps), heat(m.avg_ms));
                            tile(ui, "ms", &format!("{:.1}", m.avg_ms), text::MAIN);
                            tile(ui, "CPU", &format!("{:.1}", snap.cpu_ms), text::MAIN);
                            tile(ui, "1 %", &format!("{:.0}", m.low1_fps), heat(m.p99_ms));
                        });
                        ui.add_space(6.0);
                        sparkline(ui, &snap.series, m.worst_ms);
                    }
                    None => {
                        ui.label(mono(t("perf.waiting")));
                    }
                }
                ui.add_space(6.0);
                ui.label(mono(ta("perf.draw", &[&compact(snap.drawn.draw_calls as u64), &compact(snap.drawn.triangles), &compact(snap.drawn.segments)])));
                ui.label(mono(ta("perf.instances", &[&compact(snap.drawn.instances)])));
                ui.add_space(6.0);
                match snap.rss {
                    Some(b) => meter(ui, "RAM", &megabytes(b), b as f64 / (16.0 * 1_073_741_824.0)),
                    None => {
                        ui.label(mono(t("perf.ram_unknown")));
                    }
                }
                let gpu = snap.gpu.parts + snap.gpu.scenes;
                meter(ui, "GPU", &megabytes(gpu), gpu as f64 / (8.0 * 1_073_741_824.0));
                if !snap.gpu_name.is_empty() {
                    ui.label(mono(ta("perf.gpu", &[&snap.gpu_name, &snap.size.0.to_string(), &snap.size.1.to_string()])));
                }
                ui.label(egui::RichText::new(t("perf.hint")).size(10.5).color(text::DIM));
            });
        });
}

/// A figure with its caption under it (the tiles of the performance panel).
fn tile(ui: &mut egui::Ui, caption: &str, value: &str, color: egui::Color32) {
    use crate::tokens::{bg, radius, text};
    egui::Frame::new().fill(bg::FIELD).corner_radius(radius::FIELD).inner_margin(egui::Margin::symmetric(6, 4)).show(ui, |ui| {
        ui.set_width(48.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new(value).monospace().size(14.0).strong().color(color));
            ui.label(egui::RichText::new(caption).size(10.0).color(text::DIM));
        });
    });
}

/// A labelled bar for a memory figure; `fraction` of a typical budget, amber past 60 %, red past 85 %.
fn meter(ui: &mut egui::Ui, label: &str, value: &str, fraction: f64) {
    use crate::tokens::{bg, state, text};
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(10.5).color(text::DIM));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(value).monospace().size(11.0).color(text::SOFT)));
    });
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 5.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 2.5, bg::FIELD);
    let f = fraction.clamp(0.0, 1.0) as f32;
    let color = if f > 0.85 { state::CRITICAL } else if f > 0.6 { state::WARN } else { state::OK };
    ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * f.max(0.01), rect.height())), 2.5, color);
}

/// Frame times as a small bar chart; the line is 60 fps.
fn sparkline(ui: &mut egui::Ui, series: &[f64], worst: f64) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 56.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, crate::tokens::radius::FIELD, crate::tokens::bg::GRAPH);
    let top = worst.max(34.0);
    let y = |ms: f64| rect.bottom() - (ms / top).min(1.0) as f32 * rect.height();
    let shown = &series[series.len().saturating_sub(300)..];
    let step = rect.width() / 300.0;
    for (i, ms) in shown.iter().enumerate() {
        let x = rect.right() - (shown.len() - i) as f32 * step;
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(x, y(*ms)), egui::pos2(x + step.max(1.0) - 0.5, rect.bottom())), 0.0, heat(*ms));
    }
    let line = y(16.7);
    painter.line_segment([egui::pos2(rect.left(), line), egui::pos2(rect.right(), line)], egui::Stroke::new(1.0, egui::Color32::from_white_alpha(70)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_of_frame_times() {
        assert_eq!(Summary::of(&[]), None);
        let even = Summary::of(&[16.0; 50]).unwrap();
        assert_eq!((even.frames, even.avg_ms, even.worst_ms, even.p99_ms), (50, 16.0, 16.0, 16.0));
        assert!((even.fps - 62.5).abs() < 1e-9 && (even.low1_fps - 62.5).abs() < 1e-9);
        // 99 fast frames and one stutter: the worst is the stutter; with 100 frames the 99th
        // percentile (nearest rank) is still a fast frame, with 50 it is the stutter.
        let mut hundred = vec![10.0; 99];
        hundred.push(100.0);
        let s = Summary::of(&hundred).unwrap();
        assert_eq!((s.worst_ms, s.p99_ms), (100.0, 10.0));
        let mut fifty = vec![10.0; 49];
        fifty.push(100.0);
        let s = Summary::of(&fifty).unwrap();
        assert_eq!((s.worst_ms, s.p99_ms, s.low1_fps), (100.0, 100.0, 10.0));
        assert!((s.avg_ms - 11.8).abs() < 1e-9);
    }

    #[test]
    fn numbers_are_compact() {
        assert_eq!([compact(0), compact(999), compact(1_000), compact(1_234_567)], ["0", "999", "1.0 k", "1.2 M"]);
        assert_eq!(megabytes(48 * 1024), "48 KB");
        assert_eq!([megabytes(0), megabytes(5 * 1_048_576), megabytes(312 * 1_048_576), megabytes(1536 * 1_048_576)], ["0 KB", "5.0 MB", "312 MB", "1.5 GB"]);
    }

    #[test]
    fn heat_follows_the_frame_rate() {
        assert_eq!(heat(16.0), crate::tokens::state::OK);
        assert_eq!(heat(30.0), crate::tokens::state::WARN);
        assert_eq!(heat(50.0), crate::tokens::state::CRITICAL);
    }

    #[test]
    fn the_bubble_draws_only_when_on() {
        let ctx = egui::Context::default();
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))),
            ..Default::default()
        };
        set_enabled(false);
        let off = ctx.run_ui(input(), |ui| overlay(ui.ctx()));
        let off_shapes = off.shapes.len();
        off.drop_without_applying_deltas();
        set_enabled(true);
        let on = ctx.run_ui(input(), |ui| overlay(ui.ctx()));
        assert!(on.shapes.len() > off_shapes, "the bubble adds shapes");
        on.drop_without_applying_deltas();
        set_enabled(false);
    }
}
