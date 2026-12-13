struct SceneUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    flags: vec4<u32>,
    overlay_params: vec4<f32>,
}

struct MaterialUniform {
    base_color_factor: vec4<f32>,
    emissive_factor_strength: vec4<f32>,
    pbr_params: vec4<f32>,
    optical_params: vec4<f32>,
    mat_flags: vec4<u32>,
}

@group(0) @binding(0)
var<uniform> scene: SceneUniform;

@group(1) @binding(0)
var<uniform> mat: MaterialUniform;

@group(1) @binding(1)
var tex_sampler: sampler;

@group(1) @binding(2)
var base_color_tex: texture_2d<f32>;

@group(1) @binding(3)
var normal_tex: texture_2d<f32>;

@group(1) @binding(4)
var orm_tex: texture_2d<f32>;

@group(1) @binding(5)
var emissive_tex: texture_2d<f32>;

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
    return vec3<f32>(
        linear_to_srgb_ch(col.r),
        linear_to_srgb_ch(col.g),
        linear_to_srgb_ch(col.b),
    );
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
    n: vec3<f32>,
    v: vec3<f32>,
    l_dir: vec3<f32>,
    radiance: vec3<f32>,
    albedo: vec3<f32>,
    metallic: f32,
    alpha: f32,
    f0: vec3<f32>,
) -> vec3<f32> {
    let ndotl = max(dot(n, l_dir), 0.0);
    if (ndotl <= 0.0) {
        return vec3<f32>(0.0);
    }
    let ndotv = max(dot(n, v), 1e-4);
    let h = normalize(v + l_dir);
    let ndoth = max(dot(n, h), 0.0);
    let vdoth = max(dot(v, h), 0.0);

    let d = d_ggx(ndoth, alpha);
    let vis = v_smith_ggx(ndotv, ndotl, alpha);
    let f = f_schlick(vdoth, f0);
    let spec = d * vis * f;
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    let diff = kd * albedo / PI;
    return (diff + spec) * radiance * ndotl;
}

fn eval_studio_ibl(
    n: vec3<f32>,
    v: vec3<f32>,
    albedo: vec3<f32>,
    metallic: f32,
    roughness: f32,
    ao: f32,
    f0: vec3<f32>,
) -> vec3<f32> {
    let ndotv = max(dot(n, v), 1e-4);
    let r_vec = reflect(-v, n);
    let sky_col = vec3<f32>(0.42, 0.48, 0.58);
    let horizon_col = vec3<f32>(0.18, 0.20, 0.24);
    let ground_col = vec3<f32>(0.08, 0.09, 0.11);

    let hemi_t = n.y * 0.5 + 0.5;
    let irr = mix(ground_col, sky_col, hemi_t);
    let f_env = f_schlick(ndotv, f0) * (1.0 - roughness * 0.45);
    let kd = (vec3<f32>(1.0) - f_env) * (1.0 - metallic);
    let diff_ibl = kd * albedo * irr * 0.72;

    let up_refl = clamp(r_vec.y, -1.0, 1.0);
    let env_grad = select(
        mix(horizon_col, ground_col, -up_refl),
        mix(horizon_col, sky_col, up_refl),
        up_refl >= 0.0,
    );
    let softbox = smoothstep(0.65, 0.96, dot(r_vec, normalize(vec3<f32>(0.4, 0.85, 0.35)))) * 1.4;
    let env_spec_col = mix(env_grad + vec3<f32>(softbox), irr, roughness * roughness);
    let spec_ibl = f_env * env_spec_col * (1.0 - roughness * 0.65);
    return (diff_ibl + spec_ibl) * ao;
}

fn shade_studio_pbr(
    n: vec3<f32>,
    v: vec3<f32>,
    albedo: vec3<f32>,
    metallic: f32,
    roughness: f32,
    ao: f32,
    ior: f32,
    emissive: vec3<f32>,
) -> vec3<f32> {
    let r_clamped = clamp(roughness, 0.045, 1.0);
    let alpha = r_clamped * r_clamped;
    let r0_s = (ior - 1.0) / max(ior + 1.0, 1e-4);
    let f0 = mix(vec3<f32>(r0_s * r0_s), albedo, metallic);

    let key_dir = normalize(vec3<f32>(0.58, 0.72, 0.38));
    let fill_dir = normalize(vec3<f32>(-0.68, 0.36, 0.63));
    let rim_dir = normalize(vec3<f32>(-0.22, 0.54, -0.81));

    var color = eval_studio_ibl(n, v, albedo, metallic, r_clamped, ao, f0);
    color = color + eval_dir_light(n, v, key_dir, vec3<f32>(2.45, 2.38, 2.28), albedo, metallic, alpha, f0);
    color = color + eval_dir_light(n, v, fill_dir, vec3<f32>(0.82, 0.92, 1.12), albedo, metallic, alpha, f0);
    color = color + eval_dir_light(n, v, rim_dir, vec3<f32>(1.18, 1.24, 1.38), albedo, metallic, alpha, f0);
    return color + emissive;
}

@fragment
fn fs_main(inp: VsOut, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    let base_sample = textureSample(base_color_tex, tex_sampler, inp.uv);
    let orm_sample = textureSample(orm_tex, tex_sampler, inp.uv);
    let emit_sample = textureSample(emissive_tex, tex_sampler, inp.uv);
    let norm_sample = textureSample(normal_tex, tex_sampler, inp.uv);

    let base_rgba = base_sample * mat.base_color_factor * inp.color;
    if (mat.mat_flags.x == 1u && base_rgba.a < mat.optical_params.y) {
        discard;
    }

    var ng = normalize(inp.world_normal);
    if (!front_facing) {
        ng = -ng;
    }
    var n = ng;
    if (mat.mat_flags.z != 0u) {
        let t_raw = inp.world_tangent.xyz;
        let t = normalize(t_raw - ng * dot(ng, t_raw));
        let b = cross(ng, t) * inp.world_tangent.w;
        var tn = norm_sample.xyz * 2.0 - vec3<f32>(1.0);
        tn = vec3<f32>(tn.xy * mat.pbr_params.z, tn.z);
        n = normalize(t * tn.x + b * tn.y + ng * tn.z);
    }

    let v = normalize(scene.camera_pos.xyz - inp.world_pos);
    let shading_mode = scene.flags.x;

    if (shading_mode == 1u) {
        let wire_col = vec3<f32>(0.36, 0.82, 0.98);
        return vec4<f32>(maybe_encode_srgb(wire_col), 1.0);
    }
    if (shading_mode == 2u) {
        return vec4<f32>(maybe_encode_srgb(n * 0.5 + vec3<f32>(0.5)), 1.0);
    }
    if (shading_mode == 3u) {
        let clay = shade_studio_pbr(n, v, vec3<f32>(0.72, 0.71, 0.69), 0.0, 0.68, 1.0, 1.5, vec3<f32>(0.0));
        let mapped = pbr_neutral_tone_mapping(clay * scene.overlay_params.w);
        return vec4<f32>(maybe_encode_srgb(mapped), 1.0);
    }

    if (mat.mat_flags.y != 0u) {
        let mapped = pbr_neutral_tone_mapping(base_rgba.rgb * scene.overlay_params.w);
        return vec4<f32>(maybe_encode_srgb(mapped), base_rgba.a);
    }

    let ao = mix(1.0, orm_sample.r, mat.pbr_params.w);
    let roughness = clamp(orm_sample.g * mat.pbr_params.y, 0.045, 1.0);
    let metallic = clamp(orm_sample.b * mat.pbr_params.x, 0.0, 1.0);
    let emissive = emit_sample.rgb * mat.emissive_factor_strength.xyz * mat.emissive_factor_strength.w;

    let lit = shade_studio_pbr(n, v, base_rgba.rgb, metallic, roughness, ao, mat.optical_params.x, emissive);
    let mapped = pbr_neutral_tone_mapping(lit * scene.overlay_params.w);
    return vec4<f32>(maybe_encode_srgb(mapped), base_rgba.a);
}
