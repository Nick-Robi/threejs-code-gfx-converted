struct SceneUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    flags: vec4<u32>,
    overlay_params: vec4<f32>,
}

@group(0) @binding(0)
var<uniform> scene: SceneUniform;

struct GridVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_xz: vec2<f32>,
}

struct XrayVsIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
}

struct XrayVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
}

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
    return vec3<f32>(
        linear_to_srgb_ch(col.r),
        linear_to_srgb_ch(col.g),
        linear_to_srgb_ch(col.b),
    );
}

@vertex
fn grid_vs(@builtin(vertex_index) vid: u32) -> GridVsOut {
    var quad = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let radius = max(scene.overlay_params.z, 10.0);
    let corner = quad[vid] * radius;
    let world_xz = vec2<f32>(scene.camera_pos.x, scene.camera_pos.z) + corner;
    let world_pos = vec3<f32>(world_xz.x, scene.overlay_params.y, world_xz.y);
    var out: GridVsOut;
    out.clip_pos = scene.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_xz = world_xz;
    return out;
}

fn grid_line_mask(coord: vec2<f32>, spacing: f32) -> f32 {
    let scaled = coord / spacing;
    let deriv = max(fwidth(scaled), vec2<f32>(1e-4));
    let grid = abs(fract(scaled - 0.5) - 0.5) / deriv;
    let line = min(grid.x, grid.y);
    return 1.0 - clamp(line, 0.0, 1.0);
}

@fragment
fn grid_fs(inp: GridVsOut) -> @location(0) vec4<f32> {
    let cell = max(scene.camera_pos.w, 0.25);
    let minor = grid_line_mask(inp.world_xz, cell * 0.25) * 0.22;
    let major = grid_line_mask(inp.world_xz, cell) * 0.48;

    let dx_axis = abs(inp.world_xz.y) / max(fwidth(inp.world_xz.y), 1e-4);
    let dz_axis = abs(inp.world_xz.x) / max(fwidth(inp.world_xz.x), 1e-4);
    let x_axis = 1.0 - clamp(dx_axis * 0.7, 0.0, 1.0);
    let z_axis = 1.0 - clamp(dz_axis * 0.7, 0.0, 1.0);

    let dist = length(inp.world_xz - vec2<f32>(scene.camera_pos.x, scene.camera_pos.z));
    let fade_r = max(scene.overlay_params.z, 10.0);
    let fade = 1.0 - smoothstep(fade_r * 0.2, fade_r * 0.95, dist);

    var col = vec3<f32>(0.18, 0.22, 0.29);
    var alpha = max(minor, major);
    if (x_axis > 0.05) {
        col = mix(col, vec3<f32>(0.78, 0.24, 0.28), x_axis);
        alpha = max(alpha, x_axis * 0.75);
    }
    if (z_axis > 0.05) {
        col = mix(col, vec3<f32>(0.24, 0.48, 0.86), z_axis);
        alpha = max(alpha, z_axis * 0.75);
    }
    let final_alpha = alpha * fade;
    if (final_alpha < 0.01) {
        discard;
    }
    return vec4<f32>(maybe_encode_srgb(col), final_alpha);
}

@vertex
fn xray_vs(inp: XrayVsIn) -> XrayVsOut {
    var out: XrayVsOut;
    out.clip_pos = scene.view_proj * vec4<f32>(inp.position, 1.0);
    out.color = inp.color;
    return out;
}

@fragment
fn xray_fs(inp: XrayVsOut) -> @location(0) vec4<f32> {
    let alpha = clamp(inp.color.a * scene.overlay_params.x, 0.0, 1.0);
    return vec4<f32>(maybe_encode_srgb(inp.color.rgb), alpha);
}
