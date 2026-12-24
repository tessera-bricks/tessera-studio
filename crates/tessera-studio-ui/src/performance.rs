//! How fast against how fine the 3D views are drawn: three levels and their details, kept in the preferences.
//! Only the windows follow them: captures, videos and the notice are drawn in full.

use crate::i18n::t;
use std::sync::RwLock;
use std::time::Duration;
use tessera_render::{Renderer, Stereo, View};

pub use tessera_player::performance::{Performance, BALANCED, ECO, LEVELS, QUALITY};

/// The names and purposes of [`LEVELS`], as translation keys.
const TEXTS: [(&str, &str); 3] = [("quality.full", "quality.full_hint"), ("quality.balanced", "quality.balanced_hint"), ("quality.eco", "quality.eco_hint")];
const SCALES: [u32; 5] = [200, 150, 100, 75, 50];
const RATES: [Option<u32>; 3] = [None, Some(60), Some(30)];

/// The name of its level, or "custom".
pub fn name(p: Performance) -> String {
    t(p.level().map_or("quality.custom", |i| TEXTS[i].0))
}

static CURRENT: RwLock<Performance> = RwLock::new(QUALITY);
static OPEN: RwLock<bool> = RwLock::new(false);

pub fn current() -> Performance {
    *CURRENT.read().unwrap_or_else(|e| e.into_inner())
}

pub fn set(p: Performance) {
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = p;
}

/// Where the browser keeps the choice.
#[cfg(target_arch = "wasm32")]
const KEY: &str = "tessera.performance";

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

#[cfg(target_arch = "wasm32")]
fn stored() -> Option<String> {
    storage()?.get_item(KEY).ok()?
}

#[cfg(not(target_arch = "wasm32"))]
fn stored() -> Option<String> {
    crate::config::Settings::load().performance
}

#[cfg(target_arch = "wasm32")]
fn store(text: String) {
    // a private window may refuse: the choice then lasts as long as the page
    if let Some(s) = storage() {
        let _ = s.set_item(KEY, &text);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn store(text: String) {
    let mut settings = crate::config::Settings::load();
    settings.performance = Some(text);
    if let Err(e) = settings.save() {
        crate::applog::error(&format!("cannot save the preferences: {e}"));
    }
}

/// Takes up the choice kept from last time (at start-up).
pub fn load() {
    if let Some(text) = stored() {
        set(Performance::parse(&text));
    }
}

fn keep(p: Performance) {
    set(p);
    if !cfg!(test) {
        store(p.to_text());
    }
}

/// The least time between two frames.
pub fn frame_interval() -> Option<Duration> {
    current().fps.map(|n| Duration::from_secs(1) / n)
}

/// Shows the settings window.
pub fn open() {
    *OPEN.write().unwrap_or_else(|e| e.into_inner()) = true;
}

/// Puts the 3D views in `target`, as the settings say, and asks for the frame that sharpens a moving one.
pub fn draw(ctx: &egui::Context, renderer: &mut Renderer, target: &wgpu::TextureView, size: (u32, u32), background: [f64; 3], views: &[View], stereo: &Stereo) {
    renderer.set_picture_quality(current().picture());
    renderer.render_kept(target, size, background, views, stereo);
    if let Some(wait) = renderer.picture_settles_in() {
        // egui wakes a frame early: a little more, so that the view has settled by then
        ctx.request_repaint_after(wait + Duration::from_millis(40));
    }
}

fn row(ui: &mut egui::Ui, label: &str, choices: &[String], selected: usize) -> Option<usize> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(170.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(170.0);
            ui.label(label);
        });
        let choices: Vec<(&str, bool)> = choices.iter().map(|c| (c.as_str(), true)).collect();
        ui.vertical(|ui| picked = crate::widgets::segmented(ui, &choices, selected));
    });
    picked
}

/// The settings window, when it is open.
pub fn window(ctx: &egui::Context) {
    let mut open = *OPEN.read().unwrap_or_else(|e| e.into_inner());
    if !open {
        return;
    }
    let title = t("quality.title");
    crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "quality", title: &title, width: 520.0 }, &mut open, |ui| {
        use crate::window_frame as frame;
        // the machine, above the settings
        let machine = crate::perf::machine();
        if !machine.is_empty() {
            frame::banner_text(ui, frame::Tone::Info, &machine, None);
        }
        frame::body(ui, |ui| {
            controls(ui);
            if let Some((text, color)) = crate::perf::live() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(text).monospace().color(color));
            }
        });
        if frame::actions_plain(ui, &[], &t("quality.copy_report"), true) == crate::widgets::Footer::Main {
            ui.ctx().copy_text(crate::perf::diagnostic());
        }
    });
    *OPEN.write().unwrap_or_else(|e| e.into_inner()) = open;
}

/// The quick choice of the chip in the 3D view: the three levels, the measure, the way to the details.
pub fn quick_menu(ui: &mut egui::Ui) {
    let st = crate::dock::CardStyle::of(ui.visuals());
    let p = current();
    ui.set_width(264.0);
    ui.spacing_mut().item_spacing.y = 6.0;
    for (i, (name, hint)) in TEXTS.iter().enumerate() {
        let on = p.level() == Some(i);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(264.0, 40.0), egui::Sense::click());
        let paint = ui.painter();
        paint.rect_filled(rect, 7.0, if on { st.active.gamma_multiply(0.18) } else { st.header });
        if on || resp.hovered() {
            paint.rect_stroke(rect, 7.0, egui::Stroke::new(1.0, if on { st.active } else { st.grip }), egui::StrokeKind::Inside);
        }
        paint.text(rect.left_top() + egui::vec2(12.0, 6.0), egui::Align2::LEFT_TOP, t(name), egui::FontId::proportional(12.0), if on { st.active } else { st.title });
        paint.text(rect.left_top() + egui::vec2(12.0, 23.0), egui::Align2::LEFT_TOP, t(hint), egui::FontId::proportional(9.5), st.grip);
        if resp.clicked() {
            keep(LEVELS[i].1);
            ui.close();
        }
    }
    if let Some((text, color)) = crate::perf::live() {
        ui.label(egui::RichText::new(text).monospace().size(11.0).color(color));
        ui.ctx().request_repaint_after(Duration::from_millis(500));
    }
    let mut meters = crate::perf::enabled();
    if ui.checkbox(&mut meters, t("quality.meters")).changed() {
        crate::perf::set_enabled(meters);
    }
    ui.separator();
    if ui.add(egui::Label::new(egui::RichText::new(t("quality.more")).size(11.0).color(st.active)).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        open();
        ui.close();
    }
}

/// The levels and their details, kept as soon as they are changed (the window, and a page of the settings).
pub fn controls(ui: &mut egui::Ui) {
    let before = current();
    let mut p = before;
    ui.set_width(390.0);
    let names: Vec<String> = TEXTS.iter().map(|l| t(l.0)).collect();
    let choices: Vec<(&str, bool)> = names.iter().map(|n| (n.as_str(), true)).collect();
    if let Some(i) = crate::widgets::segmented(ui, &choices, p.level().unwrap_or(usize::MAX)) {
        p = LEVELS[i].1;
    }
    ui.label(egui::RichText::new(t(p.level().map_or("quality.custom_hint", |i| TEXTS[i].1))).weak());
    ui.separator();
    ui.horizontal(|ui| {
        crate::widgets::caption(ui, &t("quality.details"));
        if p.level().is_none() {
            ui.label(egui::RichText::new(t("quality.custom")).color(crate::dock::CardStyle::of(ui.visuals()).active));
        }
    });
    if let Some(i) = row(ui, &t("quality.antialias"), &[t("quality.on"), t("quality.off")], usize::from(!p.antialias)) {
        p.antialias = i == 0;
    }
    let scales: Vec<String> = SCALES.iter().map(|s| format!("{s} %")).collect();
    if let Some(i) = row(ui, &t("quality.scale"), &scales, SCALES.iter().position(|&s| s == p.scale).unwrap_or(usize::MAX)) {
        p.scale = SCALES[i];
    }
    let rates: Vec<String> = RATES.iter().map(|r| r.map_or_else(|| t("quality.max"), |n| n.to_string())).collect();
    if let Some(i) = row(ui, &t("quality.fps"), &rates, RATES.iter().position(|&r| r == p.fps).unwrap_or(usize::MAX)) {
        p.fps = RATES[i];
    }
    ui.add_space(4.0);
    ui.checkbox(&mut p.lighten, t("quality.lighten"));
    ui.label(egui::RichText::new(t("quality.lighten_hint")).size(11.0).weak());
    ui.separator();
    ui.label(t("quality.captures"));
    if p != before {
        keep(p);
        ui.ctx().request_repaint();
    }
}
