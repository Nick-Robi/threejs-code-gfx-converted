struct SsaaParams {
    in_width: u32,
    in_height: u32,
    out_width: u32,
    out_height: u32,
    factor: u32,
    mode: u32,
    flip_y: u32,
    _pad: u32,
}

@group(0) @binding(0)
var<uniform> params: SsaaParams;

@group(0) @binding(1)
var<storage, read> src_buf: array<vec4<f32>>;

@group(0) @binding(2)
var<storage, read_write> dst_buf: array<vec4<f32>>;

@compute @workgroup_size(8, 8)
fn ssaa_downsample(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.out_width || gid.y >= params.out_height) {
        return;
    }

    let factor = max(params.factor, 1u);
    let out_idx = gid.y * params.out_width + gid.x;

    if (params.mode == 1u) {
        var acc = vec3<f32>(0.0, 0.0, 0.0);
        for (var dy: u32 = 0u; dy < factor; dy = dy + 1u) {
            let sy_raw = gid.y * factor + dy;
            let sy = select(sy_raw, (params.in_height - 1u) - sy_raw, params.flip_y != 0u);
            for (var dx: u32 = 0u; dx < factor; dx = dx + 1u) {
                let sx = gid.x * factor + dx;
                let s = src_buf[sy * params.in_width + sx];
                let decoded = s.xyz * 2.0 - vec3<f32>(1.0, 1.0, 1.0);
                let l = length(decoded);
                let safe_n = select(vec3<f32>(0.0, 0.0, 1.0), decoded / l, l > 1e-6);
                acc = acc + safe_n;
            }
        }
        let acc_len = length(acc);
        let unit_n = select(vec3<f32>(0.0, 0.0, 1.0), acc / acc_len, acc_len > 1e-6);
        dst_buf[out_idx] = vec4<f32>(unit_n * 0.5 + vec3<f32>(0.5, 0.5, 0.5), 1.0);
        return;
    }

    var sum = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    let inv_count = 1.0 / f32(factor * factor);
    for (var dy: u32 = 0u; dy < factor; dy = dy + 1u) {
        let sy_raw = gid.y * factor + dy;
        let sy = select(sy_raw, (params.in_height - 1u) - sy_raw, params.flip_y != 0u);
        for (var dx: u32 = 0u; dx < factor; dx = dx + 1u) {
            let sx = gid.x * factor + dx;
            sum = sum + src_buf[sy * params.in_width + sx];
        }
    }
    dst_buf[out_idx] = sum * inv_count;
}
