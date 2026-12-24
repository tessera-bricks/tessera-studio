//! Several models on one page: a grid of tiles, one scene and one camera each, drawn in a single
//! pass by one shared renderer (parts common to several models are uploaded once).
//!
//!   tessera-studio gallery <model>... [--cols N] [--ldraw DIR]
//!   tessera-studio gallery <model>... --shot out.png [--size WxH] [--cols N]
//!
//! Drag in a tile to orbit it, wheel to zoom it, Space toggles the slow turntable, F recentres all.
//! The window only redraws when something moves: with the turntable off it costs nothing at rest.

use crate::gpu::{AppEvent, Win};
use crate::library::{find_ldraw, load_model, opt, Loaded};
use crate::ui::UiLayer;
use crate::modes::view::BACKGROUND;
#[cfg(not(target_arch = "wasm32"))]
use tessera_render::headless_device;
use tessera_render::{Camera, Renderer, Scene, View};
use std::path::Path;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, NamedKey};
use winit::window::WindowId;

const GAP: f32 = 6.0;
/// Turntable speed, radians per second.
const SPIN: f32 = 0.5;

struct Tile {
    name: String,
    scene: Scene,
    camera: Camera,
    /// Last laid-out rectangle in physical pixels.
    rect: [f32; 4],
    /// The camera must be re-fitted for the current rectangle.
    refit: bool,
}

/// Columns for `n` tiles in an area of the given aspect ratio (as square as possible).
pub fn grid_cols(n: usize, aspect: f32) -> usize {
    ((n as f32 * aspect).sqrt().ceil() as usize).clamp(1, n.max(1))
}

/// Splits `area` (x, y, w, h) into `n` tiles, row by row, with a gap between them.
pub fn grid_rects(area: [f32; 4], n: usize, cols: usize) -> Vec<[f32; 4]> {
    if n == 0 {
        return Vec::new();
    }
    let cols = cols.clamp(1, n);
    let rows = n.div_ceil(cols);
    let tw = (area[2] - GAP * (cols as f32 + 1.0)) / cols as f32;
    let th = (area[3] - GAP * (rows as f32 + 1.0)) / rows as f32;
    (0..n)
        .map(|i| {
            let (c, r) = ((i % cols) as f32, (i / cols) as f32);
            [area[0] + GAP + c * (tw + GAP), area[1] + GAP + r * (th + GAP), tw.max(1.0), th.max(1.0)]
        })
        .collect()
}

/// Lays the page out with egui: a top bar and a name label on each tile. Returns the frame
/// and the tile rectangles in egui points.
fn lay_out(ui: &mut UiLayer, input: egui::RawInput, names: &[String], cols: Option<usize>, turntable: bool) -> (egui::FullOutput, Vec<[f32; 4]>) {
    let mut rects = Vec::new();
    let output = ui.ctx.run_ui(input, |ui| {
        crate::perf::overlay(ui.ctx());
        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.strong(crate::i18n::tn("gallery.models", names.len(), &[]));
                ui.separator();
                ui.label(crate::i18n::ta("gallery.hint", &[&crate::i18n::t(if turntable { "gallery.turntable_on" } else { "gallery.turntable_off" })]));
            });
        });
        let r = ui.available_rect_before_wrap();
        let area = [r.min.x, r.min.y, r.width(), r.height()];
        let cols = cols.unwrap_or_else(|| grid_cols(names.len(), area[2] / area[3].max(1.0)));
        rects = grid_rects(area, names.len(), cols);
        let painter = ui.painter();
        for (name, t) in names.iter().zip(&rects) {
            let rect = egui::Rect::from_min_size(egui::pos2(t[0], t[1]), egui::vec2(t[2], t[3]));
            painter.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, egui::Color32::from_white_alpha(40)), egui::StrokeKind::Inside);
            let galley = painter.layout_no_wrap(name.clone(), egui::FontId::proportional(14.0), egui::Color32::WHITE);
            let label = egui::Rect::from_min_size(rect.min + egui::vec2(6.0, 6.0), galley.size() + egui::vec2(8.0, 4.0));
            painter.rect_filled(label, 3.0, egui::Color32::from_black_alpha(150));
            painter.galley(label.min + egui::vec2(4.0, 2.0), galley, egui::Color32::WHITE);
        }
    });
    (output, rects)
}

fn load_all(paths: &[String], ldraw: &Path) -> Result<Vec<(String, Loaded)>, String> {
    paths
        .iter()
        .map(|p| {
            let l = load_model(Path::new(p), ldraw)?;
            let name = Path::new(p).file_stem().map_or(p.clone(), |s| s.to_string_lossy().into_owned());
            Ok((name, l))
        })
        .collect()
}

fn build_tiles(renderer: &mut Renderer, models: Vec<(String, Loaded)>) -> Result<Vec<Tile>, String> {
    models
        .into_iter()
        .map(|(name, mut l)| {
            let scene = renderer.build_scene(&mut l.builder, &l.colors, &l.model)?;
            let (lo, hi) = scene.bounds().ok_or(format!("{name}: no geometry"))?;
            let camera = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
            Ok(Tile { name, scene, camera, rect: [0.0; 4], refit: true })
        })
        .collect()
}

fn fit(t: &mut Tile) {
    let (lo, hi) = t.scene.bounds().unwrap_or_default();
    t.camera = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
    t.camera.fit_to_points(t.scene.fit_points(), t.rect[2] / t.rect[3].max(1.0));
    t.refit = false;
}

// ---------------------------------------------------------------- window

struct App {
    proxy: EventLoopProxy<AppEvent>,
    /// The window has been asked for (its GPU arrives later as a `Ready` event).
    requested: bool,
    paths: Vec<String>,
    ldraw: std::path::PathBuf,
    cols: Option<usize>,
    win: Option<Win>,
    tiles: Vec<Tile>,
    turntable: bool,
    drag: Option<(MouseButton, usize)>,
    mouse: PhysicalPosition<f64>,
    last: Instant,
    frames: u32,
    exit_after: Option<u32>,
    error: Option<String>,
}

/// The tile under the pointer (physical pixels), if any.
fn tile_at(tiles: &[Tile], p: PhysicalPosition<f64>) -> Option<usize> {
    let (x, y) = (p.x as f32, p.y as f32);
    tiles.iter().position(|t| x >= t.rect[0] && x < t.rect[0] + t.rect[2] && y >= t.rect[1] && y < t.rect[1] + t.rect[3])
}

impl App {
    fn init(&mut self, mut win: Win) -> Result<(), String> {
        let models = load_all(&self.paths, &self.ldraw)?;
        self.tiles = build_tiles(&mut win.renderer, models)?;
        self.win = Some(win);
        Ok(())
    }

    fn redraw(&mut self) {
        let Some(w) = &mut self.win else { return };
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.1);
        self.last = now;

        let names: Vec<String> = self.tiles.iter().map(|t| t.name.clone()).collect();
        let raw = w.egui_state.take_egui_input(&w.window);
        let (mut output, rects) = lay_out(&mut w.ui, raw, &names, self.cols, self.turntable);
        w.egui_state.handle_platform_output(&w.window, std::mem::take(&mut output.platform_output));
        let repaint_now = output.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.repaint_delay.is_zero());
        let ppp = output.pixels_per_point;

        let dragged = self.drag.map(|d| d.1);
        for (i, (t, r)) in self.tiles.iter_mut().zip(&rects).enumerate() {
            let px = r.map(|v| v * ppp);
            if (px[2] - t.rect[2]).abs() > 0.5 || (px[3] - t.rect[3]).abs() > 0.5 {
                t.refit = true;
            }
            t.rect = px;
            if t.refit {
                fit(t);
            }
            if self.turntable && dragged != Some(i) {
                t.camera.orbit(SPIN * dt, 0.0);
            }
        }

        if let Some(tex) = w.acquire() {
            let view = tex.texture.create_view(&Default::default());
            let size = w.size();
            let views: Vec<View> = self.tiles.iter().map(|t| View { scene: &t.scene, camera: &t.camera, rect: Some(t.rect), backdrop: t.scene.backdrop() }).collect();
            w.renderer.render(&view, size, BACKGROUND, &views);
            w.ui.paint(&w.device, w.renderer.queue(), &view, [size.0, size.1], output);
            w.present(tex);
            self.frames += 1;
        } else {
            w.ui.discard(&w.device, w.renderer.queue(), output);
            w.window.request_redraw();
        }
        if repaint_now || self.turntable || self.exit_after.is_some() {
            w.window.request_redraw();
        }
    }
}

impl ApplicationHandler<AppEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.win.is_none() && !self.requested {
            self.requested = true;
            let result = Win::request(event_loop, &self.proxy, &crate::i18n::t("window.gallery"), (1500, 940), 1);
            if let Err(e) = result {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: AppEvent) {
        let AppEvent::Gpu(result) = event else { return };
        match result.and_then(|win| self.init(win)) {
            Ok(()) => {
                if let Some(w) = &self.win {
                    w.window.request_redraw();
                }
            }
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(w) = &mut self.win else { return };
        let resp = w.egui_state.on_window_event(&w.window, &event);
        if resp.repaint {
            w.window.request_redraw();
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(s) => {
                w.resize(s.width, s.height);
                w.window.request_redraw();
            }
            WindowEvent::MouseInput { state, button, .. } => match state {
                ElementState::Released => self.drag = None,
                ElementState::Pressed if !resp.consumed => {
                    let hit = tile_at(&self.tiles, self.mouse);
                    self.drag = hit.map(|i| (button, i));
                }
                ElementState::Pressed => {}
            },
            WindowEvent::CursorMoved { position, .. } => {
                let (dx, dy) = (position.x - self.mouse.x, position.y - self.mouse.y);
                self.mouse = position;
                if let Some((_, i)) = self.drag {
                    self.tiles[i].camera.orbit(-dx as f32 * 0.008, dy as f32 * 0.008);
                    w.window.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } if !resp.consumed => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                if let Some(i) = tile_at(&self.tiles, self.mouse) {
                    self.tiles[i].camera.zoom(0.9f32.powf(lines));
                    w.window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && !resp.consumed => {
                match event.logical_key {
                    Key::Named(NamedKey::Space) => {
                        self.turntable = !self.turntable;
                        self.last = Instant::now();
                    }
                    Key::Character(c) if c.eq_ignore_ascii_case("f") => self.tiles.iter_mut().for_each(|t| t.refit = true),
                    _ => return,
                }
                w.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                self.redraw();
                if self.exit_after.is_some_and(|n| self.frames >= n) {
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- offscreen

#[cfg(not(target_arch = "wasm32"))]
fn shot(paths: &[String], ldraw: &Path, cols: Option<usize>, out: &str, size: (u32, u32)) -> Result<(), String> {
    let models = load_all(paths, ldraw)?;
    let (device, queue) = headless_device()?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut r = Renderer::new(device, queue, format);
    let t0 = Instant::now();
    let mut tiles = build_tiles(&mut r, models)?;
    let t_build = t0.elapsed();

    let scale = 1.25;
    let mut ui = UiLayer::new(r.device(), format, 1);
    ui.ctx.set_pixels_per_point(scale);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size.0 as f32 / scale, size.1 as f32 / scale))),
        ..Default::default()
    };
    let names: Vec<String> = tiles.iter().map(|t| t.name.clone()).collect();
    let (first, _) = lay_out(&mut ui, input.clone(), &names, cols, false);
    let (mut output, rects) = lay_out(&mut ui, input, &names, cols, false);
    let mut deltas = first.textures_delta;
    deltas.append(std::mem::take(&mut output.textures_delta));
    output.textures_delta = deltas;

    for (t, rc) in tiles.iter_mut().zip(&rects) {
        t.rect = rc.map(|v| v * scale);
        fit(t);
    }
    let views: Vec<View> = tiles.iter().map(|t| View { scene: &t.scene, camera: &t.camera, rect: Some(t.rect), backdrop: t.scene.backdrop() }).collect();
    let t1 = Instant::now();
    let pixels = r
        .render_to_rgba_with(size, BACKGROUND, &views, |d, q, v| ui.paint(d, q, v, [size.0, size.1], output))
        .map_err(|e| e.to_string())?;
    let t_render = t1.elapsed();
    image::save_buffer(out, &pixels, size.0, size.1, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
    println!("{} models: upload {:?}, one render pass {:?} -> {out}", tiles.len(), t_build, t_render);
    Ok(())
}

pub fn run(args: &[String]) -> Result<(), String> {
    // Everything before the first `--option` is a model path.
    // A folder stands for the models it holds (`.mpd`, `.ldr`), sorted by name.
    let mut paths: Vec<String> = Vec::new();
    for a in args.iter().take_while(|a| !a.starts_with("--")) {
        if std::path::Path::new(a).is_dir() {
            let mut found: Vec<String> = std::fs::read_dir(a)
                .map_err(|e| format!("{a}: {e}"))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().and_then(|x| x.to_str()).is_some_and(|x| matches!(x.to_lowercase().as_str(), "mpd" | "ldr")))
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            found.sort();
            paths.extend(found);
        } else {
            paths.push(a.clone());
        }
    }
    if paths.is_empty() {
        return Err("usage: tessera-studio gallery <model>... [--cols N] [--shot out.png --size WxH]".into());
    }
    let ldraw = find_ldraw(opt(args, "--ldraw"))?;
    let cols = opt(args, "--cols").and_then(|c| c.parse().ok());

#[cfg(not(target_arch = "wasm32"))]
    if let Some(out) = opt(args, "--shot") {
        let size = opt(args, "--size")
            .and_then(|s| s.split_once('x'))
            .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
            .unwrap_or((1600, 1000));
        return shot(&paths, &ldraw, cols, out, size);
    }

    let event_loop = EventLoop::<AppEvent>::with_user_event().build().map_err(|e| e.to_string())?;
    let mut app = App {
        proxy: event_loop.create_proxy(),
        requested: false,
        paths,
        ldraw,
        cols,
        win: None,
        tiles: Vec::new(),
        turntable: true,
        drag: None,
        mouse: PhysicalPosition::new(0.0, 0.0),
        last: Instant::now(),
        frames: 0,
        exit_after: std::env::var("TESSERA_EXIT_AFTER_FRAMES").ok().and_then(|v| v.parse().ok()),
        error: None,
    };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    app.error.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rects_tile_the_area_without_overlap() {
        let area = [0.0, 40.0, 1200.0, 800.0];
        for n in 1..=12 {
            let cols = grid_cols(n, area[2] / area[3]);
            let r = grid_rects(area, n, cols);
            assert_eq!(r.len(), n);
            for (i, a) in r.iter().enumerate() {
                assert!(a[0] >= area[0] && a[1] >= area[1] && a[0] + a[2] <= area[0] + area[2] + 0.01 && a[1] + a[3] <= area[1] + area[3] + 0.01, "{n}: {a:?} outside");
                for b in &r[i + 1..] {
                    let apart = a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1];
                    assert!(apart, "{n}: {a:?} overlaps {b:?}");
                }
            }
        }
    }

    #[test]
    fn column_count_follows_the_aspect_ratio() {
        assert_eq!(grid_cols(1, 1.5), 1);
        assert_eq!(grid_cols(4, 1.0), 2);
        assert!(grid_cols(6, 2.0) >= grid_cols(6, 0.5));
        assert_eq!(grid_cols(0, 1.0), 1);
    }
}
