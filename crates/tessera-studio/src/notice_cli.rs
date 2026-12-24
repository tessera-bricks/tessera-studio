//! Instructions export without a window:
//!
//!   tessera-studio notice <model> <out.pdf | out-dir> [--per-page N] [--size WxH] [--landscape] [--fade F] [--notice FILE] [--ldraw DIR]
//!
//! A `.pdf` output gets every page in one file; anything else is a folder of `page-NN.png`.

use crate::library::{find_ldraw, load_model, opt};
use std::path::Path;
use tessera_render::{build_notice_pages, encode_pdf, encode_png, headless_device, BuildOptions, CoverText, PageTexts, Renderer};
use tessera_stage::Notice;

pub fn run(args: &[String]) -> Result<(), String> {
    let model = args.first().ok_or("missing <model>")?;
    let out = args.get(1).ok_or("missing <out.pdf | out-dir>")?;
    // `--notice FILE`: the settings saved by the studio (steps, orientations, layout); the other options come after
    let mut notice = match opt(args, "--notice") {
        Some(f) => Notice::from_json(&std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?)?,
        None => Notice::default(),
    };
    if let Some(n) = opt(args, "--per-page").and_then(|v| v.parse().ok()) {
        notice.layout.steps_per_page = n;
    }
    if let Some(f) = opt(args, "--fade").and_then(|v| v.parse().ok()) {
        notice.layout.fade = f;
    }
    if let Some((w, h)) = opt(args, "--size").and_then(|s| s.split_once('x')) {
        notice.layout.page_size = [w.parse().map_err(|_| "bad --size")?, h.parse().map_err(|_| "bad --size")?];
    }
    // `page_size` is always the portrait size (`--landscape` swaps it): `--size 877x620` is accepted too
    let [w, h] = notice.layout.page_size;
    notice.layout.page_size = [w.min(h), w.max(h)];
    notice.layout.landscape = args.iter().any(|a| a == "--landscape");
    let ldraw = find_ldraw(opt(args, "--ldraw"))?;
    let mut loaded = load_model(Path::new(model), &ldraw)?;
    let stem = Path::new(model).file_stem().and_then(|n| n.to_str()).unwrap_or_default().to_string();
    let (device, queue) = headless_device()?;
    let mut r = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
    let pages = build_notice_pages(&mut r, &mut loaded.builder, &loaded.colors, &loaded.model, &notice, &BuildOptions { banner: Some(crate::modes::notice::banner()), cover: Some(CoverText { title: stem.replace('_', " "), subtitle: String::new(), texts: PageTexts::default() }), substitutes: loaded.substitutes.clone(), ..Default::default() })?;
    if out.to_lowercase().ends_with(".pdf") {
        std::fs::write(out, encode_pdf(&pages, 150.0)?).map_err(|e| e.to_string())?;
    } else {
        std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
        for (i, p) in pages.iter().enumerate() {
            std::fs::write(Path::new(out).join(format!("page-{:02}.png", i + 1)), encode_png(p)?).map_err(|e| e.to_string())?;
        }
    }
    println!("{} pages -> {out}", pages.len());
    Ok(())
}
