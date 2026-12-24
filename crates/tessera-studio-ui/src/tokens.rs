//! Design tokens of the mock-ups (`tessera-charte.figcraft`, collection « Thème », mode Sombre). The
//! one source of the colours, radii and spacings: panels and widgets read them here instead of
//! writing `Color32::from_rgb` in place. (The light mode is not drawn anywhere: not done.)

use egui::Color32;

/// Surfaces.
pub mod bg {
    use super::Color32;
    pub const WINDOW: Color32 = Color32::from_rgb(0x12, 0x13, 0x17);
    pub const BAR: Color32 = Color32::from_rgb(0x1C, 0x1D, 0x22);
    pub const PANEL: Color32 = Color32::from_rgb(0x23, 0x25, 0x2B);
    pub const HEADER: Color32 = Color32::from_rgb(0x28, 0x2A, 0x31);
    pub const BUTTON: Color32 = Color32::from_rgb(0x2A, 0x2C, 0x33);
    pub const BUTTON_STRONG: Color32 = Color32::from_rgb(0x2E, 0x30, 0x38);
    pub const FIELD: Color32 = Color32::from_rgb(0x16, 0x17, 0x1B);
    pub const HOVER: Color32 = Color32::from_rgb(0x3A, 0x3D, 0x47);
    pub const MENU: Color32 = Color32::from_rgb(0x2C, 0x2C, 0x32);
    pub const GRAPH: Color32 = Color32::from_rgb(0x16, 0x17, 0x1B);
    pub const DANGER: Color32 = Color32::from_rgb(0x4A, 0x23, 0x27);
}

/// Borders.
pub mod border {
    use super::Color32;
    pub const BAR: Color32 = Color32::from_rgb(0x2A, 0x2C, 0x33);
    pub const PANEL: Color32 = Color32::from_rgb(0x2E, 0x30, 0x38);
    pub const MENU: Color32 = Color32::from_rgb(0x3A, 0x3D, 0x47);
    /// Free-floating panel.
    pub const FLOAT: Color32 = Color32::from_rgb(0x8E, 0xA2, 0xFF);
}

/// Texts and icons.
pub mod text {
    use super::Color32;
    pub const MAIN: Color32 = Color32::from_rgb(0xEC, 0xED, 0xF2);
    pub const SECONDARY: Color32 = Color32::from_rgb(0x8A, 0x8D, 0x99);
    pub const DIM: Color32 = Color32::from_rgb(0x58, 0x5B, 0x68);
    pub const SOFT: Color32 = Color32::from_rgb(0xC8, 0xCA, 0xD3);
    pub const ICON_OFF: Color32 = Color32::from_rgb(0x9A, 0x9D, 0xAA);
    pub const ON_ACCENT: Color32 = Color32::from_rgb(0x1A, 0x1A, 0x1F);
    pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x8F, 0x8F);
}

pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0xB3, 0x00);
/// The accent at 14 % (selected row, active cell).
pub const ACCENT_VEIL: Color32 = Color32::from_rgba_premultiplied(0x23, 0x19, 0x00, 0x24);

/// States.
pub mod state {
    use super::Color32;
    pub const OK: Color32 = Color32::from_rgb(0x3D, 0xDC, 0x84);
    pub const WARN: Color32 = Color32::from_rgb(0xFF, 0xB3, 0x00);
    pub const CRITICAL: Color32 = Color32::from_rgb(0xFF, 0x6B, 0x6B);
}

/// The axes of the gizmos.
pub mod axis {
    use super::Color32;
    pub const X: Color32 = Color32::from_rgb(0xF0, 0x52, 0x4F);
    pub const Y: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);
    pub const Z: Color32 = Color32::from_rgb(0x4C, 0x8D, 0xFF);
}

/// Corner radii.
pub mod radius {
    pub const FIELD: u8 = 6;
    pub const BUTTON: u8 = 6;
    pub const CARD: u8 = 8;
    pub const PANEL: u8 = 10;
    pub const DIALOG: u8 = 12;
}

/// Heights of the bars and rows.
pub mod height {
    /// The three tiers of the top bar: menus, document actions, tool options.
    pub const MENU_TIER: f32 = 32.0;
    pub const ACTION_TIER: f32 = 26.0;
    pub const OPTION_TIER: f32 = 26.0;
    pub const PANEL_HEADER: f32 = 28.0;
    pub const ROW: f32 = 24.0;
    pub const FIELD: f32 = 28.0;
    pub const STATUS: f32 = 25.0;
}
