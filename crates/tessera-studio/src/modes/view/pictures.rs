//! The small pictures of the parts the Parts panel shows, drawn a few at a time as the panel asks for them.

use crate::library::Loaded;
use std::collections::HashMap;
use tessera_render::{PendingPicture, Renderer};
use tessera_studio_ui::model_panels::PartsView;

/// Started in one frame, and on their way at the same time.
const PER_FRAME: usize = 3;
const IN_FLIGHT: usize = 8;
/// Pass `part` in grey (LDraw 71, light bluish grey).
const GREY: i32 = 71;

enum Pic {
    Pending(PendingPicture),
    Ready(#[allow(dead_code)] egui::TextureHandle),
    Failed,
}

#[derive(Default)]
pub struct PartPictures {
    map: HashMap<String, Pic>,
    /// The pictures of the stagings of the gallery, by key.
    stages: HashMap<String, egui::TextureHandle>,
    /// An empty scene, which the stagings are drawn with.
    blank: Option<tessera_render::Scene>,
}

impl PartPictures {
    /// Takes in what came back and starts some of what the panel asked for. True while more is to come.
    pub fn pump(&mut self, ctx: &egui::Context, renderer: &mut Renderer, device: &tessera_render::wgpu::Device, loaded: &mut Loaded, view: &mut PartsView) -> bool {
        for (part, pic) in &mut self.map {
            let Pic::Pending(p) = pic else { continue };
            match p.poll(device) {
                Some(Ok(px)) => {
                    let size = crate::modes::edit::thumbs::SIZE as usize;
                    let image = egui::ColorImage::from_rgba_unmultiplied([size; 2], &px);
                    let tex = ctx.load_texture(format!("viewer-part:{part}"), image, egui::TextureOptions::LINEAR);
                    view.pictures.insert(part.clone(), tex.id());
                    *pic = Pic::Ready(tex);
                }
                Some(Err(_)) => *pic = Pic::Failed,
                None => {}
            }
        }
        let flying = self.map.values().filter(|p| matches!(p, Pic::Pending(_))).count();
        let wanted: Vec<String> = std::mem::take(&mut view.wanted).into_iter().filter(|p| !self.map.contains_key(p)).collect();
        let more = wanted.len() > PER_FRAME;
        for part in wanted.into_iter().take(PER_FRAME.min(IN_FLIGHT.saturating_sub(flying))) {
            let text = format!("1 {GREY} 0 0 0 1 0 0 0 1 0 0 0 1 {part}\n");
            let pic = tessera_core::build_model_from_text(loaded.builder.resolver_mut(), &text, Default::default())
                .ok()
                .and_then(|model| crate::modes::edit::thumbs::picture_of(renderer, &mut loaded.builder, &loaded.colors, &model))
                .map_or(Pic::Failed, Pic::Pending);
            self.map.insert(part, pic);
        }
        more || self.map.values().any(|p| matches!(p, Pic::Pending(_)))
    }

    /// Gives the gallery the pictures of the stagings it asked for. Each is a staging alone (no model), so it never
    /// changes with the model: it is kept on disk by what the staging says, and drawn only when it is not there. At most one is
    /// drawn per call (those found on disk are cheap and come together). True when one was drawn: the staging of the
    /// window was taken off the renderer for it, the caller puts it back.
    pub fn pump_stages(&mut self, ctx: &egui::Context, renderer: &mut Renderer, device: &tessera_render::wgpu::Device, loaded: &mut Loaded) -> bool {
        let shared = tessera_studio_ui::stage_panel::previews(ctx);
        let Ok(mut shared) = shared.lock() else { return false };
        // pictures the gallery forgot are asked for again
        let kept: Vec<String> = shared.pictures.keys().cloned().collect();
        self.stages.retain(|k, _| kept.contains(k));
        let mut drawn_one = false;
        let mut left = Vec::new();
        for key in std::mem::take(&mut shared.wanted) {
            if self.stages.contains_key(&key) {
                continue;
            }
            let state = match key.strip_prefix(tessera_studio_ui::my_stages::PREFIX) {
                Some(name) => tessera_studio_ui::my_stages::load_json(name).and_then(|j| tessera_stage::StageState::from_json(&j).ok()),
                None => tessera_stage::preset(&key),
            };
            let Some(state) = state else { continue };
            // a provided staging has its picture in the program, made ahead of time (`tessera-studio stage-previews`)
            let embedded = (!key.starts_with(tessera_studio_ui::my_stages::PREFIX)).then(|| embedded_preview(&key)).flatten().and_then(|b| image::load_from_memory(b).ok()).map(|i| i.to_rgba8()).filter(|i| i.dimensions() == STAGE_SIZE);
            let file = stage_cache_dir().map(|d| d.join(format!("{:016x}.png", stage_hash(&state))));
            let from_disk = embedded.or_else(|| file.as_ref()
                .and_then(|f| image::open(f).ok())
                .map(|i| i.to_rgba8())
                .filter(|i| i.dimensions() == STAGE_SIZE));
            let px = match from_disk {
                Some(img) => Some(img.into_raw()),
                None if !drawn_one => {
                    drawn_one = true;
                    let px = self.draw_stage(renderer, device, loaded, &state);
                    if let (Some(px), Some(f)) = (&px, &file) {
                        if let Some(dir) = f.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        if let Some(img) = image::RgbaImage::from_raw(STAGE_SIZE.0, STAGE_SIZE.1, px.clone()) {
                            let _ = img.save(f);
                        }
                    }
                    px
                }
                // drawn on a later call
                None => {
                    left.push(key);
                    continue;
                }
            };
            if let Some(px) = px {
                let image = egui::ColorImage::from_rgba_unmultiplied([STAGE_SIZE.0 as usize, STAGE_SIZE.1 as usize], &px);
                let tex = ctx.load_texture(format!("stage-preview:{key}"), image, egui::TextureOptions::LINEAR);
                shared.pictures.insert(key.clone(), tex.id());
                self.stages.insert(key, tex);
            }
        }
        shared.wanted = left;
        drawn_one
    }

    /// The staging alone, on a ground the size of a car's: a model that is not drawn gives the frame its size.
    fn draw_stage(&mut self, renderer: &mut Renderer, device: &tessera_render::wgpu::Device, loaded: &mut Loaded, state: &tessera_stage::StageState) -> Option<Vec<u8>> {
        if self.blank.is_none() {
            let text = "1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
            let model = tessera_core::build_model_from_text(loaded.builder.resolver_mut(), text, Default::default()).ok()?;
            let mut scene = renderer.build_scene(&mut loaded.builder, &loaded.colors, &model).ok()?;
            // no step is shown: the scene is there for the renderer to draw with, and is empty
            scene.set_step(Some(0));
            self.blank = Some(scene);
        }
        let scene = self.blank.as_ref()?;
        let (lo, hi) = (glam::Vec3::new(-300.0, 0.0, -150.0), glam::Vec3::new(300.0, 300.0, 150.0));
        let sctx = tessera_studio_ui::stage_panel::stage_context(lo, hi);
        let c = (lo + hi) * 0.5;
        let mut camera = tessera_render::Camera::fit(c, (hi - lo).length() * 0.5);
        camera.yaw = 35f32.to_radians();
        camera.pitch = 14f32.to_radians();
        let corners: Vec<glam::Vec3> = (0..8).map(|i| glam::Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z })).collect();
        camera.fit_to_points(&corners.iter().map(|p| c + (*p - c) * 1.1).collect::<Vec<_>>(), STAGE_SIZE.0 as f32 / STAGE_SIZE.1 as f32);
        // set from nothing, the ground is built at once: the picture has it
        renderer.set_stage(None);
        renderer.set_stage(Some((state, &sctx)));
        let backdrop = Some(tessera_render::Backdrop { ground_y: lo.y, centre: [c.x, c.z], radius: (hi - lo).length() * 0.5, placement: None });
        let pending = renderer.render_to_rgba_start(STAGE_SIZE, crate::modes::view::BACKGROUND, &[tessera_render::View { scene, camera: &camera, rect: None, backdrop }]);
        // the browser cannot wait for the GPU: there, a staging without a picture of its own stays a flat tile
        #[cfg(not(target_arch = "wasm32"))]
        let drawn = pending.wait(device);
        #[cfg(target_arch = "wasm32")]
        let drawn: Result<Vec<u8>, String> = {
            let _ = (pending, device);
            Err("not drawn in the browser".into())
        };
        renderer.set_stage(None);
        drawn.ok()
    }
}

const STAGE_SIZE: (u32, u32) = (192, 64);

macro_rules! previews {
    ($($name:literal),*) => {
        /// The picture of a provided staging that comes with the program.
        fn embedded_preview(name: &str) -> Option<&'static [u8]> {
            match name {
                $($name => Some(include_bytes!(concat!("../../../assets/stage-previews/", $name, ".png")).as_slice()),)*
                _ => None,
            }
        }
    };
}
previews!("desert", "studio", "showroom", "plateau", "baseplate", "vallee-montagneuse", "desert-arctic", "desert-toundra", "marecage", "jungle", "ocean-tropical", "ocean-arctic", "parking", "racetrack", "aerial");

#[cfg(not(target_arch = "wasm32"))]
/// `tessera-studio stage-previews <folder> [--ldraw DIR]`: draws the picture of each provided staging into the folder
/// (`assets/stage-previews` of this crate, which the program carries).
pub fn make_stage_previews(args: &[String]) -> Result<(), String> {
    let dir = std::path::PathBuf::from(args.first().ok_or("stage-previews <folder> [--ldraw DIR]")?);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ldraw = crate::library::find_ldraw(args.iter().position(|a| a == "--ldraw").and_then(|i| args.get(i + 1)).map(String::as_str))?;
    let tmp = std::env::temp_dir().join("tessera-stage-previews.ldr");
    std::fs::write(&tmp, "0 blank\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n").map_err(|e| e.to_string())?;
    let mut loaded = crate::library::load_model(&tmp, &ldraw)?;
    let (device, queue) = tessera_render::headless_device()?;
    let mut renderer = Renderer::new(device, queue, tessera_render::wgpu::TextureFormat::Rgba8UnormSrgb);
    let device = renderer.device().clone();
    let mut pictures = PartPictures::default();
    for name in tessera_stage::PRESET_NAMES {
        let state = tessera_stage::preset(name).ok_or_else(|| format!("no staging {name}"))?;
        let px = pictures.draw_stage(&mut renderer, &device, &mut loaded, &state).ok_or_else(|| format!("{name}: not drawn"))?;
        let img = image::RgbaImage::from_raw(STAGE_SIZE.0, STAGE_SIZE.1, px).ok_or("bad size")?;
        img.save(dir.join(format!("{name}.png"))).map_err(|e| e.to_string())?;
        println!("{name}");
    }
    Ok(())
}

/// Where the pictures of the stagings are kept, beside the pictures of the models (no disk in the browser).
#[cfg(not(target_arch = "wasm32"))]
fn stage_cache_dir() -> Option<std::path::PathBuf> {
    Some(crate::thumbs::cache_dir()?.parent()?.join("stage-previews"))
}

#[cfg(target_arch = "wasm32")]
fn stage_cache_dir() -> Option<std::path::PathBuf> {
    None
}

/// What names a staging's picture: what the staging says, and the way the picture is made (raise `LOOK` when that changes).
fn stage_hash(state: &tessera_stage::StageState) -> u64 {
    const LOOK: &str = "v1";
    format!("{LOOK}{}", state.to_json()).bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}
