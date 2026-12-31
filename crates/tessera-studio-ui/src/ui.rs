//! The egui layer: layout and painting, shared by the window and the offscreen capture.

use tessera_core::ModelData;
use std::collections::HashMap;

/// The pieces of one reference in one colour placed directly in one sub-model: a line of the tree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartGroup {
    /// The sub-model it hangs off.
    pub node: usize,
    pub part: String,
    pub color: i32,
    /// The instances, by id.
    pub ids: Vec<u32>,
}

/// What the panels show about the loaded model.
#[derive(Default)]
pub struct ModelInfo {
    pub name: String,
    pub instances: usize,
    pub groups: usize,
    pub step_count: u32,
    /// (part, count), most used first.
    pub parts: Vec<(String, usize)>,
    /// Sub-models referenced but defined nowhere.
    pub missing: Vec<String>,
    /// Parts the library does not have (nothing is drawn at their places).
    pub missing_parts: Vec<crate::problems::MissingPart>,
    /// The sub-model tree.
    pub nodes: Vec<crate::tree::TreeNode>,
    /// The unofficial parts of the model, and how many times they are placed.
    pub unofficial: std::collections::HashSet<String>,
    pub unofficial_count: usize,
    /// The chapters of the build (the blocks of the model, as in the instructions): name, first and last step.
    pub chapters: Vec<(String, u32, u32)>,
    /// The lines of pieces of the tree: by sub-model, most numerous first.
    pub part_rows: Vec<PartGroup>,
    /// The pieces (instance ids) of each sub-model, the ones placed in it included.
    pub node_ids: Vec<Vec<u32>>,
    /// Colour code -> (0xRRGGBB, name), for the colours the model uses.
    pub colors: HashMap<i32, (u32, String)>,
    /// Part -> description, for the references the model uses.
    pub part_names: HashMap<String, String>,
}

impl ModelInfo {
    /// Tells the colours and the descriptions the tree shows: the library's to say.
    pub fn describe(&mut self, table: &tessera_core::colors::ColorTable, mut description: impl FnMut(&str) -> Option<String>) {
        for g in &self.part_rows {
            self.colors.entry(g.color).or_insert_with(|| match table.get(&g.color) {
                Some(c) => (c.value, c.name.replace('_', " ")),
                None if (0x200_0000..0x300_0000).contains(&g.color) => (g.color as u32 & 0xff_ffff, format!("#{:06X}", g.color as u32 & 0xff_ffff)),
                None => (0x808080, g.color.to_string()),
            });
            if !self.part_names.contains_key(&g.part) {
                let text = description(&g.part).unwrap_or_default();
                self.part_names.insert(g.part.clone(), text.split_whitespace().collect::<Vec<_>>().join(" "));
            }
        }
    }

    /// Counts the unofficial parts, `is` telling which they are (the library's to say).
    pub fn mark_unofficial(&mut self, m: &ModelData, mut is: impl FnMut(&str) -> bool) {
        self.unofficial = self.parts.iter().map(|p| p.0.as_str()).filter(|p| is(p)).map(String::from).collect();
        self.unofficial_count = 0;
        self.nodes.iter_mut().for_each(|n| n.unofficial = 0);
        for inst in m.instances.iter().filter(|i| self.unofficial.contains(&i.part)) {
            self.unofficial_count += 1;
            let mut at = Some(inst.node);
            while let Some(node) = at.and_then(|i| self.nodes.get_mut(i)) {
                node.unofficial += 1;
                at = node.parent;
            }
        }
    }

    pub fn new(m: &ModelData) -> ModelInfo {
        let mut count: HashMap<&str, usize> = HashMap::new();
        for g in &m.groups {
            if !m.primitives.contains(&g.part) {
                *count.entry(&g.part).or_default() += g.ids.len();
            }
        }
        let mut parts: Vec<(String, usize)> = count.into_iter().map(|(p, n)| (p.to_string(), n)).collect();
        parts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let nodes = crate::tree::TreeNode::from_model(m);
        let mut node_ids = vec![Vec::new(); nodes.len()];
        let mut by_group: HashMap<(usize, &str, i32), Vec<u32>> = HashMap::new();
        for inst in m.instances.iter().filter(|i| m.is_piece(i)) {
            by_group.entry((inst.node, inst.part.as_str(), inst.color)).or_default().push(inst.id);
            let mut at = Some(inst.node);
            while let Some(list) = at.and_then(|n| node_ids.get_mut(n)) {
                list.push(inst.id);
                at = nodes.get(at.unwrap_or(0)).and_then(|n| n.parent);
            }
        }
        let mut part_rows: Vec<PartGroup> = by_group.into_iter().map(|((node, part, color), ids)| PartGroup { node, part: part.to_string(), color, ids }).collect();
        part_rows.sort_by(|a, b| a.node.cmp(&b.node).then_with(|| b.ids.len().cmp(&a.ids.len())).then_with(|| a.part.cmp(&b.part)).then_with(|| a.color.cmp(&b.color)));
        ModelInfo {
            name: m.name.clone(),
            instances: m.piece_count(),
            groups: m.groups.len(),
            step_count: m.step_count,
            parts,
            missing: m.missing.clone(),
            missing_parts: Vec::new(),
            unofficial: Default::default(),
            unofficial_count: 0,
            nodes,
            part_rows,
            node_ids,
            colors: HashMap::new(),
            part_names: HashMap::new(),
            chapters: tessera_core::notice::chapters(m, tessera_stage::NoticeLayout::default().min_chapter_steps).into_iter().map(|c| (c.name, c.first_step, c.last_step)).collect(),
        }
    }
}

/// Everything the user can change from the panels.
pub struct UiState {
    /// Current build step, `1..=step_count`; `step_count` means "the whole model".
    pub step: u32,
    pub playing: bool,
    /// Steps per second while playing.
    pub speed: f32,
    pub filter: String,
    /// The Parts panel: rows or squares, and the pictures of the parts.
    pub parts_view: crate::model_panels::PartsView,
    /// The Parts panel asked for its list as a file (false: copied, true: saved), until the mode answers.
    pub parts_export: Option<bool>,
    /// Sky, ground and lights (the "Setting and lighting" panel).
    pub stage: crate::stage_panel::StageUi,
    /// The camera and the view's rectangle, set by the window before each layout, for the light icons.
    pub gizmo_view: Option<crate::light_gizmos::GizmoView>,
    /// While a composition or a transition is shown: the views to draw the gizmos in, each with the rectangle it is cut to
    /// (physical pixels). Display only: nothing can be grabbed there.
    pub gizmo_overlays: Vec<(crate::light_gizmos::GizmoView, [f32; 4], Option<usize>)>,
    pub problems: crate::problems::Problems,
    /// The aim target under the cursor (index into `aim::targets`), lit up while aiming.
    pub aim_hover: Option<usize>,
    /// The light handle being used (highlighted).
    /// What is selected in the 3D view (a light's or a shooting camera's handle) and its gizmo.
    pub gizmo: crate::gizmo::GizmoCtl,
    /// The animation of the scene.
    pub timeline: crate::timeline_ui::TimelineUi,
    /// The movable panels.
    pub dock: crate::dock::Dock,
    /// The shooting cameras (separate from the view camera) and how pictures are taken.
    pub shots: crate::shots::ShotUi,
    /// The sub-model selected in the model tree.
    pub tree: crate::tree::TreeState,
    /// The frame around the modes (menus, mode selector); off unless a host turns it on.
    pub shell: crate::shell::Shell,
    /// The View chip of the 3D area.
    pub view: crate::view_menu::ViewMenu,
    /// The message at the bottom of the window (LDraw version at start-up...).
    pub toast: crate::toast::Toast,
    /// A banner over the 3D area that the mode in charge asks for (a draft found beside the model).
    pub banner: Option<crate::banner::BannerAsk>,
    /// The window that exports a `.tsra` archive.
    pub archive: crate::archive_ui::ArchiveUi,
    /// The viewer has shown this document: the staging, cameras and animation in here are its own.
    pub composed: bool,
    /// The window of File > Import elements.
    pub exchange: crate::exchange_ui::ExchangeUi,
    pub export_elements: crate::export_ui::ExportUi,
    /// Light and camera icons and the arrows and rings of the selected one in the 3D view (off for a clean preview).
    pub show_gizmos: bool,
    acc: f32,
}

impl UiState {
    pub fn new(step_count: u32) -> UiState {
        UiState { step: step_count.max(1), playing: false, speed: 6.0, filter: String::new(), parts_view: Default::default(), parts_export: None, stage: Default::default(), gizmo_view: None, gizmo_overlays: Vec::new(), problems: Default::default(), aim_hover: None, gizmo: Default::default(), timeline: Default::default(), dock: crate::dock::viewer_dock().persist("viewer"), shots: Default::default(), tree: Default::default(), shell: crate::shell::Shell::new(crate::shell::ModeId::Viewer), view: Default::default(), toast: Default::default(), banner: None, archive: Default::default(), composed: false, exchange: Default::default(), export_elements: Default::default(), show_gizmos: true, acc: 0.0 }
    }

    /// Another model is going to be opened in this window: what belonged to the one before (staging, shooting cameras, animation,
    /// what was selected, the archive and the views of a composition) goes, so that the new model starts from its own scene.
    pub fn forget_document(&mut self) {
        self.stage = Default::default();
        self.shots = Default::default();
        self.timeline = Default::default();
        self.gizmo = Default::default();
        self.gizmo_view = None;
        self.gizmo_overlays.clear();
        self.exchange = Default::default();
        self.export_elements = Default::default();
        self.archive = Default::default();
        self.problems = Default::default();
        self.aim_hover = None;
        self.composed = false;
        self.playing = false;
        self.acc = 0.0;
    }

    /// File > Properties: fills the window from the document when it opens, and gives what was typed back to it.
    pub fn sync_properties(&mut self) {
        let p = &mut self.shell.props;
        if !p.open {
            return;
        }
        if !p.loaded {
            p.loaded = true;
            p.edited = false;
            p.meta = self.timeline.s.meta.clone();
            p.editor = self.timeline.s.tl.editor.clone();
            p.model = self.shell.model_name.trim_end_matches(" *").to_string();
            let tl = &self.timeline.s.tl;
            let none = crate::i18n::t("props.none");
            p.contents = vec![
                (crate::i18n::t("props.cameras"), if self.shots.cameras.is_empty() { none.clone() } else { self.shots.cameras.len().to_string() }),
                (crate::i18n::t("props.animation"), if tl.tracks.is_empty() { none } else { crate::i18n::ta("props.animation_value", &[&format!("{:.1}", tl.duration), &tl.tracks.len().to_string()]) }),
                (crate::i18n::t("props.stage"), if self.stage.enabled { self.stage.preset.clone() } else { crate::i18n::t("props.stage_off") }),
                (crate::i18n::t("props.app"), format!("tessera {}", env!("CARGO_PKG_VERSION"))),
            ];
        } else if std::mem::take(&mut p.edited) {
            self.timeline.s.meta = p.meta.clone();
            self.timeline.s.tl.editor = p.editor.clone();
        }
    }

    /// The whole scene (staging, cameras, timeline) as JSON, for a file.
    pub fn scene_json(&self, model: &str) -> String {
        tessera_player::scene_file::SceneFile::capture(&self.stage, &self.shots, &self.timeline.s, Some(model)).to_json()
    }

    /// Puts a scene read from JSON in place of the current staging, cameras and timeline.
    pub fn load_scene_json(&mut self, text: &str) -> Result<(), String> {
        let file = tessera_player::scene_file::SceneFile::from_json(text)?;
        file.apply(&mut self.stage, &mut self.shots, &mut self.timeline.s);
        // the pictures belong to the scene: the ones of the scene before it are not this one's
        self.stage.pictures.clear();
        Ok(())
    }

    /// Reads the picture files the staging's backdrops name from `dir` (where the scene file is): a scene file keeps only their
    /// names. A file that is missing stays missing (the panel says so).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_scene_pictures(&mut self, dir: &std::path::Path) {
        let names: Vec<String> = self.stage.state.walls.iter().filter_map(|w| w.image.as_ref()).map(|i| i.file.clone()).filter(|f| !f.is_empty()).collect();
        for name in names {
            // a name is a file next to the scene, never a path out of its folder
            if std::path::Path::new(&name).components().count() != 1 || self.stage.pictures.contains_key(&name) {
                continue;
            }
            if let Ok(bytes) = std::fs::read(dir.join(&name)) {
                self.stage.pictures.insert(name, std::sync::Arc::new(bytes));
            }
        }
        self.stage.changed = true;
    }

    /// Writes the picture files the backdrops use into `dir`, next to the scene file (not over a file that already holds the same bytes).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn write_scene_pictures(&self, dir: &std::path::Path) -> Result<(), String> {
        for (name, bytes) in tessera_player::archive::used_pictures(&self.stage.state, &self.stage.pictures) {
            if std::path::Path::new(&name).components().count() != 1 {
                continue;
            }
            let path = dir.join(&name);
            if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
                crate::platform::write_file(&path, &bytes[..]).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
        Ok(())
    }

    /// The window of File > Import elements, and what follows an import: nothing selected may point at what is gone.
    fn import_window(&mut self, ctx: &egui::Context) {
        let Some(done) = self.exchange.window(ctx, &mut self.stage, &mut self.shots, &mut self.timeline.s) else { return };
        self.gizmo.release();
        self.gizmo.selected = None;
        self.timeline.forget_selection();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = done.dir.as_deref().filter(|_| done.stage) {
            self.read_scene_pictures(dir);
        }
        let message = crate::i18n::ta("exchange.done", &[&done.name]);
        self.toast.show(message.clone());
        self.shots.status = message;
    }

    /// One part of the scene as the text of a file of its own (see `tessera_player::exchange`).
    pub fn part_json(&self, model: &str, kind: tessera_player::exchange::PartKind) -> Option<String> {
        use tessera_player::archive::{Archive, Include};
        use tessera_player::exchange::PartKind;
        let include = Include { model: false, stage: kind == PartKind::Stage, cameras: kind == PartKind::Cameras, animation: kind == PartKind::Animation, notice: false, lights: kind == PartKind::Stage, compositions: kind == PartKind::Stage };
        Archive::capture(model, Some(model), None, None, &self.stage, &self.shots, &self.timeline.s, include).part_json(kind)
    }

    /// The step to hand to the renderer (`None` = everything).
    pub fn step_option(&self, step_count: u32) -> Option<u32> {
        (self.step < step_count).then_some(self.step)
    }
}

/// Result of laying the UI out for one frame.
pub struct Frame {
    pub output: egui::FullOutput,
    /// Free area left for the 3D view, in egui points: x, y, width, height.
    pub viewport: [f32; 4],
}

pub struct UiLayer {
    pub ctx: egui::Context,
    renderer: egui_wgpu::Renderer,
    pub state: UiState,
}

impl UiLayer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, step_count: u32) -> UiLayer {
        UiLayer {
            ctx: egui::Context::default(),
            renderer: egui_wgpu::Renderer::new(device, format, egui_wgpu::RendererOptions::default()),
            state: {
                #[allow(unused_mut)]
                let mut state = UiState::new(step_count);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    state.view.invert_look = crate::config::Settings::load().invert_look;
                }
                state
            },
        }
    }

    /// Lays the panels out and returns what to paint plus the area left for the 3D view.
    pub fn run(&mut self, input: egui::RawInput, info: &ModelInfo) -> Frame {
        let state = &mut self.state;
        let mut viewport = [0.0; 4];
        let output = self.ctx.run_ui(input, |ui| {
            crate::perf::overlay(ui.ctx());
            if state.shell.model_name.is_empty() {
                state.shell.model_name.clone_from(&info.name);
            }
            crate::shell::bar(ui, &mut state.shell, Some(&mut state.dock));
            state.toast.draw(ui.ctx());
            state.archive.window(ui.ctx());
            state.sync_properties();
            state.import_window(ui.ctx());
            state.export_elements.window(ui.ctx(), &state.stage, &state.shots, &state.timeline.s);
            state.timeline.poll_finished();
            let dt = ui.input(|i| i.stable_dt).min(0.1);
            if state.playing {
                state.acc += dt * state.speed;
                while state.acc >= 1.0 {
                    state.acc -= 1.0;
                    if state.step >= info.step_count {
                        state.step = 1;
                    } else {
                        state.step += 1;
                    }
                }
                ui.request_repaint();
            }

            crate::topbar::actions(ui, "top", |ui| {
                if !state.shell.enabled {
                    crate::topbar::title(ui, &info.name);
                    crate::topbar::separator(ui);
                }
            });

            egui::Panel::bottom("status").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(crate::i18n::t("view.hint"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), crate::perf::status_item);
                });
            });

            state.timeline.global_undo_keys = true;
            if state.dock.is_open("timeline") {
                let selected = state.gizmo.selected;
                state.timeline.bottom_panel(ui, &mut state.stage, &mut state.shots, selected);
            } else {
                // the panel is closed: the assembly buttons can still change the timeline
                state.timeline.track_history(ui.ctx());
                // but an animation can still be played
                if state.timeline.has_animation() {
                    if state.timeline.player_bar(ui, &state.stage, &state.shots) {
                        state.dock.open("timeline");
                    }
                } else {
                    state.timeline.not_shown();
                }
                state.timeline.history_keys(ui.ctx(), false);
            }

            let mut take_asked = false;
            state.dock.set_badge("problems", info.missing.len() + info.missing_parts.len());
            state.dock.show(ui, |ui, id| match id {
                    "problems" => crate::problems::show(ui, info, &mut state.problems, &mut state.view),
                    "model" => crate::model_panels::model(ui, info, &mut state.timeline.s),
                    "steps" => steps_section(ui, &mut state.step, &mut state.playing, info),
                    "tree" => crate::model_panels::tree(ui, info, &mut state.tree),
                    "parts" => crate::model_panels::parts(ui, info, &mut state.filter, &mut state.parts_view, &mut state.parts_export),
                    // the assembly is the model's: its parts flying in or apart, animated under the Model layer of the timeline
                    "assembly" => crate::assembly_panel::show(&mut state.timeline.s, ui),
                    "setting" => {
                        crate::stage_panel::show(&mut state.stage, ui);
                    }
                    "lights" => {
                        crate::stage_panel::show_lights(&mut state.stage, ui, state.gizmo.selected_light().map(|h| h.light()));
                    }
                    "cameras" => {
                        take_asked |= crate::shots::show(&mut state.shots, ui);
                    }
                    "capture" => crate::shots::take_panel(&mut state.shots, &state.stage.state.compositions, ui),
                    "composition" => {
                        crate::compose_ui::show(&mut state.stage, &mut state.shots, &mut state.timeline, ui);
                    }
                    "pois" => {
                        let picked = match state.gizmo.selected { Some(crate::gizmo::Anchor::Poi(i)) => Some(i), _ => None };
                        if let Some(i) = crate::shots::show_pois(&mut state.shots, ui, &mut state.stage.state, state.gizmo_view, &mut state.view, picked) {
                            state.gizmo.poi_removed(i);
                        }
                    }
                    // the timeline is the panel along the bottom
                    _ => {}
            });

            let r = ui.available_rect_before_wrap();
            viewport = [r.min.x, r.min.y, r.width(), r.height()];
            if let Some(b) = &mut state.banner {
                b.clicked = crate::banner::banner(ui.ctx(), r, crate::banner::Tone::Draft, &b.title, &b.text, &b.buttons, b.primary);
            }
            crate::busy::bar(ui.ctx(), r);
            state.view.composition = state.shots.looking_comp.as_ref().and_then(|id| state.stage.state.compositions.iter().find(|c| c.id == *id)).map(|c| c.name.clone());
            state.view.compositions = state.stage.state.compositions.iter().map(|c| (c.id.clone(), c.name.clone(), state.shots.looking_comp.as_deref() == Some(c.id.as_str()))).collect();
            state.view.show(ui, r, Some(&state.shots));
            // The split screen's cells: each named after its camera.
            {
                let ppp = ui.ctx().pixels_per_point();
                for (name, c) in &state.shots.cell_labels {
                    let p = egui::pos2(c[0] / ppp + 8.0, c[1] / ppp + 6.0);
                    ui.painter_at(r).text(p, egui::Align2::LEFT_TOP, name, egui::FontId::proportional(13.0), egui::Color32::from_rgb(255, 190, 90));
                }
            }
            if take_asked {
                state.dock.open("capture");
            }
            if std::mem::take(&mut state.shots.new_comp) {
                state.dock.open("composition");
            }
            let playing = state.timeline.s.following() && state.timeline.playing;
            crate::compose_ui::handles(ui, r, &mut state.stage, &mut state.shots, crate::pick::model_context(ui.ctx()), playing);
            if let Some(gv) = state.gizmo_view.filter(|_| state.shots.looking_comp.is_none()) {
                let ppp = ui.ctx().pixels_per_point();
                if state.stage.enabled {
                    crate::light_gizmos::draw(&ui.painter_at(r), ppp, &state.stage.state, &gv, state.gizmo.selected_light());
                }
                crate::light_gizmos::draw_cameras(&ui.painter_at(r), ppp, &state.shots.cameras, &gv, state.shots.selected, state.shots.looking, state.shots.aspect(), state.gizmo.selected_camera());
                let aim_targets = crate::aim::targets(&state.stage.state, &gv.ctx, state.stage.enabled, &crate::i18n::t("shots.aim_model"));
                crate::aim::draw_aim_point(&ui.painter_at(r), ppp, &gv);
                crate::aim::draw(&ui.painter_at(r), ppp, &aim_targets, &gv, state.aim_hover.filter(|_| state.shots.aiming), state.shots.aiming);
                crate::problems::markers(ui.ctx(), &ui.painter_at(r), ppp, r, info, &mut state.problems, &gv);
                if state.stage.enabled || state.gizmo.selected_light().is_none() {
                    crate::gizmo::draw(&ui.painter_at(r), ppp, &gv, &state.stage.state, &state.shots.cameras, &state.gizmo);
                }
            }
            // a composition or a transition: the lights and cameras as each of its pictures sees them
            for (gv, clip, own) in &state.gizmo_overlays {
                let area = egui::Rect::from_min_max(egui::pos2(clip[0] / ppp_of(ui), clip[1] / ppp_of(ui)), egui::pos2((clip[0] + clip[2]) / ppp_of(ui), (clip[1] + clip[3]) / ppp_of(ui))).intersect(r);
                let painter = ui.painter_at(area);
                let ppp = ppp_of(ui);
                if state.stage.enabled {
                    crate::light_gizmos::draw(&painter, ppp, &state.stage.state, gv, None);
                }
                crate::light_gizmos::draw_cameras(&painter, ppp, &state.shots.cameras, gv, None, *own, state.shots.aspect(), None);
            }
        });
        Frame { output, viewport }
    }

    /// A picture rendered by the program, to show in the panels. `held`: the one to replace.
    pub fn show_texture(&mut self, device: &wgpu::Device, view: &wgpu::TextureView, held: Option<egui::TextureId>) -> egui::TextureId {
        match held {
            Some(id) => {
                self.renderer.update_egui_texture_from_wgpu_texture(device, view, wgpu::FilterMode::Linear, id);
                id
            }
            None => self.renderer.register_native_texture(device, view, wgpu::FilterMode::Linear),
        }
    }

    /// Applies the texture changes of a frame (new font glyphs, freed images).
    ///
    /// They must be applied for **every** frame egui produced, painted or not: the next frame's
    /// partial updates assume this one's were applied, and egui-wgpu panics on an update to a
    /// texture it has never allocated.
    fn apply_textures(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, delta: &egui::TexturesDelta) {
        for (id, deltas) in &delta.set {
            for d in deltas {
                self.renderer.update_texture(device, queue, *id, d);
            }
        }
    }

    /// For a frame that cannot be drawn (the surface was not ready): keeps egui's textures in step.
    pub fn discard(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, mut output: egui::FullOutput) {
        self.apply_textures(device, queue, &output.textures_delta);
        for id in &output.textures_delta.free {
            self.renderer.free_texture(id);
        }
        output.textures_delta.clear(); // handled: egui's debug check wants it said explicitly
    }

    /// Paints a laid-out frame over `target` (no clearing: the 3D scene is already there).
    pub fn paint(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::TextureView, size_px: [u32; 2], mut output: egui::FullOutput) {
        let ppp = output.pixels_per_point;
        let jobs = self.ctx.tessellate(output.shapes, ppp);
        self.apply_textures(device, queue, &output.textures_delta);
        let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: size_px, pixels_per_point: ppp };
        let mut enc = device.create_command_encoder(&Default::default());
        let extra = self.renderer.update_buffers(device, queue, &mut enc, &jobs, &screen);
        {
            let mut pass = enc
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("egui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                })
                .forget_lifetime();
            self.renderer.render(&mut pass, &jobs, &screen);
        }
        queue.submit(extra.into_iter().chain([enc.finish()]));
        for id in &output.textures_delta.free {
            self.renderer.free_texture(id);
        }
        output.textures_delta.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(ctx: &egui::Context, text: &str) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 100.0))),
            ..Default::default()
        };
        ctx.run_ui(input, |ui| {
            ui.label(text);
        })
    }

    fn staged() -> UiState {
        let mut state = UiState::new(4);
        assert!(state.stage.use_preset("desert"));
        state.stage.enabled = true;
        state.shots.cameras = vec![tessera_stage::ShotCamera::new("cam1", "Front")];
        state.timeline.s.tl.set_key("model/scale", 1.0, 2.0, tessera_timeline::Easing::Linear);
        state
    }

    #[test]
    fn a_scene_written_and_read_again_is_the_same_scene() {
        let state = staged();
        let json = state.scene_json("car");
        let mut other = UiState::new(4);
        other.stage.pictures.insert("old.png".into(), std::sync::Arc::new(vec![1]));
        other.load_scene_json(&json).unwrap();
        assert_eq!(other.scene_json("car"), json);
        assert!(other.stage.pictures.is_empty(), "the pictures of the scene before are gone");
        assert!(other.load_scene_json("not a scene").is_err());
        assert_eq!(other.scene_json("car"), json, "a scene that cannot be read changes nothing");
        for kind in [tessera_player::exchange::PartKind::Stage, tessera_player::exchange::PartKind::Cameras, tessera_player::exchange::PartKind::Animation] {
            assert!(state.part_json("car", kind).is_some(), "{kind:?}");
        }
    }

    #[test]
    fn the_pictures_of_a_scene_stay_in_its_folder() {
        let root = std::env::temp_dir().join(format!("tessera-pictures-{}", std::process::id()));
        let scene = root.join("scene");
        std::fs::create_dir_all(&scene).unwrap();
        std::fs::write(root.join("secret.png"), "outside").unwrap();
        std::fs::write(scene.join("sky.png"), "inside").unwrap();
        let mut state = staged();
        let wall = |file: &str| {
            tessera_stage::WallSpec { image: Some(tessera_stage::WallImage { file: file.into(), ..Default::default() }), ..Default::default() }
        };
        state.stage.state.walls = vec![wall("sky.png"), wall("../secret.png")];
        state.read_scene_pictures(&scene);
        assert_eq!(state.stage.pictures.keys().collect::<Vec<_>>(), ["sky.png"]);
        let out = root.join("copy");
        std::fs::create_dir_all(&out).unwrap();
        state.write_scene_pictures(&out).unwrap();
        assert_eq!(std::fs::read_to_string(out.join("sky.png")).unwrap(), "inside");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Regression: a frame that could not be drawn (surface not ready) used to drop egui's texture
    /// uploads. The next frame, which adds glyphs, then updated a texture that did not exist and
    /// egui-wgpu panicked ("Tried to update a texture that has not been allocated yet").
    #[test]
    fn a_skipped_frame_does_not_break_the_next_one() {
        let Ok((device, queue)) = tessera_render::headless_device() else { return }; // no GPU: skip
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let mut layer = UiLayer::new(&device, format, 1);
        let target = device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: 200, height: 100, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());

        let ctx = layer.ctx.clone();
        let first = run(&ctx, "abc");
        layer.discard(&device, &queue, first); // skipped: surface not ready
        let second = run(&ctx, "abc déjà vu — xyz 123"); // new glyphs: a partial texture update
        layer.paint(&device, &queue, &target, [200, 100], second); // must not panic
    }
}

/// The usable width of a panel (a rail panel is 320 wide, with its margins).
const PANEL_WIDTH: f32 = 296.0;

/// Up to this many steps in a chapter, each has its own pill; beyond, a continuous bar.
const PILLS: u32 = 12;

/// The first and last step of the chapter `step` is in, and its index (the whole build when there are no chapters).
fn chapter_of(info: &ModelInfo, step: u32) -> (usize, u32, u32) {
    match info.chapters.iter().position(|(_, a, b)| (*a..=*b).contains(&step)) {
        Some(i) => (i, info.chapters[i].1, info.chapters[i].2),
        None => (0, 1, info.step_count.max(1)),
    }
}

/// The Build steps panel: the chapter, the step in big figures, first / previous / next / last, and the steps of the
/// chapter as pills or as a bar. (The playing of the build is the assembly's, animated in the timeline.)
fn steps_section(ui: &mut egui::Ui, step_now: &mut u32, playing: &mut bool, info: &ModelInfo) {
    use crate::i18n::{t, ta};
    let last = info.step_count.max(1);
    let before = *step_now;
    let mut step = before.min(last);
    // The panel's own width, capped: a column that fits its content must not follow the room it is offered (it would grow to the window)
    let width = ui.available_width().min(PANEL_WIDTH);
    ui.set_max_width(width);
    let gap = ui.spacing().item_spacing.x;
    if !info.chapters.is_empty() {
        let at = chapter_of(info, step).0;
        ui.label(egui::RichText::new(t("model.chapter_heading")).small().strong().weak());
        ui.horizontal(|ui| {
            let button = |ui: &mut egui::Ui, right: bool, enabled: bool| {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
                let v = ui.style().interact(&resp);
                let color = if enabled { v.fg_stroke.color } else { ui.visuals().weak_text_color().gamma_multiply(0.5) };
                let (c, d) = (rect.center(), if right { 1.0 } else { -1.0 });
                let stroke = egui::Stroke::new(1.6, color);
                ui.painter().line_segment([c + egui::vec2(-2.5 * d, -5.0), c + egui::vec2(2.5 * d, 0.0)], stroke);
                ui.painter().line_segment([c + egui::vec2(2.5 * d, 0.0), c + egui::vec2(-2.5 * d, 5.0)], stroke);
                enabled && resp.on_hover_text(t(if right { "model.chapter_next" } else { "model.chapter_prev" })).clicked()
            };
            let (prev, next) = (at > 0, at + 1 < info.chapters.len());
            if button(ui, false, prev) {
                step = info.chapters[at.saturating_sub(1)].1;
            }
            egui::ComboBox::from_id_salt("chapter").width(width - 2.0 * 26.0 - 2.0 * gap).truncate().selected_text(format!("{} \u{b7} {}", at + 1, info.chapters[at].0)).show_ui(ui, |ui| {
                for (i, (name, a, b)) in info.chapters.iter().enumerate() {
                    if ui.selectable_label(i == at, format!("{} \u{b7} {name}    {a} \u{2013} {b}", i + 1)).clicked() {
                        step = *a;
                    }
                }
            });
            if button(ui, true, next) {
                step = info.chapters[(at + 1).min(info.chapters.len() - 1)].1;
            }
        });
    }
    let (_, first, end) = chapter_of(info, step);
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new(ta("steps.step", &[&step.to_string()])).size(24.0).strong());
        let position = if info.chapters.is_empty() { format!("{step} / {last}") } else { ta("steps.position", &[&(step - first + 1).to_string(), &(end - first + 1).to_string(), &step.to_string(), &last.to_string()]) };
        ui.label(egui::RichText::new(position).size(11.0).weak());
    });
    let size = egui::vec2((width - 3.0 * gap) / 4.0, 30.0);
    ui.horizontal(|ui| {
        let kinds = [(StepIcon::First, step > 1, 1), (StepIcon::Prev, step > 1, step.saturating_sub(1).max(1)), (StepIcon::Next, step < last, (step + 1).min(last)), (StepIcon::Last, step < last, last)];
        for (icon, enabled, to) in kinds {
            let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
            let resp = resp.on_hover_text(t(icon.tip()));
            let v = ui.style().interact(&resp);
            let fill = if enabled { v.weak_bg_fill } else { ui.visuals().faint_bg_color };
            ui.painter().rect(rect, 6.0, fill, v.bg_stroke, egui::StrokeKind::Inside);
            let color = if enabled { v.fg_stroke.color } else { ui.visuals().weak_text_color().gamma_multiply(0.5) };
            icon.paint(ui.painter(), rect.center(), color);
            if enabled && resp.clicked() {
                step = to;
            }
        }
    });
    let count = end - first + 1;
    if count <= PILLS {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let w = (width - 4.0 * (count - 1) as f32) / count as f32;
            for n in first..=end {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 14.0), egui::Sense::click());
                let fill = if n <= step { crate::theme::ACCENT } else { ui.visuals().widgets.inactive.weak_bg_fill };
                ui.painter().rect_filled(egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), 7.0)), 3.0, fill);
                if resp.on_hover_text(ta("steps.step", &[&n.to_string()])).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    step = n;
                }
            }
        });
    } else {
        ui.scope(|ui| {
            ui.spacing_mut().slider_width = width - 8.0;
            crate::widgets::slider(ui, egui::Slider::new(&mut step, first..=end).show_value(false).trailing_fill(true));
        });
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(first.to_string()).size(10.0).weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(end.to_string()).size(10.0).weak()));
        });
    }
    if step != before.min(last) {
        *step_now = step;
        *playing = false;
    }
}

#[derive(Clone, Copy)]
enum StepIcon {
    First,
    Prev,
    Next,
    Last,
}

impl StepIcon {
    fn tip(self) -> &'static str {
        match self {
            StepIcon::First => "view.first",
            StepIcon::Prev => "view.prev",
            StepIcon::Next => "view.next",
            StepIcon::Last => "view.last",
        }
    }

    /// The glyph (the default font has none of them): a triangle, with a bar at the end for first and last.
    fn paint(self, p: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
        let tri = |dx: f32, right: bool| {
            let d = if right { 1.0 } else { -1.0 };
            let pts = vec![c + egui::vec2(dx - 3.5 * d, -5.0), c + egui::vec2(dx + 3.5 * d, 0.0), c + egui::vec2(dx - 3.5 * d, 5.0)];
            p.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
        };
        let bar = |dx: f32| p.rect_filled(egui::Rect::from_center_size(c + egui::vec2(dx, 0.0), egui::vec2(2.0, 10.0)), 0.0, color);
        match self {
            StepIcon::First => {
                bar(-5.0);
                tri(2.0, false);
            }
            StepIcon::Prev => tri(0.0, false),
            StepIcon::Next => tri(0.0, true),
            StepIcon::Last => {
                tri(-2.0, true);
                bar(5.0);
            }
        }
    }
}

#[cfg(test)]
mod column_tests {
    use super::*;
    use crate::dock::{Dock, Item, Place, Side};
    use crate::rail::Icon;

    /// The Model panel in a column (as in the window's side) keeps its width instead of growing to the window.
    #[test]
    fn the_steps_in_a_column_do_not_widen_the_panel() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1600.0, 900.0));
        let info = ModelInfo { name: "m".into(), instances: 1, groups: 1, step_count: 637, parts: vec![], missing: vec![], missing_parts: vec![], unofficial: Default::default(), unofficial_count: 0, nodes: vec![], chapters: vec![("front".into(), 1, 300), ("back".into(), 301, 637)], ..Default::default() };
        let mut dock = Dock::new(vec![Item::new("model", Icon::Model, "tab.model", Place::Dock(Side::Right), true)]);
        let (mut step, mut playing) = (214u32, false);
        let mut widths = Vec::new();
        for _ in 0..8 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let mut offered = 0.0;
            let mut out = ctx.run_ui(input, |ui| {
                dock.show(ui, |ui, _| {
                    // the room the column offers its content grows when the content is wider than it
                    offered = ui.available_width();
                    steps_section(ui, &mut step, &mut playing, &info);
                })
            });
            out.textures_delta.clear();
            widths.push(offered);
        }
        assert!(widths.iter().all(|w| *w > 100.0 && *w < 500.0), "the column grew (or was never drawn): {widths:?}");
        assert!((widths[7] - widths[3]).abs() < 1.0, "the width is still moving: {widths:?}");
    }
}

fn ppp_of(ui: &egui::Ui) -> f32 {
    ui.ctx().pixels_per_point()
}
