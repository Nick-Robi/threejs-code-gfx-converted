fn linear_to_srgb_ch(c: f32) -> f32 {
    let x = clamp(c, 0.0, 1.0);
    if (x <= 0.0031308) {
        return x * 12.92;
    }
    return 1.055 * pow(x, 1.0 / 2.4) - 0.055;
}

fn maybe_encode_srgb(col: vec3<f32>) -> vec3<f32> {
    if (scene.flags.y == 0u) {
        return clamp(col, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return vec3<f32>(linear_to_srgb_ch(col.r), linear_to_srgb_ch(col.g), linear_to_srgb_ch(col.b));
}
