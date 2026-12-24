//! `tessera-tools bench <model> [--size WxH] [--frames N] [--stage NAME] [--ldraw DIR]`: how long a
//! frame takes, with no window, for the cases that matter: the plain view, without edge lines, with
//! depth of field, with a setting (sky, ground, shadows), and the same scene drawn in 2 and 4 cells
//! (what a split screen costs).
//!
//! Each case is rendered a few times to warm up, then `--frames` times; the report gives the mean,
//! the best and the FPS. A frame here includes copying the picture back to the CPU, so the first line
//! (nothing drawn, copy only) is that fixed cost and the last column subtracts it.

use crate::library::{find_ldraw, load_model, opt};
use std::path::Path;
use crate::term::Color;
use std::time::Instant;
use tessera_render::{headless_device, Camera, Dof, Renderer, Scene, View};

const BACKGROUND: [f64; 3] = [0.2, 0.25, 0.4];

struct Case {
    name: &'static str,
    cells: usize,
    edges: bool,
    dof: bool,
    stage: bool,
}

const CASES: &[Case] = &[
    Case { name: "1 view, edge lines", cells: 1, edges: true, dof: false, stage: false },
    Case { name: "1 view, no edge lines", cells: 1, edges: false, dof: false, stage: false },
    Case { name: "1 view + depth of field", cells: 1, edges: false, dof: true, stage: false },
    Case { name: "1 view + setting (shadows)", cells: 1, edges: false, dof: false, stage: true },
    Case { name: "2 cells", cells: 2, edges: false, dof: false, stage: false },
    Case { name: "4 cells", cells: 4, edges: false, dof: false, stage: false },
    Case { name: "2 cells + setting", cells: 2, edges: false, dof: false, stage: true },
    Case { name: "4 cells + setting", cells: 4, edges: false, dof: false, stage: true },
    Case { name: "4 cells + setting + depth of field", cells: 4, edges: false, dof: true, stage: true },
];

/// The rectangles of `n` cells (1, 2 or 4) in a target of `w` x `h`, and the cameras: the model
/// seen from `n` angles around.
fn cells(n: usize, w: u32, h: u32, base: &Camera) -> Vec<([f32; 4], Camera)> {
    let (w, h) = (w as f32, h as f32);
    let rects: Vec<[f32; 4]> = match n {
        1 => vec![[0.0, 0.0, w, h]],
        2 => vec![[0.0, 0.0, w / 2.0, h], [w / 2.0, 0.0, w / 2.0, h]],
        _ => vec![[0.0, 0.0, w / 2.0, h / 2.0], [w / 2.0, 0.0, w / 2.0, h / 2.0], [0.0, h / 2.0, w / 2.0, h / 2.0], [w / 2.0, h / 2.0, w / 2.0, h / 2.0]],
    };
    rects
        .into_iter()
        .enumerate()
        .map(|(i, rect)| {
            let mut cam = *base;
            cam.orbit(i as f32 * std::f32::consts::TAU / n as f32, 0.0);
            (rect, cam)
        })
        .collect()
}

/// (mean, best) milliseconds of `frames` calls of `draw`, after 3 not counted.
fn time(frames: usize, mut draw: impl FnMut() -> Result<(), String>) -> Result<(f64, f64), String> {
    for _ in 0..3 {
        draw()?;
    }
    let mut times = Vec::with_capacity(frames);
    for _ in 0..frames {
        let t = Instant::now();
        draw()?;
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let mean = times.iter().sum::<f64>() / times.len().max(1) as f64;
    Ok((mean, times.iter().cloned().fold(f64::MAX, f64::min)))
}

pub fn run(args: &[String]) -> Result<(), String> {
    let model = args.first().filter(|a| !a.starts_with("--")).ok_or("usage: bench <model> [--size WxH] [--frames N] [--stage NAME] [--ldraw DIR]")?;
    let (w, h) = match opt(args, "--size").and_then(|s| s.split_once('x')) {
        Some((w, h)) => (w.parse().map_err(|_| "bad --size")?, h.parse().map_err(|_| "bad --size")?),
        None => (1920u32, 1080u32),
    };
    let frames: usize = opt(args, "--frames").and_then(|v| v.parse().ok()).unwrap_or(20).max(1);
    let stage_name = opt(args, "--stage").unwrap_or("desert");

    let ldraw = find_ldraw(opt(args, "--ldraw"))?;
    let mut loaded = load_model(Path::new(model), &ldraw)?;
    let (device, queue) = headless_device()?;
    let mut r = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut scene: Scene = r.build_scene(&mut loaded.builder, &loaded.colors, &loaded.model)?;
    let (lo, hi) = scene.bounds().ok_or("model has no geometry")?;
    let fit: Vec<glam::Vec3> = scene.fit_points().to_vec();
    let mut base = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
    base.yaw = 35f32.to_radians();
    base.pitch = 25f32.to_radians();
    base.fit_to_points(&fit, w as f32 / h as f32);
    let stage = tessera_player::stage::Stage::with_scene(stage_name)?;
    let context = tessera_player::stage::stage_context(lo, hi);

    println!("bench: {} ({} parts), {w}x{h}, {frames} frames per case, setting \"{stage_name}\"", loaded.model.name, loaded.model.instances.len());
    // Nothing drawn: what the copy back to the CPU costs by itself.
    let (empty, _) = time(frames, || r.render_to_rgba((w, h), BACKGROUND, &[]).map(|_| ()))?;
    let color = crate::term::use_color();
    let paint = |c, t: &str| crate::term::paint(color, c, t);
    println!("{}", paint(Color::Bold, &format!("{:<38} {:>8} {:>8} {:>7} {:>9}", "case", "mean ms", "best ms", "FPS", "net ms")));
    println!("{}", paint(Color::Dim, &format!("{:<38} {:>8.2} {:>8} {:>7} {:>9}", "(nothing drawn: copy back only)", empty, "", "", "")));
    for case in CASES {
        scene.set_edges(case.edges);
        scene.set_conditional(case.edges);
        r.set_dof(case.dof.then(Dof::default));
        r.set_stage(case.stage.then_some((&stage.state, &context)));
        if case.stage {
            // A setting has its own look: no edge lines.
            scene.set_edges(false);
            scene.set_conditional(false);
        }
        let placed = cells(case.cells, w, h, &base);
        let (mean, best) = time(frames, || {
            let views: Vec<View> = placed.iter().map(|(rect, cam)| View { scene: &scene, camera: cam, rect: Some(*rect), backdrop: scene.backdrop() }).collect();
            r.render_to_rgba((w, h), BACKGROUND, &views).map(|_| ())
        })?;
        let fps = 1000.0 / mean;
        // Green from 60 FPS, yellow from 30, red below.
        let fps_color = if fps >= 60.0 { Color::Green } else if fps >= 30.0 { Color::Yellow } else { Color::Red };
        println!("{:<38} {:>8.2} {:>8.2} {} {:>9.2}", case.name, mean, best, paint(fps_color, &format!("{fps:>7.0}")), (mean - empty).max(0.0));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cells_tile_the_target() {
        let base = Camera::fit(glam::Vec3::ZERO, 1.0);
        for n in [1, 2, 4] {
            let placed = cells(n, 1920, 1080, &base);
            assert_eq!(placed.len(), n);
            let area: f32 = placed.iter().map(|(r, _)| r[2] * r[3]).sum();
            assert!((area - 1920.0 * 1080.0).abs() < 1.0, "{n} cells cover {area}");
        }
        // Each cell looks from another side.
        let yaws: Vec<f32> = cells(4, 100, 100, &base).iter().map(|(_, c)| c.yaw).collect();
        assert!(yaws.windows(2).all(|w| w[0] != w[1]));
    }
}
