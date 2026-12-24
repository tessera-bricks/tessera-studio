//! The splash screen: a technical drawing of the logo, the version, and the steps of the start. The bar
//! counts the steps that are finished, not the time; the host keeps the screen at least [`MINIMUM`].

use crate::brandart::{self, Iso};
use crate::i18n::{t, ta};
use crate::theme::INTER_BOLD_FAMILY;
use crate::tokens::{text, ACCENT};
use egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::time::{Duration, Instant};

/// The size the screen is drawn for (points); the window opens at this size.
pub const DESIGN: Vec2 = Vec2::new(880.0, 520.0);
/// The splash stays at least this long, whatever the speed of the start (the studio does not flash by when everything is ready at once).
pub const MINIMUM: Duration = Duration::from_millis(2000);
/// The search for an update is given up after this long: it goes on in the background.
pub const UPDATE_PATIENCE: Duration = Duration::from_millis(1000);

const BACKGROUND: Color32 = Color32::from_rgb(0x10, 0x14, 0x1C);
const INK: Color32 = Color32::from_rgb(0x8F, 0xB0, 0xFF);
/// What each step weighs in the bar, in the order of [`Splash::steps`].
const WEIGHTS: [f32; 4] = [0.10, 0.40, 0.40, 0.10];
/// The colour of each step: the four bricks of the logo.
const COLOURS: [Color32; 4] = [brandart::VIOLET, brandart::BLUE, brandart::ORANGE, brandart::GREEN];
/// The editions of the program, written in the title block.
const EDITION: &str = "2026";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Todo,
    Now,
    Done,
}

pub struct Step {
    pub state: State,
    pub detail: String,
}

/// The four steps, in order: updates, the LDraw library, the model, the window.
pub struct Splash {
    pub steps: [Step; 4],
    model: String,
    library: Option<String>,
    started: Instant,
    /// The bar as drawn: it runs after what is done.
    shown: f32,
    /// How far the step in progress is, 0 to 1 (said by the host).
    pub now_share: f32,
}

impl Splash {
    pub fn new(model: &str, library: Option<String>) -> Splash {
        let step = |state, detail: String| Step { state, detail };
        let model_detail = if model.is_empty() { t("splash.detail.new_model") } else { model.to_string() };
        Splash {
            steps: [step(State::Now, t("splash.detail.checking")), step(State::Todo, library.as_ref().map_or_else(|| t("splash.detail.library_found"), |v| ta("splash.detail.library", &[v]))), step(State::Todo, model_detail), step(State::Todo, t("splash.detail.window"))],
            model: if model.is_empty() { t("splash.detail.new_model") } else { model.to_string() },
            library,
            started: Instant::now(),
            shown: 0.0,
            now_share: 0.0,
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// Step `i` is done (with what to say of it); the next one begins.
    pub fn finish(&mut self, i: usize, detail: Option<String>) {
        self.steps[i].state = State::Done;
        if let Some(d) = detail {
            self.steps[i].detail = d;
        }
        self.now_share = 0.0;
        if let Some(next) = self.steps.get_mut(i + 1) {
            next.state = State::Now;
        }
    }

    pub fn all_done(&self) -> bool {
        self.steps.iter().all(|s| s.state == State::Done)
    }

    /// The share of the work done, 0 to 1.
    pub fn percent(&self) -> f32 {
        self.steps.iter().zip(WEIGHTS).map(|(s, w)| match s.state {
            State::Done => w,
            State::Now => w * self.now_share,
            State::Todo => 0.0,
        }).sum()
    }

    /// What is going on, for the line under the bar.
    pub fn doing(&self) -> String {
        match self.steps.iter().position(|s| s.state == State::Now) {
            Some(0) => t("splash.doing.updates"),
            Some(1) => t("splash.doing.library"),
            Some(2) => ta("splash.doing.model", &[&self.model]),
            Some(_) => t("splash.doing.prepare"),
            None => t("splash.doing.ready"),
        }
    }

    /// Draws the screen over `rect` (the window). Returns true while the bar is still moving.
    pub fn draw(&mut self, ctx: &egui::Context, rect: Rect) -> bool {
        let target = self.percent();
        let moving = (target - self.shown).abs() > 0.002;
        self.shown += (target - self.shown) * 0.25;
        if !moving {
            self.shown = target;
        }
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::NULL.with("splash")));
        let origin = rect.center() - DESIGN / 2.0;
        let at = |x: f32, y: f32| origin + Vec2::new(x, y);
        paper(&painter, rect, origin, self.library.as_deref().unwrap_or("-"));
        self.steps_and_bar(&painter, origin);
        painter.text(at(48.0, DESIGN.y - 44.0), Align2::LEFT_CENTER, t("splash.legal1"), FontId::proportional(10.0), text::DIM);
        painter.text(at(48.0, DESIGN.y - 28.0), Align2::LEFT_CENTER, t("splash.legal2"), FontId::proportional(10.0), text::DIM);
        moving
    }

    fn steps_and_bar(&self, painter: &Painter, origin: Pos2) {
        let at = |x: f32, y: f32| origin + Vec2::new(x, y);
        let (x0, width) = (48.0, DESIGN.x - 96.0);
        let names = ["splash.step.updates", "splash.step.library", "splash.step.model", "splash.step.prepare"];
        for (i, step) in self.steps.iter().enumerate() {
            let x = x0 + i as f32 * width / 4.0;
            let c = at(x + 8.0, DESIGN.y - 172.0 + 8.0);
            let colour = COLOURS[i];
            match step.state {
                State::Done => {
                    painter.circle_filled(c, 8.0, colour);
                    let tick = Stroke::new(1.8, BACKGROUND);
                    painter.line_segment([c + Vec2::new(-4.0, 0.0), c + Vec2::new(-1.0, 3.0)], tick);
                    painter.line_segment([c + Vec2::new(-1.0, 3.0), c + Vec2::new(4.0, -3.0)], tick);
                }
                State::Now => {
                    painter.circle_stroke(c, 8.0, Stroke::new(1.8, colour));
                    painter.circle_filled(c, 3.2, colour);
                }
                State::Todo => {
                    painter.circle_stroke(c, 8.0, Stroke::new(1.4, Color32::from_rgb(0x45, 0x48, 0x54)));
                }
            }
            let name_colour = if step.state == State::Todo { text::DIM } else { text::MAIN };
            painter.text(at(x + 24.0, DESIGN.y - 172.0 + 8.0), Align2::LEFT_CENTER, t(names[i]), FontId::proportional(12.5), name_colour);
            painter.text(at(x + 24.0, DESIGN.y - 172.0 + 25.0), Align2::LEFT_CENTER, &step.detail, FontId::proportional(10.5), text::DIM);
        }
        // one bar of four segments, as wide as the weight of their step, each of the colour of its brick
        let by = DESIGN.y - 122.0;
        let gap = 4.0;
        let usable = width - gap * 3.0;
        let mut x = x0;
        for (i, step) in self.steps.iter().enumerate() {
            let w = usable * WEIGHTS[i];
            let track = Rect::from_min_size(at(x, by), Vec2::new(w, 6.0));
            painter.rect_filled(track, 3.0, Color32::from_rgb(0x2A, 0x2C, 0x33));
            let share = match step.state {
                State::Done => 1.0,
                State::Now => self.now_share,
                State::Todo => 0.0,
            };
            if share > 0.0 {
                painter.rect_filled(Rect::from_min_size(track.min, Vec2::new((w * share).max(6.0), 6.0)), 3.0, COLOURS[i]);
            }
            x += w + gap;
        }
        painter.text(at(x0, by + 24.0), Align2::LEFT_CENTER, self.doing(), FontId::proportional(12.0), text::SECONDARY);
        painter.text(at(x0 + width, by + 24.0), Align2::RIGHT_CENTER, format!("{} %", (self.shown * 100.0).round()), FontId::proportional(12.0), text::SECONDARY);
    }
}

fn faint(c: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (alpha * 255.0) as u8)
}

/// What the splash screen and the About window share: the paper, the marks, the logo, the name and the title block.
fn paper(painter: &Painter, rect: Rect, origin: Pos2, library: &str) {
    let at = |x: f32, y: f32| origin + Vec2::new(x, y);
        painter.rect_filled(rect, 0.0, BACKGROUND);
        plan_grid(painter, rect, origin);
        // the marks of the corners of a drawing
        for (x, y) in [(26.0, 26.0), (DESIGN.x - 26.0, 26.0), (26.0, DESIGN.y - 26.0), (DESIGN.x - 26.0, DESIGN.y - 26.0)] {
            let c = at(x, y);
            let line = Stroke::new(1.0, faint(INK, 0.45));
            painter.line_segment([c - Vec2::new(11.0, 0.0), c + Vec2::new(11.0, 0.0)], line);
            painter.line_segment([c - Vec2::new(0.0, 11.0), c + Vec2::new(0.0, 11.0)], line);
            painter.circle_stroke(c, 5.5, line);
        }
        // the logo on its dotted footprint, with its dimension
        let iso = Iso { origin: at(120.0, 205.0), u: 44.0 };
        let foot = [iso.at(0.0, 0.0, 0.0), iso.at(4.0, 0.0, 0.0), iso.at(4.0, 0.0, 1.0), iso.at(0.0, 0.0, 1.0)];
        for i in 0..4 {
            painter.extend(Shape::dashed_line(&[foot[i], foot[(i + 1) % 4]], Stroke::new(1.1, faint(INK, 0.4)), 4.0, 3.0));
        }
        brandart::wall(painter, &iso);
        let (a, b) = (iso.at(0.0, -0.3, 1.0), iso.at(4.0, -0.3, 1.0));
        painter.line_segment([a, b], Stroke::new(1.2, faint(INK, 0.6)));
        painter.text(a.lerp(b, 0.5) + Vec2::new(0.0, 24.0), Align2::CENTER_CENTER, "80 LDU", FontId::monospace(10.5), faint(INK, 0.8));
        // the name, and the title block of a drawing: version, library, edition
        let bold = FontId::new(54.0, FontFamily::Name(INTER_BOLD_FAMILY.into()));
        painter.text(at(400.0, 150.0), Align2::LEFT_BOTTOM, "Tessera", bold, Color32::from_rgb(0xF2, 0xF3, 0xF7));
        painter.text(at(400.0, 186.0), Align2::LEFT_BOTTOM, t("help.tagline"), FontId::proportional(15.0), text::SECONDARY);
        title_block(painter, at(400.0, 204.0), library);
}

/// The About window: the splash screen's picture, with the credits where the steps were.
pub fn about(ctx: &egui::Context, open: &mut bool) {
    let screen = ctx.content_rect();
    let origin = screen.center() - DESIGN / 2.0;
    let card = Rect::from_min_size(origin, DESIGN);
    // One layer holds the dimming and the card: two would be ordered by whichever was touched last, and the dimming
    // could end over the card. A click out of the card, or Escape, closes it.
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        *open = false;
    }
    egui::Area::new(egui::Id::NULL.with("about")).order(egui::Order::Tooltip).fixed_pos(screen.min).show(ctx, |ui| {
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(150));
        let outside = ui.interact(screen, egui::Id::NULL.with("about-veil"), egui::Sense::click());
        if outside.clicked() && !outside.interact_pointer_pos().is_some_and(|p| card.contains(p)) {
            *open = false;
        }
        let painter = ui.painter().with_clip_rect(card);
        painter.rect_filled(card, 10.0, BACKGROUND);
        paper(&painter, card, origin, &library_version());
        let at = |x: f32, y: f32| origin + Vec2::new(x, y);
        painter.text(at(48.0, DESIGN.y - 170.0), Align2::LEFT_CENTER, t("help.credits"), FontId::proportional(12.5), text::MAIN);
        let lines = [t("help.about_text"), t("help.credit_ldraw"), t("help.credit_effectcraft")];
        let mut y = DESIGN.y - 150.0;
        for line in &lines {
            let galley = painter.layout(line.clone(), FontId::proportional(11.0), text::SECONDARY, DESIGN.x - 96.0);
            let height = galley.size().y;
            painter.galley(at(48.0, y), galley, text::SECONDARY);
            y += height + 5.0;
        }
        let links = Rect::from_min_size(at(48.0, y + 2.0), Vec2::new(DESIGN.x - 96.0, 20.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(links), |ui| {
            ui.horizontal(|ui| {
                ui.hyperlink_to("library.ldraw.org", "https://library.ldraw.org/");
                ui.hyperlink_to("CC BY 2.0", "https://creativecommons.org/licenses/by/2.0/");
                ui.hyperlink_to("effectcraft", "https://github.com/storytold/effectcraft");
            });
        });
        painter.text(at(48.0, DESIGN.y - 44.0), Align2::LEFT_CENTER, t("help.lego_disclaimer"), FontId::proportional(10.0), text::DIM);
        painter.text(at(48.0, DESIGN.y - 28.0), Align2::LEFT_CENTER, t("splash.legal2"), FontId::proportional(10.0), text::DIM);
        // a close mark in the corner of the drawing
        let close = Rect::from_center_size(at(DESIGN.x - 26.0, 26.0), Vec2::splat(26.0));
        let hit = ui.interact(close, egui::Id::NULL.with("about-close"), egui::Sense::click());
        let line = Stroke::new(1.6, if hit.hovered() { text::MAIN } else { text::DIM });
        let c = close.center();
        painter.line_segment([c - Vec2::splat(5.0), c + Vec2::splat(5.0)], line);
        painter.line_segment([c + Vec2::new(-5.0, 5.0), c + Vec2::new(5.0, -5.0)], line);
        if hit.clicked() {
            *open = false;
        }
    });
}

/// The version of the LDraw library the title block writes (a dash when it is not known yet).
fn library_version() -> String {
    crate::start::LDRAW_VERSION.lock().ok().and_then(|v| v.clone()).unwrap_or_else(|| "-".into())
}

/// The blueprint paper: a grid every 20 points, heavier every 100, fading towards the edges.
fn plan_grid(painter: &Painter, rect: Rect, origin: Pos2) {
    let centre = origin + Vec2::new(DESIGN.x / 2.0, DESIGN.y * 0.42);
    let fade = |p: Pos2| {
        let d = (((p.x - centre.x) / (DESIGN.x * 0.75)).powi(2) + ((p.y - centre.y) / (DESIGN.y * 0.95)).powi(2)).sqrt();
        (1.0 - d).max(0.12).powf(1.2)
    };
    let line = |a: Pos2, b: Pos2, major: bool| {
        let alpha = (if major { 0.11 } else { 0.045 }) * fade(a.lerp(b, 0.5));
        painter.line_segment([a, b], Stroke::new(1.0, faint(INK, alpha)));
    };
    let mut x = rect.left() - ((rect.left() - origin.x).rem_euclid(20.0));
    while x <= rect.right() {
        let major = ((x - origin.x).rem_euclid(100.0)).abs() < 0.5;
        let mut y = rect.top();
        while y < rect.bottom() {
            line(egui::pos2(x, y), egui::pos2(x, (y + 80.0).min(rect.bottom())), major);
            y += 80.0;
        }
        x += 20.0;
    }
    let mut y = rect.top() - ((rect.top() - origin.y).rem_euclid(20.0));
    while y <= rect.bottom() {
        let major = ((y - origin.y).rem_euclid(100.0)).abs() < 0.5;
        let mut x = rect.left();
        while x < rect.right() {
            line(egui::pos2(x, y), egui::pos2((x + 80.0).min(rect.right()), y), major);
            x += 80.0;
        }
        y += 20.0;
    }
}

/// Three cells like the title block of a plan.
fn title_block(painter: &Painter, top_left: Pos2, library: &str) {
    let cells = [(t("splash.cell.version"), env!("CARGO_PKG_VERSION").to_string(), 120.0), (t("splash.cell.library"), library.to_string(), 170.0), (t("splash.cell.edition"), EDITION.to_string(), 90.0)];
    let total: f32 = cells.iter().map(|c| c.2).sum();
    let frame = Rect::from_min_size(top_left, Vec2::new(total, 44.0));
    painter.rect(frame, 4.0, Color32::from_rgb(0x14, 0x1A, 0x26), Stroke::new(1.2, faint(INK, 0.33)), egui::StrokeKind::Inside);
    let mut x = top_left.x;
    for (i, (label, value, width)) in cells.iter().enumerate() {
        if i > 0 {
            painter.line_segment([egui::pos2(x, frame.top()), egui::pos2(x, frame.bottom())], Stroke::new(1.0, faint(INK, 0.33)));
        }
        painter.text(egui::pos2(x + 10.0, frame.top() + 12.0), Align2::LEFT_CENTER, label, FontId::proportional(8.5), faint(INK, 0.8));
        painter.text(egui::pos2(x + 10.0, frame.top() + 30.0), Align2::LEFT_CENTER, value, FontId::monospace(13.0), if i == 0 { ACCENT } else { Color32::from_rgb(0xF2, 0xF3, 0xF7) });
        x += width;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_counts_finished_steps_by_weight() {
        let mut s = Splash::new("", None);
        assert_eq!(s.percent(), 0.0);
        s.finish(0, Some("ok".into()));
        assert!((s.percent() - 0.10).abs() < 1e-6);
        assert_eq!(s.steps[1].state, State::Now);
        s.finish(1, None);
        s.finish(2, None);
        assert!((s.percent() - 0.90).abs() < 1e-6);
        assert!(!s.all_done());
        s.finish(3, None);
        assert!(s.all_done() && (s.percent() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_screen_draws_whatever_the_window() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        for size in [DESIGN, Vec2::new(1500.0, 900.0)] {
            let mut s = Splash::new("Titanic.mpd", Some("2026-11".into()));
            let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() }, |ui| {
                s.draw(ui.ctx(), ui.max_rect());
            });
            out.textures_delta.clear();
            assert!(out.shapes.len() > 100);
        }
    }
}
