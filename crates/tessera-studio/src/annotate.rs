//! Labelled training pictures: for the steps of a model, the picture of the model as built so far, the mask of
//! what the step added, and a JSON line with the parts added (part, colour, world matrix, where it lands in the
//! picture) and the camera. Without a window; the data to teach a network to read an instruction page.
//!
//!   tessera-studio annotate <model> <out dir> [--size WxH] [--every N] [--views K] [--seed S] [--sphere] [--ldraw DIR]
//!   `--sphere`: the views are drawn all around the model (any yaw, pitch 8..70 degrees) instead of near an isometric view.
//!
//! Writes `<out>/img/<name>_s<step>_v<view>.png`, `<out>/mask/<same>.png` (255 where the step changed the
//! picture) and appends to `<out>/annotations.jsonl`. The camera turns around the model from one view to the
//! next (yaw and pitch drawn from the seed), as on the pages of an instruction book.
use crate::library::{find_ldraw, load_model, opt};
use glam::{Vec3, Vec4};
use serde_json::json;
use std::io::Write;
use std::path::Path;
use tessera_render::{headless_device, Camera, Renderer, View};

/// Light grey, like the paper of an instruction book (linear values: the target is sRGB).
const PAPER: [f64; 3] = [0.76, 0.76, 0.76];
/// Sum of the channel differences from which a pixel counts as changed by the step.
const CHANGED: i32 = 24;

/// A small xorshift generator, to draw the views from a seed without another dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Where a point of the scene (renderer axes, Y up) lands in a picture of `size`, with its depth; `None` behind the eye.
fn project(view_proj: &glam::Mat4, p: Vec3, size: (u32, u32)) -> Option<[f32; 2]> {
    let c = *view_proj * Vec4::new(p.x, p.y, p.z, 1.0);
    (c.w > 1e-4).then(|| [(c.x / c.w * 0.5 + 0.5) * size.0 as f32, (0.5 - c.y / c.w * 0.5) * size.1 as f32])
}

/// The box (x0, y0, x1, y1) of the pixels where the two pictures differ, and the mask (255 = changed).
fn diff(a: &[u8], b: &[u8], size: (u32, u32)) -> (Vec<u8>, Option<[u32; 4]>) {
    let (w, h) = size;
    let mut mask = vec![0u8; (w * h) as usize];
    let mut bbox: Option<[u32; 4]> = None;
    for (i, (pa, pb)) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0).enumerate() {
        let d: i32 = (0..3).map(|k| (pa[k] as i32 - pb[k] as i32).abs()).sum();
        if d > CHANGED {
            mask[i] = 255;
            let (x, y) = (i as u32 % w, i as u32 / w);
            let bb = bbox.get_or_insert([x, y, x, y]);
            *bb = [bb[0].min(x), bb[1].min(y), bb[2].max(x), bb[3].max(y)];
        }
    }
    (mask, bbox)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let model = args.first().ok_or("missing <model>")?;
    let out = Path::new(args.get(1).ok_or("missing <out dir>")?);
    let (w, h) = match opt(args, "--size").and_then(|s| s.split_once('x')) {
        Some((w, h)) => (w.parse().map_err(|_| "bad --size")?, h.parse().map_err(|_| "bad --size")?),
        None => (640u32, 480u32),
    };
    let num = |k: &str, d: u32| opt(args, k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (every, views, seed) = (num("--every", 1).max(1), num("--views", 1).max(1), num("--seed", 1) as u64);
    let sphere = args.iter().any(|a| a == "--sphere");
    let ldraw = find_ldraw(opt(args, "--ldraw"))?;
    let mut loaded = load_model(Path::new(model), &ldraw)?;
    let (device, queue) = headless_device()?;
    let mut r = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut scene = r.build_scene(&mut loaded.builder, &loaded.colors, &loaded.model)?;
    scene.set_conditional(true);
    scene.set_edges(true);

    std::fs::create_dir_all(out.join("img")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(out.join("mask")).map_err(|e| e.to_string())?;
    let mut lines = std::fs::OpenOptions::new().create(true).append(true).open(out.join("annotations.jsonl")).map_err(|e| e.to_string())?;
    let name: String = loaded.model.name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    let aspect = w as f32 / h as f32;
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut written = 0;

    for step in (1..=loaded.model.step_count).step_by(every as usize) {
        let added: Vec<_> = loaded.model.instances.iter().filter(|i| i.step == step).collect();
        if added.is_empty() {
            continue;
        }
        // the model as built so far frames the picture
        let origin = |i: &tessera_core::PartInstance| Vec3::new(i.matrix[3] as f32, -(i.matrix[7] as f32), -(i.matrix[11] as f32));
        // each part counts as a box of 80 LDU around its origin, so a few small parts still get a sensible frame
        let points: Vec<Vec3> = loaded
            .model
            .instances
            .iter()
            .filter(|i| i.step <= step)
            .flat_map(|i| (0..8).map(move |c| origin(i) + Vec3::new(if c & 1 == 1 { 40.0 } else { -40.0 }, if c & 2 == 2 { 40.0 } else { -40.0 }, if c & 4 == 4 { 40.0 } else { -40.0 })))
            .collect();
        let centre = points.iter().fold(Vec3::ZERO, |a, p| a + *p) / points.len() as f32;
        let radius = points.iter().map(|p| (*p - centre).length()).fold(40.0f32, f32::max);
        for view in 0..views {
            let mut cam = Camera::fit(centre, radius);
            if sphere {
                cam.yaw = (360.0 * rng.next()).to_radians();
                cam.pitch = (8.0 + 62.0 * rng.next()).to_radians();
            } else {
                cam.yaw = (20.0 + 70.0 * rng.next()).to_radians() * if rng.next() < 0.5 { 1.0 } else { -1.0 };
                cam.pitch = (15.0 + 25.0 * rng.next()).to_radians();
            }
            cam.fit_to_points(&points, aspect);
            cam.zoom(1.1);
            let mut shot = |s: u32| -> Result<Vec<u8>, String> {
                scene.set_step(Some(s));
                r.render_to_rgba_with((w, h), PAPER, &[View { scene: &scene, camera: &cam, rect: None, backdrop: None }], |_, _, _| {})
            };
            let (before, after) = (shot(step - 1)?, shot(step)?);
            let (mask, bbox) = diff(&before, &after, (w, h));
            let stem = format!("{name}_s{step:04}_v{view}");
            image::save_buffer(out.join("img").join(format!("{stem}.png")), &after, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
            image::save_buffer(out.join("mask").join(format!("{stem}.png")), &mask, w, h, image::ColorType::L8).map_err(|e| e.to_string())?;
            let vp = cam.view_proj(aspect);
            let parts: Vec<_> = added
                .iter()
                .map(|i| json!({ "id": i.id, "part": i.part, "color": i.color, "matrix": i.matrix.to_vec(), "px": project(&vp, origin(i), (w, h)) }))
                .collect();
            let line = json!({
                "model": loaded.model.name, "step": step, "steps": loaded.model.step_count, "view": view, "image": format!("img/{stem}.png"),
                "mask": format!("mask/{stem}.png"), "size": [w, h], "bbox": bbox, "added": parts,
                "camera": { "yaw": cam.yaw, "pitch": cam.pitch, "distance": cam.distance, "fov": cam.fov, "target": [cam.target.x, cam.target.y, cam.target.z], "view_proj": vp.to_cols_array() },
            });
            writeln!(lines, "{line}").map_err(|e| e.to_string())?;
            written += 1;
        }
    }
    println!("{}: {written} pictures in {}", loaded.model.name, out.display());
    Ok(())
}
