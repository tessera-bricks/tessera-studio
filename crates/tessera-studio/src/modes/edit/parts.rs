//! The parts panel: the library by category, what was used lately, the favourites, and the stock
//! (the inventory of a set to build from). Mock-ups: figcraft, `editeur_modele` and
//! `editeur_inventaire`.

use super::thumbs::Thumbs;
use super::Action;
use crate::i18n::{t, ta, tn};
use egui::{Color32, Rect, Sense, Stroke, Ui, Vec2};
use std::path::{Path, PathBuf};
use tessera_core::{parse_stock, StockLine};

const AMBER: Color32 = tessera_studio_ui::tokens::ACCENT;
const FIELD: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1C);
/// The colour parts of the library are pictured in.
const GREY: i32 = 71;
const RECENT: usize = 30;
const CELL_H: f32 = 94.0;
const ROW_H: f32 = 50.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Tab {
    /// The parts the model uses (and the list of them, to export).
    Parts,
    /// The LDraw library.
    #[default]
    Library,
    Recent,
    Favorites,
    Stock,
}

/// Which lines of the stock are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Which {
    #[default]
    Left,
    Placed,
    All,
}

pub(crate) struct Stock {
    pub name: String,
    /// The list as it was read: written again beside a model saved elsewhere.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub source: String,
    pub lines: Vec<StockLine>,
    /// How many of each line the model holds.
    pub used: Vec<u32>,
    /// Lines neither the library nor the model has a part for.
    pub missing: Vec<bool>,
    /// Lines whose part (or the one linked to it) the library has.
    pub in_library: Vec<bool>,
    /// The library part a printed one is made on, if there is one.
    pub base: Vec<Option<String>>,
    /// The parts the user put in the place of others: (of the list, used instead).
    pub links: Vec<(String, String)>,
    /// What [`Stock::suggest_links`] found at the last count: (lines it can link, lines it cannot decide).
    pub suggested: (usize, usize),
    /// The colours of the list that let light through.
    pub see_through: std::collections::HashSet<i32>,
}

/// What reading a list of any format gives: the stock, and what to tell the user about it.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct Imported {
    pub stock: Stock,
    /// Lines left out, and whether the colours were taken as they came (the Rebrickable data is off).
    pub skipped: usize,
    pub colors_unconverted: bool,
}

/// Reads a part list from a file (a stock CSV, LDCad's parts bin, Rebrickable's CSV, Pick-a-Brick's, BrickStore's):
/// `rebrickable` is the folder of the Rebrickable data, when it is set up; the formats that need it say so when it is not.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_list(path: &Path, rebrickable: Option<&Path>) -> Result<Imported, String> {
    use tessera_core::stock_import::{convert, detect, list_name, Format, ImportError, Maps};
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let file = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let format = detect(&file, &text);
    // only what the format needs is read: the table of parts is big
    let read = |name: &str| rebrickable.and_then(|d| std::fs::read_to_string(d.join(name)).ok());
    let maps = match format {
        Format::Stock | Format::LdcadBin => Maps::default(),
        Format::Rebrickable => Maps::from_texts(None, read("color_mappings.csv").as_deref(), read("part_mappings.csv").as_deref()),
        Format::PickABrick => Maps::from_texts(read("elements.csv").as_deref(), read("color_mappings.csv").as_deref(), read("part_mappings.csv").as_deref()),
        Format::BrickStore => Maps::from_texts(None, read("color_mappings.csv").as_deref(), read("part_mappings.csv").as_deref()),
    };
    let done = convert(format, &text, &maps).map_err(|e| match e {
        ImportError::NeedsRebrickable(f) => ta("me.stock_needs_rb", &[f]),
        ImportError::Bad(e) => e,
    })?;
    let stem = path.file_stem().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let stock = Stock::parse(&list_name(&stem), &done.csv)?;
    Ok(Imported { stock, skipped: done.skipped, colors_unconverted: done.colors_unconverted })
}

impl Stock {
    pub fn parse(name: &str, text: &str) -> Result<Stock, String> {
        let lines = parse_stock(text)?;
        let used = vec![0; lines.len()];
        let missing = lines.iter().map(|l| l.color.is_none()).collect();
        let (in_library, base) = (vec![false; lines.len()], vec![None; lines.len()]);
        // `75297-1-parts`, or `75297-1-parts(1)` downloaded twice
        let name = name.split("-parts").next().unwrap_or(name).to_string();
        Ok(Stock { name, source: text.to_string(), lines, used, missing, in_library, base, links: Vec::new(), suggested: (0, 0), see_through: Default::default() })
    }

    /// The set's number, if the list is named after it (`75297-1` gives `75297`).
    // (only used to look beside the model, which a browser cannot do)
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn set_number(&self) -> Option<&str> {
        let n = self.name.split(|c: char| !c.is_ascii_digit()).next()?;
        (n.len() >= 3).then_some(n)
    }

    /// Where the stock of a model is kept: beside it.
    pub fn beside(model: &Path) -> PathBuf {
        model.with_extension("stock.csv")
    }

    /// Where the links of a model's stock are kept: beside it.
    pub fn links_beside(model: &Path) -> PathBuf {
        model.with_extension("stock-links.txt")
    }

    /// The links as they are written: one per line, a tab between the two names.
    pub fn links_text(&self) -> String {
        self.links.iter().map(|(a, b)| format!("{a}\t{b}\n")).collect()
    }

    pub fn read_links(&mut self, text: &str) {
        self.links = text.lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
    }

    /// The part line `i` is built with: its own, or the one linked to it.
    pub fn part(&self, i: usize) -> &str {
        let own = &self.lines[i].part;
        self.links.iter().find(|l| l.0 == *own).map_or(own, |l| &l.1)
    }

    /// Links the part of line `i` to `other` (`None`, or itself: no link).
    pub fn link(&mut self, i: usize, other: Option<String>) {
        let own = self.lines[i].part.clone();
        self.links.retain(|l| l.0 != own);
        if let Some(other) = other.filter(|o| *o != own) {
            self.links.push((own, other));
        }
    }

    /// What the model is to record: the lines built with another part than their own. A part found
    /// under a longer name (`a set - 42863.dat` for `42863.dat`) is the same part, not another.
    pub fn substitutes(&self) -> Vec<tessera_core::Substitute> {
        let mut out: Vec<tessera_core::Substitute> = Vec::new();
        for (i, l) in self.lines.iter().enumerate() {
            let (Some(color), used) = (l.color, self.part(i)) else { continue };
            let number = l.part.trim_end_matches(".dat");
            let same = used.trim_end_matches(".dat").split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == number);
            if l.spare || used == l.part || same {
                continue;
            }
            match out.iter_mut().find(|s| s.color == color && s.original == l.part) {
                Some(s) => s.count += l.quantity,
                None => out.push(tessera_core::Substitute { color, used: used.to_string(), original: l.part.clone(), element: l.element.clone(), count: l.quantity }),
            }
        }
        out
    }

    /// Takes back the links a model records, for the lines that have none.
    pub fn links_from(&mut self, subs: &[tessera_core::Substitute]) {
        for s in subs {
            if self.lines.iter().any(|l| l.part == s.original) && !self.links.iter().any(|l| l.0 == s.original) {
                self.links.push((s.original.clone(), s.used.clone()));
            }
        }
    }

    /// Counts what the model holds: a part of the list placed as itself counts, as does the one
    /// linked to it.
    pub fn count(&mut self, counts: &std::collections::HashMap<(String, i32), u32>) {
        let mut counts = counts.clone();
        for (own, other) in &self.links {
            let colors: Vec<i32> = counts.keys().filter(|k| k.0 == *own).map(|k| k.1).collect();
            for c in colors {
                if let Some(n) = counts.remove(&(own.clone(), c)) {
                    *counts.entry((other.clone(), c)).or_default() += n;
                }
            }
        }
        let lines: Vec<StockLine> = (0..self.lines.len()).map(|i| StockLine { part: self.part(i).to_string(), ..self.lines[i].clone() }).collect();
        self.used = tessera_core::stock_used(&lines, &counts);
    }

    /// The lines still to place that the model seems to be built with another part for: a part of
    /// the model, in the same colour, that the list does not give (or not that many of), in the
    /// quantity the line lacks. When several parts qualify, the one whose number starts like the
    /// line's (`41769` and `41769a`) is taken; when that is still not one, the line is left to the
    /// user. Returns (line, part of the model) and how many lines were left.
    pub fn suggest_links(&self, counts: &std::collections::HashMap<(String, i32), u32>) -> (Vec<(usize, String)>, usize) {
        // what the model holds once the links are followed, and what the list asks for of each
        let mut held: std::collections::HashMap<(String, i32), i64> = Default::default();
        for ((part, color), n) in counts {
            let part = self.links.iter().find(|l| l.0 == *part).map_or(part.clone(), |l| l.1.clone());
            *held.entry((part, *color)).or_default() += *n as i64;
        }
        for (i, l) in self.lines.iter().enumerate().filter(|(_, l)| !l.spare) {
            if let Some(color) = l.color {
                *held.entry((self.part(i).to_string(), color)).or_default() -= l.quantity as i64;
            }
        }
        let stem = |p: &str| p.trim_end_matches(".dat").to_string();
        let (mut out, mut unsure) = (Vec::new(), 0);
        for i in 0..self.lines.len() {
            let l = &self.lines[i];
            let (Some(color), left) = (l.color, self.left(i)) else { continue };
            if l.spare || left == 0 {
                continue;
            }
            let mut found: Vec<&(String, i32)> = held.iter().filter(|(k, n)| k.1 == color && **n >= left as i64 && k.0 != self.part(i)).map(|(k, _)| k).collect();
            let like: Vec<&(String, i32)> = found.iter().copied().filter(|k| stem(&k.0).starts_with(&stem(&l.part)) || stem(&l.part).starts_with(&stem(&k.0))).collect();
            if !like.is_empty() {
                found = like;
            }
            found.sort();
            match found.as_slice() {
                [] => {}
                [one] => {
                    let key = (*one).clone();
                    *held.entry(key.clone()).or_default() -= left as i64;
                    out.push((i, key.0));
                }
                _ => unsure += 1,
            }
        }
        (out, unsure)
    }

    /// (placed, in all), without the spares.
    pub fn progress(&self) -> (u32, u32) {
        self.lines.iter().zip(&self.used).filter(|(l, _)| !l.spare).fold((0, 0), |(p, n), (l, u)| (p + (*u).min(l.quantity), n + l.quantity))
    }

    pub fn left(&self, i: usize) -> u32 {
        self.lines[i].quantity.saturating_sub(self.used[i])
    }

    /// The lines to list: every word of the search is in the element number, the part or the name.
    pub fn shown(&self, search: &str, which: Which, color: Option<i32>, spares: bool) -> Vec<usize> {
        let words: Vec<String> = search.to_lowercase().split_whitespace().map(String::from).collect();
        let mut out: Vec<usize> = (0..self.lines.len())
            .filter(|&i| {
                let l = &self.lines[i];
                let text = format!("{} {} {} {}", l.element, l.part, l.name, l.color_name).to_lowercase();
                (spares || !l.spare)
                    && color.is_none_or(|c| l.color == Some(c))
                    // a number typed from the instructions finds its line whatever the filter says
                    && (!words.is_empty() && words.contains(&l.element) || match which {
                        Which::Left => self.left(i) > 0,
                        Which::Placed => self.used[i] > 0,
                        Which::All => true,
                    })
                    && words.iter().all(|w| text.contains(w.as_str()))
            })
            .collect();
        // the lines to be corrected (no part for them) come first, then the most numerous
        out.sort_by(|&a, &b| self.missing[b].cmp(&self.missing[a]).then(self.lines[b].quantity.cmp(&self.lines[a].quantity)).then(a.cmp(&b)));
        out
    }

    /// The colours of the stock, the most numerous first: code, name, RGB (with the see-through mark).
    fn colors(&self) -> Vec<(i32, String, u32)> {
        let mut count: std::collections::BTreeMap<i32, (u32, String, u32)> = Default::default();
        for l in &self.lines {
            if let Some(c) = l.color {
                let see = if self.see_through.contains(&c) { super::chip::TRANSLUCENT_RGB } else { 0 };
                let e = count.entry(c).or_insert((0, l.color_name.clone(), l.rgb.unwrap_or(0x808080) | see));
                e.0 += l.quantity;
            }
        }
        let mut out: Vec<(i32, u32, String, u32)> = count.into_iter().map(|(c, (n, name, rgb))| (c, n, name, rgb)).collect();
        out.sort_by_key(|c| std::cmp::Reverse(c.1));
        out.into_iter().map(|(c, _, name, rgb)| (c, name, rgb)).collect()
    }
}

/// What a library part is filed under: the first word of its description, two for Technic.
pub(crate) fn category(description: &str) -> String {
    let mut words = description.trim_start_matches(['~', '=', '_', '|']).split_whitespace();
    match words.next() {
        Some("Technic") => match words.next() {
            Some(second) => format!("Technic {second}"),
            None => "Technic".to_string(),
        },
        Some(first) => first.to_string(),
        None => String::new(),
    }
}

/// A part the model uses, for the « Model » section of the panel.
#[derive(Debug, Clone)]
pub(crate) struct ModelPart {
    /// File name, as the model writes it (lower case).
    pub part: String,
    pub description: String,
    /// How many times the model holds it (sub-models counted as often as they are placed).
    pub count: u32,
    pub origin: tessera_core::PartOrigin,
}

/// What the parts panel keeps between frames.
#[derive(Default)]
pub(crate) struct PartsPanel {
    pub tab: Tab,
    /// The parts the model uses (made by the editor before each frame the section is open).
    pub model: Vec<ModelPart>,
    /// The search of the model tab (the library tab has its own).
    pub model_filter: String,
    /// The Rebrickable data is set up: the lists that need it can be written.
    pub rebrickable: bool,
    category: Option<String>,
    /// The part a tutorial step pointed at when the category was set for it (once, so the user can change it after).
    tutorial_part: Option<String>,
    /// The categories of the library, and the size of the list they were counted on.
    categories: (usize, Vec<String>),
    pub recent: Vec<String>,
    pub favorites: Vec<String>,
    /// Favourite colours (codes), kept with the favourite parts.
    pub color_favorites: Vec<i32>,
    pub stock: Option<Stock>,
    stock_search: String,
    which: Which,
    stock_color: Option<i32>,
    spares: bool,
    /// The line of the stock waiting for the part to link to it.
    pub linking: Option<usize>,
    /// The part in hand (taken from the library, following the pointer): its cell carries a badge.
    pub held: Option<String>,
    /// The line of the stock in hand.
    pub taken: Option<usize>,
    /// The stock was on screen at the last frame, and the properties were folded for it.
    pub was_shown: Option<bool>,
    pub folded_properties: bool,
    /// Where favourites and recent parts are kept (nothing: they are not).
    store: Option<PathBuf>,
}

impl PartsPanel {
    /// Reads the favourites and recent parts of the earlier runs.
    pub fn load(store: Option<PathBuf>) -> PartsPanel {
        let mut p = PartsPanel::default();
        if let Some(text) = store.as_ref().and_then(|s| std::fs::read_to_string(s).ok()) {
            for line in text.lines() {
                match line.split_once(' ') {
                    Some(("f", part)) => p.favorites.push(part.to_string()),
                    Some(("r", part)) => p.recent.push(part.to_string()),
                    Some(("k", code)) => p.color_favorites.extend(code.parse::<i32>()),
                    // closed with the properties folded for the stock: they are to be unfolded
                    Some(("x", "folded")) => p.folded_properties = true,
                    _ => {}
                }
            }
        }
        p.store = store;
        p
    }

    pub fn save(&self) {
        let Some(store) = &self.store else { return };
        let text: String = self.favorites.iter().map(|p| format!("f {p}\n")).chain(self.recent.iter().map(|p| format!("r {p}\n"))).chain(self.color_favorites.iter().map(|c| format!("k {c}\n"))).chain(self.folded_properties.then(|| "x folded\n".to_string())).collect();
        if let Some(dir) = store.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // a lost list of favourites is not worth stopping for
        let _ = std::fs::write(store, text);
    }

    pub fn set_folded_properties(&mut self, folded: bool) {
        self.folded_properties = folded;
        self.save();
    }

    pub fn used(&mut self, part: &str) {
        self.recent.retain(|p| p != part);
        self.recent.insert(0, part.to_string());
        self.recent.truncate(RECENT);
        self.save();
    }

    pub fn toggle_favorite(&mut self, part: &str) {
        match self.favorites.iter().position(|p| p == part) {
            Some(i) => {
                self.favorites.remove(i);
            }
            None => self.favorites.push(part.to_string()),
        }
        self.save();
    }
}

pub(crate) struct PartsView<'a> {
    /// (file, description) of the library, sorted by file.
    pub palette: &'a [(String, String)],
    /// Lower-case "name description" per palette entry.
    pub haystack: &'a [String],
    pub filter: &'a mut String,
    pub state: &'a mut PartsPanel,
    pub thumbs: &'a mut Thumbs,
}

pub(crate) fn show(ui: &mut Ui, v: &mut PartsView, actions: &mut Vec<Action>) {
    ui.separator();
    if let Some(i) = v.state.linking {
        let element = v.state.stock.as_ref().and_then(|s| s.lines.get(i)).map_or_else(String::new, |l| if l.element.is_empty() { l.part.clone() } else { l.element.clone() });
        ui.colored_label(AMBER, ta("me.stock_link_pick", &[&element]));
    }
    // a tutorial step pointing at a part of the library: that tab is the one to show
    if v.state.tab == Tab::Parts && !tessera_studio_ui::tutorial::anchors::focused(tessera_studio_ui::tutorial::anchors::PART_ITEM).is_empty() {
        v.state.tab = Tab::Library;
    }
    match v.state.tab {
        Tab::Parts => parts_tab(ui, v, actions),
        Tab::Library => library_tab(ui, v, actions),
        Tab::Recent | Tab::Favorites => {
            let list = if v.state.tab == Tab::Recent { v.state.recent.clone() } else { v.state.favorites.clone() };
            if list.is_empty() {
                ui.weak(t(if v.state.tab == Tab::Recent { "me.no_recent" } else { "me.no_favorite" }));
                return;
            }
            let items: Vec<(String, String)> = list.into_iter().map(|part| {
                let desc = v.palette.binary_search_by(|p| p.0.cmp(&part)).ok().map_or(String::new(), |i| v.palette[i].1.clone());
                (part, desc)
            }).collect();
            let shown: Vec<usize> = (0..items.len()).collect();
            grid(ui, &items, &shown, v.state, v.thumbs, actions);
        }
        Tab::Stock => stock(ui, v, actions),
    }
}

/// The « Model » tab: the parts the model uses, under a search of their own, and the way to write them as a list.
fn parts_tab(ui: &mut Ui, v: &mut PartsView, actions: &mut Vec<Action>) {
    ui.add(egui::TextEdit::singleline(&mut v.state.model_filter).hint_text(t("me.model_filter_hint")).desired_width(f32::INFINITY));
    let words: Vec<String> = v.state.model_filter.to_lowercase().split_whitespace().map(String::from).collect();
    let total: u32 = v.state.model.iter().map(|m| m.count).sum();
    ui.horizontal(|ui| {
        ui.weak(ta("me.model_head", &[&v.state.model.len().to_string(), &total.to_string()]));
        #[cfg(not(target_arch = "wasm32"))]
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| export_menu(ui, v.state.rebrickable, !v.state.model.is_empty(), actions));
    });
    let shown: Vec<usize> = (0..v.state.model.len())
        .filter(|&i| {
            let m = &v.state.model[i];
            let hay = format!("{} {}", m.part, m.description.to_lowercase());
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect();
    if shown.is_empty() {
        ui.weak(t(if v.state.model.is_empty() { "me.model_empty" } else { "me.model_none" }));
    }
    egui::ScrollArea::vertical().id_salt("model_parts").auto_shrink([false, true]).show(ui, |ui| {
        for i in shown {
            let m = v.state.model[i].clone();
            model_row(ui, &m, v.thumbs, actions);
        }
    });
}

/// The locale key of a list format, and whether it needs the Rebrickable data.
#[cfg(not(target_arch = "wasm32"))]
fn format_name(f: tessera_core::stock_import::ExportFormat) -> (&'static str, bool) {
    use tessera_core::stock_import::ExportFormat as F;
    match f {
        F::Rebrickable => ("me.export_rebrickable", false),
        F::PickABrick => ("me.export_pab", true),
        F::BrickLink => ("me.export_bricklink", true),
        F::BrickStore => ("me.export_brickstore", true),
        F::LdcadBin => ("me.export_ldcad", false),
        F::Html => ("me.export_html", false),
    }
}

/// « Export… »: every list format; the ones that need the Rebrickable data are greyed while it is off.
#[cfg(not(target_arch = "wasm32"))]
fn export_menu(ui: &mut Ui, rebrickable: bool, any: bool, actions: &mut Vec<Action>) {
    use tessera_core::stock_import::ExportFormat as F;
    ui.add_enabled_ui(any, |ui| {
        ui.menu_button(t("me.export_list"), |ui| {
            ui.label(egui::RichText::new(t("me.export_list_tip")).small().weak());
            for (i, f) in F::ALL.iter().enumerate() {
                let (label, needs_rb) = format_name(*f);
                let enabled = !needs_rb || rebrickable;
                let r = ui.add_enabled(enabled, egui::Button::new(t(label)));
                let r = if enabled { r } else { r.on_disabled_hover_text(t("me.export_needs_rb")) };
                if r.clicked() {
                    actions.push(Action::ExportParts(i));
                    ui.close();
                }
            }
            if !rebrickable {
                ui.separator();
                ui.label(egui::RichText::new(t("me.export_needs_rb")).small().weak());
            }
        });
    });
}

/// The « Library » tab: every part of the LDraw library, by category, under its search.
fn library_tab(ui: &mut Ui, v: &mut PartsView, actions: &mut Vec<Action>) {
    ui.add(egui::TextEdit::singleline(v.filter).hint_text(t("me.filter_hint")).desired_width(f32::INFINITY));
    library(ui, v, actions);
}

/// The colour and word of the badge of an origin.
fn origin_badge(origin: tessera_core::PartOrigin) -> (Color32, String) {
    use tessera_core::PartOrigin::*;
    match origin {
        Official => (Color32::from_rgb(0x4C, 0xAF, 0x7A), t("me.origin_official")),
        Unofficial => (AMBER, t("me.origin_unofficial")),
        Model => (Color32::from_rgb(0x7B, 0xA7, 0xFF), t("me.origin_model")),
        Missing => (tessera_studio_ui::tokens::state::CRITICAL, t("me.origin_missing")),
    }
}

/// One part the model uses: picture, number, name, how many, where it comes from.
fn model_row(ui: &mut Ui, m: &ModelPart, thumbs: &mut Thumbs, actions: &mut Vec<Action>) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 38.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let edge = if resp.hovered() { Stroke::new(1.0, AMBER) } else { Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color) };
    painter.rect_filled(rect, 6.0, FIELD);
    painter.rect_stroke(rect, 6.0, edge, egui::StrokeKind::Inside);
    picture_at(&painter, Rect::from_min_size(rect.left_top() + egui::vec2(6.0, 5.0), Vec2::splat(28.0)), thumbs.get(&m.part, GREY));
    let stem = m.part.strip_suffix(".dat").unwrap_or(&m.part);
    painter.text(rect.left_top() + egui::vec2(42.0, 5.0), egui::Align2::LEFT_TOP, stem, egui::FontId::proportional(12.0), ui.visuals().strong_text_color());
    let desc: String = m.description.chars().take(30).collect();
    painter.text(rect.left_bottom() + egui::vec2(42.0, -5.0), egui::Align2::LEFT_BOTTOM, desc, egui::FontId::proportional(10.0), ui.visuals().weak_text_color());
    painter.text(rect.right_top() + egui::vec2(-8.0, 5.0), egui::Align2::RIGHT_TOP, format!("×{}", m.count), egui::FontId::proportional(11.0), ui.visuals().text_color());
    let (col, label) = origin_badge(m.origin);
    let galley = painter.layout_no_wrap(label, egui::FontId::proportional(10.0), col);
    let badge = Rect::from_min_size(egui::pos2(rect.right() - 8.0 - galley.size().x - 16.0, rect.bottom() - 21.0), egui::vec2(galley.size().x + 16.0, 16.0));
    painter.rect_filled(badge, 8.0, col.gamma_multiply(0.18));
    painter.circle_filled(badge.left_center() + egui::vec2(8.0, 0.0), 3.0, col);
    painter.galley(egui::pos2(badge.left() + 14.0, badge.top() + 8.0 - galley.size().y / 2.0), galley, col);
    if resp.clicked() {
        actions.push(Action::SelectPart(m.part.clone()));
    }
    resp.on_hover_text(t("me.model_row_tip")).on_hover_cursor(egui::CursorIcon::PointingHand).context_menu(|ui| {
        // what each entry does starts by selecting every occurrence of the part
        let mut pick = |ui: &mut Ui, key: &str, then: Option<Action>| {
            if ui.button(t(key)).clicked() {
                actions.push(Action::SelectPart(m.part.clone()));
                actions.extend(then);
                ui.close();
            }
        };
        pick(ui, "me.model_select", None);
        pick(ui, "me.model_isolate", Some(Action::HideOthers));
        ui.separator();
        pick(ui, "me.model_replace", Some(Action::Replacing(true)));
        pick(ui, "me.model_recolor", Some(Action::OpenPalette));
        ui.separator();
        pick(ui, "me.model_edit_part", Some(Action::OpenSelected));
        if ui.button(t("me.model_copy_ref")).clicked() {
            ui.ctx().copy_text(stem.to_string());
            ui.close();
        }
        if matches!(m.origin, tessera_core::PartOrigin::Unofficial | tessera_core::PartOrigin::Model) && ui.button(t("me.model_submit")).clicked() {
            actions.push(Action::PrepareSubmission(m.part.clone()));
            ui.close();
        }
    });
}

fn library(ui: &mut Ui, v: &mut PartsView, actions: &mut Vec<Action>) {
    if v.state.categories.0 != v.palette.len() {
        let mut count: std::collections::BTreeMap<String, usize> = Default::default();
        for (_, d) in v.palette {
            *count.entry(category(d)).or_default() += 1;
        }
        // the rest are found by searching
        v.state.categories = (v.palette.len(), count.into_iter().filter(|(c, n)| *n >= 10 && c.starts_with(char::is_alphabetic)).map(|c| c.0).collect());
    }
    // a tutorial step pointing at a part: the category that holds it, chosen once
    let pointed = tessera_studio_ui::tutorial::anchors::focused(tessera_studio_ui::tutorial::anchors::PART_ITEM).into_iter().next().map(|n| n.trim_start_matches(tessera_studio_ui::tutorial::anchors::PART_ITEM).to_string());
    if pointed != v.state.tutorial_part {
        if let Some(id) = &pointed {
            if let Some((_, d)) = v.palette.iter().find(|(p, _)| p.strip_suffix(".dat").unwrap_or(p).eq_ignore_ascii_case(id)) {
                v.state.category = Some(category(d));
            }
        }
        v.state.tutorial_part = pointed;
    }
    let all = t("me.all_categories");
    let combo = egui::ComboBox::from_id_salt("part_category").width(ui.available_width() - 8.0).selected_text(v.state.category.clone().unwrap_or_else(|| all.clone())).show_ui(ui, |ui| {
        if ui.selectable_label(v.state.category.is_none(), &all).clicked() {
            v.state.category = None;
        }
        for c in v.state.categories.1.clone() {
            if ui.selectable_label(v.state.category.as_ref() == Some(&c), &c).clicked() {
                v.state.category = Some(c);
            }
        }
    });
    tessera_studio_ui::tutorial::anchor(ui.ctx(), "edit.parts.category", combo.response.rect);
    let words: Vec<String> = v.filter.to_lowercase().split_whitespace().map(String::from).collect();
    let shown: Vec<usize> = (0..v.palette.len())
        .filter(|&i| v.state.category.as_ref().is_none_or(|c| category(&v.palette[i].1) == *c))
        .filter(|&i| words.iter().all(|w| v.haystack[i].contains(w.as_str())))
        .collect();
    ui.weak(tn("me.results", shown.len(), &[]));
    grid(ui, v.palette, &shown, v.state, v.thumbs, actions);
}

/// Three parts a row: picture, name, number; a star marks (and makes) a favourite.
fn grid(ui: &mut Ui, items: &[(String, String)], shown: &[usize], state: &mut PartsPanel, thumbs: &mut Thumbs, actions: &mut Vec<Action>) {
    let height = crate::dock::body_bottom(ui).map_or_else(|| ui.ctx().content_rect().height() * 0.4, |b| b - ui.cursor().top()).max(2.0 * CELL_H);
    let columns = 3;
    let width = ((ui.available_width() - 14.0 - (columns - 1) as f32 * 6.0) / columns as f32).max(60.0);
    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
    egui::ScrollArea::vertical().id_salt("part_grid").max_height(height).auto_shrink([false, true]).show_rows(ui, CELL_H, shown.len().div_ceil(columns), |ui, rows| {
        for row in rows {
            ui.horizontal(|ui| {
                for &i in shown.iter().skip(row * columns).take(columns) {
                    cell(ui, width, &items[i], state, thumbs, actions);
                }
            });
        }
    });
}

fn cell(ui: &mut Ui, width: f32, (part, desc): &(String, String), state: &mut PartsPanel, thumbs: &mut Thumbs, actions: &mut Vec<Action>) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, CELL_H), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    tessera_studio_ui::tutorial::anchor(ui.ctx(), &format!("{}{}", tessera_studio_ui::tutorial::anchors::PART_ITEM, part.strip_suffix(".dat").unwrap_or(part)), rect);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let held = state.held.as_deref().is_some_and(|h| h == part);
    let edge = if resp.hovered() || held { Stroke::new(if held { 1.5 } else { 1.0 }, AMBER) } else { Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color) };
    painter.rect_filled(rect, 6.0, FIELD);
    painter.rect_stroke(rect, 6.0, edge, egui::StrokeKind::Inside);
    let picture = Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 31.0), Vec2::splat(56.0));
    picture_at(&painter, picture, thumbs.get(part, GREY));
    if held {
        let label = crate::i18n::t("me.in_hand").to_uppercase();
        let galley = painter.layout_no_wrap(label, egui::FontId::proportional(8.5), Color32::from_rgb(0x1A, 0x13, 0x00));
        let pill = Rect::from_min_size(rect.left_top() + egui::vec2(5.0, 5.0), galley.size() + egui::vec2(10.0, 4.0));
        painter.rect_filled(pill, 7.0, AMBER);
        painter.galley(pill.min + egui::vec2(5.0, 2.0), galley, Color32::BLACK);
    }
    let line = |y: f32, text: &str, size: f32, color: Color32| {
        let galley = painter.layout_no_wrap(text.to_string(), egui::FontId::proportional(size), color);
        let x = (rect.center().x - galley.size().x / 2.0).max(rect.left() + 4.0);
        painter.galley(egui::pos2(x, y), galley, color);
    };
    let name = desc.split_whitespace().collect::<Vec<_>>().join(" ");
    line(rect.bottom() - 32.0, name.strip_prefix("Technic ").unwrap_or(&name), 10.0, ui.visuals().text_color());
    let stem = part.strip_suffix(".dat").unwrap_or(part);
    line(rect.bottom() - 17.0, stem, 10.0, ui.visuals().weak_text_color());
    let favorite = state.favorites.contains(part);
    let at = Rect::from_min_size(rect.right_top() + egui::vec2(-19.0, 3.0), Vec2::splat(16.0));
    let on_star = resp.hover_pos().is_some_and(|p| at.contains(p));
    if favorite || resp.hovered() {
        star(&painter, at.center(), 6.0, if favorite || on_star { AMBER } else { ui.visuals().weak_text_color() }, favorite);
    }
    if resp.clicked() {
        actions.push(if on_star { Action::Favorite(part.clone()) } else if state.linking.is_some() { Action::Add(part.clone()) } else { Action::Hold(part.clone()) });
    }
    if resp.secondary_clicked() {
        actions.push(Action::Favorite(part.clone()));
    }
    resp.on_hover_text(format!("{stem} · {name}\n{}", t("me.favorite_tip"))).on_hover_cursor(egui::CursorIcon::PointingHand);
}

fn picture_at(painter: &egui::Painter, rect: Rect, texture: Option<egui::TextureId>) {
    match texture {
        Some(id) => {
            painter.image(id, rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            painter.circle_stroke(rect.center(), 6.0, Stroke::new(1.5, Color32::from_gray(80)));
        }
    }
}

/// egui's font has no star: drawn.
fn star(painter: &egui::Painter, centre: egui::Pos2, radius: f32, color: Color32, full: bool) {
    let points: Vec<egui::Pos2> = (0..10)
        .map(|i| {
            let a = (i as f32 * 36.0 - 90.0).to_radians();
            let r = if i % 2 == 0 { radius } else { radius * 0.45 };
            centre + egui::vec2(a.cos(), a.sin()) * r
        })
        .collect();
    if full {
        // a star is not convex: its middle, then its five points
        painter.add(egui::Shape::convex_polygon((0..5).map(|i| points[2 * i + 1]).collect(), color, Stroke::NONE));
        for i in 0..5 {
            painter.add(egui::Shape::convex_polygon(vec![points[(2 * i + 9) % 10], points[2 * i], points[2 * i + 1]], color, Stroke::NONE));
        }
    }
    painter.add(egui::Shape::closed_line(points, Stroke::new(1.0, color)));
}

fn stock(ui: &mut Ui, v: &mut PartsView, actions: &mut Vec<Action>) {
    let can_import = !cfg!(target_arch = "wasm32");
    let state = &mut *v.state;
    let Some(stock) = &state.stock else {
        ui.add_space(6.0);
        ui.strong(t("me.stock_empty"));
        ui.add_space(4.0);
        ui.weak(t("me.stock_how"));
        ui.add_space(8.0);
        let button = egui::Button::new(egui::RichText::new(t("me.stock_import")).strong().color(Color32::BLACK)).fill(AMBER);
        if ui.add_enabled(can_import, button).clicked() {
            actions.push(Action::ImportStock);
        }
        return;
    };
    // the list, how far the model is, and another list
    let (placed, total) = stock.progress();
    let part = placed as f32 / total.max(1) as f32;
    ui.horizontal(|ui| {
        let width = ui.available_width() - 30.0 - ui.spacing().item_spacing.x;
        let (bar, _) = ui.allocate_exact_size(egui::vec2(width, 26.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(bar, 6.0, FIELD);
        p.rect_filled(Rect::from_min_size(bar.min, egui::vec2(bar.width() * part.min(1.0), bar.height())), 6.0, AMBER.gamma_multiply(0.3));
        p.with_clip_rect(Rect::from_min_max(bar.min, egui::pos2(bar.right() - 40.0, bar.bottom()))).text(bar.left_center() + egui::vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, format!("{} · {placed} / {total}", stock.name), egui::FontId::proportional(11.5), ui.visuals().strong_text_color());
        p.text(bar.right_center() - egui::vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, format!("{:.0} %", part * 100.0), egui::FontId::proportional(11.0), ui.visuals().strong_text_color());
        let import = tessera_studio_ui::widgets::icon_toggle(ui, 26.0, false, |p, c, color| {
            let line = Stroke::new(1.4, color);
            p.line_segment([c + egui::vec2(0.0, -7.0), c + egui::vec2(0.0, 3.0)], line);
            p.add(egui::Shape::line(vec![c + egui::vec2(-4.0, -1.0), c + egui::vec2(0.0, 3.0), c + egui::vec2(4.0, -1.0)], line));
            p.line_segment([c + egui::vec2(-6.0, 7.0), c + egui::vec2(6.0, 7.0)], line);
        });
        if can_import && import.on_hover_text(t("me.stock_change")).clicked() {
            actions.push(Action::ImportStock);
        }
    });
    // the lines without a model: what can be done about them, in one place
    let red = stock.missing.iter().filter(|m| **m).count();
    if red > 0 || stock.suggested.0 + stock.suggested.1 > 0 {
        egui::Frame::group(ui.style()).stroke(Stroke::new(1.0, Color32::from_rgb(0xFF, 0x6B, 0x6B))).show(ui, |ui| {
            if red > 0 {
                ui.strong(tn("me.stock_unmodelled", red, &[]));
            }
            ui.horizontal_wrapped(|ui| {
                if stock.suggested.0 > 0 && ui.button(ta("me.stock_link_found", &[&stock.suggested.0.to_string()])).on_hover_text(t("me.stock_link_found_tip")).clicked() {
                    actions.push(Action::LinkSuggested);
                }
                if red > 0 && can_import && ui.button(tn("me.stock_find", red, &[])).clicked() {
                    actions.push(Action::FindParts);
                }
            });
            if stock.suggested.1 > 0 {
                ui.weak(ta("me.stock_link_unsure", &[&stock.suggested.1.to_string()]));
            }
        });
    }
    let search = ui.add(egui::TextEdit::singleline(&mut state.stock_search).hint_text(t("me.stock_search")).desired_width(f32::INFINITY));
    let left: u32 = (0..stock.lines.len()).map(|i| stock.left(i)).sum();
    ui.horizontal(|ui| {
        for (which, label) in [(Which::Left, format!("{} {left}", t("me.stock_left"))), (Which::Placed, format!("{} {placed}", t("me.stock_placed"))), (Which::All, t("me.stock_all"))] {
            if ui.selectable_label(state.which == which, label).clicked() {
                state.which = which;
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        // the most numerous colours, then the others in a menu
        let colors = stock.colors();
        let more = colors.len().saturating_sub(8);
        let mut chip = |ui: &mut Ui, code: i32, name: &str, rgb: u32| {
            let on = state.stock_color == Some(code);
            let count: u32 = stock.lines.iter().filter(|l| l.color == Some(code)).map(|l| l.quantity).sum();
            let resp = super::chip::chip(ui, super::chip::Size::Medium, &super::chip::Chip { code, name, rgb }, on, Some(&format!("× {count}")));
            if resp.clicked() {
                state.stock_color = (!on).then_some(code);
            }
        };
        for (code, name, rgb) in colors.iter().take(8) {
            chip(ui, *code, name, *rgb);
        }
        if more > 0 {
            ui.menu_button(format!("+{more}"), |ui| {
                ui.set_max_width(200.0);
                ui.horizontal_wrapped(|ui| {
                    for (code, name, rgb) in colors.iter().skip(8) {
                        chip(ui, *code, name, *rgb);
                    }
                });
            });
        }
    });
    let shown = stock.shown(&state.stock_search, state.which, state.stock_color, state.spares);
    // Enter in the search field takes the first line
    if search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        if let Some(&i) = shown.iter().find(|&&i| !stock.missing[i]) {
            actions.push(Action::Take(i));
        }
    }
    if shown.is_empty() {
        ui.weak(t("me.stock_nothing"));
    }
    // down to the bottom of the window, leaving the box of the spares in sight
    let bottom = crate::dock::body_bottom(ui).unwrap_or_else(|| ui.ctx().content_rect().bottom());
    let height = (bottom - ui.cursor().top() - 70.0).max(3.0 * ROW_H);
    ui.spacing_mut().item_spacing.y = 3.0;
    egui::ScrollArea::vertical().id_salt("stock").max_height(height).auto_shrink([false, true]).show_rows(ui, ROW_H, shown.len(), |ui, rows| {
        for &i in &shown[rows] {
            stock_row(ui, stock, i, state.taken == Some(i), v.thumbs, actions);
        }
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut state.spares, t("me.stock_spares"));
        #[cfg(not(target_arch = "wasm32"))]
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            use tessera_core::stock_import::ExportFormat as F;
            ui.add_enabled_ui(left > 0, |ui| {
                ui.menu_button(egui::RichText::new(t("me.stock_export_missing")).color(AMBER), |ui| {
                    for (i, f) in F::ALL.iter().enumerate() {
                        let (label, needs_rb) = format_name(*f);
                        if ui.add_enabled(!needs_rb || state.rebrickable, egui::Button::new(t(label))).on_disabled_hover_text(t("me.export_needs_rb")).clicked() {
                            actions.push(Action::ExportMissing(i));
                            ui.close();
                        }
                    }
                });
            });
        });
    });
}

fn stock_row(ui: &mut Ui, stock: &Stock, i: usize, taken: bool, thumbs: &mut Thumbs, actions: &mut Vec<Action>) {
    let l = &stock.lines[i];
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width() - 4.0, ROW_H), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if taken {
        painter.rect_filled(rect, 6.0, AMBER.gamma_multiply(0.18));
        painter.rect_stroke(rect, 6.0, Stroke::new(1.0, AMBER), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        painter.rect_filled(rect, 6.0, ui.visuals().widgets.hovered.bg_fill);
    }
    let picture = Rect::from_min_size(rect.min + egui::vec2(4.0, 4.0), Vec2::splat(ROW_H - 8.0));
    painter.rect_filled(picture, 6.0, FIELD);
    let missing = stock.missing[i];
    match l.color {
        Some(c) if !missing => picture_at(&painter, picture, thumbs.get(stock.part(i), c)),
        _ => {
            let see = l.color.is_some_and(|c| stock.see_through.contains(&c));
            super::chip::paint_swatch(&painter, picture.shrink(14.0), 2.0, l.rgb.unwrap_or(0x808080) | if see { super::chip::TRANSLUCENT_RGB } else { 0 });
        }
    }
    let left = stock.left(i);
    let over = stock.used[i].saturating_sub(l.quantity);
    let text = if left == 0 { ui.visuals().weak_text_color() } else { ui.visuals().strong_text_color() };
    let x = picture.right() + 8.0;
    let own = l.part.strip_suffix(".dat").unwrap_or(&l.part);
    let linked = stock.part(i) != l.part;
    let stem = stock.part(i).strip_suffix(".dat").unwrap_or(stock.part(i));
    let first = if l.element.is_empty() { own } else { &l.element };
    painter.text(egui::pos2(x, rect.top() + 15.0), egui::Align2::LEFT_CENTER, first, egui::FontId::proportional(13.0), text);
    let (second, color) = if missing {
        (t("me.stock_no_model"), Color32::from_rgb(0xFF, 0x8A, 0x8A))
    } else if linked {
        (format!("{own} → {stem} · {}", l.name), AMBER)
    } else {
        (format!("{stem} · {}", l.name), ui.visuals().weak_text_color())
    };
    let clip = Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(rect.right() - 60.0, rect.bottom()));
    painter.with_clip_rect(clip.intersect(ui.clip_rect())).text(egui::pos2(x, rect.top() + 34.0), egui::Align2::LEFT_CENTER, second, egui::FontId::proportional(10.0), color);
    let right = rect.right() - 8.0;
    if over > 0 {
        painter.text(egui::pos2(right, rect.top() + 15.0), egui::Align2::RIGHT_CENTER, format!("+ {over}"), egui::FontId::proportional(14.0), Color32::from_rgb(0xFF, 0x8A, 0x8A));
    } else if left == 0 {
        let c = egui::pos2(right - 8.0, rect.top() + 14.0);
        painter.add(egui::Shape::line(vec![c + egui::vec2(-7.0, 0.0), c + egui::vec2(-2.0, 5.0), c + egui::vec2(7.0, -5.0)], Stroke::new(2.0, Color32::from_rgb(0x3D, 0xBB, 0x61))));
    } else {
        painter.text(egui::pos2(right, rect.top() + 15.0), egui::Align2::RIGHT_CENTER, format!("× {left}"), egui::FontId::proportional(14.0), if taken { AMBER } else { text });
    }
    painter.text(egui::pos2(right, rect.top() + 34.0), egui::Align2::RIGHT_CENTER, ta("me.stock_of", &[&l.quantity.to_string()]), egui::FontId::proportional(10.0), ui.visuals().weak_text_color());
    if resp.clicked() && !missing {
        actions.push(Action::Take(i));
    }
    // another part for this line: a click on a line without a model, a right click on any
    let menu = |ui: &mut Ui, actions: &mut Vec<Action>| {
        ui.strong(format!("{first} · {own}"));
        if missing {
            ui.colored_label(Color32::from_rgb(0xFF, 0x8A, 0x8A), t("me.stock_no_model"));
        }
        if let Some(base) = stock.base[i].as_ref().filter(|b| *b != stock.part(i)) {
            if ui.button(ta("me.stock_use_base", &[base.strip_suffix(".dat").unwrap_or(base)])).clicked() {
                actions.push(Action::Link(i, Some(base.clone())));
            }
        }
        if ui.button(t("me.stock_pick")).clicked() {
            actions.push(Action::LinkPick(i));
        }
        if !cfg!(target_arch = "wasm32") && ui.button(t("me.stock_file")).clicked() {
            actions.push(Action::LinkFile(i));
        }
        if linked && ui.button(t("me.stock_unlink")).clicked() {
            actions.push(Action::Link(i, None));
        }
    };
    if missing {
        egui::Popup::menu(&resp).show(|ui| menu(ui, actions));
    }
    resp.context_menu(|ui| menu(ui, actions));
    resp.on_hover_text(format!("{first} · {stem} · {} · {}\n{}", l.name, l.color_name, t("me.stock_link_tip")));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_a_part_under_its_first_words() {
        assert_eq!(category("Brick  2 x  4"), "Brick");
        assert_eq!(category("Technic Beam  5"), "Technic Beam");
        assert_eq!(category("~Technic"), "Technic");
        assert_eq!(category(""), "");
    }

    #[test]
    fn an_element_number_finds_its_line_even_when_used_up() {
        let mut s = Stock::parse("75192-1-parts", "element_id,ldraw_part,ldraw_color,quantity,is_spare\n4514553,6558,1,2,false\n4121715,2780,0,9,false\n4121715,2780,0,1,true\n").unwrap();
        assert_eq!((s.name.as_str(), s.set_number()), ("75192-1", Some("75192")));
        assert_eq!(Stock::parse("75297-1-parts(1)", "part,color_code,count\n1,0,1\n").unwrap().name, "75297-1");
        s.used = vec![2, 4, 0];
        assert_eq!(s.progress(), (6, 11));
        assert_eq!(s.shown("", Which::Left, None, false), vec![1]);
        assert_eq!(s.shown("", Which::Left, None, true), vec![1, 2]);
        assert_eq!(s.shown("4514553", Which::Left, None, false), vec![0]);
        assert_eq!(s.shown("", Which::Placed, Some(1), false), vec![0]);
        // a line without a part comes before the others, however few it has
        s.missing[0] = true;
        assert_eq!(s.shown("", Which::All, None, false), vec![0, 1]);
        s.missing[0] = false;
        assert_eq!(Stock::beside(Path::new("/m/a.mpd")), PathBuf::from("/m/a.stock.csv"));
        // another part in the place of one of the list: both count, and the link is kept
        s.link(0, Some("999.dat".into()));
        assert_eq!(s.part(0), "999.dat");
        s.count(&[(("999.dat".to_string(), 1), 1), (("6558.dat".to_string(), 1), 1)].into());
        assert_eq!(s.used[0], 2);
        let text = s.links_text();
        s.link(0, None);
        assert_eq!(s.part(0), "6558.dat");
        s.read_links(&text);
        assert_eq!(s.part(0), "999.dat");
    }
    #[test]
    fn a_part_the_model_uses_instead_is_found_from_the_colour_and_the_number() {
        let csv = "element_id,ldraw_part,ldraw_color,quantity,is_spare\n1,4740,57,3,false\n2,41769,15,1,false\n3,41770,15,1,false\n4,15672,15,2,false\n5,44861,15,2,false\n6,3001,4,5,false\n";
        let mut s = Stock::parse("x", csv).unwrap();
        let counts: std::collections::HashMap<(String, i32), u32> = [(("35395.dat", 57), 3), (("41769a.dat", 15), 1), (("41770a.dat", 15), 1), (("92280.dat", 15), 2), (("92946.dat", 15), 2), (("3001.dat", 4), 5)]
            .into_iter().map(|((p, c), n)| ((p.to_string(), c), n)).collect();
        s.count(&counts);
        let (found, unsure) = s.suggest_links(&counts);
        let named: Vec<(&str, &str)> = found.iter().map(|(i, p)| (s.lines[*i].part.as_str(), p.as_str())).collect();
        // the colour and the quantity single out one; the number singles out the others; two parts the same in everything stay open
        assert_eq!(named, vec![("4740.dat", "35395.dat"), ("41769.dat", "41769a.dat"), ("41770.dat", "41770a.dat")]);
        assert_eq!(unsure, 2);
        // a link that points nowhere is replaced
        s.link(0, Some("35394.dat".into()));
        s.count(&counts);
        assert_eq!(s.suggest_links(&counts).0.iter().filter(|(i, _)| *i == 0).count(), 1);
    }

}
