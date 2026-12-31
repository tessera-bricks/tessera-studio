//! The « Save as » window: one place to name a document, choose its format (a `.tsra` archive or the LDraw model
//! alone) and, for an archive, what it carries. It also confirms before a file is written over.

use crate::i18n::{t, ta};
use tessera_player::archive::Include;

/// What the file written holds: its extension says which.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    #[default]
    Tsra,
    Mpd,
    Ldr,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Tsra => tessera_player::archive::EXTENSION,
            Format::Mpd => "mpd",
            Format::Ldr => "ldr",
        }
    }
}

/// The parts of a document, in the order of the check boxes.
pub const PARTS: [&str; 5] = ["archive.model", "archive.stage", "archive.cameras", "archive.animation", "archive.notice"];

pub fn get(include: &Include, n: usize) -> bool {
    [include.model, include.stage, include.cameras, include.animation, include.notice][n]
}

fn part_mut(include: &mut Include, n: usize) -> &mut bool {
    match n {
        0 => &mut include.model,
        1 => &mut include.stage,
        2 => &mut include.cameras,
        3 => &mut include.animation,
        _ => &mut include.notice,
    }
}

/// What the mode knows of the document when it opens the window.
#[derive(Debug, Clone, Default)]
pub struct Offer {
    pub name: String,
    pub folder: String,
    pub format: Format,
    /// The parts that can be written, and a line about each (« 3 cameras »).
    pub available: [bool; 5],
    pub details: [String; 5],
    /// The model is what the screen edits: it cannot be left out.
    pub model_locked: bool,
    /// About how many bytes the archive will take.
    pub weight: u64,
    /// The picture of the composition (RGBA, width, height), when the screen can make one.
    pub thumbnail: Option<(Vec<u8>, u32, u32)>,
}

/// What the user asked for, taken by the mode (which reads the model from disk and writes the file).
#[derive(Debug, Clone, PartialEq)]
pub struct SaveRequest {
    pub name: String,
    pub folder: String,
    pub format: Format,
    pub include: Include,
    /// The user agreed to write over the file that is there.
    pub replace: bool,
}

impl SaveRequest {
    /// The file to write: `~` is the user's folder.
    pub fn path(&self) -> std::path::PathBuf {
        let folder = match (self.folder.strip_prefix('~'), std::env::var_os("HOME")) {
            (Some(rest), Some(home)) => std::path::PathBuf::from(home).join(rest.trim_start_matches(['/', '\\'])),
            _ => std::path::PathBuf::from(&self.folder),
        };
        let name: String = self.name.trim().chars().map(|c| if matches!(c, '/' | '\\' | ':') { '_' } else { c }).collect();
        let ext = self.format.extension();
        let name = if name.to_lowercase().ends_with(&format!(".{ext}")) { name } else { format!("{name}.{ext}") };
        folder.join(name)
    }
}

/// The question before a file is written over.
#[derive(Debug, Clone)]
struct Replace {
    request: SaveRequest,
    file: String,
    /// What the file there holds and the new one will not.
    lost: Vec<String>,
}

pub struct ArchiveUi {
    pub open: bool,
    offer: Offer,
    pub include: Include,
    pub request: Option<SaveRequest>,
    /// « Browse… » was clicked: the mode asks the system for a folder and sets it with [`Self::set_folder`].
    pub browse: bool,
    /// « Current view » (false) or « Frame… » (true) was clicked under the picture.
    pub frame: Option<bool>,
    texture: Option<egui::TextureHandle>,
    replace: Option<Replace>,
}

impl Default for ArchiveUi {
    fn default() -> Self {
        ArchiveUi { open: false, offer: Offer::default(), include: Include::ALL, request: None, browse: false, frame: None, texture: None, replace: None }
    }
}

impl ArchiveUi {
    pub fn open_with(&mut self, offer: Offer) {
        self.include = Include { model: offer.available[0], stage: offer.available[1], cameras: offer.available[2], animation: offer.available[3], notice: offer.available[4], lights: offer.available[1], compositions: offer.available[1] };
        self.offer = offer;
        self.texture = None;
        self.replace = None;
        self.open = true;
    }

    pub fn set_folder(&mut self, folder: String) {
        self.offer.folder = folder;
    }

    /// Another picture of the composition.
    pub fn set_thumbnail(&mut self, thumbnail: Option<(Vec<u8>, u32, u32)>) {
        self.offer.thumbnail = thumbnail;
        self.texture = None;
    }

    /// The file asked for exists: ask before writing over it, naming what would be lost.
    pub fn confirm_replace(&mut self, request: SaveRequest, lost: Vec<String>) {
        let file = request.path().file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        self.replace = Some(Replace { request, file, lost });
        self.open = true;
    }

    /// Draws the window. Call every frame.
    pub fn window(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        if let Some(replace) = self.replace.clone() {
            self.ask_replace(ctx, replace);
            return;
        }
        let mut open = true;
        let title = t("menu.save_as").trim_end_matches(['.', '…']).to_string();
        crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "save_as", title: &title, width: 560.0 }, &mut open, |ui| {
            use crate::window_frame as frame;
            let tsra = self.offer.format == Format::Tsra;
            // what the file will be, above everything
            if tsra {
                let opens = self.include.model;
                frame::banner_text(ui, if opens { frame::Tone::Info } else { frame::Tone::Warn }, &t(if opens { "save.opens" } else { "archive.without_model" }), None);
            } else if self.offer.available[1..].iter().any(|a| *a) {
                frame::banner_text(ui, frame::Tone::Warn, &t("save.model_only"), None);
            }
            frame::body(ui, |ui| {
            let small = |s: &str| egui::RichText::new(t(s)).small().strong().weak();
            ui.label(small("archive.name"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.offer.name).desired_width(360.0));
                for format in [Format::Tsra, Format::Mpd, Format::Ldr] {
                    ui.selectable_value(&mut self.offer.format, format, format!(".{}", format.extension()));
                }
            });
            ui.add_space(6.0);
            ui.label(small("save.folder"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.offer.folder).desired_width(440.0));
                if ui.button(t("save.browse")).clicked() {
                    self.browse = true;
                }
            });
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(300.0);
                    ui.label(small("archive.contents"));
                    for n in 0..PARTS.len() {
                        let fixed = n == 0 && self.offer.model_locked;
                        let can = tsra && self.offer.available[n] && !fixed;
                        // the LDraw formats hold the model and nothing else
                        let mut on = if tsra { get(&self.include, n) } else { n == 0 };
                        if ui.add_enabled(can, egui::Checkbox::new(&mut on, t(PARTS[n]))).changed() {
                            *part_mut(&mut self.include, n) = on;
                            // here the staging is one tick: its lights and compositions go with it
                            (self.include.lights, self.include.compositions) = (self.include.stage, self.include.stage);
                        }
                        if !self.offer.details[n].is_empty() {
                            ui.indent(n, |ui| ui.label(egui::RichText::new(&self.offer.details[n]).small().weak()));
                        }
                    }
                    if tsra {
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(ta("save.weight", &[&weight(self.offer.weight)])).small());
                    }
                });
                if let (true, Some((rgba, w, h))) = (tsra, &self.offer.thumbnail) {
                    ui.vertical(|ui| {
                        ui.label(small("save.thumbnail"));
                        let texture = self.texture.get_or_insert_with(|| ctx.load_texture("save_thumbnail", egui::ColorImage::from_rgba_unmultiplied([*w as usize, *h as usize], rgba), egui::TextureOptions::LINEAR));
                        ui.image((texture.id(), egui::vec2(230.0, 230.0 * *h as f32 / *w as f32)));
                        ui.horizontal(|ui| {
                            if ui.button(t("save.current_view")).clicked() {
                                self.frame = Some(false);
                            }
                            if ui.button(t("save.frame")).clicked() {
                                self.frame = Some(true);
                            }
                        });
                    });
                }
            });
                ui.add_space(8.0);
                ui.weak(t("save.kept"));
            });
            let i = self.include;
            let something = !tsra || i.model || i.stage || i.cameras || i.animation || i.notice;
            match frame::actions_plain(ui, &[&t("save.cancel")], &t("menu.save"), something && !self.offer.name.trim().is_empty()) {
                crate::widgets::Footer::Main => {
                    self.request = Some(SaveRequest { name: self.offer.name.trim().to_string(), folder: self.offer.folder.clone(), format: self.offer.format, include: self.include, replace: false });
                    self.open = false;
                }
                crate::widgets::Footer::Cancel => self.open = false,
                _ => {}
            }
        });
        if !open {
            self.open = false;
        }
    }

    fn ask_replace(&mut self, ctx: &egui::Context, replace: Replace) {
        let title = ta("save.replace_title", &[&replace.file]);
        let mut open = true;
        crate::window_frame::show(ctx, &crate::window_frame::Spec { id: "save_replace", title: &title, width: 460.0 }, &mut open, |ui| {
            use crate::window_frame as frame;
            frame::body(ui, |ui| {
                if replace.lost.is_empty() {
                    ui.label(t("save.replace_text"));
                } else {
                    ui.label(t("save.replace_lost"));
                    for line in &replace.lost {
                        ui.colored_label(ui.visuals().warn_fg_color, format!("· {line}"));
                    }
                }
            });
            match frame::actions_plain(ui, &[&t("save.cancel")], &t("save.replace"), true) {
                crate::widgets::Footer::Main => {
                    self.request = Some(SaveRequest { replace: true, ..replace.request.clone() });
                    (self.replace, self.open) = (None, false);
                }
                crate::widgets::Footer::Cancel => self.replace = None,
                _ => {}
            }
        });
        let escaped = !open;
        if escaped {
            self.replace = None;
        }
    }
}

/// A size in the unit that reads best.
fn weight(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} {}", bytes as f64 / 1e6, t("save.mb"))
    } else {
        format!("{} {}", bytes.div_ceil(1000), t("save.kb"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_takes_the_extension_of_the_format_once() {
        let ask = |name: &str, format| SaveRequest { name: name.into(), folder: "/tmp/x".into(), format, include: Include::ALL, replace: false }.path();
        assert_eq!(ask("car", Format::Tsra), std::path::Path::new("/tmp/x/car.tsra"));
        assert_eq!(ask("car.MPD", Format::Mpd), std::path::Path::new("/tmp/x/car.MPD"));
        assert_eq!(ask("a/b", Format::Ldr), std::path::Path::new("/tmp/x/a_b.ldr"));
    }
}
