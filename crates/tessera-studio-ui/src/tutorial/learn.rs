//! The "Learn" block of the start screen (mock-up `dem4_A_apprendre`): the tutorial to do next, and what is coming.

use crate::brandart;
use crate::i18n::{t, ta};
use crate::shell::Shell;
use crate::tokens::{bg, border, radius, text, ACCENT};
use egui::{Align2, Color32, FontFamily, FontId, RichText, Sense, Stroke, Vec2};

/// Draws the block in the width the column gives it (the column scrolls).
pub fn block(ui: &mut egui::Ui, shell: &mut Shell) {
    let Some(pack) = shell.tutorial.packs().first().cloned() else { return };
    let progress = shell.tutorial.progress_of(&pack);
    let chapters = pack.chapters.len();
    let finished = progress.iter().filter(|(done, steps)| done >= steps).count();
    // the first chapter not finished, else the first (a tutorial done is reviewed from its start)
    let next = progress.iter().position(|(done, steps)| done < steps).unwrap_or(0);
    let begun = progress.iter().any(|(done, _)| *done > 0);

    ui.horizontal(|ui| {
        ui.label(RichText::new(t("start.learn").to_uppercase()).size(10.5).color(text::DIM));
        if let Some(url) = &pack.manifest.doc_url {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new(t("tuto.docs")).size(11.0).color(ACCENT)).frame(false)).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
            });
        }
    });
    ui.add_space(6.0);
    let mut start = false;
    let mut open_model = false;
    egui::Frame::new().fill(bg::PANEL).stroke(Stroke::new(1.0, border::PANEL)).corner_radius(radius::PANEL).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            // a few bricks on a grey ground stand for the model's picture
            let (thumb, _) = ui.allocate_exact_size(Vec2::new(92.0, 92.0), Sense::hover());
            ui.painter().rect_filled(thumb, 6.0, Color32::from_rgb(0x9A, 0xA5, 0xB5));
            ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(thumb.left(), thumb.center().y + 10.0), thumb.max), 6.0, Color32::from_rgb(0x6E, 0x74, 0x7C));
            for (dx, dy, c) in [(-16.0, 4.0, brandart::BLUE), (12.0, -8.0, brandart::ORANGE), (14.0, 16.0, brandart::VIOLET)] {
                brandart::mini_brick(ui.painter(), thumb.center() + Vec2::new(dx, dy), 7.0, c);
            }
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    egui::Frame::new().fill(ACCENT).corner_radius(3).inner_margin(egui::Margin::symmetric(5, 1)).show(ui, |ui| {
                        ui.label(RichText::new(t("tuto.badge").to_uppercase()).size(8.5).strong().color(text::ON_ACCENT));
                    });
                });
                ui.label(RichText::new(pack.text(&pack.manifest.title)).font(FontId::new(15.0, FontFamily::Name(crate::theme::INTER_BOLD_FAMILY.into()))).color(text::MAIN));
                ui.label(RichText::new(format!("{}  ·  {}", ta("tuto.minutes", &[&pack.manifest.minutes.to_string()]), ta("tuto.steps_total", &[&pack.step_count().to_string()]))).size(10.5).color(text::DIM));
            });
        });
        ui.add_space(8.0);
        ui.label(RichText::new(pack.text(&pack.manifest.summary)).size(11.5).color(text::SECONDARY));
        if begun {
            ui.add_space(4.0);
            ui.label(RichText::new(ta("tuto.chapters_done", &[&finished.to_string(), &chapters.to_string()])).size(10.5).color(text::DIM));
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let label = if finished == chapters { t("tuto.review_all") } else if begun { t("tuto.resume_tutorial") } else { t("tuto.start_tutorial") };
            if crate::widgets::primary_button(ui, &label, 0.0) {
                start = true;
            }
            if crate::widgets::tertiary_button(ui, &t("tuto.open_model"), 0.0) {
                open_model = true;
            }
        });
    });
    ui.add_space(10.0);
    ui.label(RichText::new(t("start.soon").to_uppercase()).size(10.5).color(text::DIM));
    ui.add_space(4.0);
    soon_rows(ui);
    if start {
        begin(shell, next);
    }
    if open_model {
        shell.tutorial.open_model_only(0);
    }
}

/// Plays chapter `chapter`. When the chapter goes on with the model already open (the work of the chapters before, not saved), the
/// start screen has to go: no model is opened to take it away.
fn begin(shell: &mut Shell, chapter: usize) {
    shell.tutorial.start(0, chapter);
    if !shell.tutorial.loading() {
        shell.start = false;
    }
}

/// A button drawn in place (the hero card is laid out by hand). True when clicked.
fn flat_button(ui: &mut egui::Ui, rect: egui::Rect, label: &str, primary: bool, id: &str) -> bool {
    let resp = ui.interact(rect, ui.scope_id().with(("learn_button", id)), Sense::click());
    let fill = match (primary, resp.hovered()) {
        (true, true) => ACCENT.gamma_multiply(0.9),
        (true, false) => ACCENT,
        (false, true) => bg::HEADER,
        (false, false) => bg::BUTTON,
    };
    ui.painter().rect_filled(rect, radius::FIELD, fill);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.0), if primary { text::ON_ACCENT } else { text::MAIN });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The tutorial as the star of the start screen when there is nothing recent (mock-up `34 · Démarrage sans récent`): a wide card
/// with a picture, the chapters as chips and the two buttons, then what is coming.
pub fn hero(ui: &mut egui::Ui, shell: &mut Shell) {
    let Some(pack) = shell.tutorial.packs().first().cloned() else { return };
    let progress = shell.tutorial.progress_of(&pack);
    let finished = progress.iter().filter(|(done, steps)| done >= steps).count();
    let next = progress.iter().position(|(done, steps)| done < steps).unwrap_or(0);
    let begun = progress.iter().any(|(done, _)| *done > 0);

    ui.horizontal(|ui| {
        ui.label(RichText::new(t("start.learn").to_uppercase()).size(10.5).color(text::DIM));
        if let Some(url) = &pack.manifest.doc_url {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new(t("tuto.docs")).size(11.0).color(ACCENT)).frame(false)).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
            });
        }
    });
    ui.add_space(6.0);
    let (card, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 306.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(card, radius::PANEL, bg::PANEL);
    p.rect_stroke(card, radius::PANEL, Stroke::new(1.2, ACCENT.gamma_multiply(0.55)), egui::StrokeKind::Inside);
    // the picture: bricks on a grey ground
    let pic_w = (card.width() * 0.36).min(300.0);
    let thumb = egui::Rect::from_min_size(card.left_top() + Vec2::splat(18.0), Vec2::new(pic_w, card.height() - 36.0));
    p.rect_filled(thumb, 8.0, Color32::from_rgb(0x9A, 0xA5, 0xB5));
    p.rect_filled(egui::Rect::from_min_max(egui::pos2(thumb.left(), thumb.top() + thumb.height() * 0.58), thumb.max), 8.0, Color32::from_rgb(0x6E, 0x74, 0x7C));
    let unit = pic_w * 0.075;
    for (dx, dy, c) in [(-0.22, 0.08, brandart::BLUE), (0.12, -0.12, brandart::ORANGE), (0.18, 0.24, brandart::VIOLET), (-0.02, -0.05, brandart::GREEN)] {
        brandart::mini_brick(&p.with_clip_rect(thumb), thumb.center() + Vec2::new(dx * thumb.width(), dy * thumb.height()), unit, c);
    }
    let x = thumb.right() + 18.0;
    let badge = egui::Rect::from_min_size(egui::pos2(x, card.top() + 20.0), Vec2::new(64.0, 18.0));
    p.rect_filled(badge, 4.0, ACCENT);
    p.text(badge.center(), Align2::CENTER_CENTER, t("tuto.badge").to_uppercase(), FontId::proportional(9.0), text::ON_ACCENT);
    p.text(egui::pos2(x, card.top() + 48.0), Align2::LEFT_TOP, pack.text(&pack.manifest.title), FontId::new(23.0, FontFamily::Name(crate::theme::INTER_BOLD_FAMILY.into())), text::MAIN);
    p.text(egui::pos2(x, card.top() + 80.0), Align2::LEFT_TOP, format!("{}  ·  {}  ·  {}", ta("tuto.minutes", &[&pack.manifest.minutes.to_string()]), ta("tuto.chapters_count", &[&pack.chapters.len().to_string()]), ta("tuto.steps_total", &[&pack.step_count().to_string()])), FontId::proportional(12.0), text::SECONDARY);
    let room = card.right() - 18.0 - x;
    let summary = p.layout(pack.text(&pack.manifest.summary), FontId::proportional(12.5), text::SECONDARY, room);
    let summary_h = summary.size().y;
    p.galley(egui::pos2(x, card.top() + 106.0), summary, Color32::PLACEHOLDER);
    // the chapters, two by two
    let chip_w = (room - 10.0) / 2.0;
    let top = card.top() + 106.0 + summary_h + 14.0;
    for (i, chapter) in pack.chapters.iter().enumerate().take(8) {
        let r = egui::Rect::from_min_size(egui::pos2(x + (i % 2) as f32 * (chip_w + 10.0), top + (i / 2) as f32 * 30.0), Vec2::new(chip_w, 24.0));
        p.rect_filled(r, 12.0, Color32::from_white_alpha(12));
        let (done, steps) = progress.get(i).copied().unwrap_or((0, 1));
        let dot = if done >= steps && steps > 0 { crate::tokens::state::OK } else if i == next { ACCENT } else { text::DIM };
        p.circle_filled(r.left_center() + Vec2::new(13.0, 0.0), 4.0, dot);
        p.text(r.left_center() + Vec2::new(26.0, 0.0), Align2::LEFT_CENTER, format!("{} · {}", i + 1, pack.text(&chapter.title)), FontId::proportional(11.5), if i == next { text::MAIN } else { text::SECONDARY });
    }
    let by = card.bottom() - 18.0 - 32.0;
    let label = if finished == pack.chapters.len() { t("tuto.review_all") } else if begun { t("tuto.resume_tutorial") } else { t("tuto.start_tutorial") };
    let mut start = flat_button(ui, egui::Rect::from_min_size(egui::pos2(x, by), Vec2::new(150.0, 32.0)), &label, true, "start");
    let mut open_model = pack.model.is_some() && flat_button(ui, egui::Rect::from_min_size(egui::pos2(x + 160.0, by), Vec2::new(160.0, 32.0)), &t("tuto.open_model"), false, "model");
    ui.add_space(14.0);
    ui.label(RichText::new(t("start.soon").to_uppercase()).size(10.5).color(text::DIM));
    ui.add_space(4.0);
    soon_rows(ui);
    if std::mem::take(&mut start) {
        begin(shell, next);
    }
    if std::mem::take(&mut open_model) {
        shell.tutorial.open_model_only(0);
    }
}

/// The things that are coming, as dashed rows.
fn soon_rows(ui: &mut egui::Ui) {
    for (tag, key, colour) in [("tuto.soon_animate_tag", "tuto.soon_animate", Color32::from_rgb(0xFF, 0x6B, 0x6B)), ("tuto.soon_edit_tag", "tuto.soon_edit", ACCENT), ("tuto.soon_notice_tag", "tuto.soon_notice", Color32::from_rgb(0xB0, 0x8B, 0xFF))] {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
        ui.painter().add(egui::Shape::dashed_line(&[rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()], Stroke::new(1.0, border::PANEL), 4.0, 3.0));
        let chip = egui::Rect::from_min_size(rect.left_top() + Vec2::new(8.0, 6.0), Vec2::new(52.0, 14.0));
        ui.painter().rect_filled(chip, 3.0, colour.gamma_multiply(0.2));
        ui.painter().text(chip.center(), Align2::CENTER_CENTER, t(tag).to_uppercase(), FontId::proportional(8.0), colour);
        ui.painter().text(egui::pos2(chip.right() + 10.0, rect.center().y), Align2::LEFT_CENTER, t(key), FontId::proportional(11.0), text::DIM);
        ui.add_space(3.0);
    }
}
