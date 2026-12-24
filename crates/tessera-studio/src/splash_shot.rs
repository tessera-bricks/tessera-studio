//! The splash screen and the start screen as pictures, without a window:
//!
//!   tessera-studio splash-shot <out.png> [--start] [--size WxH] [--done N] [--share F]
//!
//! `--done N`: how many of the four steps are finished; `--share F`: how far the one in progress is.

use crate::library::opt;
use tessera_render::{headless_device, Renderer};

pub fn run(args: &[String]) -> Result<(), String> {
    let out = args.first().ok_or("missing <out.png>")?;
    let start = args.iter().any(|a| a == "--start");
    // --draft: every recent file looks as if it had unsaved work from 12 minutes ago
    if args.iter().any(|a| a == "--draft") {
        let _ = tessera_studio_ui::start::DRAFT_OF.set(|_| Some(std::time::SystemTime::now() - std::time::Duration::from_secs(12 * 60)));
    }
    let default = if start || args.iter().any(|a| a == "--picker") { (1500, 900) } else { (880, 520) };
    let (w, h) = opt(args, "--size").and_then(|s| s.split_once('x').map(|(w, h)| (w.to_string(), h.to_string()))).map_or(default, |(w, h)| (w.parse().unwrap_or(default.0), h.parse().unwrap_or(default.1)));
    let done: usize = opt(args, "--done").and_then(|v| v.parse().ok()).unwrap_or(2);
    let share: f32 = opt(args, "--share").and_then(|v| v.parse().ok()).unwrap_or(0.5);
    let (device, queue) = headless_device()?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut r = Renderer::new(device, queue, format);
    let mut ui = crate::ui::UiLayer::new(r.device(), format, 1);
    tessera_studio_ui::theme::apply(&ui.ctx);
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32))), ..Default::default() };
    let mut splash = tessera_studio_ui::splash::Splash::new("10294 · Titanic.mpd", Some("2026-11".into()));
    for i in 0..done.min(4) {
        splash.finish(i, None);
    }
    splash.now_share = share;
    let picker = args.iter().any(|a| a == "--picker");
    let mut pick = {
        use tessera_studio_ui::part_picker::{Choice, Origin, PartPicker};
        let c = |origin, name: &str, d: &str, count| Choice { origin, name: name.into(), description: d.into(), count, path: None };
        let mut p = PartPicker::new(
            "Titanic.mpd".into(),
            vec![c(Origin::Model, "3001.dat", "Brick 2 x 4", 12), c(Origin::Model, "3023.dat", "Plate 1 x 2", 8), c(Origin::Model, "s/aile.dat", "Aile", 2)],
            vec![c(Origin::File, "corps.dat", "~/Desktop/recette-piece", 0), c(Origin::File, "recette-copie.dat", "examples", 0)],
        );
        p.lib = vec![c(Origin::Lib, "21778.dat", "Technic Pin Connector Block 1 x 2", 0), c(Origin::Lib, "3004.dat", "Brick 1 x 2", 0)];
        p
    };
    let mut shell = tessera_studio_ui::shell::Shell::new(crate::shell::ModeId::Edit);
    shell.start = true;
    let mut pass = 0.0;
    let mut frame = |ui: &mut crate::ui::UiLayer| {
        pass += 1.0;
        let raw = egui::RawInput { time: Some(pass), ..input.clone() };
        ui.ctx.clone().run_ui(raw, |ui| {
            let rect = ui.max_rect();
            if picker {
                let _ = tessera_studio_ui::part_picker::show(ui.ctx(), &mut pick);
            } else if start {
                tessera_studio_ui::start::show(ui.ctx(), rect, &mut shell);
            } else {
                // the bar runs after what is done: let it arrive
                for _ in 0..40 {
                    splash.draw(ui.ctx(), rect);
                }
            }
        })
    };
    let first = frame(&mut ui);
    let mut output = frame(&mut ui);
    let mut deltas = first.textures_delta;
    deltas.append(std::mem::take(&mut output.textures_delta));
    output.textures_delta = deltas;
    let pixels = r.render_to_rgba_with((w, h), [0.07, 0.07, 0.08], &[], |dev, q, v| ui.paint(dev, q, v, [w, h], output))?;
    image::save_buffer(out, &pixels, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
    println!("-> {out}");
    Ok(())
}
