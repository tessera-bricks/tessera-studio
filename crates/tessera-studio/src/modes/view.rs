//! The viewer mode: the 3D view in the area left free by the egui panels.
//!
//! Left drag orbits, right/middle drag (or Shift+left) pans, wheel zooms,
//! Left/Right arrows step through the build, Home/End jump to the first step / the whole model,
//! F frames the model. Everything else is in the panels.

#[cfg(not(target_arch = "wasm32"))]
use tessera_player::exchange::PartKind;
use crate::gpu::Win;
use crate::host::{Flow, Mode};
use crate::library::Loaded;
use crate::ui::ModelInfo;
use tessera_render::{Camera, Scene, View};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::keyboard::{Key, ModifiersState, NamedKey};

pub const BACKGROUND: [f64; 3] = [0.45 * 0.45, 0.55 * 0.55, 0.75 * 0.75];

#[cfg(not(target_arch = "wasm32"))]
mod mcp;
pub mod pictures;

/// The quick-saved scene (`scene.save` / `scene.load`), in the folder of the captures.
pub fn scene_file() -> String {
    format!("{}/scene.json", crate::config::shots_dir())
}

/// What is left to do once a system panel has answered.
#[cfg(not(target_arch = "wasm32"))]
type Then = Box<dyn FnOnce(&mut ViewMode, &mut Win) + Send>;

/// Says it in the toast and on the status line.
#[cfg(not(target_arch = "wasm32"))]
fn say(w: &mut Win, message: String) {
    w.ui.state.toast.show(message.clone());
    w.ui.state.shots.status = message;
}

/// The view of an empty model (a new one, a tutorial's sandbox): far enough back, and low enough, to see a setting's
/// landscape round the small box its staging is built for (see `tessera_player::stage::stage_context`).
fn empty_model_camera() -> Camera {
    let mut camera = Camera::fit(glam::Vec3::new(0.0, 40.0, 0.0), 69.28);
    camera.distance = 12.0 * 69.28;
    camera.yaw = 35f32.to_radians();
    camera.pitch = 14f32.to_radians();
    camera
}

pub struct ViewMode {
    /// The whole model (always kept: it gives the bounds and the backdrop).
    scene: Scene,
    /// What the model is made of, to rebuild scenes when the selection in the tree changes.
    loaded: Loaded,
    /// With a sub-model selected: the rest of the model, and the selection in the highlight colour.
    /// Drawn together they show the selection without z-fighting. `None`: draw `scene`.
    split: Option<(Scene, Scene)>,
    /// Start with the live split screen of the shooting cameras on (`--split`).
    start_split: bool,
    /// Open the timeline panel when the mode first shows (`--mode animate`).
    start_timeline: bool,
    /// A scene file's text to apply when the mode first shows (the browser fetches it by URL).
    pending_scene_text: Option<String>,
    /// The small pictures the Parts panel asks for.
    part_pictures: pictures::PartPictures,
    /// Boxes of every part, made at the first click.
    pick: Option<tessera_core::PickIndex>,
    info: ModelInfo,
    camera: Camera,
    /// Free area for the 3D view in physical pixels (x, y, w, h), from the last layout.
    view_rect: [f32; 4],
    /// Re-fit the camera on the next frame (first frame, or the user pressed F).
    refit: bool,
    mouse: PhysicalPosition<f64>,
    drag: Option<MouseButton>,
    /// Where the left button went down, to tell a click from the start of an orbit.
    press: Option<PhysicalPosition<f64>>,
    /// The last click (egui time, place): two close ones make a double-click, which aims the camera.
    last_click: Option<(f64, PhysicalPosition<f64>)>,
    mods: ModifiersState,
    /// Shared with the other modes, and the revision this viewer has built.
    project: Option<(crate::project::SharedProject, u64)>,
    /// A scene file to apply when the mode first shows (`--scene`).
    pending_scene: Option<String>,
    /// The `--stage` of the command line: it wins over the staging of an archive or of a scene file, which are applied first.
    cli_stage: Option<String>,
    /// The scene file the staging, cameras and timeline come from or were last saved to (desktop): File > Save the scene writes it.
    scene_path: Option<String>,
    /// The model's file on disk (desktop), for the archive export.
    model_path: Option<std::path::PathBuf>,
    /// The draft left beside the model, looked for once; the viewer only tells about it, the editor takes it.
    draft: Option<Option<crate::recovery::Draft>>,
    /// The model's credits for the metadata of an exported video, read from its file once.
    credits_for: Option<Option<String>>,
    /// An archive to put on the scene when the mode first shows (opened from a `.tsra`).
    pending_archive: Option<tessera_player::archive::Archive>,
    /// The archive File > Save writes back to (opened from, or last exported to): its file, its name and the parts it holds.
    archive_target: Option<(std::path::PathBuf, String, tessera_player::archive::Include)>,
    /// The pose the archive's picture is framed with (View > Frame the thumbnail); `None`: what is on screen when it is saved.
    thumb_pose: Option<tessera_player::archive::ThumbPose>,
    /// The view camera as it was before the thumbnail framing started, while the framing is on.
    thumb_saved: Option<Camera>,
    /// The web build has chosen whether the montage is on (see `frame`): once per model.
    montage_chosen: bool,
    /// In the browser: what File > Save downloads (see `web_doc`).
    #[cfg(target_arch = "wasm32")]
    web_doc: Option<crate::web_doc::WebDoc>,
    /// While the picture is rendered: the camera to use instead of the view's.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    thumb_override: Option<Camera>,
    /// A picture was just framed: it goes into the archive at once.
    thumb_changed: bool,
    /// The system panel waited for, and what to do with its answer.
    #[cfg(not(target_arch = "wasm32"))]
    asked: crate::sysdialog::Ask<Then>,
}

impl ViewMode {
    pub fn with_project(mut self, p: crate::project::SharedProject) -> Self {
        // built from the file on disk: an editor with changes not written yet has already moved the project past 0,
        // and what it holds is newer than the file
        self.project = Some((p, 0));
        self
    }

    /// The editor changed the model since this viewer built it: build again from its text.
    fn refresh(&mut self, win: &mut Win) -> bool {
        let Some((p, seen)) = &mut self.project else { return false };
        let (rev, loaded) = {
            let b = p.borrow();
            let Some((rev, text)) = b.newer_than(*seen) else { return false };
            (rev, b.lib.load_text(text))
        };
        *seen = rev;
        match loaded {
            Ok(mut l) => match win.renderer.build_scene(&mut l.builder, &l.colors, &l.model) {
                Ok(scene) => {
                    self.info = model_info(&mut l);
                    win.ui.state.tree.touch();
                    win.ui.state.timeline.s.assembly.layout = Some(Self::assembly_layout(win, &l.model));
                    win.ui.state.step = self.info.step_count.max(1);
                    win.ui.state.tree.forget_model();
                    self.scene = scene;
                    self.loaded = l;
                    self.split = None;
                    self.pick = None;
                    return true;
                }
                Err(e) => win.ui.state.shots.status = e,
            },
            Err(e) => win.ui.state.shots.status = e,
        }
        false
    }

    /// Applies a scene file when the mode first shows.
    pub fn with_scene(mut self, path: Option<String>) -> Self {
        self.pending_scene = path;
        self
    }

    /// The model's file on disk, so the archive export can put it in.
    pub fn with_model_path(mut self, path: std::path::PathBuf) -> Self {
        self.model_path = Some(path);
        self
    }

    /// An archive whose parts (staging, cameras, animation) go on the scene when the mode first shows.
    /// In the browser: the model and file that File > Save puts in the archive it downloads.
    #[cfg(target_arch = "wasm32")]
    pub fn with_web_doc(mut self, doc: crate::web_doc::WebDoc) -> Self {
        self.web_doc = Some(doc);
        self
    }

    /// The composition on screen, with the model, as a download; the message for the status line.
    #[cfg(target_arch = "wasm32")]
    fn download_archive(&self, state: &tessera_studio_ui::ui::UiState) -> String {
        let Some(doc) = &self.web_doc else { return String::new() };
        let notice = doc.archive.as_ref().and_then(|a| a.notice.clone());
        let include = tessera_player::archive::Include { model: true, stage: true, cameras: true, animation: true, notice: notice.is_some(), lights: true, compositions: true };
        let mut archive = tessera_player::archive::Archive::capture(&doc.name, Some(&self.info.name), Some(doc.model.clone()), notice, &state.stage, &state.shots, &state.timeline.s, include);
        if let Some(old) = &doc.archive {
            (archive.thumbnail, archive.thumbnail_pose, archive.stock, archive.stock_links) = (old.thumbnail.clone(), old.thumbnail_pose, old.stock.clone(), old.stock_links.clone());
        }
        doc.download(&archive)
    }

    pub fn with_archive(mut self, archive: Option<tessera_player::archive::Archive>) -> Self {
        self.pending_archive = archive;
        self
    }

    /// The view camera in the pose of the archive's picture.
    fn pose_camera(&self, p: tessera_player::archive::ThumbPose) -> Camera {
        Camera { target: glam::Vec3::from(p.target), distance: p.distance, yaw: p.yaw, pitch: p.pitch, fov: p.fov, eye_offset: 0.0, window: None }
    }

    /// The thumbnail framing: the events of the View menu, and the frame that makes the view show what the picture will.
    fn thumbnail_framing(&mut self, st: &mut tessera_studio_ui::ui::UiState) {
        use tessera_studio_ui::view_menu::ThumbEvent;
        match st.view.thumb_event.take() {
            Some(ThumbEvent::Frame) if self.thumb_saved.is_none() => {
                self.thumb_saved = Some(self.camera);
                if let Some(p) = self.thumb_pose {
                    self.camera = self.pose_camera(p);
                }
                st.view.thumb_framing = true;
            }
            Some(ThumbEvent::Define) if self.thumb_saved.is_some() => {
                let c = self.camera;
                self.thumb_pose = Some(tessera_player::archive::ThumbPose { target: c.target.to_array(), distance: c.distance, yaw: c.yaw, pitch: c.pitch, fov: c.fov });
                self.leave_thumbnail_framing(st);
                self.thumb_changed = true;
                st.toast.show(crate::i18n::t("view.thumb_set"));
            }
            Some(ThumbEvent::Cancel) => self.leave_thumbnail_framing(st),
            Some(ThumbEvent::Clear) => self.thumb_pose = None,
            _ => {}
        }
        st.view.thumb_pose = self.thumb_pose.is_some();
        if self.thumb_saved.is_some() {
            let [_, _, w, h] = self.view_rect;
            self.camera.window = Some(tessera_studio_ui::view_menu::thumbnail_window(w, h));
        }
    }

    /// Looking through a shooting camera: the camera is fitted to the frame of the output, so the view shows
    /// inside the frame exactly what the export will, whatever the shape of the 3D area. What lies outside
    /// the frame is still drawn (and dimmed by the overlay).
    fn shot_window(&mut self, st: &tessera_studio_ui::ui::UiState) {
        if self.thumb_saved.is_some() {
            return;
        }
        let [_, _, w, h] = self.view_rect;
        self.camera.window = st.shots.looking.filter(|_| w > 0.0 && h > 0.0).map(|_| {
            let f = tessera_player::compose::fit_frame([0.0, 0.0, w, h], st.shots.aspect());
            [0.0, 0.0, f[2] / w, f[3] / h]
        });
    }

    fn leave_thumbnail_framing(&mut self, st: &mut tessera_studio_ui::ui::UiState) {
        if let Some(c) = self.thumb_saved.take() {
            self.camera = c;
        }
        self.camera.window = None;
        st.view.thumb_framing = false;
    }

    /// The `.tsra` file the model was opened from: File > Save writes the composition back into it.
    pub fn with_archive_file(mut self, file: Option<std::path::PathBuf>) -> Self {
        if let (Some(file), Some(a)) = (file, &self.pending_archive) {
            let include = tessera_player::archive::Include { model: a.model.is_some(), stage: a.stage.is_some(), cameras: a.cameras.is_some(), animation: a.animation.is_some(), notice: a.notice.is_some(), lights: a.stage.is_some(), compositions: a.stage.is_some() };
            self.archive_target = Some((file, a.name.clone(), include));
        }
        self
    }

    /// Like [`Self::with_scene`], with the file's text already in hand (the browser).
    pub fn with_scene_text(mut self, text: Option<String>) -> Self {
        self.pending_scene_text = text;
        self
    }

    /// Opens the timeline panel when the mode first shows.
    pub fn with_timeline(mut self, on: bool) -> Self {
        self.start_timeline = on;
        self
    }

    /// Shows or hides every icon, arrow and ring of the 3D view (for a clean preview), and says which.
    fn toggle_gizmos(&mut self, st: &mut tessera_studio_ui::ui::UiState) {
        st.show_gizmos = !st.show_gizmos;
        if !st.show_gizmos {
            st.gizmo.release();
        }
        st.toast.show(crate::i18n::t(if st.show_gizmos { "toast.gizmos_on" } else { "toast.gizmos_off" }));
    }

    /// Shows the live split screen of the shooting cameras when the mode first shows.
    pub fn with_split(mut self, on: bool) -> Self {
        self.start_split = on;
        self
    }

    /// Writes the scene to `path` (a download named `scene.json` in the browser); the message for
    /// the status line.
    pub fn save_scene(&mut self, state: &mut tessera_studio_ui::ui::UiState, path: &str) -> String {
        // a scene is JSON: written to a `.tsra` it would replace the archive (zip) with a file that no longer opens
        #[cfg(not(target_arch = "wasm32"))]
        if crate::archive_io::is_archive(path) {
            return crate::i18n::ta("scene.not_archive", &[path]);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = std::path::Path::new(path).parent().filter(|d| !d.as_os_str().is_empty()) {
            let _ = std::fs::create_dir_all(dir);
        }
        let name = if cfg!(target_arch = "wasm32") { "scene.json" } else { path };
        match crate::platform::save_text(name, &state.scene_json(&self.info.name)) {
            Ok(_) => {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.scene_path = Some(path.to_string());
                    // the pictures of the backdrops go next to the scene file
                    let dir = std::path::Path::new(path).parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
                    if let Err(e) = state.write_scene_pictures(dir) {
                        return e;
                    }
                }
                format!("{} {name}", crate::i18n::t("scene.saved"))
            }
            Err(e) => format!("{name}: {e}"),
        }
    }

    /// File > Import elements: choose a source, then the window says what to take from it.
    #[cfg(not(target_arch = "wasm32"))]
    fn ask_scene(&mut self, save: bool) {
        let dir = Some(std::path::PathBuf::from(crate::config::shots_dir())).filter(|d| d.is_dir());
        let mut d = rfd::FileDialog::new().add_filter("Tessera scene", if save { &["json"][..] } else { &["json", "tsra"][..] });
        if let Some(dir) = dir {
            d = d.set_directory(dir);
        }
        d = if save {
            let stem = std::path::Path::new(&self.info.name).file_stem().and_then(|s| s.to_str()).unwrap_or("scene");
            d.set_title(crate::i18n::t("menu.scene_save")).set_file_name(format!("{stem}.scene.json"))
        } else {
            d.set_title(crate::i18n::t("menu.scene_open"))
        };
        self.asked.start(move || {
            let picked = if save { d.save_file() } else { d.pick_file() };
            Box::new(move |v: &mut ViewMode, w: &mut Win| {
                let Some(path) = picked.map(|p| p.to_string_lossy().into_owned()) else { return };
                if save {
                    let message = v.save_scene(&mut w.ui.state, &path);
                    say(w, message);
                } else {
                    w.ui.state.shots.status = v.load_scene(&mut w.ui.state, &path);
                }
            }) as Then
        });
    }

    /// File > Import elements: the parts of another scene, chosen in the exchange window.
    #[cfg(not(target_arch = "wasm32"))]
    fn import_elements(&mut self) {
        let dialog = rfd::FileDialog::new().add_filter("Tessera", &["tsra", "json"]).set_title(crate::i18n::t("menu.import_elements"));
        self.asked.start(move || {
            let picked = dialog.pick_file();
            Box::new(move |_: &mut ViewMode, w: &mut Win| {
                let Some(path) = picked else { return };
                let state = &mut w.ui.state;
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                match std::fs::read(&path).map_err(|e| format!("{name}: {e}")).and_then(|bytes| tessera_player::archive::Archive::from_any(&name, &bytes)) {
                    Ok(source) if source.has_scene_parts() => {
                        let dir = path.parent().map(std::path::Path::to_path_buf);
                        state.exchange.open(source, &name, dir, &state.stage, &state.shots, &state.timeline.s);
                    }
                    Ok(_) => state.toast.show(format!("{name}: {}", crate::i18n::t("archive.no_scene_parts"))),
                    Err(e) => state.toast.show(e),
                }
            }) as Then
        });
    }

    /// File > Export > Export…: asks where, then writes the ticked parts of the composition as a `.tsra`.
    #[cfg(not(target_arch = "wasm32"))]
    fn export_elements(&mut self, include: tessera_player::archive::Include) {
        let stem = std::path::Path::new(&self.info.name).file_stem().and_then(|s| s.to_str()).unwrap_or("scene").to_string();
        let file_name = if include.model { format!("{stem}.tsra") } else { format!("{stem}-settings.tsra") };
        let dialog = rfd::FileDialog::new().add_filter("Tessera", &["tsra"]).set_title(crate::i18n::t("menu.export_element")).set_file_name(file_name);
        self.asked.start(move || {
            let picked = dialog.save_file();
            Box::new(move |v: &mut ViewMode, w: &mut Win| {
                let Some(path) = picked else { return };
                match v.write_elements(&w.ui.state, &path, include) {
                    Ok(path) => say(w, crate::i18n::ta("exchange.saved", &[&path.display().to_string()])),
                    Err(e) => say(w, e),
                }
            }) as Then
        });
    }

    /// The `.tsra` of the ticked parts, read from the live scene and, for the model and its notice, from the disk.
    #[cfg(not(target_arch = "wasm32"))]
    fn write_elements(&self, state: &tessera_studio_ui::ui::UiState, path: &std::path::Path, include: tessera_player::archive::Include) -> Result<std::path::PathBuf, String> {
        use crate::archive_io::{read_model, read_notice, read_stock, write};
        let source = self.model_path.as_deref().filter(|p| p.is_file());
        let model = match source.filter(|_| include.model) {
            Some(p) => Some(read_model(p)?),
            None => None,
        };
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("scene");
        let mut archive = tessera_player::archive::Archive::capture(name, Some(&self.info.name), model, source.and_then(read_notice), &state.stage, &state.shots, &state.timeline.s, include);
        if let Some((stock, links)) = source.map(read_stock) {
            archive = archive.with_stock(stock, links);
        }
        write(&archive, path)
    }

    /// Parts panel > Export > Save as CSV: asks where, writes the list.
    #[cfg(not(target_arch = "wasm32"))]
    fn save_parts_csv(&mut self, w: &mut Win, csv: String) {
        let stem = std::path::Path::new(&self.info.name).file_stem().and_then(|s| s.to_str()).unwrap_or("model").to_string();
        let dialog = rfd::FileDialog::new().add_filter("CSV", &["csv"]).set_file_name(format!("{stem}-parts.csv"));
        let _ = w;
        self.asked.start(move || {
            let picked = dialog.save_file();
            Box::new(move |_: &mut ViewMode, w: &mut Win| {
                let Some(path) = picked else { return };
                match crate::platform::write_file(&path, csv) {
                    Ok(_) => say(w, crate::i18n::ta("parts.saved", &[&path.display().to_string()])),
                    Err(e) => say(w, format!("{}: {e}", path.display())),
                }
            }) as Then
        });
    }

    #[cfg(target_arch = "wasm32")]
    fn save_parts_csv(&mut self, w: &mut Win, csv: String) {
        w.ui.ctx.copy_text(csv);
        w.ui.state.toast.show(crate::i18n::t("parts.copied"));
    }

    /// File > Export an element: one part of the scene as its own JSON file; the message for the status line (empty when
    /// cancelled).
    #[cfg(not(target_arch = "wasm32"))]
    fn export_part(&mut self, state: &tessera_studio_ui::ui::UiState, kind: PartKind) {
        let Some(text) = state.part_json(&self.info.name, kind) else { return };
        let stem = std::path::Path::new(&self.info.name).file_stem().and_then(|s| s.to_str()).unwrap_or("scene");
        let dialog = rfd::FileDialog::new().add_filter("JSON", &["json"]).set_title(crate::i18n::t("menu.export_element")).set_file_name(format!("{stem}.{}", kind.file_name()));
        self.asked.start(move || {
            let picked = dialog.save_file();
            Box::new(move |_: &mut ViewMode, w: &mut Win| {
                let Some(path) = picked else { return };
                if let Err(e) = crate::platform::write_file(&path, text) {
                    return say(w, format!("{}: {e}", path.display()));
                }
                // the pictures of the backdrops go next to a staging, as next to a scene file
                if kind == PartKind::Stage {
                    if let Some(dir) = path.parent() {
                        if let Err(e) = w.ui.state.write_scene_pictures(dir) {
                            return say(w, e);
                        }
                    }
                }
                say(w, crate::i18n::ta("exchange.saved", &[&path.display().to_string()]));
            }) as Then
        });
    }

    /// File > Export the LDraw model: the model file as it is, to submit it (.mpd, or .ldr for a model of one section);
    /// the message for the status line (empty when cancelled).
    #[cfg(not(target_arch = "wasm32"))]
    fn export_model(&mut self) -> String {
        use crate::i18n::{t, ta};
        let Some(source) = self.model_path.as_ref().filter(|p| p.is_file()) else { return t("menu.export_model_none") };
        let text = match std::fs::read_to_string(source) {
            Ok(text) => text,
            Err(e) => return format!("{}: {e}", source.display()),
        };
        let sections = text.lines().filter(|l| l.trim().strip_prefix('0').map(str::trim_start).is_some_and(|r| r.starts_with("FILE "))).count();
        let stem = source.file_stem().and_then(|s| s.to_str()).unwrap_or("model").to_string();
        let first = if sections > 1 { "mpd" } else { source.extension().and_then(|e| e.to_str()).filter(|e| matches!(e.to_lowercase().as_str(), "ldr" | "mpd")).map_or("mpd", |_| if source.extension().is_some_and(|e| e.eq_ignore_ascii_case("ldr")) { "ldr" } else { "mpd" }) };
        let mut dialog = rfd::FileDialog::new().set_title(t("menu.export_model")).set_file_name(format!("{stem}.{first}"));
        dialog = if first == "ldr" { dialog.add_filter("LDraw (.ldr)", &["ldr"]).add_filter("LDraw multi-part (.mpd)", &["mpd"]) } else { dialog.add_filter("LDraw multi-part (.mpd)", &["mpd"]).add_filter("LDraw (.ldr)", &["ldr"]) };
        self.asked.start(move || {
            let picked = dialog.save_file();
            Box::new(move |_: &mut ViewMode, w: &mut Win| {
                let Some(mut path) = picked else { return };
                let mut note = String::new();
                // several sections do not fit in an .ldr
                if sections > 1 && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ldr")) {
                    path.set_extension("mpd");
                    note = format!(" · {}", t("menu.export_model_ldr_multi"));
                }
                if path.extension().is_none() {
                    path.set_extension(first);
                }
                let message = match crate::platform::write_file(&path, text) {
                    Ok(()) => format!("{}{note}", ta("menu.export_model_done", &[&path.display().to_string()])),
                    Err(e) => format!("{}: {e}", path.display()),
                };
                say(w, message);
            }) as Then
        });
        String::new()
    }

    /// Opens « Save as » on what this screen holds.
    #[cfg(not(target_arch = "wasm32"))]
    fn open_save(&mut self, win: &mut Win) {
        use tessera_studio_ui::archive_ui::{Format, Offer};
        let has_model = self.model_path.as_ref().is_some_and(|p| p.is_file());
        let notice = self.model_path.as_deref().and_then(crate::archive_io::read_notice);
        let current = self.archive_target.as_ref().map(|(p, ..)| p.clone());
        let name = current.as_deref().and_then(|p| p.file_stem()).map_or_else(|| self.info.name.clone(), |s| s.to_string_lossy().into_owned());
        let thumbnail = self.thumbnail_picture(win).map(|rgba| (rgba, 640, 360));
        let model_bytes = self.model_path.as_deref().and_then(|p| p.metadata().ok()).map_or(0, |m| m.len());
        let state = &win.ui.state;
        let tl = &state.timeline.s.tl;
        let pictures: usize = tessera_player::archive::used_pictures(&state.stage.state, &state.stage.pictures).iter().map(|(_, b)| b.len()).sum();
        let details = [
            String::new(),
            if state.stage.preset.is_empty() { String::new() } else { crate::i18n::ta("save.stage_preset", &[&state.stage.preset]) },
            crate::i18n::ta("save.cameras", &[&state.shots.cameras.len().to_string()]),
            crate::i18n::ta("save.tracks", &[&tl.tracks.len().to_string(), &format!("{:.0}", tl.duration)]),
            String::new(),
        ];
        let offer = Offer {
            name,
            folder: crate::save_folder(current.as_deref().or(self.model_path.as_deref())),
            format: Format::Tsra,
            available: [has_model, true, true, true, notice.is_some()],
            details,
            model_locked: false,
            weight: model_bytes + pictures as u64 + notice.map_or(0, |n| n.len() as u64) + 4000 + thumbnail.as_ref().map_or(0, |_| 120_000),
            thumbnail,
        };
        win.ui.state.archive.open_with(offer);
    }

    /// The picture an archive carries, as pixels (640 × 360): framed as the author chose, else what is on screen.
    #[cfg(not(target_arch = "wasm32"))]
    fn thumbnail_picture(&mut self, win: &mut Win) -> Option<Vec<u8>> {
        self.thumb_override = self.thumb_pose.map(|p| self.pose_camera(p));
        let rgba = self.render_frame(win, None, None, 640, 360).ok();
        self.thumb_override = None;
        rgba
    }

    /// What the Save-as window asked for: a folder, a new picture, or the file itself.
    #[cfg(not(target_arch = "wasm32"))]
    fn save_window(&mut self, win: &mut Win) {
        use tessera_studio_ui::archive_ui::Format;
        if std::mem::take(&mut win.ui.state.archive.browse) {
            let dialog = rfd::FileDialog::new();
            self.asked.start(move || {
                let picked = dialog.pick_folder();
                Box::new(move |_: &mut ViewMode, w: &mut Win| {
                    if let Some(folder) = picked {
                        w.ui.state.archive.set_folder(folder.display().to_string());
                    }
                }) as Then
            });
        }
        match win.ui.state.archive.frame.take() {
            Some(false) => {
                let c = self.camera;
                self.thumb_pose = Some(tessera_player::archive::ThumbPose { target: c.target.to_array(), distance: c.distance, yaw: c.yaw, pitch: c.pitch, fov: c.fov });
                let picture = self.thumbnail_picture(win).map(|rgba| (rgba, 640, 360));
                win.ui.state.archive.set_thumbnail(picture);
                self.store_thumbnail(win);
            }
            Some(true) => {
                win.ui.state.archive.open = false;
                win.ui.state.view.thumb_event = Some(tessera_studio_ui::view_menu::ThumbEvent::Frame);
            }
            None => {}
        }
        if std::mem::take(&mut self.thumb_changed) {
            self.store_thumbnail(win);
        }
        let Some(request) = win.ui.state.archive.request.take() else { return };
        let path = request.path();
        let current = self.archive_target.as_ref().map(|(p, ..)| p.clone());
        if path.exists() && !request.replace && current.as_ref() != Some(&path) {
            let lost = if request.format == Format::Tsra { crate::archive_io::lost(&path, request.include) } else { Vec::new() };
            win.ui.state.archive.confirm_replace(request, lost);
            return;
        }
        let message = if request.format == Format::Tsra {
            self.write_archive(win, &path, &request.name, request.include)
        } else {
            self.write_model(&path)
        };
        crate::remember(&path);
        say(win, message);
    }

    /// The model alone, as LDraw text.
    #[cfg(not(target_arch = "wasm32"))]
    fn write_model(&self, path: &std::path::Path) -> String {
        use crate::i18n::{t, ta};
        let Some(source) = self.model_path.as_ref().filter(|p| p.is_file()) else { return t("menu.export_model_none") };
        let written = std::fs::read_to_string(source).and_then(|text| crate::platform::write_file(path, text));
        match written {
            Ok(()) => ta("msg.saved", &[&path.display().to_string()]),
            Err(e) => ta("msg.save_failed", &[&e.to_string()]),
        }
    }

    /// The picture just framed goes into the archive at once, without waiting for the next save.
    #[cfg(not(target_arch = "wasm32"))]
    fn store_thumbnail(&mut self, win: &mut Win) {
        let Some((path, ..)) = self.archive_target.clone() else { return };
        let Some(png) = self.thumbnail_picture(win).and_then(|rgba| tessera_player::shots::encode_png(&rgba, 640, 360).ok()) else { return };
        if let Err(e) = crate::archive_io::set_thumbnail(&path, png, self.thumb_pose) {
            say(win, e);
        }
    }

    /// Writes the archive (with a picture of what is on screen) to `path`, and remembers it as where File > Save goes.
    #[cfg(not(target_arch = "wasm32"))]
    fn write_archive(&mut self, win: &mut Win, path: &std::path::Path, name: &str, include: tessera_player::archive::Include) -> String {
        let model = match (&self.model_path, include.model) {
            (Some(p), true) => match crate::archive_io::read_model(p) {
                Ok(m) => Some(m),
                Err(e) => return e,
            },
            _ => None,
        };
        let notice = self.model_path.as_deref().and_then(crate::archive_io::read_notice);
        // a picture of what is on screen, for the Finder's preview (the archive is still written if it cannot be made)
        let thumbnail = self.thumbnail_picture(win).and_then(|rgba| tessera_player::shots::encode_png(&rgba, 640, 360).ok());
        let state = &win.ui.state;
        let archive = tessera_player::archive::Archive::capture(name, Some(&self.info.name), model, notice, &state.stage, &state.shots, &state.timeline.s, include).with_thumbnail(thumbnail).with_thumbnail_pose(self.thumb_pose);
        // the parts list of a model being built stays with it
        let (stock, links) = self.model_path.as_deref().map(crate::archive_io::read_stock).unwrap_or_default();
        let archive = archive.with_stock(stock, links);
        match crate::archive_io::write(&archive, path) {
            Ok(p) => {
                self.archive_target = Some((p.clone(), name.to_string(), include));
                crate::i18n::ta("archive.saved", &[&p.display().to_string()])
            }
            Err(e) => e,
        }
    }

    /// Reads a scene from `path`; the message for the status line. The browser has no file system:
    /// a scene comes in by URL (`?scene=`).
    pub fn load_scene(&mut self, state: &mut tessera_studio_ui::ui::UiState, path: &str) -> String {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (state, path);
            crate::i18n::t("scene.web_load")
        }
        // An archive: its parts (staging, cameras, animation) go on this model; the model inside, if any, is not opened
        #[cfg(not(target_arch = "wasm32"))]
        if crate::archive_io::is_archive(path) {
            return match crate::archive_io::read(std::path::Path::new(path)) {
                Ok(a) if a.has_scene_parts() => {
                    a.apply(&mut state.stage, &mut state.shots, &mut state.timeline.s);
                    // not a scene file: "Save the scene" asks where to write it
                    self.scene_path = None;
                    crate::i18n::ta("archive.opened", &[&a.name])
                }
                Ok(_) => format!("{path}: {}", crate::i18n::t("archive.no_scene_parts")),
                Err(e) => e,
            };
        }
        #[cfg(not(target_arch = "wasm32"))]
        match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| state.load_scene_json(&t)) {
            Ok(()) => {
                self.scene_path = Some(path.to_string());
                state.read_scene_pictures(std::path::Path::new(path).parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(std::path::Path::new(".")));
                format!("{} {path}", crate::i18n::t("scene.loaded"))
            }
            Err(e) => format!("{path}: {e}"),
        }
    }

    /// Where the parts are, for the assembly (after the scene is built: the extents come from the uploaded parts).
    /// The title (the project's name), author and licence of the model, as metadata tags.
    fn credits(&self, project: Option<&str>) -> Vec<(String, String)> {
        let h = self.loaded.header.clone();
        // the project's name ("42110 - Range Roger - Defender") when there is one, else what the file calls itself
        let title = project.map(String::from).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| if h.description.is_empty() { self.info.name.clone() } else { h.description });
        vec![("title".into(), title), ("artist".into(), h.author), ("copyright".into(), h.license)]
    }

    fn assembly_layout(win: &Win, model: &tessera_core::ModelData) -> tessera_player::assembly::AssemblyLayout {
        tessera_player::assembly::AssemblyLayout::build(model, Some(&win.renderer.instance_extents(model)))
    }

    pub fn new(win: &mut Win, mut loaded: Loaded, stage_arg: Option<&str>) -> Result<ViewMode, String> {
        let info = model_info(&mut loaded);
        let scene = win.renderer.build_scene(&mut loaded.builder, &loaded.colors, &loaded.model)?;
        // an empty model (a new one, a tutorial's sandbox) is shown too, framed like a small one
        let camera = match scene.bounds() {
            Some((lo, hi)) => Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5),
            None => empty_model_camera(),
        };
        if let Some(name) = stage_arg {
            win.ui.state.stage = crate::stage_panel::StageUi::with_scene(name)?;
        }
        win.ui.state.step = info.step_count.max(1);
        win.ui.state.timeline.s.assembly.layout = Some(Self::assembly_layout(win, &loaded.model));
        Ok(ViewMode { scene, loaded, split: None, start_split: false, start_timeline: false, pending_scene_text: None, part_pictures: Default::default(), pick: None, info, camera, view_rect: [0.0; 4], refit: true, mouse: PhysicalPosition::new(0.0, 0.0), drag: None, press: None, last_click: None, mods: ModifiersState::empty(), project: None, pending_scene: None, cli_stage: stage_arg.map(String::from), scene_path: None, model_path: None, draft: None, credits_for: None, pending_archive: None, archive_target: None, thumb_pose: None, thumb_saved: None, montage_chosen: false, #[cfg(target_arch = "wasm32")] web_doc: None, thumb_override: None, thumb_changed: false, #[cfg(not(target_arch = "wasm32"))] asked: Default::default() })
    }

    /// Highlights what is selected (`ids`: parts, sub-models or lines of the tree) and takes `hidden` out (`ids`
    /// empty and nothing hidden: the plain scene). The whole model is drawn again as two halves, so the cost
    /// is one scene build per click, not per frame. Takes the fields it needs (not `&mut self`) so the
    /// window, which is borrowed from the same struct, can be used.
    fn select(
        loaded: &mut Loaded,
        split: &mut Option<(Scene, Scene)>,
        renderer: &mut tessera_render::Renderer,
        ids: &[u32],
        hidden: &std::collections::HashSet<u32>,
        unofficial: &std::collections::HashSet<String>,
        view: tessera_studio_ui::tree::UnofficialView,
    ) -> Result<(), String> {
        let viewed = !unofficial.is_empty() && view != Default::default();
        if ids.is_empty() && !viewed && hidden.is_empty() {
            *split = None;
            return Ok(());
        }
        let (mut rest, mut chosen) = loaded.model.split(ids, Some(crate::workspace::HIGHLIGHT));
        crate::workspace::show_unofficial(&mut rest, unofficial, view);
        if view.hidden {
            crate::workspace::show_unofficial(&mut chosen, unofficial, tessera_studio_ui::tree::UnofficialView { highlight: false, ..view });
        }
        if !hidden.is_empty() {
            crate::workspace::hide_ids(&mut rest, hidden);
            crate::workspace::hide_ids(&mut chosen, hidden);
        }
        let colors = tessera_render::ghost_colors(&loaded.colors);
        *split = Some((renderer.build_scene(&mut loaded.builder, &colors, &rest)?, renderer.build_scene(&mut loaded.builder, &colors, &chosen)?));
        Ok(())
    }

    /// Asks for the banner of the draft left beside the model, which only the editor offered: someone who opens the
    /// viewer after a crash must know it is there.
    fn tell_of_draft(&mut self, w: &mut Win) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.draft.is_none() {
                self.draft = Some(self.model_path.clone().filter(|p| p.is_file()).and_then(|path| {
                    let document = self.archive_target.as_ref().map(|(p, ..)| p.clone()).unwrap_or(path.clone());
                    let current = tessera_core::Document::from_text(&std::fs::read_to_string(&path).ok()?).to_text();
                    crate::recovery::Draft::peek(crate::recovery::file(&crate::recovery::folder()?, Some(&document), "mpd"), &current)
                }));
            }
            let Some(Some(draft)) = &self.draft else { return };
            if w.ui.state.banner.is_none() {
                let name = self.model_path.as_deref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                w.ui.state.banner = Some(tessera_studio_ui::banner::BannerAsk {
                    title: crate::i18n::ta("recover.banner", &[&name]),
                    text: crate::i18n::ta("recover.banner_text_viewer", &[&draft.age(), &draft.summary()]),
                    buttons: vec![crate::i18n::t("recover.open_in_editor"), crate::i18n::t("recover.later")],
                    primary: Some(0),
                    clicked: None,
                });
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = w;
    }

    fn draw(&mut self, win: &mut Win) -> Flow {
        let w = win;
        // read again when the project name changes (an archive was opened or saved under another name)
        let project = self.archive_target.as_ref().map(|(_, name, _)| name.clone());
        if self.credits_for.as_ref() != Some(&project) {
            w.ui.state.timeline.set_credits(self.credits(project.as_deref()));
            self.credits_for = Some(project);
        }

        self.tell_of_draft(w);
        let raw = w.take_input();
        // nothing to write: the entry is greyed
        let st = &mut w.ui.state;
        if st.shell.tutorial.active() {
            st.shell.tutorial.observe(tessera_studio_ui::tutorial::check::Snapshot { mode: Some(tessera_studio_ui::shell::ModeId::Viewer), ..Default::default() });
        }
        st.shell.disabled = match (st.timeline.s.tl.is_empty(), st.shots.cameras.is_empty()) {
            (true, true) => &["file.export_animation", "file.export_cameras"],
            (true, false) => &["file.export_animation"],
            (false, true) => &["file.export_cameras"],
            (false, false) => &[],
        };
        let mut frame = w.ui.run(raw, &self.info);
        // the pictures of the parts the panel showed, and the list it was asked to give as a file
        // drawn without the staging, which the next frame puts back
        if !w.ui.state.parts_view.wanted.is_empty() {
            w.renderer.set_stage(None);
            w.ui.state.stage.mark_changed();
        }
        if self.part_pictures.pump(&w.ui.ctx, &mut w.renderer, &w.device, &mut self.loaded, &mut w.ui.state.parts_view) {
            w.window.request_redraw();
        }
        // one staging of the gallery drawn alone (it does not depend on the model); the window's own staging goes back on after it
        if self.part_pictures.pump_stages(&w.ui.ctx, &mut w.renderer, &w.device, &mut self.loaded) {
            w.ui.state.stage.mark_changed();
            w.window.request_redraw();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(include) = w.ui.state.export_elements.chosen.take() {
            self.export_elements(include);
        }
        if let Some(save) = w.ui.state.parts_export.take() {
            let csv = tessera_studio_ui::model_panels::parts_csv(&self.info, &w.ui.state.filter);
            if save {
                self.save_parts_csv(w, csv);
            } else {
                w.ui.ctx.copy_text(csv);
                w.ui.state.toast.show(crate::i18n::t("parts.copied"));
            }
        }
        w.give_output(std::mem::take(&mut frame.output.platform_output));
        // the draft banner: open the editor, which offers the draft, or leave it be for now
        match w.ui.state.banner.as_ref().and_then(|b| b.clicked) {
            Some(0) => {
                w.ui.state.banner = None;
                w.ui.state.shell.requested = Some(crate::shell::ModeId::Edit);
            }
            Some(_) => {
                w.ui.state.banner = None;
                self.draft = Some(None);
            }
            None => {}
        }
        // The View chip: angle fades, looking through a shooting camera, lock.
        let dt = w.ui.ctx.input(|i| i.stable_dt).min(0.1);
        let st = &mut w.ui.state;
        let fading = st.view.drive(&mut self.camera, Some(&mut st.shots), Some(&mut st.dock), dt);
        if std::mem::take(&mut st.view.reframe) {
            self.refit = true;
        }
        let repaint_now = fading || frame.output.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.repaint_delay.is_zero());
        let ppp = frame.output.pixels_per_point;
        let vp = frame.viewport.map(|v| v * ppp);
        self.view_rect = vp;
        self.thumbnail_framing(&mut w.ui.state);
        self.shot_window(&w.ui.state);
        // the Save button of the head: into the archive the composition came from, else the scene
        let command = match w.ui.state.shell.take_command() {
            Some("doc.save") => Some(if self.archive_target.is_some() { "file.save" } else if self.scene_path.is_some() { "scene.save_now" } else { "file.save_as" }),
            other => other,
        };
        match command {
            Some("view.frame") => self.refit = true,
            Some("view.gizmos") => self.toggle_gizmos(&mut w.ui.state),
            // Save the scene: into the file it was opened from or last saved to; with none yet, as "save as" does
            Some("scene.save_now") if self.scene_path.is_some() => {
                let path = self.scene_path.clone().unwrap_or_default();
                let message = self.save_scene(&mut w.ui.state, &path);
                w.ui.state.toast.show(message.clone());
                w.ui.state.shots.status = message;
            }
            // Save: into the archive the composition came from or was last exported to; with none yet, as "export" does
            Some("file.save") => {
                #[cfg(target_arch = "wasm32")]
                {
                    let message = self.download_archive(&w.ui.state);
                    w.ui.state.toast.show(message.clone());
                    w.ui.state.shots.status = message;
                }
                #[cfg(not(target_arch = "wasm32"))]
                match self.archive_target.clone() {
                    Some((path, name, include)) => {
                        let message = self.write_archive(w, &path, &name, include);
                        w.ui.state.toast.show(message.clone());
                        w.ui.state.shots.status = message;
                    }
                    None => self.open_save(w),
                }
            }
            Some("file.export_media") => {
                w.ui.state.timeline.open_export();
                // the window belongs to the timeline panel
                w.ui.state.dock.open("timeline");
            }
            Some("file.save_as") => {
                #[cfg(not(target_arch = "wasm32"))]
                self.open_save(w);
                // the browser has no file system: what is saved there is the model with its composition, downloaded
                #[cfg(target_arch = "wasm32")]
                {
                    if self.web_doc.is_some() {
                        let message = self.download_archive(&w.ui.state);
                        w.ui.state.toast.show(message.clone());
                        w.ui.state.shots.status = message;
                    } else {
                        w.ui.state.shell.command = Some("scene.save");
                    }
                }
            }

            #[cfg(not(target_arch = "wasm32"))]
            Some("file.export_model") => {
                let message = self.export_model();
                if !message.is_empty() {
                    say(w, message);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Some("file.import_elements") => self.import_elements(),
            #[cfg(not(target_arch = "wasm32"))]
            Some("file.export_elements") => {
                let notice = self.model_path.as_ref().is_some_and(|p| crate::archive_io::read_notice(p).is_some());
                let model = self.model_path.as_ref().is_some_and(|p| p.is_file());
                let st = &mut w.ui.state;
                st.export_elements.open(notice, model, &st.shots, &st.timeline.s, &st.stage);
            }
            #[cfg(not(target_arch = "wasm32"))]
            Some(id @ ("file.export_animation" | "file.export_cameras" | "file.export_stage")) => {
                let kind = match id {
                    "file.export_animation" => PartKind::Animation,
                    "file.export_cameras" => PartKind::Cameras,
                    _ => PartKind::Stage,
                };
                self.export_part(&w.ui.state, kind);
            }
            #[cfg(not(target_arch = "wasm32"))]
            Some("scene.save" | "scene.save_now") => self.ask_scene(true),
            #[cfg(target_arch = "wasm32")]
            Some("scene.save" | "scene.save_now") => w.ui.state.shots.status = self.save_scene(&mut w.ui.state, &scene_file()),
            #[cfg(not(target_arch = "wasm32"))]
            Some("scene.load") => self.ask_scene(false),
            #[cfg(target_arch = "wasm32")]
            Some("scene.load") => w.ui.state.shots.status = self.load_scene(&mut w.ui.state, &scene_file()),
            _ => {}
        }
        // a system panel answered: do what was waiting for it
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(then) = self.asked.take() {
            then(self, w);
        }
        // the Save-as window
        #[cfg(not(target_arch = "wasm32"))]
        self.save_window(w);
        // A sub-model picked in the tree: draw it highlighted.
        if w.ui.state.tree.take_changed() {
            // what a click can hit may have changed
            self.pick = None;
            let tree = &w.ui.state.tree;
            let ids = tree.selected_ids(&self.info);
            if let Err(e) = ViewMode::select(&mut self.loaded, &mut self.split, &mut w.renderer, &ids, &tree.hidden, &self.info.unofficial, tree.unofficial) {
                w.ui.state.shots.status = e;
            }
        }
        let st = &mut w.ui.state;
        let (lo, hi) = self.scene.bounds().unwrap_or_default();
        let ctx = crate::stage_panel::stage_context(lo, hi);
        // Everything the viewers share: floor, shooting cameras, animation, split screen, staging.
        let last_step = self.info.step_count.max(1);
        let backdrop = self.scene.backdrop();
        let scenes: Vec<&Scene> = match &self.split {
            Some((rest, chosen)) => vec![rest, chosen],
            None => vec![&self.scene],
        };
        let input = tessera_player::frame::FrameInput { ctx, scenes: &scenes, backdrop, view_rect: vp, model: &self.info.name, background: BACKGROUND };
        // In the browser a model that has cuts opens in the montage: paused or playing, the view looks through the camera the cuts
        // choose, with the same frame (else playing jumps from the free view to the 16:9 frame of the shooting camera).
        if cfg!(target_arch = "wasm32") && !self.montage_chosen && !st.timeline.s.tl.cuts.is_empty() {
            self.montage_chosen = true;
            st.view.montage = true;
        }
        st.timeline.s.montage = st.view.montage;
        w.renderer.set_look(tessera_render::Look::from_number(st.timeline.s.extras.model.look));
        w.renderer.set_clay_color(tessera_studio_ui::model_panels::clay_color(&w.ui.ctx));
        // a setting being dragged rebuilds the ground at each move: light meanwhile, in full on release
        w.renderer.set_stage_draft(w.ui.ctx.input(|i| i.pointer.any_down()));
        let out = crate::live::frame(&mut st.stage, &mut st.shots, &mut st.timeline, &mut w.renderer, &mut self.camera, &input, Some((&mut st.step, last_step)));
        if let Some(request) = out.capture {
            let result = crate::shots::capture(&st.shots, request, &mut w.renderer, &scenes, backdrop, &ctx, &self.info.name, &crate::config::shots_dir(), BACKGROUND, &st.stage.state.compositions, &self.camera);
            st.shots.status = crate::shots::describe(&result);
        }
        // the export window's picture of a camera, drawn small and only when it asked
        if let Some((i, size)) = st.shots.preview_wanted.take().filter(|(i, _)| *i < st.shots.cameras.len()) {
            let before = w.renderer.dof();
            w.renderer.set_dof(st.shots.dof_of(i));
            let drawn = match st.shots.preview_time {
                // at a time of the animation, as the export would give it
                Some(t) => st.timeline.render_preview(t, i, size, &st.shots, &st.stage, &mut w.renderer, &scenes, backdrop, &ctx, BACKGROUND),
                None => tessera_player::shots::render_camera(&mut w.renderer, &scenes, backdrop, &st.shots.camera_of(i, &ctx), size, BACKGROUND),
            };
            if let Ok(px) = drawn {
                st.shots.preview = Some((px, size.0, size.1));
            }
            w.renderer.set_dof(before);
        }
        let computing = w.renderer.ground_pending();
        tessera_studio_ui::busy::set(computing);
        if computing {
            w.window.request_redraw();
        }
        let cells = out.cells;
        let picture = out.picture;
        // No gizmos in the split screen or a composition: they would be drawn for the view camera.
        st.gizmo_view = if cells.is_empty() && picture.is_none() && st.show_gizmos { Some(crate::light_gizmos::GizmoView { camera: self.camera, rect: vp, ctx }) } else { None };
        st.gizmo_overlays = match picture.as_ref().filter(|_| st.show_gizmos && st.timeline.playing) {
            Some(p) => picture_gizmo_views(p, ctx, &st.shots.cameras),
            None => Vec::new(),
        };
        // The panels may offer to put a position where a click in the scene lands (see `pick_click`).
        crate::pick::set_context(&w.ui.ctx, ctx);
        // The square button of the View chip: a point of interest where the view looks.
        if st.view.take_new_poi() {
            let id = tessera_stage::next_poi_id(&st.stage.state.pois);
            let mut p = tessera_stage::PoiSpec::new(&id, &crate::i18n::ta("shots.poi_name", &[&(st.stage.state.pois.len() + 1).to_string()]), [0.0; 3]);
            let t = self.camera.target;
            p.set_world([t.x as f64, t.y as f64, t.z as f64], &ctx);
            st.stage.state.pois.push(p);
            st.gizmo.selected = Some(crate::gizmo::Anchor::Poi(st.stage.state.pois.len() - 1));
        }
        // The switches of the Model panel decide, with or without a setting.
        let (step, edges, conditional) = (st.step_option(self.info.step_count), st.timeline.s.extras.model.edges >= 0.5, st.timeline.s.extras.model.conditional >= 0.5);
        for sc in std::iter::once(&mut self.scene).chain(self.split.iter_mut().flat_map(|(a, b)| [a, b])) {
            sc.set_step(step);
            sc.set_edges(edges);
            sc.set_conditional(conditional);
        }
        if std::mem::take(&mut self.refit) && vp[3] > 0.0 {
            self.camera = match self.scene.bounds() {
                Some((lo, hi)) => {
                    let mut camera = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
                    camera.fit_to_points(self.scene.fit_points(), vp[2] / vp[3]);
                    camera
                }
                None => empty_model_camera(),
            };
        }

        if let Some(tex) = w.acquire() {
            let view = tex.texture.create_view(&Default::default());
            let size = w.size();
            // The scenes drawn together; the first one gets the sky and ground.
            let scenes: Vec<&Scene> = match &self.split {
                Some((rest, chosen)) => vec![rest, chosen],
                None => vec![&self.scene],
            };
            let back = self.scene.backdrop();
            // only the camera looked through has a depth of field; the free view and the split screen are sharp
            if let Some(p) = &picture {
                tessera_player::compose::draw_plan(&mut w.renderer, &scenes, back, &p.plan, &p.poses, BACKGROUND, &view, p.frame, Some(OUTSIDE_PICTURE));
            } else if cells.is_empty() {
                let views: Vec<View> = scenes.iter().enumerate().map(|(k, sc)| View { scene: sc, camera: &self.camera, rect: Some(vp), backdrop: if k == 0 { back } else { None } }).collect();
                w.ui.state.view.render(&w.ui.ctx, &mut w.renderer, &view, size, BACKGROUND, &views, Some(&w.ui.state.shots));
            } else {
                let cams: Vec<Camera> = cells.iter().map(|(i, _)| w.ui.state.shots.camera_of(*i, &ctx)).collect();
                let mut views: Vec<View> = Vec::new();
                // each cell is blurred by its own camera's depth of field
                let mut dofs = Vec::new();
                for ((i, r), c) in cells.iter().zip(&cams) {
                    for (k, sc) in scenes.iter().enumerate() {
                        views.push(View { scene: sc, camera: c, rect: Some(*r), backdrop: if k == 0 { back } else { None } });
                        dofs.push(w.ui.state.shots.dof_of(*i));
                    }
                }
                w.renderer.set_view_dofs(dofs);
                crate::performance::draw(&w.ui.ctx, &mut w.renderer, &view, size, BACKGROUND, &views, &Default::default());
            }
            w.ui.paint(&w.device, w.renderer.queue(), &view, [size.0, size.1], frame.output);
            w.present(tex);
        } else {
            w.ui.discard(&w.device, w.renderer.queue(), frame.output);
        }
        if repaint_now || w.ui.state.playing || w.ui.state.timeline.playing || w.ui.state.timeline.job.is_some() || w.ui.state.timeline.finished.is_some() {
            return Flow::Redraw;
        }
        Flow::Idle
    }

    fn events(&mut self, win: &mut Win, event: &WindowEvent, consumed: bool) -> Flow {
        let event = event.clone();
        let resp_consumed = consumed;
        match event {
            WindowEvent::ModifiersChanged(mods) => self.mods = mods.state(),
            WindowEvent::MouseInput { state, button, .. } => match state {
                ElementState::Released => {
                    self.drag = None;
                    win.ui.state.view.end_drag();
                    win.ui.state.gizmo.release();
                    // A left press and release almost in the same place is a click, not an orbit.
                    let click = button == MouseButton::Left && self.press.take().is_some_and(|p| (p.x - self.mouse.x).hypot(p.y - self.mouse.y) < 4.0);
                    if click && inside(self.view_rect, self.mouse) {
                        let now = win.ui.ctx.input(|i| i.time);
                        let double = self.last_click.is_some_and(|(t, p)| now - t < 0.4 && (p.x - self.mouse.x).hypot(p.y - self.mouse.y) < 6.0);
                        self.last_click = if double { None } else { Some((now, self.mouse)) };
                        pick_click(self, win, self.view_rect, self.mouse, double);
                    }
                    win.window.request_redraw();
                }
                // Only start a drag in the 3D area and when no widget took the click. A click on a
                // light's icon grabs the light instead of orbiting.
                ElementState::Pressed if !resp_consumed && inside(self.view_rect, self.mouse) && win.ui.state.shots.looking_comp.is_none() => {
                    let cursor = [self.mouse.x as f32, self.mouse.y as f32];
                    let st = &mut win.ui.state;
                    // The gizmo takes a left press on an icon or on the selected one's arrows and rings.
                    // waiting for a click to aim at or to pick a point: the icon under it is that point, not a handle to grab
                    let pointing = st.shots.aiming || crate::pick::pending(&win.ui.ctx).is_some();
                    let taken = match (button, st.gizmo_view.filter(|_| !pointing)) {
                        (MouseButton::Left, Some(gv)) => st.gizmo.press(&mut st.stage.state, &mut st.shots.cameras, &gv, cursor, st.stage.enabled, st.shots.looking),
                        _ => false,
                    };
                    if taken {
                        if let Some(c) = st.gizmo.selected_camera() {
                            st.shots.selected = Some(c.camera());
                        }
                        win.window.request_redraw();
                    } else {
                        self.drag = Some(button);
                        self.press = (button == MouseButton::Left).then_some(self.mouse);
                        // an orbit turns about what is at the centre of the view, not about a point left in the air;
                        // with Cmd (Ctrl) it keeps the point the camera aims at
                        let keep_aim = self.mods.super_key() || self.mods.control_key();
                        if button == MouseButton::Left && !self.mods.shift_key() && !self.mods.alt_key() && !keep_aim {
                            if let Some(s) = self.surface_ahead(win) {
                                let fwd = (self.camera.target - self.camera.eye()).normalize_or_zero();
                                self.camera.target = self.camera.eye() + fwd * s;
                                self.camera.distance = s;
                            }
                        }
                    }
                }
                ElementState::Pressed => {}
            },
            WindowEvent::CursorMoved { position, .. } => {
                let (dx, dy) = (position.x - self.mouse.x, position.y - self.mouse.y);
                self.mouse = position;
                let h = self.view_rect[3].max(1.0);
                if win.ui.state.gizmo.is_dragging() {
                    let st = &mut win.ui.state;
                    if let Some(gv) = st.gizmo_view {
                        if let Some(crate::gizmo::Anchor::Light(_)) = st.gizmo.drag_to(&mut st.stage.state, &mut st.shots.cameras, &gv, [position.x as f32, position.y as f32]) {
                            st.stage.mark_changed();
                        }
                    }
                    win.window.request_redraw();
                } else if win.ui.state.shots.aiming {
                    // aim mode: light up what the cursor is on; a drag still moves the view
                    let st = &mut win.ui.state;
                    st.aim_hover = st.gizmo_view.and_then(|gv| {
                        let ts = crate::aim::targets(&st.stage.state, &gv.ctx, st.stage.enabled, "");
                        crate::aim::hover(&ts, &gv, [position.x as f32, position.y as f32])
                    });
                    if let Some(btn) = self.drag {
                        if btn == MouseButton::Right || self.mods.shift_key() {
                            st.view.pan(&mut self.camera, dx, dy, h);
                        } else {
                            st.view.orbit(&mut self.camera, dx, dy);
                        }
                    }
                    win.window.request_redraw();
                } else if let Some(btn) = self.drag {
                    if btn == MouseButton::Middle || self.mods.alt_key() {
                        win.ui.state.view.look(&mut self.camera, dx, dy);
                    } else if btn == MouseButton::Right && self.mods.shift_key() {
                        // Shift + right drag: the pan stays level or plumb
                        win.ui.state.view.pan_locked(&mut self.camera, dx, dy, h);
                    } else if btn == MouseButton::Right || self.mods.shift_key() {
                        win.ui.state.view.pan(&mut self.camera, dx, dy, h);
                    } else {
                        win.ui.state.view.orbit(&mut self.camera, dx, dy);
                    }
                    win.window.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } if !resp_consumed && inside(self.view_rect, self.mouse) && win.ui.state.shots.looking_comp.is_none() => {
                let lines = crate::gpu::wheel_lines(&delta);
                // Over the selected icon the wheel turns it; anywhere else it zooms.
                let st = &mut win.ui.state;
                let cursor = [self.mouse.x as f32, self.mouse.y as f32];
                let used = match st.gizmo_view {
                    Some(gv) => st.gizmo.wheel(&mut st.stage.state, &mut st.shots.cameras, &gv, cursor, lines),
                    None => None,
                };
                match used {
                    Some(crate::gizmo::Anchor::Light(_)) => st.stage.mark_changed(),
                    Some(_) => {}
                    None => { st.view.fly_by_default = true; st.view.wheel(&mut self.camera, Some(&mut st.shots), self.mods.shift_key(), self.mods.alt_key(), self.mods.super_key() || self.mods.control_key(), lines) }
                }
                win.window.request_redraw();
            }
            // two fingers pinching on the trackpad zoom, like the wheel
            WindowEvent::PinchGesture { delta, .. } if !resp_consumed && inside(self.view_rect, self.mouse) && win.ui.state.shots.looking_comp.is_none() => {
                win.ui.state.view.fly_by_default = true;
                win.ui.state.view.pinch(&mut self.camera, delta);
                win.window.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !resp_consumed => {
                let last = self.info.step_count.max(1);
                let st = &mut win.ui.state;
                match event.logical_key {
                    Key::Named(NamedKey::Escape) => return crate::host::escape(&win.window),
                    // Cmd / Option + arrows belong to the timeline (start, end, previous and next key)
                    // Shift + arrows pan the camera, Up / Down move it forward and back
                    Key::Named(k @ (NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::ArrowUp | NamedKey::ArrowDown))
                        if (self.mods.shift_key() || matches!(k, NamedKey::ArrowUp | NamedKey::ArrowDown)) && !(self.mods.super_key() || self.mods.alt_key()) =>
                    {
                        if st.view.allow_move() {
                            let h = self.view_rect[3].max(1.0);
                            let n = 24.0;
                            match (k, self.mods.shift_key()) {
                                (NamedKey::ArrowLeft, _) => st.view.pan(&mut self.camera, n, 0.0, h),
                                (NamedKey::ArrowRight, _) => st.view.pan(&mut self.camera, -n, 0.0, h),
                                (NamedKey::ArrowUp, true) => st.view.pan(&mut self.camera, 0.0, n, h),
                                (NamedKey::ArrowDown, true) => st.view.pan(&mut self.camera, 0.0, -n, h),
                                (NamedKey::ArrowUp, false) => st.view.advance(&mut self.camera, 1.0),
                                _ => st.view.advance(&mut self.camera, -1.0),
                            }
                        }
                    }
                    Key::Named(NamedKey::ArrowRight) if !(self.mods.super_key() || self.mods.alt_key()) => st.step = (st.step + 1).min(last),
                    Key::Named(NamedKey::ArrowLeft) if !(self.mods.super_key() || self.mods.alt_key()) => st.step = st.step.saturating_sub(1).max(1),
                    Key::Named(NamedKey::Home) => st.step = 1,
                    Key::Named(NamedKey::End) => st.step = last,
                    // Cmd / Ctrl + S: save the scene
                    Key::Character(c) if c.eq_ignore_ascii_case("s") && self.mods.shift_key() && (self.mods.super_key() || self.mods.control_key()) => st.shell.command = Some("file.save_as"),
                    Key::Character(c) if c.eq_ignore_ascii_case("s") && (self.mods.super_key() || self.mods.control_key()) => st.shell.command = Some("doc.save"),
                    Key::Character(c) if c.eq_ignore_ascii_case("f") => self.refit = true,
                    Key::Character(c) if c.eq_ignore_ascii_case("g") => self.toggle_gizmos(st),
                    Key::Character(c) if c.eq_ignore_ascii_case("k") => {
                        st.timeline.add_key(&mut st.stage, &mut st.shots);
                    }
                    Key::Character(c) if c.eq_ignore_ascii_case("x") => st.gizmo.set_axis(crate::gizmo::Axis::X),
                    Key::Character(c) if c.eq_ignore_ascii_case("y") => st.gizmo.set_axis(crate::gizmo::Axis::Y),
                    Key::Character(c) if c.eq_ignore_ascii_case("z") => st.gizmo.set_axis(crate::gizmo::Axis::Z),
                    _ => return Flow::Idle,
                }
                win.window.request_redraw();
            }
            _ => {}
        }
        Flow::Idle
    }
}

/// The file dialog of the scene commands (desktop): where to save the scene, or which one to open.
/// `None` when it was cancelled (and always in the browser, which downloads instead).
/// What lies round a composition in the 3D area.
const OUTSIDE_PICTURE: [f64; 3] = [0.006, 0.006, 0.007];

/// A click in the 3D view: selects the sub-model of the part under the cursor (the part itself when
/// no sub-model is finer than the whole model). Clicking inside the selection goes up to the assembly
/// it belongs to; a click on nothing clears.
/// Does nothing in the split screen or while the animation moves the model: the cursor no longer
/// matches the model's own space.
/// The parts nobody has: they build to nothing and name themselves as missing (the builder keeps what it built).
pub(crate) fn mark_missing_parts(info: &mut ModelInfo, loaded: &mut Loaded) {
    let names: Vec<String> = info.parts.iter().map(|p| p.0.clone()).collect();
    for name in names {
        if loaded.builder.build(&name).is_ok_and(|g| g.missing.contains(&name)) {
            info.missing_parts.push(tessera_studio_ui::problems::MissingPart::of(&loaded.model, &name));
        }
    }
}

/// The panel's figures for a loaded model, its unofficial parts told apart by the library.
fn model_info(loaded: &mut Loaded) -> ModelInfo {
    let mut info = ModelInfo::new(&loaded.model);
    let resolver = loaded.builder.resolver_mut();
    info.mark_unofficial(&loaded.model, |part| resolver.is_unofficial(part));
    mark_missing_parts(&mut info, loaded);
    let builder = &loaded.builder;
    info.describe(&loaded.colors, |part| builder.part_description(part));
    info
}

fn pick_click(m: &mut ViewMode, win: &mut Win, view_rect: [f32; 4], mouse: PhysicalPosition<f64>, double: bool) {
    let st = &mut win.ui.state;
    if !st.shots.cell_labels.is_empty() || !st.timeline.extras.model.is_identity() {
        return;
    }
    let [x, y, w, h] = view_rect;
    let ndc = ((mouse.x as f32 - x) / w * 2.0 - 1.0, 1.0 - (mouse.y as f32 - y) / h * 2.0);
    let (ro, rd) = m.camera.ray(ndc, w / h);
    // The renderer is Y up, LDraw Y down: its scene is the model turned half a turn about X.
    let (o, d) = ([ro.x as f64, -ro.y as f64, -ro.z as f64], [rd.x as f64, -rd.y as f64, -rd.z as f64]);
    let (unofficial, hidden, out) = (&m.info.unofficial, st.tree.unofficial.hidden, &st.tree.hidden);
    let index = m.pick.get_or_insert_with(|| {
        let mut model = m.loaded.model.clone();
        if hidden {
            model.instances.retain(|i| !unofficial.contains(&i.part));
        }
        if !out.is_empty() {
            model.instances.retain(|i| !out.contains(&i.id));
        }
        tessera_core::PickIndex::build(&mut m.loaded.builder, &model)
    });
    let found = index.pick(&mut m.loaded.builder, o, d, st.step_option(m.info.step_count));
    // Aim mode, or a double-click: the camera aims at what is under the cursor. A highlighted target first (the
    // sun, a light, a point of interest, the model's centre), else a part, else the ground. The eye stays, so
    // the next orbit turns about that point; the mode is over after one aim.
    let picking = crate::pick::pending(&win.ui.ctx).is_some();
    if double || st.shots.aiming || picking {
        let named = st.gizmo_view.and_then(|gv| {
            let ts = crate::aim::targets(&st.stage.state, &gv.ctx, st.stage.enabled, "");
            crate::aim::hover(&ts, &gv, [mouse.x as f32, mouse.y as f32]).map(|i| ts[i].world)
        });
        let ground = m.scene.backdrop().map(|b| b.ground_y);
        // the setting's own relief (a mountain, a canyon wall) counts, not only the floor: the nearest of it and of the model
        let scenery = win.renderer.stage_ray(ro.to_array(), rd.to_array());
        let part = found.map(|(_, t)| t as f32);
        let nearest = match (part, scenery) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let at = match (named, nearest, ground) {
            (Some(w), _, _) => Some(glam::Vec3::new(w[0] as f32, w[1] as f32, w[2] as f32)),
            (None, Some(t), _) => Some(ro + rd * t),
            (None, None, Some(gy)) if rd.y < -1e-4 => Some(ro + rd * ((gy - ro.y) / rd.y)),
            _ => None,
        };
        if let (Some(p), true) = (at, picking) {
            // a target button of the panels was waiting for a point of the scene: it goes there, nothing is aimed
            crate::pick::deliver(&win.ui.ctx, named.unwrap_or([p.x as f64, p.y as f64, p.z as f64]));
            return;
        }
        if let Some(p) = at {
            // a camera selected but not looked through is aimed itself; otherwise it is the view
            let ctx = st.gizmo_view.map(|g| g.ctx);
            match (st.shots.aiming, st.shots.looking, st.shots.selected, ctx) {
                (true, None, Some(i), Some(ctx)) if i < st.shots.cameras.len() => st.shots.cameras[i].aim_world(named.unwrap_or([p.x as f64, p.y as f64, p.z as f64]), &ctx),
                _ => st.view.aim_at(&mut m.camera, p),
            }
            st.shots.aiming = false;
            st.aim_hover = None;
        }
        return;
    }
    // Shift + click: the focus of the camera looked through goes to what is under the cursor.
    if m.mods.shift_key() {
        if let Some((_, t)) = found {
            let ppp = win.ui.ctx.pixels_per_point();
            let st = &mut win.ui.state;
            st.view.focus_on_hit(Some(&mut st.shots), &m.camera, ro, rd, t as f32, Some(egui::pos2(mouse.x as f32 / ppp, mouse.y as f32 / ppp)));
        }
        return;
    }
    let hit = found.map(|h| h.0);
    // the pipette of the tree: the colour of the piece under the cursor becomes the filter
    if st.tree.pipette {
        if let Some(inst) = hit.and_then(|h| m.loaded.model.instances.iter().find(|i| i.id == h)) {
            st.tree.set_colour(Some(inst.color));
        }
        return;
    }
    let selection = m.loaded.model.select_for_click(hit, st.tree.selection);
    st.tree.select(selection);
}

/// Is the pointer inside the 3D area (physical pixels)?
fn inside(rect: [f32; 4], p: PhysicalPosition<f64>) -> bool {
    let [x, y, w, h] = rect;
    let (px, py) = (p.x as f32, p.y as f32);
    px >= x && px < x + w && py >= y && py < y + h
}

impl Mode for ViewMode {
    fn file_on_disk(&self) -> Option<std::path::PathBuf> {
        self.model_path.clone().filter(|p| p.is_file())
    }

    fn working(&self, win: &Win) -> bool {
        win.ui.state.timeline.job.is_some() || win.ui.state.timeline.finished.is_some()
    }

    fn title(&self) -> String {
        self.info.name.clone()
    }

    fn redraw(&mut self, win: &mut Win) -> Flow {
        self.draw(win)
    }

    fn window_event(&mut self, win: &mut Win, event: &WindowEvent, consumed: bool) -> Flow {
        self.events(win, event, consumed)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn mcp(&mut self, win: &mut Win, tool: &str, args: &serde_json::Value) -> Result<crate::mcp::McpReply, String> {
        self.mcp_exec(win, tool, args)
    }

    fn activate(&mut self, win: &mut Win, _as_id: crate::shell::ModeId) {
        win.ui.state.composed = true;
        // a draft told of before may have been taken or ignored in the editor since: look again
        if matches!(self.draft, Some(Some(_))) {
            self.draft = None;
        }
        win.ui.state.banner = None;
        // Order of precedence, weakest first: the archive, then the scene file, then the command line's `--stage`.
        if let Some(archive) = self.pending_archive.take() {
            self.thumb_pose = archive.thumbnail_pose;
            archive.apply(&mut win.ui.state.stage, &mut win.ui.state.shots, &mut win.ui.state.timeline.s);
            win.ui.state.toast.show(crate::i18n::ta("archive.opened", &[&archive.name]));
        }
        if let Some(path) = self.pending_scene.take() {
            win.ui.state.shots.status = self.load_scene(&mut win.ui.state, &path);
        }
        if let Some(text) = self.pending_scene_text.take() {
            win.ui.state.shots.status = match win.ui.state.load_scene_json(&text) {
                Ok(()) => crate::i18n::t("scene.loaded"),
                Err(e) => e,
            };
        }
        if let Some(name) = self.cli_stage.take() {
            match crate::stage_panel::StageUi::with_scene(&name) {
                Ok(stage) => win.ui.state.stage = stage,
                Err(e) => win.ui.state.shots.status = e,
            }
        }
        if std::mem::take(&mut self.start_split) {
            win.ui.state.shots.split = true;
        }
        // The view is framed again only when the model changed (or at the first opening, `refit` already set):
        // coming back from another mode, the camera is where it was left.
        if self.refresh(win) {
            self.refit = true;
        }
        // Coming back from another mode (the Notice draws its pictures with the renderer's staging cleared): put the
        // staging back and apply the animation at the playhead again, without waiting for a play.
        win.ui.state.stage.mark_changed();
        win.ui.state.timeline.s.dirty = true;
        if std::mem::take(&mut self.start_timeline) {
            win.ui.state.dock.open("timeline");
        }
    }
}

/// The views the gizmos are drawn in over a composition or a transition: for the picture that shows most (the one giving
/// way until the middle of a transition), the whole frame for a camera alone, else each layer with its camera, put where
/// the layer puts that camera's picture (cut out where it is, or shrunk to cover the layer when it fills it).
fn picture_gizmo_views(p: &tessera_player::frame::Picture, ctx: tessera_stage::ModelContext, cameras: &[tessera_stage::ShotCamera]) -> Vec<(crate::light_gizmos::GizmoView, [f32; 4], Option<usize>)> {
    use tessera_render::PlanSide;
    let side = match &p.plan.from {
        Some((from, tr)) if tr.progress < 0.5 => from,
        _ => &p.plan.to,
    };
    let [fx, fy, fw, fh] = p.frame;
    // a camera does not draw its own gizmo in its own picture: its eye is the point of view, which flickers
    let own = |camera: usize| p.plan.cameras.get(camera).and_then(|id| cameras.iter().position(|c| c.id == *id));
    let view = |camera: usize, rect: [f32; 4], clip: [f32; 4]| p.poses.get(camera).map(|(c, _)| (crate::light_gizmos::GizmoView { camera: *c, rect, ctx }, clip, own(camera)));
    match side {
        PlanSide::Camera(i) => view(*i, p.frame, p.frame).into_iter().collect(),
        PlanSide::Layers { layers, .. } => layers
            .iter()
            .filter(|l| l.opacity > 0.0)
            .filter_map(|l| {
                let lo = [0, 1].map(|k| l.corners.iter().map(|c| c[k]).fold(f32::MAX, f32::min));
                let hi = [0, 1].map(|k| l.corners.iter().map(|c| c[k]).fold(f32::MIN, f32::max));
                let clip = [fx + lo[0] * fw, fy + lo[1] * fh, (hi[0] - lo[0]) * fw, (hi[1] - lo[1]) * fh];
                let rect = if l.fill {
                    let scale = (hi[0] - lo[0]).max(hi[1] - lo[1]).clamp(0.01, 1.0);
                    let (cx, cy) = (fx + (lo[0] + hi[0]) * 0.5 * fw, fy + (lo[1] + hi[1]) * 0.5 * fh);
                    [cx - fw * scale * 0.5, cy - fh * scale * 0.5, fw * scale, fh * scale]
                } else {
                    p.frame
                };
                view(l.camera, rect, clip)
            })
            .collect(),
    }
}

impl ViewMode {
    /// How far the nearest surface is along the view axis (what is at the centre of the screen): the relief of the setting
    /// (a mountain, a canyon wall) or the model's box. None when there is none (the sky).
    fn surface_ahead(&self, win: &Win) -> Option<f32> {
        let eye = self.camera.eye();
        let fwd = (self.camera.target - eye).normalize_or_zero();
        if fwd == glam::Vec3::ZERO {
            return None;
        }
        let scenery = win.renderer.stage_ray(eye.to_array(), fwd.to_array());
        let model = self.scene.bounds().and_then(|(lo, hi)| {
            let f = |v: glam::Vec3| [v.x as f64, v.y as f64, v.z as f64];
            tessera_core::pick::ray_aabb(f(eye), f(fwd), f(lo), f(hi))
        });
        [scenery, model.map(|t| t as f32)].into_iter().flatten().filter(|t| *t > 1.0).min_by(f32::total_cmp)
    }
}
