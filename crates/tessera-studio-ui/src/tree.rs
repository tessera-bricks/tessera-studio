//! The model tree: the model, the sub-models placed in it, and under each the pieces it holds, one line
//! per reference and colour, with their number. A click selects a line (the window highlights its pieces
//! in the 3D view), ⌘ click adds one, ⇧ click takes a range; clicking the only selected line again, or the
//! model itself, clears the selection. The eye of a line hides its pieces from the view, the colour filter
//! keeps the lines of one colour (the pipette takes it from a piece of the view).

use crate::i18n::t;
use crate::ui::ModelInfo;
use std::collections::HashSet;
use tessera_core::Selection;

/// The colour of the unofficial parts brought out (a direct colour, magenta: amber is the selection).
pub const UNOFFICIAL_COLOR: i32 = 0x2E6_4BD0;
const MAGENTA: egui::Color32 = egui::Color32::from_rgb(0xE6, 0x4B, 0xD0);
/// The colour of the flask.
pub const UNOFFICIAL_MARK: egui::Color32 = egui::Color32::from_rgb(0xFF, 0xB3, 0x00);

/// How the view shows the unofficial parts. The model itself is never touched.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UnofficialView {
    pub hidden: bool,
    pub highlight: bool,
}

/// The flask, in the space of one icon.
pub fn unofficial_mark(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
    crate::icons::paint(ui.painter(), rect.center(), size, crate::icons::Glyph::Flask, UNOFFICIAL_MARK);
    response
}

/// The band above a tree of a model with unofficial parts: their number, highlight and eye.
/// Returns true when the view changed.
pub fn unofficial_band(ui: &mut egui::Ui, count: usize, view: &mut UnofficialView) -> bool {
    use crate::icons::Glyph;
    let before = *view;
    egui::Frame::new().fill(ui.visuals().extreme_bg_color).corner_radius(7.0).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
        ui.horizontal(|ui| {
            unofficial_mark(ui, 14.0);
            ui.strong(t("unofficial.title"));
            ui.weak(count.to_string());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let toggle = |ui: &mut egui::Ui, glyph, on: bool, color: egui::Color32, tip: &str| {
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(28.0, 24.0), egui::Sense::click());
                    if on {
                        ui.painter().rect_filled(rect, 6.0, color.gamma_multiply(0.18));
                        ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.0, color), egui::StrokeKind::Inside);
                    }
                    let tint = if on { color } else if response.hovered() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
                    crate::icons::paint(ui.painter(), rect.center(), 14.0, glyph, tint);
                    response.on_hover_text(t(tip)).clicked()
                };
                if toggle(ui, if view.hidden { Glyph::EyeOff } else { Glyph::Eye }, view.hidden, UNOFFICIAL_MARK, "unofficial.eye") {
                    view.hidden = !view.hidden;
                }
                if toggle(ui, Glyph::Bulb, view.highlight, MAGENTA, "unofficial.highlight") {
                    view.highlight = !view.highlight;
                }
            });
        });
    });
    *view != before
}

/// A sub-model placement, as the panel needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    pub id: usize,
    pub name: String,
    pub parent: Option<usize>,
    /// Parts in it, sub-models included.
    pub parts: usize,
    /// Unofficial parts among them.
    pub unofficial: usize,
}

impl TreeNode {
    pub fn from_model(m: &tessera_core::ModelData) -> Vec<TreeNode> {
        m.nodes.iter().map(|n| TreeNode { id: n.id, name: label(&n.name), parent: n.parent, parts: m.node_pieces(n.id), unofficial: 0 }).collect()
    }
}

/// `42110 - door1.ldr` -> `42110 - door1`.
fn label(name: &str) -> String {
    let lower = name.to_lowercase();
    for ext in [".ldr", ".mpd", ".dat"] {
        if lower.ends_with(ext) {
            return name[..name.len() - ext.len()].to_string();
        }
    }
    name.to_string()
}

/// A line of the tree: a sub-model, or the pieces of a reference in a colour under one (an index of
/// `ModelInfo::part_rows`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowKey {
    Node(usize),
    Group(usize),
}

#[derive(Debug, Default)]
pub struct TreeState {
    /// What is highlighted when it is one sub-model, or a part picked in the view (never the model itself).
    pub selection: Option<Selection>,
    /// The lines chosen in the panel (several with ⌘ and ⇧); empty when the selection comes from the view.
    pub chosen: Vec<RowKey>,
    /// Where a ⇧ click starts its range.
    anchor: Option<RowKey>,
    /// The pieces taken out of the view (display only, the model is never touched).
    pub hidden: HashSet<u32>,
    /// Only the lines of this colour (a colour code).
    pub colour: Option<i32>,
    /// The next click in the view gives the colour filter its colour.
    pub pipette: bool,
    pub unofficial: UnofficialView,
    /// What is searched for: the sub-models and the references that have every word, and what leads to them.
    pub query: String,
    changed: bool,
    /// Open the branches above the selection at the next layout (so it can be seen).
    reveal: bool,
    /// Scroll the list to the selected row the next time it is drawn.
    scroll: bool,
    /// The branches opened or closed by hand: the model is open to begin with, the others closed.
    toggled: HashSet<usize>,
}

impl TreeState {
    /// Did the selection or what is hidden change since the last call? The window rebuilds what it draws when so.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// What is drawn must be rebuilt, the selection being the same.
    pub fn touch(&mut self) {
        self.changed = true;
    }

    /// Selects `selection` (`None` clears it), what the panel had chosen being dropped.
    pub fn select(&mut self, selection: Option<Selection>) {
        if selection != self.selection || !self.chosen.is_empty() {
            self.selection = selection;
            self.chosen.clear();
            self.anchor = None;
            self.changed = true;
            let node = matches!(selection, Some(Selection::Node(_)));
            self.reveal = node;
            self.scroll = node;
        }
    }

    /// Selects a sub-model (`None`, or the model itself, clears it).
    pub fn select_node(&mut self, node: Option<usize>) {
        self.select(node.filter(|n| *n != 0).map(Selection::Node));
    }

    /// The selected sub-model, if the selection is one.
    pub fn selected_node(&self) -> Option<usize> {
        match self.selection {
            Some(Selection::Node(n)) => Some(n),
            _ => None,
        }
    }

    /// The lines selected, whether chosen in the panel or by the selection of a sub-model.
    pub fn rows_chosen(&self) -> Vec<RowKey> {
        if !self.chosen.is_empty() {
            return self.chosen.clone();
        }
        self.selected_node().map(RowKey::Node).into_iter().collect()
    }

    fn is_chosen(&self, key: RowKey) -> bool {
        self.chosen.contains(&key) || (self.chosen.is_empty() && key == RowKey::Node(self.selected_node().unwrap_or(usize::MAX)))
    }

    /// The pieces (instance ids) of a line.
    fn ids_of<'a>(info: &'a ModelInfo, key: RowKey) -> &'a [u32] {
        match key {
            RowKey::Node(n) => info.node_ids.get(n).map_or(&[], Vec::as_slice),
            RowKey::Group(g) => info.part_rows.get(g).map_or(&[], |g| g.ids.as_slice()),
        }
    }

    /// The pieces the selection covers.
    pub fn selected_ids(&self, info: &ModelInfo) -> Vec<u32> {
        let rows = self.rows_chosen();
        if rows.is_empty() {
            return match self.selection {
                Some(Selection::Part(id)) => vec![id],
                _ => Vec::new(),
            };
        }
        let mut seen = HashSet::new();
        rows.into_iter().flat_map(|k| Self::ids_of(info, k).iter().copied()).filter(|id| seen.insert(*id)).collect()
    }

    /// How many lines are selected (a part picked in the view counts for one).
    pub fn selected_count(&self) -> usize {
        match self.rows_chosen().len() {
            0 => usize::from(matches!(self.selection, Some(Selection::Part(_)))),
            n => n,
        }
    }

    /// Keeps `selection` in step with the lines chosen: a lone sub-model is the selection, as in the view.
    fn sync(&mut self) {
        self.selection = match self.chosen.as_slice() {
            [RowKey::Node(n)] if *n != 0 => Some(Selection::Node(*n)),
            _ => None,
        };
        self.changed = true;
    }

    /// A click on a line: alone it selects it (or clears it when it is the only one selected), with ⌘ it
    /// adds or takes it off, with ⇧ it takes the range from the last one clicked. `order` is the lines as shown.
    fn click(&mut self, key: RowKey, mods: egui::Modifiers, order: &[RowKey]) {
        let current = self.rows_chosen();
        let anchor_at = self.anchor.and_then(|a| order.iter().position(|k| *k == a));
        let at = order.iter().position(|k| *k == key);
        if key == RowKey::Node(0) {
            self.chosen.clear();
        } else if let (true, Some(a), Some(b)) = (mods.shift, anchor_at, at) {
            self.chosen = order[a.min(b)..=a.max(b)].iter().copied().filter(|k| *k != RowKey::Node(0)).collect();
            self.sync();
            return;
        } else if mods.command {
            self.chosen = current;
            match self.chosen.iter().position(|k| *k == key) {
                Some(i) => {
                    self.chosen.remove(i);
                }
                None => self.chosen.push(key),
            }
        } else if current == [key] {
            self.chosen.clear();
        } else {
            self.chosen = vec![key];
        }
        self.anchor = Some(key);
        self.reveal = false;
        self.sync();
    }

    /// Selects one line (for the captures: a click, without the keys).
    pub fn choose(&mut self, key: RowKey) {
        self.chosen = vec![key];
        self.sync();
    }

    /// The model was loaded again: the ids, lines and colours of the old one mean nothing.
    pub fn forget_model(&mut self) {
        self.hidden.clear();
        self.colour = None;
        self.pipette = false;
        self.toggled.clear();
        self.select(None);
        self.changed = true;
    }

    /// Nothing selected any more.
    pub fn clear_selection(&mut self) {
        self.select(None);
    }

    /// The eye of a line: its pieces go out of the view, or come back when they were all out.
    pub fn toggle_hidden(&mut self, info: &ModelInfo, key: RowKey) {
        let ids = Self::ids_of(info, key);
        if !ids.is_empty() && ids.iter().all(|i| self.hidden.contains(i)) {
            ids.iter().for_each(|i| {
                self.hidden.remove(i);
            });
        } else {
            self.hidden.extend(ids.iter().copied());
        }
        self.changed = true;
    }

    fn is_hidden(&self, info: &ModelInfo, key: RowKey) -> bool {
        let ids = Self::ids_of(info, key);
        !ids.is_empty() && ids.iter().all(|i| self.hidden.contains(i))
    }

    /// Takes the selected pieces out of the view.
    pub fn hide_selected(&mut self, info: &ModelInfo) {
        let ids = self.selected_ids(info);
        self.hidden.extend(ids);
        self.changed = true;
    }

    /// Leaves only the selected pieces in the view.
    pub fn isolate(&mut self, info: &ModelInfo) {
        let keep: HashSet<u32> = self.selected_ids(info).into_iter().collect();
        self.hidden = info.node_ids.first().map_or_else(HashSet::new, |all| all.iter().copied().filter(|i| !keep.contains(i)).collect());
        self.changed = true;
    }

    /// Brings every piece back.
    pub fn show_all(&mut self) {
        if !self.hidden.is_empty() {
            self.hidden.clear();
            self.changed = true;
        }
    }

    /// The colour filter: `None` takes it off.
    pub fn set_colour(&mut self, colour: Option<i32>) {
        self.colour = colour;
        self.pipette = false;
    }

    fn is_open(&self, node: usize) -> bool {
        (node == 0) != self.toggled.contains(&node)
    }

    fn set_open(&mut self, node: usize, open: bool) {
        if open != self.is_open(node) && !self.toggled.remove(&node) {
            self.toggled.insert(node);
        }
    }

    /// Opens every branch, or closes all but the model's.
    pub fn open_all(&mut self, nodes: &[TreeNode], open: bool) {
        for n in nodes.iter().skip(1) {
            self.set_open(n.id, open);
        }
        self.set_open(0, true);
    }

    /// Opens the branches above the selected sub-model, once, after it changed.
    pub fn reveal_selection(&mut self, nodes: &[TreeNode]) {
        if std::mem::take(&mut self.reveal) {
            let mut up = self.selected_node().and_then(|s| nodes.get(s)).and_then(|n| n.parent);
            while let Some(p) = up {
                self.set_open(p, true);
                up = nodes.get(p).and_then(|n| n.parent);
            }
        }
    }

    /// Is a search or a colour filter narrowing the lines?
    pub fn filtering(&self) -> bool {
        !self.query.trim().is_empty() || self.colour.is_some()
    }
}

/// A line of the tree as shown.
#[derive(Debug, PartialEq)]
struct Row {
    key: RowKey,
    depth: usize,
    branch: bool,
    /// Pieces in it that the filter lets through.
    count: usize,
}

/// The lines as shown, and how many pieces the filter lets through in all.
pub struct View {
    rows: Vec<Row>,
    order: Vec<RowKey>,
    pub total: usize,
}

/// The lines of the open branches, from the model (node 0) down: the sub-models first, then the pieces
/// placed directly in it. A search or a colour filter shows what matches and what leads to it, all open.
pub fn view(info: &ModelInfo, state: &TreeState) -> View {
    let nodes = &info.nodes;
    let n = nodes.len();
    let mut children = vec![Vec::new(); n];
    for node in nodes {
        if let Some(list) = node.parent.and_then(|p| children.get_mut(p)) {
            list.push(node.id);
        }
    }
    let mut own = vec![Vec::new(); n];
    for (i, g) in info.part_rows.iter().enumerate() {
        if let Some(list) = own.get_mut(g.node) {
            list.push(i);
        }
    }
    let wanted: Vec<String> = state.query.to_lowercase().split_whitespace().map(String::from).collect();
    let active = state.filtering();
    let mut keep = vec![!active; n];
    let mut shown = vec![!active; info.part_rows.len()];
    let mut counts = vec![0usize; n];
    if !active {
        for node in nodes {
            counts[node.id] = info.node_ids.get(node.id).map_or(node.parts, Vec::len);
        }
    } else {
        let name_hit = |id: usize| wanted.iter().all(|w| nodes[id].name.to_lowercase().contains(w));
        for (i, g) in info.part_rows.iter().enumerate() {
            let colour = info.colors.get(&g.color).map_or("", |c| c.1.as_str());
            let text = format!("{} {} {colour}", g.part, info.part_names.get(&g.part).map_or("", String::as_str)).to_lowercase();
            let hit = wanted.iter().all(|w| text.contains(w)) || (!wanted.is_empty() && name_hit(g.node));
            if state.colour.is_none_or(|c| c == g.color) && hit {
                shown[i] = true;
                let mut at = Some(g.node);
                while let Some(a) = at.filter(|a| *a < n) {
                    counts[a] += g.ids.len();
                    keep[a] = true;
                    at = nodes[a].parent;
                }
            }
        }
        if state.colour.is_none() {
            for node in nodes.iter().filter(|nd| name_hit(nd.id)) {
                let mut at = Some(node.id);
                while let Some(a) = at.filter(|a| *a < n && !keep[*a]) {
                    keep[a] = true;
                    at = nodes[a].parent;
                }
            }
        }
    }
    let mut rows = Vec::new();
    enum Item {
        Node(usize, usize),
        Group(usize, usize),
    }
    let mut next = if n > 0 { vec![Item::Node(0, 0)] } else { Vec::new() };
    while let Some(item) = next.pop() {
        match item {
            Item::Node(id, depth) => {
                if !keep[id] {
                    continue;
                }
                let kids: Vec<usize> = children[id].iter().copied().filter(|c| keep[*c]).collect();
                let groups: Vec<usize> = own[id].iter().copied().filter(|g| shown[*g]).collect();
                rows.push(Row { key: RowKey::Node(id), depth, branch: !kids.is_empty() || !groups.is_empty(), count: counts[id] });
                if state.is_open(id) || active {
                    next.extend(groups.iter().rev().map(|&g| Item::Group(g, depth + 1)));
                    next.extend(kids.iter().rev().map(|&c| Item::Node(c, depth + 1)));
                }
            }
            Item::Group(g, depth) => rows.push(Row { key: RowKey::Group(g), depth, branch: false, count: info.part_rows[g].ids.len() }),
        }
    }
    let total = counts.first().copied().unwrap_or(0);
    let order = rows.iter().map(|r| r.key).collect();
    View { rows, order, total }
}

const ROW: f32 = 22.0;
const AMBER: egui::Color32 = egui::Color32::from_rgb(0xFF, 0xB3, 0x00);

/// The tree, in a scrolling area no taller than `max_height`. Only the lines in sight are laid out,
/// so a model with hundreds of sub-models costs no more than a small one at each frame.
pub fn show(ui: &mut egui::Ui, info: &ModelInfo, view: &View, state: &mut TreeState, max_height: f32) {
    if info.nodes.is_empty() {
        ui.weak(t("tree.empty"));
        return;
    }
    if view.rows.is_empty() {
        ui.weak(t("tree.no_match"));
        return;
    }
    let mut area = egui::ScrollArea::vertical().id_salt("model_tree").max_height(max_height).auto_shrink([false, true]);
    if std::mem::take(&mut state.scroll) {
        let at = state.selected_node().and_then(|s| view.rows.iter().position(|r| r.key == RowKey::Node(s)));
        if let Some(at) = at {
            let top = at as f32 * (ROW + ui.spacing().item_spacing.y);
            area = area.vertical_scroll_offset((top - (max_height - ROW) / 2.0).max(0.0));
        }
    }
    let spacing = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    area.show_rows(ui, ROW, view.rows.len(), |ui, range| {
        for r in &view.rows[range] {
            row(ui, info, r, state, &view.order);
        }
    });
    ui.spacing_mut().item_spacing.y = spacing;
}

fn row(ui: &mut egui::Ui, info: &ModelInfo, r: &Row, state: &mut TreeState, order: &[RowKey]) {
    let indent = ui.spacing().indent;
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, ROW), egui::Sense::click());
    let chosen = state.is_chosen(r.key);
    let hidden = state.is_hidden(info, r.key);
    let weak = ui.visuals().weak_text_color();
    if chosen {
        ui.painter().rect_filled(rect, 4.0, AMBER.gamma_multiply(0.18));
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    for level in 0..r.depth {
        ui.painter().vline(rect.left() + (level as f32 + 0.5) * indent + 2.0, rect.y_range(), ui.visuals().widgets.noninteractive.bg_stroke);
    }
    let mut x = rect.left() + 2.0 + r.depth as f32 * indent;
    // the arrow of a branch
    let mut arrow_hit = false;
    if let (true, RowKey::Node(id)) = (r.branch, r.key) {
        let at = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(indent, ROW));
        let arrow = ui.interact(at, ui.scope_id().with(("tree_arrow", id)), egui::Sense::click());
        let open = state.is_open(id) || state.filtering();
        egui::collapsing_header::paint_default_icon(ui, if open { 1.0 } else { 0.0 }, &arrow.clone().with_new_rect(at.shrink2(egui::vec2(indent * 0.25, ROW * 0.3))));
        if arrow.clicked() {
            state.set_open(id, !open);
            ui.ctx().request_repaint();
            arrow_hit = true;
        }
    }
    x += indent + 2.0;
    // the eye of the line, and the number of pieces before it
    let eye = egui::Rect::from_center_size(egui::pos2(rect.right() - 14.0, rect.center().y), egui::vec2(24.0, ROW));
    let eye_resp = ui.interact(eye, ui.scope_id().with(("tree_eye", r.key)), egui::Sense::click());
    let eye_tint = if hidden { AMBER } else if eye_resp.hovered() { ui.visuals().strong_text_color() } else { weak.gamma_multiply(0.7) };
    crate::icons::paint(ui.painter(), eye.center(), 14.0, if hidden { crate::icons::Glyph::EyeOff } else { crate::icons::Glyph::Eye }, eye_tint);
    let eye_resp = eye_resp.on_hover_text(t("tree.eye"));
    let count = r.count.to_string();
    let count_galley = ui.painter().layout_no_wrap(count, egui::FontId::proportional(12.0), weak);
    let count_x = eye.left() - 4.0 - count_galley.size().x;
    ui.painter().galley(egui::pos2(count_x, rect.center().y - count_galley.size().y / 2.0), count_galley, weak);
    // what the line is: a sub-model by its name, pieces by a swatch of their colour and what the library calls them
    let (label, unofficial, tip) = match r.key {
        RowKey::Node(id) => (info.nodes[id].name.clone(), info.nodes[id].unofficial > 0, None),
        RowKey::Group(g) => {
            let g = &info.part_rows[g];
            let (rgb, colour) = info.colors.get(&g.color).map_or((0x808080, String::new()), |c| (c.0, c.1.clone()));
            let swatch = egui::Rect::from_center_size(egui::pos2(x + 6.0, rect.center().y), egui::Vec2::splat(11.0));
            ui.painter().rect_filled(swatch, 3.0, egui::Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8));
            ui.painter().rect_stroke(swatch, 3.0, egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color), egui::StrokeKind::Inside);
            x += 18.0;
            let name = info.part_names.get(&g.part).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| g.part.trim_end_matches(".dat").to_string());
            (name, info.unofficial.contains(&g.part), Some(format!("{} \u{b7} {colour}", g.part.trim_end_matches(".dat"))))
        }
    };
    if unofficial {
        let at = egui::pos2(x + 7.0, rect.center().y);
        crate::icons::paint(ui.painter(), at, 14.0, crate::icons::Glyph::Flask, UNOFFICIAL_MARK);
        x += 18.0;
    }
    let text_color = if hidden { weak } else if chosen { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
    let clip = egui::Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(count_x - 6.0, rect.bottom()));
    let galley = ui.painter().layout_no_wrap(label, egui::FontId::proportional(13.0), text_color);
    ui.painter_at(clip).galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, text_color);
    if let Some(tip) = tip {
        resp.clone().on_hover_text(tip);
    }
    if eye_resp.clicked() {
        state.toggle_hidden(info, r.key);
    } else if resp.clicked() && !arrow_hit && !eye_resp.contains_pointer() {
        let mods = ui.input(|i| i.modifiers);
        state.click(r.key, mods, order);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::PartGroup;

    fn info() -> ModelInfo {
        let n = |id, name: &str, parent, parts| TreeNode { id, name: name.into(), parent, parts, unofficial: 0 };
        let group = |node, part: &str, color, ids: &[u32]| PartGroup { node, part: part.into(), color, ids: ids.to_vec() };
        ModelInfo {
            nodes: vec![n(0, "car", None, 10), n(1, "door", Some(0), 4), n(2, "handle", Some(1), 1)],
            part_rows: vec![group(0, "3001.dat", 4, &[0, 1, 2, 3, 4, 5]), group(1, "3023.dat", 4, &[6, 7, 8]), group(1, "3023.dat", 1, &[9]), group(2, "3024.dat", 1, &[10])],
            node_ids: vec![(0..11).collect(), vec![6, 7, 8, 9, 10], vec![10]],
            colors: [(4, (0xC91A09, "Red".to_string())), (1, (0x0055BF, "Blue".to_string()))].into(),
            part_names: [("3001.dat".to_string(), "Brick 2 x 4".to_string())].into(),
            ..Default::default()
        }
    }

    fn keys(info: &ModelInfo, s: &TreeState) -> Vec<RowKey> {
        view(info, s).rows.iter().map(|r| r.key).collect()
    }

    #[test]
    fn selecting_flags_the_change_once_and_the_model_itself_clears() {
        let mut s = TreeState::default();
        assert!(!s.take_changed());
        s.select_node(Some(1));
        assert!(s.take_changed() && !s.take_changed());
        s.select_node(Some(1)); // same again: nothing changed
        assert!(!s.take_changed());
        s.select_node(Some(2));
        s.select_node(Some(0)); // the model itself is "no selection"
        assert_eq!(s.selection, None);
        // a part is a selection too, but no row of the tree is lit for it
        s.select(Some(Selection::Part(7)));
        assert!(s.take_changed() && s.selected_node().is_none());
        assert_eq!(s.selected_ids(&info()), [7]);
    }

    #[test]
    fn a_click_selects_a_line_again_clears_and_command_and_shift_extend() {
        let info = info();
        let mut s = TreeState::default();
        s.set_open(1, true);
        let order = view(&info, &s).order;
        assert_eq!(order, [RowKey::Node(0), RowKey::Node(1), RowKey::Node(2), RowKey::Group(1), RowKey::Group(2), RowKey::Group(0)]);
        let plain = egui::Modifiers::NONE;
        s.click(RowKey::Node(1), plain, &order);
        assert_eq!(s.selection, Some(Selection::Node(1)), "a lone sub-model is the selection of the view");
        assert_eq!(s.selected_ids(&info), [6, 7, 8, 9, 10]);
        s.click(RowKey::Node(1), plain, &order);
        assert!(s.rows_chosen().is_empty());
        s.click(RowKey::Group(1), plain, &order);
        s.click(RowKey::Group(0), egui::Modifiers::COMMAND, &order);
        assert_eq!(s.selection, None);
        assert_eq!(s.selected_count(), 2);
        assert_eq!(s.selected_ids(&info), [6, 7, 8, 0, 1, 2, 3, 4, 5]);
        s.click(RowKey::Group(0), egui::Modifiers::COMMAND, &order);
        assert_eq!(s.rows_chosen(), [RowKey::Group(1)]);
        s.click(RowKey::Node(2), egui::Modifiers::SHIFT, &order);
        assert_eq!(s.rows_chosen(), [RowKey::Node(2), RowKey::Group(1), RowKey::Group(2), RowKey::Group(0)], "the range from the last one clicked");
        s.click(RowKey::Node(0), plain, &order);
        assert!(s.rows_chosen().is_empty(), "the model itself clears");
    }

    #[test]
    fn only_the_open_branches_give_lines_and_the_sub_models_come_before_the_pieces() {
        let info = info();
        let mut s = TreeState::default();
        assert_eq!(keys(&info, &s), [RowKey::Node(0), RowKey::Node(1), RowKey::Group(0)], "the model open, its sub-models closed");
        s.set_open(1, true);
        assert_eq!(keys(&info, &s)[..4], [RowKey::Node(0), RowKey::Node(1), RowKey::Node(2), RowKey::Group(1)]);
        s.set_open(0, false);
        assert_eq!(keys(&info, &s), [RowKey::Node(0)]);
    }

    #[test]
    fn a_search_or_a_colour_keeps_the_way_to_the_matches_and_counts_what_is_left() {
        let info = info();
        let mut s = TreeState::default();
        s.query = "HAND".into();
        assert_eq!(keys(&info, &s), [RowKey::Node(0), RowKey::Node(1), RowKey::Node(2), RowKey::Group(3)]);
        s.query = "brick".into(); // the description of a reference
        assert_eq!(keys(&info, &s), [RowKey::Node(0), RowKey::Group(0)]);
        s.query = "nothing".into();
        assert!(keys(&info, &s).is_empty());
        s.query.clear();
        s.set_colour(Some(1));
        let v = view(&info, &s);
        assert_eq!(v.total, 2, "a blue plate and a blue 3024");
        assert_eq!(v.rows.iter().map(|r| r.count).collect::<Vec<_>>(), [2, 2, 1, 1, 1]);
        s.set_colour(None);
        s.query = "red".into(); // a colour name
        assert_eq!(view(&info, &s).total, 9);
    }

    #[test]
    fn the_eye_hides_a_line_and_isolate_keeps_only_the_selection() {
        let info = info();
        let mut s = TreeState::default();
        s.toggle_hidden(&info, RowKey::Group(1));
        assert!(s.is_hidden(&info, RowKey::Group(1)) && !s.is_hidden(&info, RowKey::Node(1)));
        s.toggle_hidden(&info, RowKey::Group(1));
        assert!(s.hidden.is_empty());
        s.chosen = vec![RowKey::Group(0)];
        s.isolate(&info);
        assert_eq!(s.hidden.len(), 5);
        s.show_all();
        s.hide_selected(&info);
        assert_eq!(s.hidden.len(), 6);
        assert!(s.take_changed());
    }

    #[test]
    fn the_tree_lays_out() {
        let ctx = egui::Context::default();
        let info = info();
        let mut s = TreeState::default();
        s.select_node(Some(2)); // a deep node: its branches open
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0))), ..Default::default() };
        for _ in 0..2 {
            let out = ctx.run_ui(input.clone(), |ui| {
                s.reveal_selection(&info.nodes);
                let v = view(&info, &s);
                show(ui, &info, &v, &mut s, 260.0);
                show(ui, &ModelInfo::default(), &view(&ModelInfo::default(), &s), &mut s, 260.0);
            });
            out.drop_without_applying_deltas();
        }
    }
}
