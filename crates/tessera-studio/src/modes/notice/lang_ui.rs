//! The language of the notice's words, picked at the page's corner, and the list of the words missing in a language.

use super::custom::select_block;
use super::*;

/// The colour that says words are missing.
pub(super) const MISSING: egui::Color32 = egui::Color32::from_rgb(0xE5, 0x48, 0x4D);

/// True when a text has words in some language and none in `code`.
pub(super) fn is_missing(text: &std::collections::BTreeMap<String, String>, code: &str) -> bool {
    text.get(code).is_none_or(|s| s.trim().is_empty()) && text.values().any(|s| !s.trim().is_empty())
}

/// A text with a red border while it is empty in the language shown.
pub(super) fn flag_missing<R>(ui: &mut egui::Ui, flagged: bool, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    if !flagged {
        return add(ui);
    }
    egui::Frame::new().stroke(egui::Stroke::new(1.5, MISSING)).corner_radius(6.0).inner_margin(2.0).show(ui, add).inner
}

fn describe(notice: &Notice, m: &tessera_stage::MissingWords) -> String {
    let langs: Vec<String> = m.langs.iter().map(|l| l.to_uppercase()).collect();
    let what = match m.place {
        tessera_stage::MissingPlace::Block { page, block } => {
            let found = notice.custom.iter().find(|p| p.id == page).and_then(|p| Some((&p.name, p.blocks.iter().find(|b| b.id == block)?)));
            match found {
                Some((name, b)) => match &b.kind {
                    tessera_stage::BlockKind::Text(t) => format!("{} · {}", name, tessera_stage::plain_text(t.words("")).chars().take(28).collect::<String>()),
                    _ => name.clone(),
                },
                None => String::new(),
            }
        }
        tessera_stage::MissingPlace::Note { step } => ta("notice.missing_note", &[&step.to_string()]),
    };
    format!("{what}  —  {}", langs.join(", "))
}

/// The small switch of the notice's language, for the bar above the pages (laid out right to left).
pub(super) fn language_toggle(ui: &mut egui::Ui, act: &mut Actions) {
    let cur = notice_lang();
    // right to left: the last language is added first so that the order reads as the list
    for (i, l) in LANGUAGES.iter().enumerate().rev() {
        let on = i == cur;
        let label = egui::RichText::new(l.0.to_uppercase()).size(10.0).strong().color(if on { widgets::TEXT } else { MUTED });
        if ui.selectable_label(on, label).on_hover_text(l.1).clicked() && !on {
            act.lang = Some(i);
        }
    }
}

/// The button that lists the words missing in a language, over the top-left corner of `area`: only when there are some.
pub(super) fn missing_list(ui: &mut egui::Ui, area: egui::Rect, notice: &Notice, map: &[PageKind], act: &mut Actions) {
    let ctx = ui.ctx().clone();
    let codes: Vec<&str> = LANGUAGES.iter().map(|l| l.0).collect();
    let missing = notice.missing_words(&codes);
    let open_id = egui::Id::NULL.with("notice_missing_open");
    let mut open: bool = ctx.data(|d| d.get_temp(open_id)).unwrap_or(false);
    if missing.is_empty() {
        ctx.data_mut(|d| d.insert_temp(open_id, false));
        return;
    }
    egui::Area::new(egui::Id::NULL.with("notice_lang_bar")).order(egui::Order::Foreground).fixed_pos(area.left_top() + egui::vec2(10.0, 10.0)).show(&ctx, |ui| {
        ui.horizontal(|ui| {
            {
                if !missing.is_empty() {
                let label = egui::RichText::new(ta("notice.missing_count", &[&missing.len().to_string()])).color(egui::Color32::WHITE).size(12.0);
                if ui.add(egui::Button::new(label).fill(MISSING)).clicked() {
                    open = !open;
                }
            }
            }
        });
        if open {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(360.0);
                ui.label(egui::RichText::new(t("notice.missing_title")).strong());
                for m in &missing {
                    if ui.link(describe(notice, m)).clicked() {
                        match m.place {
                            tessera_stage::MissingPlace::Block { page, block } => {
                                let ci = notice.custom.iter().position(|p| p.id == page);
                                let at = ci.and_then(|ci| map.iter().position(|k| *k == PageKind::Custom(ci)));
                                if let (Some(ci), Some(at)) = (ci, at) {
                                    act.select = Some(Select::Page(at));
                                    if let Some(b) = notice.custom[ci].blocks.iter().position(|b| b.id == block) {
                                        select_block(&ctx, page, Some(b));
                                    }
                                }
                            }
                            tessera_stage::MissingPlace::Note { step } => {
                                if let Some(at) = map.iter().position(|k| matches!(k, PageKind::Steps(s) if s.first() == Some(&step))) {
                                    act.select = Some(Select::Page(at));
                                }
                            }
                        }
                    }
                }
                ui.label(egui::RichText::new(t("notice.missing_hint")).size(11.5).color(MUTED));
            });
        }
    });
    ctx.data_mut(|d| d.insert_temp(open_id, open));
}
