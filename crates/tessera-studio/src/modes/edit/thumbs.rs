//! Small pictures of parts for the panels: drawn a few at a time, only those a panel asked for in
//! the last frame, and kept as textures.

use crate::workspace::Workspace;
use std::collections::HashMap;
use tessera_core::Document;
use tessera_render::{Camera, PendingPicture, Renderer, View};

pub(crate) const SIZE: u32 = 96;
/// Started in one frame, and on their way at the same time.
const PER_FRAME: usize = 2;
const IN_FLIGHT: usize = 6;
/// The sRGB grey behind the pictures, light enough for a black part (the renderer clears in
/// linear space).
const BACK: f64 = 0.30;

type Key = (String, i32);

enum Thumb {
    Pending(PendingPicture),
    Ready(egui::TextureHandle),
    /// Not in the library (or empty).
    Failed,
}

#[derive(Default)]
pub(crate) struct Thumbs {
    map: HashMap<Key, Thumb>,
    wanted: Vec<Key>,
}

impl Thumbs {
    /// The picture of `part` in colour `color` if it is there; otherwise asks for it.
    pub fn get(&mut self, part: &str, color: i32) -> Option<egui::TextureId> {
        let key = (part.to_string(), color);
        match self.map.get(&key) {
            Some(Thumb::Ready(t)) => Some(t.id()),
            Some(_) => None,
            None => {
                if !self.wanted.contains(&key) {
                    self.wanted.push(key);
                }
                None
            }
        }
    }

    /// Draws the pictures of `part` anew when next asked: it was not there, or has changed.
    // (the browser takes no part from a file)
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn forget(&mut self, part: &str) {
        self.map.retain(|k, _| k.0 != part);
    }

    /// Pictures are waiting to be drawn (the caller takes the setting off the renderer first).
    pub fn wants(&self) -> bool {
        !self.wanted.is_empty()
    }

    /// Starts some of what was asked and takes in what came back. True while more is to come.
    pub fn pump(&mut self, ctx: &egui::Context, renderer: &mut Renderer, device: &tessera_render::wgpu::Device, ws: &mut Workspace) -> bool {
        for (key, thumb) in &mut self.map {
            let Thumb::Pending(p) = thumb else { continue };
            match p.poll(device) {
                Some(Ok(px)) => {
                    let image = egui::ColorImage::from_rgba_unmultiplied([SIZE as usize; 2], &px);
                    *thumb = Thumb::Ready(ctx.load_texture(format!("part:{}:{}", key.0, key.1), image, egui::TextureOptions::LINEAR));
                }
                Some(Err(_)) => *thumb = Thumb::Failed,
                None => {}
            }
        }
        let flying = self.map.values().filter(|t| matches!(t, Thumb::Pending(_))).count();
        // what is not started now is asked again by the next frame, if it is still in sight
        let wanted: Vec<Key> = std::mem::take(&mut self.wanted);
        let more = wanted.len() > PER_FRAME;
        for key in wanted.into_iter().take(PER_FRAME.min(IN_FLIGHT.saturating_sub(flying))) {
            let thumb = draw(renderer, ws, &key).map_or(Thumb::Failed, Thumb::Pending);
            self.map.insert(key, thumb);
        }
        more || self.map.values().any(|t| matches!(t, Thumb::Pending(_)))
    }
}

fn draw(renderer: &mut Renderer, ws: &mut Workspace, (part, color): &Key) -> Option<PendingPicture> {
    let mut text = format!("1 {color} 0 0 0 1 0 0 0 1 0 0 0 1 {part}\n");
    // a part the model brings with it: its sections come along
    if ws.has_section(part) {
        text = format!("0 FILE __thumb.ldr\n{text}{}", ws.ed.doc.to_text());
    }
    let doc = Document::from_text(&text);
    let model = ws.model(&doc).ok()?;
    picture_of(renderer, &mut ws.builder, &ws.colors, &model)
}

/// The small picture of a model of one part, from the angle the panels show.
pub(crate) fn picture_of(renderer: &mut Renderer, builder: &mut tessera_core::GeometryBuilder<crate::library::LibSource>, colors: &tessera_core::ColorTable, model: &tessera_core::ModelData) -> Option<PendingPicture> {
    let scene = renderer.build_scene(builder, colors, model).ok()?;
    let (lo, hi) = scene.bounds()?;
    let mut camera = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
    camera.yaw = 35f32.to_radians();
    camera.pitch = 28f32.to_radians();
    camera.fit_to_points(scene.fit_points(), 1.0);
    let back = [BACK * BACK; 3];
    Some(renderer.render_to_rgba_start((SIZE, SIZE), back, &[View { scene: &scene, camera: &camera, rect: None, backdrop: None }]))
}
