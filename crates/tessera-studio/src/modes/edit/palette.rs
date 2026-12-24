//! The colour panel: the colours the model uses (by frequency), the recent ones, the favourites, and
//! the whole official list. Same grammar as the parts panel (tabs in the title band, a search field).

use super::Action;
use crate::i18n::{t, ta};
use egui::{Color32, Rect, Sense, Stroke, Ui, Vec2};

const AMBER: Color32 = tessera_studio_ui::tokens::ACCENT;
const ROW: f32 = 30.0;
/// In a colour kind: the colour is see-through. In an entry's RGB, bit 24 carries the same flag.
pub(crate) const TRANSLUCENT: u8 = 0x10;

use super::chip::{paint_swatch, TRANSLUCENT_RGB};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Tab {
    #[default]
    Model,
    Recent,
    Favorites,
    Official,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Model, Tab::Recent, Tab::Favorites, Tab::Official];

    pub fn index(self) -> usize {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Sort {
    #[default]
    Frequency,
    Name,
    Code,
    /// By hue, greys first (dark to light), then the colour wheel.
    Hue,
}

/// The sort key of a colour: greys (low saturation) first by lightness, then by hue, then lightness.
fn hue_key(rgb: u32) -> (u8, u32, u32) {
    let (r, g, b) = (((rgb >> 16) & 255) as f32 / 255.0, ((rgb >> 8) & 255) as f32 / 255.0, (rgb & 255) as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let light = ((max + min) * 500.0) as u32;
    if d < 0.08 {
        return (0, 0, light);
    }
    let h = if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (1, (h * 60.0) as u32, light)
}

/// How the colours are laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ViewMode {
    #[default]
    List,
    /// Small tiles: as many to a line as the panel's width holds.
    Small,
    /// Large tiles with the code and the name: as many to a line as the width holds.
    Large,
}

impl ViewMode {
    /// The narrowest, the aimed and the widest a tile may be: a line holds the number of tiles that keeps them
    /// closest to the aimed width within the two limits, and they share the width.
    fn sizes(self) -> Option<(f32, f32, f32)> {
        match self {
            ViewMode::List => None,
            ViewMode::Small => Some((30.0, 34.0, 46.0)),
            ViewMode::Large => Some((80.0, 94.0, 128.0)),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PaletteState {
    pub view: ViewMode,
    pub tab: Tab,
    pub search: String,
    pub sort: Sort,
    /// The colour being replaced: the next colour picked takes its place in the file.
    pub replacing: Option<i32>,
    /// Replace in the selection only (else in the whole model, sub-models included).
    pub in_selection: bool,
}

pub(crate) struct PaletteView<'a> {
    /// Every solid colour of the library: code, name, RGB.
    pub colors: &'a [(i32, String, u32)],
    /// How many lines of the file use each colour.
    pub kinds: &'a std::collections::HashMap<i32, u8>,
    pub counts: &'a [(i32, usize)],
    /// The same for the selected parts and what they hold (empty without a selection).
    pub counts_sel: &'a [(i32, usize)],
    /// The colour of the selection (or of the next parts).
    pub shown: i32,
    /// The official colours of the parts (Rebrickable data), for `piece:` in the search.
    pub elements: Option<&'a tessera_core::ElementColors>,
    pub has_selection: bool,
    /// The single part selected (its name without `.dat`), to keep only its colours.
    pub part: Option<String>,
    /// elements.csv is set: the official colours are known.
    pub can_fix: bool,
    pub recent: &'a [i32],
    pub favorites: &'a mut Vec<i32>,
    pub state: &'a mut PaletteState,
}

type Entry = (i32, String, u32, usize);

/// The search field: words (a colour name or a code) and `piece:3001` (only the colours that part exists in).
fn parse_search(text: &str) -> (Vec<String>, Option<String>) {
    let (mut words, mut piece) = (Vec::new(), None);
    for token in text.split_whitespace() {
        let lower = token.to_lowercase();
        let value = ["piece:", "pièce:", "part:"].iter().find_map(|k| lower.strip_prefix(k).map(str::to_string));
        match value {
            Some(v) if !v.is_empty() => piece = Some(v),
            Some(_) => {}
            None => words.push(lower),
        }
    }
    (words, piece)
}

/// The colours of a tab, filtered by the search and sorted. `(code, name, value, count)`.
#[cfg(test)]
fn listing(v: &PaletteView) -> Vec<Entry> {
    listing_split(v).0
}

/// Like [`listing`], and how many leading rows are the colours of the selection (Model tab: those come
/// first, with their own counts, then the rest of the model).
fn listing_split(v: &PaletteView) -> (Vec<Entry>, usize) {
    let entry = |code: i32, counts: &[(i32, usize)]| v.colors.iter().find(|c| c.0 == code).map(|c| (c.0, c.1.replace('_', " "), c.2 | if v.kinds.get(&code).is_some_and(|k| k & TRANSLUCENT != 0) { TRANSLUCENT_RGB } else { 0 }, counts.iter().find(|n| n.0 == code).map_or(0, |n| n.1)));
    let (words, piece) = parse_search(&v.state.search);
    let piece_colors: Option<Vec<i32>> = piece.and_then(|p| v.elements.and_then(|e| e.colors_of(&p)).map(<[i32]>::to_vec));
    let finish = |mut rows: Vec<Entry>| -> Vec<Entry> {
        rows.retain(|r| {
            let name = r.1.to_lowercase();
            words.iter().all(|w| name.contains(w.as_str()) || r.0.to_string() == *w)
        });
        if let Some(pc) = &piece_colors {
            rows.retain(|r| pc.contains(&r.0));
        }
        // the recent ones keep their order (the latest first)
        if v.state.tab != Tab::Recent {
            match v.state.sort {
                Sort::Frequency => rows.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.1.cmp(&b.1))),
                Sort::Name => rows.sort_by(|a, b| a.1.cmp(&b.1)),
                Sort::Code => rows.sort_by_key(|r| r.0),
                Sort::Hue => rows.sort_by_key(|r| (hue_key(r.2), r.0)),
            }
        }
        rows
    };
    match v.state.tab {
        Tab::Model => {
            let first = finish(v.counts_sel.iter().filter_map(|c| entry(c.0, v.counts_sel)).collect());
            let rest = finish(v.counts.iter().filter(|c| !v.counts_sel.iter().any(|s| s.0 == c.0)).filter_map(|c| entry(c.0, v.counts)).collect());
            let split = first.len();
            (first.into_iter().chain(rest).collect(), split)
        }
        Tab::Recent => (finish(v.recent.iter().filter_map(|c| entry(*c, v.counts)).collect()), 0),
        Tab::Favorites => (finish(v.favorites.iter().filter_map(|c| entry(*c, v.counts)).collect()), 0),
        Tab::Official => (finish(v.colors.iter().filter_map(|c| entry(c.0, v.counts)).collect()), 0),
    }
}

/// Draws the panel; true when the favourites changed (to be written).
pub(crate) fn show(ui: &mut Ui, v: &mut PaletteView, actions: &mut Vec<Action>) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let button = 24.0;
        let sort_w = 92.0;
        ui.add(egui::TextEdit::singleline(&mut v.state.search).hint_text(t("me.colors_search")).desired_width((ui.available_width() - button - sort_w - 2.0 * ui.spacing().item_spacing.x).max(40.0)));
        // the sort, as in the mock-up: a menu beside the search (the choices were a row of their own)
        let sorts = [(Sort::Frequency, "me.sort_freq"), (Sort::Name, "me.sort_name"), (Sort::Code, "me.sort_code"), (Sort::Hue, "me.sort_hue")];
        let current = sorts.iter().find(|(k, _)| *k == v.state.sort).map_or(String::new(), |(_, key)| t(key));
        egui::ComboBox::from_id_salt("palette_sort").width(sort_w - 24.0).selected_text(current).show_ui(ui, |ui| {
            for (sort, label) in sorts {
                if ui.selectable_label(v.state.sort == sort, t(label)).clicked() {
                    v.state.sort = sort;
                }
            }
        });
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(button), Sense::click());
        let resp = resp.on_hover_text(t("me.view_mode"));
        if resp.hovered() {
            ui.painter().rect_filled(rect, 5.0, ui.visuals().widgets.hovered.bg_fill);
        }
        let col = ui.visuals().text_color();
        let st = Stroke::new(1.4, col);
        let c = rect.center();
        match v.state.view {
            ViewMode::List => {
                for dy in [-4.5f32, 0.0, 4.5] {
                    ui.painter().line_segment([c + Vec2::new(-6.0, dy), c + Vec2::new(6.0, dy)], st);
                }
            }
            ViewMode::Small | ViewMode::Large => {
                let n = if v.state.view == ViewMode::Small { 3 } else { 2 };
                let cell = 13.0 / n as f32;
                for i in 0..n {
                    for j in 0..n {
                        let r = Rect::from_min_size(c + Vec2::new(-6.5 + i as f32 * cell, -6.5 + j as f32 * cell), Vec2::splat(cell - 1.5));
                        ui.painter().rect_filled(r, 1.0, col);
                    }
                }
            }
        }
        egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClick).show(|ui| {
            for (mode, key) in [(ViewMode::List, "me.view_list"), (ViewMode::Small, "me.view_small"), (ViewMode::Large, "me.view_large")] {
                if ui.selectable_label(v.state.view == mode, t(key)).clicked() {
                    v.state.view = mode;
                }
            }
        });
    });
    // only the colours the selected part was made in
    if let Some(part) = v.part.as_ref().filter(|p| v.elements.is_some_and(|e| e.colors_of(p).is_some())) {
        let token = format!("piece:{part}");
        let mut on = v.state.search.split_whitespace().any(|w| w.eq_ignore_ascii_case(&token));
        if ui.checkbox(&mut on, ta("me.colors_of_part", &[part])).changed() {
            let mut words: Vec<&str> = v.state.search.split_whitespace().filter(|w| !w.to_lowercase().starts_with("piece:")).collect();
            if on {
                words.push(&token);
            }
            v.state.search = words.join(" ");
        }
    }
    // `piece:` for a part the data does not know: said once, and every colour stays
    if let (_, Some(part)) = parse_search(&v.state.search) {
        if v.elements.is_none_or(|e| e.colors_of(&part).is_none()) {
            ui.weak(ta("me.colors_piece_unknown", &[&part]));
        }
    }
    if v.state.tab == Tab::Official {
        let tip = if v.can_fix { t("me.colors_fix_tip") } else { t("me.colors_fix_off") };
        if ui.add_enabled(v.can_fix, egui::Button::new(t("me.colors_fix"))).on_hover_text(tip.clone()).on_disabled_hover_text(tip).clicked() {
            actions.push(Action::FixOfficialColors);
        }
    }
    if let Some(from) = v.state.replacing {
        if !v.has_selection {
            v.state.in_selection = false;
        }
        let pool = if v.state.in_selection { v.counts_sel } else { v.counts };
        let (name, n) = (v.colors.iter().find(|c| c.0 == from).map_or(from.to_string(), |c| c.1.replace('_', " ")), pool.iter().find(|c| c.0 == from).map_or(0, |c| c.1));
        egui::Frame::group(ui.style()).stroke(Stroke::new(1.0, AMBER)).show(ui, |ui| {
            ui.colored_label(AMBER, ta("me.colors_replacing", &[&name, &n.to_string()]));
            if v.has_selection {
                ui.horizontal(|ui| {
                    if ui.selectable_label(v.state.in_selection, t("me.colors_scope_sel")).on_hover_text(t("me.colors_scope_sel_tip")).clicked() {
                        v.state.in_selection = true;
                    }
                    if ui.selectable_label(!v.state.in_selection, t("me.colors_scope_all")).on_hover_text(t("me.colors_scope_all_tip")).clicked() {
                        v.state.in_selection = false;
                    }
                });
            }
            if ui.button(t("me.colors_replace_cancel")).clicked() {
                v.state.replacing = None;
            }
        });
    } else if v.has_selection {
        if let Some(c) = v.colors.iter().find(|c| c.0 == v.shown) {
            ui.colored_label(AMBER, ta("me.colors_selection", &[&format!("{} ({})", c.1.replace('_', " "), c.0)]));
        }
    }
    ui.separator();
    let (rows, split) = listing_split(v);
    if rows.is_empty() {
        ui.weak(t("me.colors_empty"));
        return false;
    }
    let show_count = v.state.tab == Tab::Model;
    let shown = v.shown;
    let (mode, in_sel) = (v.state.view, v.state.in_selection);
    ui.spacing_mut().item_spacing.y = 0.0;
    if v.state.tab == Tab::Official && v.state.sort == Sort::Hue {
        // by family, each one folded or open
        egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
            for (n, (_, key)) in FAMILIES.iter().enumerate() {
                let members: Vec<&Entry> = rows.iter().filter(|r| family(r.2, v.kinds.get(&r.0).copied().unwrap_or(0) & 0x0F) == n).collect();
                if members.is_empty() {
                    continue;
                }
                egui::CollapsingHeader::new(format!("{} ({})", t(key), members.len())).id_salt(("fam", n)).default_open(true).show(ui, |ui| {
                    draw_set(ui, &members, mode, shown, show_count, v.favorites, &mut v.state.replacing, in_sel, actions, &mut changed);
                });
            }
        });
        return changed;
    }
    if split > 0 || mode != ViewMode::List {
        // the selection's colours, a thin line, then the rest of the model
        let refs: Vec<&Entry> = rows.iter().collect();
        egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
            let split = split.min(refs.len());
            draw_set(ui, &refs[..split], mode, shown, show_count, v.favorites, &mut v.state.replacing, in_sel, actions, &mut changed);
            if split > 0 && split < refs.len() {
                ui.add_space(3.0);
                ui.separator();
                ui.add_space(3.0);
            }
            draw_set(ui, &refs[split..], mode, shown, show_count, v.favorites, &mut v.state.replacing, in_sel, actions, &mut changed);
        });
        return changed;
    }
    egui::ScrollArea::vertical().auto_shrink([false, true]).show_rows(ui, ROW, rows.len(), |ui, range| {
        for row in &rows[range] {
            draw_row(ui, row, shown, show_count, v.favorites, &mut v.state.replacing, in_sel, actions, &mut changed);
        }
    });
    changed
}

/// How many tiles a line of `width` holds: the count that brings a tile closest to `target`. Only the tile size
/// counts: in a very narrow panel there is simply one tile per line, at the width of the panel.
fn tiles_per_line(width: f32, gap: f32, target: f32) -> usize {
    let side = |n: usize| (width - gap * (n as f32 - 1.0)) / n as f32;
    let most = (((width + gap) / (4.0 + gap)).floor() as usize).clamp(1, 64);
    (1..=most).filter(|n| side(*n) >= 1.0 || *n == 1).min_by(|a, b| (side(*a) - target).abs().total_cmp(&(side(*b) - target).abs())).unwrap_or(1)
}

/// A set of colours as a list, or as tiles (as many to a line as the width holds, from one up).
#[allow(clippy::too_many_arguments)]
fn draw_set(ui: &mut Ui, rows: &[&Entry], mode: ViewMode, shown: i32, show_count: bool, favorites: &mut Vec<i32>, replacing: &mut Option<i32>, in_selection: bool, actions: &mut Vec<Action>, changed: &mut bool) {
    let Some((_, target, _)) = mode.sizes() else {
        for row in rows {
            draw_row(ui, row, shown, show_count, favorites, replacing, in_selection, actions, changed);
        }
        return;
    };
    let gap = 4.0;
    let width = (ui.available_width() - 2.0).max(1.0);
    let per_line = tiles_per_line(width, gap, target);
    let side = ((width - gap * (per_line as f32 - 1.0)) / per_line as f32).floor();
    let large = mode == ViewMode::Large;
    let height = if large { (side * 0.7).round() } else { side };
    for chunk in rows.chunks(per_line) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for row in chunk {
                draw_tile(ui, row, Vec2::new(side, height), large, shown, show_count, favorites, replacing, in_selection, actions, changed);
            }
        });
        ui.add_space(gap);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_tile(ui: &mut Ui, row: &Entry, size: Vec2, large: bool, shown: i32, show_count: bool, favorites: &mut Vec<i32>, replacing: &mut Option<i32>, in_selection: bool, actions: &mut Vec<Action>, changed: &mut bool) {
    let (code, name, value, count) = (row.0, &row.1, row.2, row.3);
    let on = code == shown;
    let armed = *replacing == Some(code);
    let shape = if large { super::chip::Size::Large(size) } else { super::chip::Size::Tile(size) };
    // the tile is the shared colour chip, at the size the width gives it
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    super::chip::paint(ui, rect, shape, &super::chip::Chip { code, name, rgb: value }, on || armed, resp.hovered());
    if favorites.contains(&code) {
        ui.painter().circle_filled(rect.right_top() + Vec2::new(-7.0, 7.0), 3.0, AMBER);
    }
    let tip = if show_count && count > 0 { format!("{name} ({code}) · × {count}") } else { format!("{name} ({code})") };
    let resp = resp.on_hover_text(tip);
    resp.context_menu(|ui| {
        let fav = favorites.contains(&code);
        if ui.button(t("me.colors_fav")).clicked() {
            if fav {
                favorites.retain(|c| *c != code);
            } else {
                favorites.push(code);
            }
            *changed = true;
            ui.close();
        }
        if show_count && count > 0 && ui.button(t("me.colors_replace_tip")).clicked() {
            *replacing = Some(code);
            ui.close();
        }
        if show_count && count > 0 && ui.button(t("me.colors_select")).clicked() {
            actions.push(Action::SelectColor(code));
            ui.close();
        }
    });
    if resp.clicked() {
        match replacing.take() {
            Some(from) if from != code => actions.push(Action::ReplaceColor(from, code, in_selection)),
            Some(_) => {}
            None => actions.push(Action::SetColor(code)),
        }
    }
}

const FAMILIES: [(&str, &str); 13] = [
    ("grey", "me.fam_grey"), ("red", "me.fam_red"), ("orange", "me.fam_orange"), ("brown", "me.fam_brown"), ("yellow", "me.fam_yellow"),
    ("green", "me.fam_green"), ("cyan", "me.fam_cyan"), ("blue", "me.fam_blue"), ("purple", "me.fam_purple"), ("pink", "me.fam_pink"), ("other", "me.fam_other"),
    ("transparent", "me.fam_trans"), ("pattern", "me.fam_pattern"),
];

/// The colour family of an RGB value (index into FAMILIES).
fn family(rgb: u32, kind: u8) -> usize {
    match kind {
        1 => return 11,
        2 => return 12,
        _ => {}
    }
    let (r, g, b) = (((rgb >> 16) & 255) as f32 / 255.0, ((rgb >> 8) & 255) as f32 / 255.0, (rgb & 255) as f32 / 255.0);
    let (key, max) = (hue_key(rgb), r.max(g).max(b));
    if key.0 == 0 {
        return 0;
    }
    match key.1 {
        0..=14 | 345..=360 => 1,
        15..=44 if max < 0.62 => 3,
        15..=44 => 2,
        45..=69 => 4,
        70..=164 => 5,
        165..=199 => 6,
        200..=259 => 7,
        260..=299 => 8,
        300..=344 => 9,
        _ => 10,
    }
}

fn draw_row(ui: &mut Ui, row: &Entry, shown: i32, show_count: bool, favorites: &mut Vec<i32>, replacing: &mut Option<i32>, in_selection: bool, actions: &mut Vec<Action>, changed: &mut bool) {
    let (code, name, value, count) = (&row.0, &row.1, &row.2, &row.3);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
            if show_count && *count > 0 {
                resp.context_menu(|ui| {
                    if ui.button(t("me.colors_select")).clicked() {
                        actions.push(Action::SelectColor(*code));
                        ui.close();
                    }
                    if ui.button(t("me.colors_replace_tip")).clicked() {
                        *replacing = Some(*code);
                        ui.close();
                    }
                });
            }
            let on = *code == shown;
            if on {
                ui.painter().rect_filled(rect.shrink2(Vec2::new(0.0, 1.0)), 6.0, AMBER.gamma_multiply(0.18));
                ui.painter().rect_stroke(rect.shrink2(Vec2::new(0.0, 1.0)), 6.0, Stroke::new(1.0, AMBER), egui::StrokeKind::Inside);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect.shrink2(Vec2::new(0.0, 1.0)), 6.0, ui.visuals().widgets.hovered.bg_fill);
            }
            let sw = egui::Rect::from_center_size(egui::pos2(rect.left() + 18.0, rect.center().y), Vec2::splat(18.0));
            paint_swatch(ui.painter(), sw, 4.0, *value);
            ui.painter().rect_stroke(sw, 4.0, Stroke::new(1.0, ui.visuals().weak_text_color().gamma_multiply(0.7)), egui::StrokeKind::Outside);
            let text = if on { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
            ui.painter().text(egui::pos2(rect.left() + 36.0, rect.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(12.5), text);
            let weak = ui.visuals().weak_text_color();
            ui.painter().text(egui::pos2(rect.right() - 98.0, rect.center().y), egui::Align2::RIGHT_CENTER, code.to_string(), egui::FontId::proportional(11.0), weak);
            if show_count {
                let label = if *count > 0 { format!("× {count}") } else { "—".to_string() };
                ui.painter().text(egui::pos2(rect.right() - 58.0, rect.center().y), egui::Align2::RIGHT_CENTER, label, egui::FontId::proportional(11.5), weak);
            }
            // replace this colour by another (the colours the model uses only)
            let mut swap_clicked = false;
            if show_count && *count > 0 {
                let r = egui::Rect::from_center_size(egui::pos2(rect.right() - 38.0, rect.center().y), Vec2::splat(20.0));
                let sr = ui.interact(r, ui.scope_id().with(("swap", *code)), Sense::click());
                let armed = *replacing == Some(*code);
                let col = if armed { AMBER } else if sr.hovered() { ui.visuals().text_color() } else { weak.gamma_multiply(0.7) };
                let st = Stroke::new(1.4, col);
                let c = r.center();
                // two opposite arrows
                for (dy, dir) in [(-3.0f32, 1.0f32), (3.0, -1.0)] {
                    let (a, b) = (c + Vec2::new(-6.0 * dir, dy), c + Vec2::new(6.0 * dir, dy));
                    ui.painter().line_segment([a, b], st);
                    ui.painter().line_segment([b, b + Vec2::new(-3.0 * dir, -2.5)], st);
                    ui.painter().line_segment([b, b + Vec2::new(-3.0 * dir, 2.5)], st);
                }
                if sr.on_hover_text(t("me.colors_replace_tip")).clicked() {
                    *replacing = if armed { None } else { Some(*code) };
                    swap_clicked = true;
                }
            }
            // the star: favourite or not
            let star = egui::Rect::from_center_size(egui::pos2(rect.right() - 16.0, rect.center().y), Vec2::splat(20.0));
            let sresp = ui.interact(star, ui.scope_id().with(("fav", *code)), Sense::click());
            let fav = favorites.contains(code);
            let col = if fav { AMBER } else if sresp.hovered() { ui.visuals().text_color() } else { weak.gamma_multiply(0.7) };
            let pts: Vec<egui::Pos2> = (0..10)
                .map(|i| {
                    let (r, a) = (if i % 2 == 0 { 7.0 } else { 3.0 }, -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0);
                    star.center() + Vec2::new(r * a.cos(), r * a.sin())
                })
                .collect();
            if fav {
                ui.painter().add(egui::Shape::convex_polygon(pts.clone(), col.gamma_multiply(0.35), Stroke::new(1.4, col)));
            } else {
                ui.painter().add(egui::Shape::closed_line(pts, Stroke::new(1.4, col)));
            }
            if sresp.on_hover_text(t("me.colors_fav")).clicked() {
                match favorites.iter().position(|c| c == code) {
                    Some(i) => {
                        favorites.remove(i);
                    }
                    None => favorites.push(*code),
                }
                *changed = true;
            } else if swap_clicked {
            } else if resp.on_hover_text(format!("{name} ({code})")).clicked() {
                match replacing.take() {
                    Some(from) if from != *code => actions.push(Action::ReplaceColor(from, *code, in_selection)),
                    Some(_) => {}
                    None => actions.push(Action::SetColor(*code)),
                }
            }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view<'a>(state: &'a mut PaletteState, favorites: &'a mut Vec<i32>, colors: &'a [(i32, String, u32)], counts: &'a [(i32, usize)]) -> PaletteView<'a> {
        PaletteView { colors, kinds: Box::leak(Box::default()), counts, counts_sel: &[], shown: 4, elements: None, has_selection: true, part: None, can_fix: false, recent: &[15, 0], favorites, state }
    }

    fn colors() -> Vec<(i32, String, u32)> {
        vec![(0, "Black".into(), 0), (4, "Red".into(), 1), (15, "White".into(), 2), (1, "Blue".into(), 3)]
    }

    #[test]
    fn the_model_tab_is_sorted_by_frequency_and_shows_the_selected_colour_even_unused() {
        let (mut st, mut fav, cs) = (PaletteState::default(), vec![], colors());
        let counts = [(15, 9), (0, 40), (4, 2)];
        let rows = listing(&view(&mut st, &mut fav, &cs, &counts));
        assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), vec![0, 15, 4], "black (40), white (9), red (2)");
    }

    #[test]
    fn the_selection_colours_come_first_with_their_own_counts() {
        let (mut st, mut fav, cs) = (PaletteState::default(), vec![], colors());
        let counts = [(15, 9), (0, 40), (4, 2)];
        let mut v = view(&mut st, &mut fav, &cs, &counts);
        let sel = [(4, 1), (15, 1)];
        v.counts_sel = &sel;
        let (rows, split) = listing_split(&v);
        assert_eq!(split, 2);
        assert_eq!(rows.iter().map(|r| (r.0, r.3)).collect::<Vec<_>>(), vec![(4, 1), (15, 1), (0, 40)], "selection first (own counts), then the rest of the model");
    }

    #[test]
    fn search_matches_a_name_or_a_code_and_the_official_tab_lists_everything() {
        let (mut st, mut fav, cs) = (PaletteState::default(), vec![], colors());
        st.tab = Tab::Official;
        st.search = "blu".into();
        assert_eq!(listing(&view(&mut st, &mut fav, &cs, &[])).len(), 1);
        st.search = "15".into();
        assert_eq!(listing(&view(&mut st, &mut fav, &cs, &[])).iter().map(|r| r.0).collect::<Vec<_>>(), vec![15]);
        st.search.clear();
        st.sort = Sort::Code;
        assert_eq!(listing(&view(&mut st, &mut fav, &cs, &[])).iter().map(|r| r.0).collect::<Vec<_>>(), vec![0, 1, 4, 15]);
    }

    #[test]
    fn hue_sort_puts_greys_first_then_the_colour_wheel() {
        let (mut st, mut fav, _) = (PaletteState::default(), vec![], ());
        let cs = vec![(1, "Blue".to_string(), 0x0000FF), (2, "Red".into(), 0xFF0000), (3, "White".into(), 0xFFFFFF), (4, "Black".into(), 0x000000), (5, "Green".into(), 0x00FF00)];
        st.tab = Tab::Official;
        st.sort = Sort::Hue;
        let codes: Vec<i32> = listing(&view(&mut st, &mut fav, &cs, &[])).iter().map(|r| r.0).collect();
        assert_eq!(codes, vec![4, 3, 2, 5, 1]);
    }

    #[test]
    fn tiles_follow_the_width_and_never_overflow() {
        for w in (1..=600).step_by(3) {
            let n = tiles_per_line(w as f32, 4.0, 34.0);
            let side = (w as f32 - 4.0 * (n as f32 - 1.0)) / n as f32;
            assert!(n >= 1 && (side >= 1.0 || n == 1), "width {w}: {n} tiles of {side}");
            assert!((side - 34.0).abs() <= 34.0 || n == 1, "width {w}: {n} tiles of {side}");
        }
        assert_eq!(tiles_per_line(40.0, 4.0, 94.0), 1, "a very narrow panel holds one tile");
        assert_eq!(tiles_per_line(260.0, 4.0, 94.0), 3);
        assert_eq!(tiles_per_line(200.0, 4.0, 94.0), 2, "large tiles go down to two a line");
        assert_eq!(tiles_per_line(120.0, 4.0, 94.0), 1, "and to one");
    }

    #[test]
    fn piece_in_the_search_limits_every_tab_to_the_colours_of_that_part() {
        let (mut st, mut fav, cs) = (PaletteState::default(), vec![], colors());
        let elements = tessera_core::ElementColors::parse("element_id,part_num,color_id,design_id\n1,3001,4,\n2,3001,15,\n");
        st.tab = Tab::Official;
        st.search = "piece:3001.dat".into();
        let mut v = view(&mut st, &mut fav, &cs, &[]);
        v.elements = Some(&elements);
        let mut codes: Vec<i32> = listing(&v).iter().map(|r| r.0).collect();
        codes.sort();
        assert_eq!(codes, vec![4, 15]);
        v.state.search = "piece:3001 white".into();
        assert_eq!(listing(&v).iter().map(|r| r.0).collect::<Vec<_>>(), vec![15], "words still match the name");
        v.state.search = "piece:9999".into();
        assert_eq!(listing(&v).len(), 4, "a part the data does not know filters nothing");
        assert_eq!(parse_search("PIECE:3001 rouge"), (vec!["rouge".to_string()], Some("3001".to_string())));
    }

    #[test]
    fn recent_keeps_its_order_and_favourites_come_from_the_list() {
        let (mut st, mut fav, cs) = (PaletteState::default(), vec![1], colors());
        st.tab = Tab::Recent;
        assert_eq!(listing(&view(&mut st, &mut fav, &cs, &[])).iter().map(|r| r.0).collect::<Vec<_>>(), vec![15, 0]);
        st.tab = Tab::Favorites;
        assert_eq!(listing(&view(&mut st, &mut fav, &cs, &[])).iter().map(|r| r.0).collect::<Vec<_>>(), vec![1]);
    }
}
