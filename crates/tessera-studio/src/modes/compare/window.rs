//! The review in the studio's window, its pictures, and the same frame without a window.

use super::Compare;
use crate::gpu::Win;
use crate::host::{Flow, Mode};
use crate::ui::UiLayer;
use tessera_render::{Renderer, View};
use winit::event::WindowEvent;

/// One side rendered off screen, shown by egui. Rendered in the window's format (what the renderer
/// draws to), then redrawn into its plain twin, which egui reads as it is.
pub(super) struct Picture {
    size: (u32, u32),
    format: wgpu::TextureFormat,
    target: wgpu::Texture,
    shown: wgpu::Texture,
    pipeline: wgpu::RenderPipeline,
    id: egui::TextureId,
}

fn textures(device: &wgpu::Device, format: wgpu::TextureFormat, (width, height): (u32, u32)) -> (wgpu::Texture, wgpu::Texture) {
    let make = |format| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("review"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
    };
    (make(format), make(format.remove_srgb_suffix()))
}

fn blit_pipeline(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::include_wgsl!("blit.wgsl"));
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("review blit"),
        layout: None,
        vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(if format.is_srgb() { "encode" } else { "keep" }), compilation_options: Default::default(), targets: &[Some(format.remove_srgb_suffix().into())] }),
        multiview_mask: None,
        cache: None,
    })
}

/// The id egui draws this side under; made on the first frame.
pub(super) fn picture(held: &mut Option<Picture>, ui: &mut UiLayer, r: &Renderer, format: wgpu::TextureFormat) -> egui::TextureId {
    held.get_or_insert_with(|| {
        let (target, shown) = textures(r.device(), format, (1, 1));
        let id = ui.show_texture(r.device(), &shown.create_view(&Default::default()), None);
        Picture { size: (1, 1), format, target, shown, pipeline: blit_pipeline(r.device(), format), id }
    })
    .id
}

impl Picture {
    pub(super) fn render(&mut self, ui: &mut UiLayer, r: &mut Renderer, size: (u32, u32), background: [f64; 3], views: &[View]) {
        let max = r.device().limits().max_texture_dimension_2d;
        let size = (size.0.clamp(1, max), size.1.clamp(1, max));
        if size != self.size {
            (self.target, self.shown) = textures(r.device(), self.format, size);
            ui.show_texture(r.device(), &self.shown.create_view(&Default::default()), Some(self.id));
            self.size = size;
        }
        let drawn = self.target.create_view(&Default::default());
        r.render(&drawn, size, background, views);
        let group = r.device().create_bind_group(&wgpu::BindGroupDescriptor { label: Some("review blit"), layout: &self.pipeline.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&drawn) }] });
        let mut encoder = r.device().create_command_encoder(&Default::default());
        {
            let view = self.shown.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("review blit"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        r.queue().submit([encoder.finish()]);
    }
}

fn clear(device: &wgpu::Device, queue: &wgpu::Queue, view: &wgpu::TextureView) {
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("review ground"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.01, g: 0.01, b: 0.012, a: 1.0 }), store: wgpu::StoreOp::Store } })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    queue.submit([encoder.finish()]);
}

impl Mode for Compare {
    fn title(&self) -> String {
        Compare::title(self)
    }

    fn redraw(&mut self, win: &mut Win) -> Flow {
        let raw = win.egui_state.take_egui_input(&win.window);
        let format = win.config.format;
        let mut output = match self.frame(&mut win.ui, &mut win.renderer, format, raw) {
            Ok(o) => o,
            Err(e) => {
                eprintln!("tessera: review: {e}");
                return Flow::Idle;
            }
        };
        win.ui.state.shell.command = None;
        win.egui_state.handle_platform_output(&win.window, std::mem::take(&mut output.platform_output));
        let again = output.viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.repaint_delay.is_zero());
        if let Some(tex) = win.acquire() {
            let view = tex.texture.create_view(&Default::default());
            let size = win.size();
            clear(&win.device, win.renderer.queue(), &view);
            win.ui.paint(&win.device, win.renderer.queue(), &view, [size.0, size.1], output);
            win.present(tex);
        } else {
            win.ui.discard(&win.device, win.renderer.queue(), output);
        }
        if again {
            Flow::Redraw
        } else {
            Flow::Idle
        }
    }

    fn window_event(&mut self, win: &mut Win, event: &WindowEvent, consumed: bool) -> Flow {
        match event {
            WindowEvent::KeyboardInput { event, .. } if !consumed && event.state == winit::event::ElementState::Pressed && event.logical_key == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape) => crate::host::escape(&win.window),
            _ => Flow::Idle,
        }
    }
}

/// `tessera-studio diff <reference|library> <proposal> <out.png>`: the review screen as a picture.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_cli(args: &[String]) -> Result<(), String> {
    use crate::library::{find_ldraw, opt, Library};
    let usage = "usage: diff <reference|library> <proposal> <out.png> [--size WxH] [--view side|fade|wipe|blink] [--ldraw DIR]";
    let [reference, proposal, out, ..] = args else { return Err(usage.into()) };
    let (w, h) = match opt(args, "--size").and_then(|s| s.split_once('x')) {
        Some((w, h)) => (w.parse().map_err(|_| "bad --size")?, h.parse().map_err(|_| "bad --size")?),
        None => (1280u32, 800u32),
    };
    let ldraw = find_ldraw(opt(args, "--ldraw"))?;
    let (a, b, parts) = super::read(reference, std::path::Path::new(proposal), &ldraw)?;
    let mut compare = Compare::new(&Library::Dir(ldraw), a, b, parts)?;
    if let Some(v) = opt(args, "--view") {
        compare.layout = super::Layout::parse(v).ok_or(usage)?;
    }
    let (device, queue) = tessera_render::headless_device()?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut r = Renderer::new(device, queue, format);
    let mut ui = UiLayer::new(r.device(), format, 1);
    let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32))), ..Default::default() };
    // the panels settle their sizes on the first pass
    let first = compare.frame(&mut ui, &mut r, format, raw.clone())?;
    ui.discard(r.device(), r.queue(), first);
    let output = compare.frame(&mut ui, &mut r, format, raw)?;
    let pixels = r.render_to_rgba_with((w, h), BLANK, &[], |device, queue, view| ui.paint(device, queue, view, [w, h], output))?;
    image::save_buffer(out, &pixels, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
    println!("{}: {} difference(s)", compare.title(), compare.differences());
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
const BLANK: [f64; 3] = [0.01, 0.01, 0.012];
