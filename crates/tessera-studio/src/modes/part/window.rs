//! The part editor in its window: pointer, keys and each frame.

use super::*;
use winit::keyboard::{KeyCode, PhysicalKey};
use super::guides;

/// The system panel that answers `question`; `part` is the file being edited.
#[cfg(not(target_arch = "wasm32"))]
fn panel_for(question: &Question, part: Option<&Path>) -> crate::host::SavePanel {
    let part = part.map(Path::to_path_buf);
    let save = |name: String, folder: Option<PathBuf>| -> crate::host::SavePanel {
        Box::new(move || {
            let mut panel = rfd::FileDialog::new().add_filter("LDraw", &["dat"]).set_file_name(name);
            if let Some(folder) = folder.filter(|f| !f.as_os_str().is_empty()) {
                panel = panel.set_directory(folder);
            }
            panel.save_file()
        })
    };
    match question {
        Question::Place => {
            let name = part.as_ref().and_then(|p| p.file_name()).map_or_else(|| "part.dat".to_string(), |n| n.to_string_lossy().into_owned());
            save(name, part.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf))
        }
        Question::PrimPlace { name, .. } => save(name.clone(), None),
        Question::Image(_) => Box::new(|| rfd::FileDialog::new().add_filter("Image", &["png", "jpg", "jpeg"]).pick_file()),
        Question::Replace { file, .. } => {
            let (file, message) = (file.clone(), ta("part.overwrite", &[&file.display().to_string()]));
            Box::new(move || {
                let said = rfd::MessageDialog::new().set_description(message).set_buttons(rfd::MessageButtons::YesNo).show();
                (said == rfd::MessageDialogResult::Yes).then_some(file)
            })
        }
    }
}

impl PartMode {
    pub(crate) fn new(win: &mut Win, mut d: Data, proxy: EventLoopProxy<AppEvent>) -> Result<PartMode, String> {
        // In the browser the part's library files may not be here yet: show nothing and build again
        // when they arrive.
        let ready = d.missing().is_empty();
        let scene = if ready { d.scene(&mut win.renderer)? } else { d.scene_of(&mut win.renderer, "0 empty\n")? };
        let refit_after_build = !ready;
        let camera = fit_camera(&scene, 1.4);
        d.target = camera.target;
        let live = Live {
            scene,
            camera,
            view_rect: [0.0; 4],
            cursor: PhysicalPosition::new(0.0, 0.0),
            drag: Drag::None,
            mods: ModifiersState::empty(),
            refit: true,
            stale: !ready,
            dressed: d.dressing(),
            draft_scene: None,
        };
        Ok(PartMode {
            proxy,
            fetching: false,
            refit_after_build,
            data: d,
            live,
            #[cfg(not(target_arch = "wasm32"))]
            panel: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            asked: None,
        })
    }

    fn draw(&mut self, win: &mut Win) -> Flow {
        let (d, l) = (&mut self.data, &mut self.live);
        let ctx = win.ui.ctx.clone();
        let raw = win.egui_state.take_egui_input(&win.window);
        let title = d.title();
        if win.ui.state.shell.tutorial.active() {
            if let Some(chapter) = win.ui.state.shell.tutorial.player().map(|p| p.current_chapter().clone()).filter(|c| c.part) {
                if d.take_pictures(&chapter.id, &chapter.images) {
                    l.refit = true;
                }
            }
            let snapshot = d.tutorial_snapshot();
            win.ui.state.shell.tutorial.observe(snapshot);
        }
        for r in d.refs.values_mut() {
            r.texture.get_or_insert_with(|| ctx.load_texture(format!("part_ref_{}", r.name), (*r.pixels).clone(), egui::TextureOptions::LINEAR));
        }
        let mut panels = d.panels(&l.camera, Some(&mut win.ui.state.shell));
        let (mut out, actions, vp_pts) = draw(&ctx, raw, &mut panels);
        win.egui_state.handle_platform_output(&win.window, std::mem::take(&mut out.platform_output));
        // Commands from the menu bar.
        let mut actions = actions;
        match win.ui.state.shell.take_command() {
            Some("file.open") => actions.push(Action::Open),
            Some("file.save") => actions.push(Action::Save),
            Some("file.save_as") => actions.push(Action::SaveAs),
            Some("edit.undo") => actions.push(Action::Undo),
            Some("edit.redo") => actions.push(Action::Redo),
            Some("view.frame") => l.refit = true,
            Some("edit.duplicate") => actions.push(Action::Duplicate),
            Some("edit.delete") => actions.push(Action::Delete),
            Some("part.primgen") => d.primgen_open = !d.locked,
            Some("part.origin") => d.origin_open = !d.locked,
            Some("part.readonly") => actions.push(Action::SetLocked(!d.locked)),
            Some(c) if c.starts_with("part.") && !d.locked => d.tool = super::ops::OpDialog::open(c, d.selected.is_some()),
            _ => {}
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let fading = d.view.drive(&mut l.camera, None, None, dt);
        let repaint_now = fading || out.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.repaint_delay.is_zero());
        let ppp = out.pixels_per_point;
        l.view_rect = vp_pts.map(|v| v * ppp);
        win.window.set_title(&crate::host::window_title(&title));

        d.target = l.camera.target;
        if actions.contains(&Action::Open) {
            crate::gpu::open_dialog(&self.proxy, &mut win.ui.state.shell);
        }
        let layout_before = d.shown_layout();
        // a draft taken or looked at from the start screen: the document comes to the front
        if actions.iter().any(|a| matches!(a, Action::TakeDraft | Action::CompareDraft(true))) {
            win.ui.state.shell.start = false;
        }
        if d.apply(actions) {
            l.stale = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(question) = d.question.take() {
            if self.asked.is_none() {
                self.panel.start(panel_for(&question, d.path.as_deref()));
                self.asked = Some(question);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(place) = self.panel.take() {
            if let Some(question) = self.asked.take() {
                d.answer(question, place);
                l.stale = true;
            }
        }
        if d.shown_layout() != layout_before {
            l.refit = true;
        }
        // While files are on their way, do not look again: finding what is missing builds the whole
        // model, which is slow for a big one.
        // another way of telling the faces apart is another picture
        if std::mem::replace(&mut l.dressed, d.dressing()) != d.dressing() {
            l.stale = true;
        }
        if l.stale && !self.fetching {
            let missing = d.missing();
            if missing.is_empty() {
                match d.scene(&mut win.renderer) {
                    Ok(s) => {
                        l.scene = s;
                        if std::mem::take(&mut self.refit_after_build) {
                            l.refit = true;
                        }
                    }
                    Err(e) => d.status = e,
                }
                l.stale = false;
            } else {
                self.fetching = true;
                d.fetch(missing, &self.proxy);
            }
        }
        match d.draft.as_ref().filter(|_| d.comparing).map(|x| x.text.clone()) {
            Some(text) if l.draft_scene.is_none() => match d.scene_of(&mut win.renderer, &text) {
                Ok(s) => {
                    l.draft_scene = Some(s);
                    // what the draft adds must be in the picture too
                    l.refit = true;
                    win.window.request_redraw();
                }
                Err(e) => d.status = e,
            },
            Some(_) => {}
            None => l.draft_scene = None,
        }
        if std::mem::take(&mut l.refit) && l.view_rect[3] > 0.0 {
            let first = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect)[0].rect;
            l.camera = fit_both(&l.scene, l.draft_scene.as_ref(), first[2] / first[3]);
            if matches!(d.shown_layout(), ViewLayout::Two | ViewLayout::Quad) {
                guides::frame(&mut l.camera, &l.scene.fit_points(), d.refs.iter().map(|(k, r)| (*k, r)), first[2] / first[3]);
            }
            // The overlay of this frame was drawn with the old camera: draw again (the desktop gets
            // this from egui's own repaint requests, a browser only redraws on events).
            win.window.request_redraw();
        }

        if let Some(tex) = win.acquire() {
            let view = tex.texture.create_view(&Default::default());
            let size = win.size();
            l.scene.set_faces(d.shading != Shading::Wire);
            win.renderer.set_bfc_view(d.shading == Shading::Bfc);
            if let Some(s) = &mut l.draft_scene {
                s.set_faces(d.shading != Shading::Wire);
            }
            let slots = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect);
            let draft_scene = l.draft_scene.as_ref().filter(|_| d.comparing);
            let views: Vec<View> = slots.iter().enumerate().map(|(i, s)| View { scene: draft_scene.filter(|_| i == 1).unwrap_or(&l.scene), camera: &s.camera, rect: Some(s.rect), backdrop: None }).collect();
            d.view.render(&win.ui.ctx, &mut win.renderer, &view, size, BACKGROUND, &views, None);
            win.ui.paint(&win.device, win.renderer.queue(), &view, [size.0, size.1], out);
            win.present(tex);
        } else {
            win.ui.discard(&win.device, win.renderer.queue(), out);
        }
        if repaint_now {
            return Flow::Redraw;
        }
        Flow::Idle
    }

    /// Keys that type the length of the stretch being drawn. Digits are read from their place on
    /// the keyboard, as some layouts need ⇧ for them, which here holds the direction.
    fn type_length(&mut self, physical: PhysicalKey, key: &Key) -> Option<Flow> {
        let (d, l) = (&mut self.data, &mut self.live);
        if l.mods.control_key() || l.mods.super_key() || !d.draw.as_ref().is_some_and(|x| !x.points.is_empty()) {
            return None;
        }
        let digit = match physical {
            PhysicalKey::Code(code) => {
                const ROW: [KeyCode; 10] = [KeyCode::Digit0, KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9];
                const PAD: [KeyCode; 10] = [KeyCode::Numpad0, KeyCode::Numpad1, KeyCode::Numpad2, KeyCode::Numpad3, KeyCode::Numpad4, KeyCode::Numpad5, KeyCode::Numpad6, KeyCode::Numpad7, KeyCode::Numpad8, KeyCode::Numpad9];
                ROW.iter().position(|k| *k == code).or_else(|| PAD.iter().position(|k| *k == code))
            }
            _ => None,
        };
        let draw = d.draw.as_mut()?;
        let mut place = None;
        match key {
            _ if digit.is_some() => draw.typed.push(char::from(b'0' + digit? as u8)),
            Key::Character(c) if matches!(c.as_str(), "." | ",") && !draw.typed.contains('.') => draw.typed.push('.'),
            Key::Named(NamedKey::Backspace) if !draw.typed.is_empty() => {
                draw.typed.pop();
            }
            Key::Named(NamedKey::Escape) if !draw.typed.is_empty() => draw.typed.clear(),
            Key::Named(NamedKey::Enter) if draw.length().is_some() => place = draw.hover.map(|(p, _)| p),
            _ => return None,
        }
        if let Some(at) = place {
            if d.apply(vec![Action::PlacePoint(at)]) {
                l.stale = true;
            }
        }
        rehover(d, l);
        Some(Flow::Redraw)
    }

    fn key(&mut self, win: &mut Win, key: Key) -> Flow {
        let (d, l) = (&mut self.data, &mut self.live);
        let cmd = l.mods.control_key() || l.mods.super_key();
        let mut actions = Vec::new();
        match key {
            Key::Named(NamedKey::Escape) if d.comparing => actions.push(Action::CompareDraft(false)),
            Key::Named(NamedKey::Escape) if d.placing.is_some() => actions.push(Action::CancelPlacing),
            Key::Character(c) if !cmd && d.placing.is_some() && matches!(c.to_lowercase().as_str(), "r" | "x" | "y" | "z") => {
                let p = d.placing.as_mut().expect("placing");
                match c.to_lowercase().as_str() {
                    "r" => p.turn_by(if l.mods.shift_key() { 15.0 } else { 90.0 }),
                    "x" => p.toggle(place::Axis::X),
                    "y" => p.toggle(place::Axis::Y),
                    _ => p.toggle(place::Axis::Z),
                }
                return Flow::Redraw;
            }
            Key::Named(NamedKey::Escape) if d.draw.is_some() => {
                let draw = d.draw.as_mut().expect("drawing");
                if draw.points.is_empty() {
                    d.draw = None;
                } else {
                    draw.points.clear();
                }
                return Flow::Redraw;
            }
            Key::Named(NamedKey::Escape) if d.manipulating.is_some() => {
                d.manipulating = None;
                return Flow::Redraw;
            }
            Key::Named(NamedKey::Escape) => return crate::host::escape(&win.window),
            // while drawing, they take back a point, then leave the tool
            Key::Named(NamedKey::Delete | NamedKey::Backspace) if d.draw.as_ref().is_some_and(|x| !x.points.is_empty()) => actions.push(Action::UndoPoint),
            Key::Named(NamedKey::Delete | NamedKey::Backspace) => actions.push(Action::Delete),
            Key::Named(arrow @ (NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::ArrowUp | NamedKey::ArrowDown | NamedKey::PageUp | NamedKey::PageDown)) => {
                let step = d.grid.max(1.0);
                let slots = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect);
                let cam = slots[under(d.shown_layout(), d.views, &l.camera, l.view_rect, l.cursor)].camera;
                actions.push(Action::MoveSelection(match arrow {
                    NamedKey::ArrowLeft => drawing::nudge(&cam, -1, 0, step),
                    NamedKey::ArrowRight => drawing::nudge(&cam, 1, 0, step),
                    NamedKey::ArrowUp => drawing::nudge(&cam, 0, 1, step),
                    NamedKey::ArrowDown => drawing::nudge(&cam, 0, -1, step),
                    // LDraw's Y points down
                    NamedKey::PageUp => [0.0, -step, 0.0],
                    _ => [0.0, step, 0.0],
                }));
            }
            Key::Character(c) => match c.to_lowercase().as_str() {
                "f" if !cmd => l.refit = true,
                "v" if !cmd => actions.push(Action::Tool(None)),
                "g" if !cmd => actions.push(Action::Manipulate(Some(manipulate::Manip::Move))),
                "r" if !cmd => actions.push(Action::Manipulate(Some(manipulate::Manip::Rotate))),
                "s" if !cmd => actions.push(Action::Manipulate(Some(manipulate::Manip::Scale))),
                "x" if !cmd => actions.push(Action::Mirror { axis: 0, copy: l.mods.shift_key() }),
                "m" if !cmd => actions.push(Action::OpenTool("part.merge")),
                "e" if !cmd && !d.locked => actions.push(Action::OpenTool("part.extrude")),
                "t" if !cmd => actions.push(Action::Tool(Some(3))),
                "q" if !cmd => actions.push(Action::Tool(Some(4))),
                "l" if !cmd => actions.push(Action::Tool(Some(2))),
                "c" if !cmd => actions.push(Action::Tool(Some(5))),
                "s" if cmd && l.mods.shift_key() => actions.push(Action::SaveAs),
                "s" if cmd => actions.push(Action::Save),
                "a" if cmd => actions.push(Action::SelectAll),
                "c" if cmd => actions.push(Action::Copy),
                "x" if cmd => actions.push(Action::Cut),
                "v" if cmd => actions.push(Action::Paste),
                "d" if cmd => actions.push(Action::Duplicate),
                "0" if !cmd => actions.push(Action::PickMode(PickMode::Auto)),
                "1" if !cmd => actions.push(Action::PickMode(PickMode::Vertex)),
                "2" if !cmd => actions.push(Action::PickMode(PickMode::Edge)),
                "3" if !cmd => actions.push(Action::PickMode(PickMode::Face)),
                "4" if !cmd => actions.push(Action::PickMode(PickMode::Sub)),
                "z" if cmd && l.mods.shift_key() => actions.push(Action::Redo),
                "z" if cmd => actions.push(Action::Undo),
                "y" if cmd => actions.push(Action::Redo),
                _ => return Flow::Idle,
            },
            _ => return Flow::Idle,
        }
        if d.apply(actions) {
            l.stale = true;
        }
        Flow::Redraw
    }
}

/// Brings the ghost under the cursor.
fn track(d: &mut Data, cam: &Camera, rect: [f32; 4], cursor: [f32; 2]) {
    let level = d.spawn_point();
    let caught = d.caught();
    if let Some(p) = &mut d.placing {
        p.spot = place::spot(&d.ed.doc, &d.hidden, &p.surfaces, cam, rect, cursor, level, d.grid, caught);
    }
}

/// Where the point being drawn would go in the view under the cursor.
fn draw_target(d: &Data, cam: &Camera, rect: [f32; 4], cursor: [f32; 2], straight: bool) -> Option<(P3, drawing::Snap)> {
    let last = d.draw.as_ref().and_then(|x| x.points.last().copied());
    let level = last.unwrap_or_else(|| {
        let at = d.spawn_point();
        [at[0], 0.0, at[2]]
    });
    let (to, kind) = drawing::snap_cursor(&d.ed.doc, &d.hidden, &[], cam, rect, cursor, level, d.grid, d.caught())?;
    let (Some(from), Some(draw)) = (last, &d.draw) else { return Some((to, kind)) };
    // the plane of a flat view; in perspective, the two directions the cursor goes furthest
    let plane = straight.then(|| {
        guides::Axes::of(cam, rect).map_or_else(
            || {
                let gap: [f64; 3] = std::array::from_fn(|k| (to[k] - from[k]).abs());
                let least = (0..3).min_by(|a, b| gap[*a].total_cmp(&gap[*b])).unwrap_or(1);
                match least {
                    0 => (2, 1),
                    1 => (0, 2),
                    _ => (0, 1),
                }
            },
            |a| (a.h, a.v),
        )
    });
    Some(drawing::aimed(from, to, kind, plane, draw.length(), d.grid))
}

/// Works out the point being drawn again: the cursor moved, or what holds it changed.
fn rehover(d: &mut Data, l: &Live) {
    if d.draw.is_none() || !inside(l.view_rect, l.cursor) {
        return;
    }
    let cur = [l.cursor.x as f32, l.cursor.y as f32];
    let slot = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect)[under(d.shown_layout(), d.views, &l.camera, l.view_rect, l.cursor)];
    let hover = draw_target(d, &slot.camera, slot.rect, cur, l.mods.shift_key());
    if let Some(draw) = &mut d.draw {
        draw.hover = hover;
    }
}

impl Mode for PartMode {
    fn file_on_disk(&self) -> Option<std::path::PathBuf> {
        self.data.path.clone().filter(|p| p.is_file())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn mcp(&mut self, _win: &mut Win, _tool: &str, _args: &serde_json::Value) -> Result<crate::mcp::McpReply, String> {
        Err("the part editor has no MCP tools yet: switch to Edit > Model, or to Viewer".to_string())
    }
    fn title(&self) -> String {
        self.data.title()
    }

    fn redraw(&mut self, win: &mut Win) -> Flow {
        self.draw(win)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn autosave(&mut self) {
        self.data.autosave();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn recover(&mut self) {
        self.data.recover();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn drop_autosave(&mut self) {
        self.data.kept.drop_copy();
    }

    fn unsaved(&self) -> Option<String> {
        self.data.dirty().then(|| self.data.title().trim_end_matches(" *").to_string())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save_panel(&self) -> Option<crate::host::SavePanel> {
        // a part never saved: ask where
        if self.data.path.as_ref().is_some_and(|p| p.exists()) {
            return None;
        }
        Some(panel_for(&Question::Place, self.data.path.as_deref()))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn save_unsaved(&mut self, place: Option<std::path::PathBuf>) -> bool {
        let d = &mut self.data;
        match place {
            Some(file) => d.save_to(file),
            None => d.save(),
        }
        !d.dirty()
    }

    fn activate(&mut self, _win: &mut Win, _as_id: ModeId) {
        self.live.refit = true;
        self.live.stale = true;
    }

    fn user_event(&mut self, _win: &mut Win, event: &AppEvent) -> Flow {
        match event {
            AppEvent::LibraryReady => {
                self.fetching = false;
                self.live.stale = true;
            }
            AppEvent::Opened { name, text } => {
                self.data.load_text(name, text);
                self.live.stale = true;
                self.refit_after_build = true;
            }
            #[cfg(not(target_arch = "wasm32"))]
            AppEvent::Mcp(_) => return Flow::Idle,
            AppEvent::Gpu(_) => return Flow::Idle,
        }
        Flow::Redraw
    }

    fn window_event(&mut self, win: &mut Win, event: &WindowEvent, consumed: bool) -> Flow {
        let (d, l) = (&mut self.data, &mut self.live);
        let event = event.clone();
        match event {
            WindowEvent::ModifiersChanged(m) => {
                l.mods = m.state();
                // ⇧ straightens the stretch being drawn at once
                if d.draw.as_ref().is_some_and(|x| !x.points.is_empty()) {
                    rehover(d, l);
                    win.window.request_redraw();
                }
                // ⌥ shows at once on the markers and the switch
                if std::mem::replace(&mut d.alt, l.mods.alt_key()) != d.alt {
                    return Flow::Redraw;
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } if !consumed && inside(l.view_rect, l.cursor) => match button {
                MouseButton::Left if d.read_only || d.comparing => {}
                MouseButton::Left => {
                    d.coalesce = None;
                    let cur = [l.cursor.x as f32, l.cursor.y as f32];
                    let slots = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect);
                    let Some(slot) = slots.iter().position(|s| inside(s.rect, l.cursor)) else { return Flow::Idle };
                    let (cam, rect) = (slots[slot].camera, slots[slot].rect);
                    if d.placing.is_some() {
                        track(d, &cam, rect, cur);
                        if d.apply(vec![Action::Place { keep: l.mods.shift_key() }]) {
                            l.stale = true;
                        }
                        return Flow::Redraw;
                    }
                    if d.draw.is_some() {
                        if let Some((at, _)) = draw_target(d, &cam, rect, cur, l.mods.shift_key()) {
                            if d.apply(vec![Action::PlacePoint(at)]) {
                                l.stale = true;
                            }
                        }
                        return Flow::Redraw;
                    }
                    // an arrow or a ring of the gizmo goes first
                    if d.manipulating == Some(manipulate::Manip::Scale) && !d.locked {
                        if let Some(at) = d.pivot() {
                            let held = manipulate::handles(&cam, rect, at).into_iter().find(|(_, s)| (s[0] - cur[0]).hypot(s[1] - cur[1]) <= 14.0);
                            if let Some((axis, _)) = held {
                                let held = d.held(true);
                                d.ed.checkpoint();
                                l.drag = Drag::Scale { held, at, axis, press: cur, moved: false, slot };
                                return Flow::Redraw;
                            }
                        }
                    } else if d.manipulating.is_some() && !d.locked {
                        if let Some(at) = d.pivot() {
                            if d.gizmo.press(&manipulate::gizmo_view(cam, rect), manipulate::world(at), cur) {
                                // a corner picked: the arrows move that corner, the rings turn its line
                                let held = d.held(d.gizmo.mode != crate::gizmo::Mode::Move);
                                d.ed.checkpoint();
                                l.drag = Drag::Gizmo { held, at, moved: false, slot };
                                return Flow::Redraw;
                            }
                        }
                    }
                    // the arrow of an extrusion is dragged to set how far it goes
                    if let Some((base, tip, distance)) = d.extrusion_arrow() {
                        if let (Some(a), Some(b)) = (project(&cam, rect, base), project(&cam, rect, tip)) {
                            let per = [(b[0] - a[0]) / distance as f32, (b[1] - a[1]) / distance as f32];
                            if (b[0] - cur[0]).hypot(b[1] - cur[1]) <= 16.0 && per[0].hypot(per[1]) > 0.2 {
                                l.drag = Drag::Extrude { from: distance, press: cur, per };
                                return Flow::Redraw;
                            }
                        }
                    }
                    let drawn = picking::drawn(&d.ed.doc, d.builder.resolver_mut());
                    let hit = picking::pick(&d.ed.doc, &cam, rect, cur, d.selected, d.pick_mode, d.alone(), &d.hidden, &drawn, d.shading == Shading::Wire);
                    if d.pick_mode == PickMode::Edge && !d.locked {
                        if let Some((hit, edge)) = hit.and_then(|h| edges::of_hit(&d.ed.doc, h).map(|e| (h, e))) {
                            let now = web_time::Instant::now();
                            let double = d.last_click.is_some_and(|(at, was)| now.duration_since(at).as_millis() < 400 && (was[0] - cur[0]).hypot(was[1] - cur[1]) < 6.0);
                            d.last_click = Some((now, cur));
                            if double || l.mods.shift_key() {
                                if double {
                                    let ring = loop_of(&d.ed.doc, &d.hidden, edge);
                                    edges::add(&mut d.edges, ring);
                                } else {
                                    edges::toggle(&mut d.edges, edge);
                                }
                                d.selected = None;
                                d.also.clear();
                                d.vertex = None;
                                d.side = None;
                                return Flow::Redraw;
                            }
                            // several edges picked: pressing one of them drags them all
                            if d.edges.len() > 1 && edges::has(&d.edges, edge) {
                                d.selected = None;
                                d.also.clear();
                                d.vertex = None;
                                d.side = None;
                                let held = d.held(false);
                                d.ed.checkpoint();
                                l.drag = Drag::Move { held, press: cur, anchor: edge[0], applied: [0.0; 3], moved: false, slot, click: Some(hit) };
                                return Flow::Redraw;
                            }
                            d.edges = vec![edge];
                        }
                    } else if !l.mods.shift_key() {
                        d.edges.clear();
                    }
                    if hit.is_none() {
                        // empty space: a rectangle (a plain click there still clears)
                        let add = l.mods.shift_key();
                        if !add {
                            d.selected = None;
                            d.also.clear();
                            d.vertex = None;
                            d.side = None;
                            d.edges.clear();
                        }
                        l.drag = Drag::Marquee { from: cur, add, slot };
                        d.marquee = Some([cur[0], cur[1], cur[0], cur[1]]);
                        return Flow::Redraw;
                    }
                    if let (true, Some(Hit::Vertex(id, _) | Hit::Side(id, _) | Hit::Prim(id))) = (l.mods.shift_key(), hit) {
                        // Shift+click adds a line to the selection, or removes it.
                        if d.selected == Some(id) {
                            d.selected = d.also.pop_first();
                        } else if !d.also.remove(&id) {
                            if let Some(s) = d.selected {
                                d.also.insert(s);
                            }
                            d.selected = Some(id);
                        }
                        d.vertex = None;
                        d.side = None;
                        return Flow::Redraw;
                    }
                    // with several lines selected, pressing on them drags them all, corners and sides included
                    if let Some(hit) = hit.filter(|h| !d.locked && !d.also.is_empty() && on_selection(&d.ed.doc, &d.selection_ids(), *h)) {
                        let (id, corner) = match hit {
                            Hit::Vertex(id, i) | Hit::Side(id, i) => (id, i),
                            Hit::Prim(id) => (id, 0),
                        };
                        // a sub-file has no corner: its origin carries the drag
                        let anchor = d.ed.doc.get(id).and_then(|p| match p {
                            Prim::Ref { matrix, .. } => Some([matrix[3], matrix[7], matrix[11]]),
                            _ => p.points().get(corner).copied(),
                        });
                        if let Some(anchor) = anchor {
                            d.vertex = None;
                            d.side = None;
                            let held = d.held(false);
                            d.ed.checkpoint();
                            l.drag = Drag::Move { held, press: cur, anchor, applied: [0.0; 3], moved: false, slot, click: Some(hit) };
                        }
                        return Flow::Redraw;
                    }
                    // pressing on a line of the selection keeps it whole, to drag it
                    let held = matches!(hit, Some(Hit::Prim(id)) if d.selected == Some(id) || d.also.contains(&id));
                    if !held {
                        d.also.clear();
                    }
                    match hit {
                        Some(Hit::Vertex(id, i)) => {
                            d.selected = Some(id);
                            d.vertex = Some(i);
                            d.side = None;
                            let start = d.ed.doc.get(id).map(|p| p.points()[i]).unwrap_or_default();
                            if !d.locked {
                                let held = d.held(false);
                                d.ed.checkpoint(); // the whole drag is one undo step
                                l.drag = Drag::Vertex { held, press: cur, start, moved: false, slot };
                            }
                        }
                        Some(Hit::Side(id, i)) => {
                            d.selected = Some(id);
                            d.vertex = None;
                            d.side = Some(i);
                            let anchor = d.ed.doc.get(id).and_then(|p| p.points().get(i).copied());
                            if let Some(anchor) = anchor.filter(|_| !d.locked) {
                                let held = d.held(false);
                                d.ed.checkpoint();
                                l.drag = Drag::Move { held, press: cur, anchor, applied: [0.0; 3], moved: false, slot, click: None };
                            }
                        }
                        Some(Hit::Prim(id)) => {
                            if let Some(other) = d.selected.filter(|s| held && *s != id) {
                                d.also.insert(other);
                            }
                            d.also.remove(&id);
                            d.selected = Some(id);
                            d.vertex = None;
                            d.side = None;
                            let anchor = d.ed.doc.get(id).and_then(|p| p.points().first().copied());
                            if let Some(anchor) = anchor.filter(|_| !d.locked) {
                                let held = d.held(false);
                                d.ed.checkpoint();
                                l.drag = Drag::Move { held, press: cur, anchor, applied: [0.0; 3], moved: false, slot, click: None };
                            }
                        }
                        None => {
                            d.selected = None;
                            d.vertex = None;
                            d.side = None;
                        }
                    }
                }
                MouseButton::Middle => l.drag = Drag::Pan(under(d.shown_layout(), d.views, &l.camera, l.view_rect, l.cursor)),
                MouseButton::Right => {
                    // only the perspective view turns; the orthogonal ones slide
                    let slot = under(d.shown_layout(), d.views, &l.camera, l.view_rect, l.cursor);
                    let persp = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect).get(slot).is_none_or(|s| s.persp);
                    l.drag = if persp && !l.mods.shift_key() { Drag::Orbit } else { Drag::Pan(slot) };
                }
                _ => {}
            },
            WindowEvent::MouseInput { state: ElementState::Released, .. } => {
                if let Drag::Vertex { moved, .. } = &l.drag {
                    let moved = *moved;
                    if !moved {
                        d.ed.cancel_checkpoint();
                    }
                    d.revalidate();
                }
                if let Drag::Move { moved, click, applied, .. } = &l.drag {
                    let (moved, click, applied) = (*moved, *click, *applied);
                    // the picked edges follow what was dragged; a plain click keeps the one clicked
                    if moved && d.selected.is_none() {
                        for p in d.edges.iter_mut().flatten() {
                            *p = std::array::from_fn(|k| p[k] + applied[k]);
                        }
                    } else if !moved && d.edges.len() > 1 {
                        d.edges = click.and_then(|h| edges::of_hit(&d.ed.doc, h)).into_iter().collect();
                    }
                    if !moved {
                        // a plain click: that line alone
                        d.ed.cancel_checkpoint();
                        d.also.clear();
                        if let Some(hit) = click {
                            (d.selected, d.vertex, d.side) = match hit {
                                Hit::Vertex(id, i) => (Some(id), Some(i), None),
                                Hit::Side(id, i) => (Some(id), None, Some(i)),
                                Hit::Prim(id) => (Some(id), None, None),
                            };
                        }
                    }
                    d.revalidate();
                }
                if let Drag::Scale { moved, .. } = &l.drag {
                    let moved = *moved;
                    if !moved {
                        d.ed.cancel_checkpoint();
                    }
                    d.status.clear();
                    d.revalidate();
                }
                if let Drag::Gizmo { moved, .. } = &l.drag {
                    let moved = *moved;
                    if !moved {
                        d.ed.cancel_checkpoint();
                    }
                    d.gizmo.release();
                    d.status.clear();
                    d.revalidate();
                }
                if let (Drag::Marquee { add, slot, .. }, Some(r)) = (&l.drag, d.marquee.take()) {
                    if (r[2] - r[0]).hypot(r[3] - r[1]) > 3.0 {
                        let s = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect)[*slot];
                        let ids = in_rect(&d.ed.doc, &s.camera, s.rect, r, d.pick_mode, &d.hidden);
                        // the corners inside, line by line, for the text to show
                        let (x0, x1, y0, y1) = (r[0].min(r[2]), r[0].max(r[2]), r[1].min(r[3]), r[1].max(r[3]));
                        let inside = |q: tessera_core::partedit::P3| project(&s.camera, s.rect, q).is_some_and(|c| c[0] >= x0 && c[0] <= x1 && c[1] >= y0 && c[1] <= y1);
                        let found: Vec<(u64, Vec<usize>)> = if matches!(d.pick_mode, PickMode::Auto | PickMode::Vertex) {
                            ids.iter().filter_map(|id| d.ed.doc.get(*id).map(|p| (*id, p.points().iter().enumerate().filter(|(_, q)| inside(**q)).map(|(k, _)| k).collect::<Vec<_>>()))).collect()
                        } else {
                            Vec::new()
                        };
                        if !*add {
                            d.caught.clear();
                        }
                        d.caught.extend(found);
                        let mut all: std::collections::BTreeSet<u64> = ids.into_iter().collect();
                        if *add {
                            all.extend(d.selected.take());
                            all.append(&mut d.also);
                        }
                        d.selected = all.pop_first();
                        d.also = all;
                        if d.pick_mode == PickMode::Edge {
                            let found = edges::inside(&d.ed.doc, &s.camera, s.rect, r, &d.hidden);
                            if !*add {
                                d.edges.clear();
                            }
                            edges::add(&mut d.edges, found);
                        }
                    }
                }
                l.drag = Drag::None;
                d.align.clear();
                win.window.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (dx, dy) = (position.x - l.cursor.x, position.y - l.cursor.y);
                l.cursor = position;
                let cur = [position.x as f32, position.y as f32];
                if d.placing.is_some() && matches!(l.drag, Drag::None) && inside(l.view_rect, l.cursor) {
                    let slot = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect)[under(d.shown_layout(), d.views, &l.camera, l.view_rect, l.cursor)];
                    track(d, &slot.camera, slot.rect, cur);
                    win.window.request_redraw();
                }
                if d.draw.is_some() && matches!(l.drag, Drag::None) && inside(l.view_rect, l.cursor) {
                    rehover(d, l);
                    win.window.request_redraw();
                }
                // light up the arrow or ring that a press would grab
                if matches!(d.manipulating, Some(manipulate::Manip::Move | manipulate::Manip::Rotate)) && matches!(l.drag, Drag::None) && inside(l.view_rect, l.cursor) {
                    let slot = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect)[under(d.shown_layout(), d.views, &l.camera, l.view_rect, l.cursor)];
                    let at = d.pivot().map(manipulate::world);
                    if d.gizmo.hover(&manipulate::gizmo_view(slot.camera, slot.rect), at, cur) {
                        win.window.request_redraw();
                    }
                }
                match &mut l.drag {
                    Drag::Extrude { from, press, per } => {
                        let along = ((cur[0] - press[0]) * per[0] + (cur[1] - press[1]) * per[1]) / (per[0] * per[0] + per[1] * per[1]);
                        let to = *from + along as f64;
                        let step = if d.grid > 0.0 { d.grid } else { 0.01 };
                        if let Some(ops::Op::Extrude(x)) = d.tool.as_mut().map(|t| &mut t.op) {
                            x.distance = (to / step).round() * step;
                        }
                    }
                    Drag::Orbit => d.view.orbit(&mut l.camera, dx, dy),
                    Drag::Pan(slot) => {
                        let s = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect)[(*slot).min(3)];
                        let mut c = s.camera;
                        d.view.pan(&mut c, dx, dy, s.rect[3].max(1.0));
                        l.camera.target = c.target;
                    }
                    Drag::Vertex { held, press, start, moved, slot } => {
                        if *moved || (cur[0] - press[0]).hypot(cur[1] - press[1]) > 3.0 {
                            let s = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect)[*slot];
                            // a corner or an edge of another line under the cursor, else the grid
                            let caught = d.snapping.then(|| {
                                let mut others = d.hidden.clone();
                                others.extend(held.iter().filter(|h| h.picked).map(|h| h.id));
                                drawing::snap_cursor(&d.ed.doc, &others, held, &s.camera, s.rect, cur, *start, d.grid, d.magnets)
                            });
                            let caught = caught.flatten().filter(|(_, kind)| *kind != drawing::Snap::Grid).map(|(p, _)| p);
                            if let Some(to) = caught.or_else(|| drag_point(&s.camera, s.rect, cur, *start).map(|p| snap_point(p, d.grid))) {
                                if to != *start || *moved {
                                    d.ed.doc.apply(&drag::edit(held, |_| to, |m| *m));
                                    *moved = true;
                                    l.stale = true;
                                }
                            }
                        }
                    }
                    Drag::Move { held, press, anchor, applied, moved, slot, .. } => {
                        if *moved || (cur[0] - press[0]).hypot(cur[1] - press[1]) > 3.0 {
                            let s = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect)[*slot];
                            if let (Some(from), Some(to)) = (drag_point(&s.camera, s.rect, *press, *anchor), drag_point(&s.camera, s.rect, cur, *anchor)) {
                                // the whole move since the press, on the grid
                                let mut whole = snap_point(std::array::from_fn(|k| to[k] - from[k]), d.grid);
                                // a side moves across itself, so that a rectangle stays one
                                if let Some(along) = d.side_direction().filter(|_| !l.mods.shift_key()) {
                                    let run: f64 = (0..3).map(|k| whole[k] * along[k]).sum();
                                    whole = std::array::from_fn(|k| whole[k] - along[k] * run);
                                }
                                // brought level with the origin and the corners of the rest, unless Alt is held
                                d.align.clear();
                                if (d.side_direction().is_none() || l.mods.shift_key()) && !l.mods.alt_key() {
                                    let eye = (s.camera.target - s.camera.eye()).normalize();
                                    let view = [eye.x.abs() as f64, eye.y.abs() as f64, eye.z.abs() as f64];
                                    let step = drag_point(&s.camera, s.rect, [cur[0] + 1.0, cur[1]], *anchor).map_or(1.0, |q| (0..3).map(|k| (q[k] - to[k]).powi(2)).sum::<f64>().sqrt());
                                    let (leveled, guides) = align::level(held, whole, &d.ed.doc, &d.hidden, view, 6.0 * step);
                                    (whole, d.align) = (leveled, guides);
                                }
                                if whole != *applied {
                                    d.ed.doc.apply(&manipulate::edit(held, &drawing::translation(whole)));
                                    (*applied, *moved) = (whole, true);
                                    l.stale = true;
                                }
                            }
                        }
                    }
                    Drag::Gizmo { held, at, moved, slot } => {
                        let s = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect)[*slot];
                        d.gizmo.step = if l.mods.shift_key() { 1.0 } else { d.ring_step };
                        if let Some(drag) = d.gizmo.drag_to(&manipulate::gizmo_view(s.camera, s.rect), cur) {
                            d.ed.doc.apply(&manipulate::edit(held, &manipulate::matrix(drag, *at, d.grid)));
                            d.status = manipulate::readout(drag, d.grid);
                            (*moved, l.stale) = (true, true);
                        }
                    }
                    Drag::Scale { held, at, axis, press, moved, slot } => {
                        let s = view_slots(d.shown_layout(), d.views, &l.camera, l.view_rect)[*slot];
                        if let Some(centre) = project(&s.camera, s.rect, *at) {
                            let f = manipulate::factors(*axis, centre, *press, cur, l.mods.shift_key());
                            d.ed.doc.apply(&manipulate::edit(held, &manipulate::scaling(f, *at)));
                            d.status = ta("part.scaled", &[&f[axis.unwrap_or(0)].to_string()]);
                            (*moved, l.stale) = (true, true);
                        }
                    }
                    Drag::Marquee { from, .. } => d.marquee = Some([from[0], from[1], cur[0], cur[1]]),
                    Drag::None => {}
                }
                if !matches!(l.drag, Drag::None) {
                    win.window.request_redraw();
                }
            }
            WindowEvent::PinchGesture { delta, .. } if !consumed && inside(l.view_rect, l.cursor) => {
                d.view.pinch(&mut l.camera, delta);
                win.window.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } if !consumed && inside(l.view_rect, l.cursor) => {
                let lines = crate::gpu::wheel_lines(&delta);
                // while placing, the wheel sizes the ghost, and ⌘ gives the zoom back
                let command = l.mods.super_key() || l.mods.control_key();
                if let Some(p) = d.placing.as_mut().filter(|_| !command) {
                    p.wheel(lines, l.mods.shift_key());
                    win.window.request_redraw();
                    return Flow::Idle;
                }
                if d.placing.is_some() {
                    d.view.wheel(&mut l.camera, None, false, false, false, lines);
                    win.window.request_redraw();
                    return Flow::Idle;
                }
                d.view.wheel(&mut l.camera, None, l.mods.shift_key(), l.mods.alt_key(), l.mods.super_key() || l.mods.control_key(), lines);
                win.window.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !consumed => {
                if let Some(flow) = self.type_length(event.physical_key, &event.logical_key) {
                    return flow;
                }
                return self.key(win, event.logical_key.clone());
            }
            _ => {}
        }
        Flow::Idle
    }
}
