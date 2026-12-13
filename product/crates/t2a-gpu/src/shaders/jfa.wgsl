struct JfaParams {
    width: u32,
    height: u32,
    step_size: i32,
    y_offset: u32,
}

@group(0) @binding(0)
var<uniform> params: JfaParams;

@group(0) @binding(1)
var<storage, read> input_buf: array<vec4<f32>>;

@group(0) @binding(2)
var<storage, read_write> output_buf: array<vec4<f32>>;

@group(0) @binding(3)
var<storage, read_write> base_color_buf: array<vec4<f32>>;

@group(0) @binding(4)
var<storage, read_write> normal_buf: array<vec4<f32>>;

@group(0) @binding(5)
var<storage, read_write> orm_buf: array<vec4<f32>>;

@group(0) @binding(6)
var<storage, read_write> emissive_buf: array<vec4<f32>>;

@compute @workgroup_size(8, 8)
fn jfa_seed(@builtin(global_invocation_id) gid: vec3<u32>) {
    let gy = gid.y + params.y_offset;
    if (gid.x >= params.width || gy >= params.height) {
        return;
    }
    let idx = gy * params.width + gid.x;
    let cov = input_buf[idx];
    // WHY(platform): WebGPU clears uncovered coverage targets to (0,0,0,1); require r and a > 0.5.
    if (cov.r > 0.5 && cov.a > 0.5) {
        output_buf[idx] = vec4<f32>(f32(gid.x), f32(gy), 1.0, 0.0);
    } else {
        output_buf[idx] = vec4<f32>(-1.0, -1.0, 0.0, 0.0);
    }
}

@compute @workgroup_size(8, 8)
fn jfa_step(@builtin(global_invocation_id) gid: vec3<u32>) {
    let gy = gid.y + params.y_offset;
    if (gid.x >= params.width || gy >= params.height) {
        return;
    }
    let self_x = i32(gid.x);
    let self_y = i32(gy);
    let w = i32(params.width);
    let h = i32(params.height);
    let idx = gy * params.width + gid.x;

    var best = input_buf[idx];
    var best_dist_sq = 1e30;
    if (best.z > 0.5) {
        let dx = f32(self_x) - best.x;
        let dy = f32(self_y) - best.y;
        best_dist_sq = dx * dx + dy * dy;
    }

    let step_i = params.step_size;
    for (var oy: i32 = -1; oy <= 1; oy = oy + 1) {
        let ny = self_y + oy * step_i;
        if (ny < 0 || ny >= h) {
            continue;
        }
        for (var ox: i32 = -1; ox <= 1; ox = ox + 1) {
            if (ox == 0 && oy == 0) {
                continue;
            }
            let nx = self_x + ox * step_i;
            if (nx < 0 || nx >= w) {
                continue;
            }
            let cand = input_buf[u32(ny) * params.width + u32(nx)];
            if (cand.z > 0.5) {
                let dx = f32(self_x) - cand.x;
                let dy = f32(self_y) - cand.y;
                let d2 = dx * dx + dy * dy;
                if (best.z < 0.5 || d2 < best_dist_sq) {
                    best = cand;
                    best_dist_sq = d2;
                }
            }
        }
    }
    output_buf[idx] = best;
}

@compute @workgroup_size(8, 8)
fn jfa_finalize(@builtin(global_invocation_id) gid: vec3<u32>) {
    let gy = gid.y + params.y_offset;
    if (gid.x >= params.width || gy >= params.height) {
        return;
    }
    let idx = gy * params.width + gid.x;
    let seed = input_buf[idx];
    if (seed.z > 0.5) {
        let sx = u32(clamp(i32(round(seed.x)), 0, i32(params.width) - 1));
        let sy = u32(clamp(i32(round(seed.y)), 0, i32(params.height) - 1));
        let src_idx = sy * params.width + sx;
        if (src_idx != idx) {
            base_color_buf[idx] = base_color_buf[src_idx];
            normal_buf[idx] = normal_buf[src_idx];
            orm_buf[idx] = orm_buf[src_idx];
            emissive_buf[idx] = emissive_buf[src_idx];
        }
    } else {
        normal_buf[idx] = vec4<f32>(0.5, 0.5, 1.0, 1.0);
    }
}

@compute @workgroup_size(8, 8)
fn jfa_finalize_single(@builtin(global_invocation_id) gid: vec3<u32>) {
    let gy = gid.y + params.y_offset;
    if (gid.x >= params.width || gy >= params.height) {
        return;
    }
    let idx = gy * params.width + gid.x;
    let seed = input_buf[idx];
    if (seed.z > 0.5) {
        let sx = u32(clamp(i32(round(seed.x)), 0, i32(params.width) - 1));
        let sy = u32(clamp(i32(round(seed.y)), 0, i32(params.height) - 1));
        let src_idx = sy * params.width + sx;
        if (src_idx != idx) {
            output_buf[idx] = output_buf[src_idx];
        }
    } else if (params.step_size == 1) {
        output_buf[idx] = vec4<f32>(0.5, 0.5, 1.0, 1.0);
    }
}
