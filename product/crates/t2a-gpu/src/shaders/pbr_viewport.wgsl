struct SceneUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    flags: vec4<u32>,
    overlay_params: vec4<f32>,
    shading_params: vec4<f32>,
    ortho_view: vec4<f32>,
}

struct MaterialUniform {
    base_color_factor: vec4<f32>,
    emissive_factor_strength: vec4<f32>,
    pbr_params: vec4<f32>,
    optical_params: vec4<f32>,
    mat_flags: vec4<u32>,
    shade_toony: vec4<f32>,
    outline_color_width: vec4<f32>,
}

struct LightRig {
    key_dir: vec3<f32>,
    key_rad: vec3<f32>,
    fill_dir: vec3<f32>,
    fill_rad: vec3<f32>,
    rim_dir: vec3<f32>,
    rim_rad: vec3<f32>,
    sky_col: vec3<f32>,
    horizon_col: vec3<f32>,
    ground_col: vec3<f32>,
    shade_tint: vec3<f32>,
    spec_boost: f32,
}

@group(0) @binding(0) var<uniform> scene: SceneUniform;
@group(1) @binding(0) var<uniform> mat: MaterialUniform;
@group(1) @binding(1) var tex_sampler: sampler;
@group(1) @binding(2) var base_color_tex: texture_2d<f32>;
@group(1) @binding(3) var normal_tex: texture_2d<f32>;
@group(1) @binding(4) var orm_tex: texture_2d<f32>;
@group(1) @binding(5) var emissive_tex: texture_2d<f32>;

struct VsIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
}

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
}

const PI: f32 = 3.14159265359;

@vertex
fn vs_main(inp: VsIn) -> VsOut {
    var out: VsOut;
    out.clip_pos = scene.view_proj * vec4<f32>(inp.position, 1.0);
    out.world_pos = inp.position;
    out.world_normal = inp.normal;
    out.world_tangent = inp.tangent;
    out.uv = inp.uv;
    out.color = inp.color;
    return out;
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
    return vec3<f32>(linear_to_srgb_ch(col.r), linear_to_srgb_ch(col.g), linear_to_srgb_ch(col.b));
}

struct HullVertex {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha: f32,
}

@vertex
fn vs_outline(inp: VsIn, @location(5) smooth_normal: vec3<f32>) -> HullVertex {
    let width_m = max(mat.outline_color_width.w, scene.shading_params.y);
    let normal = smooth_normal * inverseSqrt(max(dot(smooth_normal, smooth_normal), 1e-12));
    let clip = scene.view_proj * vec4<f32>(inp.position + normal * width_m, 1.0);
    return HullVertex(clip, inp.uv, inp.color.a * mat.base_color_factor.a);
}

@fragment
fn fs_outline(inp: HullVertex) -> @location(0) vec4<f32> {
    let alpha = inp.alpha * textureSample(base_color_tex, tex_sampler, inp.uv).a;
    if ((mat.mat_flags.x == 1u && alpha < mat.optical_params.y) ||
        (mat.mat_flags.x == 2u && alpha < 0.01)) { discard; }
    return vec4<f32>(maybe_encode_srgb(mat.outline_color_width.rgb), 1.);
}

fn pbr_neutral_tone_mapping(color_in: vec3<f32>) -> vec3<f32> {
    let start_compression = 0.76;
    let desaturation = 0.15;
    let clamped = max(color_in, vec3<f32>(0.0));
    let x = min(clamped.r, min(clamped.g, clamped.b));
    let offset = select(0.04, x - 6.25 * x * x, x < 0.08);
    var color = clamped - vec3<f32>(offset);
    let peak = max(color.r, max(color.g, color.b));
    if (peak < start_compression) {
        return color;
    }
    let d = 1.0 - start_compression;
    let new_peak = 1.0 - d * d / (peak + d - start_compression);
    color = color * (new_peak / peak);
    let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
    return mix(color, vec3<f32>(new_peak), g);
}

fn shade_mtoon_cel(
    n: vec3<f32>, v: vec3<f32>, albedo: vec3<f32>, metallic: f32,
    roughness: f32, ao: f32, emissive: vec3<f32>, rig: LightRig,
) -> vec3<f32> {
    let ndotl = dot(n, rig.key_dir);
    let ndotv = max(dot(n, v), 0.0);
    let transition = max(0.001, 1.0 - mat.shade_toony.w);
    let band = smoothstep(-transition, transition, ndotl + mat.optical_params.z);
    let lit_col = albedo * (rig.key_rad * 0.42 + rig.sky_col * 0.35 + vec3<f32>(0.22));
    // WHY(spec): glTF VRMC_materials_mtoon shadeColorFactor modulates base texture and vertex color.
    let tex_vcol = albedo / max(mat.base_color_factor.rgb, vec3<f32>(0.01));
    let shade = select(albedo * rig.shade_tint, mat.shade_toony.rgb * tex_vcol, mat.mat_flags.w != 0u);
    let shade_col = shade * (rig.fill_rad * 0.36 + rig.ground_col * 0.65 + vec3<f32>(0.28));
    var col = mix(shade_col, lit_col, band) * mix(0.68, 1.0, ao);

    let h = normalize(v + rig.key_dir);
    let spec_thresh = mix(0.92, 0.982, 1.0 - roughness);
    let spec_raw = smoothstep(spec_thresh - 0.016, spec_thresh + 0.016, max(dot(n, h), 0.0)) * (1.0 - roughness * 0.6);
    let spec_band = min(spec_raw, mix(mix(0.18, 0.32, roughness), 1.0, metallic));
    col = col + mix(rig.key_rad * 0.22, albedo * 1.15, metallic) * spec_band * (0.4 + 0.6 * band);

    let rim_term = pow(clamp(1.0 - ndotv, 0.0, 1.0), 3.0) * max(scene.shading_params.x, 0.0);
    let rim_hemi = 0.35 + 0.65 * clamp(dot(n, rig.rim_dir) * 0.5 + 0.5, 0.0, 1.0);
    let rim_tint = mix(vec3<f32>(1.0), albedo, 0.35);
    col = col + rig.rim_rad * 0.32 * rim_tint * rim_term * rim_hemi * mix(0.40, 1.0, band);

    return col + emissive;
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let q = vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)));
    return fract(sin(q) * 43758.5453);
}

fn hex_sample(tex: texture_2d<f32>, uv: vec2<f32>, duv_dx: vec2<f32>, duv_dy: vec2<f32>) -> vec4<f32> {
    let p = uv * 2.5;
    let skewed = vec2<f32>(p.x * 1.1547005, p.y + p.x * 0.5773503);
    let cell = floor(skewed);
    let f = fract(skewed);
    let is_upper = f.x > f.y;
    let v1 = cell;
    let v2 = cell + vec2<f32>(1.0, 1.0);
    let v3 = cell + select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), is_upper);
    let w_raw = select(vec3<f32>(1.0 - f.y, f.x, f.y - f.x), vec3<f32>(1.0 - f.x, f.y, f.x - f.y), is_upper);
    let w3 = w_raw * w_raw * w_raw;
    let w = w3 / max(w3.x + w3.y + w3.z, 1e-5);
    let s1 = textureSampleGrad(tex, tex_sampler, uv + hash22(v1), duv_dx, duv_dy);
    let s2 = textureSampleGrad(tex, tex_sampler, uv + hash22(v2), duv_dx, duv_dy);
    let s3 = textureSampleGrad(tex, tex_sampler, uv + hash22(v3), duv_dx, duv_dy);
    return s1 * w.x + s2 * w.y + s3 * w.z;
}

fn relief_depth(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> f32 {
    let cavity = 1.0 - hex_sample(orm_tex, uv, dx, dy).r;
    let slope = hex_sample(normal_tex, uv, dx, dy).xy * 2.0 - vec2<f32>(1.0);
    let steepness = max(length(slope) - 0.006, 0.0);
    return clamp(0.75 * cavity + 0.4 * steepness, 0.0, 1.0);
}

fn ray_span(dir: vec3<f32>) -> vec2<f32> {
    return 0.04 * dir.xy / max(dir.z, 0.22);
}

fn pom_hit(uv: vec2<f32>, v_ts: vec3<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    let ray = ray_span(v_ts);
    if (relief_depth(uv, dx, dy) <= 0.0) { return vec3<f32>(uv, 0.0); }
    var lo = 0.0;
    var hi = 1.0;
    for (var i = 1; i <= 12; i++) {
        hi = f32(i) / 12.0;
        if (hi >= relief_depth(uv - ray * hi, dx, dy)) { break; }
        lo = hi;
    }
    for (var i = 0; i < 4; i++) {
        let mid = 0.5 * (lo + hi);
        if (mid >= relief_depth(uv - ray * mid, dx, dy)) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    return vec3<f32>(uv - ray * hi, hi);
}

fn pom_visibility(hit: vec3<f32>, light_ts: vec3<f32>, dx: vec2<f32>, dy: vec2<f32>) -> f32 {
    if (light_ts.z <= 0.0 || hit.z <= 0.0) { return 1.0; }
    let ray = ray_span(light_ts);
    var horizon = 0.0;
    for (var i = 1; i <= 6; i++) {
        let rise = hit.z * f32(i) / 6.0;
        let depth = relief_depth(hit.xy + ray * rise, dx, dy);
        horizon = max(horizon, hit.z - rise - depth);
    }
    return 1.0 - smoothstep(0.006, 0.08, horizon);
}

fn build_tangent_frame(ng: vec3<f32>, raw_t: vec4<f32>) -> mat3x3<f32> {
    var t_orth = raw_t.xyz - ng * dot(ng, raw_t.xyz);
    if (dot(t_orth, t_orth) < 1e-5) {
        let up = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(ng.y) < 0.99);
        t_orth = cross(up, ng);
    }
    let t = normalize(t_orth);
    let b = cross(ng, t) * select(-1.0, 1.0, raw_t.w >= 0.0);
    return mat3x3<f32>(t, b, ng);
}

@fragment
fn fs_main(inp: VsOut, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    let duv_dx = dpdx(inp.uv);
    let duv_dy = dpdy(inp.uv);
    var ng = normalize(inp.world_normal);
    if (!front_facing) { ng = -ng; }
    let tbn = build_tangent_frame(ng, inp.world_tangent);
    let v = normalize(select(scene.camera_pos.xyz - inp.world_pos, scene.ortho_view.xyz, scene.ortho_view.w > 0.0));
    let shading_mode = scene.flags.x;
    let rig = lighting_rig(scene.flags.w);
    var base_sample = textureSample(base_color_tex, tex_sampler, inp.uv);
    var orm_sample = textureSample(orm_tex, tex_sampler, inp.uv);
    var emit_sample = textureSample(emissive_tex, tex_sampler, inp.uv);
    var norm_sample = textureSample(normal_tex, tex_sampler, inp.uv);
    var visibility = 1.0;
    if (shading_mode == 5u) {
        let to_tangent = transpose(tbn);
        let hit = pom_hit(inp.uv, to_tangent * v, duv_dx, duv_dy);
        visibility = pom_visibility(hit, to_tangent * rig.key_dir, duv_dx, duv_dy);
        base_sample = hex_sample(base_color_tex, hit.xy, duv_dx, duv_dy);
        orm_sample = hex_sample(orm_tex, hit.xy, duv_dx, duv_dy);
        norm_sample = hex_sample(normal_tex, hit.xy, duv_dx, duv_dy);
        emit_sample = hex_sample(emissive_tex, hit.xy, duv_dx, duv_dy);
    }
    let base_rgba = base_sample * mat.base_color_factor * inp.color;
    if (mat.mat_flags.x == 1u && base_rgba.a < mat.optical_params.y) { discard; }
    var n = ng;
    if (mat.mat_flags.z != 0u) {
        var tn = norm_sample.xyz * 2.0 - vec3<f32>(1.0);
        tn = vec3<f32>(tn.xy * mat.pbr_params.z, tn.z);
        n = normalize(tbn * tn);
    }

    if (shading_mode == 1u) { return vec4<f32>(maybe_encode_srgb(vec3<f32>(0.36, 0.82, 0.98)), 1.0); }
    if (shading_mode == 2u) { return vec4<f32>(maybe_encode_srgb(n * 0.5 + vec3<f32>(0.5)), 1.0); }
    if (shading_mode == 3u) {
        let clay = shade_pbr(n, v, vec3<f32>(0.72, 0.71, 0.69), 0.0, 0.68, 1.0, 1.5, vec3<f32>(0.0), rig, 1.0);
        return vec4<f32>(maybe_encode_srgb(pbr_neutral_tone_mapping(clay * scene.overlay_params.w)), 1.0);
    }
    if (mat.mat_flags.y != 0u && shading_mode != 4u) {
        return vec4<f32>(maybe_encode_srgb(pbr_neutral_tone_mapping(base_rgba.rgb * scene.overlay_params.w)), base_rgba.a);
    }

    let albedo = base_rgba.rgb;
    let ao = mix(1.0, orm_sample.r, mat.pbr_params.w);
    let roughness = clamp(orm_sample.g * mat.pbr_params.y, 0.045, 1.0);
    let metallic = clamp(orm_sample.b * mat.pbr_params.x, 0.0, 1.0);
    let emissive = emit_sample.rgb * mat.emissive_factor_strength.xyz * mat.emissive_factor_strength.w;

    if (shading_mode == 4u) {
        let cel = shade_mtoon_cel(n, v, albedo, metallic, roughness, ao, emissive, rig);
        return vec4<f32>(maybe_encode_srgb(pbr_neutral_tone_mapping(cel * scene.overlay_params.w)), base_rgba.a);
    }
    let lit = shade_pbr(n, v, albedo, metallic, roughness, ao, mat.optical_params.x, emissive, rig, visibility);
    let mapped = pbr_neutral_tone_mapping(lit * scene.overlay_params.w);
    return vec4<f32>(maybe_encode_srgb(mapped), base_rgba.a);
}
