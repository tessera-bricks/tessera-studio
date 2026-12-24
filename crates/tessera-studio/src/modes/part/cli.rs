//! The part editor from the command line: a window, or a picture without one.

use super::*;

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn shot(data: &mut Data, out: &str, size: (u32, u32), save_to: Option<&str>) -> Result<(), String> {
    if let Some(p) = save_to {
        std::fs::write(p, data.ed.doc.to_text()).map_err(|e| e.to_string())?;
    }
    let (device, queue) = headless_device()?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut r = Renderer::new(device, queue, format);
    let scene = data.scene(&mut r)?;
    let mut ui = crate::ui::UiLayer::new(r.device(), format, 1);
    let scale = 1.25;
    ui.ctx.set_pixels_per_point(scale);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size.0 as f32 / scale, size.1 as f32 / scale))),
        ..Default::default()
    };
    let mut cam = fit_camera(&scene, 1.4);
    cam.yaw = 0.7;
    cam.pitch = 0.5;
    // the menus and the dock install it in the window; a screen without them still needs it
    tessera_studio_ui::theme::apply(&ui.ctx);
    // time moves on each pass, so that windows finish fading in
    let pass = std::cell::Cell::new(0.0);
    let lay = |ui: &mut crate::ui::UiLayer, d: &mut Data, cam: &Camera| {
        for r in d.refs.values_mut() {
            r.texture.get_or_insert_with(|| ui.ctx.load_texture(format!("part_ref_{}", r.name), (*r.pixels).clone(), egui::TextureOptions::LINEAR));
        }
        let mut p = d.panels(cam, None);
        p.status = "";
        pass.set(pass.get() + 1.0);
        draw(&ui.ctx, egui::RawInput { time: Some(pass.get()), ..input.clone() }, &mut p)
    };
    // Two passes settle fonts and sizes (the side panel takes its width on the second); the camera is
    // fitted to the viewport they end with, and the last pass draws the points over it.
    let (first, _, _) = lay(&mut ui, data, &cam);
    let (second, _, vp) = lay(&mut ui, data, &cam);
    let rect = vp.map(|v| v * scale);
    let mut draft_scene = match data.draft.as_ref().filter(|_| data.comparing).map(|x| x.text.clone()) {
        Some(text) => Some(data.scene_of(&mut r, &text)?),
        None => None,
    };
    if let Some(s) = &mut draft_scene {
        s.set_faces(data.shading != Shading::Wire);
    }
    let lead = view_slots(data.shown_layout(), data.views, &cam, rect)[0].rect;
    let points = [scene.fit_points(), draft_scene.as_ref().map_or(&[][..], |s| s.fit_points())].concat();
    cam.fit_to_points(&points, lead[2] / lead[3]);
    if matches!(data.shown_layout(), ViewLayout::Two | ViewLayout::Quad) {
        guides::frame(&mut cam, &points, data.refs.iter().map(|(k, r)| (*k, r)), lead[2] / lead[3]);
    }
    let (mut output, _, _) = lay(&mut ui, data, &cam);
    let mut deltas = first.textures_delta;
    deltas.append(second.textures_delta);
    deltas.append(std::mem::take(&mut output.textures_delta));
    output.textures_delta = deltas;

    let mut scene = scene;
    scene.set_faces(data.shading != Shading::Wire);
    r.set_bfc_view(data.shading == Shading::Bfc);
    let slots = view_slots(data.shown_layout(), data.views, &cam, rect);
    let views: Vec<View> = slots.iter().enumerate().map(|(i, s)| View { scene: draft_scene.as_ref().filter(|_| i == 1).unwrap_or(&scene), camera: &s.camera, rect: Some(s.rect), backdrop: None }).collect();
    let pixels = r.render_to_rgba_with(size, BACKGROUND, &views, |dev, q, v| ui.paint(dev, q, v, [size.0, size.1], output))?;
    image::save_buffer(out, &pixels, size.0, size.1, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
    println!("{} lines, {} issue(s) -> {out}", data.ed.doc.len(), data.issues.len());
    Ok(())
}

pub fn run(args: &[String]) -> Result<(), String> {
    // in a window, it is the studio started on the part editor: same menus, same way to open another file
    #[cfg(not(target_arch = "wasm32"))]
    if opt(args, "--shot").is_none() {
        return crate::studio::run_part(args);
    }
    let file = args.first().filter(|a| !a.starts_with("--")).map(String::as_str);
    let ldraw = find_ldraw(opt(args, "--ldraw"))?;
    #[allow(unused_mut)] // only the offscreen mode (not in the browser) changes it
    let mut data = Data::open(file, &ldraw)?;
    data.locked = args.iter().any(|a| a == "--read-only");

#[cfg(not(target_arch = "wasm32"))]
    if let Some(out) = opt(args, "--shot") {
        let size = opt(args, "--size")
            .and_then(|s| s.split_once('x'))
            .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
            .unwrap_or((1500, 940));
        data.selected = opt(args, "--select").and_then(|s| s.parse().ok());
        data.vertex = opt(args, "--vertex").and_then(|s| s.parse().ok());
        // --side N: a side of the selected face; --alone: as with ⌥ held
        data.side = opt(args, "--side").and_then(|s| s.parse().ok());
        data.alone = args.iter().any(|a| a == "--alone");
        data.shading = if args.iter().any(|a| a == "--wire") { Shading::Wire } else if args.iter().any(|a| a == "--bfc") { Shading::Bfc } else if args.iter().any(|a| a == "--facets") { Shading::Facets } else { Shading::Solid };
        data.outlines = args.iter().any(|a| a == "--outlines");
        // --draft FILE [--compare]: as if FILE had been found by the recovery (a copy is read)
        if let Some(from) = opt(args, "--draft") {
            let copy = std::env::temp_dir().join(format!("tessera-shot-draft-{}.dat", std::process::id()));
            std::fs::copy(from, &copy).map_err(|e| e.to_string())?;
            data.draft = crate::recovery::Draft::find(copy.clone(), &data.ed.doc.to_text());
            data.comparing = data.draft.is_some() && args.iter().any(|a| a == "--compare");
        }
        // --draw TYPE --point X,Y,Z …: a line being drawn; the last point is under the cursor
        if let Some(code) = opt(args, "--draw").and_then(|c| c.parse().ok()) {
            let mut draw = drawing::Draw::new(code);
            let mut points: Vec<P3> = args.iter().enumerate().filter(|(_, a)| *a == "--point").filter_map(|(i, _)| args.get(i + 1)).filter_map(|v| {
                let n: Vec<f64> = v.split(',').filter_map(|x| x.parse().ok()).collect();
                n.try_into().ok()
            }).collect();
            draw.hover = points.pop().map(|p| (p, drawing::Snap::Corner));
            draw.points = points;
            data.draw = Some(draw);
        }
        // --check: as the "Check all" button of the problems panel
        if args.iter().any(|a| a == "--check") {
            data.apply(vec![Action::CheckAll]);
        }
        // --gizmo move|rotate|scale
        if let Some(m) = opt(args, "--gizmo") {
            let tool = match m {
                "rotate" => manipulate::Manip::Rotate,
                "scale" => manipulate::Manip::Scale,
                _ => manipulate::Manip::Move,
            };
            data.apply(vec![Action::Manipulate(Some(tool))]);
        }
        data.primgen_open = args.iter().any(|a| a == "--primgen");
        // --layout one|two|quad: how many views
        data.layout = match opt(args, "--layout") {
            Some("two") => ViewLayout::Two,
            Some("quad") => ViewLayout::Quad,
            _ => ViewLayout::One,
        };
        // --ref top=file.png[,width]: a reference picture on a view
        for spec in args.iter().enumerate().filter(|(_, a)| *a == "--ref").filter_map(|(i, _)| args.get(i + 1)) {
            let Some((view, rest)) = spec.split_once('=') else { continue };
            let (file, width) = rest.split_once(',').unwrap_or((rest, "80"));
            if let Some(view) = ViewKind::parse(view) {
                data.load_image(view, std::path::Path::new(file));
                if let Some(r) = data.refs.get_mut(&view) {
                    r.width = width.parse().unwrap_or(80.0);
                    r.centre = [0.0, if matches!(view, ViewKind::Top | ViewKind::Bottom) { 0.0 } else { 10.0 }];
                }
            }
        }
        // --tool part.rectifier: the tool panel open, with its preview
        if let Some(c) = opt(args, "--tool") {
            data.tool = ops::OpDialog::open(c, data.selected.is_some());
        }
        for spec in args.iter().enumerate().filter(|(_, a)| *a == "--set-header").filter_map(|(i, _)| args.get(i + 1)) {
            // INDEX=VALUE, index 0 = description, 1 = Name, ... e.g. --set-header '2=Me'
            if let Some((i, v)) = spec.split_once('=') {
                data.apply(vec![Action::SetHeader(i.parse().unwrap_or(99), v.to_string())]);
            }
        }
        data.open_header = args.iter().any(|a| a == "--open-header");
        data.filter = opt(args, "--filter").unwrap_or_default().to_string();
        for spec in args.iter().enumerate().filter(|(_, a)| *a == "--rotate").filter_map(|(i, _)| args.get(i + 1)) {
            // AXIS:DEGREES applied to the selected sub-file, e.g. --rotate Y:30
            if let Some((a, v)) = spec.split_once(':') {
                let axis = "XYZ".find(a).unwrap_or(9);
                data.apply(vec![Action::RotateRef(axis, v.parse().unwrap_or(0.0))]);
            }
        }
        for name in args.iter().enumerate().filter(|(_, a)| *a == "--add-ref").filter_map(|(i, _)| args.get(i + 1)) {
            data.apply(vec![Action::AddRef(name.clone())]);
        }
        // --place FILE [--at X,Y,Z]: the ghost of a file being placed, on a surface facing up
        if let Some(name) = opt(args, "--place") {
            data.apply(vec![Action::StartPlacing(name.to_string(), None)]);
            let at: Vec<f64> = opt(args, "--at").unwrap_or("0,0,0").split(',').filter_map(|x| x.parse().ok()).collect();
            if let (Some(p), Ok(at)) = (data.placing.as_mut(), P3::try_from(at)) {
                p.spot = Some(place::Spot { at, normal: [0.0, -1.0, 0.0] });
            }
        }
        return shot(&mut data, out, size, opt(args, "--save"));
    }

    Ok(())
}

/// The part editor's data in the browser: the library is fetched from `base` as the part asks for
/// it, and `mem` is shared with the studio so what is fetched stays for the other modes.
#[cfg(target_arch = "wasm32")]
pub(crate) fn web_data(s: &WebStart, mem: MemSource) -> Data {
    let text = s.file_text.clone().unwrap_or_else(|| NEW_PART.to_string());
    let saved = if s.file_text.is_some() { text.clone() } else { String::new() };
    Data::new(
        parse_ldconfig(&s.colors_text),
        LibSource::Mem(mem.clone()),
        Some(WebLib { mem, base: s.base.clone() }),
        crate::library::parse_index(&s.index_text),
        &text,
        s.file_name.clone().map(PathBuf::from),
        saved,
    )
}
