//! The sky of the web demo pages is read by the renderer's own decoder, and holds a sun.

#[test]
fn the_demo_sky_decodes_and_has_a_sun() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/assets/models/env.hdr");
    let bytes = std::fs::read(path).expect("web/src/assets/models/env.hdr (made by scripts/make_env_hdr.py)");
    let (w, h, pixels) = tessera_render::decode_hdr(&bytes).expect("a readable Radiance picture");
    assert_eq!((w, h), (1024, 512));
    assert_eq!(pixels.len(), (w * h * 4) as usize);
    let brightest = pixels.chunks(4).map(|p| p[0].max(p[1]).max(p[2])).fold(0.0f32, f32::max);
    assert!(brightest > 20.0, "the sun should be far brighter than the sky: {brightest}");
}
