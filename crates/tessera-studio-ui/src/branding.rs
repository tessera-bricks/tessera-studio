//! The Tessera logo and icon, built into the program: the About window shows the logo, the window
//! and the dock/taskbar use the icon.

/// The isometric wall of bricks (256 px, transparent background), for the About window.
pub const LOGO_PNG: &[u8] = include_bytes!("../assets/tessera-logo-256.png");
/// The front view of the wall (256 px), for the window and application icon.
pub const ICON_PNG: &[u8] = include_bytes!("../assets/tessera-icon-256.png");

/// Decodes a built-in PNG to RGBA pixels: (pixels, width, height).
pub fn rgba(png: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

/// The logo as an egui texture, loaded once per context.
pub fn logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::NULL.with("tessera_logo_texture");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let (px, w, h) = rgba(LOGO_PNG)?;
    let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px);
    let tex = ctx.load_texture("tessera_logo", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_images_decode() {
        for png in [LOGO_PNG, ICON_PNG] {
            let (px, w, h) = rgba(png).expect("a PNG");
            assert_eq!((w, h), (256, 256));
            assert_eq!(px.len(), 256 * 256 * 4);
        }
    }
}
