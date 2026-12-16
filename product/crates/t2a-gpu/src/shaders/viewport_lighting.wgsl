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
    roughness: f32, ao: f32, ior: f32, emissive: vec3<f32>, rig: LightRig, visibility: f32,
) -> vec3<f32> {
    let r_clamped = clamp(roughness, 0.045, 1.0);
    let alpha = r_clamped * r_clamped;
    let r0_s = (ior - 1.0) / max(ior + 1.0, 1e-4);
    let f0 = mix(vec3<f32>(r0_s * r0_s), albedo, metallic);
    var color = eval_ibl(n, v, albedo, metallic, r_clamped, ao, f0, rig);
    color = color + eval_dir_light(n, v, rig.key_dir, rig.key_rad * visibility, albedo, metallic, alpha, f0);
    color = color + eval_dir_light(n, v, rig.fill_dir, rig.fill_rad, albedo, metallic, alpha, f0);
    color = color + eval_dir_light(n, v, rig.rim_dir, rig.rim_rad, albedo, metallic, alpha, f0);
    return color + emissive;
}
