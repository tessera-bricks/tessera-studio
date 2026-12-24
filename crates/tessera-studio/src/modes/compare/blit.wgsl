// Copies a picture into the plain (non sRGB) texture egui reads. A shader rather than a texture
// copy: WebGL2 cannot copy between an sRGB format and its plain twin.

@group(0) @binding(0) var picture: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}

// reading an sRGB texture decodes it: this writes the stored values back
@fragment
fn encode(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let c = textureLoad(picture, vec2i(at.xy), 0);
    let low = c.rgb * 12.92;
    let high = 1.055 * pow(c.rgb, vec3f(1.0 / 2.4)) - vec3f(0.055);
    return vec4f(select(high, low, c.rgb <= vec3f(0.0031308)), c.a);
}

@fragment
fn keep(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return textureLoad(picture, vec2i(at.xy), 0);
}
