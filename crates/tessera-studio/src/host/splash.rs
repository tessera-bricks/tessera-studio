//! The splash screen at the start of the desktop application: the window opens small and without a frame, shows the
//! steps of the start (updates, library, model, window), stays at least [`MINIMUM`], then becomes the studio.

use super::*;
use tessera_studio_ui::splash::{Splash, DESIGN, MINIMUM, UPDATE_PATIENCE};
use tessera_studio_ui::i18n::{t, ta};
use winit::dpi::LogicalSize;
use winit::event::ElementState;
use winit::keyboard::{Key, NamedKey};

/// The window the studio opens at after the splash (points).
const STUDIO_SIZE: (f64, f64) = (1500.0, 900.0);
/// Frames to wait for the window to have its new size before the studio is drawn.
const RESIZE_FRAMES: u32 = 30;

pub(super) struct Run {
    splash: Splash,
    /// The step whose work comes next.
    stage: usize,
    /// When this step began.
    since: web_time::Instant,
    /// A click or Escape: the minimum time is not waited for.
    skip: bool,
    /// The window was given its size again: frames since.
    ending: Option<u32>,
}

impl Run {
    pub(super) fn new(label: &str) -> Run {
        let library = tessera_studio_ui::start::LDRAW_VERSION.lock().ok().and_then(|v| v.clone());
        Run { splash: Splash::new(label, library), stage: 0, since: web_time::Instant::now(), skip: false, ending: None }
    }
}

impl Host {
    /// The first window is ready: the splash takes it, and the studio is built behind it.
    pub(super) fn begin_splash(&mut self, label: &str) {
        let Some(win) = &self.win else { return };
        tessera_studio_ui::theme::apply(&win.ui.ctx);
        self.splash = Some(Run::new(label));
        win.window.request_redraw();
    }

    /// An event while the splash is up. False: the normal handling goes on (closing the window).
    pub(super) fn splash_event(&mut self, event_loop: &ActiveEventLoop, event: &WindowEvent) -> bool {
        match event {
            WindowEvent::CloseRequested => return false,
            WindowEvent::Resized(s) => {
                if let Some(win) = &mut self.win {
                    win.resize(s.width, s.height);
                    win.window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && event.logical_key == Key::Named(NamedKey::Escape) => {
                if let Some(run) = &mut self.splash {
                    run.skip = true;
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } => {
                if let Some(run) = &mut self.splash {
                    run.skip = true;
                }
            }
            WindowEvent::RedrawRequested => self.splash_frame(event_loop),
            _ => {}
        }
        true
    }

    /// One frame of the splash, then the work of the step it shows as in progress.
    fn splash_frame(&mut self, event_loop: &ActiveEventLoop) {
        let (Some(mut run), Some(win)) = (self.splash.take(), self.win.as_mut()) else { return };
        if std::env::var_os("TESSERA_SPLASH_DEBUG").is_some() {
            eprintln!("splash frame: stage {} size {:?}", run.stage, win.size());
        }
        let raw = win.egui_state.take_egui_input(&win.window);
        let ctx = win.ui.ctx.clone();
        let mut output = ctx.run_ui(raw, |ui| {
            run.splash.draw(ui.ctx(), ui.max_rect());
        });
        win.egui_state.handle_platform_output(&win.window, std::mem::take(&mut output.platform_output));
        let Some(tex) = win.acquire() else {
            win.ui.discard(&win.device, win.renderer.queue(), output);
            win.window.request_redraw();
            self.splash = Some(run);
            return;
        };
        let view = tex.texture.create_view(&Default::default());
        let size = win.size();
        win.renderer.render(&view, size, [0.06, 0.08, 0.11], &[]);
        win.ui.paint(&win.device, win.renderer.queue(), &view, [size.0, size.1], output);
        win.present(tex);

        if let Some(frames) = run.ending {
            // the window has its new size (the event arrived): the studio takes over
            let wide = f64::from(win.size().0) / win.window.scale_factor() > DESIGN.x as f64 + 40.0;
            if wide || frames >= RESIZE_FRAMES {
                win.window.set_title(&win.window.title());
                self.pacer.touched();
                win.window.request_redraw();
                return;
            }
            run.ending = Some(frames + 1);
            win.window.request_redraw();
            self.splash = Some(run);
            return;
        }
        match run.stage {
            0 => {
                use crate::update::Progress;
                let waited = run.since.elapsed();
                let said = match crate::update::progress() {
                    Progress::Off => Some(t("splash.detail.off")),
                    Progress::Offline => Some(t("splash.detail.offline")),
                    Progress::Current => Some(t("splash.detail.current")),
                    Progress::Newer(v) => Some(ta("splash.detail.newer", &[&v])),
                    // given up: it goes on in the background
                    Progress::Running if waited >= UPDATE_PATIENCE => Some(t("splash.detail.later")),
                    Progress::Running => None,
                };
                match said {
                    Some(detail) => {
                        run.splash.finish(0, Some(detail));
                        run.stage = 1;
                    }
                    None => run.splash.now_share = (waited.as_secs_f32() / UPDATE_PATIENCE.as_secs_f32()).min(0.95),
                }
            }
            // the library was found and its version read before the window: this is its step in the bar
            1 => {
                run.splash.finish(1, None);
                run.stage = 2;
            }
            2 => {
                // the heavy one: reading the model and building the first screen
                self.splash = None;
                let built = self.show(self.first);
                if let Err(e) = built {
                    self.fail(e, event_loop);
                    return;
                }
                run.splash.finish(2, None);
                run.stage = 3;
            }
            3 => {
                run.splash.finish(3, Some(t("splash.doing.ready")));
                run.stage = 4;
            }
            _ => {
                if run.splash.elapsed() >= MINIMUM || run.skip {
                    // the studio's own window: a frame, its size, its place
                    if let Some(win) = &self.win {
                        let w = &win.window;
                        w.set_decorations(true);
                        w.set_resizable(true);
                        w.set_min_inner_size(Some(LogicalSize::new(960.0, 600.0)));
                        let mut size = STUDIO_SIZE;
                        if let Some(m) = w.current_monitor() {
                            let (screen, scale) = (m.size(), m.scale_factor());
                            let room = (f64::from(screen.width) / scale - 60.0, f64::from(screen.height) / scale - 120.0);
                            size = (size.0.min(room.0), size.1.min(room.1));
                            let at = winit::dpi::LogicalPosition::new(((f64::from(screen.width) / scale - size.0) / 2.0).max(0.0), ((f64::from(screen.height) / scale - size.1) / 2.0 - 20.0).max(0.0));
                            w.set_outer_position(at);
                        }
                        let _ = w.request_inner_size(LogicalSize::new(size.0, size.1));
                    }
                    run.ending = Some(0);
                }
            }
        }
        if let Some(win) = &self.win {
            win.window.request_redraw();
        }
        self.splash = Some(run);
    }
}
