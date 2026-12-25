//! The editor from the command line: a window, or a picture without one.

use super::*;

/// A small scripted build that exercises placing, stacking, rotating and selecting.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn demo(ws: &mut Workspace) {
    let steps: &[(&str, i32, f64, f64, i32)] = &[
        // (part, colour, x, z, quarter turns)
        ("3020.dat", 7, 0.0, 0.0, 0),
        ("3020.dat", 7, 80.0, 0.0, 0),
        ("3020.dat", 7, 160.0, 0.0, 0),
        ("3001.dat", 4, 0.0, 0.0, 0),
        ("3001.dat", 4, 80.0, 0.0, 0),
        ("3001.dat", 14, 160.0, 0.0, 0),
        ("3001.dat", 1, 0.0, 0.0, 0),    // second course, on the first brick
        ("3001.dat", 2, 80.0, 0.0, 1),   // turned across the first two
        ("3003.dat", 15, 160.0, 0.0, 0), // a 2x2 on the yellow one
        ("3068b.dat", 25, 0.0, 0.0, 0),  // a tile on top
    ];
    for &(part, color, x, z, q) in steps {
        if ws.add(part, color, x, z).is_some() && q != 0 {
            ws.rotate_selected(q);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn shot(data: &mut Data, out: &str, size: (u32, u32), with_demo: bool, save_to: Option<&str>) -> Result<(), String> {
    if with_demo {
        demo(&mut data.ws);
        if let Some(p) = save_to {
            std::fs::write(p, data.ws.ed.doc.to_text()).map_err(|e| e.to_string())?;
        }
    }
    let (device, queue) = headless_device()?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut r = Renderer::new(device, queue, format);
    let (mut scene, mut sel, primary) = data.scenes(&mut r)?;
    if data.stage.enabled {
        let (lo, hi) = bounds_of(&scene, &sel);
        let mut ctx = crate::stage_panel::stage_context(lo, hi);
        ctx.ground_y = ctx.ground_y.min(0.0);
        ctx.radius = ctx.radius.max(100.0);
        r.set_stage(Some((&data.stage.state, &ctx)));
        for sc in [&mut scene, &mut sel] {
            sc.set_edges(false);
            sc.set_conditional(false);
        }
    }
    let content = data.ws.content_box();
    let grid = content.map(|c| data.ws.grid_frame(data.base, f64::from(GRID_MARGIN), c));
    let mut ui = crate::ui::UiLayer::new(r.device(), format, 1);
    let scale = 1.25;
    ui.ctx.set_pixels_per_point(scale);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size.0 as f32 / scale, size.1 as f32 / scale))),
        ..Default::default()
    };
    let lay = |ui: &mut crate::ui::UiLayer, d: &mut Data, gv: Option<crate::light_gizmos::GizmoView>| {
        let gizmo_centre = gv.and_then(|_| d.ws.selected_centre());
        let mut p = d.panels(Overlays { gizmo_view: gv, gizmo_centre, bounds: gv.and(content).map(render_box), ..Default::default() });
        p.status = "";
        draw(&ui.ctx, input.clone(), &mut p)
    };
    data.filter = "brick 2 x 4".into();
    // a capture neither reads nor writes the user's layout of the panels
    data.dock = crate::dock::edit_dock();
    data.make_room_for_stock();
    if let Some(list) = data.palette_job.take().and_then(|rx| rx.recv().ok()) {
        data.haystack = list.iter().map(|(n, d)| format!("{} {}", n.to_lowercase(), d.to_lowercase())).collect();
        data.palette = list;
    }
    let (first, _, _) = lay(&mut ui, data, None);
    // the pictures of the parts the panels ask for, a few at each pass
    let mut deltas = first.textures_delta;
    let device = r.device().clone();
    for _ in 0..400 {
        let busy = data.thumbs.wants() | data.thumbs.pump(&ui.ctx, &mut r, &device, &mut data.ws);
        let (mut pass, _, _) = lay(&mut ui, data, None);
        deltas.append(std::mem::take(&mut pass.textures_delta));
        if !busy && !data.thumbs.wants() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let (mut output, _, vp) = lay(&mut ui, data, None);
    deltas.append(std::mem::take(&mut output.textures_delta));
    output.textures_delta = deltas;

    let rect = vp.map(|v| v * scale);
    let comparing = data.comparing;
    let aspect = rect[2] / rect[3] / if comparing { 2.0 } else { 1.0 };
    let mut cam = fit_camera(&scene, &sel, aspect);
    cam.yaw = 0.7;
    cam.pitch = std::env::var("TESSERA_PITCH").ok().and_then(|v| v.parse::<f32>().ok()).map_or(0.5, f32::to_radians);
    cam.fit_to_points(&[scene.fit_points(), sel.fit_points()].concat(), aspect);
    // Now that the camera is known, lay the panels out again with the gizmos (the selected part's
    // arrows or rings; `TESSERA_GIZMO=rotate` for the rings).
    if std::env::var("TESSERA_GIZMO").is_ok_and(|v| v == "rotate") {
        data.part_gizmo.mode = crate::gizmo::Mode::Rotate;
    }
    {
        let (lo, hi) = bounds_of(&scene, &sel);
        let mut ctx = crate::stage_panel::stage_context(lo, hi);
        ctx.ground_y = ctx.ground_y.min(0.0);
        ctx.radius = ctx.radius.max(100.0);
        let gv = crate::light_gizmos::GizmoView { camera: cam, rect, ctx };
        let (mut again, _, _) = lay(&mut ui, data, Some(gv));
        // Keep the texture updates of every pass: this one may have added glyphs.
        let mut deltas = std::mem::take(&mut output.textures_delta);
        deltas.append(std::mem::take(&mut again.textures_delta));
        again.textures_delta = deltas;
        output = again;
    }
    let draft_scene = match data.draft.as_ref().filter(|_| data.comparing).map(|d| d.text.clone()) {
        Some(text) => Some(data.draft_scene(&mut r, &text)?),
        None => None,
    };
    let marks = if draft_scene.is_some() { data.focus_outlines(&mut r) } else { (None, None) };
    let views = match &draft_scene {
        // two views side by side: the model, and the draft
        Some(draft) => {
            let [x, y, w, h] = rect;
            let back = Some(ground(&scene, &sel, &Default::default(), grid.as_ref()));
            vec![View { scene: &scene, camera: &cam, rect: Some([x, y, w / 2.0, h]), backdrop: back }, View { scene: draft, camera: &cam, rect: Some([x + w / 2.0, y, w / 2.0, h]), backdrop: back }]
        }
        None => vec![View { scene: &scene, camera: &cam, rect: Some(rect), backdrop: Some(ground(&scene, &sel, &Default::default(), grid.as_ref())) }, View { scene: &sel, camera: &cam, rect: Some(rect), backdrop: None }],
    };
    let pixels = r
        .picture_start(size, |r, v, size| {
            r.render(v, size, BACKGROUND, &views);
            match (&draft_scene, &marks) {
                (Some(draft), (cur, drafted)) => {
                    let [x, y, w, h] = rect;
                    for (occluder, mark, half) in [(&scene, cur, [x, y, w / 2.0, h]), (draft, drafted, [x + w / 2.0, y, w / 2.0, h])] {
                        if let Some(mark) = mark {
                            r.outline(v, size, &Outline { occluders: &[occluder], selected: mark, primary: mark, camera: &cam, rect: Some(half), scale });
                        }
                    }
                }
                _ => r.outline(v, size, &Outline { occluders: &[&scene, &sel], selected: &sel, primary: &primary, camera: &cam, rect: Some(rect), scale }),
            }
            ui.paint(r.device(), r.queue(), v, [size.0, size.1], output);
        })
        .wait(r.device())?;
    image::save_buffer(out, &pixels, size.0, size.1, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
    println!("{} parts -> {out}", data.ws.ed.doc.len());
    Ok(())
}

pub fn run(args: &[String]) -> Result<(), String> {
    let file = args.first().filter(|a| !a.starts_with("--")).map(String::as_str);
    let ldraw = find_ldraw(opt(args, "--ldraw"))?;
    #[allow(unused_mut)] // only the offscreen mode (not in the browser) changes it
    let mut data = Data::open(file, &ldraw)?;
    // --draft FILE: as if FILE had been found by the recovery (a copy is read)
    if let Some(from) = opt(args, "--draft") {
        let copy = std::env::temp_dir().join(format!("tessera-shot-draft-{}.mpd", std::process::id()));
        std::fs::copy(from, &copy).map_err(|e| e.to_string())?;
        data.draft = crate::recovery::Draft::find(copy, &data.ws.ed.doc.to_text());
        // --compare: the two views and what differs
        data.comparing = data.draft.is_some() && args.iter().any(|a| a == "--compare");
        if data.comparing {
            data.changes = data.draft.as_ref().map(crate::recovery::piece_changes).unwrap_or_default();
            data.compare_dates();
            // --focus N: the N-th part of the list is the one looked at
            data.focus = args.iter().position(|a| a == "--focus").and_then(|i| args.get(i + 1)).and_then(|n| n.parse().ok());
        }
    }
    if let Some(name) = opt(args, "--stage") {
        data.stage = crate::stage_panel::StageUi::with_scene(name)?;
    }
    // `--file N`: edit the N-th file of the MPD (0 = main); `--select-first`: select its first part.
    if let Some(n) = opt(args, "--file").and_then(|n| n.parse().ok()) {
        if !data.ws.ed.doc.set_active(n) {
            return Err(format!("no file {n} in this model"));
        }
    }
    // `--enter-first`: inside the first group; `--stock LIST.csv`: with that stock, its tab open.
    if args.iter().any(|a| a == "--enter-first") {
        let group = data.ws.ed.doc.parts().map(|p| p.id).find(|&id| data.ws.is_group(id));
        if !group.is_some_and(|id| data.ws.enter(id)) {
            return Err("no group in this model".into());
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(list) = opt(args, "--stock") {
        data.poll_settings(true);
        let rebrickable = data.panels.elements_key.as_ref().and_then(|k| k.0.clone());
        data.set_stock(parts::read_list(Path::new(list), rebrickable.as_deref())?.stock);
        data.parts_panel.tab = parts::Tab::Stock;
    }
    if args.iter().any(|a| a == "--select-first") {
        let first = data.ws.ed.doc.parts().next().map(|p| p.id);
        data.ws.select_only(first);
    }

#[cfg(not(target_arch = "wasm32"))]
    if let Some(out) = opt(args, "--shot") {
        let size = opt(args, "--size")
            .and_then(|s| s.split_once('x'))
            .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
            .unwrap_or((1500, 940));
        return shot(&mut data, out, size, args.iter().any(|a| a == "--demo"), opt(args, "--save"));
    }

    run_in_host(data)
}

/// The model editor's data in the browser: the library is `mem` (fetched from `s.base` as the model
/// asks for it), `s.index_text` lists the parts to place. `mem` is shared with the other modes of the
/// studio, so a part the editor fetched is there when the viewer builds the model.
#[cfg(target_arch = "wasm32")]
pub(crate) fn web_data(s: &WebStart, mem: MemSource) -> Data {
    let (doc, saved) = match &s.file_text {
        Some(text) => (Document::from_text(text), text.clone()),
        None => (Document::new(), String::new()),
    };
    let name = s.file_name.clone().unwrap_or_default();
    let mut data = Data::new(
        parse_ldconfig(&s.colors_text),
        LibSource::Mem(mem.clone()),
        Some(WebLib { mem, base: s.base.clone() }),
        crate::library::parse_index(&s.index_text),
        doc,
        s.file_name.clone().map(PathBuf::from),
        saved.clone(),
    );
    // opened from an archive: saving downloads the archive again, not the bare model
    if s.archive.is_some() {
        data.web_doc = Some(crate::web_doc::WebDoc::new(&name, &saved, s.archive.as_ref()));
    }
    data
}
