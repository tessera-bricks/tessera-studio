//! The look of the mock-up: dark surfaces, a yellow accent. Applied once per egui context to the
//! dark theme (the light one keeps egui's colours).

use egui::{Color32, CornerRadius, Stroke};

/// The accent colour (selection, active panel).
pub const ACCENT: Color32 = crate::tokens::ACCENT;

const INTER_REGULAR: &[u8] = include_bytes!("../assets/Inter-Regular.ttf");
const INTER_BOLD: &[u8] = include_bytes!("../assets/Inter-Bold.ttf");

/// Name of the bold Inter family (`FontFamily::Name`), for headings and emphasis.
pub const INTER_BOLD_FAMILY: &str = "inter-bold";

/// Installs Inter (the mock-up's font) as the proportional font, keeping egui's default fonts
/// behind it as a fallback for the glyphs Inter lacks; the bold face is the `inter-bold` family.
fn install_fonts(ctx: &egui::Context) {
    use egui::{FontData, FontDefinitions, FontFamily};
    use std::sync::Arc;
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("inter".into(), Arc::new(FontData::from_static(INTER_REGULAR)));
    fonts.font_data.insert("inter-bold".into(), Arc::new(FontData::from_static(INTER_BOLD)));
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "inter".into());
    let mut bold = vec!["inter-bold".to_string()];
    bold.extend(fonts.families[&FontFamily::Proportional].iter().filter(|n| *n != "inter-bold").cloned());
    fonts.families.insert(FontFamily::Name(INTER_BOLD_FAMILY.into()), bold);
    ctx.set_fonts(fonts);
}

/// Sets Inter and the dark theme's colours; does nothing the second time for the same context.
pub fn apply(ctx: &egui::Context) {
    let id = egui::Id::NULL.with("tessera_theme_applied");
    if ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(id, true));
    install_fonts(ctx);
    use crate::tokens::{bg, border, text};
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        // the mock-up's type scale: 12.5 for the body, 15 for headings, 10.5 for captions
        use egui::{FontFamily::Proportional, FontId, TextStyle};
        s.text_styles.insert(TextStyle::Body, FontId::new(12.5, Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(12.5, Proportional));
        s.text_styles.insert(TextStyle::Heading, FontId::new(15.0, Proportional));
        s.text_styles.insert(TextStyle::Small, FontId::new(10.5, Proportional));
        let v = &mut s.visuals;
        v.panel_fill = bg::BAR;
        v.window_fill = bg::PANEL;
        v.extreme_bg_color = bg::FIELD;
        v.faint_bg_color = bg::HEADER;
        v.window_stroke = Stroke::new(1.0, border::MENU);
        v.window_shadow = egui::epaint::Shadow { offset: [0, 12], blur: 32, spread: 0, color: Color32::from_black_alpha(140) };
        v.window_corner_radius = CornerRadius::same(crate::tokens::radius::DIALOG);
        v.menu_corner_radius = CornerRadius::same(crate::tokens::radius::CARD);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, text::SOFT);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, text::SOFT);
        v.widgets.hovered.fg_stroke = Stroke::new(1.5, text::MAIN);
        v.widgets.active.fg_stroke = Stroke::new(2.0, text::MAIN);
        v.selection.bg_fill = Color32::from_rgba_unmultiplied(0xFF, 0xB3, 0x00, 0x36);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;
        let r = CornerRadius::same(6);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border::PANEL);
        v.widgets.inactive.bg_fill = bg::BUTTON;
        v.widgets.inactive.weak_bg_fill = bg::BUTTON;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.bg_fill = bg::HOVER;
        v.widgets.hovered.weak_bg_fill = bg::HOVER;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, text::DIM);
        v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = r;
        }
    });
}
