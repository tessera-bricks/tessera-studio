//! The colours of a card.

/// The colours of a card (dark theme from the mock-up; the light theme borrows egui's).
pub(crate) struct CardStyle {
    pub(crate) card: egui::Color32,
    pub(crate) header: egui::Color32,
    pub(crate) border: egui::Color32,
    /// Active card: the accent yellow.
    pub(crate) active: egui::Color32,
    /// Free-floating card.
    pub(crate) float: egui::Color32,
    pub(crate) title: egui::Color32,
    pub(crate) grip: egui::Color32,
    pub(crate) icon: egui::Color32,
}

impl CardStyle {
    pub(crate) fn of(v: &egui::Visuals) -> CardStyle {
        let c = egui::Color32::from_rgb;
        if v.dark_mode {
            use crate::tokens::{bg, border, text, ACCENT};
            CardStyle { card: bg::PANEL, header: bg::HEADER, border: border::PANEL, active: ACCENT, float: border::FLOAT, title: text::MAIN, grip: text::DIM, icon: text::ICON_OFF }
        } else {
            CardStyle { card: v.panel_fill, header: v.faint_bg_color, border: v.widgets.noninteractive.bg_stroke.color, active: c(0xE0, 0x9A, 0x00), float: c(0x5B, 0x6E, 0xE0), title: v.strong_text_color(), grip: v.weak_text_color(), icon: v.text_color() }
        }
    }
}

