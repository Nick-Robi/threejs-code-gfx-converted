struct AoParams {
    width: u32,
    height: u32,
    ray_count: u32,
    node_count: u32,
    tri_count: u32,
    seed: u32,
    multiply_existing: u32,
    _pad0: u32,
    max_distance: f32,
    bias: f32,
    _pad1: f32,
    _pad2: f32,
}

struct BvhNode {
    aabb_min: vec3<f32>,
    left_or_first: u32,
    aabb_max: vec3<f32>,
    tri_count: u32,
}

struct BvhTri {
    v0: vec3<f32>,
    _pad0: f32,
    e1: vec3<f32>,
    _pad1: f32,
    e2: vec3<f32>,
    _pad2: f32,
}

@group(0) @binding(0)
var<uniform> params: AoParams;

@group(0) @binding(1)
var<storage, read> world_pos_buf: array<vec4<f32>>;

@group(0) @binding(2)
var<storage, read> world_normal_buf: array<vec4<f32>>;

@group(0) @binding(3)
var<storage, read> nodes: array<BvhNode>;

@group(0) @binding(4)
var<storage, read> tris: array<BvhTri>;

@group(0) @binding(5)
var<storage, read_write> orm_buf: array<vec4<f32>>;

fn pcg_hash(v_in: u32) -> u32 {
    let state = v_in * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn radical_inverse_vdc(bits_in: u32) -> f32 {
    var bits = bits_in;
    bits = (bits << 16u) | (bits >> 16u);
    bits = ((bits & 0x55555555u) << 1u) | ((bits & 0xAAAAAAAAu) >> 1u);
    bits = ((bits & 0x33333333u) << 2u) | ((bits & 0xCCCCCCCCu) >> 2u);
    bits = ((bits & 0x0F0F0F0Fu) << 4u) | ((bits & 0xF0F0F0F0u) >> 4u);
    bits = ((bits & 0x00FF00FFu) << 8u) | ((bits & 0xFF00FF00u) >> 8u);
    return f32(bits) * 2.3283064365386963e-10;
}

fn safe_inv_dir(d: vec3<f32>) -> vec3<f32> {
    let ix = select(1e30, 1.0 / d.x, abs(d.x) > 1e-8);
    let iy = select(1e30, 1.0 / d.y, abs(d.y) > 1e-8);
    let iz = select(1e30, 1.0 / d.z, abs(d.z) > 1e-8);
    return vec3<f32>(ix, iy, iz);
}

fn hit_aabb(origin: vec3<f32>, inv_dir: vec3<f32>, bmin: vec3<f32>, bmax: vec3<f32>, t_max: f32) -> bool {
    let t0 = (bmin - origin) * inv_dir;
    let t1 = (bmax - origin) * inv_dir;
    let tmin = min(t0, t1);
    let tmax = max(t0, t1);
    let near_t = max(max(tmin.x, tmin.y), max(tmin.z, 0.0));
    let far_t = min(min(tmax.x, tmax.y), min(tmax.z, t_max));
    return far_t >= near_t;
}

fn hit_triangle(origin: vec3<f32>, dir: vec3<f32>, tri: BvhTri, t_max: f32) -> bool {
    let pvec = cross(dir, tri.e2);
    let det = dot(tri.e1, pvec);
    if (abs(det) <= 1e-7) {
        return false;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - tri.v0;
    let u = dot(tvec, pvec) * inv_det;
    if (u < 0.0 || u > 1.0) {
        return false;
    }
    let qvec = cross(tvec, tri.e1);
    let v = dot(dir, qvec) * inv_det;
    if (v < 0.0 || (u + v) > 1.0) {
        return false;
    }
    let t = dot(tri.e2, qvec) * inv_det;
    return t > 0.0 && t < t_max;
}

fn trace_any_hit(origin: vec3<f32>, dir: vec3<f32>, t_max: f32) -> bool {
    if (params.node_count == 0u || params.tri_count == 0u) {
        return false;
    }
    let inv_dir = safe_inv_dir(dir);
    var stack: array<u32, 64>;
    var sp: u32 = 0u;
    stack[0u] = 0u;
    sp = 1u;

    while (sp > 0u) {
        sp = sp - 1u;
        let node_idx = stack[sp];
        let node = nodes[node_idx];
        if (!hit_aabb(origin, inv_dir, node.aabb_min, node.aabb_max, t_max)) {
            continue;
        }
        if (node.tri_count > 0u) {
            let end_tri = node.left_or_first + node.tri_count;
            for (var ti = node.left_or_first; ti < end_tri; ti = ti + 1u) {
                if (hit_triangle(origin, dir, tris[ti], t_max)) {
                    return true;
                }
            }
        } else {
            let left_idx = node.left_or_first;
            let right_idx = left_idx + 1u;
            if (sp + 2u <= 64u) {
                stack[sp] = right_idx;
                sp = sp + 1u;
                stack[sp] = left_idx;
                sp = sp + 1u;
            }
        }
    }
    return false;
}

@compute @workgroup_size(8, 8)
fn bvh_ao_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }
    let idx = gid.y * params.width + gid.x;
    let wp = world_pos_buf[idx];
    if (wp.w < 0.25) {
        return;
    }

    let wn_raw = world_normal_buf[idx].xyz;
    let wn_len = length(wn_raw);
    let n = select(vec3<f32>(0.0, 1.0, 0.0), wn_raw / wn_len, wn_len > 1e-6);

    let sign_z = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (sign_z + n.z);
    let b = n.x * n.y * a;
    let tangent = vec3<f32>(1.0 + sign_z * n.x * n.x * a, sign_z * b, -sign_z * n.x);
    let bitangent = vec3<f32>(b, sign_z + n.y * n.y * a, -n.y);

    let h0 = pcg_hash(gid.x ^ (gid.y * 1664525u) ^ (params.seed * 1013904223u));
    let h1 = pcg_hash(h0 ^ 0x9e3779b9u);
    let jx = f32(h0 & 0x00FFFFFFu) / 16777216.0;
    let jy = f32(h1 & 0x00FFFFFFu) / 16777216.0;

    let origin = wp.xyz + n * params.bias;
    let rays = max(params.ray_count, 1u);
    var occluded: u32 = 0u;

    for (var i: u32 = 0u; i < rays; i = i + 1u) {
        let u1 = fract((f32(i) + 0.5) / f32(rays) + jx);
        let u2 = fract(radical_inverse_vdc(i) + jy);
        let r = sqrt(clamp(u1, 0.0, 0.999999));
        let phi = 6.28318530718 * u2;
        let local_dir = vec3<f32>(r * cos(phi), r * sin(phi), sqrt(max(0.0, 1.0 - u1)));
        let ray_dir = normalize(tangent * local_dir.x + bitangent * local_dir.y + n * local_dir.z);
        if (trace_any_hit(origin, ray_dir, params.max_distance)) {
            occluded = occluded + 1u;
        }
    }

    let ao = clamp(1.0 - f32(occluded) / f32(rays), 0.0, 1.0);
    var cur = orm_buf[idx];
    cur.x = select(ao, cur.x * ao, params.multiply_existing != 0u);
    orm_buf[idx] = cur;
}
