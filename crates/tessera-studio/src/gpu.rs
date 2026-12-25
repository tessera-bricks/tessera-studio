//! A window with its GPU surface, the shared renderer and the egui layer: what every
//! interactive mode (single viewer, gallery) needs.

use crate::ui::UiLayer;
use tessera_render::Renderer;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::Window;

pub struct Win {
    pub window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    pub device: wgpu::Device,
    pub renderer: Renderer,
    pub ui: UiLayer,
    pub egui_state: egui_winit::State,
    frame_start: web_time::Instant,
    /// The window is covered or minimised: there is nothing to draw into.
    pub hidden: bool,
}

/// Browser: opens the file chooser; the chosen file comes back as `AppEvent::Opened`.
#[cfg(target_arch = "wasm32")]
pub fn open_dialog(proxy: &EventLoopProxy<AppEvent>, _: &mut crate::shell::Shell) {
    let proxy = proxy.clone();
    let result = crate::platform::pick_text_file(move |name, text| {
        let _ = proxy.send_event(AppEvent::Opened { name, text });
    });
    if let Err(e) = result {
        crate::applog::error(&format!("open: {e}"));
    }
}

/// Desktop: the host asks for the file after this frame, and switches the window to it.
#[cfg(not(target_arch = "wasm32"))]
pub fn open_dialog(_: &EventLoopProxy<AppEvent>, shell: &mut crate::shell::Shell) {
    shell.open_dialog = true;
}

/// The user events of every window loop.
// the large variant, the window, is sent once at start
#[allow(clippy::large_enum_variant)]
pub enum AppEvent {
    /// A window whose GPU is ready (see [`Win::request`]).
    Gpu(Result<Win, String>),
    /// Library files asked for by the editor have arrived (browser): build again.
    LibraryReady,
    /// A file the user picked in the browser: its name and text.
    Opened { name: String, text: String },
    /// A call of the MCP server (desktop only): the active mode answers it.
    #[cfg(not(target_arch = "wasm32"))]
    Mcp(crate::mcp::McpCall),
}

impl Win {
    /// Opens a window and starts getting its GPU; the finished [`Win`] arrives as a [`Ready`] user
    /// event. Desktop and browser share this path: on the desktop the wait happens right here
    /// (`pollster`), in a browser it is a future (`spawn_local`) and the event comes later.
    pub fn request(
        event_loop: &ActiveEventLoop,
        proxy: &winit::event_loop::EventLoopProxy<AppEvent>,
        title: &str,
        size: (u32, u32),
        step_count: u32,
    ) -> Result<(), String> {
        Win::request_with(event_loop, proxy, title, size, step_count, false)
    }

    /// [`Win::request`]; `splash`: the window starts without a frame, in the middle of the screen, for the splash screen.
    pub fn request_with(
        event_loop: &ActiveEventLoop,
        proxy: &winit::event_loop::EventLoopProxy<AppEvent>,
        title: &str,
        size: (u32, u32),
        step_count: u32,
        splash: bool,
    ) -> Result<(), String> {
        let (window, instance) = Win::open_with(event_loop, title, size, splash)?;
        let proxy = proxy.clone();
        let task = async move {
            let result = Win::finish(window, instance, step_count).await;
            let _ = proxy.send_event(AppEvent::Gpu(result));
        };
        #[cfg(not(target_arch = "wasm32"))]
        pollster::block_on(task);
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(task);
        Ok(())
    }

    /// Opens the window and the wgpu instance. This part is synchronous everywhere; the GPU
    /// device is then requested by [`Win::finish`], which is `async` because a browser cannot block.
    pub fn open(event_loop: &ActiveEventLoop, title: &str, size: (u32, u32)) -> Result<(Arc<Window>, wgpu::Instance), String> {
        Win::open_with(event_loop, title, size, false)
    }

    pub fn open_with(event_loop: &ActiveEventLoop, title: &str, size: (u32, u32), splash: bool) -> Result<(Arc<Window>, wgpu::Instance), String> {
        let attributes = Window::default_attributes().with_title(title);
        #[cfg(not(target_arch = "wasm32"))]
        let attributes = if splash {
            let (w, h) = (f64::from(size.0), f64::from(size.1));
            let centred = event_loop.primary_monitor().map(|m| {
                let (screen, scale) = (m.size(), m.scale_factor());
                LogicalPosition::new(((f64::from(screen.width) / scale - w) / 2.0).max(0.0), ((f64::from(screen.height) / scale - h) / 2.0).max(0.0))
            });
            let attributes = attributes.with_decorations(false).with_resizable(false);
            match centred {
                Some(at) => attributes.with_position(at),
                None => attributes,
            }
        } else {
            attributes
        };
        #[cfg(target_arch = "wasm32")]
        let _ = splash;
        // The window's icon (Windows, Linux); the Dock icon of macOS is set by `set_app_icon`.
        #[cfg(not(target_arch = "wasm32"))]
        let attributes = match crate::branding::rgba(crate::branding::ICON_PNG).and_then(|(px, w, h)| winit::window::Icon::from_rgba(px, w, h).ok()) {
            Some(icon) => attributes.with_window_icon(Some(icon)),
            None => attributes,
        };
        // On the desktop the window gets its size now; in a browser the page's canvas decides.
        #[cfg(not(target_arch = "wasm32"))]
        let attributes = attributes.with_inner_size(LogicalSize::new(size.0, size.1));
        #[cfg(not(target_arch = "wasm32"))]
        let attributes = if splash { attributes } else { attributes.with_min_inner_size(LogicalSize::new(960.0, 600.0)) };
        #[cfg(target_arch = "wasm32")]
        let attributes = {
            use winit::platform::web::WindowAttributesExtWebSys;
            let _ = size;
            attributes.with_canvas(crate::platform::canvas())
        };
        let window = Arc::new(event_loop.create_window(attributes).map_err(|e| e.to_string())?);
        #[cfg(not(target_arch = "wasm32"))]
        set_app_icon();
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(Box::new(event_loop.owned_display_handle())));
        Ok((window, instance))
    }

    /// Requests the adapter and device and builds the surface, renderer and UI layer. In a browser
    /// run it with `wasm_bindgen_futures::spawn_local` and hand the result back to the event loop.
    pub async fn finish(window: Arc<Window>, instance: wgpu::Instance, step_count: u32) -> Result<Win, String> {
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() })
            .await
            .map_err(|e| format!("no GPU adapter: {e}"))?;
        let info = adapter.get_info();
        crate::applog::info(&format!("GPU {} ({:?})", info.name, info.backend));
        crate::perf::set_gpu(format!("{} ({:?})", info.name, info.backend));
        // WebGL2 cannot meet wgpu's default limits: ask for what the adapter offers.
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })
            .await
            .map_err(|e| e.to_string())?;

        let px = window.inner_size();
        let mut config = surface.get_default_config(&adapter, px.width.max(1), px.height.max(1)).ok_or("surface not supported")?;
        // Colours are authored in sRGB: prefer an sRGB surface so the hardware encodes for us.
        if let Some(f) = surface.get_capabilities(&adapter).formats.into_iter().find(wgpu::TextureFormat::is_srgb) {
            config.format = f;
        }
        // so a frame can be copied out (the report of a problem takes a picture of the window)
        if surface.get_capabilities(&adapter).usages.contains(wgpu::TextureUsages::COPY_SRC) {
            config.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        surface.configure(&device, &config);

        let mut renderer = Renderer::new(device.clone(), queue, config.format);
        // The ground of the staging is worked out aside (a thread, or a worker of the browser), not in the frame.
        #[cfg(not(target_arch = "wasm32"))]
        renderer.set_ground_builder(Box::new(tessera_render::ThreadBuilder::new()));
        #[cfg(target_arch = "wasm32")]
        if let Some(builder) = tessera_studio_ui::ground_worker::WorkerBuilder::new("./js/ground-worker.js") {
            renderer.set_ground_builder(Box::new(builder));
        }
        let ui = UiLayer::new(&device, config.format, step_count);
        #[cfg(target_arch = "wasm32")]
        crate::web_clipboard::set_os(&ui.ctx);
        let egui_state = egui_winit::State::new(
            ui.ctx.clone(),
            egui::ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(device.limits().max_texture_dimension_2d as usize),
        );
        Ok(Win { window, surface, config, device, renderer, ui, egui_state, frame_start: web_time::Instant::now(), hidden: false })
    }

    /// The input of this frame (the events of the window; in the browser, the text pasted too).
    pub fn take_input(&mut self) -> egui::RawInput {
        #[allow(unused_mut)]
        let mut raw = self.egui_state.take_egui_input(&self.window);
        #[cfg(target_arch = "wasm32")]
        crate::web_clipboard::add_pastes(&mut raw);
        raw
    }

    /// What the interface asks of the system at the end of the frame (cursor, copied text...).
    pub fn give_output(&mut self, output: egui::PlatformOutput) {
        #[cfg(target_arch = "wasm32")]
        crate::web_clipboard::copy_out(&output);
        self.egui_state.handle_platform_output(&self.window, output);
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    /// The next frame to draw into, or `None` when the surface is not ready: a redraw is requested
    /// when asking again can work (outdated, timed out). A hidden window gets one when it shows again;
    /// the caller must not ask for it, or it spins for as long as the window is hidden.
    pub fn acquire(&mut self) -> Option<wgpu::SurfaceTexture> {
        let got = self.surface.get_current_texture();
        self.hidden = matches!(got, wgpu::CurrentSurfaceTexture::Occluded);
        match got {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                // Timed from here: getting the texture waits for the display, which is not CPU work.
                self.frame_start = web_time::Instant::now();
                Some(t)
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                self.window.request_redraw();
                None
            }
            wgpu::CurrentSurfaceTexture::Timeout => {
                self.window.request_redraw();
                None
            }
            _ => None,
        }
    }

    /// Copies the frame to the CPU as RGBA, display-ready (the surface is sRGB), for the report of a problem.
    #[cfg(not(target_arch = "wasm32"))]
    fn read_frame(&self, frame: &wgpu::SurfaceTexture) -> Option<(u32, u32, Vec<u8>)> {
        if !self.config.usage.contains(wgpu::TextureUsages::COPY_SRC) {
            return None;
        }
        let (w, h) = self.size();
        let row = (w * 4).div_ceil(256) * 256;
        let out = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("report capture"), size: (row * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &frame.texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &out, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.renderer.queue().submit([enc.finish()]);
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = done.clone();
        out.slice(..).map_async(wgpu::MapMode::Read, move |r| flag.store(r.is_ok(), std::sync::atomic::Ordering::SeqCst));
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        if !done.load(std::sync::atomic::Ordering::SeqCst) {
            return None;
        }
        let bgra = matches!(self.config.format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
        let mapped = out.slice(..).get_mapped_range().ok()?;
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            for px in mapped[y * row as usize..y * row as usize + w as usize * 4].chunks_exact(4) {
                rgba.extend_from_slice(&if bgra { [px[2], px[1], px[0], 255] } else { [px[0], px[1], px[2], 255] });
            }
        }
        Some((w, h, rgba))
    }

    pub fn present(&self, frame: wgpu::SurfaceTexture) {
        #[cfg(not(target_arch = "wasm32"))]
        if tessera_studio_ui::report::capture_due() {
            tessera_studio_ui::report::capture_done(self.read_frame(&frame));
        }
        self.window.pre_present_notify();
        self.renderer.queue().present(frame);
        crate::perf::frame(&self.renderer, self.size(), self.frame_start.elapsed());
        if crate::perf::enabled() {
            self.window.request_redraw();
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }
}

/// Puts the Tessera icon in the macOS Dock and the app switcher (a program started from the
/// terminal has no bundle to take it from). Does nothing elsewhere.
#[cfg(target_os = "macos")]
pub fn set_app_icon() {
    use objc2::rc::Retained;
    use objc2::ClassType;
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{MainThreadMarker, NSData};
    let Some(mtm) = MainThreadMarker::new() else { return };
    let data = NSData::with_bytes(crate::branding::ICON_PNG);
    let image: Option<Retained<NSImage>> = NSImage::initWithData(NSImage::alloc(), &data);
    if let Some(image) = image {
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_app_icon() {}

/// The wheel in lines, up positive. macOS turns a Shift + wheel into a *horizontal* scroll, so the
/// larger of the two axes is taken: the wheel works the same with Shift held.
pub(crate) fn wheel_lines(delta: &winit::event::MouseScrollDelta) -> f32 {
    let (x, y) = match delta {
        winit::event::MouseScrollDelta::LineDelta(x, y) => (*x, *y),
        winit::event::MouseScrollDelta::PixelDelta(p) => (p.x as f32 / 40.0, p.y as f32 / 40.0),
    };
    if y.abs() >= x.abs() { y } else { x }
}

#[cfg(test)]
mod wheel_tests {
    use super::*;
    use winit::event::MouseScrollDelta::LineDelta;

    #[test]
    fn a_shift_wheel_that_arrives_sideways_still_counts() {
        assert_eq!(wheel_lines(&LineDelta(0.0, 2.0)), 2.0);
        assert_eq!(wheel_lines(&LineDelta(-3.0, 0.0)), -3.0, "macOS: Shift + wheel = horizontal");
        assert_eq!(wheel_lines(&LineDelta(1.0, -2.0)), -2.0);
    }
}
