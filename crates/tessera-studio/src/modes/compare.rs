//! Review of a proposal against a reference (a part or a model), read only: side by side, cross
//! fade, wipe or blink, one camera for both, and the list of what differs. What differs is painted
//! in the views: green what came, red what went, amber what changed.

mod window;
#[cfg(not(target_arch = "wasm32"))]
pub use window::run_cli;

use crate::i18n::{t, ta, tn};
use crate::library::{Library, Loaded};
use crate::modes::part::project;
use crate::ui::UiLayer;
use tessera_core::compare::{compare_models, compare_parts, Difference, HeaderRow, Status};
use tessera_core::model::group_instances;
use tessera_render::{Camera, Renderer, Scene, View};

const GREEN: u32 = 0x3DBB61;
const RED: u32 = 0xE5484D;
const AMBER: u32 = 0xFFB300;
/// The colour a part under review is drawn in.
const PART_COLOR: i32 = 71;
/// Behind the models (linear).
const BACKGROUND: [f64; 3] = [0.019, 0.020, 0.025];
/// Seconds each side stays in the blink view.
const BLINK: f64 = 0.7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Side,
    Fade,
    Wipe,
    Blink,
}

impl Layout {
    pub fn parse(s: &str) -> Option<Layout> {
        match s {
            "side" => Some(Layout::Side),
            "fade" => Some(Layout::Fade),
            "wipe" => Some(Layout::Wipe),
            "blink" => Some(Layout::Blink),
            _ => None,
        }
    }
}

/// A file to compare: the name shown and its text.
#[derive(Debug, Clone)]
pub struct Document {
    pub name: String,
    pub text: String,
}

struct Entry {
    status: Status,
    /// The sub-model a model's piece is in.
    group: String,
    label: String,
    detail: String,
    /// Where to look (world space of the views).
    at: glam::Vec3,
    /// The line of the proposal's file (a part's geometry line; none for a line only the reference has).
    line: Option<usize>,
}

struct Side {
    name: String,
    loaded: Loaded,
    scene: Option<Scene>,
    /// Instance colours (model) or line numbers (part) to paint, with the colour of their status.
    paint: Vec<(usize, u32)>,
    text: String,
}

/// The line the part editor is to show when it opens after « Open the line » (taken by its text panel).
pub static OPEN_AT_LINE: std::sync::Mutex<Option<usize>> = std::sync::Mutex::new(None);

pub struct Compare {
    sides: [Side; 2],
    is_part: bool,
    header: Vec<HeaderRow>,
    entries: Vec<Entry>,
    selected: Option<usize>,
    pub layout: Layout,
    /// How much of the proposal the cross fade shows (0..1).
    pub fade: f32,
    /// Where the wipe cuts (0..1), and whether it goes top / bottom instead of left / right.
    pub wipe: f32,
    pub wipe_vertical: bool,
    coloured: bool,
    /// The statuses filtered out: added, removed, changed.
    hidden: [bool; 3],
    /// Only what differs is drawn.
    isolate: bool,
    search: String,
    camera: Camera,
    /// The file to go back to when the review is closed (desktop).
    back: Option<std::path::PathBuf>,
    /// "Close" was pressed.
    closing: bool,
    /// The shape of the picture the camera was fitted to; kept up to date until the camera is moved.
    framed: Option<f32>,
    moved: bool,
    textures: [Option<window::Picture>; 2],
}

/// The text of a part with the lines in `paint` given a direct colour.
fn painted(text: &str, paint: &[(usize, u32)]) -> String {
    text.lines()
        .enumerate()
        .map(|(n, line)| match paint.iter().find(|(k, _)| *k == n + 1) {
            Some((_, rgb)) => {
                let mut words: Vec<&str> = line.split_whitespace().collect();
                let code = format!("0x2{rgb:06X}");
                if words.len() > 1 {
                    words[1] = &code;
                }
                words.join(" ")
            }
            None => line.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A part shown the way it is placed in a model.
pub fn wrapped_part(text: &str) -> String {
    format!("0 FILE review.ldr\n1 {PART_COLOR} 0 0 0 1 0 0 0 1 0 0 0 1 reviewed-part.dat\n0 FILE reviewed-part.dat\n{}", text.trim_start_matches('\u{feff}'))
}

fn world(p: [f64; 3]) -> glam::Vec3 {
    glam::Vec3::new(p[0] as f32, -p[1] as f32, -p[2] as f32)
}

fn centre(points: &[[f64; 3]]) -> glam::Vec3 {
    points.iter().map(|p| world(*p)).sum::<glam::Vec3>() / points.len().max(1) as f32
}

fn colour_of(status: Status) -> u32 {
    match status {
        Status::Added => GREEN,
        Status::Removed => RED,
        Status::Changed => AMBER,
    }
}

impl Compare {
    /// `parts`: both documents are single parts; else they are models.
    pub fn new(lib: &Library, reference: Document, proposal: Document, parts: bool) -> Result<Compare, String> {
        let load = |d: &Document| -> Result<Loaded, String> { lib.load_text(&if parts { wrapped_part(&d.text) } else { d.text.clone() }).map_err(|e| format!("{}: {e}", d.name)) };
        let side = |d: Document| -> Result<Side, String> { Ok(Side { loaded: load(&d)?, name: d.name, text: d.text, scene: None, paint: Vec::new() }) };
        let sides = [side(reference)?, side(proposal)?];
        let mut compare = Compare { sides, is_part: parts, header: Vec::new(), entries: Vec::new(), selected: None, layout: Layout::Side, fade: 0.5, wipe: 0.5, wipe_vertical: false, coloured: true, hidden: [false; 3], isolate: false, search: String::new(), camera: Camera::fit(glam::Vec3::ZERO, 100.0), back: None, closing: false, framed: None, moved: false, textures: [None, None] };
        compare.compute();
        Ok(compare)
    }

    /// Lists what differs from the first side to the second, and what to paint on each.
    fn compute(&mut self) {
        let sides = &mut self.sides;
        sides.iter_mut().for_each(|s| (s.paint.clear(), s.scene = None).1);
        let mut header = Vec::new();
        let mut entries = Vec::new();
        if self.is_part {
            let c = compare_parts(&sides[0].text, &sides[1].text);
            for d in &c.differences {
                let (a, b) = (d.reference.map(|i| &c.reference[i]), d.proposal.map(|i| &c.proposal[i]));
                if let Some(l) = a {
                    sides[0].paint.push((l.number, colour_of(d.status)));
                }
                if let Some(l) = b {
                    sides[1].paint.push((l.number, colour_of(d.status)));
                }
                let Some(line) = b.or(a) else { continue };
                let label = match &line.prim {
                    tessera_core::partedit::Prim::Ref { file, .. } => file.clone(),
                    p => t(match p.type_code() {
                        2 => "review.edge",
                        3 => "review.triangle",
                        4 => "review.quad",
                        _ => "review.optional_edge",
                    }),
                };
                let points = match &line.prim {
                    tessera_core::partedit::Prim::Ref { matrix, .. } => vec![[matrix[3], matrix[7], matrix[11]]],
                    p => p.points(),
                };
                entries.push(Entry { status: d.status, group: String::new(), label, detail: ta("review.line", &[&line.number.to_string()]), at: centre(&points), line: (d.status != Status::Removed).then_some(line.number) });
            }
            header = c.header;
        } else {
            let c = compare_models(&sides[0].loaded.model, &sides[1].loaded.model);
            for d in &c.differences {
                if let Some(i) = d.reference {
                    sides[0].paint.push((i, colour_of(d.status)));
                }
                if let Some(i) = d.proposal {
                    sides[1].paint.push((i, colour_of(d.status)));
                }
                entries.push(model_entry(sides, d));
            }
            entries.sort_by(|a, b| a.group.cmp(&b.group));
        }
        (self.header, self.entries, self.selected) = (header, entries, None);
    }

    /// The proposal becomes the reference: what came went, and the other way round.
    pub fn swap(&mut self) {
        self.sides.swap(0, 1);
        self.compute();
    }

    /// Whether a difference is listed: its status is not filtered out and it matches the search.
    fn listed(&self, e: &Entry) -> bool {
        let search = self.search.trim().to_lowercase();
        !self.hidden[index_of(e.status)] && (search.is_empty() || [&e.label, &e.detail, &e.group].iter().any(|s| s.to_lowercase().contains(&search)))
    }

    /// Goes to the next listed difference (`step` = 1) or the one before (-1).
    fn step(&mut self, step: isize) {
        let listed: Vec<usize> = (0..self.entries.len()).filter(|&i| self.listed(&self.entries[i])).collect();
        if listed.is_empty() {
            return;
        }
        let n = listed.len() as isize;
        let at = self.selected.and_then(|i| listed.iter().position(|&k| k == i)).map_or(if step > 0 { 0 } else { n - 1 }, |p| (p as isize + step).rem_euclid(n));
        self.select(listed[at as usize]);
    }

    /// The list as text, for a comment or a ticket.
    pub fn report(&self) -> String {
        let mut out = format!("{}\n", self.title());
        for e in self.entries.iter().filter(|e| self.listed(e)) {
            let mark = ["+", "-", "~"][index_of(e.status)];
            let group = if e.group.is_empty() { String::new() } else { format!("{} : ", e.group) };
            out.push_str(&format!("{mark} {group}{} ({})\n", e.label, e.detail));
        }
        out
    }

    pub fn back_to(mut self, file: std::path::PathBuf) -> Self {
        self.back = Some(file);
        self
    }

    pub fn title(&self) -> String {
        format!("{} · {} ↔ {}", t("review.title"), self.sides[0].name, self.sides[1].name)
    }

    pub fn differences(&self) -> usize {
        self.entries.len()
    }

    fn build_scenes(&mut self, r: &mut Renderer) -> Result<(), String> {
        for side in &mut self.sides {
            if side.scene.is_some() {
                continue;
            }
            // what a filtered status covers is not painted (nor kept by « isolate »)
            let kept: Vec<(usize, u32)> = side.paint.iter().filter(|(_, c)| !(0..3).any(|i| self.hidden[i] && [GREEN, RED, AMBER][i] == *c)).copied().collect();
            let paint: &[(usize, u32)] = if self.coloured { &kept } else { &[] };
            side.scene = Some(if self.is_part {
                let mut text = painted(&side.text, paint);
                if self.isolate {
                    // the header stays, and the lines that differ
                    text = text.lines().enumerate().filter(|(n, l)| l.trim_start().starts_with('0') || kept.iter().any(|(k, _)| *k == n + 1)).map(|(_, l)| l).collect::<Vec<_>>().join("\n");
                }
                let text = wrapped_part(&text);
                let resolver = side.loaded.builder.resolver_mut();
                resolver.clear_local();
                let model = tessera_core::build_model_from_text(resolver, &text, Default::default())?;
                // the part under review changes with its painting and differs from a side to the other
                side.loaded.builder.forget("reviewed-part.dat");
                r.forget_part("reviewed-part.dat");
                r.build_scene(&mut side.loaded.builder, &side.loaded.colors, &model)?
            } else {
                let mut model = side.loaded.model.clone();
                // what is the same on both sides goes grey: a yellow brick is not an amber one
                if self.coloured {
                    model.instances.iter_mut().for_each(|i| i.color = PART_COLOR);
                }
                for (i, rgb) in paint {
                    model.instances[*i].color = 0x200_0000 | *rgb as i32;
                }
                if self.isolate {
                    let mut n = 0;
                    model.instances.retain(|_| {
                        n += 1;
                        kept.iter().any(|(k, _)| *k == n - 1)
                    });
                }
                model.groups = group_instances(&model.instances);
                // the two sides may carry different parts under one name: none comes from the other's upload
                model.groups.iter().for_each(|g| r.forget_part(&g.part));
                r.build_scene(&mut side.loaded.builder, &side.loaded.colors, &model)?
            });
        }
        Ok(())
    }

    /// Puts both models whole in a picture of `aspect` (width / height).
    fn frame_camera(&mut self, aspect: f32) {
        let scenes: Vec<&Scene> = self.sides.iter().filter_map(|s| s.scene.as_ref()).collect();
        let points: Vec<glam::Vec3> = scenes.iter().flat_map(|s| s.fit_points()).copied().collect();
        self.camera.fit_to_points(&points, aspect);
        // a little air around
        self.camera.distance *= 1.08;
        self.framed = Some(aspect);
    }

    /// Lays out one frame of egui and renders the two pictures it shows.
    pub fn frame(&mut self, ui: &mut UiLayer, r: &mut Renderer, format: wgpu::TextureFormat, raw: egui::RawInput) -> Result<egui::FullOutput, String> {
        self.build_scenes(r)?;
        let ctx = ui.ctx.clone();
        let ids = [window::picture(&mut self.textures[0], ui, r, format), window::picture(&mut self.textures[1], ui, r, format)];
        let mut sizes = [(1u32, 1u32); 2];
        let shell = &mut ui.state.shell;
        let output = ctx.run_ui(raw, |root| {
            self.keys(root.ctx());
            tessera_studio_ui::shell::bar(root, shell, None);
            self.controls(root);
            self.list(root);
            sizes = self.views(root, ids);
        });
        if std::mem::take(&mut self.closing) {
            ui.state.shell.open_file = self.back.clone();
        }
        let aspect = sizes[0].0 as f32 / sizes[0].1.max(1) as f32;
        if !self.moved && self.framed.is_none_or(|a| (a - aspect).abs() > 0.01) {
            self.frame_camera(aspect);
        }
        for (i, (side, size)) in self.sides.iter().zip(sizes).enumerate() {
            let Some(scene) = &side.scene else { continue };
            let Some(picture) = &mut self.textures[i] else { continue };
            let view = View { scene, camera: &self.camera, rect: None, backdrop: None };
            picture.render(ui, r, size, BACKGROUND, &[view]);
        }
        Ok(output)
    }

    /// ↑ ↓: the difference before and after; Space: the other side (in the blink view it stops on it); F: frame.
    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let pressed = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        if pressed(egui::Key::ArrowDown) {
            self.step(1);
        }
        if pressed(egui::Key::ArrowUp) {
            self.step(-1);
        }
        if pressed(egui::Key::Space) {
            // to a cross fade showing one side whole, then the other
            self.fade = if self.layout == Layout::Fade && self.fade > 0.5 { 0.0 } else { 1.0 };
            self.layout = Layout::Fade;
        }
        if pressed(egui::Key::F) {
            self.moved = false;
            self.framed = None;
        }
    }

    fn controls(&mut self, root: &mut egui::Ui) {
        egui::Panel::top("review_controls").show(root, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for (layout, key) in [(Layout::Side, "review.side"), (Layout::Fade, "review.fade"), (Layout::Wipe, "review.wipe"), (Layout::Blink, "review.blink")] {
                    if layout_button(ui, layout, self.layout == layout, &t(key)).clicked() {
                        self.layout = layout;
                    }
                }
                ui.separator();
                // the counts are filters: a click hides that status from the list and the pictures
                for (status, key) in [(Status::Added, "compare.n_added"), (Status::Removed, "compare.n_removed"), (Status::Changed, "compare.n_changed")] {
                    let n = self.entries.iter().filter(|e| e.status == status).count();
                    let i = index_of(status);
                    let text = egui::RichText::new(tn(key, n, &[])).color(rgb(colour_of(status)));
                    if ui.selectable_label(!self.hidden[i], text).clicked() {
                        self.hidden[i] = !self.hidden[i];
                        self.sides.iter_mut().for_each(|s| s.scene = None);
                    }
                }
                ui.separator();
                if ui.checkbox(&mut self.coloured, t("review.colour")).changed() {
                    self.sides.iter_mut().for_each(|s| s.scene = None);
                }
                if ui.toggle_value(&mut self.isolate, t("review.isolate")).changed() {
                    self.sides.iter_mut().for_each(|s| s.scene = None);
                }
                if ui.button(t("review.swap")).clicked() {
                    self.swap();
                }
                match self.layout {
                    Layout::Fade => {
                        ui.separator();
                        ui.label(t("review.reference"));
                        ui.add(egui::Slider::new(&mut self.fade, 0.0..=1.0).show_value(false));
                        ui.label(t("review.proposal"));
                    }
                    Layout::Wipe => {
                        ui.separator();
                        ui.selectable_value(&mut self.wipe_vertical, false, t("review.left_right"));
                        ui.selectable_value(&mut self.wipe_vertical, true, t("review.top_bottom"));
                    }
                    _ => {}
                }
                if self.back.is_some() {
                    ui.separator();
                    self.closing |= ui.button(t("review.close")).clicked();
                }
            });
            ui.add_space(2.0);
        });
    }

    fn list(&mut self, root: &mut egui::Ui) {
        egui::Panel::right("review_list").default_size(300.0).show(root, |ui| {
            if self.is_part {
                ui.label(egui::RichText::new(t("review.header")).strong());
                egui::Grid::new("review_header").num_columns(3).show(ui, |ui| {
                    for row in &self.header {
                        use tessera_core::compare::Field;
                        ui.weak(t(match row.field {
                            Field::Description => "review.description",
                            Field::Bfc => "review.bfc",
                            Field::Category => "review.category",
                            Field::History => "review.history",
                        }));
                        ui.label(&row.proposal);
                        if row.reference == row.proposal {
                            ui.weak(t("review.same"));
                        } else {
                            ui.label(egui::RichText::new(ta("review.was", &[&row.reference])).color(rgb(AMBER)));
                        }
                        ui.end_row();
                    }
                });
                ui.separator();
            }
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(t("review.differences")).strong());
                let listed: Vec<usize> = (0..self.entries.len()).filter(|&i| self.listed(&self.entries[i])).collect();
                let at = self.selected.and_then(|i| listed.iter().position(|&k| k == i)).map_or(0, |p| p + 1);
                ui.weak(format!("{at} / {}", listed.len()));
                for (label, tip, step) in [("‹", t("review.previous"), -1), ("›", t("review.next"), 1)] {
                    if ui.add_enabled(!listed.is_empty(), egui::Button::new(label)).on_hover_text(tip).clicked() {
                        self.step(step);
                    }
                }
            });
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(t("review.search")).desired_width(f32::INFINITY));
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.entries.is_empty(), egui::Button::new(t("review.copy_report"))).clicked() {
                    ui.ctx().copy_text(self.report());
                }
                let line = self.selected.and_then(|i| self.entries.get(i)).and_then(|e| e.line).filter(|_| self.back.is_some());
                if ui.add_enabled(line.is_some(), egui::Button::new(t("review.open_line"))).on_hover_text(t("review.open_line_hint")).clicked() {
                    *OPEN_AT_LINE.lock().unwrap() = line;
                    self.closing = true;
                }
            });
            if self.entries.is_empty() {
                ui.weak(t("review.none"));
            }
            let mut chosen = None;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let mut group = "";
                for (i, e) in self.entries.iter().enumerate().filter(|(_, e)| self.listed(e)) {
                    if !e.group.is_empty() && e.group != group {
                        group = &e.group;
                        ui.label(egui::RichText::new(group).strong());
                    }
                    let mark = match e.status {
                        Status::Added => "+",
                        Status::Removed => "−",
                        Status::Changed => "~",
                    };
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(mark).monospace().color(rgb(colour_of(e.status))));
                        if ui.selectable_label(self.selected == Some(i), &e.label).clicked() {
                            chosen = Some(i);
                        }
                        ui.weak(&e.detail);
                    });
                }
            });
            if let Some(i) = chosen {
                self.select(i);
            }
        });
    }

    fn select(&mut self, i: usize) {
        self.selected = Some(i);
        self.moved = true;
        if let Some(e) = self.entries.get(i) {
            self.camera.target = e.at;
        }
    }

    /// The pictures, and the camera worked with the pointer over them. Gives the size in pixels
    /// each picture is to be rendered at.
    fn views(&mut self, root: &mut egui::Ui, ids: [egui::TextureId; 2]) -> [(u32, u32); 2] {
        let mut sizes = [(1, 1); 2];
        egui::CentralPanel::default().show(root, |ui| {
            let area = ui.available_rect_before_wrap();
            let ppp = ui.ctx().pixels_per_point();
            let px = |r: egui::Rect| ((r.width() * ppp).round().max(1.0) as u32, (r.height() * ppp).round().max(1.0) as u32);
            let response = ui.allocate_rect(area, egui::Sense::click_and_drag());
            let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            let painter = ui.painter_at(area);
            let name = |at: egui::Pos2, anchor: egui::Align2, side: usize| {
                let text = format!("{} · {}", t(if side == 0 { "review.reference" } else { "review.proposal" }), self.sides[side].name);
                painter.text(at, anchor, text, egui::FontId::proportional(12.0), egui::Color32::from_gray(160));
            };
            let white = egui::Color32::WHITE;
            let mut handle = None;
            let mut shown = area;
            match self.layout {
                Layout::Side => {
                    let w = (area.width() - 6.0) / 2.0;
                    for i in 0..2 {
                        let r = egui::Rect::from_min_size(egui::pos2(area.min.x + i as f32 * (w + 6.0), area.min.y), egui::vec2(w, area.height()));
                        painter.image(ids[i], r, whole, white);
                        name(r.min + egui::vec2(10.0, 8.0), egui::Align2::LEFT_TOP, i);
                        sizes[i] = px(r);
                        shown = r;
                    }
                }
                Layout::Fade => {
                    sizes = [px(area); 2];
                    painter.image(ids[0], area, whole, white);
                    painter.image(ids[1], area, whole, egui::Color32::from_white_alpha((self.fade * 255.0) as u8));
                }
                Layout::Wipe => {
                    sizes = [px(area); 2];
                    let cut = if self.wipe_vertical { area.min.y + area.height() * self.wipe } else { area.min.x + area.width() * self.wipe };
                    let mut first = area;
                    let mut second = area;
                    let mut uv = [whole, whole];
                    if self.wipe_vertical {
                        first.max.y = cut;
                        second.min.y = cut;
                        uv[0].max.y = self.wipe;
                        uv[1].min.y = self.wipe;
                    } else {
                        first.max.x = cut;
                        second.min.x = cut;
                        uv[0].max.x = self.wipe;
                        uv[1].min.x = self.wipe;
                    }
                    painter.image(ids[0], first, uv[0], white);
                    painter.image(ids[1], second, uv[1], white);
                    let amber = rgb(AMBER);
                    let at = if self.wipe_vertical { egui::pos2(area.right() - 40.0, cut) } else { egui::pos2(cut, area.bottom() - 40.0) };
                    let line = if self.wipe_vertical { [egui::pos2(area.left(), cut), egui::pos2(area.right(), cut)] } else { [egui::pos2(cut, area.top()), egui::pos2(cut, area.bottom())] };
                    painter.line_segment(line, egui::Stroke::new(2.0, amber));
                    painter.circle_filled(at, 12.0, amber);
                    name(area.min + egui::vec2(10.0, 8.0), egui::Align2::LEFT_TOP, 0);
                    if self.wipe_vertical {
                        name(area.left_bottom() + egui::vec2(10.0, -8.0), egui::Align2::LEFT_BOTTOM, 1);
                    } else {
                        name(area.right_top() + egui::vec2(-10.0, 8.0), egui::Align2::RIGHT_TOP, 1);
                    }
                    handle = Some((at, cut));
                }
                Layout::Blink => {
                    sizes = [px(area); 2];
                    let now = ui.input(|i| i.time);
                    let i = (now / BLINK) as usize % 2;
                    painter.image(ids[i], area, whole, white);
                    name(area.min + egui::vec2(10.0, 8.0), egui::Align2::LEFT_TOP, i);
                    ui.ctx().request_repaint();
                }
            }
            painter.text(area.center_bottom() + egui::vec2(0.0, -10.0), egui::Align2::CENTER_BOTTOM, t("review.keys"), egui::FontId::proportional(11.0), egui::Color32::from_gray(140));
            // the handle of the wipe, else the camera
            let held = egui::Id::NULL.with("review_wipe");
            if let Some((at, cut)) = handle {
                if response.drag_started() {
                    let near = response.interact_pointer_pos().is_some_and(|p| {
                        let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
                        origin.distance(at) < 18.0 || (if self.wipe_vertical { origin.y - cut } else { origin.x - cut }).abs() < 8.0
                    });
                    ui.data_mut(|d| d.insert_temp(held, near));
                }
            }
            let wiping = handle.is_some() && ui.data(|d| d.get_temp::<bool>(held)).unwrap_or(false);
            if response.dragged() {
                let delta = response.drag_delta();
                if wiping {
                    if let Some(p) = response.interact_pointer_pos() {
                        self.wipe = if self.wipe_vertical { (p.y - area.min.y) / area.height() } else { (p.x - area.min.x) / area.width() }.clamp(0.0, 1.0);
                    }
                } else if response.dragged_by(egui::PointerButton::Primary) {
                    self.moved = true;
                    self.camera.orbit(-delta.x * 0.008, delta.y * 0.008);
                } else {
                    self.moved = true;
                    self.camera.pan(delta.x * ppp / shown.height().max(1.0), delta.y * ppp / shown.height().max(1.0));
                }
            }
            if response.drag_stopped() {
                ui.data_mut(|d| d.remove_temp::<bool>(held));
            }
            if response.hovered() {
                let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
                if scroll != 0.0 || pinch != 1.0 {
                    self.moved = true;
                    self.camera.zoom((-scroll * 0.002).exp() / pinch);
                }
            }
        });
        sizes
    }

    /// Where the selected difference is on a view of `rect` (for tests of the camera).
    pub fn on_screen(&self, rect: [f32; 4]) -> Option<[f32; 2]> {
        let e = self.entries.get(self.selected?)?;
        project(&self.camera, rect, [f64::from(e.at.x), f64::from(-e.at.y), f64::from(-e.at.z)])
    }
}

fn rgb(c: u32) -> egui::Color32 {
    egui::Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn index_of(status: Status) -> usize {
    match status {
        Status::Added => 0,
        Status::Removed => 1,
        Status::Changed => 2,
    }
}

/// A mode of the display, with its small drawing before the name.
fn layout_button(ui: &mut egui::Ui, layout: Layout, on: bool, name: &str) -> egui::Response {
    let ink = if on { rgb(AMBER) } else { ui.visuals().text_color() };
    let galley = ui.painter().layout_no_wrap(name.to_string(), egui::FontId::proportional(13.0), ink);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(galley.size().x + 40.0, 26.0), egui::Sense::click());
    if on {
        ui.painter().rect_filled(rect, 6.0, rgb(AMBER).gamma_multiply(0.18));
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, ui.visuals().widgets.hovered.bg_fill);
    }
    let p = ui.painter();
    let c = egui::pos2(rect.left() + 16.0, rect.center().y);
    let st = egui::Stroke::new(1.3, ink);
    let r = |dx: f32, w: f32| egui::Rect::from_center_size(c + egui::vec2(dx, 0.0), egui::vec2(w, 9.0));
    match layout {
        Layout::Side => {
            p.rect_stroke(r(-3.5, 6.0), 1.0, st, egui::StrokeKind::Middle);
            p.rect_stroke(r(3.5, 6.0), 1.0, st, egui::StrokeKind::Middle);
        }
        Layout::Fade => {
            p.rect_stroke(r(-2.0, 9.0), 1.0, st, egui::StrokeKind::Middle);
            p.rect_filled(r(2.0, 9.0), 1.0, ink.gamma_multiply(0.45));
        }
        Layout::Wipe => {
            p.rect_stroke(r(0.0, 13.0), 1.0, st, egui::StrokeKind::Middle);
            p.line_segment([c + egui::vec2(0.0, -4.5), c + egui::vec2(0.0, 4.5)], st);
        }
        Layout::Blink => {
            p.rect_stroke(r(0.0, 13.0), 1.0, st, egui::StrokeKind::Middle);
            p.circle_filled(c, 2.0, ink);
        }
    }
    p.galley(egui::pos2(rect.left() + 28.0, rect.center().y - galley.size().y / 2.0), galley, ink);
    response
}

fn model_entry(sides: &[Side; 2], d: &Difference) -> Entry {
    let (a, b) = (d.reference.map(|i| &sides[0].loaded.model.instances[i]), d.proposal.map(|i| &sides[1].loaded.model.instances[i]));
    let (side, piece) = match b {
        Some(p) => (&sides[1], p),
        None => (&sides[0], a.expect("a difference has a side")),
    };
    let colour = |c: i32| side.loaded.colors.get(&c).map_or_else(|| c.to_string(), |d| d.name.replace('_', " "));
    let detail = match (d.status, a, b) {
        (Status::Added, ..) => t("compare.added"),
        (Status::Removed, ..) => t("compare.removed"),
        (Status::Changed, Some(a), Some(b)) => {
            let at = |m: &[f64; 12]| [m[3], m[7], m[11]];
            let moved = at(&a.matrix).iter().zip(at(&b.matrix)).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt();
            let turned = [0, 1, 2, 4, 5, 6, 8, 9, 10].iter().any(|&i| (a.matrix[i] - b.matrix[i]).abs() > 1e-4);
            let mut what = Vec::new();
            if moved > tessera_core::compare::TOLERANCE {
                what.push(ta("compare.moved", &[&format!("{moved:.0}")]));
            }
            if turned {
                what.push(t("compare.turned"));
            }
            if a.color != b.color {
                what.push(ta("compare.recoloured", &[&colour(a.color), &colour(b.color)]));
            }
            what.join(" · ")
        }
        _ => String::new(),
    };
    let group = side.loaded.model.nodes.get(piece.node).map(|n| n.name.clone()).unwrap_or_default();
    Entry {
        status: d.status,
        group,
        label: format!("{} · {}", piece.part.trim_end_matches(".dat"), colour(piece.color)),
        detail,
        at: world([piece.matrix[3], piece.matrix[7], piece.matrix[11]]),
        line: None,
    }
}

/// The two documents of a comparison from files: the reference is a path, or `library` for the
/// library's part of the same name.
#[cfg(not(target_arch = "wasm32"))]
pub fn read(reference: &str, proposal: &std::path::Path, ldraw: &std::path::Path) -> Result<(Document, Document, bool), String> {
    let document = |p: &std::path::Path| -> Result<Document, String> {
        let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
        Ok(Document { name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), text: String::from_utf8_lossy(&bytes).into_owned() })
    };
    let proposed = document(proposal)?;
    let parts = crate::modes::is_part_file(&proposed.name);
    let against = if reference == "library" {
        if !parts {
            return Err(t("review.library_parts_only"));
        }
        let name = proposed.name.to_lowercase();
        let file = ["parts", "p"].iter().map(|d| ldraw.join(d).join(&name)).find(|f| f.is_file()).ok_or_else(|| ta("review.not_in_library", &[&name]))?;
        Document { name: t("review.official"), ..document(&file)? }
    } else {
        let file = std::path::Path::new(reference);
        if crate::modes::is_part_file(reference) != parts {
            return Err(t("review.same_kind"));
        }
        document(file)?
    };
    Ok((against, proposed, parts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_lines_named_are_painted() {
        let text = "0 A\n4 16 0 0 0 1 0 0 1 0 1 0 0 1\n2 24 0 0 0 1 0 0";
        assert_eq!(painted(text, &[(2, GREEN)]), "0 A\n4 0x23DBB61 0 0 0 1 0 0 1 0 1 0 0 1\n2 24 0 0 0 1 0 0");
    }

    #[test]
    fn two_models_are_listed_by_what_came_and_went() {
        let mem = tessera_core::MemSource::new();
        mem.add("parts/a.dat", "0 A\n");
        let lib = Library::Mem { mem, colors: Default::default() };
        let doc = |t: &str| Document { name: "m.ldr".into(), text: t.into() };
        let a = "1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\n";
        let b = "1 4 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\n1 1 40 0 0 1 0 0 0 1 0 0 0 1 a.dat\n";
        let mut c = Compare::new(&lib, doc(a), doc(b), false).unwrap();
        assert_eq!(c.differences(), 1);
        assert_eq!(c.sides[1].paint, [(1, GREEN)]);
        c.select(0);
        assert_eq!(c.camera.target, glam::Vec3::new(40.0, 0.0, 0.0));
        // the other way round, what came has gone
        c.swap();
        assert_eq!((c.sides[0].paint.clone(), c.sides[1].paint.len()), (vec![(1, RED)], 0));
        assert!(c.report().contains("- "));
        c.hidden[1] = true;
        assert_eq!(c.report().lines().count(), 1);
    }
}
