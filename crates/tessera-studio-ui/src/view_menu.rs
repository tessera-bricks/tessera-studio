//! The *View* chip in the top-left corner of the 3D area: a menu to put the camera at an angle
//! (3/4, front, back, right, left, top, bottom), to look through a shooting camera, to add one and
//! to lock the view. The chip is drawn inside the egui frame and only records a request; the mode
//! applies it to its camera with [`ViewMenu::drive`] after the frame (the camera is the mode's).

use crate::dock::Dock;
use crate::i18n::{t, ta};
use crate::rail::{draw_icon, Icon};
use crate::shots::ShotUi;
use tessera_render::{Camera, Dof, Stereo, StereoMode};

/// How long the camera takes to reach an angle (seconds).
pub const FADE: f32 = 0.25;
/// The range of the lens (vertical field of view, degrees).
pub const MIN_FOV: f64 = 8.0;
pub const MAX_FOV: f64 = 110.0;
/// How long the flash of a refused move lasts (seconds).
const FLASH: f64 = 0.7;
/// Tolerance when recognising an angle from the camera (radians).
const EPS: f32 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Angle {
    ThreeQuarter,
    Front,
    Back,
    Right,
    Left,
    Top,
    Bottom,
}

impl Angle {
    pub const ALL: [Angle; 7] = [Angle::ThreeQuarter, Angle::Front, Angle::Back, Angle::Right, Angle::Left, Angle::Top, Angle::Bottom];

    /// (yaw, pitch) in radians, the camera's own convention: the eye is at
    /// `(sin yaw cos pitch, sin pitch, cos yaw cos pitch)` from the target.
    pub fn yaw_pitch(self) -> (f32, f32) {
        let pole = 89f32.to_radians();
        let q = std::f32::consts::FRAC_PI_2;
        match self {
            Angle::ThreeQuarter => (0.6, 0.45),
            Angle::Front => (0.0, 0.0),
            Angle::Back => (std::f32::consts::PI, 0.0),
            Angle::Right => (q, 0.0),
            Angle::Left => (-q, 0.0),
            Angle::Top => (0.0, pole),
            Angle::Bottom => (0.0, -pole),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Angle::ThreeQuarter => "view.a.iso",
            Angle::Front => "view.a.front",
            Angle::Back => "view.a.back",
            Angle::Right => "view.a.right",
            Angle::Left => "view.a.left",
            Angle::Top => "view.a.top",
            Angle::Bottom => "view.a.bottom",
        }
    }

    /// The shortcut shown next to the entry (numeric keys, Ctrl for the opposite side).
    pub fn shortcut(self) -> &'static str {
        match self {
            Angle::ThreeQuarter => "0",
            Angle::Front => "1",
            Angle::Back => "Ctrl+1",
            Angle::Right => "3",
            Angle::Left => "Ctrl+3",
            Angle::Top => "7",
            Angle::Bottom => "Ctrl+7",
        }
    }

    /// The angle a camera is at, if it is exactly one of them (the poles ignore the yaw).
    pub fn of(yaw: f32, pitch: f32) -> Option<Angle> {
        let turn = std::f32::consts::TAU;
        Angle::ALL.into_iter().find(|a| {
            let (ay, ap) = a.yaw_pitch();
            let d = (yaw - ay).rem_euclid(turn);
            let same_yaw = d < EPS || turn - d < EPS || matches!(a, Angle::Top | Angle::Bottom);
            same_yaw && (pitch - ap).abs() < EPS
        })
    }
}

/// What the chip asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Request {
    /// The free view takes a point: it goes there (the target moves, the direction stays) or only turns to it.
    Look { go: bool, point: [f32; 3] },
    Angle(Angle),
    /// Look through shooting camera `i`.
    Shot(usize),
    /// Look at the composition at this place in the list.
    Composition(usize),
    /// Back to the view camera.
    FreeLook,
    /// The montage on / off: the view follows the cuts of the timeline, at the playhead.
    Montage,
    /// Free view back to the centre of the model (position and rotation).
    Reframe,
    NewShot,
    ManageShots,
    ToggleLock,
    /// Gives the camera looked through the framing it had when it was chosen.
    Revert,
    /// Shows the Cameras panel on camera `i` (its settings: framing, lens, depth of field, lock).
    Settings(usize),
    /// Frame the picture of the file (the Finder's preview).
    Thumbnail,
    /// Forget the pose of that picture: it shows what is on screen again.
    ClearThumbnail,
    /// A point of interest where the view looks.
    NewPoi,
}

/// What the thumbnail framing asks of the mode (taken with `take`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThumbEvent {
    /// Enter the framing.
    Frame,
    /// Keep the view as the picture's pose.
    Define,
    /// Leave the framing, nothing changed.
    Cancel,
    /// Forget the pose.
    Clear,
}

/// The 16:9 frame of the thumbnail framing inside the 3D area, as fractions of the area: `[x, y, width, height]`.
pub fn thumbnail_frame(area_w: f32, area_h: f32) -> [f32; 4] {
    let (w, h) = (area_w.max(1.0), area_h.max(1.0));
    let fw = (w - 80.0).min((h - 150.0) * 16.0 / 9.0).max(40.0);
    let fh = fw * 9.0 / 16.0;
    let (x, y) = ((w - fw) / 2.0, (h - fh) / 2.0 - 10.0);
    [x / w, y / h, fw / w, fh / h]
}

/// The camera's `window` for that frame: the picture inside the frame is what the thumbnail will show.
pub fn thumbnail_window(area_w: f32, area_h: f32) -> [f32; 4] {
    let [x, y, w, h] = thumbnail_frame(area_w, area_h);
    [(x + w / 2.0) * 2.0 - 1.0, 1.0 - (y + h / 2.0) * 2.0, w, h]
}

#[derive(Debug, Clone, Copy)]
struct Fade {
    from: (f32, f32),
    to: (f32, f32),
    t: f32,
}

#[derive(Debug, Clone, Default)]
pub struct ViewMenu {
    request: Option<Request>,
    /// The square button asked for a point of interest where the view looks: taken by the mode.
    new_poi: bool,
    /// What the thumbnail framing asked for, taken by the mode.
    pub thumb_event: Option<ThumbEvent>,
    /// The thumbnail framing is on (set by the mode): the 16:9 frame is drawn and the chip says so.
    pub thumb_framing: bool,
    /// The file has a pose for its picture (set by the mode).
    pub thumb_pose: bool,
    /// The final edit: the view looks through the camera the cuts choose at the playhead, seeking or not.
    pub montage: bool,
    /// The model editor draws the menu: no shooting cameras and no file thumbnail sections (they belong to the viewer).
    pub model_edit: bool,
    /// The wheel flies the camera along the view, its aim with it (the free view of the viewer, set by the mode); Cmd / Ctrl then
    /// zooms toward the aim, which stays. Else the wheel zooms and Cmd / Ctrl flies.
    pub fly_by_default: bool,
    /// The mode frames the model again when it sees this (and clears it).
    pub reframe: bool,
    fade: Option<Fade>,
    /// Orbit, pan and zoom are refused by the modes while this is on.
    /// The padlock of the free view (each shooting camera has its own).
    pub locked: bool,
    /// The camera looked through is read-only (its own padlock, kept in the camera).
    looking_locked: bool,
    /// A move was refused while locked: the flash (3D area border, padlock) starts at the next frame.
    denied: bool,
    flash_until: f64,
    /// The camera looked through as it was when it was chosen, to give it back (`Revert`).
    origin: Option<(usize, tessera_stage::ShotCamera)>,
    /// The camera differs from `origin`.
    modified: bool,
    /// The focus changed by the wheel: what to say about it.
    toast_text: String,
    /// Stereoscopy: how the two eyes are shown.
    pub stereo: Stereo,
    /// The camera rotation (Option + drag, middle button) goes the other way.
    pub invert_look: bool,
    /// The focus changed by the wheel: its value is shown for a moment.
    toast_pending: bool,
    toast_until: f64,
    /// The focus dial (shown while the focus is set): the value, and where (the pointer's place).
    dial_focus: Option<f32>,
    /// The aperture shown with it, and whether the aperture is what is being set (else the focus).
    dial_aperture: Option<f32>,
    dial_on_aperture: bool,
    dial_pos: Option<egui::Pos2>,
    /// The lens dial (the zoom ring), shown while the focal length is set: the focal length in mm.
    dial_lens: Option<f32>,
    /// A pan under way and kept to one axis (`true`: horizontal): decided after a few pixels of the drag.
    pan_axis: Option<bool>,
    pan_travel: (f64, f64),
    /// A ring where a click set the focus (point, until).
    reticle: Option<(egui::Pos2, f64)>,
    reticle_pending: Option<egui::Pos2>,
    /// What the camera showed after the last [`drive`](ViewMenu::drive): the chip's text.
    shown: Option<Angle>,
    /// The name of the shooting camera being looked through.
    looking: Option<String>,
    /// The name of the composition looked at, set by the window.
    pub composition: Option<String>,
    /// The compositions that can be looked at: id, name, and whether the view shows it now. Set by the window.
    pub compositions: Vec<(String, String, bool)>,
}

impl ViewMenu {
    /// The chip's text: the shooting camera looked through, the angle, or free view; locked says so.
    pub fn label(&self) -> String {
        if self.thumb_framing {
            t("view.thumb_chip")
        } else if self.montage {
            match &self.looking {
                Some(name) => ta("view.montage_on", &[name]),
                None => t("view.montage"),
            }
        } else if let Some(name) = &self.composition {
            ta("compose.in_list", &[name])
        } else if let Some(name) = &self.looking {
            name.clone()
        } else if self.locked {
            t("view.locked")
        } else {
            match self.shown {
                Some(a) => ta("view.chip", &[&t(a.key())]),
                None => t("view.free"),
            }
        }
    }

    /// May the mouse move the view (or, looking through a camera, the camera)? Not while the
    /// padlock is closed: the attempt makes the 3D area's border and the padlock flash.
    pub fn allow_move(&mut self) -> bool {
        // the montage is the final edit, to look at: it is not reframed by the mouse
        let locked = self.is_locked() || self.montage;
        if locked {
            self.denied = true;
        }
        !locked
    }

    /// The wheel over the 3D view, the same in every mode: Shift sets the aperture, Alt the lens, Cmd / Ctrl flies
    /// forward or back along the view, else it zooms (refused while the padlock is closed).
    pub fn wheel(&mut self, camera: &mut Camera, shots: Option<&mut ShotUi>, shift: bool, alt: bool, advance: bool, lines: f32) {
        if advance {
            // the other of the two: flying, or zooming toward the aim
            if self.fly_by_default {
                self.zoom_about_aim(camera, lines);
            } else {
                self.advance(camera, lines);
            }
        } else if shift {
            self.adjust_aperture(shots, lines);
        } else if alt {
            self.adjust_fov(camera, shots, lines);
        } else if self.fly_by_default {
            self.advance(camera, lines);
        } else {
            self.zoom_about_aim(camera, lines);
        }
    }

    /// Brings the eye nearer the aim (`lines` > 0), the aim staying where it is (refused while locked).
    fn zoom_about_aim(&mut self, camera: &mut Camera, lines: f32) {
        if self.allow_move() {
            camera.zoom(0.9f32.powf(lines));
        }
    }

    /// Flies the camera forward (`lines` > 0) or back along the view by a step that follows the distance to the target
    /// (a tenth of it per wheel line), so it is fine near a part and quick across a scenery (refused while locked).
    pub fn advance(&mut self, camera: &mut Camera, lines: f32) {
        if self.allow_move() {
            camera.advance(camera.distance * 0.1 * lines);
        }
    }

    /// A pinch on the trackpad: `magnification` is positive when the fingers spread, which brings the view closer.
    pub fn pinch(&mut self, camera: &mut Camera, magnification: f64) {
        if self.fly_by_default {
            self.advance(camera, (magnification as f32 * 10.0).clamp(-5.0, 5.0));
        } else if self.allow_move() {
            camera.zoom((1.0 - magnification as f32).clamp(0.5, 2.0));
        }
    }

    /// A drag of `dx`, `dy` pixels that orbits the camera (refused while locked).
    pub fn orbit(&mut self, camera: &mut Camera, dx: f64, dy: f64) {
        if self.allow_move() {
            camera.orbit(-dx as f32 * 0.008, dy as f32 * 0.008);
        }
    }

    /// [`ViewMenu::orbit`] about a point that stays in its place on screen.
    pub fn orbit_about(&mut self, camera: &mut Camera, pivot: glam::Vec3, dx: f64, dy: f64) {
        if self.allow_move() {
            camera.orbit_about(pivot, -dx as f32 * 0.008, dy as f32 * 0.008);
        }
    }

    /// Zooms toward a point that stays in its place on screen (`factor` < 1: closer).
    pub fn zoom_toward(&mut self, camera: &mut Camera, point: glam::Vec3, factor: f32) {
        if self.allow_move() {
            camera.zoom_toward(point, factor);
        }
    }

    /// A drag of `dx`, `dy` pixels that turns the camera on the spot, the eye fixed (refused while locked).
    pub fn look(&mut self, camera: &mut Camera, dx: f64, dy: f64) {
        if self.allow_move() {
            let sign = if self.invert_look { -1.0 } else { 1.0 };
            camera.look_around(sign * dx as f32 * 0.008, -sign * dy as f32 * 0.008);
        }
    }

    /// [`ViewMenu::pan`] for what is `depth` away from the eye (along the view direction): that is what follows the
    /// pointer, not the plane of the target, so a view framed close on a part still slides what is further away
    /// as fast as the pointer goes.
    pub fn pan_at(&mut self, camera: &mut Camera, dx: f64, dy: f64, height: f32, depth: f32) {
        let k = if depth > 0.0 { depth / camera.distance.max(1e-3) } else { 1.0 };
        self.pan(camera, dx * f64::from(k), dy * f64::from(k), height);
    }

    /// A drag of `dx`, `dy` pixels that pans the camera over a view `height` pixels high (refused while locked).
    pub fn pan(&mut self, camera: &mut Camera, dx: f64, dy: f64, height: f32) {
        if self.allow_move() {
            camera.pan(dx as f32 / height, dy as f32 / height);
        }
    }

    /// A drag that pans along one axis only (Shift while panning with the right button): the
    /// first few pixels decide whether it is level or plumb, then the other way is ignored until
    /// [`ViewMenu::end_drag`].
    pub fn pan_locked(&mut self, camera: &mut Camera, dx: f64, dy: f64, height: f32) {
        if !self.allow_move() {
            return;
        }
        if self.pan_axis.is_none() {
            self.pan_travel.0 += dx;
            self.pan_travel.1 += dy;
            if self.pan_travel.0.hypot(self.pan_travel.1) < 6.0 {
                return;
            }
            self.pan_axis = Some(self.pan_travel.0.abs() >= self.pan_travel.1.abs());
            // what was travelled while deciding is applied now
            let (tx, ty) = self.pan_travel;
            camera.pan_axis(tx as f32 / height, ty as f32 / height, self.pan_axis == Some(true));
            return;
        }
        camera.pan_axis(dx as f32 / height, dy as f32 / height, self.pan_axis == Some(true));
    }

    /// The end of a drag: the axis a locked pan chose is forgotten.
    pub fn end_drag(&mut self) {
        self.pan_axis = None;
        self.pan_travel = (0.0, 0.0);
    }

    /// Aims the camera at a point it was clicked on (double-click), the eye staying where it is: what
    /// it turns about is now that point. Refused while locked.
    pub fn aim_at(&mut self, camera: &mut Camera, point: glam::Vec3) {
        if self.allow_move() {
            camera.aim_at(point);
        }
    }

    /// Draws `views` as the 3D area shows them: the depth of field of the camera looked through and
    /// the stereo mode of the chip.
    pub fn render(&self, ctx: &egui::Context, renderer: &mut tessera_render::Renderer, target: &wgpu::TextureView, size: (u32, u32), background: [f64; 3], views: &[tessera_render::View], shots: Option<&ShotUi>) {
        renderer.set_dof(self.dof_setting(shots));
        crate::performance::draw(ctx, renderer, target, size, background, views, &self.stereo);
    }

    /// The padlock that counts now: the camera looked through, else the free view's.
    pub fn is_locked(&self) -> bool {
        if self.looking.is_some() {
            self.looking_locked
        } else {
            self.locked
        }
    }

    /// The depth of field to render with: that of the camera being looked through, if it has one.
    /// The free view is always infinite (everything sharp).
    pub fn dof_setting(&self, shots: Option<&ShotUi>) -> Option<Dof> {
        let s = shots?;
        s.dof_of(s.looking?)
    }

    /// The aperture (Shift + wheel) of the camera looked through: wheel up opens it (more blur).
    /// It turns that camera's depth of field on. The free view has none: it says so.
    pub fn adjust_aperture(&mut self, shots: Option<&mut ShotUi>, lines: f32) {
        if !self.allow_move() {
            return;
        }
        self.toast_pending = true;
        self.reticle_pending = None;
        self.dial_lens = None;
        match shots.and_then(|s| s.looking.and_then(|i| s.cameras.get_mut(i))) {
            Some(c) => {
                let mut d = c.dof.unwrap_or_default();
                d.aperture = (d.aperture * 1.07f64.powf(lines as f64)).clamp(4.0, 40.0);
                c.dof = Some(d);
                self.dial_lens = None;
                self.dial_focus = Some(d.focus as f32);
                self.dial_aperture = Some(d.aperture as f32);
                self.dial_on_aperture = true;
                self.toast_text = c.name.clone();
            }
            None => {
                self.dial_focus = None;
                self.toast_text = t("view.focus_free");
            }
        }
    }

    /// Sets the focus of the camera looked through to `factor` (a fraction of the distance to its
    /// target) and turns its depth of field on; `at` is where a click put it (a ring shows there).
    /// The free view has none: it says so.
    pub fn set_focus(&mut self, shots: Option<&mut ShotUi>, factor: f32, at: Option<egui::Pos2>) {
        self.toast_pending = true;
        self.reticle_pending = at;
        self.dial_lens = None;
        match shots.and_then(|s| s.looking.and_then(|i| s.cameras.get_mut(i))) {
            Some(c) => {
                let mut d = c.dof.unwrap_or_default();
                d.focus = (factor as f64).clamp(0.15, 4.0);
                c.dof = Some(d);
                self.dial_lens = None;
                self.dial_focus = Some(d.focus as f32);
                self.dial_aperture = Some(d.aperture as f32);
                self.dial_on_aperture = false;
                self.toast_text = c.name.clone();
            }
            None => {
                self.dial_focus = None;
                self.toast_text = t("view.focus_free");
            }
        }
    }

    /// The focus on what a ray of the view hits at `distance` (Shift + click): `origin` and `dir`
    /// are the ray in the renderer's space.
    pub fn focus_on_hit(&mut self, shots: Option<&mut ShotUi>, camera: &Camera, origin: glam::Vec3, dir: glam::Vec3, distance: f32, at: Option<egui::Pos2>) {
        if !self.allow_move() {
            return;
        }
        let hit = origin + dir * distance;
        let forward = (camera.target - camera.eye()).normalize();
        let depth = (hit - camera.eye()).dot(forward);
        self.set_focus(shots, depth / camera.distance.max(1e-3), at);
    }

    /// The lens (Alt + wheel): the field of view of the shooting camera looked through, else of the
    /// view camera. `lines` is the wheel; up narrows the field (zooms the lens in).
    pub fn adjust_fov(&mut self, camera: &mut Camera, shots: Option<&mut ShotUi>, lines: f32) {
        if !self.allow_move() {
            return;
        }
        let k = 0.92f32.powf(lines);
        let fov_deg;
        if let Some(c) = shots.and_then(|s| s.looking.and_then(|i| s.cameras.get_mut(i))) {
            c.fov = (c.fov * k as f64).clamp(MIN_FOV, MAX_FOV);
            fov_deg = c.fov;
            self.toast_text = c.name.clone();
        } else {
            camera.fov = (camera.fov * k).clamp(MIN_FOV.to_radians() as f32, MAX_FOV.to_radians() as f32);
            fov_deg = camera.fov.to_degrees() as f64;
            self.toast_text = String::new();
        }
        // the zoom ring, by the pointer, like the focus dial
        self.dial_lens = Some(tessera_stage::focal_of_fov(fov_deg) as f32);
        self.dial_focus = None;
        self.toast_pending = true;
        self.reticle_pending = None;
    }

    /// Asks for `r` (what the chip and the shortcuts do).
    pub fn request(&mut self, r: Request) {
        self.request = Some(r);
    }

    /// Draws the chip at the top-left of `area` (points). `shots` is `None` where there are no shooting cameras.
    /// The square button was pressed: the mode puts a point of interest where the view looks.
    pub fn take_new_poi(&mut self) -> bool {
        std::mem::take(&mut self.new_poi)
    }

    pub fn show(&mut self, ui: &mut egui::Ui, area: egui::Rect, shots: Option<&ShotUi>) {
        // the start screen is over the whole window: nothing of the 3D view (flash, toast, thumbnail frame) is drawn above it
        if crate::start::showing() {
            return;
        }
        self.shortcuts(ui.ctx(), shots.map_or(0, |s| s.cameras.len()));
        let st = crate::dock::CardStyle::of(ui.visuals());
        let looking = self.looking.is_some();
        let label = self.label();
        let mut asked = None;
        // The flash of a refused move: the border of the 3D area and the padlock.
        let now = ui.ctx().input(|i| i.time);
        if std::mem::take(&mut self.denied) {
            self.flash_until = now + FLASH;
        }
        let flash = ((self.flash_until - now) / FLASH).clamp(0.0, 1.0) as f32;
        if flash > 0.0 {
            let warn = egui::Color32::from_rgb(0xFF, 0x5A, 0x36);
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("view_flash")));
            painter.rect_stroke(area.shrink(1.5), 0.0, egui::Stroke::new(3.0, warn.gamma_multiply(flash)), egui::StrokeKind::Inside);
            ui.ctx().request_repaint();
        }
        if std::mem::take(&mut self.toast_pending) {
            self.toast_until = now + 1.6;
            self.dial_pos = ui.ctx().input(|i| i.pointer.hover_pos()).filter(|p| area.contains(*p));
        }
        if let Some(p) = self.reticle_pending.take() {
            self.reticle = Some((p, now + 0.7));
        }
        let remaining = self.toast_until - now;
        if remaining > 0.0 {
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("view_toast")));
            let alpha = (remaining / 0.5).clamp(0.0, 1.0) as f32;
            match (self.dial_lens, self.dial_focus) {
                (Some(focal), _) => draw_lens_dial(&painter, self.dial_pos.unwrap_or_else(|| area.center()), focal, alpha, &st, &self.toast_text),
                (None, dial) => match dial {
                // the camera's focus: a discreet dial by the pointer, gone when it is left alone
                Some(focus) => draw_dial(&painter, self.dial_pos.unwrap_or_else(|| area.center()), focus, self.dial_aperture.unwrap_or(18.0), self.dial_on_aperture, alpha, &st, &self.toast_text),
                None => {
                    let pos = area.min + egui::vec2(14.0, 48.0);
                    let galley = painter.layout_no_wrap(self.toast_text.clone(), egui::FontId::proportional(12.0), st.title.gamma_multiply(alpha));
                    painter.rect_filled(egui::Rect::from_min_size(pos - egui::vec2(6.0, 3.0), galley.size() + egui::vec2(12.0, 6.0)), 6.0, st.card.gamma_multiply(0.9 * alpha));
                    painter.galley(pos, galley, st.title);
                }
                },
            }
            ui.ctx().request_repaint();
        }
        if let Some((p, until)) = self.reticle {
            let k = ((until - now) / 0.7).clamp(0.0, 1.0) as f32;
            if k > 0.0 {
                let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("view_reticle")));
                // a ring that closes on the point, leaving the point itself clear
                painter.circle_stroke(p, 10.0 + 26.0 * k * k, egui::Stroke::new(2.0, st.active.gamma_multiply(k)));
                ui.ctx().request_repaint();
            } else {
                self.reticle = None;
            }
        }
        let (locked, modified) = (self.is_locked(), self.modified);
        let looking_index = shots.and_then(|s| s.looking);
        if crate::start::showing() {
            return;
        }
        egui::Area::new(egui::Id::NULL.with("view_chip")).order(egui::Order::Middle).fixed_pos(area.min + egui::vec2(10.0, 10.0)).show(ui.ctx(), |ui| {
          ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let font = egui::FontId::proportional(13.0);
            let galley = ui.painter().layout_no_wrap(label.clone(), font.clone(), st.title);
            let size = egui::vec2(10.0 + 18.0 + 8.0 + galley.size().x + 10.0 + 10.0 + 10.0, 30.0);
            let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
            let accent = looking || self.thumb_framing;
            let color = if accent { st.active } else { st.title };
            let p = ui.painter();
            p.rect_filled(rect, 8.0, st.card);
            let stroke = if accent { egui::Stroke::new(1.5, st.active) } else if resp.hovered() { egui::Stroke::new(1.0, st.grip) } else { egui::Stroke::new(1.0, st.border) };
            p.rect_stroke(rect, 8.0, stroke, egui::StrokeKind::Inside);
            let icon = if looking { Icon::Camera } else { Icon::Model };
            draw_icon(p, egui::Rect::from_min_size(rect.min + egui::vec2(10.0, 6.0), egui::vec2(18.0, 18.0)), icon, color);
            p.galley(egui::pos2(rect.min.x + 36.0, rect.center().y - galley.size().y / 2.0), galley.clone(), color);
            let c = egui::pos2(rect.max.x - 14.0, rect.center().y - 1.0);
            p.line_segment([c + egui::vec2(-4.0, -2.0), c + egui::vec2(0.0, 2.0)], egui::Stroke::new(1.5, st.icon));
            p.line_segment([c + egui::vec2(0.0, 2.0), c + egui::vec2(4.0, -2.0)], egui::Stroke::new(1.5, st.icon));
            egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.set_width(292.0);
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                // the application's own camera, wherever it is: back from a shooting camera, or just free
                let free = !looking && self.shown.is_none();
                ui.horizontal(|ui| {
                    // the model editor has no montage: two buttons share the width
                    let w = if self.model_edit { 143.5 } else { 94.0 };
                    if tile(ui, &st, egui::vec2(w, 24.0), free, &t("view.free_short")) {
                        asked = Some(Request::FreeLook);
                        ui.close();
                    }
                    // the final edit: the cuts of the timeline choose the camera, wherever the playhead is
                    if !self.model_edit && tile(ui, &st, egui::vec2(w, 24.0), self.montage, &t("view.montage_short")) {
                        asked = Some(Request::Montage);
                        ui.close();
                    }
                    if tile(ui, &st, egui::vec2(w, 24.0), false, &format!("{}  F", t("view.reset_short"))) {
                        asked = Some(if looking { Request::FreeLook } else { Request::Reframe });
                        ui.close();
                    }
                });
                section(ui, &st, &t("view.angles"));
                for line in Angle::ALL.chunks(4) {
                    ui.horizontal(|ui| {
                        for &a in line {
                            let on = !looking && self.shown == Some(a);
                            if tile(ui, &st, egui::vec2(69.25, 24.0), on, &if a == Angle::ThreeQuarter { "3/4".to_string() } else { t(a.key()) }) {
                                asked = Some(Request::Angle(a));
                                ui.close();
                            }
                        }
                    });
                }
                if let Some(shots) = shots.filter(|_| !self.model_edit) {
                    ui.horizontal(|ui| {
                        section(ui, &st, &t("view.shots"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Label::new(egui::RichText::new(t("view.manage_short")).size(11.0).color(st.active)).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                asked = Some(Request::ManageShots);
                                ui.close();
                            }
                        });
                    });
                    egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                        for (i, c) in shots.cameras.iter().enumerate() {
                            let shortcut = if i < 9 { format!("Alt+{}", i + 1) } else { String::new() };
                            let on = shots.looking == Some(i);
                            let (clicked, rect) = row_rect(ui, &st, on, Some(Icon::Camera), &c.name, &shortcut, false);
                            // the gear: this camera's settings in the Cameras panel
                            let gear = egui::Rect::from_center_size(egui::pos2(rect.max.x - 74.0, rect.center().y), egui::vec2(22.0, 22.0));
                            let g = ui.interact(gear, egui::Id::NULL.with(("camera_gear", i)), egui::Sense::click());
                            draw_gear(ui.painter(), gear.center(), 7.0, if g.hovered() { st.active } else { st.icon });
                            if g.on_hover_text(t("view.camera_settings")).clicked() {
                                asked = Some(Request::Settings(i));
                                ui.close();
                            } else if clicked {
                                asked = Some(if on { Request::FreeLook } else { Request::Shot(i) });
                                ui.close();
                            }
                        }
                    });
                    // the compositions: several cameras in one picture, looked at like a camera
                    if !self.compositions.is_empty() {
                        section(ui, &st, &t("tab.composition"));
                        for (n, (_, name, on)) in self.compositions.iter().enumerate() {
                            let (clicked, _) = row_rect(ui, &st, *on, Some(Icon::Compose), name, "", false);
                            if clicked {
                                asked = Some(if *on { Request::FreeLook } else { Request::Composition(n) });
                                ui.close();
                            }
                        }
                    }
                    if tile(ui, &st, egui::vec2(292.0, 24.0), false, &format!("+ {}", t("view.new_shot_short"))) {
                        asked = Some(Request::NewShot);
                        ui.close();
                    }
                }
                if !self.model_edit {
                    ui.separator();
                    section(ui, &st, &t("view.thumb_section"));
                    ui.horizontal(|ui| {
                        if tile(ui, &st, egui::vec2(if self.thumb_pose { 143.5 } else { 292.0 }, 24.0), self.thumb_framing, &t("view.thumb_frame_short")) {
                            asked = Some(Request::Thumbnail);
                            ui.close();
                        }
                        if self.thumb_pose && tile(ui, &st, egui::vec2(143.5, 24.0), false, &t("view.thumb_clear_short")) {
                            asked = Some(Request::ClearThumbnail);
                            ui.close();
                        }
                    });
                }
                ui.separator();
                section(ui, &st, &t("view.stereo"));
                ui.horizontal(|ui| {
                    for m in StereoMode::ALL {
                        let key = match m {
                            StereoMode::Off => "view.stereo_off_short",
                            StereoMode::SideBySide => "view.stereo_sbs_short",
                            StereoMode::Crossed => "view.stereo_cross_short",
                            StereoMode::Anaglyph => "view.stereo_ana_short",
                        };
                        if stereo_tile(ui, &st, m, self.stereo.mode == m, &t(key)) {
                            self.stereo.mode = m;
                        }
                    }
                });
                if self.stereo.mode != StereoMode::Off {
                    ui.horizontal(|ui| {
                        ui.label(t("view.stereo_gap"));
                        crate::widgets::slider(ui, egui::Slider::new(&mut self.stereo.separation, 0.005..=0.12).logarithmic(true).custom_formatter(|v, _| format!("{:.1} %", v * 100.0)));
                    });
                }
                // in a browser there is no Settings window: the direction of the camera rotation stays here
                #[cfg(target_arch = "wasm32")]
                ui.checkbox(&mut self.invert_look, t("view.invert_look"));
            });
            // The padlock: open, the mouse moves the view (or the camera looked through); closed, nothing moves.
            let (lock_rect, lock) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
            let warn = egui::Color32::from_rgb(0xFF, 0x5A, 0x36);
            let p = ui.painter();
            let (fill, edge, glyph) = if flash > 0.0 {
                (warn.gamma_multiply(0.35 * flash + 0.1), warn, warn)
            } else if locked {
                (st.active.gamma_multiply(0.18), st.active, st.active)
            } else {
                (st.card, if lock.hovered() { st.grip } else { st.border }, st.icon)
            };
            p.rect_filled(lock_rect, 8.0, fill);
            p.rect_stroke(lock_rect, 8.0, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
            draw_padlock(p, lock_rect.center(), locked, glyph);
            if lock.on_hover_text(t(if locked { "view.unlock" } else { "view.lock" })).clicked() {
                asked = Some(Request::ToggleLock);
            }
            // A reminder that the picture is drawn lighter than it could be.
            let performance = crate::performance::current();
            if performance != crate::performance::QUALITY {
                let galley = ui.painter().layout_no_wrap(crate::performance::name(performance), egui::FontId::proportional(13.0), st.active);
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0 + galley.size().x, 30.0), egui::Sense::click());
                let p = ui.painter();
                p.rect_filled(rect, 8.0, if resp.hovered() { st.header } else { st.card });
                p.rect_stroke(rect, 8.0, egui::Stroke::new(1.0, st.active), egui::StrokeKind::Inside);
                draw_leaf(p, egui::pos2(rect.min.x + 15.0, rect.center().y), st.active);
                p.galley(egui::pos2(rect.min.x + 25.0, rect.center().y - galley.size().y / 2.0), galley, st.active);
                let resp = resp.on_hover_text(crate::i18n::ta("quality.chip_tip", &[&crate::performance::name(performance)]));
                egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(crate::performance::quick_menu);
            }
            // The settings of the camera looked through: the Cameras panel on it.
            if let Some(i) = looking_index {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
                let p = ui.painter();
                p.rect_filled(rect, 8.0, st.card);
                p.rect_stroke(rect, 8.0, egui::Stroke::new(1.0, if resp.hovered() { st.active } else { st.border }), egui::StrokeKind::Inside);
                draw_gear(p, rect.center(), 7.5, if resp.hovered() { st.active } else { st.icon });
                if resp.on_hover_text(t("view.camera_settings")).clicked() {
                    asked = Some(Request::Settings(i));
                }
            }
            // A point of interest where the view looks (only in a window that can place and pick points, as the viewer)
            if crate::pick::model_context(ui.ctx()).is_some() {
                let resp = crate::widgets::icon_toggle(ui, 30.0, false, |p, c, color| {
                    let r = 5.5;
                    p.add(egui::Shape::convex_polygon(vec![c + egui::vec2(0.0, -r), c + egui::vec2(r, 0.0), c + egui::vec2(0.0, r), c + egui::vec2(-r, 0.0)], egui::Color32::TRANSPARENT, egui::Stroke::new(1.6, color)));
                    p.circle_filled(c, 1.4, color);
                });
                let rect = resp.rect;
                ui.painter().rect_stroke(rect, 8.0, egui::Stroke::new(1.0, if resp.hovered() { st.active } else { st.border }), egui::StrokeKind::Inside);
                if resp.on_hover_text(t("view.poi_here")).clicked() {
                    asked = Some(Request::NewPoi);
                }
            }
            // The framing of the camera looked through was changed: give it back.
            if modified {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
                let p = ui.painter();
                p.rect_filled(rect, 8.0, st.card);
                p.rect_stroke(rect, 8.0, egui::Stroke::new(1.0, if resp.hovered() { st.active } else { st.border }), egui::StrokeKind::Inside);
                p.text(rect.center(), egui::Align2::CENTER_CENTER, "\u{21ba}", egui::FontId::proportional(16.0), if resp.hovered() { st.active } else { st.icon });
                if resp.on_hover_text(t("view.revert")).clicked() {
                    asked = Some(Request::Revert);
                }
            }
          });
        });
        if asked.is_some() {
            self.request = asked;
        }
        if self.thumb_framing {
            self.draw_thumbnail_frame(ui, area, &st);
        }
    }

    /// The thumbnail framing: the 3D area dimmed around the 16:9 frame, thirds, and the two buttons.
    fn draw_thumbnail_frame(&mut self, ui: &mut egui::Ui, area: egui::Rect, st: &crate::dock::CardStyle) {
        let ctx = ui.ctx().clone();
        let [fx, fy, fw, fh] = thumbnail_frame(area.width(), area.height());
        let frame = egui::Rect::from_min_size(area.min + egui::vec2(fx * area.width(), fy * area.height()), egui::vec2(fw * area.width(), fh * area.height()));
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::NULL.with("thumb_frame")));
        let dim = egui::Color32::from_black_alpha(140);
        p.rect_filled(egui::Rect::from_min_max(area.min, egui::pos2(area.max.x, frame.min.y)), 0.0, dim);
        p.rect_filled(egui::Rect::from_min_max(egui::pos2(area.min.x, frame.max.y), area.max), 0.0, dim);
        p.rect_filled(egui::Rect::from_min_max(egui::pos2(area.min.x, frame.min.y), egui::pos2(frame.min.x, frame.max.y)), 0.0, dim);
        p.rect_filled(egui::Rect::from_min_max(egui::pos2(frame.max.x, frame.min.y), egui::pos2(area.max.x, frame.max.y)), 0.0, dim);
        let guide = egui::Stroke::new(1.0, egui::Color32::from_white_alpha(90));
        for k in 1..3 {
            let f = k as f32 / 3.0;
            p.line_segment([egui::pos2(frame.min.x + frame.width() * f, frame.min.y), egui::pos2(frame.min.x + frame.width() * f, frame.max.y)], guide);
            p.line_segment([egui::pos2(frame.min.x, frame.min.y + frame.height() * f), egui::pos2(frame.max.x, frame.min.y + frame.height() * f)], guide);
        }
        p.rect_stroke(frame, 0.0, egui::Stroke::new(2.0, st.active), egui::StrokeKind::Outside);
        p.text(frame.left_bottom() + egui::vec2(2.0, 8.0), egui::Align2::LEFT_TOP, t("view.thumb_size"), egui::FontId::proportional(11.0), st.active);
        let mut done = None;
        egui::Area::new(egui::Id::NULL.with("thumb_bar")).order(egui::Order::Foreground).fixed_pos(egui::pos2(area.center().x - 150.0, area.max.y - 58.0)).show(&ctx, |ui| {
            egui::Frame::new().fill(st.card).corner_radius(10.0).inner_margin(egui::Margin::symmetric(10, 7)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(format!("{}  Esc", t("view.thumb_cancel"))).clicked() {
                        done = Some(ThumbEvent::Cancel);
                    }
                    let define = egui::Button::new(egui::RichText::new(format!("{}  \u{23CE}", t("view.thumb_define"))).strong().color(egui::Color32::from_rgb(0x17, 0x18, 0x1C))).fill(st.active);
                    if ui.add(define).clicked() {
                        done = Some(ThumbEvent::Define);
                    }
                });
            });
        });
        if !ctx.egui_wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                done = Some(ThumbEvent::Cancel);
            } else if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                done = Some(ThumbEvent::Define);
            }
        }
        if done.is_some() {
            self.thumb_event = done;
        }
    }

    /// The keys: digits for the angles (Ctrl for the opposite side), Alt+digit for the cameras, L to lock.
    fn shortcuts(&mut self, ctx: &egui::Context, cameras: usize) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        use egui::Key::*;
        let digits = [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9];
        let got = ctx.input(|i| {
            let m = i.modifiers;
            if m.alt {
                return digits.iter().position(|k| i.key_pressed(*k)).filter(|n| *n < cameras).map(Request::Shot);
            }
            if m.command || m.ctrl {
                let opposite = [(Num1, Angle::Back), (Num3, Angle::Left), (Num7, Angle::Bottom)];
                return opposite.into_iter().find(|(k, _)| i.key_pressed(*k)).map(|(_, a)| Request::Angle(a));
            }
            let plain = [(Num0, Angle::ThreeQuarter), (Num1, Angle::Front), (Num3, Angle::Right), (Num7, Angle::Top)];
            plain.into_iter().find(|(k, _)| i.key_pressed(*k)).map(|(_, a)| Request::Angle(a)).or_else(|| i.key_pressed(L).then_some(Request::ToggleLock))
        });
        if got.is_some() {
            self.request = got;
        }
    }

    /// Carries out the request and the fade on the mode's camera; `dt` in seconds. True while the
    /// fade runs (the window must keep redrawing).
    pub fn drive(&mut self, camera: &mut Camera, mut shots: Option<&mut ShotUi>, mut dock: Option<&mut Dock>, dt: f32) -> bool {
        if let Some(r) = self.request.take() {
            match r {
                Request::Look { go, point } => {
                    let p = glam::Vec3::from_array(point);
                    if go {
                        camera.target = p;
                    } else {
                        self.aim_at(camera, p);
                    }
                }
                Request::Montage => {
                    self.fade = None;
                    self.montage = !self.montage;
                    // turned off, the view goes back to the free view
                    if !self.montage {
                        if let Some(s) = shots.as_deref_mut() {
                            s.leave_in_place();
                        }
                    }
                }
                Request::Angle(a) => {
                    self.montage = false;
                    if let Some(s) = shots.as_deref_mut() {
                        s.leave_in_place();
                    }
                    self.fade = Some(Fade { from: (camera.yaw, camera.pitch), to: a.yaw_pitch(), t: 0.0 });
                }
                Request::Shot(i) => {
                    self.montage = false;
                    self.fade = None;
                    if let Some(s) = shots.as_deref_mut() {
                        s.look(Some(i));
                    }
                }
                Request::Composition(n) => {
                    self.montage = false;
                    self.fade = None;
                    if let (Some(s), Some((id, ..))) = (shots.as_deref_mut(), self.compositions.get(n)) {
                        s.look_composition(Some(id));
                    }
                }
                Request::FreeLook => {
                    self.montage = false;
                    if let Some(s) = shots.as_deref_mut() {
                        s.leave_in_place();
                    }
                }
                Request::Reframe => {
                    self.fade = None;
                    if self.allow_move() {
                        self.reframe = true;
                    }
                }
                Request::NewShot => {
                    if let Some(s) = shots.as_deref_mut() {
                        s.request_add();
                    }
                }
                Request::ManageShots => {
                    if let Some(d) = dock.as_deref_mut() {
                        d.open("cameras");
                    }
                }
                Request::ToggleLock => match shots.as_deref_mut().and_then(|s| s.looking.and_then(|i| s.cameras.get_mut(i))) {
                    Some(c) => c.locked = !c.locked,
                    None => self.locked = !self.locked,
                },
                Request::Settings(i) => {
                    if let Some(s) = shots.as_deref_mut() {
                        s.selected = Some(i);
                    }
                    if let Some(d) = dock {
                        d.open("cameras");
                    }
                }
                Request::NewPoi => self.new_poi = true,
                Request::Thumbnail => self.thumb_event = Some(ThumbEvent::Frame),
                Request::ClearThumbnail => self.thumb_event = Some(ThumbEvent::Clear),
                Request::Revert => {
                    if let (Some(s), Some((i, o))) = (shots.as_deref_mut(), &self.origin) {
                        if let Some(c) = s.cameras.get_mut(*i) {
                            c.position = o.position;
                            c.target = o.target;
                            c.fov = o.fov;
                            c.space = o.space;
                            c.dof = o.dof;
                        }
                        s.reload_view();
                    }
                }
            }
        }
        // Closed padlock: the camera looked through is read-only, the view follows it.
        // The padlock that counts: closed, the camera is read-only and the view follows it.
        let locked_now = shots.as_deref().and_then(|s| s.looking.and_then(|i| s.cameras.get(i))).map_or(self.locked, |c| c.locked);
        self.looking_locked = locked_now;
        if let Some(s) = shots.as_deref_mut() {
            s.frame_locked = locked_now;
        }
        let mut running = false;
        if let Some(f) = &mut self.fade {
            f.t += dt / FADE;
            let k = f.t.clamp(0.0, 1.0);
            let e = k * k * (3.0 - 2.0 * k);
            let turn = std::f32::consts::TAU;
            // the short way round
            let dy = (f.to.0 - f.from.0 + std::f32::consts::PI).rem_euclid(turn) - std::f32::consts::PI;
            camera.yaw = f.from.0 + dy * e;
            camera.pitch = f.from.1 + (f.to.1 - f.from.1) * e;
            if f.t >= 1.0 {
                camera.yaw = f.to.0;
                camera.pitch = f.to.1;
                self.fade = None;
            } else {
                running = true;
            }
        }
        // what the camera was when it was chosen, and whether it has changed since
        let now = shots.as_deref().and_then(|s| s.looking.and_then(|i| s.cameras.get(i).map(|c| (i, c))));
        match now {
            Some((i, c)) => {
                if self.origin.as_ref().is_none_or(|(j, _)| *j != i) {
                    self.origin = Some((i, c.clone()));
                }
                let o = &self.origin.as_ref().unwrap().1;
                let near = |a: &[f64; 3], b: &[f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
                self.modified = !(near(&c.position, &o.position) && near(&c.target, &o.target) && (c.fov - o.fov).abs() < 1e-6 && c.dof == o.dof);
            }
            None => {
                self.origin = None;
                self.modified = false;
            }
        }
        self.looking = shots.as_deref().and_then(|s| s.looking.and_then(|i| s.cameras.get(i))).map(|c| c.name.clone());
        self.shown = if running { None } else { Angle::of(camera.yaw, camera.pitch) };
        running
    }
}

/// The colour of the aperture ring (the focus uses the accent).
const APERTURE: egui::Color32 = egui::Color32::from_rgb(0x4F, 0xC3, 0xF7);

/// The dials of the lens: the focus (the accent colour, outer ring; log scale from 15 % to 400 % of
/// the distance to the target, a tick at 100 %) and the aperture (blue, inner ring, from 4 to 40).
/// Each is an arc of 270 degrees with a knob; the one being set is bright, the other dim. The
/// centre stays clear. `alpha` fades them out.
#[allow(clippy::too_many_arguments)]
fn draw_dial(p: &egui::Painter, c: egui::Pos2, focus: f32, aperture: f32, on_aperture: bool, alpha: f32, st: &crate::dock::CardStyle, label: &str) {
    let start = 135f32.to_radians();
    let sweep = 270f32.to_radians();
    let at = |t: f32, rad: f32| c + egui::vec2((start + sweep * t).cos(), (start + sweep * t).sin()) * rad;
    let arc = |from: f32, to: f32, rad: f32| -> Vec<egui::Pos2> { (0..=48).map(|k| at(from + (to - from) * k as f32 / 48.0, rad)).collect() };
    let ring = |rad: f32, t: f32, color: egui::Color32, a: f32, tick: Option<f32>| {
        p.circle_stroke(c, rad, egui::Stroke::new(7.0, st.card.gamma_multiply(0.5 * a)));
        p.add(egui::Shape::line(arc(0.0, 1.0, rad), egui::Stroke::new(3.0, st.grip.gamma_multiply(0.55 * a))));
        p.add(egui::Shape::line(arc(0.0, t, rad), egui::Stroke::new(3.5, color.gamma_multiply(a))));
        if let Some(k) = tick {
            p.line_segment([at(k, rad - 6.0), at(k, rad + 6.0)], egui::Stroke::new(1.5, st.title.gamma_multiply(0.8 * a)));
        }
        p.circle_filled(at(t, rad), 5.0, color.gamma_multiply(a));
    };
    let (lo, hi) = (0.15f32.ln(), 4.0f32.ln());
    let focus_t = |f: f32| ((f.max(0.15).ln() - lo) / (hi - lo)).clamp(0.0, 1.0);
    let aperture_t = ((aperture.max(4.0).ln() - 4f32.ln()) / (40f32.ln() - 4f32.ln())).clamp(0.0, 1.0);
    let (focus_a, aperture_a) = if on_aperture { (0.45 * alpha, alpha) } else { (alpha, 0.45 * alpha) };
    ring(58.0, focus_t(focus), st.active, focus_a, Some(focus_t(1.0)));
    ring(40.0, aperture_t, APERTURE, aperture_a, None);
    // the values below the rings, never over the point being aimed at
    let below = c + egui::vec2(0.0, 58.0 + 20.0);
    let values = format!("{:.0} %  ·  f {:.0}", focus * 100.0, aperture);
    let text = if label.is_empty() { values } else { format!("{label} · {values}") };
    let galley = p.layout_no_wrap(text, egui::FontId::monospace(12.0), st.title.gamma_multiply(alpha));
    let rect = egui::Rect::from_center_size(below, galley.size() + egui::vec2(12.0, 5.0));
    p.rect_filled(rect, 6.0, st.card.gamma_multiply(0.7 * alpha));
    p.galley(rect.center() - galley.size() / 2.0, galley, st.title);
}

/// The zoom ring: the focal length as an arc of 270 degrees (log scale, 8 to 180 mm) with a tick at
/// each usual lens, like the focus dial it sits beside. The values go below it; `alpha` fades it.
fn draw_lens_dial(p: &egui::Painter, c: egui::Pos2, focal: f32, alpha: f32, st: &crate::dock::CardStyle, label: &str) {
    let (start, sweep) = (135f32.to_radians(), 270f32.to_radians());
    let at = |t: f32, rad: f32| c + egui::vec2((start + sweep * t).cos(), (start + sweep * t).sin()) * rad;
    let (lo, hi) = (8f32.ln(), 180f32.ln());
    let t_of = |f: f32| ((f.max(8.0).ln() - lo) / (hi - lo)).clamp(0.0, 1.0);
    let rad = 58.0;
    let arc = |to: f32| -> Vec<egui::Pos2> { (0..=48).map(|k| at(to * k as f32 / 48.0, rad)).collect() };
    p.circle_stroke(c, rad, egui::Stroke::new(7.0, st.card.gamma_multiply(0.5 * alpha)));
    p.add(egui::Shape::line(arc(1.0), egui::Stroke::new(3.0, st.grip.gamma_multiply(0.55 * alpha))));
    for f in tessera_stage::FOCAL_PRESETS {
        p.line_segment([at(t_of(f as f32), rad - 5.0), at(t_of(f as f32), rad + 5.0)], egui::Stroke::new(1.2, st.title.gamma_multiply(0.6 * alpha)));
    }
    let t = t_of(focal);
    p.add(egui::Shape::line(arc(t), egui::Stroke::new(3.5, st.active.gamma_multiply(alpha))));
    p.circle_filled(at(t, rad), 5.0, st.active.gamma_multiply(alpha));
    let fov = tessera_stage::fov_of_focal(focal as f64);
    let values = format!("{focal:.0} mm  ·  {fov:.0}°");
    let text = if label.is_empty() { values } else { format!("{label} · {values}") };
    let galley = p.layout_no_wrap(text, egui::FontId::monospace(12.0), st.title.gamma_multiply(alpha));
    let rect = egui::Rect::from_center_size(c + egui::vec2(0.0, rad + 20.0), galley.size() + egui::vec2(12.0, 5.0));
    p.rect_filled(rect, 6.0, st.card.gamma_multiply(0.7 * alpha));
    p.galley(rect.center() - galley.size() / 2.0, galley, st.title);
}

use crate::widgets::padlock as draw_padlock;

/// A leaf, centred on `c`.
fn draw_leaf(p: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
    let at = |x: f32, y: f32| c + egui::vec2(x, y);
    let outline = vec![at(-5.0, 5.0), at(-5.0, 0.0), at(-3.0, -3.5), at(1.0, -5.0), at(6.0, -5.0), at(5.5, 0.0), at(3.5, 3.5), at(0.0, 5.0)];
    p.add(egui::Shape::closed_line(outline, egui::Stroke::new(1.4, color)));
    p.line_segment([at(-5.0, 5.0), at(1.5, -1.5)], egui::Stroke::new(1.2, color));
}

/// A button of the View menu, `on` filled with the accent.
fn tile(ui: &mut egui::Ui, st: &crate::dock::CardStyle, size: egui::Vec2, on: bool, text: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 5.0, if on { st.active } else { st.header });
    if resp.hovered() && !on {
        p.rect_stroke(rect, 5.0, egui::Stroke::new(1.0, st.grip), egui::StrokeKind::Inside);
    }
    let color = if on { egui::Color32::from_rgb(0x1A, 0x1A, 0x1F) } else { st.title };
    p.text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(11.5), color);
    resp.clicked()
}

/// A way of showing the two eyes: its drawing over its name.
fn stereo_tile(ui: &mut egui::Ui, st: &crate::dock::CardStyle, mode: StereoMode, on: bool, text: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(69.25, 46.0), egui::Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 6.0, if on { st.active.gamma_multiply(0.18) } else { st.header });
    let edge = if on { st.active } else if resp.hovered() { st.grip } else { st.border };
    p.rect_stroke(rect, 6.0, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    let c = egui::pos2(rect.center().x, rect.top() + 16.0);
    let line = egui::Stroke::new(1.3, st.icon);
    let screen = |dx: f32, w: f32| egui::Rect::from_center_size(c + egui::vec2(dx, 0.0), egui::vec2(w, 15.0));
    match mode {
        StereoMode::Off => {
            p.rect_stroke(screen(0.0, 20.0), 2.0, line, egui::StrokeKind::Inside);
        }
        StereoMode::Anaglyph => {
            p.circle_filled(c - egui::vec2(5.0, 0.0), 7.5, egui::Color32::from_rgb(0xD9, 0x48, 0x3B));
            p.circle_filled(c + egui::vec2(5.0, 0.0), 7.5, egui::Color32::from_rgb(0x35, 0xB8, 0xC9).gamma_multiply(0.8));
        }
        _ => {
            p.rect_stroke(screen(-11.0, 18.0), 2.0, line, egui::StrokeKind::Inside);
            p.rect_stroke(screen(11.0, 18.0), 2.0, line, egui::StrokeKind::Inside);
            if mode == StereoMode::Crossed {
                let cross = egui::Stroke::new(1.2, st.active);
                p.line_segment([c + egui::vec2(-11.0, -4.0), c + egui::vec2(11.0, 4.0)], cross);
                p.line_segment([c + egui::vec2(11.0, -4.0), c + egui::vec2(-11.0, 4.0)], cross);
            }
        }
    }
    p.text(egui::pos2(rect.center().x, rect.bottom() - 9.0), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(9.5), st.title);
    resp.clicked()
}


fn section(ui: &mut egui::Ui, st: &crate::dock::CardStyle, text: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(text.to_uppercase()).size(10.0).strong().color(st.grip));
}

/// A gear (settings), centred on `c`.
fn draw_gear(p: &egui::Painter, c: egui::Pos2, r: f32, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.5, color);
    for k in 0..8 {
        let a = std::f32::consts::TAU * k as f32 / 8.0;
        let d = egui::vec2(a.cos(), a.sin());
        p.line_segment([c + d * (r * 0.75), c + d * (r * 1.2)], egui::Stroke::new(2.4, color));
    }
    p.circle_stroke(c, r * 0.8, stroke);
    p.circle_stroke(c, r * 0.3, egui::Stroke::new(1.2, color));
}


/// [`row`], with the rectangle it took (to put something on it).
fn row_rect(ui: &mut egui::Ui, st: &crate::dock::CardStyle, on: bool, icon: Option<Icon>, text: &str, shortcut: &str, radio: bool) -> (bool, egui::Rect) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(250.0), 26.0), egui::Sense::click());
    let p = ui.painter();
    if on {
        p.rect_filled(rect, 6.0, st.active.gamma_multiply(0.18));
        p.rect_stroke(rect, 6.0, egui::Stroke::new(1.0, st.active), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(rect, 6.0, st.header);
    }
    let mut x = rect.min.x + 10.0;
    if radio {
        let c = egui::pos2(x + 7.0, rect.center().y);
        p.circle_stroke(c, 6.5, egui::Stroke::new(1.5, if on { st.active } else { st.grip }));
        if on {
            p.circle_filled(c, 3.5, st.active);
        }
        x += 22.0;
    }
    if let Some(i) = icon {
        draw_icon(p, egui::Rect::from_min_size(egui::pos2(x, rect.center().y - 9.0), egui::vec2(18.0, 18.0)), i, st.icon);
        x += 26.0;
    }
    let font = egui::FontId::proportional(13.0);
    p.text(egui::pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, text, font.clone(), if on { st.active } else { st.title });
    if !shortcut.is_empty() {
        p.text(egui::pos2(rect.max.x - 10.0, rect.center().y), egui::Align2::RIGHT_CENTER, shortcut, egui::FontId::proportional(12.0), st.grip);
    }
    (resp.clicked(), rect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn a_camera_is_recognised_at_the_angles_and_free_elsewhere() {
        for a in Angle::ALL {
            let (y, p) = a.yaw_pitch();
            assert_eq!(Angle::of(y, p), Some(a));
        }
        assert_eq!(Angle::of(0.6 + std::f32::consts::TAU, 0.45), Some(Angle::ThreeQuarter));
        assert_eq!(Angle::of(1.0, 0.45), None);
        assert_eq!(Angle::of(2.0, 89f32.to_radians()), Some(Angle::Top), "the poles ignore the yaw");
        // the default fit of a camera is the 3/4 view
        let c = Camera::fit(Vec3::ZERO, 10.0);
        assert_eq!(Angle::of(c.yaw, c.pitch), Some(Angle::ThreeQuarter));
    }

    #[test]
    fn an_angle_request_fades_to_the_angle_the_short_way_round() {
        let mut v = ViewMenu::default();
        let (mut shots, mut dock) = (ShotUi::default(), Dock::default());
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        cam.yaw = 3.0; // just short of the back (π)
        v.request(Request::Angle(Angle::Back));
        assert!(v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.05), "the fade runs");
        assert!(cam.yaw > 3.0 && cam.yaw < std::f32::consts::PI + 0.1, "it turns toward π, not the long way: {}", cam.yaw);
        assert_eq!(v.label(), t("view.free"), "while it moves the view is free");
        assert!(!v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.3));
        assert_eq!((cam.yaw, cam.pitch), Angle::Back.yaw_pitch());
        assert_eq!(v.label(), ta("view.chip", &[&t("view.a.back")]));
    }

    #[test]
    fn looking_through_a_camera_and_the_lock_show_in_the_chip() {
        let mut v = ViewMenu::default();
        let (mut shots, mut dock) = (ShotUi::default(), Dock::default());
        shots.cameras.push(tessera_stage::ShotCamera::new("c1", "Plan large"));
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        v.request(Request::Shot(0));
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert_eq!(shots.looking, Some(0));
        assert_eq!(v.label(), "Plan large");
        v.request(Request::FreeLook);
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        v.request(Request::ToggleLock);
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(shots.looking.is_none() && v.locked);
        assert_eq!(v.label(), t("view.locked"));
    }

    #[test]
    fn shift_wheel_changes_the_lens_of_the_camera_looked_through_or_of_the_view() {
        let mut v = ViewMenu::default();
        let (mut shots, mut dock) = (ShotUi::default(), Dock::default());
        shots.cameras.push(tessera_stage::ShotCamera::new("c1", "Cam 1"));
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        let view_fov = cam.fov;
        let shot_fov = shots.cameras[0].fov;
        v.adjust_fov(&mut cam, Some(&mut shots), 2.0);
        assert!(cam.fov < view_fov, "the view's lens narrows");
        assert_eq!(shots.cameras[0].fov, shot_fov, "the camera is not looked through: untouched");
        let view_fov = cam.fov;
        v.request(Request::Shot(0));
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        v.adjust_fov(&mut cam, Some(&mut shots), -3.0);
        assert!(shots.cameras[0].fov > shot_fov, "looking through it: its lens widens");
        assert_eq!(cam.fov, view_fov);
        shots.cameras[0].locked = true;
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        let now = shots.cameras[0].fov;
        v.adjust_fov(&mut cam, Some(&mut shots), 5.0);
        assert_eq!(shots.cameras[0].fov, now, "a locked camera keeps its lens");
        shots.cameras[0].locked = false;
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        for _ in 0..80 {
            v.adjust_fov(&mut cam, Some(&mut shots), 5.0);
        }
        assert!(shots.cameras[0].fov >= MIN_FOV);
    }

    #[test]
    fn a_locked_pan_picks_an_axis_after_a_few_pixels_and_keeps_it_until_the_drag_ends() {
        let mut v = ViewMenu::default();
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        let start = cam.target;
        // under the threshold nothing moves
        v.pan_locked(&mut cam, 2.0, 1.0, 600.0);
        assert_eq!(cam.target, start);
        // mostly sideways: level, whatever the hand does next
        v.pan_locked(&mut cam, 10.0, 2.0, 600.0);
        v.pan_locked(&mut cam, 0.0, 40.0, 600.0);
        assert!((cam.target.y - start.y).abs() < 1e-4, "the pan stayed level: {:?}", cam.target - start);
        assert!((cam.target - start).length() > 1e-3);
        // a new drag chooses again
        v.end_drag();
        let mid = cam.target;
        v.pan_locked(&mut cam, 1.0, 12.0, 600.0);
        assert!((cam.target.y - mid.y).abs() > 1e-4, "the next drag went the other way");
    }

    #[test]
    fn the_wheel_flies_with_the_aim_and_cmd_zooms_toward_it_in_the_free_view() {
        let mut v = ViewMenu::default();
        v.fly_by_default = true;
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        let (eye, target, distance) = (cam.eye(), cam.target, cam.distance);
        v.wheel(&mut cam, None, false, false, false, 3.0);
        assert_eq!(cam.distance, distance, "the aim stays as far");
        assert!((cam.eye() - eye).length() > 1.0 && (cam.target - target).length() > 1.0, "the eye and the aim went forward together");
        let aim = cam.target;
        let far = cam.eye();
        v.wheel(&mut cam, None, false, false, true, 3.0);
        assert_eq!(cam.target, aim, "Cmd: the aim stays");
        assert!(cam.distance < distance && (cam.eye() - far).length() > 1.0, "the eye came nearer to it");
        // elsewhere the two are the other way round
        let mut v = ViewMenu::default();
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        let target = cam.target;
        v.wheel(&mut cam, None, false, false, false, 3.0);
        assert_eq!(cam.target, target, "the aim stays");
    }

    #[test]
    fn a_locked_view_refuses_to_aim() {
        let mut v = ViewMenu::default();
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        let before = cam.target;
        v.locked = true;
        v.aim_at(&mut cam, Vec3::new(5.0, 0.0, 0.0));
        assert_eq!(cam.target, before);
        v.locked = false;
        v.aim_at(&mut cam, Vec3::new(5.0, 0.0, 0.0));
        assert_eq!(cam.target, Vec3::new(5.0, 0.0, 0.0));
    }

    #[test]
    fn the_lens_wheel_shows_the_zoom_ring_in_millimetres() {
        let mut v = ViewMenu::default();
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        v.adjust_fov(&mut cam, None, 1.0);
        let focal = v.dial_lens.expect("the zoom ring shows");
        assert!((focal as f64 - tessera_stage::focal_of_fov(cam.fov.to_degrees() as f64)).abs() < 0.01);
        // the focus dial takes the place again
        v.set_focus(None, 1.0, None);
        assert!(v.dial_lens.is_none());
    }

    #[test]
    fn each_camera_has_its_own_padlock_and_the_free_view_another() {
        let mut v = ViewMenu::default();
        let (mut shots, mut dock) = (ShotUi::default(), Dock::default());
        shots.cameras.push(tessera_stage::ShotCamera::new("c1", "Cam 1"));
        shots.cameras.push(tessera_stage::ShotCamera::new("c2", "Cam 2"));
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        v.request(Request::Shot(0));
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(!shots.frame_locked && v.allow_move(), "open by default: the mouse reframes the camera");
        v.request(Request::ToggleLock);
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(shots.cameras[0].locked && !v.locked, "the padlock is the camera's, not the view's");
        assert!(shots.frame_locked, "closed: the camera drives the view");
        assert!(!v.allow_move() && v.denied, "a refused move is noted for the flash");
        // camera 2 is its own
        v.request(Request::Shot(1));
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(!shots.cameras[1].locked && v.allow_move() && !shots.frame_locked);
        // and the free view is another again
        v.request(Request::FreeLook);
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(v.allow_move(), "camera 1 is locked, the free view is not");
        v.request(Request::ToggleLock);
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(v.locked && !shots.cameras[1].locked && !v.allow_move());
        // back on camera 1: still locked
        v.request(Request::Shot(0));
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(!v.allow_move());
        v.request(Request::ToggleLock);
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(!shots.cameras[0].locked && v.allow_move() && !shots.frame_locked);
    }

    #[test]
    fn the_gear_selects_the_camera_and_opens_its_panel() {
        let mut v = ViewMenu::default();
        let mut dock = crate::dock::viewer_factory();
        let mut shots = ShotUi::default();
        shots.cameras.push(tessera_stage::ShotCamera::new("c1", "Cam 1"));
        shots.cameras.push(tessera_stage::ShotCamera::new("c2", "Cam 2"));
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        v.request(Request::Settings(1));
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert_eq!(shots.selected, Some(1));
        assert!(shots.looking.is_none(), "it opens the settings without looking through the camera");
        assert!(dock.items.iter().any(|i| i.id == "cameras" && i.open));
    }

    #[test]
    fn a_changed_camera_can_be_given_back_its_first_framing() {
        let mut v = ViewMenu::default();
        let (mut shots, mut dock) = (ShotUi::default(), Dock::default());
        shots.cameras.push(tessera_stage::ShotCamera::new("c1", "Cam 1"));
        let first = shots.cameras[0].clone();
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        v.request(Request::Shot(0));
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(!v.modified);
        shots.cameras[0].position[0] += 50.0;
        shots.cameras[0].fov = 20.0;
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(v.modified, "the chip offers the undo");
        v.request(Request::Revert);
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert_eq!((shots.cameras[0].position, shots.cameras[0].fov), (first.position, first.fov));
        assert!(!v.modified);
        // another camera has its own starting point
        shots.cameras.push(tessera_stage::ShotCamera::new("c2", "Cam 2"));
        v.request(Request::Shot(1));
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(!v.modified);
    }

    #[test]
    fn depth_of_field_belongs_to_the_camera_and_the_free_view_is_infinite() {
        let mut v = ViewMenu::default();
        let (mut shots, mut dock) = (ShotUi::default(), Dock::default());
        shots.cameras.push(tessera_stage::ShotCamera::new("c1", "Cam 1"));
        shots.cameras.push(tessera_stage::ShotCamera::new("c2", "Cam 2"));
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        assert!(v.dof_setting(Some(&shots)).is_none(), "the free view: infinite depth");
        v.adjust_aperture(Some(&mut shots), 2.0);
        assert!(shots.cameras.iter().all(|c| c.dof.is_none()), "nothing is looked through: nothing changes");
        assert!(v.dof_setting(Some(&shots)).is_none());
        v.request(Request::Shot(0));
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(v.dof_setting(Some(&shots)).is_none(), "a camera starts infinite");
        v.adjust_aperture(Some(&mut shots), 3.0);
        let wide = shots.cameras[0].dof.expect("turned on for that camera").aperture;
        assert!(wide > tessera_stage::CameraDof::default().aperture, "wheel up opens the aperture");
        assert!(shots.cameras[1].dof.is_none(), "the other camera keeps its own setting");
        assert!(v.dof_setting(Some(&shots)).is_some());
        v.request(Request::Shot(1));
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(v.dof_setting(Some(&shots)).is_none(), "camera 2 is infinite");
        v.request(Request::FreeLook);
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(v.dof_setting(Some(&shots)).is_none(), "back to the free view: infinite again");
        v.request(Request::Shot(0));
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        let at_choice = shots.cameras[0].dof;
        assert!(at_choice.is_some());
        shots.cameras[0].dof = None; // the Cameras panel changes it
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(v.modified, "changing the depth of field counts as changing the camera");
        v.request(Request::Revert);
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(shots.cameras[0].dof == at_choice && !v.modified, "the undo gives back the depth of field it had when the camera was chosen");
        v.request(Request::ToggleLock);
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        assert!(shots.cameras[0].locked);
        let before = shots.cameras[0].dof;
        v.adjust_aperture(Some(&mut shots), -3.0);
        assert_eq!(shots.cameras[0].dof, before, "a locked camera keeps its aperture");
    }

    #[test]
    fn the_wheel_sets_the_aperture_within_its_range() {
        let mut v = ViewMenu::default();
        let (mut shots, mut dock) = (ShotUi::default(), Dock::default());
        shots.cameras.push(tessera_stage::ShotCamera::new("c1", "Cam 1"));
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        v.request(Request::Shot(0));
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        for _ in 0..200 {
            v.adjust_aperture(Some(&mut shots), 5.0);
        }
        assert_eq!(shots.cameras[0].dof.unwrap().aperture, 40.0);
        for _ in 0..200 {
            v.adjust_aperture(Some(&mut shots), -5.0);
        }
        assert_eq!(shots.cameras[0].dof.unwrap().aperture, 4.0);
        assert!(v.dial_on_aperture, "the dial shows the aperture as being set");
        v.set_focus(Some(&mut shots), 0.5, None);
        assert!(!v.dial_on_aperture, "then the focus");
        assert_eq!(shots.cameras[0].dof.unwrap().aperture, 4.0, "the focus leaves the aperture alone");
    }

    #[test]
    fn a_click_focuses_on_the_depth_of_what_it_hits() {
        let mut v = ViewMenu::default();
        let mut shots = ShotUi::default();
        shots.cameras.push(tessera_stage::ShotCamera::new("c1", "Cam 1"));
        let mut dock = Dock::default();
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        v.request(Request::Shot(0));
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        // a ray along the view axis that hits something half way between the eye and the target
        let fwd = (cam.target - cam.eye()).normalize();
        v.focus_on_hit(Some(&mut shots), &cam, cam.eye(), fwd, cam.distance * 0.5, None);
        let f = shots.cameras[0].dof.expect("turned on").focus;
        assert!((f - 0.5).abs() < 1e-3, "{f}");
        // a ray off the axis: the depth is measured along the view, not along the ray
        let off = (fwd + cam.right() * 0.3).normalize();
        v.focus_on_hit(Some(&mut shots), &cam, cam.eye(), off, cam.distance * 0.5, None);
        assert!(shots.cameras[0].dof.unwrap().focus > 0.45 && shots.cameras[0].dof.unwrap().focus < 0.5);
        // free view: nothing changes
        v.request(Request::FreeLook);
        v.drive(&mut cam, Some(&mut shots), Some(&mut dock), 0.016);
        let before = shots.cameras[0].dof;
        v.focus_on_hit(Some(&mut shots), &cam, cam.eye(), fwd, cam.distance * 2.0, None);
        assert_eq!(shots.cameras[0].dof, before);
    }

    #[test]
    fn the_chip_lays_out_and_opens() {
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0))), ..Default::default() };
        let mut v = ViewMenu::default();
        let shots = ShotUi::default();
        for _ in 0..2 {
            let mut out = ctx.run_ui(input.clone(), |ui| v.show(ui, ui.max_rect(), Some(&shots)));
            out.textures_delta.clear();
        }
    }
}
