//! The start screen: what the application shows when it is opened on nothing. With models opened
//! before (variant A) it offers the usual ways in and the recent files; the first time (variant B)
//! it is a short welcome with the same three ways in. Desktop only (the web page always has a model
//! or a file to open).

mod backdrop;
mod recent;
pub use recent::{date_text, day_text};
pub use recent::{ARCHIVE_PICTURE, THUMBNAIL};
use crate::i18n::{t, ta};
use crate::shell::Shell;
use crate::tokens::{bg, border, radius, text, ACCENT};
use egui::{Align2, Color32, RichText, Sense, Stroke, Vec2};

/// Set by the application when it opens on no model: the next window starts on this screen.
pub static WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Set by the application: when did this file's unsaved work last change (`None`: it has none)? Asked for each
/// recent file the screen shows.
pub static DRAFT_OF: std::sync::OnceLock<fn(&std::path::Path) -> Option<std::time::SystemTime>> = std::sync::OnceLock::new();

/// Set by the screen when « Compare » was chosen on a file with unsaved work: the editor that opens it
/// goes straight to the comparison with the draft.
pub static COMPARE_NEXT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True while the screen is drawn (the floating controls of the view stay out of the way).
static SHOWING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn showing() -> bool {
    SHOWING.load(std::sync::atomic::Ordering::Relaxed)
}

/// The version of the LDraw library in use, put here by the application for the status block.
pub static LDRAW_VERSION: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// A newer version published: (version, page), put here by the application's check.
pub static UPDATE: std::sync::Mutex<Option<(String, String)>> = std::sync::Mutex::new(None);

/// Where the project lives.
const GITHUB: &str = "https://github.com/tessera-bricks";

/// Draws the screen over the central area while `shell.start` is on.
pub fn show(ctx: &egui::Context, rect: egui::Rect, shell: &mut Shell) {
    if !shell.start {
        SHOWING.store(false, std::sync::atomic::Ordering::Relaxed);
        shell.start_empty = false;
        return;
    }
    SHOWING.store(true, std::sync::atomic::Ordering::Relaxed);
    // Esc goes back to the document that is open; with none, it would only open an empty model
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !shell.start_empty {
        shell.start = false;
        SHOWING.store(false, std::sync::atomic::Ordering::Relaxed);
        return;
    }
    // a file dropped on the window opens in it
    if let Some(path) = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| Some(f.path()).filter(|p| !p.as_os_str().is_empty()).map(|p| p.to_path_buf()))) {
        shell.open_file = Some(path);
        return;
    }
    let settings = crate::config::Settings::load();
    let recent: Vec<std::path::PathBuf> = settings.recent.iter().cloned().collect();
    egui::Area::new(egui::Id::NULL.with("start_screen")).order(egui::Order::Middle).fixed_pos(rect.min).show(ctx, |ui| {
        ui.set_clip_rect(rect);
        let (full, _) = ui.allocate_exact_size(rect.size(), Sense::click_and_drag());
        ui.painter().rect_filled(full, 0.0, bg::WINDOW);
        backdrop::draw(&ui.painter().with_clip_rect(full), full);
        let width: f32 = if recent.is_empty() { 1260.0 } else { 1300.0 };
        let content = egui::Rect::from_center_size(full.center(), Vec2::new(width.min(full.width() - 40.0), 0.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(egui::pos2(content.left(), full.top() + 56.0), egui::pos2(content.right(), full.bottom() - 20.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        header(&mut child);
        child.add_space(22.0);
        if recent.is_empty() {
            // the tutorial first (mock-up `34 · Démarrage sans récent`): the ways in on the left, the tutorial on the right
            let top = child.cursor().top();
            let room = full.bottom() - 160.0;
            child.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(380.0, room - top), egui::Layout::top_down(egui::Align::Min), |ui| {
                    egui::ScrollArea::vertical().id_salt("start_left").auto_shrink([false, false]).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(t("start.begin")).size(10.5).color(text::DIM));
                        ui.add_space(6.0);
                        ways(ui, shell, false);
                        ui.add_space(8.0);
                        recent::drop_zone(ui);
                        ui.add_space(10.0);
                        ui.label(RichText::new(t("start.first_hint")).size(11.0).color(text::SECONDARY));
                    });
                });
                ui.add_space(40.0);
                let w = ui.available_width();
                ui.allocate_ui_with_layout(Vec2::new(w, room - top), egui::Layout::top_down(egui::Align::Min), |ui| {
                    egui::ScrollArea::vertical().id_salt("start_hero").auto_shrink([false, false]).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        crate::tutorial::learn::hero(ui, shell);
                    });
                });
            });
        } else {
            let top = child.cursor().top();
            let room = full.bottom() - 160.0;
            child.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(320.0, room - top), egui::Layout::top_down(egui::Align::Min), |ui| {
                    // the column scrolls when the window is low: nothing is dropped for lack of room
                    egui::ScrollArea::vertical().id_salt("start_left").auto_shrink([false, false]).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(t("start.begin")).size(10.5).color(text::DIM));
                        ui.add_space(6.0);
                        ways(ui, shell, false);
                        ui.add_space(8.0);
                        recent::drop_zone(ui);
                        ui.add_space(14.0);
                        crate::tutorial::learn::block(ui, shell);
                        ui.add_space(8.0);
                    });
                });
                ui.add_space(32.0);
                let w = ui.available_width();
                ui.allocate_ui_with_layout(Vec2::new(w, room - top), egui::Layout::top_down(egui::Align::Min), |ui| {
                    recent::list(ui, shell, &recent, room - top - 64.0);
                });
            });
        }
        // the status blocks and the legal lines, at the foot of the screen
        let foot_w = width.min(full.width() - 40.0);
        let foot = egui::Rect::from_min_max(egui::pos2(full.center().x - foot_w / 2.0, full.bottom() - 150.0), egui::pos2(full.center().x + foot_w / 2.0, full.bottom() - 12.0));
        let mut f = ui.new_child(egui::UiBuilder::new().max_rect(foot).layout(egui::Layout::top_down(egui::Align::Min)));
        status_blocks(&mut f, shell, &settings);
        f.add_space(10.0);
        legal(&mut f);
    });
    if shell.opening {
        // the document is being read: the screen says so (and swallows the clicks) until it shows
        egui::Area::new(egui::Id::NULL.with("start_opening")).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
            let (full, _) = ui.allocate_exact_size(rect.size(), Sense::click_and_drag());
            ui.painter().rect_filled(full, 0.0, egui::Color32::from_black_alpha(130));
            ui.painter().text(full.center(), egui::Align2::CENTER_CENTER, t("mode.loading"), egui::FontId::proportional(20.0), text::MAIN);
        });
        ctx.request_repaint();
    }
}

fn status_blocks(ui: &mut egui::Ui, shell: &mut Shell, settings: &crate::config::Settings) {
    let gap = 10.0;
    let w = (ui.available_width() - 2.0 * gap) / 3.0;
    let ldraw = LDRAW_VERSION.lock().ok().and_then(|v| v.clone());
    let on = |b: bool| t(if b { "start.on" } else { "start.off" });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        // the LDraw library: its version, how long ago it was installed, and whether it is looked after at start
        let installed = ldraw_dir(settings).map(|d| d.join(".tessera-release")).and_then(|f| f.metadata().ok()).and_then(|m| m.modified().ok());
        let ldraw_age = installed.and_then(age_days);
        let ldraw_hint = match ldraw_age {
            Some(days) => format!("{} · {}", if days == 0 { t("start.installed_today") } else { ta("start.installed_ago", &[&days.to_string()]) }, ta("start.check_updates", &[&on(settings.check_updates)])),
            None => ta("start.check_updates", &[&on(settings.check_updates)]),
        };
        let ldraw_dot = ldraw.as_ref().map(|_| if ldraw_age.is_some_and(|d| d > LDRAW_STALE_DAYS) { STALE } else { text_ok() });
        if info_block(ui, w, &t("start.ldraw"), ldraw.as_deref().map_or_else(|| t("start.ldraw_none"), |v| ta("start.version", &[v])), &ldraw_hint, Some(&t("start.settings")), false, ldraw_dot) {
            shell.ldraw_settings = true;
        }
        // the Rebrickable data: the day they were downloaded
        let fetched = settings.rebrickable_dir.as_ref().map(|d| d.join("elements.csv")).and_then(|f| f.metadata().ok()).and_then(|m| m.modified().ok());
        let (state, hint) = match (&settings.rebrickable_dir, fetched) {
            (Some(_), Some(at)) => (ta("start.rebrickable_date", &[&recent::day_text(at)]), ta("start.moulds", &[&on(settings.rebrickable_moulds)])),
            (Some(_), None) => (t("start.rebrickable_set"), ta("start.moulds", &[&on(settings.rebrickable_moulds)])),
            (None, _) => (t("start.rebrickable_none"), t("start.rebrickable_hint")),
        };
        let rebrickable_dot = fetched.map(|at| if age_days(at).is_some_and(|d| d > REBRICKABLE_STALE_DAYS) { STALE } else { text_ok() });
        if info_block(ui, w, "Rebrickable", state, &hint, Some(&t("start.settings")), false, rebrickable_dot) {
            shell.ldraw_settings = true;
        }
        // Tessera itself: its version, a newer one when the check found it, else where to follow the project
        let update = UPDATE.lock().ok().and_then(|u| u.clone());
        let (hint, label, url) = match &update {
            Some((v, page)) => (ta("start.update_available", &[v]), t("start.download"), page.as_str()),
            None => (t("start.github_hint"), "GitHub".to_string(), GITHUB),
        };
        if info_block(ui, w, "Tessera", ta("start.version", &[env!("CARGO_PKG_VERSION")]), &hint, Some(&label), update.is_some(), Some(if update.is_some() { STALE } else { text_ok() })) {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    });
}

/// The library is called old after this many days (LDraw publishes a release every two months or so).
const LDRAW_STALE_DAYS: u64 = 75;
/// The Rebrickable data are called old after this many days (Rebrickable refreshes them every day).
const REBRICKABLE_STALE_DAYS: u64 = 30;
/// A thing to look at: out of date, or a newer version out.
const STALE: Color32 = Color32::from_rgb(0xF2, 0x8C, 0x1E);

fn text_ok() -> Color32 {
    crate::tokens::state::OK
}

/// Whole days since `at`.
fn age_days(at: std::time::SystemTime) -> Option<u64> {
    std::time::SystemTime::now().duration_since(at).ok().map(|d| d.as_secs() / 86400)
}

/// The folder of the LDraw library in use: the chosen one, else Tessera's own copy.
fn ldraw_dir(settings: &crate::config::Settings) -> Option<std::path::PathBuf> {
    settings.ldraw_dir.clone().or_else(|| crate::config::data_dir().map(|d| d.join("ldraw")))
}

/// A small card: title, a main line, a grey line, and an optional button at the right. True when the button is clicked.
fn info_block(ui: &mut egui::Ui, width: f32, title: &str, main: String, hint: &str, button: Option<&str>, lit: bool, dot: Option<Color32>) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 78.0), Sense::hover());
    ui.painter().rect_filled(rect, radius::CARD, bg::PANEL);
    ui.painter().rect_stroke(rect, radius::CARD, Stroke::new(1.0, if lit { ACCENT } else { border::PANEL }), egui::StrokeKind::Inside);
    let p = ui.painter();
    let shift = if let Some(c) = dot {
        p.circle_filled(rect.left_top() + Vec2::new(17.0, 16.0), 4.0, c);
        14.0
    } else {
        0.0
    };
    p.text(rect.left_top() + Vec2::new(12.0 + shift, 10.0), Align2::LEFT_TOP, title.to_uppercase(), egui::FontId::proportional(10.0), text::DIM);
    p.text(rect.left_top() + Vec2::new(12.0, 27.0), Align2::LEFT_TOP, main, egui::FontId::proportional(13.0), text::MAIN);
    let galley = p.layout(hint.to_owned(), egui::FontId::proportional(11.0), text::SECONDARY, width - 24.0);
    p.galley(rect.left_top() + Vec2::new(12.0, 50.0), galley, Color32::PLACEHOLDER);
    let mut clicked = false;
    if let Some(label) = button {
        let b = egui::Rect::from_min_size(rect.right_top() + Vec2::new(-12.0 - 74.0, 8.0), Vec2::new(74.0, 20.0));
        let resp = ui.interact(b, ui.scope_id().with(("info_button", title)), Sense::click());
        ui.painter().rect_filled(b, radius::FIELD - 1, if lit { ACCENT } else if resp.hovered() { bg::HOVER } else { bg::BUTTON });
        ui.painter().text(b.center(), Align2::CENTER_CENTER, label, egui::FontId::proportional(11.0), if lit { text::ON_ACCENT } else { text::MAIN });
        clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    }
    clicked
}

/// The credits the licences ask for: LDraw's library and the LEGO trademark.
fn legal(ui: &mut egui::Ui) {
    ui.label(RichText::new(t("help.credit_ldraw")).size(10.5).color(text::DIM));
    ui.label(RichText::new(t("help.lego_disclaimer")).size(10.5).color(text::DIM));
}

fn header(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        if let Some(logo) = crate::branding::logo_texture(ui.ctx()) {
            ui.add(egui::Image::new(&logo).fit_to_exact_size(Vec2::splat(56.0)));
        }
        ui.vertical(|ui| {
            ui.add_space(6.0);
            ui.label(RichText::new("Tessera").size(26.0).strong().color(text::MAIN));
            ui.label(RichText::new(t("help.tagline")).size(12.5).color(text::SECONDARY));
        });
    });
}

/// The three ways in. `wide` lays them side by side (the welcome), else one under the other.
fn ways(ui: &mut egui::Ui, shell: &mut Shell, wide: bool) {
    let items = [("start.new_model", "start.new_model_hint", 0), ("start.open", "start.open_hint", 1), ("start.new_part", "start.new_part_hint", 2)];
    let pick = |shell: &mut Shell, which: i32| match which {
        0 => shell.start = false,
        // the window switches to the chosen file (nothing reopens)
        1 => shell.open_dialog = true,
        _ => {
            // the screen stays until the part editor shows: cancelling the choice comes back here
            shell.part_requested = Some(true);
        }
    };
    if wide {
        let w = (ui.available_width() - 20.0) / 3.0;
        ui.horizontal(|ui| {
            for (title, hint, which) in items {
                if way_card(ui, &t(title), &t(hint), Vec2::new(w, 110.0), which == 0) {
                    pick(shell, which);
                }
            }
        });
    } else {
        for (title, hint, which) in items {
            if way_card(ui, &t(title), &t(hint), Vec2::new(ui.available_width(), 74.0), which == 0) {
                pick(shell, which);
            }
            ui.add_space(6.0);
        }
    }
}

fn way_card(ui: &mut egui::Ui, title: &str, hint: &str, size: Vec2, primary: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let edge = if resp.hovered() || primary { ACCENT } else { border::PANEL };
    let fill = match (primary, resp.hovered()) {
        (true, true) => ACCENT.gamma_multiply(0.9),
        (true, false) => ACCENT,
        (false, true) => bg::HEADER,
        (false, false) => bg::PANEL,
    };
    ui.painter().rect_filled(rect, radius::PANEL, fill);
    if !primary {
        ui.painter().rect_stroke(rect, radius::PANEL, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    }
    let pad = 14.0;
    let (title_color, hint_color) = if primary { (text::ON_ACCENT, text::ON_ACCENT.gamma_multiply(0.75)) } else { (text::MAIN, text::SECONDARY) };
    ui.painter().text(rect.left_top() + Vec2::new(pad, pad), Align2::LEFT_TOP, title, egui::FontId::proportional(14.0), title_color);
    let galley = ui.painter().layout(hint.to_owned(), egui::FontId::proportional(11.5), hint_color, rect.width() - 2.0 * pad);
    ui.painter().galley(rect.left_top() + Vec2::new(pad, pad + 24.0), galley, Color32::PLACEHOLDER);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
