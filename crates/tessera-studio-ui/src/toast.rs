//! A small message at the bottom of the window that fades out by itself ("LDraw library 2026-10").

use egui::{Color32, FontId, Order, Rect, Stroke, Vec2};

/// How long a message stays, in seconds, fade included.
const SHOWN_FOR: f64 = 4.0;
const FADE: f64 = 0.6;

#[derive(Debug, Clone, Default)]
pub struct Toast {
    text: String,
    /// A message waiting for its first frame: its clock starts then.
    pending: bool,
    until: f64,
}

impl Toast {
    /// Shows `text` (replacing the one on screen).
    pub fn show(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.pending = true;
    }

    /// Whether a message is on screen or waiting.
    pub fn is_active(&self) -> bool {
        self.pending || !self.text.is_empty()
    }

    /// Draws the message, if any. Call once per frame.
    pub fn draw(&mut self, ctx: &egui::Context) {
        if !self.is_active() {
            return;
        }
        let now = ctx.input(|i| i.time);
        if std::mem::take(&mut self.pending) {
            self.until = now + SHOWN_FOR;
        }
        let left = self.until - now;
        if left <= 0.0 {
            self.text.clear();
            return;
        }
        let alpha = (left / FADE).clamp(0.0, 1.0) as f32;
        // The look of the cards of the panels: their fill, border, shadow, title colour and the accent
        let st = crate::dock::CardStyle::of(&ctx.global_style().visuals);
        let painter = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, egui::Id::unique("tessera_toast")));
        let screen = ctx.content_rect();
        let font = FontId::proportional(12.0);
        let galley = painter.layout_no_wrap(self.text.clone(), font, st.title.gamma_multiply(alpha));
        let size = galley.size() + Vec2::new(40.0, 20.0);
        let rect = Rect::from_center_size(egui::pos2(screen.center().x, screen.bottom() - 56.0), size);
        let radius = 10;
        painter.add(egui::epaint::Shadow { offset: [0, 8], blur: 20, spread: 0, color: Color32::from_black_alpha((120.0 * alpha) as u8) }.as_shape(rect, radius));
        painter.rect_filled(rect, radius, st.card.gamma_multiply(alpha));
        painter.rect_stroke(rect, radius, Stroke::new(1.0, st.border.gamma_multiply(alpha)), egui::StrokeKind::Inside);
        painter.circle_filled(egui::pos2(rect.left() + 15.0, rect.center().y), 3.0, st.active.gamma_multiply(alpha));
        painter.galley(egui::pos2(rect.left() + 26.0, rect.center().y - galley.size().y / 2.0), galley, st.title);
        ctx.request_repaint();
    }
}
