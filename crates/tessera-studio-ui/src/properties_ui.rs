//! File > Properties: what the author says of the composition (author, description, licence, keywords, link), who made
//! the animation, and what the document holds. The words go in the `.tsra` manifest when the document is saved as one.

use crate::i18n::t;
use tessera_player::archive::ArchiveMeta;

/// The window's state. It holds a copy of what is edited, taken from the document when the window opens and given back
/// as it is typed (see `UiState::sync_properties`).
#[derive(Debug, Clone, Default)]
pub struct Properties {
    pub open: bool,
    /// The copy below was taken from the document since the window opened.
    pub loaded: bool,
    /// The user changed something since it was last given back.
    pub edited: bool,
    pub meta: ArchiveMeta,
    /// Who made the animation (credited in the videos).
    pub editor: String,
    /// The model the document is about.
    pub model: String,
    /// What the document holds, as (what, how much); filled when the window opens.
    pub contents: Vec<(String, String)>,
}

fn field(ui: &mut egui::Ui, label: &str, hint: &str, text: &mut String, rows: usize, edited: &mut bool) {
    ui.label(egui::RichText::new(label).size(12.0).color(crate::tokens::text::SECONDARY));
    let edit = if rows > 1 { egui::TextEdit::multiline(text).desired_rows(rows) } else { egui::TextEdit::singleline(text) };
    if ui.add(edit.desired_width(ui.available_width()).hint_text(hint)).changed() {
        *edited = true;
    }
    ui.add_space(6.0);
}

/// The licences the field suggests (any text is accepted).
const LICENSES: [&str; 5] = ["CC BY 4.0", "CC BY-SA 4.0", "CC BY-NC 4.0", "CC0 1.0", "All rights reserved"];

pub fn window(ctx: &egui::Context, p: &mut Properties) {
    if !p.open {
        return;
    }
    let mut open = true;
    let mut close = false;
    let title = t("props.title");
    crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "properties", title: &title, width: 460.0 }, &mut open, |ui| {
        use crate::window_frame as frame;
        // what the document is, and where what is typed here goes
        let note = t("props.note");
        if p.model.is_empty() {
            frame::banner_text(ui, frame::Tone::Info, &note, None);
        } else {
            frame::banner_text(ui, frame::Tone::Info, &p.model, Some(&note));
        }
        frame::body(ui, |ui| {
        let mut edited = false;
        field(ui, &t("props.author"), &t("props.author_hint"), &mut p.meta.author, 1, &mut edited);
        field(ui, &t("props.description"), &t("props.description_hint"), &mut p.meta.description, 4, &mut edited);
        ui.label(egui::RichText::new(t("props.license")).size(12.0).color(crate::tokens::text::SECONDARY));
        ui.horizontal(|ui| {
            if ui.add(egui::TextEdit::singleline(&mut p.meta.license).desired_width(ui.available_width() - 90.0)).changed() {
                edited = true;
            }
            ui.menu_button(t("props.suggest"), |ui| {
                for l in LICENSES {
                    if ui.button(l).clicked() {
                        p.meta.license = l.to_string();
                        edited = true;
                        ui.close();
                    }
                }
            });
        });
        ui.add_space(6.0);
        field(ui, &t("props.keywords"), &t("props.keywords_hint"), &mut p.meta.keywords, 1, &mut edited);
        field(ui, &t("props.url"), "https://", &mut p.meta.url, 1, &mut edited);
        ui.separator();
        ui.add_space(4.0);
        field(ui, &t("props.editor"), &t("props.editor_hint"), &mut p.editor, 1, &mut edited);
        p.edited |= edited;
        if !p.contents.is_empty() {
            ui.separator();
            ui.add_space(4.0);
            ui.label(egui::RichText::new(t("props.contents")).strong());
            egui::Grid::new("props_contents").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                for (what, how) in &p.contents {
                    ui.label(egui::RichText::new(what).size(12.0).color(crate::tokens::text::SECONDARY));
                    ui.label(egui::RichText::new(how).size(12.0));
                    ui.end_row();
                }
            });
        }
        });
        if frame::actions_plain(ui, &[], &t("win.close"), true) == crate::widgets::Footer::Main {
            close = true;
        }
    });
    if close {
        open = false;
    }
    p.open = open;
    if !open {
        p.loaded = false;
    }
}
