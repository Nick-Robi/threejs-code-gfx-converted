struct SceneUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    flags: vec4<u32>,
    overlay_params: vec4<f32>,
    shading_params: vec4<f32>,
}

struct MaterialUniform {
    base_color_factor: vec4<f32>,
    emissive_factor_strength: vec4<f32>,
    pbr_params: vec4<f32>,
    optical_params: vec4<f32>,
    mat_flags: vec4<u32>,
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

fn lighting_rig(preset: u32) -> LightRig {
    if (preset == 1u) {
        return LightRig(
            normalize(vec3<f32>(0.42, 0.84, 0.34)), vec3<f32>(3.35, 3.18, 2.86),
            normalize(vec3<f32>(-0.62, 0.48, 0.62)), vec3<f32>(0.92, 1.12, 1.48),
            normalize(vec3<f32>(-0.35, 0.64, -0.68)), vec3<f32>(1.25, 1.32, 1.45),
            vec3<f32>(0.46, 0.68, 0.96), vec3<f32>(0.55, 0.64, 0.76), vec3<f32>(0.22, 0.20, 0.16),
            vec3<f32>(0.70, 0.75, 0.88), 1.0,
        );
    }
    if (preset == 2u) {
        return LightRig(
            normalize(vec3<f32>(0.84, 0.24, 0.48)), vec3<f32>(3.45, 1.58, 0.68),
            normalize(vec3<f32>(-0.72, 0.42, 0.55)), vec3<f32>(0.68, 0.46, 1.08),
            normalize(vec3<f32>(-0.32, 0.38, -0.87)), vec3<f32>(2.10, 0.96, 0.52),
            vec3<f32>(0.36, 0.22, 0.48), vec3<f32>(0.68, 0.34, 0.22), vec3<f32>(0.14, 0.08, 0.12),
            vec3<f32>(0.80, 0.64, 0.82), 1.05,
        );
    }
    if (preset == 3u) {
        return LightRig(
            normalize(vec3<f32>(-0.46, 0.78, 0.42)), vec3<f32>(0.78, 0.94, 1.38),
            normalize(vec3<f32>(0.64, 0.28, 0.71)), vec3<f32>(0.20, 0.26, 0.52),
            normalize(vec3<f32>(0.28, 0.56, -0.78)), vec3<f32>(1.55, 1.82, 2.45),
            vec3<f32>(0.08, 0.12, 0.28), vec3<f32>(0.06, 0.09, 0.20), vec3<f32>(0.02, 0.03, 0.06),
            vec3<f32>(0.54, 0.60, 0.84), 1.15,
        );
    }
    if (preset == 4u) {
        return LightRig(
            normalize(vec3<f32>(0.64, 0.52, 0.56)), vec3<f32>(0.38, 2.55, 2.95),
            normalize(vec3<f32>(-0.74, 0.38, 0.55)), vec3<f32>(2.85, 0.36, 1.92),
            normalize(vec3<f32>(-0.18, 0.54, -0.82)), vec3<f32>(2.40, 0.55, 2.80),
            vec3<f32>(0.16, 0.22, 0.46), vec3<f32>(0.42, 0.14, 0.48), vec3<f32>(0.06, 0.16, 0.22),
            vec3<f32>(0.62, 0.52, 0.86), 1.65,
        );
    }
    return LightRig(
        normalize(vec3<f32>(0.58, 0.72, 0.38)), vec3<f32>(2.45, 2.38, 2.28),
        normalize(vec3<f32>(-0.68, 0.36, 0.63)), vec3<f32>(0.82, 0.92, 1.12),
        normalize(vec3<f32>(-0.22, 0.54, -0.81)), vec3<f32>(1.18, 1.24, 1.38),
        vec3<f32>(0.42, 0.48, 0.58), vec3<f32>(0.18, 0.20, 0.24), vec3<f32>(0.08, 0.09, 0.11),
        vec3<f32>(0.76, 0.72, 0.84), 1.0,
    );
}

fn d_ggx(ndoth: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let denom = ndoth * ndoth * (a2 - 1.0) + 1.0;
    return a2 / max(PI * denom * denom, 1e-6);
}

fn v_smith_ggx(ndotv: f32, ndotl: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let gv = ndotl * sqrt(ndotv * ndotv * (1.0 - a2) + a2);
    let gl = ndotv * sqrt(ndotl * ndotl * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-6);
}

fn f_schlick(vdot_h: f32, f0: vec3<f32>) -> vec3<f32> {
    let f = pow(clamp(1.0 - vdot_h, 0.0, 1.0), 5.0);
    return f0 + (vec3<f32>(1.0) - f0) * f;
}

fn eval_dir_light(
    n: vec3<f32>, v: vec3<f32>, l_dir: vec3<f32>, radiance: vec3<f32>,
    albedo: vec3<f32>, metallic: f32, alpha: f32, f0: vec3<f32>,
) -> vec3<f32> {
    let ndotl = max(dot(n, l_dir), 0.0);
    if (ndotl <= 0.0) { return vec3<f32>(0.0); }
    let ndotv = max(dot(n, v), 1e-4);
    let h = normalize(v + l_dir);
    let f = f_schlick(max(dot(v, h), 0.0), f0);
    let spec = d_ggx(max(dot(n, h), 0.0), alpha) * v_smith_ggx(ndotv, ndotl, alpha) * f;
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    return (kd * albedo / PI + spec) * radiance * ndotl;
}

fn eval_ibl(
    n: vec3<f32>, v: vec3<f32>, albedo: vec3<f32>, metallic: f32,
    roughness: f32, ao: f32, f0: vec3<f32>, rig: LightRig,
) -> vec3<f32> {
    let ndotv = max(dot(n, v), 1e-4);
    let r_vec = reflect(-v, n);
    let irr = mix(rig.ground_col, rig.sky_col, n.y * 0.5 + 0.5);
    let f_env = f_schlick(ndotv, f0) * (1.0 - roughness * 0.45);
    let diff_ibl = (vec3<f32>(1.0) - f_env) * (1.0 - metallic) * albedo * irr * 0.72;
    let up_refl = clamp(r_vec.y, -1.0, 1.0);
    let env_grad = select(mix(rig.horizon_col, rig.ground_col, -up_refl), mix(rig.horizon_col, rig.sky_col, up_refl), up_refl >= 0.0);
    let softbox = smoothstep(0.65, 0.96, dot(r_vec, normalize(vec3<f32>(0.4, 0.85, 0.35)))) * 1.4;
    let env_spec_col = mix(env_grad + vec3<f32>(softbox), irr, roughness * roughness);
    let spec_ibl = f_env * env_spec_col * (1.0 - roughness * 0.65) * rig.spec_boost;
    return (diff_ibl + spec_ibl) * ao;
}

fn shade_pbr(
    n: vec3<f32>, v: vec3<f32>, albedo: vec3<f32>, metallic: f32,
    roughness: f32, ao: f32, ior: f32, emissive: vec3<f32>, rig: LightRig,
) -> vec3<f32> {
    let r_clamped = clamp(roughness, 0.045, 1.0);
    let alpha = r_clamped * r_clamped;
    let r0_s = (ior - 1.0) / max(ior + 1.0, 1e-4);
    let f0 = mix(vec3<f32>(r0_s * r0_s), albedo, metallic);
    var color = eval_ibl(n, v, albedo, metallic, r_clamped, ao, f0, rig);
    color = color + eval_dir_light(n, v, rig.key_dir, rig.key_rad, albedo, metallic, alpha, f0);
    color = color + eval_dir_light(n, v, rig.fill_dir, rig.fill_rad, albedo, metallic, alpha, f0);
    color = color + eval_dir_light(n, v, rig.rim_dir, rig.rim_rad, albedo, metallic, alpha, f0);
    return color + emissive;
}

fn shade_mtoon_cel(
    n: vec3<f32>, v: vec3<f32>, albedo: vec3<f32>, metallic: f32,
    roughness: f32, ao: f32, emissive: vec3<f32>, rig: LightRig,
) -> vec3<f32> {
    let ndotl = dot(n, rig.key_dir);
    let ndotv = max(dot(n, v), 0.0);
    let band = smoothstep(-0.08, 0.08, ndotl - 0.04);
    let lit_col = albedo * (rig.key_rad * 0.42 + rig.sky_col * 0.35 + vec3<f32>(0.22));
    let shade_col = albedo * rig.shade_tint * (rig.fill_rad * 0.36 + rig.ground_col * 0.65 + vec3<f32>(0.28));
    var col = mix(shade_col, lit_col, band) * mix(0.68, 1.0, ao);

    let h = normalize(v + rig.key_dir);
    let spec_thresh = mix(0.92, 0.982, 1.0 - roughness);
    let spec_band = smoothstep(spec_thresh - 0.016, spec_thresh + 0.016, max(dot(n, h), 0.0)) * (1.0 - roughness * 0.6);
    col = col + mix(rig.key_rad * 0.36, albedo * 1.15, metallic) * spec_band * (0.4 + 0.6 * band);

    let rim_term = pow(clamp(1.0 - ndotv, 0.0, 1.0), 3.0) * max(scene.shading_params.x, 0.0);
    let rim_hemi = 0.35 + 0.65 * clamp(dot(n, rig.rim_dir) * 0.5 + 0.5, 0.0, 1.0);
    col = col + rig.rim_rad * 0.45 * rim_term * rim_hemi;

    let ink_edge = (1.0 - smoothstep(0.08, 0.24, ndotv)) * clamp(scene.shading_params.y, 0.0, 1.0);
    return mix(col, albedo * rig.shade_tint * 0.12, ink_edge) + emissive;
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

fn pom_height(uv: vec2<f32>, duv_dx: vec2<f32>, duv_dy: vec2<f32>) -> f32 {
    let base = hex_sample(base_color_tex, uv, duv_dx, duv_dy);
    let luma = dot(base.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let relief = 0.5 + 0.5 * sin(uv.x * 28.0) * cos(uv.y * 28.0);
    return clamp(mix(luma, relief, 0.28), 0.0, 1.0);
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
    let base_sample = textureSample(base_color_tex, tex_sampler, inp.uv);
    let orm_sample = textureSample(orm_tex, tex_sampler, inp.uv);
    let emit_sample = textureSample(emissive_tex, tex_sampler, inp.uv);
    let norm_sample = textureSample(normal_tex, tex_sampler, inp.uv);

    let base_rgba = base_sample * mat.base_color_factor * inp.color;
    if (mat.mat_flags.x == 1u && base_rgba.a < mat.optical_params.y) { discard; }

    var ng = normalize(inp.world_normal);
    if (!front_facing) { ng = -ng; }
    let tbn = build_tangent_frame(ng, inp.world_tangent);
    var n = ng;
    if (mat.mat_flags.z != 0u) {
        var tn = norm_sample.xyz * 2.0 - vec3<f32>(1.0);
        tn = vec3<f32>(tn.xy * mat.pbr_params.z, tn.z);
        n = normalize(tbn * tn);
    }

    let v = normalize(scene.camera_pos.xyz - inp.world_pos);
    let shading_mode = scene.flags.x;
    let rig = lighting_rig(scene.flags.w);

    if (shading_mode == 1u) { return vec4<f32>(maybe_encode_srgb(vec3<f32>(0.36, 0.82, 0.98)), 1.0); }
    if (shading_mode == 2u) { return vec4<f32>(maybe_encode_srgb(n * 0.5 + vec3<f32>(0.5)), 1.0); }
    if (shading_mode == 3u) {
        let clay = shade_pbr(n, v, vec3<f32>(0.72, 0.71, 0.69), 0.0, 0.68, 1.0, 1.5, vec3<f32>(0.0), rig);
        return vec4<f32>(maybe_encode_srgb(pbr_neutral_tone_mapping(clay * scene.overlay_params.w)), 1.0);
    }
    if (mat.mat_flags.y != 0u) {
        return vec4<f32>(maybe_encode_srgb(pbr_neutral_tone_mapping(base_rgba.rgb * scene.overlay_params.w)), base_rgba.a);
    }

    var albedo = base_rgba.rgb;
    var ao = mix(1.0, orm_sample.r, mat.pbr_params.w);
    var roughness = clamp(orm_sample.g * mat.pbr_params.y, 0.045, 1.0);
    var metallic = clamp(orm_sample.b * mat.pbr_params.x, 0.0, 1.0);
    let emissive = emit_sample.rgb * mat.emissive_factor_strength.xyz * mat.emissive_factor_strength.w;

    if (shading_mode == 4u) {
        let cel = shade_mtoon_cel(n, v, albedo, metallic, roughness, ao, emissive, rig);
        return vec4<f32>(maybe_encode_srgb(pbr_neutral_tone_mapping(cel * scene.overlay_params.w)), base_rgba.a);
    }
    if (shading_mode == 5u) {
        let v_ts = vec3<f32>(dot(v, tbn[0]), dot(v, tbn[1]), max(dot(v, tbn[2]), 0.22));
        let h0 = pom_height(inp.uv, duv_dx, duv_dy);
        let uv_pom = inp.uv - (v_ts.xy / v_ts.z) * ((h0 - 0.5) * 0.045);
        let hex_base = hex_sample(base_color_tex, uv_pom, duv_dx, duv_dy) * mat.base_color_factor * inp.color;
        let hex_orm = hex_sample(orm_tex, uv_pom, duv_dx, duv_dy);
        let h_c = pom_height(uv_pom, duv_dx, duv_dy);
        let eps = 0.004;
        let dh_u = (pom_height(uv_pom + vec2<f32>(eps, 0.0), duv_dx, duv_dy) - h_c) * 2.4;
        let dh_v = (pom_height(uv_pom + vec2<f32>(0.0, eps), duv_dx, duv_dy) - h_c) * 2.4;
        n = normalize(n - tbn[0] * dh_u - tbn[1] * dh_v);
        albedo = hex_base.rgb;
        ao = clamp(mix(1.0, hex_orm.r, mat.pbr_params.w) * (0.72 + 0.36 * h_c), 0.25, 1.0);
        roughness = clamp(hex_orm.g * mat.pbr_params.y, 0.045, 1.0);
        metallic = clamp(hex_orm.b * mat.pbr_params.x, 0.0, 1.0);
    }

    let lit = shade_pbr(n, v, albedo, metallic, roughness, ao, mat.optical_params.x, emissive, rig);
    let mapped = pbr_neutral_tone_mapping(lit * scene.overlay_params.w);
    return vec4<f32>(maybe_encode_srgb(mapped), base_rgba.a);
}
