//! The "computing" indicator: an endless bar at the bottom of the 3D area while the ground of the staging is
//! worked out aside (see `Renderer::ground_pending`), so that a slider that answers late does not look dead.

use std::sync::atomic::{AtomicBool, Ordering};

static BUSY: AtomicBool = AtomicBool::new(false);

const HEIGHT: f32 = 5.0;
/// Seconds before the bar shows: what is computed faster than that would only flash.
const DELAY: f64 = 0.2;
/// Seconds the lit segment takes to cross the area, and its length as a part of the width.
const PERIOD: f64 = 1.2;
const SEGMENT: f32 = 0.3;

/// Says whether something is being computed aside.
pub fn set(busy: bool) {
    BUSY.store(busy, Ordering::Relaxed);
}

/// Draws the bar along the bottom of `area` when something has been computing for a moment. Call once
/// per egui layout.
pub fn bar(ctx: &egui::Context, area: egui::Rect) {
    let since = egui::Id::unique("busy_since");
    if !BUSY.load(Ordering::Relaxed) {
        ctx.data_mut(|d| d.remove::<f64>(since));
        return;
    }
    let now = ctx.input(|i| i.time);
    let started = ctx.data_mut(|d| *d.get_temp_mut_or(since, now));
    ctx.request_repaint();
    if now - started < DELAY {
        return;
    }
    use crate::tokens::ACCENT;
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("busy_bar"))).with_clip_rect(area);
    let top = area.bottom() - HEIGHT;
    let strip = |x0: f32, x1: f32, strength: f32| {
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(x0, top), egui::pos2(x1, area.bottom())), 0.0, ACCENT.gamma_multiply(strength));
    };
    strip(area.left(), area.right(), 0.18);
    // the segment comes in from the left edge and leaves by the right one: a bright head, a fading tail
    let length = area.width() * SEGMENT;
    let at = ((now - started - DELAY) / PERIOD).fract() as f32;
    let tail = area.left() - length + (area.width() + length) * at;
    for (k, strength) in [0.25, 0.5, 0.75, 1.0].into_iter().enumerate() {
        let x = tail + length * k as f32 / 4.0;
        strip(x, x + length / 4.0, strength);
    }
}
