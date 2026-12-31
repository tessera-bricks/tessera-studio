//! Offscreen capture: renders a model to a PNG (no window), for checking the renderer and the UI.
//!
//!   tessera-studio shot <model> <out.png> [--size WxH] [--yaw DEG] [--pitch DEG] [--step N]
//!                  [--no-cond] [--no-edges] [--ui] [--window shortcuts|about|mcp|logs|save|settings[:N]] [--unofficial highlight|hide] [--dof [FOCUS]] [--stereo sbs|cross|ana] [--scale S] [--ldraw DIR]

use crate::library::{find_ldraw, load_model, opt};
use crate::ui::{ModelInfo, UiLayer};
use tessera_render::{headless_device, Camera, Renderer, View};
use std::path::Path;
use std::time::Instant;

const BACKGROUND: [f64; 3] = [0.45 * 0.45, 0.55 * 0.55, 0.75 * 0.75];

pub fn run(args: &[String]) -> Result<(), String> {
    let model = args.first().ok_or("missing <model>")?;
    let out = args.get(1).ok_or("missing <out.png>")?;
    let (w, h) = match opt(args, "--size").and_then(|s| s.split_once('x')) {
        Some((w, h)) => (w.parse().map_err(|_| "bad --size")?, h.parse().map_err(|_| "bad --size")?),
        None => (1280u32, 800u32),
    };
    let num = |k: &str, d: f32| opt(args, k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let flag = |k: &str| args.iter().any(|a| a == k);

    let ldraw = find_ldraw(opt(args, "--ldraw"))?;
    let t0 = Instant::now();
    let mut loaded = load_model(Path::new(model), &ldraw)?;
    let t_parse = t0.elapsed();

    let (device, queue) = headless_device()?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut r = Renderer::new(device, queue, format);
    // `--dof [FOCUS]` (a fraction of the distance to the target, default 1) and `--stereo sbs|cross|ana`.
    if args.iter().any(|x| x == "--dof") {
        let focus = opt(args, "--dof").and_then(|v| v.parse().ok()).unwrap_or(1.0);
        r.set_dof(Some(tessera_render::Dof { focus, ..Default::default() }));
    }
    if let Some(m) = opt(args, "--stereo") {
        let mode = match m {
            "cross" => tessera_render::StereoMode::Crossed,
            "ana" => tessera_render::StereoMode::Anaglyph,
            _ => tessera_render::StereoMode::SideBySide,
        };
        r.set_stereo(tessera_render::Stereo { mode, ..Default::default() });
    }
    let t1 = Instant::now();
    // `--node N`: highlight the parts of sub-model N of the model tree (what a click in the tree does).
    // N is a node number or a part of a sub-model's name (the first match: `--node door1`).
    let node: Option<usize> = opt(args, "--node").and_then(|n| {
        n.parse().ok().or_else(|| loaded.model.nodes.iter().find(|x| x.name.to_lowercase().contains(&n.to_lowercase())).map(|x| x.id))
    });
    let (mut scene, mut chosen) = match node.filter(|n| *n != 0).map(|n| loaded.model.subtree_instances(n)).filter(|ids| !ids.is_empty()) {
        Some(ids) => {
            let (rest, chosen) = loaded.model.split(&ids, Some(crate::workspace::HIGHLIGHT));
            let rest = r.build_scene(&mut loaded.builder, &loaded.colors, &rest)?;
            let chosen = r.build_scene(&mut loaded.builder, &loaded.colors, &chosen)?;
            (rest, Some(chosen))
        }
        None => (r.build_scene(&mut loaded.builder, &loaded.colors, &loaded.model)?, None),
    };
    // `--unofficial highlight|hide`: what the band above the model tree does to the unofficial parts.
    let view = tessera_studio_ui::tree::UnofficialView { highlight: opt(args, "--unofficial") == Some("highlight"), hidden: opt(args, "--unofficial") == Some("hide") };
    let resolver = loaded.builder.resolver_mut();
    let unofficial: std::collections::HashSet<String> = loaded.model.instances.iter().filter(|i| resolver.is_unofficial(&i.part)).map(|i| i.part.clone()).collect();
    if view != Default::default() {
        let mut model = loaded.model.clone();
        crate::workspace::show_unofficial(&mut model, &unofficial, view);
        scene = r.build_scene(&mut loaded.builder, &tessera_render::ghost_colors(&loaded.colors), &model)?;
        chosen = None;
    }
    let t_upload = t1.elapsed();

    let step_count = loaded.model.step_count;
    let mut ui = UiLayer::new(r.device(), format, step_count);
    if let Some(s) = opt(args, "--step").and_then(|s| s.parse::<u32>().ok()) {
        ui.state.step = s.min(step_count).max(1);
    }
    // `--scene FILE`: a scene file (stage, cameras, timeline) or a `.tsra` (the parts it holds, on this model), as the
    // studio loads them; `--render-sequence` then renders its animation.
    if let Some(file) = opt(args, "--scene") {
        if crate::archive_io::is_archive(file) {
            let archive = crate::archive_io::read(std::path::Path::new(file))?;
            if !archive.has_scene_parts() {
                return Err(format!("{file}: {}", crate::i18n::t("archive.no_scene_parts")));
            }
            archive.apply(&mut ui.state.stage, &mut ui.state.shots, &mut ui.state.timeline.s);
        } else {
            let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
            ui.state.load_scene_json(&text).map_err(|e| format!("{file}: {e}"))?;
            ui.state.read_scene_pictures(std::path::Path::new(file).parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(std::path::Path::new(".")));
        }
    }
    // The parts of the model for the assembly; `--assembly P` (progress 0..1, 1 = built), `--distance D`,
    // `--stagger S`, `--spin DEG`, `--scatter explode|sky|random`, `--order steps|height|outside-in`,
    // `--unit parts|parts-by-block|blocks`, `--mode-explode assemblies|radial`: a still of the animation at that moment.
    // The exploded view: `--assembly 0 --scatter explode --spin 0 --stagger 0 --distance 1.2`.
    ui.state.timeline.s.assembly.layout = Some(tessera_player::assembly::AssemblyLayout::build(&loaded.model, Some(&r.instance_extents(&loaded.model))));
    {
        let a = &mut ui.state.timeline.s.extras.model.assembly;
        if let Some(v) = opt(args, "--assembly").and_then(|v| v.parse().ok()) {
            a.progress = v;
        }
        if let Some(v) = opt(args, "--distance").and_then(|v| v.parse().ok()) {
            a.distance = v;
        }
        if let Some(v) = opt(args, "--stagger").and_then(|v| v.parse().ok()) {
            a.stagger = v;
        }
        if let Some(v) = opt(args, "--spin").and_then(|v| v.parse().ok()) {
            a.spin = v;
        }
        if let Some(s) = opt(args, "--scatter") {
            a.scatter = match s {
                "sky" => tessera_player::assembly::Scatter::Sky,
                "random" => tessera_player::assembly::Scatter::Random,
                _ => tessera_player::assembly::Scatter::Explode,
            }
            .index();
        }
        if let Some(s) = opt(args, "--order") {
            a.order = match s {
                "height" => tessera_player::assembly::Order::Height,
                "outside-in" => tessera_player::assembly::Order::OutsideIn,
                _ => tessera_player::assembly::Order::Steps,
            }
            .index();
        }
        if let Some(s) = opt(args, "--unit") {
            a.unit = match s {
                "blocks" => tessera_player::assembly::Unit::Blocks,
                "parts-by-block" => tessera_player::assembly::Unit::PartsByBlock,
                _ => tessera_player::assembly::Unit::Parts,
            }
            .index();
        }
        if let Some(s) = opt(args, "--mode-explode") {
            a.mode = if s == "radial" { tessera_player::assembly::ExplodeMode::Radial } else { tessera_player::assembly::ExplodeMode::Assemblies }.index();
        }
    }
    {
        let scenes: Vec<&tessera_render::Scene> = std::iter::once(&scene).chain(chosen.iter()).collect();
        ui.state.timeline.s.place(&r, &scenes, glam::Mat4::IDENTITY);
    }
    // `--seek T`: the playhead there. `--player`: the Animation panel folded, so the playback bar shows.
    // `--panel-height H`: the height of the open panel.
    if let Some(t) = opt(args, "--seek").and_then(|s| s.parse().ok()) {
        ui.state.timeline.s.time = t;
    }
    if flag("--player") {
        ui.state.timeline.panel_open = false;
    }
    if let Some(h) = opt(args, "--panel-height").and_then(|s| s.parse().ok()) {
        ui.state.dock.open("timeline");
        ui.state.timeline.panel_height = h;
    }
    // `--dial`: looking through a camera with the focus just set (to see the focus dial and the ring).
    if flag("--dial") {
        let sh = &mut ui.state.shots;
        sh.cameras.push(tessera_stage::ShotCamera::new("cam1", "Cam 1"));
        sh.look(Some(0));
        ui.state.view.set_focus(Some(&mut ui.state.shots), 0.8, Some(egui::pos2(w as f32 / 2.0 + 90.0, h as f32 / 2.0 + 40.0)));
        // `--dial --aperture`: the aperture is what was just set
        if flag("--aperture") {
            ui.state.view.adjust_aperture(Some(&mut ui.state.shots), 3.0);
        }
    }
    // `--formula TEXT`: the Animation panel with a formula on the model's turn.
    if let Some(text) = opt(args, "--formula") {
        ui.state.timeline.s.object = Some("model".into());
        ui.state.timeline.open_formula("model/rotation/1", text);
    }
    // `--timeline`: the timeline panel along the bottom, with a few keys.
    if flag("--timeline") {
        use tessera_timeline::Easing;
        ui.state.dock.open("timeline");
        ui.state.timeline.panel_height = num("--timeline-height", 300.0);
        let tl = &mut ui.state.timeline.s;
        tl.tl.set_duration(8.0);
        tl.time = 2.56;
        tl.work = Some((0.0, 6.5));
        for (t, v) in [(0.0, 0.0), (3.0, 40.0), (6.5, 120.0)] {
            tl.tl.set_key("model/position/0", t, v, Easing::Smooth);
        }
        for (t, v) in [(0.0, 0.0), (6.5, 35.0)] {
            tl.tl.set_key("model/rotation/1", t, v, Easing::Linear);
        }
        for t in [1.0, 2.5, 4.4] {
            tl.tl.set_key("model/step", t, 1.0, Easing::Step);
        }
        // each number of a group has its own keys: the assembly's progress and stagger, only the x of the position
        for (t, v) in [(1.0, 0.0), (5.0, 1.0)] {
            tl.tl.set_key("model/assembly/progress", t, v, Easing::Smooth);
        }
        tl.tl.set_key("model/assembly/stagger", 2.0, 0.5, Easing::Linear);
        // the kinds of assembly are animated too: sky, then (from 4 s) around, held between keys
        tl.tl.set_key("model/assembly/scatter", 1.0, 1.0, Easing::Step);
        tl.tl.set_key("model/assembly/scatter", 4.0, 2.0, Easing::Step);
        ui.state.timeline.open_layer("model");
        ui.state.timeline.open_group("model/assembly");
        ui.state.timeline.open_formula("model/rotation/2", "35 + wiggle(0.5, 4)");
    }
    // `--open-layer OBJECT` / `--open-group ID`: unfold a layer (`cameras/cam1`) or a group of numbers (`cameras/cam1/position`) of the timeline.
    if let Some(o) = opt(args, "--open-layer") {
        ui.state.timeline.open_layer(o);
    }
    if let Some(g) = opt(args, "--open-group") {
        ui.state.timeline.open_group(g);
    }
    // `--export-window`: the sequence export window of the timeline, open.
    if flag("--export-window") {
        ui.state.timeline.open_export();
    }
    // `--toast TEXT`: the message at the bottom of the window.
    if let Some(text) = opt(args, "--toast") {
        ui.state.toast.show(text);
    }
    // `--lock`: the View padlock closed.
    ui.state.view.locked = flag("--lock");
    // `--window shortcuts|about|mcp|logs|save|export|settings[:N]`: the menu bar with that Help window open.
    if let Some(h) = opt(args, "--window") {
        ui.state.shell.enabled = true;
        match h {
            "about" => ui.state.shell.help.about = true,
            "export" => ui.state.export_elements.open(false, true, &ui.state.shots, &ui.state.timeline.s, &ui.state.stage),
            "logs" => {
                crate::applog::init(Some(std::env::temp_dir().join("tessera-shot-logs")), false);
                crate::applog::info("opened ~/models/car.mpd");
                crate::applog::warn("3 parts missing from the library");
                crate::applog::error("video export: ffmpeg stopped (code 1)");
                ui.state.shell.help.logs.open = true;
            }
            "save" => {
                use tessera_studio_ui::archive_ui::{Format, Offer};
                ui.state.archive.open_with(Offer { name: "8880 Super Car".into(), folder: "~/Lego/models".into(), format: Format::Tsra, available: [true, true, true, true, false], details: ["".into(), "“studio” preset".into(), "3 camera(s)".into(), "12 track(s), 8 s".into(), "".into()], model_locked: false, weight: 2_400_000, thumbnail: Some((vec![90; 640 * 360 * 4], 640, 360)) });
            }
            settings if settings.starts_with("settings") => {}
            "mcp" => {
                ui.state.shell.mcp.open = true;
                ui.state.shell.mcp.set_info(crate::mcp::info(None));
            }
            _ => ui.state.shell.help.shortcuts.open = true,
        }
    }
    // `--panel ID`: the panel of the rail that is open.
    ui.state.parts_view.grid = flag("--parts-grid");
    if let Some(id) = opt(args, "--panel") {
        ui.state.dock.open(id);
    }
    // `--tab N`: which tab of the side rail is open (0 = steps, 1 = model, 2 = setting, 3 = lights, 4 = cameras, 5 = timeline; the assembly is a section of the model tab).
    if let Some(n) = opt(args, "--tab").and_then(|v| v.parse::<usize>().ok()) {
        if let Some(id) = ["model", "setting", "lights", "cameras", "timeline"].get(n) {
            ui.state.dock.open(id);
        }
    }
    // `--setting-tab N`: the tab of the setting panel (0 = sky, 1 = ground, 2 = structure, 3 = render).
    if let Some(n) = opt(args, "--setting-tab").and_then(|v| v.parse::<usize>().ok()) {
        ui.ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("stage_panel_tab"), n));
    }
    if let Some(name) = opt(args, "--stage") {
        ui.state.stage = crate::stage_panel::StageUi::with_scene(name)?;
    }
    ui.state.timeline.s.extras.model.conditional = if flag("--no-cond") { 0.0 } else { 1.0 };
    ui.state.timeline.s.extras.model.edges = if flag("--no-edges") { 0.0 } else { 1.0 };
    ui.state.tree.select_node(node);
    ui.state.tree.unofficial = view;
    for sc in std::iter::once(&mut scene).chain(chosen.iter_mut()) {
        sc.set_step(ui.state.step_option(step_count));
        sc.set_conditional(ui.state.timeline.s.extras.model.conditional >= 0.5);
        sc.set_edges(ui.state.timeline.s.extras.model.edges >= 0.5);
    }

    // `--demo-composition side|stack|diagonal|slices|pip|grid`: three cameras, a composition of them looked at, its panel
    // open (`--layer-image`: the top layer cut by an image mask).
    if let Some(name) = opt(args, "--demo-composition") {
        let preset = tessera_stage::LayoutPreset::ALL.into_iter().find(|p| p.name() == name).ok_or_else(|| format!("--demo-composition: `{name}`"))?;
        let (lo, hi) = scene.bounds().unwrap_or_default();
        let ctx = crate::stage_panel::stage_context(lo, hi);
        let base = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
        for (yaw, pitch) in [(0.7f32, 0.35f32), (-1.57, 0.1), (3.0, 0.5)] {
            let mut v = base;
            v.yaw = yaw;
            v.pitch = pitch;
            ui.state.shots.add_from_view(&v, &ctx);
        }
        ui.state.shots.selected = Some(0);
        crate::compose_ui::new_composition(&mut ui.state.stage, &mut ui.state.shots);
        let ids: Vec<String> = ui.state.shots.cameras.iter().map(|c| c.id.clone()).collect();
        let comp = &mut ui.state.stage.state.compositions[0];
        let mut cells = preset.cells(&ids);
        for (cell, old) in cells.iter_mut().zip(&comp.cells) {
            cell.name = old.name.clone();
        }
        comp.cells = cells;
        if flag("--layer-image") {
            if let Some(c) = comp.cells.last_mut() {
                c.shape = tessera_stage::Shape::Image;
                c.mask = "brush".into();
                c.progress = 0.5;
            }
        }
        ui.state.shots.selected_layer = comp.cells.last().map(|c| c.id.clone());
        ui.state.dock.open(if flag("--cameras-panel") { "cameras" } else { "composition" });
        // `--demo-transition`: cuts between a camera, the composition and another camera, a wipe open.
        if flag("--demo-transition") {
            use tessera_timeline::{Transition, TransitionKind};
            ui.state.dock.open("timeline");
            let tl = &mut ui.state.timeline.s.tl;
            tl.set_duration(12.0);
            for (t, id) in [(0.0, "cam1"), (3.0, "comp1"), (8.0, "cam2")] {
                tl.set_cut(t, id);
            }
            tl.set_transition(3.0, Some(Transition { kind: TransitionKind::Wipe, angle: 112.0, edge: 4.0, ..Transition::default() }));
            tl.set_transition(8.0, Some(Transition { duration: 0.8, ..Transition::default() }));
            tl.set_key("compositions/comp1/layer2/corner/0/x", 3.4, 0.6, tessera_timeline::Easing::Smooth);
            tl.set_key("compositions/comp1/layer2/corner/0/x", 6.0, 0.7, tessera_timeline::Easing::Smooth);
            ui.state.timeline.transition_open = Some(3.0);
            if flag("--render-sequence") {
                ui.state.timeline.s.tl.fps = 4.0;
                ui.state.timeline.request_render();
            }
            ui.state.timeline.panel_height = 700.0;
            ui.state.dock.open("pois");
        }
    }

    // With --ui the panels take part of the target: draw the 3D view in what is left.
    let scale = num("--scale", 1.25);
    let mut info = ModelInfo::new(&loaded.model);
    info.mark_unofficial(&loaded.model, |part| unofficial.contains(part));
    crate::modes::view::mark_missing_parts(&mut info, &mut loaded);
    {
        let builder = &loaded.builder;
        info.describe(&loaded.colors, |part| builder.part_description(part));
    }
    // `--tree-open`, `--tree-search Q`, `--tree-colour CODE`, `--tree-choose REF`, `--tree-hide REF`: what the tree panel shows
    // after those clicks (REF: a part number found in the model).
    {
        let tree = &mut ui.state.tree;
        if flag("--tree-open") {
            tree.open_all(&info.nodes, true);
        }
        if let Some(q) = opt(args, "--tree-search") {
            tree.query = q.to_string();
        }
        if let Some(c) = opt(args, "--tree-colour").and_then(|c| c.parse().ok()) {
            tree.set_colour(Some(c));
        }
        let rows_of = |r: &str| info.part_rows.iter().position(|g| g.part.contains(r));
        if let Some(g) = opt(args, "--tree-choose").and_then(rows_of) {
            tree.choose(tessera_studio_ui::tree::RowKey::Group(g));
        }
        if let Some(g) = opt(args, "--tree-hide").and_then(rows_of) {
            tree.toggle_hidden(&info, tessera_studio_ui::tree::RowKey::Group(g));
        }
    }
    let mut frame = None;
    let mut ui_input = None;
    let mut rect = None;
    let mut aspect = w as f32 / h as f32;
    // the pictures the panels asked for: their textures live as long as the capture
    let mut pictures = crate::modes::view::pictures::PartPictures::default();
    if flag("--ui") {
        ui.ctx.set_pixels_per_point(scale);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32 / scale, h as f32 / scale))),
            ..Default::default()
        };
        // egui needs a first pass to size things (fonts, panels), then a second to settle.
        // The first pass carries the font texture upload: keep its texture deltas.
        // No fade-in for the floating cards: a capture is a still.
        ui.ctx.all_styles_mut(|s| s.animation_time = 0.0);
        // `--window settings[:page]`: the settings screen, which is a window of its own, in place of the interface
        let settings = opt(args, "--window").and_then(|w| w.strip_prefix("settings")).map(|rest| rest.trim_start_matches(':').parse::<usize>().unwrap_or(0));
        let pass = |ui: &mut crate::ui::UiLayer| match settings {
            Some(page) => {
                let output = ui.ctx.run_ui(input.clone(), |ui| crate::setup_app::preview(ui, page));
                crate::ui::Frame { output, viewport: [0.0, 0.0, w as f32 / scale, h as f32 / scale] }
            }
            None => ui.run(input.clone(), &info),
        };
        let mut first = pass(&mut ui);
        let mut deltas = std::mem::take(&mut first.output.textures_delta);
        let mut f;
        let _ = &first;
        for _ in 0..2 {
            f = pass(&mut ui);
            deltas.append(std::mem::take(&mut f.output.textures_delta));
        }
        // the pictures of the parts a panel asked for, drawn now, then the panel again with them
        let device = r.device().clone();
        for _ in 0..400 {
            let busy = pictures.pump(&ui.ctx, &mut r, &device, &mut loaded, &mut ui.state.parts_view) | pictures.pump_stages(&ui.ctx, &mut r, &device, &mut loaded);
            f = pass(&mut ui);
            deltas.append(std::mem::take(&mut f.output.textures_delta));
            if !busy && ui.state.parts_view.wanted.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        f = pass(&mut ui);
        deltas.append(std::mem::take(&mut f.output.textures_delta));
        f.output.textures_delta = deltas;
        ui_input = Some(input);
        let v = f.viewport.map(|x| x * scale);
        rect = Some(v);
        aspect = v[2] / v[3];
        frame = Some(f);
    }

    // The box of the model: with a highlighted sub-model, of both halves together (one may be empty).
    // Sky and ground come from the whole model, not from the half that happens to be empty.
    let base_backdrop = scene.backdrop().or_else(|| chosen.as_ref().and_then(|c| c.backdrop()));
    let (lo, hi) = std::iter::once(&scene)
        .chain(chosen.iter())
        .filter_map(|sc| sc.bounds())
        .reduce(|(l1, h1), (l2, h2)| (l1.min(l2), h1.max(h2)))
        .ok_or("model has no geometry")?;
    let fit_points: Vec<glam::Vec3> = scene.fit_points().iter().chain(chosen.iter().flat_map(|c| c.fit_points())).copied().collect();
    // `--stage desert`: the setting on, as from the panel (the realistic look has no edge lines).
    // `--lights`: a point light and a spot, to look at their icons.
    if flag("--lights") {
        use tessera_stage::LightSpec;
        let l = &mut ui.state.stage.state.lighting;
        l.extend(LightSpec::default_of("lamp", "point"));
        l.extend(LightSpec::default_of("beam", "spot"));
    }
    // `--faceted`: flat triangles instead of smooth normals (to compare).
    if flag("--faceted") {
        ui.state.stage.state.smooth_normals = false;
    }
    // `--square`: a square ground with a faded edge (to look at the edge fade on a square).
    if flag("--square") {
        if let Some(g) = &mut ui.state.stage.state.ground {
            g.shape = tessera_stage::GroundShape::Square;
            g.size = 2.2;
            g.edge_fade = 0.5;
        }
    }
    // `--horizon`: the ground goes on to the horizon, fading into fog (to look at the fog).
    if flag("--horizon") {
        if let Some(g) = &mut ui.state.stage.state.ground {
            g.horizon = true;
            g.size = 60.0;
            g.edge_fade = 0.0;
        }
    }
    if ui.state.stage.take_changed() && ui.state.stage.enabled {
        let ctx = crate::stage_panel::stage_context(lo, hi);
        r.sync_stage_pictures(&ui.state.stage.pictures);
        r.set_stage(Some((&ui.state.stage.state, &ctx)));
        for sc in std::iter::once(&mut scene).chain(chosen.iter_mut()) {
            sc.set_edges(false);
            sc.set_conditional(false);
        }
    }
    let mut cam = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
    cam.yaw = num("--yaw", 35.0).to_radians();
    cam.pitch = num("--pitch", 25.0).to_radians();
    cam.fit_to_points(&fit_points, aspect);
    // `--zoom F`: back off (F > 1) or come closer (F < 1) after the fit.
    cam.zoom(num("--zoom", 1.0));
    // `--click X,Y`: where a click at that pixel of the picture would land, as the viewer does it
    // (prints the part and the sub-model; `--node` then shows it highlighted).
    if let Some(xy) = opt(args, "--click") {
        let mut it = xy.split(',').filter_map(|v| v.trim().parse::<f32>().ok());
        if let (Some(px), Some(py)) = (it.next(), it.next()) {
            let [rx, ry, rw, rh] = rect.unwrap_or([0.0, 0.0, w as f32, h as f32]);
            let ndc = ((px - rx) / rw * 2.0 - 1.0, 1.0 - (py - ry) / rh * 2.0);
            let (o, d) = cam.ray(ndc, rw / rh);
            let (o, d) = ([o.x as f64, -o.y as f64, -o.z as f64], [d.x as f64, -d.y as f64, -d.z as f64]);
            let index = tessera_core::PickIndex::build(&mut loaded.builder, &loaded.model);
            let hit = index.pick(&mut loaded.builder, o, d, ui.state.step_option(step_count));
            match hit.and_then(|(id, t)| loaded.model.instances.iter().find(|i| i.id == id).map(|i| (i, t))) {
                Some((inst, t)) => {
                    let what = match loaded.model.select_for_click(Some(inst.id), None) {
                        Some(tessera_core::Selection::Node(n)) => format!("sub-model `{}` (node {n})", loaded.model.nodes[n].name),
                        Some(tessera_core::Selection::Part(_)) => "the part itself (no finer sub-model)".to_string(),
                        None => "nothing".to_string(),
                    };
                    println!("click {px},{py}: part {} (instance {}, distance {t:.0}) -> {what}", inst.part, inst.id);
                }
                None => println!("click {px},{py}: nothing"),
            }
        }
    }
    // With the setting on, the lights' icons need the camera: lay the panels out once more.
    // `--select ID [--gizmo rotate]`: select a light (by id) or `camN`'s position, with its gizmo.
    if let Some(id) = opt(args, "--select") {
        let anchor = if let Some(n) = id.strip_prefix("cam").and_then(|n| n.parse::<usize>().ok()) {
            Some(crate::gizmo::Anchor::Camera(crate::light_gizmos::CamHandle::Position(n.saturating_sub(1))))
        } else {
            ui.state.stage.state.lighting.iter().position(|l| l.id == id).map(|i| {
                let sun = matches!(ui.state.stage.state.lighting[i].kind, tessera_stage::LightKind::Directional { .. });
                crate::gizmo::Anchor::Light(if sun { crate::light_gizmos::Handle::Sun(i) } else { crate::light_gizmos::Handle::Position(i) })
            })
        };
        ui.state.gizmo.selected = anchor;
        if opt(args, "--gizmo") == Some("rotate") {
            ui.state.gizmo.mode = crate::gizmo::Mode::Rotate;
        }
    }
    // `--demo-cameras`: two shooting cameras standing at angles around the view's, to see their icons.
    if flag("--demo-cameras") {
        let ctx = crate::stage_panel::stage_context(lo, hi);
        for dyaw in [0.9f32, -1.1] {
            let mut v = cam;
            v.yaw += dyaw;
            v.distance *= 1.1;
            ui.state.shots.add_from_view(&v, &ctx);
        }
        ui.state.shots.selected = Some(0);
    }
    // `--demo-timeline`: a one-second animation (the key light brightens while the first camera
    // swings round, a ring light ramps); `--render-sequence` renders it as images, as the panel does.
    if flag("--demo-timeline") && !ui.state.shots.cameras.is_empty() {
        let tu = &mut ui.state.timeline;
        tu.tl.set_duration(1.0);
        tu.tl.fps = 4.0;
        let cam = ui.state.shots.cameras[0].clone();
        if let Some(turns) = opt(args, "--spin").and_then(|v| v.parse::<f64>().ok()) {
            // `--spin N`: the camera goes N times round the model in the second (typed number of turns).
            tu.spin_path = Some(format!("cameras/{}/orbit/yaw", cam.id));
            tu.spin_turns = turns;
            tu.spin_seconds = 1.0;
            tu.time = 0.0;
            tu.make_spin(&mut ui.state.stage, &mut ui.state.shots);
        } else {
            tu.tl.set_key(&format!("cameras/{}/position/0", cam.id), 0.0, cam.position[0], tessera_timeline::Easing::Linear);
            tu.tl.set_key(&format!("cameras/{}/position/0", cam.id), 1.0, -cam.position[0], tessera_timeline::Easing::Linear);
        }
        let tu = &mut ui.state.timeline;
        if let Some(l) = ui.state.stage.state.lighting.iter().find(|l| l.cast_shadow || l.id == "key") {
            tu.tl.set_key(&format!("lights/{}/intensity", l.id), 0.0, 0.5, tessera_timeline::Easing::Linear);
            tu.tl.set_key(&format!("lights/{}/intensity", l.id), 1.0, 8.0, tessera_timeline::Easing::Linear);
        }
        tu.tl.set_key("lights/ring/intensity", 0.0, 1.0, tessera_timeline::Easing::Smooth);
        tu.tl.set_key("lights/ring/intensity", 0.6, 4.0, tessera_timeline::Easing::Out);
        tu.tl.set_key("model/rotation/1", 0.0, 0.0, tessera_timeline::Easing::BackOut);
        tu.tl.set_key("model/rotation/1", 1.0, 120.0, tessera_timeline::Easing::BackOut);
        tu.tl.set_key("lights/ring/enabled", 0.0, 1.0, tessera_timeline::Easing::Step);
        tu.tl.set_key("lights/ring/enabled", 0.5, 0.0, tessera_timeline::Easing::Step);
        tu.object = Some("lights/ring".into());
        if opt(args, "--spin").is_some() {
            // Only the turn of the camera, to compare the frames.
            tu.tl.tracks.retain(|t| t.path.contains("orbit"));
        }
        tu.tl.set_cut(0.0, &cam.id);
        tu.selected_track = Some(format!("cameras/{}/position/0", cam.id));
        tu.time = 0.4;
    }
    if let (Some(input), Some(old), true, Some(r)) = (ui_input, frame.as_mut(), (ui.state.stage.enabled || !ui.state.shots.cameras.is_empty()), rect) {
        ui.state.gizmo_view = Some(crate::light_gizmos::GizmoView { camera: cam, rect: r, ctx: crate::stage_panel::stage_context(lo, hi) });
        let mut again = ui.run(input, &info);
        let mut deltas = std::mem::take(&mut old.output.textures_delta);
        deltas.append(std::mem::take(&mut again.output.textures_delta));
        again.output.textures_delta = deltas;
        *old = again;
    }

    // `--cam px,py,pz,tx,ty,tz,fov` (repeatable) with `--sheet FILE [--sheet-size WxH]`: take a
    // multi-angle picture through shooting cameras, with the same code the application uses.
    let cams: Vec<&str> = args.iter().enumerate().filter(|(_, a)| *a == "--cam").filter_map(|(i, _)| args.get(i + 1).map(String::as_str)).collect();
    if !cams.is_empty() {
        let mut shots = crate::shots::ShotUi::default();
        for (n, spec) in cams.iter().enumerate() {
            let v: Vec<f64> = spec.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if v.len() < 6 {
                return Err(format!("--cam needs px,py,pz,tx,ty,tz[,fov]: `{spec}`"));
            }
            let mut c = tessera_stage::ShotCamera::new(&format!("c{n}"), &format!("cam{}", n + 1));
            c.position = [v[0], v[1], v[2]];
            c.target = [v[3], v[4], v[5]];
            c.fov = v.get(6).copied().unwrap_or(35.0);
            shots.cameras.push(c);
        }
        shots.output = opt(args, "--sheet-size")
            .and_then(|s| s.split_once('x'))
            .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
            .unwrap_or((1600, 800));
        let ctx = crate::stage_panel::stage_context(lo, hi);
        let request = if opt(args, "--sheet").is_some() { crate::shots::CaptureRequest::Sheet } else { crate::shots::CaptureRequest::Each };
        let dir = opt(args, "--sheet").map(|f| Path::new(f).parent().map_or(".".to_string(), |p| p.to_string_lossy().into_owned())).unwrap_or_else(|| ".".into());
        let backdrop = if flag("--no-sky") { None } else { base_backdrop };
        // `--composition side|stack|diagonal|slices|pip|grid`: those cameras arranged in one picture
        let mut compositions = Vec::new();
        let mut request = request;
        if let Some(name) = opt(args, "--composition") {
            let preset = tessera_stage::LayoutPreset::ALL.into_iter().find(|p| p.name() == name).ok_or_else(|| format!("--composition: `{name}`"))?;
            let ids: Vec<String> = shots.cameras.iter().map(|c| c.id.clone()).collect();
            compositions.push(tessera_stage::Composition::new("comp1", name, preset, &ids));
            request = crate::shots::CaptureRequest::Compositions;
        }
        let saved = crate::shots::capture(&shots, request, &mut r, &[&scene], backdrop, &ctx, "multi", &dir, BACKGROUND, &compositions, &cam)?;
        println!("multi-angle: {}", saved.join(", "));
        return Ok(());
    }

    if flag("--render-sequence") && !ui.state.shots.cameras.is_empty() {
        let ctx = crate::stage_panel::stage_context(lo, hi);
        // `--sequence-size WxH` (default 480x270)
        ui.state.shots.output = opt(args, "--sequence-size").and_then(|s| s.split_once('x')).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).unwrap_or((480, 270));
        // `--video FILE`: as the export window does for a video (the images in a temporary folder, only the video stays)
        match opt(args, "--video") {
            Some(file) => ui.state.timeline.export_video(file),
            None => ui.state.timeline.request_render(),
        }
        let backdrop = if flag("--no-sky") { None } else { base_backdrop };
        while ui.state.timeline.run_job(&ui.state.shots, &ui.state.stage, &mut r, &[&scene], backdrop, &ctx, "demo", BACKGROUND) {}
        ui.state.timeline.poll_finished();
        println!("timeline: {}", crate::timeline_ui::msg_text(&ui.state.timeline.status));
        // the video is assembled on another thread: wait for it
        if let Some(file) = opt(args, "--video") {
            for _ in 0..300 {
                if std::fs::metadata(file).is_ok_and(|m| m.len() > 0) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        return Ok(());
    }
    // `--split` (with `--demo-cameras` or `--cam`): the live split screen, the cameras side by side.
    let backdrop = if flag("--no-sky") { None } else { base_backdrop };
    let vp = rect.unwrap_or([0.0, 0.0, w as f32, h as f32]);
    ui.state.shots.split = flag("--split");
    let cells = ui.state.shots.split_cells(vp);
    let ctx0 = crate::stage_panel::stage_context(lo, hi);
    let cell_cams: Vec<Camera> = cells.iter().map(|(i, _)| ui.state.shots.camera_of(*i, &ctx0)).collect();
    let views: Vec<View> = if cells.is_empty() {
        let mut v = vec![View { scene: &scene, camera: &cam, rect, backdrop }];
        v.extend(chosen.iter().map(|c| View { scene: c, camera: &cam, rect, backdrop: None }));
        v
    } else {
        cells.iter().zip(&cell_cams).map(|((_, rc), c)| View { scene: &scene, camera: c, rect: Some(*rc), backdrop }).collect()
    };
    let t2 = Instant::now();
    let looking = ui.state.shots.looking_comp.clone();
    let plan = looking.and_then(|id| tessera_player::compose::picture_plan(&ui.state.stage.state.compositions, &ui.state.shots.cameras, &id, None));
    let pixels = match plan {
        Some(plan) => {
            let poses = tessera_player::compose::plan_poses(&plan, &ui.state.shots.cameras, &cam, &ctx0);
            let at = tessera_player::compose::fit_frame(vp, ui.state.shots.aspect());
            let device = r.device().clone();
            r.picture_start((w, h), |r, view, size| {
                tessera_player::compose::draw_plan(r, &[&scene], backdrop, &plan, &poses, BACKGROUND, view, at, Some([0.006, 0.006, 0.007]));
                if let Some(f) = frame {
                    ui.paint(r.device(), r.queue(), view, [size.0, size.1], f.output);
                }
            })
            .wait(&device)?
        }
        None => r
            .render_to_rgba_with((w, h), BACKGROUND, &views, |device, queue, view| {
                if let Some(f) = frame {
                    ui.paint(device, queue, view, [w, h], f.output);
                }
            })
            .map_err(|e| e.to_string())?,
    };
    let t_render = t2.elapsed();
    image::save_buffer(out, &pixels, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())?;

    let m = &loaded.model;
    println!(
        "{}: {} instances, {} groups, {} steps; parse {:?}, upload {:?}, render {:?} -> {out}",
        m.name, m.instances.len(), m.groups.len(), m.step_count, t_parse, t_upload, t_render
    );
    if !m.missing.is_empty() {
        println!("missing sub-models: {:?}", m.missing);
    }
    Ok(())
}
