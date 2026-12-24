//! The recent files of the start screen: a thumbnail, the type, what the file holds (parts, steps), its size, its date and path,
//! a menu of actions, a filter by type, a search and a sort.

use crate::i18n::{t, ta};
use crate::icons::Glyph;
use crate::shell::Shell;
use crate::tokens::{bg, border, radius, state, text, ACCENT};
use egui::{Align2, Color32, RichText, Sense, Stroke, Vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

/// Where the picture of a model file is (put here by the application, which owns the picture cache).
pub static THUMBNAIL: OnceLock<fn(&Path) -> Option<PathBuf>> = OnceLock::new();

/// Draws a picture for an archive that has none: (archive, name of its model file, the model) -> a PNG file.
pub static ARCHIVE_PICTURE: OnceLock<fn(&Path, &str, &[u8]) -> Option<PathBuf>> = OnceLock::new();

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Mpd,
    Ldr,
    Dat,
    Tsra,
    Other,
}

impl Kind {
    fn of(path: &Path) -> Kind {
        match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
            Some("mpd") => Kind::Mpd,
            Some("ldr") => Kind::Ldr,
            Some("dat") => Kind::Dat,
            Some("tsra") => Kind::Tsra,
            _ => Kind::Other,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Kind::Mpd => "MPD",
            Kind::Ldr => "LDR",
            Kind::Dat => "DAT",
            Kind::Tsra => "TSRA",
            Kind::Other => "…",
        }
    }
    fn color(self) -> Color32 {
        match self {
            Kind::Mpd => Color32::from_rgb(0x5B, 0x8D, 0xEF),
            Kind::Ldr => Color32::from_rgb(0x5F, 0xD0, 0x68),
            Kind::Dat => Color32::from_rgb(0xC5, 0x8B, 0xFF),
            Kind::Tsra => ACCENT,
            Kind::Other => text::DIM,
        }
    }
    fn rank(self) -> u8 {
        self as u8
    }
}

/// One part of an archive (a small tag under its name).
#[derive(Clone, Copy, PartialEq)]
enum Chip {
    Model,
    Scene,
    Cams(usize),
    Anim(f64),
    Notice,
}

impl Chip {
    fn label(self) -> String {
        match self {
            Chip::Model => t("start.c_model"),
            Chip::Scene => t("start.c_scene"),
            Chip::Cams(n) => ta("start.c_cams", &[&n.to_string()]),
            Chip::Anim(s) => ta("start.c_anim", &[&format!("{}", s.round() as i64)]),
            Chip::Notice => t("start.c_notice"),
        }
    }
    fn color(self) -> Color32 {
        match self {
            Chip::Model => Color32::from_rgb(0x5B, 0x8D, 0xEF),
            Chip::Scene => Color32::from_rgb(0x5F, 0xD0, 0x68),
            Chip::Cams(_) => ACCENT,
            Chip::Anim(_) => Color32::from_rgb(0xF2, 0x5C, 0x54),
            Chip::Notice => Color32::from_rgb(0xC5, 0x8B, 0xFF),
        }
    }
}

/// A picture read from an archive: size and RGBA pixels.
type Picture = std::sync::Arc<([usize; 2], Vec<u8>)>;

/// What is read from a file, kept while the file does not change. Read on a thread of its own: `loading` until it is done.
#[derive(Clone, Default)]
struct Info {
    size: u64,
    modified: Option<SystemTime>,
    parts: Option<u32>,
    refs: Option<u32>,
    steps: u32,
    date: String,
    chips: Vec<Chip>,
    picture: Option<Picture>,
    loading: bool,
}

static INFO: Mutex<Option<HashMap<PathBuf, Info>>> = Mutex::new(None);

fn scan_model(src: &str, info: &mut Info) {
    let mut parts = 0u32;
    let mut steps = 0u32;
    let mut names = std::collections::HashSet::new();
    for line in src.lines() {
        let l = line.trim_start();
        if l.starts_with("1 ") && l.to_ascii_lowercase().ends_with(".dat") {
            parts += 1;
            if let Some(n) = l.split_whitespace().last() {
                names.insert(n.to_ascii_lowercase());
            }
        } else if l.starts_with("0 STEP") {
            steps += 1;
        }
    }
    info.parts = Some(parts);
    info.refs = Some(names.len() as u32);
    info.steps = steps;
}

fn read_info(path: &Path, mut info: Info) -> Info {
    let kind = Kind::of(path);
    if matches!(kind, Kind::Mpd | Kind::Ldr | Kind::Dat) && info.size <= 64 << 20 {
        if let Ok(src) = std::fs::read_to_string(path) {
            scan_model(&src, &mut info);
        }
    } else if kind == Kind::Tsra && info.size <= 256 << 20 {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(a) = tessera_player::archive::Archive::from_bytes(&bytes) {
                if let Some(m) = &a.model {
                    info.chips.push(Chip::Model);
                    scan_model(&String::from_utf8_lossy(&m.bytes), &mut info);
                }
                if a.stage.is_some() {
                    info.chips.push(Chip::Scene);
                }
                if let Some(c) = a.cameras.as_ref().filter(|c| !c.cameras.is_empty()) {
                    info.chips.push(Chip::Cams(c.cameras.len()));
                }
                if let Some(an) = a.animation.as_ref().filter(|an| an.timeline.duration > 0.0) {
                    info.chips.push(Chip::Anim(an.timeline.duration));
                }
                if a.notice.is_some() {
                    info.chips.push(Chip::Notice);
                }
                let drawn = if a.thumbnail.is_none() { a.model.as_ref().and_then(|m| ARCHIVE_PICTURE.get().and_then(|f| f(path, &m.file_name, &m.bytes))).and_then(|f| std::fs::read(f).ok()) } else { None };
                if let Some(png) = a.thumbnail.as_ref().or(drawn.as_ref()) {
                    if let Ok(img) = image::load_from_memory(png) {
                        let img = img.thumbnail(480, 480).to_rgba8();
                        info.picture = Some(std::sync::Arc::new(([img.width() as usize, img.height() as usize], img.into_raw())));
                    }
                }
            }
        }
    }
    let secs = info.modified.and_then(|m| m.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    info.date = format_date(secs);
    info.loading = false;
    info
}

/// What is known of `path` now; the rest is read in the background (the screen is redrawn when it arrives).
fn info_of(ctx: &egui::Context, path: &Path) -> Info {
    let meta = std::fs::metadata(path).ok();
    let size = meta.as_ref().map_or(0, |m| m.len());
    let modified = meta.and_then(|m| m.modified().ok());
    let mut guard = INFO.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    if let Some(i) = map.get(path).filter(|i| i.size == size && i.modified == modified) {
        return i.clone();
    }
    let start = Info { size, modified, loading: true, ..Default::default() };
    map.insert(path.to_path_buf(), start.clone());
    let (p, c) = (path.to_path_buf(), ctx.clone());
    let work = move || {
        let done = read_info(&p, Info { loading: true, size, modified, ..Default::default() });
        INFO.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(p, done);
        c.request_repaint();
    };
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(work);
    #[cfg(target_arch = "wasm32")]
    work();
    start
}

/// Year, month (1..12), day, hour, minute of `secs` in local time (the system's `date`), else in UTC.
fn local_parts(secs: u64) -> (i64, usize, i64, i64, i64) {
    #[cfg(unix)]
    {
        let arg = if cfg!(target_os = "macos") { vec!["-r".to_string(), secs.to_string()] } else { vec!["-d".to_string(), format!("@{secs}")] };
        if let Ok(out) = std::process::Command::new("date").args(&arg).arg("+%Y-%m-%d-%H-%M").output() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let v: Vec<i64> = s.split('-').filter_map(|p| p.parse().ok()).collect();
            if v.len() == 5 {
                return (v[0], v[1] as usize, v[2], v[3], v[4]);
            }
        }
    }
    let days = (secs / 86400) as i64;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m as usize, d, (secs % 86400 / 3600) as i64, (secs % 3600 / 60) as i64)
}

/// "10 déc. 2026 · 21:14" for a moment.
pub fn date_text(at: SystemTime) -> String {
    format_date(at.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

/// A date without the time: `22 déc. 2026`.
pub fn day_text(at: SystemTime) -> String {
    let secs = at.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if secs == 0 {
        return String::new();
    }
    let (y, m, d, _, _) = local_parts(secs);
    let months = t("start.months");
    format!("{d} {} {y}", months.split(',').nth(m.saturating_sub(1)).unwrap_or(""))
}

fn format_date(secs: u64) -> String {
    if secs == 0 {
        return String::new();
    }
    let (y, m, d, h, mi) = local_parts(secs);
    let months = t("start.months");
    let name = months.split(',').nth(m.saturating_sub(1)).unwrap_or("").to_string();
    format!("{d} {name} {y} · {h:02}:{mi:02}")
}

fn relative(modified: Option<SystemTime>) -> String {
    let Some(age) = modified.and_then(|m| SystemTime::now().duration_since(m).ok()).map(|d| d.as_secs()) else { return String::new() };
    match age {
        0..=59 => t("start.now"),
        60..=3599 => ta("start.ago_min", &[&(age / 60).to_string()]),
        3600..=86399 => ta("start.ago_hour", &[&(age / 3600).to_string()]),
        _ => ta("start.ago_day", &[&(age / 86400).to_string()]),
    }
}

fn size_text(bytes: u64) -> String {
    let f = |v: f64, unit: &str| format!("{:.1}", v).replace('.', &t("start.decimal")) + " " + unit;
    match bytes {
        0..=1023 => format!("{bytes} {}", t("start.unit_b")),
        1024..=1_048_575 => f(bytes as f64 / 1024.0, &t("start.unit_kb")),
        _ => f(bytes as f64 / 1_048_576.0, &t("start.unit_mb")),
    }
}

fn thousands(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('\u{00A0}');
        }
        out.push(c);
    }
    out
}

#[derive(Clone, Default)]
struct View {
    filter: usize,
    sort: usize,
    query: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Open,
    Reveal,
    CopyPath,
    Duplicate,
    Remove,
    Locate,
    /// Open the model in the editor, on the comparison with its draft.
    Compare,
    /// Keep at the top of the list, or stop.
    Pin,
    /// Forget every file that cannot be found any more.
    RemoveMissing,
}

// nothing to reveal a file with in a browser
#[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
fn reveal(path: &Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path.parent().unwrap_or(path)).spawn();
}

fn menu_items(ui: &mut egui::Ui, path: &Path, pinned: bool, has_draft: bool, act: &mut Option<(Action, PathBuf)>) {
    let mut item = |ui: &mut egui::Ui, key: &str, a: Action| {
        if ui.button(t(key)).clicked() {
            *act = Some((a, path.to_path_buf()));
            ui.close();
        }
    };
    item(ui, "start.m_open", Action::Open);
    if has_draft {
        item(ui, "compare.open_menu", Action::Compare);
    }
    ui.separator();
    item(ui, if pinned { "start.m_unpin" } else { "start.m_pin" }, Action::Pin);
    item(ui, if cfg!(target_os = "macos") { "start.m_reveal_mac" } else { "start.m_reveal" }, Action::Reveal);
    item(ui, "start.m_copy_path", Action::CopyPath);
    ui.separator();
    item(ui, "start.m_duplicate", Action::Duplicate);
    ui.separator();
    item(ui, "start.m_remove", Action::Remove);
    item(ui, "start.remove_missing", Action::RemoveMissing);
}

fn file_texture(ctx: &egui::Context, picture: &Path) -> Option<egui::TextureHandle> {
    let id = egui::Id::NULL.with(("recent_thumb", picture));
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let img = image::open(picture).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let tex = ctx.load_texture("recent_thumb", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

fn archive_texture(ctx: &egui::Context, path: &Path, info: &Info) -> Option<egui::TextureHandle> {
    let pic = info.picture.as_ref()?;
    let id = egui::Id::NULL.with(("recent_archive_thumb", path, info.modified));
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let tex = ctx.load_texture("recent_archive_thumb", egui::ColorImage::from_rgba_unmultiplied(pic.0, &pic.1), egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

/// Draws `tex` filling `rect` (the excess is cut off, nothing is squeezed).
fn cover(ui: &mut egui::Ui, tex: &egui::TextureHandle, rect: egui::Rect) {
    let s = tex.size_vec2();
    let (ar, ai) = (rect.aspect_ratio(), s.x / s.y);
    let (kx, ky) = if ai > ar { (ar / ai, 1.0) } else { (1.0, ai / ar) };
    let uv = egui::Rect::from_min_max(egui::pos2(0.5 - kx / 2.0, 0.5 - ky / 2.0), egui::pos2(0.5 + kx / 2.0, 0.5 + ky / 2.0));
    egui::Image::from_texture(tex).uv(uv).corner_radius(8.0).paint_at(ui, rect);
}

fn paint_thumb(ui: &mut egui::Ui, rect: egui::Rect, path: &Path, kind: Kind, missing: bool, info: Option<&Info>) {
    let p = ui.painter().clone();
    if missing {
        p.rect_filled(rect, 8.0, bg::FIELD);
        crate::icons::paint(&p, rect.center(), 22.0, Glyph::Warn, state::WARN);
        return;
    }
    let tex = match kind {
        Kind::Mpd | Kind::Ldr => {
            let pic = THUMBNAIL.get().and_then(|f| f(path));
            // being drawn in the background: look again in a moment
            if pic.as_ref().is_some_and(|p| !p.is_file()) {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(700));
            }
            pic.filter(|p| p.is_file()).and_then(|pic| file_texture(ui.ctx(), &pic))
        }
        Kind::Tsra => info.and_then(|i| archive_texture(ui.ctx(), path, i)),
        _ => None,
    };
    if let Some(tex) = tex {
        cover(ui, &tex, rect);
    } else {
        p.rect_filled(rect, 8.0, bg::FIELD);
        let c = rect.center() - Vec2::new(0.0, 6.0);
        match kind {
            Kind::Dat => {
                // a part: wireframe cube
                let a = rect.height().min(rect.width()) * 0.22;
                let s = Stroke::new(1.2, text::ICON_OFF);
                let top = [c + Vec2::new(0.0, -a / 2.0), c + Vec2::new(a, 0.0), c + Vec2::new(0.0, a / 2.0), c + Vec2::new(-a, 0.0)];
                p.add(egui::Shape::closed_line(top.to_vec(), s));
                let h = a * 1.15;
                for q in [top[3], top[1], top[2]] {
                    p.line_segment([q, q + Vec2::new(0.0, h)], s);
                }
                p.line_segment([top[3] + Vec2::new(0.0, h), top[2] + Vec2::new(0.0, h)], s);
                p.line_segment([top[2] + Vec2::new(0.0, h), top[1] + Vec2::new(0.0, h)], s);
            }
            _ => {
                crate::icons::paint(&p, c, 26.0, Glyph::Page, kind.color().gamma_multiply(0.8));
            }
        }
    }
    // the type, bottom left
    let pill = egui::Rect::from_min_size(rect.left_bottom() + Vec2::new(5.0, -19.0), Vec2::new(kind.label().len() as f32 * 6.0 + 12.0, 14.0));
    p.rect_filled(pill, 4.0, Color32::from_black_alpha(215));
    p.text(pill.center(), Align2::CENTER_CENTER, kind.label(), egui::FontId::proportional(9.0), kind.color());
}

/// A small tag; returns where the next one starts.
fn chip(ui: &egui::Ui, at: egui::Pos2, c: Chip, limit: f32) -> Option<f32> {
    let label = c.label();
    let w = label.chars().count() as f32 * 6.0 + 26.0;
    if at.x + w > limit {
        return None;
    }
    let r = egui::Rect::from_min_size(at, Vec2::new(w, 20.0));
    ui.painter().rect_filled(r, 6.0, c.color().gamma_multiply(0.2));
    ui.painter().rect_filled(egui::Rect::from_center_size(r.left_center() + Vec2::new(10.0, 0.0), Vec2::splat(6.0)), 2.0, c.color());
    ui.painter().text(r.left_center() + Vec2::new(20.0, 0.0), Align2::LEFT_CENTER, label, egui::FontId::proportional(10.5), text::MAIN);
    Some(at.x + w + 6.0)
}

fn dots_button(ui: &mut egui::Ui, rect: egui::Rect, id: egui::Id) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    let hot = resp.hovered() || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    if hot {
        ui.painter().rect_filled(rect, radius::BUTTON, bg::HOVER);
    }
    for dx in [-6.0, 0.0, 6.0] {
        ui.painter().circle_filled(rect.center() + Vec2::new(dx, 0.0), 1.8, if hot { text::MAIN } else { text::SECONDARY });
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The three number columns of a banner: parts, steps, size (right aligned, fixed-width figures).
fn figures(kind: Kind, info: &Info) -> [String; 3] {
    let dash = if info.loading { "…".to_string() } else { "—".to_string() };
    match (kind, info.parts) {
        (Kind::Dat, _) | (_, None) => [dash.clone(), dash, size_text(info.size)],
        (_, Some(n)) => [thousands(n), if info.steps > 0 { thousands(info.steps) } else { dash }, size_text(info.size)],
    }
}

/// What the file is, under its name.
fn subtitle(kind: Kind, info: &Info) -> String {
    match kind {
        Kind::Mpd => t("start.sub_mpd"),
        Kind::Ldr => t("start.sub_ldr"),
        Kind::Dat => ta("start.sub_dat", &[&info.refs.unwrap_or(0).to_string()]),
        Kind::Tsra => t("start.sub_tsra"),
        Kind::Other => String::new(),
    }
}

/// The unsaved work kept for `path`, looked at again every couple of seconds only.
fn draft_of(ctx: &egui::Context, path: &Path) -> Option<SystemTime> {
    let lookup = super::DRAFT_OF.get()?;
    let id = egui::Id::NULL.with(("start_draft", path));
    let now = std::time::Instant::now();
    if let Some((at, found)) = ctx.data(|d| d.get_temp::<(std::time::Instant, Option<SystemTime>)>(id)) {
        if now.duration_since(at).as_secs_f32() < 2.0 {
            return found;
        }
    }
    let found = lookup(path);
    ctx.data_mut(|d| d.insert_temp(id, (now, found)));
    found
}

/// The amber label of a file with unsaved work, on the line under the name. Returns where it ends.
fn draft_label(ui: &egui::Ui, at: egui::Pos2, since: SystemTime) -> f32 {
    const AMBER: Color32 = Color32::from_rgb(0xFF, 0xB3, 0x00);
    let text = ta("start.draft", &[&relative(Some(since))]);
    let galley = ui.painter().layout_no_wrap(text, egui::FontId::proportional(10.5), AMBER);
    let rect = egui::Rect::from_min_size(at, Vec2::new(galley.size().x + 28.0, 20.0));
    ui.painter().rect_filled(rect, 10.0, AMBER.gamma_multiply(0.19));
    ui.painter().rect_stroke(rect, 10.0, Stroke::new(1.0, AMBER), egui::StrokeKind::Inside);
    ui.painter().circle_filled(rect.left_center() + Vec2::new(11.0, 0.0), 3.5, AMBER);
    ui.painter().galley(rect.left_center() + Vec2::new(20.0, -galley.size().y / 2.0), galley, AMBER);
    rect.right() + 10.0
}

fn row(ui: &mut egui::Ui, path: &Path, pinned: bool, act: &mut Option<(Action, PathBuf)>) {
    let kind = Kind::of(path);
    let missing = !path.exists();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 124.0), Sense::click());
    let hover = resp.hovered() && !missing;
    ui.painter().rect_filled(rect, radius::PANEL, if hover { bg::HEADER } else { bg::PANEL });
    ui.painter().rect_stroke(rect, radius::PANEL, Stroke::new(if hover { 1.4 } else { 1.0 }, if hover { ACCENT } else { border::PANEL }), egui::StrokeKind::Inside);
    let draft = if missing { None } else { draft_of(ui.ctx(), path) };
    if draft.is_some() {
        ui.painter().rect_stroke(rect, radius::PANEL, Stroke::new(1.4, Color32::from_rgb(0xFF, 0xB3, 0x00)), egui::StrokeKind::Inside);
    }
    let info = if missing { Info::default() } else { info_of(ui.ctx(), path) };
    paint_thumb(ui, egui::Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::new(156.0, rect.height() - 12.0)), path, kind, missing, Some(&info));
    if hover {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::NULL.with("start_preview"), path.to_path_buf()));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // a pinned file: a mark on its edge
    if pinned {
        ui.painter().rect_filled(egui::Rect::from_min_size(rect.min + Vec2::new(1.0, 10.0), Vec2::new(3.0, rect.height() - 20.0)), 1.5, ACCENT);
    }
    let tx = rect.left() + 180.0;
    let font = |s: f32| egui::FontId::proportional(s);
    let mono = |s: f32| egui::FontId::monospace(s);
    let shown = home_relative(path);
    let id = ui.scope_id().with(("recent_row", path));
    let sep = rect.right() - 76.0; // the vertical rule: the menu lives right of it
    let cols = [sep - 252.0, sep - 144.0, sep - 28.0];
    let clip = |s: &str, n: usize| if s.chars().count() > n { format!("{}…{}", s.chars().take(n / 3).collect::<String>(), s.chars().skip(s.chars().count() - n * 2 / 3).collect::<String>()) } else { s.to_string() };
    let name_end = if missing { rect.right() - 340.0 } else { cols[0] - 40.0 };
    ui.painter().with_clip_rect(egui::Rect::from_min_max(egui::pos2(tx, rect.top()), egui::pos2(name_end, rect.bottom()))).text(egui::pos2(tx, rect.top() + 16.0), Align2::LEFT_TOP, name, font(14.5), if missing { text::DIM } else { text::MAIN });
    if missing {
        ui.painter().text(egui::pos2(tx, rect.top() + 40.0), Align2::LEFT_TOP, t("start.missing"), font(12.0), state::WARN);
        ui.painter().text(egui::pos2(tx, rect.bottom() - 26.0), Align2::LEFT_TOP, clip(&shown, ((rect.right() - 340.0 - tx) / 6.3) as usize), mono(10.5), text::DIM);
        let b1 = egui::Rect::from_min_size(egui::pos2(rect.right() - 330.0, rect.top() + 26.0), Vec2::new(110.0, 30.0));
        let b2 = egui::Rect::from_min_size(egui::pos2(rect.right() - 210.0, rect.top() + 26.0), Vec2::new(190.0, 30.0));
        for (b, key, a, i) in [(b1, "start.locate", Action::Locate, 0), (b2, "start.m_remove", Action::Remove, 1)] {
            let r = ui.interact(b, id.with(i), Sense::click());
            ui.painter().rect_filled(b, radius::BUTTON, if r.hovered() { bg::HOVER } else { bg::BUTTON });
            ui.painter().text(b.center(), Align2::CENTER_CENTER, t(key), font(12.0), text::MAIN);
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *act = Some((a, path.to_path_buf()));
            }
        }
        return;
    }
    let p = ui.painter().clone();
    if kind == Kind::Tsra && !info.chips.is_empty() {
        let mut at = egui::pos2(tx, rect.top() + 40.0);
        if let Some(since) = draft {
            at.x = draft_label(ui, egui::pos2(tx, rect.top() + 38.0), since);
        }
        for c in &info.chips {
            match chip(ui, at, *c, cols[0] - 40.0) {
                Some(x) => at.x = x,
                None => break,
            }
        }
    } else {
        // unsaved work: its label first, on the line under the name, so the name keeps the whole width
        let sx = draft.map_or(tx, |since| draft_label(ui, egui::pos2(tx, rect.top() + 38.0), since));
        p.with_clip_rect(egui::Rect::from_min_max(egui::pos2(sx, rect.top()), egui::pos2(cols[0] - 40.0, rect.bottom()))).text(egui::pos2(sx, rect.top() + 42.0), Align2::LEFT_TOP, subtitle(kind, &info), font(11.5), text::SECONDARY);
    }
    // the figures, each under its small label, right aligned
    for (i, (x, v)) in cols.iter().zip(figures(kind, &info)).enumerate() {
        let label = t(["start.col_parts", "start.col_steps", "start.col_size"][i]).to_uppercase();
        p.text(egui::pos2(*x, rect.top() + 16.0), Align2::RIGHT_TOP, label, font(9.0), text::DIM);
        p.text(egui::pos2(*x, rect.top() + 34.0), Align2::RIGHT_TOP, &v, mono(17.0), if v == "—" { text::DIM } else { text::MAIN });
    }
    p.line_segment([egui::pos2(sep, rect.top() + 14.0), egui::pos2(sep, rect.bottom() - 14.0)], Stroke::new(1.0, border::PANEL));
    // the foot: date and time, how long ago, the path
    p.line_segment([egui::pos2(tx, rect.bottom() - 44.0), egui::pos2(sep - 16.0, rect.bottom() - 44.0)], Stroke::new(1.0, border::PANEL));
    p.text(egui::pos2(tx, rect.bottom() - 34.0), Align2::LEFT_TOP, &info.date, font(11.5), text::MAIN);
    p.text(egui::pos2(tx + 148.0, rect.bottom() - 34.0), Align2::LEFT_TOP, relative(info.modified), font(11.0), text::DIM);
    let path_x = tx + 236.0;
    let path_end = if draft.is_some() && matches!(kind, Kind::Mpd | Kind::Ldr) { sep - 140.0 } else { sep - 16.0 };
    p.with_clip_rect(egui::Rect::from_min_max(egui::pos2(path_x, rect.top()), egui::pos2(path_end, rect.bottom()))).text(egui::pos2(path_x, rect.bottom() - 33.0), Align2::LEFT_TOP, clip(&shown, ((path_end - path_x) / 6.3) as usize), mono(10.5), text::DIM);
    let dots = egui::Rect::from_center_size(egui::pos2(sep + 38.0, rect.center().y), Vec2::splat(30.0));
    let d = dots_button(ui, dots, id.with("dots"));
    let can_compare = draft.is_some() && matches!(kind, Kind::Mpd | Kind::Ldr);
    egui::Popup::menu(&d).show(|ui| menu_items(ui, path, pinned, can_compare, act));
    resp.context_menu(|ui| menu_items(ui, path, pinned, can_compare, act));
    // the button of a model with unsaved work: open it on the comparison
    let mut over_compare = false;
    if can_compare {
        let b = egui::Rect::from_min_size(egui::pos2(sep - 124.0, rect.bottom() - 40.0), Vec2::new(108.0, 28.0));
        let r = ui.interact(b, id.with("compare"), Sense::click());
        over_compare = r.hovered();
        ui.painter().rect_filled(b, radius::BUTTON, if r.hovered() { Color32::from_rgb(0xFF, 0xC4, 0x33) } else { Color32::from_rgb(0xFF, 0xB3, 0x00) });
        ui.painter().text(b.center(), Align2::CENTER_CENTER, t("compare.open"), font(12.5), Color32::BLACK);
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("compare.open_hint")).clicked() {
            *act = Some((Action::Compare, path.to_path_buf()));
        }
    }
    if !d.hovered() && !over_compare && resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(ta("start.open_file", &[&path.display().to_string()])).clicked() {
        *act = Some((Action::Open, path.to_path_buf()));
    }
}

fn home_relative(path: &Path) -> String {
    let full = path.display().to_string();
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && full.starts_with(&h) => format!("~{}", &full[h.len()..]),
        _ => full,
    }
}

fn matches_filter(path: &Path, filter: usize) -> bool {
    let kind = Kind::of(path);
    match filter {
        4 => !path.exists(),
        5 => false, // decided by the caller, which knows the drafts
        1 => matches!(kind, Kind::Mpd | Kind::Ldr),
        2 => kind == Kind::Dat,
        3 => kind == Kind::Tsra,
        _ => true,
    }
}

/// The header (filters, search, sort) and the rows. `max_height` is what the list may use.
pub fn list(ui: &mut egui::Ui, shell: &mut Shell, recent: &[PathBuf], max_height: f32) {
    let vid = egui::Id::NULL.with("start_recent_view");
    let mut view: View = ui.ctx().data(|d| d.get_temp(vid)).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{}  ·  {}", t("start.recent").to_uppercase(), recent.len())).size(10.5).color(text::DIM));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let sorts = [t("start.sort_recent"), t("start.sort_name"), t("start.sort_size"), t("start.sort_type")];
            egui::ComboBox::from_id_salt("start_sort").selected_text(ta("start.sort", &[&sorts[view.sort]])).width(150.0).show_ui(ui, |ui| {
                for (i, s) in sorts.iter().enumerate() {
                    ui.selectable_value(&mut view.sort, i, s);
                }
            });
            ui.add(egui::TextEdit::singleline(&mut view.query).hint_text(t("start.search")).desired_width(170.0));
        });
    });
    ui.horizontal(|ui| {
        for (i, key) in ["start.f_all", "start.f_models", "start.f_parts", "start.f_archives"].iter().enumerate() {
            if ui.selectable_label(view.filter == i, t(key)).clicked() {
                view.filter = i;
            }
        }
        // files with unsaved work: their own filter, in the colour of the label
        let drafts = recent.iter().filter(|p| p.exists() && draft_of(ui.ctx(), p).is_some()).count();
        if drafts > 0 {
            let amber = Color32::from_rgb(0xFF, 0xB3, 0x00);
            if ui.selectable_label(view.filter == 5, RichText::new(ta("start.f_drafts", &[&drafts.to_string()])).color(amber)).clicked() {
                view.filter = 5;
            }
        }
        // what cannot be found any more: its own filter, and a way to clear them all
        let missing = recent.iter().filter(|p| !p.exists()).count();
        if missing > 0 {
            if ui.selectable_label(view.filter == 4, ta("start.f_missing", &[&missing.to_string()])).clicked() {
                view.filter = 4;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(t("start.remove_missing")).clicked() {
                    let mut s = crate::config::Settings::load();
                    s.recent.retain(|r| r.exists());
                    let _ = s.save();
                    view.filter = 0;
                }
            });
        }
    });
    ui.add_space(6.0);
    let q = view.query.to_lowercase();
    let mut shown: Vec<&PathBuf> = recent.iter().filter(|p| (if view.filter == 5 { draft_of(ui.ctx(), p).is_some() } else { matches_filter(p, view.filter) }) && (q.is_empty() || p.display().to_string().to_lowercase().contains(&q))).collect();
    match view.sort {
        1 => shown.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase())),
        2 => shown.sort_by_key(|p| std::cmp::Reverse(std::fs::metadata(p).map_or(0, |m| m.len()))),
        3 => shown.sort_by_key(|p| Kind::of(p).rank()),
        _ => {}
    }
    // the pinned files stay on top, whatever the order
    let pinned = crate::config::Settings::load().pinned;
    shown.sort_by_key(|p| !pinned.contains(*p));
    let mut act: Option<(Action, PathBuf)> = None;
    egui::ScrollArea::vertical().max_height(max_height.max(120.0)).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        if shown.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new(t("start.no_match")).size(12.0).color(text::SECONDARY));
        }
        for p in shown {
            row(ui, p, pinned.contains(p), &mut act);
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(vid, view));
    // Duplicate and Locate ask for a file: their answer comes back some frames later
    #[cfg(not(target_arch = "wasm32"))]
    {
        let wanted = act.as_ref().filter(|(a, _)| matches!(a, Action::Duplicate | Action::Locate)).map(|(a, p)| (*a, p.clone()));
        let clicked = wanted.is_some();
        let ask = move || wanted.map(|(a, path)| (a, ask_file(a, &path), path));
        if let Some(Some((a, Some(found), path))) = crate::sysdialog::picked(ui.ctx(), ui.scope_id().with("start.ask"), clicked, ask) {
            file_chosen(shell, a, &path, found);
        }
    }
    if let Some((a, path)) = act {
        apply(ui.ctx(), shell, a, path);
    }
}

/// The panel of Duplicate (where to) and of Locate (which file it is now).
#[cfg(not(target_arch = "wasm32"))]
fn ask_file(action: Action, path: &Path) -> Option<PathBuf> {
    if action == Action::Locate {
        return rfd::FileDialog::new().set_title(t("start.locate").trim_end_matches('…')).pick_file();
    }
    let stem = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut dialog = rfd::FileDialog::new().set_title(t("start.m_duplicate").trim_end_matches('…')).set_file_name(format!("{stem}{}{ext}", t("start.copy_suffix")));
    if let Some(dir) = path.parent() {
        dialog = dialog.set_directory(dir);
    }
    dialog.save_file()
}

#[cfg(not(target_arch = "wasm32"))]
fn file_chosen(shell: &mut Shell, action: Action, path: &Path, chosen: PathBuf) {
    if action == Action::Locate {
        let mut s = crate::config::Settings::load();
        if let Some(r) = s.recent.iter_mut().find(|r| r.as_path() == path) {
            *r = chosen.clone();
        }
        let _ = s.save();
    } else if chosen == path || std::fs::copy(path, &chosen).is_err() {
        return;
    }
    shell.open_file = Some(chosen);
}

fn apply(ctx: &egui::Context, shell: &mut Shell, action: Action, path: PathBuf) {
    match action {
        Action::Open => {
            shell.open_file = Some(path);
        }
        Action::Compare => {
            super::COMPARE_NEXT.store(true, std::sync::atomic::Ordering::Relaxed);
            shell.mode = crate::shell::ModeId::Edit;
            shell.part = false;
            shell.open_file = Some(path);
        }
        Action::Reveal => reveal(&path),
        Action::CopyPath => ctx.copy_text(path.display().to_string()),
        Action::Pin => {
            let mut s = crate::config::Settings::load();
            if s.pinned.contains(&path) {
                s.pinned.retain(|p| p != &path);
            } else {
                s.pinned.push(path);
            }
            let _ = s.save();
        }
        Action::RemoveMissing => {
            let mut s = crate::config::Settings::load();
            s.recent.retain(|r| r.exists());
            s.pinned.retain(|r| r.exists());
            let _ = s.save();
        }
        Action::Remove => {
            let mut s = crate::config::Settings::load();
            s.pinned.retain(|r| r != &path);
            s.recent.retain(|r| r != &path);
            let _ = s.save();
        }
        // asked for in `list`, which waits for the answer
        Action::Duplicate | Action::Locate => {}
    }
}

/// The drop target: the file types that open, and a frame that lights up while a file is held over the window.
pub fn drop_zone(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::hover());
    let over = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    let edge = if over { ACCENT } else { text::DIM };
    ui.painter().add(egui::Shape::dashed_line(&[rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()], Stroke::new(1.0, edge), 5.0, 4.0));
    ui.painter().text(rect.center_top() + Vec2::new(0.0, 14.0), Align2::CENTER_TOP, t("start.drop"), egui::FontId::proportional(12.0), if over { text::MAIN } else { text::SECONDARY });
    let kinds = [Kind::Mpd, Kind::Ldr, Kind::Dat, Kind::Tsra];
    let widths: Vec<f32> = kinds.iter().map(|k| k.label().len() as f32 * 6.4 + 14.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 8.0 * 3.0;
    let mut x = rect.center().x - total / 2.0;
    for (k, w) in kinds.iter().zip(widths) {
        let r = egui::Rect::from_min_size(egui::pos2(x, rect.bottom() - 22.0), Vec2::new(w, 14.0));
        ui.painter().rect_filled(r, 4.0, k.color().gamma_multiply(0.18));
        ui.painter().text(r.center(), Align2::CENTER_CENTER, k.label(), egui::FontId::proportional(9.0), k.color());
        x += w + 8.0;
    }
}

