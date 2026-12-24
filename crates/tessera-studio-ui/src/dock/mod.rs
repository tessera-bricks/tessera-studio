//! Movable panels with three states:
//!
//! - **Rail**: an icon in a rail along the left or right edge; clicking it opens the panel as a
//!   floating card attached to the icon (one at a time per rail).
//! - **Dock**: a collapsible card in a column next to the rail.
//! - **Float**: a free card, no icon; shown and hidden from the *View > Panels* menu.
//!
//! Cards *and* rail icons are dragged. While dragging, the rail strip and the dock column of each
//! side light up: dropped on a dock column the panel becomes a card, dropped on a rail strip it
//! becomes an icon (a bar shows where it will go among the others), dropped elsewhere it floats.
//! Clicking a card's title folds it. The panel contents are drawn by the caller through one closure
//! that is given the panel's id.

use crate::i18n::t;
use crate::rail::{draw_icon, Icon, TAB_SIZE};

mod geometry;
mod store;
mod style;

pub use geometry::{attached_pos, drop_target, drop_zone, insertion_y, snap_to_edges, target_rect, zone_rect, CHIP_CLEARANCE, CREATE_H, DOCK_W, MAGNET, RAIL_W};
pub(crate) use style::CardStyle;

/// How narrow and how wide a card (floating, attached or in a column) may be made by dragging its edge.
pub const CARD_MIN_W: f32 = 150.0;
pub const CARD_MAX_W: f32 = 640.0;
/// How low a card whose height can be dragged may be made.
pub const CARD_MIN_H: f32 = 160.0;
/// The panels that hold a long list: their bottom edge is dragged to set their height.
const TALL: [&str; 2] = ["palette", "parts"];

fn body_bottom_id() -> egui::Id {
    egui::Id::NULL.with("dock_body_bottom")
}

/// Where the card being drawn ends, when the user gave it a height: a list in it goes down to there.
pub fn body_bottom(ui: &egui::Ui) -> Option<f32> {
    ui.data(|d| d.get_temp(body_bottom_id()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// An icon in the rail of that side; the panel opens attached to it.
    Rail(Side),
    /// A collapsible card in the column of that side.
    Dock(Side),
    /// Free: top-left corner in window points.
    Float([f32; 2]),
}

#[derive(Debug, Clone)]
pub struct Item {
    pub id: &'static str,
    pub icon: Icon,
    /// Translation key of the title and of the icon's tooltip.
    pub title: &'static str,
    pub place: Place,
    /// Shown (a rail panel: its popover is open).
    pub open: bool,
    /// Only the title bar is shown.
    pub folded: bool,
    /// Width of a floating or attached card.
    pub width: f32,
    /// Height of the body, once the user dragged it (0: as high as what is in it).
    pub height: f32,
    /// Only a switch: its icon and its entry in *View > Panels* show or hide something the caller
    /// draws itself (the timeline along the bottom), there is no card.
    pub toggle: bool,
    /// A panel that only exists when there is something to say: the number on its icon, none when zero.
    pub badge: Option<usize>,
}

impl Item {
    pub fn new(id: &'static str, icon: Icon, title: &'static str, place: Place, open: bool) -> Item {
        Item { id, icon, title, place, open, folded: false, width: 320.0, height: 0.0, toggle: false, badge: None }
    }

    /// Nothing to show: no icon, no card, no menu entry.
    pub fn hidden(&self) -> bool {
        self.badge == Some(0)
    }

    /// A panel that is only a switch (see [`Item::toggle`]).
    pub fn switch(id: &'static str, icon: Icon, title: &'static str, place: Place, open: bool) -> Item {
        Item { toggle: true, ..Item::new(id, icon, title, place, open) }
    }
}

/// What the buttons at the right of a title band take (dock, fold, close and their gaps).
/// The height of the row of tabs under a title band.
const TAB_ROW_H: f32 = 32.0;

/// The icon of a title-band tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabIcon {
    Cube,
    Palette,
    List,
    Recent,
    Favorites,
    Stock,
}

/// A tab in a title band: its icon, and the key of its label (the label shows on the active tab, and in the tooltip).
#[derive(Debug, Clone, Copy)]
pub struct HeaderTab {
    pub icon: TabIcon,
    pub key: &'static str,
}

fn draw_tab_icon(p: &egui::Painter, c: egui::Pos2, icon: TabIcon, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.4, color);
    let v = |x: f32, y: f32| c + egui::vec2(x, y);
    match icon {
        TabIcon::Cube => {
            let hex = [v(0.0, -7.0), v(6.0, -3.5), v(6.0, 3.5), v(0.0, 7.0), v(-6.0, 3.5), v(-6.0, -3.5)];
            p.add(egui::Shape::closed_line(hex.to_vec(), stroke));
            p.add(egui::Shape::line(vec![v(-6.0, -3.5), v(0.0, 0.0), v(6.0, -3.5)], stroke));
            p.line_segment([v(0.0, 0.0), v(0.0, 7.0)], stroke);
        }
        TabIcon::Palette => {
            p.circle_stroke(c, 7.0, stroke);
            for (x, y) in [(-3.0, -2.0), (1.0, -4.0), (4.0, 0.0)] {
                p.circle_filled(v(x, y), 1.4, color);
            }
        }
        TabIcon::List => {
            for y in [-4.5, 0.0, 4.5] {
                p.line_segment([v(-6.0, y), v(6.0, y)], stroke);
            }
        }
        TabIcon::Recent => {
            p.circle_stroke(c, 6.0, stroke);
            p.line_segment([v(0.0, -3.0), v(0.0, 0.0)], stroke);
            p.line_segment([v(0.0, 0.0), v(3.0, 2.0)], stroke);
        }
        TabIcon::Favorites => {
            let pts: Vec<egui::Pos2> = (0..10).map(|i| {
                let (r, a) = (if i % 2 == 0 { 7.0 } else { 3.0 }, -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0);
                v(r * a.cos(), r * a.sin())
            }).collect();
            p.add(egui::Shape::closed_line(pts, stroke));
        }
        TabIcon::Stock => {
            p.rect_stroke(egui::Rect::from_center_size(c, egui::vec2(12.0, 10.0)), 2.0, stroke, egui::StrokeKind::Inside);
            p.line_segment([v(-6.0, -1.0), v(6.0, -1.0)], egui::Stroke::new(1.3, color));
        }
    }
}

/// The column icon: a frame with a band along its left side, outlined to dock into a column, filled to fold back into an icon.
fn draw_dock_icon(p: &egui::Painter, c: egui::Pos2, color: egui::Color32, filled: bool) {
    let frame = egui::Rect::from_center_size(c, egui::vec2(13.0, 10.5));
    p.rect_stroke(frame, 2.0, egui::Stroke::new(1.4, color), egui::StrokeKind::Inside);
    let band = egui::Rect::from_min_size(frame.min, egui::vec2(4.5, frame.height()));
    if filled {
        p.rect_filled(band, 2.0, color);
    } else {
        p.rect_stroke(band, 2.0, egui::Stroke::new(1.4, color), egui::StrokeKind::Inside);
    }
}

/// Two columns of three dots, the handle of a whole rail or column.
fn draw_grip(p: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
    for i in -1..=1 {
        for j in [-1.0f32, 1.0] {
            p.circle_filled(c + egui::vec2(i as f32 * 5.0, j * 2.5), 1.3, color);
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    k: usize,
    off: [f32; 2],
    icon: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Dock {
    pub items: Vec<Item>,
    /// The panel being dragged, where it was grabbed (offset from its top-left), and whether it is
    /// an icon (otherwise a card).
    drag: Option<Drag>,
    /// Where each rail icon and docked card was drawn this frame, to find the drop position.
    rects: Vec<(usize, egui::Rect)>,
    /// The layout *Reset* returns to (the initial one until the user sets another).
    default: Vec<Item>,
    /// Named layouts saved by the user.
    pub profiles: Vec<(String, Vec<Item>)>,
    /// The name typed for the next profile to save.
    profile_name: String,
    /// The card with the yellow border: the last one clicked or dragged.
    active: Option<&'static str>,
    /// (open, folded) of each panel at the end of the last frame.
    seen: Vec<(bool, bool)>,
    /// The layout the code ships with: the fallback for panels a stored layout does not know.
    factory: Vec<Item>,
    /// Where the layouts are kept between runs, and what that file held at the last write.
    store: Option<std::path::PathBuf>,
    saved: String,
    /// The full height each floating card had the last time it was drawn.
    natural: std::collections::HashMap<&'static str, f32>,
    /// A card asked to change between rail and column (its header button): applied at the end of the frame.
    retarget: Option<(usize, Place)>,
    /// The rail's *dock all* button: every panel of that rail goes into the column of its side.
    dock_all: Option<Side>,
    /// The tabs a panel shows in its title band (set by the caller before `show`) and the one it has active.
    header_tabs: std::collections::HashMap<&'static str, (Vec<HeaderTab>, usize)>,
    /// A tab of a title band was clicked this frame: the panel and the tab's index.
    tab_clicked: Option<(&'static str, usize)>,
    /// A whole rail (`true`) or a whole column (`false`) grabbed by its handle, with the side it came from.
    group_drag: Option<(bool, Side)>,
}

impl Dock {
    pub fn new(items: Vec<Item>) -> Dock {
        Dock { default: items.clone(), factory: items.clone(), items, drag: None, rects: vec![], profiles: vec![], profile_name: String::new(), active: None, seen: vec![], store: None, saved: String::new(), natural: Default::default(), retarget: None, dock_all: None, header_tabs: Default::default(), tab_clicked: None, group_drag: None }
    }

    /// This arrangement, written as in the layout files, becomes the one shown and the one \"reset\" goes back to.
    pub fn with_default(mut self, text: &str) -> Dock {
        let items = store::decode_items(text, &self.factory);
        self.items = items.clone();
        self.default = items;
        self
    }

    /// Is panel `id` shown (or, for a switch, on)?
    pub fn is_open(&self, id: &str) -> bool {
        self.items.iter().any(|i| i.id == id && i.open)
    }

    pub fn item_mut(&mut self, id: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    /// Opens panel `id` (in the rail it closes the other panels of that rail).
    pub fn open(&mut self, id: &str) {
        let Some(k) = self.items.iter().position(|i| i.id == id) else { return };
        self.set_open(k, true);
    }

    fn set_open(&mut self, k: usize, open: bool) {
        // a rail shows one card at a time; a switch is not a card and neither closes nor is closed
        if open && !self.items[k].toggle {
            if let Place::Rail(side) = self.items[k].place {
                for (j, i) in self.items.iter_mut().enumerate() {
                    if j != k && i.place == Place::Rail(side) && !i.toggle {
                        i.open = false;
                    }
                }
            }
        }
        self.items[k].open = open;
        self.items[k].folded = false;
        if open {
            self.active = Some(self.items[k].id);
        }
    }

    /// Changes the state of panel `k`.
    #[cfg(test)]
    fn set_place(&mut self, k: usize, place: Place) {
        self.items[k].place = place;
        let open = self.items[k].open;
        self.set_open(k, open);
    }

    /// Moves item `k` into a rail or a dock, before the first entry of that group that lies below
    /// `y` (at the end if none). A new icon starts closed, a new card open.
    fn move_item(&mut self, k: usize, place: Place, y: f32) {
        let before = self.rects.iter().filter(|(i, r)| *i != k && self.items[*i].place == place && r.center().y > y).map(|(i, _)| *i).next();
        let mut item = self.items.remove(k);
        item.place = place;
        item.open = !matches!(place, Place::Rail(_));
        item.folded = false;
        let at = match before {
            Some(b) if b > k => b - 1,
            Some(b) => b,
            None => self.items.len(),
        };
        self.items.insert(at, item);
    }

    /// The *View > Panels* entries: one checkbox per panel.
    pub fn menu(&mut self, ui: &mut egui::Ui) {
        for k in (0..self.items.len()).filter(|&k| !self.items[k].hidden()).collect::<Vec<_>>() {
            let mut on = self.items[k].open;
            if ui.checkbox(&mut on, t(self.items[k].title)).changed() {
                self.set_open(k, on);
            }
        }
    }

    /// The row of tabs of panel `id`: the active tab is a pill with its icon and its label that takes the free width, the others
    /// are icons (the label is in the tooltip).
    fn tab_row(&mut self, ui: &mut egui::Ui, st: &CardStyle, id: &'static str, tabs: &[HeaderTab], active: usize) {
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, TAB_ROW_H), egui::Sense::hover());
        ui.painter().rect_filled(rect, 7.0, ui.visuals().extreme_bg_color);
        let (small, gap) = (30.0, 2.0);
        let n = tabs.len().max(1) as f32;
        let big = (width - 4.0 - (n - 1.0) * (small + gap)).max(small);
        let mut x = rect.left() + 2.0;
        for (k, tab) in tabs.iter().enumerate() {
            let on = k == active;
            let r = egui::Rect::from_min_size(egui::pos2(x, rect.top() + 2.0), egui::vec2(if on { big } else { small }, TAB_ROW_H - 4.0));
            x += r.width() + gap;
            let resp = ui.interact(r, egui::Id::NULL.with(("dock_tab", id, k)), egui::Sense::click());
            let label = t(tab.key);
            if on {
                ui.painter().rect_filled(r, 5.0, st.active);
                draw_tab_icon(ui.painter(), egui::pos2(r.left() + 15.0, r.center().y), tab.icon, crate::widgets::ON_ACCENT);
                ui.painter().text(egui::pos2(r.left() + 30.0, r.center().y), egui::Align2::LEFT_CENTER, &label, egui::FontId::proportional(12.0), crate::widgets::ON_ACCENT);
            } else {
                if resp.hovered() {
                    ui.painter().rect_filled(r, 5.0, st.header);
                }
                draw_tab_icon(ui.painter(), r.center(), tab.icon, if resp.hovered() { st.title } else { st.icon });
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label).clicked() && !on {
                self.tab_clicked = Some((id, k));
                self.active = Some(id);
            }
        }
    }

    /// Shows `tabs` in a row under the title band of panel `id`, `active` being the selected one.
    pub fn set_header_tabs(&mut self, id: &'static str, tabs: &[HeaderTab], active: usize) {
        self.header_tabs.insert(id, (tabs.to_vec(), active));
    }

    /// The tab clicked in the title band of panel `id` since the last call.
    pub fn take_tab_click(&mut self, id: &str) -> Option<usize> {
        match self.tab_clicked {
            Some((i, n)) if i == id => {
                self.tab_clicked = None;
                Some(n)
            }
            _ => None,
        }
    }

    /// A rail card goes into the column of its side (created if there is none, else the card is added
    /// at the end); a docked card goes back to being an icon of that side's rail.
    fn retarget(&mut self, k: usize, place: Place) {
        match place {
            Place::Dock(_) => {
                let mut item = self.items.remove(k);
                item.place = place;
                item.open = true;
                item.folded = false;
                self.active = Some(item.id);
                self.items.push(item);
            }
            Place::Rail(_) => {
                self.items[k].place = place;
                self.items[k].open = false;
                self.items[k].folded = false;
            }
            Place::Float(_) => {}
        }
    }

    /// Every panel of the rail of `side` goes into the column of that side (switches stay icons).
    fn dock_all_of(&mut self, side: Side) {
        for i in self.items.iter_mut().filter(|i| i.place == Place::Rail(side) && !i.toggle) {
            i.place = Place::Dock(side);
            i.open = true;
            i.folded = false;
        }
    }

    /// Every icon of a rail, or every card of a column, goes to the other side (the handle at the top of each).
    fn move_group(&mut self, rail: bool, from: Side) {
        let to = if from == Side::Left { Side::Right } else { Side::Left };
        let (src, dst) = if rail { (Place::Rail(from), Place::Rail(to)) } else { (Place::Dock(from), Place::Dock(to)) };
        for i in self.items.iter_mut().filter(|i| i.place == src) {
            i.place = dst;
        }
    }

    /// Every panel of the dock column of `side` folds into the rail of that side (the column's `›`).
    fn collapse_column(&mut self, side: Side) {
        for i in self.items.iter_mut().filter(|i| i.place == Place::Dock(side)) {
            i.place = Place::Rail(side);
            i.open = false;
            i.folded = false;
        }
    }

    /// Puts the panels back where `layout` had them.
    fn apply_layout(&mut self, layout: Vec<Item>) {
        let badges: Vec<(&str, Option<usize>)> = self.items.iter().map(|i| (i.id, i.badge)).collect();
        self.items = layout;
        for item in &mut self.items {
            if let Some((_, badge)) = badges.iter().find(|(id, _)| *id == item.id) {
                item.badge = *badge;
            }
        }
        self.drag = None;
    }

    /// Saves the current layout under `name` (replacing a profile of that name).
    pub fn save_profile(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let layout = self.items.clone();
        match self.profiles.iter_mut().find(|(n, _)| n == name) {
            Some((_, l)) => *l = layout,
            None => self.profiles.push((name.to_string(), layout)),
        }
    }

    /// The *View > Layout* entries: reset to / set the default, and the saved profiles. Clicking
    /// does not close the menu.
    pub fn layout_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button(t("menu.layout_reset")).clicked() {
            self.apply_layout(self.default.clone());
        }
        if ui.button(t("menu.layout_set_default")).clicked() {
            self.default = self.items.clone();
        }
        if !self.profiles.is_empty() {
            ui.separator();
            ui.label(t("menu.profiles"));
            let mut load = None;
            let mut delete = None;
            for (n, (name, _)) in self.profiles.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.button(name).clicked() {
                        load = Some(n);
                    }
                    if ui.small_button("x").on_hover_text(t("menu.profile_delete")).clicked() {
                        delete = Some(n);
                    }
                });
            }
            if let Some(n) = load {
                self.apply_layout(self.profiles[n].1.clone());
            }
            if let Some(n) = delete {
                self.profiles.remove(n);
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.profile_name).hint_text(t("menu.profile_name")).desired_width(110.0));
            if ui.button(t("menu.profile_save")).clicked() {
                let name = std::mem::take(&mut self.profile_name);
                self.save_profile(&name);
            }
        });
    }

    /// Says how many things the panel `id` has to report: at zero it disappears, else it shows the number.
    pub fn set_badge(&mut self, id: &str, count: usize) {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.badge = Some(count);
        }
    }

    /// Draws the rails, the dock columns, the attached and floating cards. `body(ui, id)` fills a card.
    pub fn show(&mut self, ui: &mut egui::Ui, mut body: impl FnMut(&mut egui::Ui, &str)) {
        crate::theme::apply(ui.ctx());
        let screen = ui.ctx().content_rect();
        // What is left under the menu bar (and above a status bar): the drop bands stay inside it.
        let avail = ui.available_rect_before_wrap();
        let area = egui::Rect::from_min_max(egui::pos2(screen.left(), avail.top()), egui::pos2(screen.right(), avail.bottom()));
        self.rects.clear();
        let mut grabbed: Option<Drag> = None;
        // Rails: one icon per rail panel, filled when its card is open.
        let mut anchors: Vec<(usize, Side, egui::Rect)> = vec![];
        let mut collapse: Option<Side> = None;
        for (side, name) in [(Side::Right, "dock_rail_right"), (Side::Left, "dock_rail_left")] {
            let idx: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].place == Place::Rail(side) && !self.items[i].hidden()).collect();
            if idx.is_empty() {
                continue;
            }
            let panel = if side == Side::Right { egui::Panel::right(name) } else { egui::Panel::left(name) };
            let mut clicked = None;
            let rail_frame = if ui.visuals().dark_mode { egui::Frame::NONE.fill(crate::tokens::bg::BAR).inner_margin(egui::Margin::symmetric(0, 4)) } else { egui::Frame::side_top_panel(ui.style()) };
            panel.resizable(false).exact_size(TAB_SIZE + 12.0).frame(rail_frame).show(ui, |ui| {
                ui.add_space(2.0);
                ui.vertical_centered(|ui| {
                    // the handle: drag it to move the whole rail to the other side
                    let (grip, gresp) = ui.allocate_exact_size(egui::vec2(TAB_SIZE, 14.0), egui::Sense::drag());
                    let gst = CardStyle::of(ui.visuals());
                    draw_grip(ui.painter(), grip.center(), if gresp.hovered() || gresp.dragged() { gst.active } else { gst.grip });
                    if gresp.on_hover_cursor(egui::CursorIcon::Grab).on_hover_text(t("dock.grip_rail")).drag_started() {
                        self.group_drag = Some((true, side));
                    }
                    // next to the handle: every button of this rail goes into the column
                    let (all, aresp) = ui.allocate_exact_size(egui::vec2(TAB_SIZE, 16.0), egui::Sense::click());
                    let acol = if aresp.hovered() { gst.active } else { gst.icon };
                    draw_dock_icon(ui.painter(), all.center(), acol, false);
                    if aresp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("dock.dock_all")).clicked() {
                        self.dock_all = Some(side);
                    }
                    ui.add_space(2.0);
                    for &k in &idx {
                        let item = &self.items[k];
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(TAB_SIZE, TAB_SIZE), egui::Sense::click_and_drag());
                        let st = CardStyle::of(ui.visuals());
                        // as in the mock-up: the open panel's icon has a yellow tint, outline and glyph
                        let (fill, color) = if item.open {
                            (st.active.gamma_multiply(0.14), st.active)
                        } else if resp.hovered() {
                            (st.header, st.title)
                        } else {
                            (egui::Color32::TRANSPARENT, st.icon)
                        };
                        ui.painter().rect_filled(rect, 8.0, fill);
                        if item.open {
                            ui.painter().rect_stroke(rect, 8.0, egui::Stroke::new(1.0, st.active), egui::StrokeKind::Inside);
                        }
                        draw_icon(ui.painter(), rect.shrink((TAB_SIZE - 18.0) / 2.0), item.icon, color);
                        if let Some(n) = item.badge {
                            let at = rect.right_top() + egui::vec2(-5.0, 6.0);
                            ui.painter().circle_filled(at, 7.0, egui::Color32::from_rgb(0xFF, 0x6B, 0x6B));
                            ui.painter().text(at, egui::Align2::CENTER_CENTER, n.min(99).to_string(), egui::FontId::proportional(9.0), egui::Color32::BLACK);
                        }
                        anchors.push((k, side, rect));
                        self.rects.push((k, rect));
                        if resp.drag_started() {
                            let p = resp.interact_pointer_pos().unwrap_or(rect.min);
                            grabbed = Some(Drag { k, off: [p.x - rect.min.x, p.y - rect.min.y], icon: true });
                        }
                        if resp.on_hover_text(t(item.title)).clicked() {
                            clicked = Some(k);
                        }
                        ui.add_space(4.0);
                    }
                });
            });
            if let Some(k) = clicked {
                let on = !self.items[k].open;
                self.set_open(k, on);
            }
        }

        // Dock columns.
        for (side, name) in [(Side::Right, "dock_right"), (Side::Left, "dock_left")] {
            let idx: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].place == Place::Dock(side) && self.items[i].open && !self.items[i].toggle && !self.items[i].hidden()).collect();
            if idx.is_empty() {
                continue;
            }
            let panel = if side == Side::Right { egui::Panel::right(name) } else { egui::Panel::left(name) };
            let dark = ui.visuals().dark_mode;
            let mut frame = egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::same(8));
            if dark {
                frame = frame.fill(crate::tokens::bg::BAR);
            }
            panel.size_range(CARD_MIN_W..=CARD_MAX_W).default_size(DOCK_W).frame(frame).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                let st = CardStyle::of(ui.visuals());
                ui.horizontal(|ui| {
                    // the title is the handle: drag it to move the whole column to the other side
                    let (grip, gresp) = ui.allocate_exact_size(egui::vec2(18.0, 20.0), egui::Sense::drag());
                    draw_grip(ui.painter(), grip.center(), if gresp.hovered() || gresp.dragged() { st.active } else { st.grip });
                    if gresp.on_hover_cursor(egui::CursorIcon::Grab).on_hover_text(t("dock.grip_column")).drag_started() {
                        self.group_drag = Some((false, side));
                    }
                    ui.add(egui::Label::new(egui::RichText::new(t("menu.panels").to_uppercase()).size(10.0).strong().color(st.grip)).selectable(false));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(26.0, 20.0), egui::Sense::click());
                        ui.painter().rect_filled(rect, 5.0, if resp.hovered() { st.border } else { st.header });
                        draw_dock_icon(ui.painter(), rect.center(), if resp.hovered() { st.active } else { st.title }, true);
                        if resp.on_hover_text(t("dock.collapse")).clicked() {
                            collapse = Some(side);
                        }
                    });
                });
                // `auto_shrink` off: a scroll area that shrinks to its content lets a row that is too wide widen the column for good
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    for &i in &idx {
                        let r = self.card(ui, i, &mut body, &mut grabbed, None);
                        self.rects.push((i, r));
                    }
                });
            });
        }

        // Cards that float: attached to their icon, or free.
        let floating: Vec<usize> = (0..self.items.len())
            .filter(|&i| self.items[i].open && !self.items[i].toggle && !self.items[i].hidden() && matches!(self.items[i].place, Place::Rail(_) | Place::Float(_)))
            .collect();
        // cards stop above what sits along the bottom: status bar, playback bar, timeline
        for i in floating {
            // the start screen is over the whole window: no card of the document stays above it
            if crate::start::showing() {
                break;
            }
            let width = self.items[i].width;
            let (pos, max_h) = match self.items[i].place {
                Place::Float(p) => {
                    let p = if self.drag.is_some_and(|d| d.k == i) { p } else { snap_to_edges(p, [width, 200.0], screen) };
                    self.items[i].place = Place::Float(p);
                    (p, (area.bottom() - p[1] - 8.0).max(120.0))
                }
                Place::Rail(side) => {
                    let Some((_, _, icon)) = anchors.iter().find(|(k, _, _)| *k == i) else { continue };
                    let mut p = attached_pos(side, *icon, width);
                    // the View chip sits in the top-left corner of the 3D area: a card from the left rail opens under it
                    if side == Side::Left {
                        p[1] = p[1].max(area.top() + CHIP_CLEARANCE);
                    }
                    (p, (area.bottom() - p[1] - 8.0).max(120.0))
                }
                Place::Dock(_) => continue,
            };
            egui::Area::new(egui::Id::NULL.with(("dock_card", self.items[i].id))).order(egui::Order::Foreground).fixed_pos(egui::pos2(pos[0], pos[1])).show(ui.ctx(), |ui| {
                ui.set_width(width);
                // Only the body scrolls (see `card`): the title band stays where it is.
                self.card(ui, i, &mut body, &mut grabbed, Some(max_h));
            });
        }

        if let Some(side) = collapse {
            self.collapse_column(side);
        }
        if let Some(side) = self.dock_all.take() {
            self.dock_all_of(side);
        }
        if let Some((k, place)) = self.retarget.take() {
            self.retarget(k, place);
        }
        if let Some(g) = grabbed {
            self.drag = Some(g);
        }
        self.drive_group_drag(ui, screen);
        self.drive_drag(ui, area);
        if self.drag.is_none() {
            self.write_store();
        }
        // A scroll area sizes itself from its content of the *previous* frame: after a panel opens
        // or unfolds, draw once more so the card gets its real height instead of the folded one.
        let now: Vec<(bool, bool)> = self.items.iter().map(|i| (i.open, i.folded)).collect();
        if now != self.seen {
            self.seen = now;
            ui.request_repaint();
        }
    }

    /// One card, as in the mock-up: a rounded frame with a darker title band (grip, title, a `–`/`+`
    /// that shows the fold state, `×`), the body below unless folded. The title is clicked to fold
    /// and dragged to move. The active card has a yellow border, a free-floating one a blue border
    /// and a shadow.
    fn card(&mut self, ui: &mut egui::Ui, i: usize, body: &mut impl FnMut(&mut egui::Ui, &str), grabbed: &mut Option<Drag>, max_h: Option<f32>) -> egui::Rect {
        let id = self.items[i].id;
        let st = CardStyle::of(ui.visuals());
        let floating = matches!(self.items[i].place, Place::Float(_));
        let stroke = if self.active == Some(id) {
            st.active
        } else if floating {
            st.float
        } else {
            st.border
        };
        let folded = self.items[i].folded;
        let radius = 10u8;
        let band_radius = if folded { egui::CornerRadius::same(radius) } else { egui::CornerRadius { nw: radius, ne: radius, sw: 0, se: 0 } };
        let mut frame = egui::Frame::NONE.fill(st.card).stroke(egui::Stroke::new(1.0, stroke)).corner_radius(radius);
        if floating {
            frame = frame.shadow(egui::epaint::Shadow { offset: [0, 10], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(150) });
        }
        let r = frame.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.set_width(ui.available_width());
            let header = egui::Frame::NONE.fill(st.header).corner_radius(band_radius).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let title = ui
                        .add(egui::Label::new(egui::RichText::new(t(self.items[i].title)).strong().size(12.0).color(st.title)).selectable(false).sense(egui::Sense::click_and_drag()))
                        .on_hover_cursor(egui::CursorIcon::Grab);
                    if title.drag_started() {
                        let p = title.interact_pointer_pos().unwrap_or(title.rect.min);
                        let top_left = ui.min_rect().min;
                        *grabbed = Some(Drag { k: i, off: [p.x - top_left.x, p.y - top_left.y], icon: false });
                    }
                    if title.clicked() {
                        self.items[i].folded = !self.items[i].folded;
                    }
                    if title.clicked() || title.drag_started() {
                        self.active = Some(id);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // the cross is drawn like the `–` (same box, same centre) so the two buttons line up
                        let (crect, close) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                        let (cc, cstroke) = (crect.center(), egui::Stroke::new(1.6, if close.hovered() { st.title } else { st.icon }));
                        ui.painter().line_segment([cc + egui::vec2(-4.5, -4.5), cc + egui::vec2(4.5, 4.5)], cstroke);
                        ui.painter().line_segment([cc + egui::vec2(-4.5, 4.5), cc + egui::vec2(4.5, -4.5)], cstroke);
                        if close.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.set_open(i, false);
                        }
                        // rail ⇄ column: the box with a side band (filled in a column: back to an icon)
                        if let Some((to, tip, filled)) = match self.items[i].place {
                            Place::Rail(side) => Some((Place::Dock(side), "dock.expand", false)),
                            Place::Dock(side) => Some((Place::Rail(side), "dock.collapse_card", true)),
                            Place::Float(_) => None,
                        } {
                            let (drect, dock) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                            let col = if dock.hovered() || filled { st.active } else { st.icon };
                            draw_dock_icon(ui.painter(), drect.center(), col, filled);
                            if dock.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t(tip)).clicked() {
                                self.retarget = Some((i, to));
                            }
                        }
                        // as in the mock-up: `–` folds the box, `+` unfolds it (a click on the title does the same)
                        let (rect, fold) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                        let (c, stroke) = (rect.center(), egui::Stroke::new(1.6, if fold.hovered() { st.title } else { st.icon }));
                        ui.painter().line_segment([c + egui::vec2(-4.5, 0.0), c + egui::vec2(4.5, 0.0)], stroke);
                        if folded {
                            ui.painter().line_segment([c + egui::vec2(0.0, -4.5), c + egui::vec2(0.0, 4.5)], stroke);
                        }
                        if fold.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.items[i].folded = !self.items[i].folded;
                            self.active = Some(id);
                        }
                    });
                });
            });
            if !folded {
                egui::Frame::NONE.inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 8.0;
                    // tabs under the title band, as in the mock-up: the active one takes the free width, the others are icons
                    let tabs_h = match self.header_tabs.get(id).cloned() {
                        Some((tabs, active)) => {
                            self.tab_row(ui, &st, id, &tabs, active);
                            TAB_ROW_H + 8.0
                        }
                        None => 0.0,
                    };
                    let set = self.items[i].height;
                    if set > 0.0 {
                        let room = max_h.map_or(set, |max| set.min((max - header.response.rect.height() - tabs_h - 20.0).max(60.0)));
                        egui::ScrollArea::vertical().id_salt(("dock_body", id)).max_height(room).min_scrolled_height(room).auto_shrink([false, false]).show(ui, |ui| {
                            let bottom = ui.cursor().top() + room;
                            ui.data_mut(|d| d.insert_temp(body_bottom_id(), bottom));
                            within_width(ui, |ui| body(ui, id));
                            ui.data_mut(|d| d.remove::<f32>(body_bottom_id()));
                        });
                        return;
                    }
                    match max_h {
                        // a floating card: the body scrolls under the title band. The area takes the height the body had when it
                        // was last drawn in full, so an unfolded card is not left with the small height of the folded one; its
                        // widgets keep their ids (a section opened inside must not be closed by a change of structure).
                        Some(max) => {
                            let room = (max - header.response.rect.height() - tabs_h - 20.0).max(60.0);
                            let known = self.natural.get(id).copied().unwrap_or(0.0).min(room);
                            let out = egui::ScrollArea::vertical().id_salt(("dock_body", id)).max_height(room).min_scrolled_height(known).auto_shrink([false, true]).show(ui, |ui| within_width(ui, |ui| body(ui, id)));
                            self.natural.insert(id, out.content_size.y);
                        }
                        None => {
                            let top = ui.cursor().top();
                            within_width(ui, |ui| body(ui, id));
                            self.natural.insert(id, ui.cursor().top() - top);
                        }
                    }
                });
            }
        });
        let rect = r.response.rect;
        if crate::tutorial::anchors::playing() {
            crate::tutorial::anchor(ui.ctx(), &format!("panel.{id}"), rect);
        }
        if max_h.is_some() {
            self.width_grip(ui, i, rect, &st);
        }
        if !folded && TALL.contains(&id) {
            self.height_grip(ui, i, rect, &st);
        }
        rect
    }

    /// The edge of a floating or attached card that changes its width when dragged: the edge away from the rail it is attached
    /// to (the left one for a card on the right rail), the right one for a free card. The width is kept with the layout.
    fn width_grip(&mut self, ui: &mut egui::Ui, i: usize, card: egui::Rect, st: &CardStyle) {
        let on_left = self.items[i].place == Place::Rail(Side::Right);
        let x = if on_left { card.left() } else { card.right() };
        let grip = egui::Rect::from_min_max(egui::pos2(x - 4.0, card.top() + 10.0), egui::pos2(x + 4.0, card.bottom() - 10.0));
        let resp = ui.interact(grip, egui::Id::NULL.with(("dock_grip", self.items[i].id)), egui::Sense::drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            ui.painter().line_segment([egui::pos2(x, grip.top()), egui::pos2(x, grip.bottom())], egui::Stroke::new(2.0, st.active));
        }
        if resp.dragged() {
            let dx = if on_left { -resp.drag_delta().x } else { resp.drag_delta().x };
            self.items[i].width = (self.items[i].width + dx).clamp(CARD_MIN_W, CARD_MAX_W);
        }
    }

    /// The bottom edge of a card with a long list: dragged, it sets the height; a double click
    /// gives it back to what is in it.
    fn height_grip(&mut self, ui: &mut egui::Ui, i: usize, card: egui::Rect, st: &CardStyle) {
        let y = card.bottom();
        let grip = egui::Rect::from_min_max(egui::pos2(card.left() + 10.0, y - 4.0), egui::pos2(card.right() - 10.0, y + 4.0));
        let id = self.items[i].id;
        let resp = ui.interact(grip, egui::Id::NULL.with(("dock_height", id)), egui::Sense::click_and_drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            ui.painter().line_segment([egui::pos2(grip.left(), y), egui::pos2(grip.right(), y)], egui::Stroke::new(2.0, st.active));
        }
        if resp.double_clicked() {
            self.items[i].height = 0.0;
        } else if resp.dragged() {
            let now = match self.items[i].height {
                h if h > 0.0 => h,
                _ => self.natural.get(id).copied().unwrap_or(CARD_MIN_H),
            };
            self.items[i].height = (now + resp.drag_delta().y).max(CARD_MIN_H);
        }
    }

    /// A rail or a column grabbed by its handle: the strip of the other side lights up, and it goes there on release.
    fn drive_group_drag(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let Some((rail, from)) = self.group_drag else { return };
        let (pos, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
        let Some(p) = pos else {
            self.group_drag = None;
            return;
        };
        let to = if p.x < screen.center().x { Side::Left } else { Side::Right };
        if down {
            let width = if rail { RAIL_W } else { DOCK_W };
            let x = if to == Side::Left { screen.left() } else { screen.right() - width };
            let r = egui::Rect::from_min_max(egui::pos2(x, screen.top()), egui::pos2(x + width, screen.bottom()));
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("dock_group_zone")));
            let accent = ui.visuals().selection.stroke.color;
            painter.rect_filled(r, 0.0, ui.visuals().selection.bg_fill.gamma_multiply(if to != from { 0.45 } else { 0.15 }));
            painter.rect_stroke(r.shrink(1.0), 4.0, egui::Stroke::new(2.0, accent), egui::StrokeKind::Inside);
            // what is carried: a ghost of the rail or column under the pointer, so the drag is seen
            let ghost = egui::Rect::from_min_size(egui::pos2(p.x - width / 2.0, screen.top() + 8.0), egui::vec2(width, (screen.height() - 16.0).min(if rail { 320.0 } else { 520.0 })));
            painter.rect_filled(ghost, 8.0, accent.gamma_multiply(0.18));
            painter.rect_stroke(ghost, 8.0, egui::Stroke::new(1.5, accent.gamma_multiply(0.9)), egui::StrokeKind::Inside);
            ui.request_repaint();
        } else {
            self.group_drag = None;
            if to != from {
                self.move_group(rail, from);
            }
        }
    }

    /// While something is dragged the rail strips and dock columns light up, with a bar where the
    /// panel would go. A dragged card floats under the pointer; a dragged icon leaves a ghost.
    fn drive_drag(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let Some(Drag { k, off, icon }) = self.drag else { return };
        let (pos, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
        let Some(p) = pos else {
            self.drag = None;
            return;
        };
        // a drop over the menu bar is a drop on nothing: the panel floats
        let open = [Side::Left, Side::Right].map(|side| self.items.iter().enumerate().any(|(i, it)| i != k && it.open && it.place == Place::Dock(side)));
        let zone = drop_target([p.x, p.y], screen, open).filter(|_| p.y >= screen.top() && p.y <= screen.bottom());
        if down {
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("dock_zone")));
            let sel = ui.visuals().selection.bg_fill;
            for place in [Place::Rail(Side::Left), Place::Dock(Side::Left), Place::Rail(Side::Right), Place::Dock(Side::Right)] {
                if let Some(r) = target_rect(place, screen, open) {
                    let on = zone == Some(place);
                    painter.rect_filled(r, 0.0, sel.gamma_multiply(if on { 0.35 } else { 0.12 }));
                }
            }
            if let Some(place) = zone {
                let group: Vec<egui::Rect> = self.rects.iter().filter(|(i, _)| *i != k && self.items[*i].place == place).map(|(_, r)| *r).collect();
                if let Some(band) = target_rect(place, screen, open) {
                    let y = insertion_y(&group, p.y, band.top() + 8.0);
                    painter.rect_filled(egui::Rect::from_min_size(egui::pos2(band.left() + 4.0, y - 2.0), egui::vec2(band.width() - 8.0, 4.0)), 2.0, ui.visuals().selection.stroke.color);
                }
            }
            if icon {
                let r = egui::Rect::from_min_size(egui::pos2(p.x - off[0], p.y - off[1]), egui::vec2(TAB_SIZE, TAB_SIZE));
                painter.rect_filled(r, 6.0, sel.gamma_multiply(0.8));
                draw_icon(&painter, r.shrink((TAB_SIZE - 18.0) / 2.0), self.items[k].icon, ui.visuals().selection.stroke.color);
            } else {
                // the card follows the pointer
                self.items[k].place = Place::Float([p.x - off[0], p.y - off[1]]);
                self.items[k].open = true;
            }
            ui.request_repaint();
        } else {
            self.drag = None;
            match zone {
                Some(place) => self.move_item(k, place, p.y),
                None => {
                    self.items[k].place = Place::Float([p.x - off[0], p.y - off[1]]);
                    self.items[k].open = true;
                }
            }
        }
    }
}

/// Draws `add` in the width the panel has, and takes no more: a row that does not fit (a text field of 280 points, a line of
/// numbers) is cut by the panel's edge instead of widening it. egui sizes a panel, a card and a vertical scroll area from what
/// their content takes, so one wide row would widen a column for good (and the next frame lay out for that width).
fn within_width<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut room = ui.available_rect_before_wrap();
    let width = room.width();
    room.max.y = room.max.y.max(room.min.y + 1.0);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(room).layout(*ui.layout()));
    let out = add(&mut child);
    ui.allocate_rect(egui::Rect::from_min_size(room.min, egui::vec2(width, child.min_rect().height())), egui::Sense::hover());
    out
}

/// The panels of the viewer / animation mode: all in the left rail, the model open.
/// The viewer's panels as the author arranges them (the profile `Anto`): the layout a new install starts with.
pub fn viewer_dock() -> Dock {
    viewer_factory().with_default(include_str!("anto_viewer.txt"))
}

pub(crate) fn viewer_factory() -> Dock {
    let r = Place::Rail(Side::Left);
    Dock::new(vec![
        Item::new("model", Icon::Model, "tab.model", r, true),
        Item { badge: Some(0), ..Item::new("problems", Icon::Problem, "issues.heading", r, false) },
        Item::new("steps", Icon::Steps, "tab.steps", r, false),
        Item::new("tree", Icon::Wall, "tab.tree", r, false),
        Item::new("parts", Icon::Parts, "tab.parts", r, false),
        Item::new("assembly", Icon::Solid, "tab.assembly", r, false),
        Item::new("setting", Icon::Setting, "tab.setting", r, false),
        Item::new("lights", Icon::Lights, "tab.lights", r, false),
        Item::new("cameras", Icon::Camera, "tab.cameras", r, false),
        Item::new("capture", Icon::Params, "shots.take", r, false),
        Item::new("composition", Icon::Compose, "tab.composition", r, false),
        Item::new("pois", Icon::Poi, "tab.pois", r, false),
        Item::switch("timeline", Icon::Timeline, "tab.timeline", r, false),
    ])
}

/// The panels of the model editor, those that serve to build: the tree and the steps in a left
/// column, the properties and the parts in a right one (the tools have their own bar). The scene
/// and animation panels belong to the viewer.
/// The model editor's panels as the author arranges them (the profile `Anto`).
pub fn edit_dock() -> Dock {
    edit_factory().with_default(include_str!("anto_edit.txt"))
}

fn edit_factory() -> Dock {
    let (left, right) = (Place::Dock(Side::Left), Place::Dock(Side::Right));
    Dock::new(vec![
        Item::new("tree", Icon::Model, "tab.tree", left, true),
        Item::new("steps", Icon::Steps, "tab.steps", left, true),
        Item::new("header", Icon::Tools, "tab.header", right, false),
        Item::new("model", Icon::Model, "tab.model", right, true),
        Item::new("properties", Icon::Params, "tab.properties", right, true),
        Item::new("palette", Icon::Palette, "tab.palette", right, true),
        Item::new("parts", Icon::Parts, "tab.parts", right, true),
        Item::new("history", Icon::History, "tab.history", Place::Rail(Side::Right), false),
    ])
}

/// The panels of the part editor: the tree and the text on the left; what is selected, the tools and the problems on the right.
pub fn part_dock() -> Dock {
    let (left, right) = (Place::Dock(Side::Left), Place::Dock(Side::Right));
    Dock::new(vec![
        Item::new("contents", Icon::Model, "tab.part_contents", left, true),
        Item::new("refimage", Icon::Model, "tab.part_ref", left, true),
        Item::new("text", Icon::Steps, "tab.part_text", left, true),
        Item::new("size", Icon::Parts, "tab.part_size", right, true),
        Item::new("props", Icon::Params, "tab.properties", right, true),
        Item::new("subfile", Icon::Parts, "tab.part_subfile", right, true),
        Item::new("ops", Icon::Tools, "tab.part_ops", right, true),
        Item::new("problems", Icon::Poi, "tab.part_problems", right, true),
        Item::new("primgen", Icon::Tools, "tab.part_primgen", right, false),
        Item::new("header", Icon::Setting, "tab.part_header", right, false),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0))
    }

    #[test]
    fn the_rail_strip_makes_an_icon_the_column_a_card_and_the_middle_floats() {
        let s = screen();
        assert_eq!(drop_zone([20.0, 300.0], s), Some(Place::Rail(Side::Left)));
        assert_eq!(drop_zone([200.0, 300.0], s), Some(Place::Dock(Side::Left)));
        assert_eq!(drop_zone([980.0, 300.0], s), Some(Place::Rail(Side::Right)));
        assert_eq!(drop_zone([800.0, 300.0], s), Some(Place::Dock(Side::Right)));
        assert_eq!(drop_zone([500.0, 300.0], s), None);
        // the bands tile the edge: rail outermost, column inside
        let rail = zone_rect(Place::Rail(Side::Right), s).unwrap();
        let col = zone_rect(Place::Dock(Side::Right), s).unwrap();
        assert_eq!(col.right(), rail.left());
        assert_eq!(zone_rect(Place::Float([0.0, 0.0]), s), None);
    }

    #[test]
    fn a_column_is_created_only_by_a_drop_near_the_top_of_the_window() {
        let s = screen();
        let none = [false, false];
        assert_eq!(drop_target([800.0, 40.0], s, none), Some(Place::Dock(Side::Right)), "near the top it creates the column");
        assert_eq!(drop_target([800.0, 600.0], s, none), None, "lower down it floats");
        assert_eq!(drop_target([200.0, 600.0], s, none), None);
        assert_eq!(drop_target([800.0, 600.0], s, [false, true]), Some(Place::Dock(Side::Right)), "an open column takes a drop anywhere");
        assert_eq!(drop_target([200.0, 600.0], s, [false, true]), None, "the other side is still closed");
        assert_eq!(drop_target([980.0, 600.0], s, none), Some(Place::Rail(Side::Right)), "the icon bar is not concerned");
        let band = target_rect(Place::Dock(Side::Right), s, none).unwrap();
        assert_eq!(band.height(), CREATE_H);
        assert_eq!(target_rect(Place::Dock(Side::Right), s, [false, true]).unwrap().height(), s.height());
    }

    #[test]
    fn the_insertion_bar_sits_between_icons() {
        let r = |y: f32| egui::Rect::from_min_size(egui::pos2(950.0, y), egui::vec2(40.0, 40.0));
        let icons = [r(100.0), r(150.0), r(200.0)];
        assert_eq!(insertion_y(&icons, 90.0, 60.0), 98.0); // before the first
        assert_eq!(insertion_y(&icons, 170.0, 60.0), 198.0); // between the 2nd and 3rd
        assert_eq!(insertion_y(&icons, 400.0, 60.0), 242.0); // after the last
        assert_eq!(insertion_y(&[], 400.0, 60.0), 60.0); // empty rail: the top
    }

    #[test]
    fn a_floating_panel_snaps_to_the_window_edges_only_when_close() {
        let s = screen();
        assert_eq!(snap_to_edges([10.0, 300.0], [300.0, 200.0], s), [0.0, 300.0]);
        assert_eq!(snap_to_edges([690.0, 10.0], [300.0, 200.0], s), [700.0, 0.0]);
        assert_eq!(snap_to_edges([400.0, 300.0], [300.0, 200.0], s), [400.0, 300.0]);
    }

    #[test]
    fn an_attached_card_opens_against_its_icon() {
        let icon = egui::Rect::from_min_size(egui::pos2(950.0, 100.0), egui::vec2(40.0, 40.0));
        assert_eq!(attached_pos(Side::Right, icon, 320.0), [622.0, 100.0]);
        let icon = egui::Rect::from_min_size(egui::pos2(6.0, 200.0), egui::vec2(40.0, 40.0));
        assert_eq!(attached_pos(Side::Left, icon, 320.0), [54.0, 200.0]);
    }

    fn dock() -> Dock {
        Dock::new(vec![
            Item::new("a", Icon::Steps, "tab.steps", Place::Dock(Side::Right), true),
            Item::new("b", Icon::Model, "tab.model", Place::Dock(Side::Right), true),
            Item::new("c", Icon::Lights, "tab.lights", Place::Float([10.0, 10.0]), true),
        ])
    }

    #[test]
    fn docking_inserts_before_the_card_below_the_pointer() {
        let rects = vec![(0, egui::Rect::from_min_size(egui::pos2(700.0, 0.0), egui::vec2(300.0, 100.0))), (1, egui::Rect::from_min_size(egui::pos2(700.0, 100.0), egui::vec2(300.0, 100.0)))];
        let mut d = dock();
        d.rects = rects.clone();
        d.move_item(2, Place::Dock(Side::Right), 20.0); // above the centre of card "a": first
        assert_eq!(d.items.iter().map(|i| i.id).collect::<Vec<_>>(), vec!["c", "a", "b"]);
        assert_eq!(d.items[0].place, Place::Dock(Side::Right));
        let mut d = dock();
        d.rects = rects.clone();
        d.move_item(2, Place::Dock(Side::Right), 80.0); // between the centres: after "a", before "b"
        assert_eq!(d.items.iter().map(|i| i.id).collect::<Vec<_>>(), vec!["a", "c", "b"]);
        let mut d = dock();
        d.rects = rects;
        d.move_item(2, Place::Dock(Side::Right), 500.0); // below everything: last
        assert_eq!(d.items.iter().map(|i| i.id).collect::<Vec<_>>(), vec!["a", "b", "c"]);
    }

    #[test]
    fn dropping_a_panel_on_the_rail_makes_an_icon_at_the_chosen_place() {
        let mut d = viewer_factory(); // all thirteen in the left rail
        let r = |y: f32| egui::Rect::from_min_size(egui::pos2(950.0, y), egui::vec2(40.0, 40.0));
        d.rects = (0..13).map(|i| (i, r(60.0 + 50.0 * i as f32))).collect();
        // icon centres are at y = 80, 130, ... 680: dropped at 655 the model panel (0)
        // goes before the icon centred at 680 (the timeline)
        d.move_item(0, Place::Rail(Side::Left), 655.0);
        let ids: Vec<&str> = d.items.iter().map(|i| i.id).collect();
        assert_eq!(ids, vec!["problems", "steps", "tree", "parts", "assembly", "setting", "lights", "cameras", "capture", "composition", "pois", "model", "timeline"]);
        assert!(!d.items[11].open, "a new icon starts closed");
        // a card dropped on the rail loses its column place
        let mut d = dock();
        d.move_item(0, Place::Rail(Side::Left), 0.0);
        assert_eq!(d.items.last().unwrap().id, "a", "an empty rail takes it at the end");
        assert_eq!(d.items.last().unwrap().place, Place::Rail(Side::Left));
    }

    #[test]
    fn a_rail_opens_one_panel_at_a_time() {
        let mut d = viewer_factory();
        assert!(d.items[0].open);
        d.open("lights");
        let open: Vec<&str> = d.items.iter().filter(|i| i.open).map(|i| i.id).collect();
        assert_eq!(open, vec!["lights"]);
        // other places do not close each other
        d.set_place(1, Place::Dock(Side::Right));
        d.set_open(1, true);
        d.open("model");
        assert!(d.items[1].open && d.items[0].open && !d.items[2].open);
    }

    #[test]
    fn profiles_restore_a_layout_and_reset_goes_back_to_the_default() {
        let mut d = viewer_factory();
        d.items[1].place = Place::Dock(Side::Right);
        d.save_profile(" mine ");
        d.save_profile("mine"); // same name: replaced, not duplicated
        d.save_profile("  "); // empty: ignored
        assert_eq!(d.profiles.len(), 1);
        d.apply_layout(d.default.clone());
        assert_eq!(d.items[1].place, Place::Rail(Side::Left));
        let l = d.profiles[0].1.clone();
        d.apply_layout(l);
        assert_eq!(d.items[1].place, Place::Dock(Side::Right));
    }

    #[test]
    fn a_column_folds_into_its_rail() {
        let mut d = viewer_factory();
        d.items[0].place = Place::Dock(Side::Left);
        d.items[0].folded = true;
        d.collapse_column(Side::Left);
        assert!(d.items.iter().all(|i| i.place == Place::Rail(Side::Left) && !i.open && !i.folded));
    }

    #[test]
    fn a_rail_card_docks_at_the_end_of_the_column_and_comes_back_as_an_icon() {
        let mut d = Dock::new(vec![
            Item::new("a", Icon::Steps, "tab.steps", Place::Dock(Side::Left), true),
            Item::new("b", Icon::Model, "tab.model", Place::Rail(Side::Left), true),
            Item::new("c", Icon::Lights, "tab.lights", Place::Dock(Side::Left), true),
        ]);
        d.retarget(1, Place::Dock(Side::Left));
        assert_eq!(d.items.iter().map(|i| i.id).collect::<Vec<_>>(), vec!["a", "c", "b"]);
        assert!(d.items[2].place == Place::Dock(Side::Left) && d.items[2].open);
        d.retarget(0, Place::Rail(Side::Left));
        assert!(d.items[0].place == Place::Rail(Side::Left) && !d.items[0].open);
    }

    #[test]
    fn dock_all_puts_every_button_of_the_rail_in_the_column() {
        let mut d = viewer_factory();
        for i in d.items.iter_mut() {
            i.place = Place::Rail(Side::Left);
            i.open = false;
        }
        d.dock_all_of(Side::Left);
        assert!(d.items.iter().filter(|i| !i.toggle).all(|i| i.place == Place::Dock(Side::Left) && i.open));
        assert!(d.items.iter().filter(|i| i.toggle).all(|i| i.place == Place::Rail(Side::Left)), "a switch stays an icon");
    }

    #[test]
    fn a_whole_rail_or_column_moves_to_the_other_side() {
        let mut d = viewer_factory();
        for i in d.items.iter_mut() {
            i.place = Place::Rail(Side::Left);
        }
        d.items[0].place = Place::Dock(Side::Left);
        d.move_group(true, Side::Left);
        assert!(d.items[0].place == Place::Dock(Side::Left), "the column stays");
        assert!(d.items[1..].iter().all(|i| i.place == Place::Rail(Side::Right)));
        d.move_group(false, Side::Left);
        assert!(d.items[0].place == Place::Dock(Side::Right));
    }

    #[test]
    fn layouts_survive_a_restart() {
        let path = std::env::temp_dir().join(format!("tessera-layout-test-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut d = viewer_factory().persist_at(path.clone());
        d.items[2].place = Place::Float([12.5, 40.0]);
        d.items[2].open = true;
        d.items[3].place = Place::Dock(Side::Right);
        d.save_profile("mine");
        d.default = d.items.clone();
        d.write_store();
        let back = viewer_factory().persist_at(path.clone());
        assert_eq!(back.items[2].place, Place::Float([12.5, 40.0]));
        assert_eq!(back.items[3].place, Place::Dock(Side::Right));
        assert_eq!(back.default[3].place, Place::Dock(Side::Right));
        assert_eq!(back.profiles.len(), 1);
        assert_eq!(back.profiles[0].0, "mine");
        // a panel the file does not know keeps the code's place; an unknown id is dropped
        std::fs::write(&path, "[current]\nsetting 1 0 320 float 1 2\nghost 1 0 320 rail-left\n").unwrap();
        let back = viewer_factory().persist_at(path.clone());
        assert_eq!(back.items.len(), 13);
        assert_eq!(back.items[0].id, "setting");
        assert_eq!(back.items[0].place, Place::Float([1.0, 2.0]));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_floating_card_unfolded_again_gets_its_full_height_at_once() {
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(screen()), ..Default::default() };
        let mut d = Dock::new(vec![Item::new("c", Icon::Lights, "tab.lights", Place::Float([10.0, 10.0]), true)]);
        let id = egui::Id::NULL.with(("dock_card", "c"));
        let height = |d: &mut Dock| {
            let mut out = ctx.run_ui(input.clone(), |ui| d.show(ui, |ui, _| (0..12).for_each(|_| drop(ui.label("line")))));
            out.textures_delta.clear();
            ctx.memory(|m| m.area_rect(id)).unwrap().height()
        };
        let open = (height(&mut d), height(&mut d)).1;
        d.items[0].folded = true;
        let folded = (height(&mut d), height(&mut d)).1;
        assert!(folded < open / 4.0);
        d.items[0].folded = false;
        // the window repaints after a change (see `seen`): two frames
        let _ = height(&mut d);
        let again = height(&mut d);
        assert!((again - open).abs() <= 6.0, "an unfolded card gets its full height back: {again} vs {open}");
    }

    #[test]
    fn a_tall_card_with_a_section_opened_inside_does_not_flicker() {
        // The Setting panel: a section ("Ground") opened inside a card that then exceeds the window.
        // The card used to switch between two layouts around that height, which changed the ids of
        // its widgets and closed the section again, over and over.
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(screen()), ..Default::default() };
        let mut d = Dock::new(vec![Item::new("c", Icon::Lights, "tab.lights", Place::Float([10.0, 10.0]), true)]);
        let id = egui::Id::NULL.with(("dock_card", "c"));
        let mut heights = Vec::new();
        for frame in 0..10 {
            let mut out = ctx.run_ui(input.clone(), |ui| {
                d.show(ui, |ui, _| {
                    (0..3).for_each(|_| drop(ui.label("line")));
                    // opened once, at frame 2; afterwards the header keeps its own state
                    let header = egui::CollapsingHeader::new("Ground").id_salt("ground");
                    let header = if frame == 2 { header.open(Some(true)) } else { header };
                    header.show(ui, |ui| (0..60).for_each(|_| drop(ui.label("row"))));
                });
            });
            out.textures_delta.clear();
            heights.push(ctx.memory(|m| m.area_rect(id)).unwrap().height());
        }
        let settled = &heights[5..];
        assert!(settled.iter().all(|h| (*h - settled[0]).abs() < 1.0), "the height settles instead of flipping: {heights:?}");
        assert!(settled[0] > heights[0] + 100.0, "the section stayed open: {heights:?}");
    }

    #[test]
    fn the_dock_lays_out_and_cards_call_the_body() {
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(screen()), ..Default::default() };
        let mut d = dock();
        d.items.push(Item::new("r", Icon::Camera, "tab.cameras", Place::Rail(Side::Right), true));
        let mut seen = vec![];
        for _ in 0..2 {
            seen.clear();
            let mut out = ctx.run_ui(input.clone(), |ui| d.show(ui, |_, id| seen.push(id.to_string())));
            out.textures_delta.clear();
        }
        seen.sort();
        assert_eq!(seen, vec!["a", "b", "c", "r"]);
    }

    #[test]
    fn a_row_too_wide_does_not_widen_a_column() {
        // A row wider than the column (a text field of 280 points, a line of numbers) used to widen the column for good
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(screen()), ..Default::default() };
        let mut d = Dock::new(vec![Item::new("c", Icon::Camera, "tab.cameras", Place::Dock(Side::Right), true)]);
        let mut left = 0.0;
        for _ in 0..4 {
            let mut out = ctx.run_ui(input.clone(), |ui| {
                d.show(ui, |ui, _| {
                    ui.horizontal(|ui| {
                        ui.add_sized([450.0, 20.0], egui::Label::new("a very wide row"));
                    });
                });
                left = ui.available_rect_before_wrap().width();
            });
            out.textures_delta.clear();
        }
        let column = screen().width() - left;
        assert!(column <= DOCK_W + 2.0, "the column keeps its width: {column}");
    }

    #[test]
    fn the_width_of_a_card_changes_within_its_range() {
        let mut d = Dock::new(vec![Item::new("c", Icon::Lights, "tab.lights", Place::Float([10.0, 10.0]), true)]);
        d.items[0].width = 100.0;
        d.items[0].width = (d.items[0].width + 5000.0).clamp(CARD_MIN_W, CARD_MAX_W);
        assert_eq!(d.items[0].width, CARD_MAX_W);
        d.items[0].width = (d.items[0].width - 5000.0).clamp(CARD_MIN_W, CARD_MAX_W);
        assert_eq!(d.items[0].width, CARD_MIN_W);
    }
}
