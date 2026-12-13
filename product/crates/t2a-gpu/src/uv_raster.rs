use glam::{Vec2, Vec3};
use t2a_types::ConditionedSubmeshData;

#[derive(Debug, Clone)]
pub struct UvGeometryBuffers {
    pub width: u32,
    pub height: u32,
    pub world_pos: Vec<f32>,
    pub world_normal: Vec<f32>,
}

fn edge_fn(a: Vec2, b: Vec2, p: Vec2) -> f32 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

pub fn rasterize_uv_geometry(
    submeshes: &[&ConditionedSubmeshData],
    width: u32,
    height: u32,
    origin_bottom_left: bool,
) -> UvGeometryBuffers {
    let total = (width as usize) * (height as usize);
    let mut world_pos = vec![0.0f32; total * 4];
    let mut world_normal = vec![0.0f32; total * 4];
    let mut priority = vec![0u8; total];
    if width == 0 || height == 0 {
        return UvGeometryBuffers {
            width,
            height,
            world_pos,
            world_normal,
        };
    }

    let wf = width as f32;
    let hf = height as f32;
    let inv_w = 1.0 / wf;
    let inv_h = 1.0 / hf;

    for sub in submeshes {
        let vert_count = (sub.positions.len() / 3)
            .min(sub.normals.len() / 3)
            .min(sub.bake_uvs.len() / 2);
        for &[a, b, c] in sub.indices.as_chunks::<3>().0 {
            let (i0, i1, i2) = (a as usize, b as usize, c as usize);
            if i0 >= vert_count || i1 >= vert_count || i2 >= vert_count {
                continue;
            }
            let uv0 = Vec2::new(sub.bake_uvs[i0 * 2], sub.bake_uvs[i0 * 2 + 1]);
            let uv1 = Vec2::new(sub.bake_uvs[i1 * 2], sub.bake_uvs[i1 * 2 + 1]);
            let uv2 = Vec2::new(sub.bake_uvs[i2 * 2], sub.bake_uvs[i2 * 2 + 1]);
            let area = edge_fn(uv0, uv1, uv2);
            if !area.is_finite() || area.abs() <= 1e-12 {
                continue;
            }
            let inv_area = 1.0 / area;

            let p0 = Vec3::from_slice(&sub.positions[i0 * 3..i0 * 3 + 3]);
            let p1 = Vec3::from_slice(&sub.positions[i1 * 3..i1 * 3 + 3]);
            let p2 = Vec3::from_slice(&sub.positions[i2 * 3..i2 * 3 + 3]);
            let face_n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
            let n0 = Vec3::from_slice(&sub.normals[i0 * 3..i0 * 3 + 3]);
            let n1 = Vec3::from_slice(&sub.normals[i1 * 3..i1 * 3 + 3]);
            let n2 = Vec3::from_slice(&sub.normals[i2 * 3..i2 * 3 + 3]);

            let min_u = uv0.x.min(uv1.x).min(uv2.x);
            let max_u = uv0.x.max(uv1.x).max(uv2.x);
            let min_v = uv0.y.min(uv1.y).min(uv2.y);
            let max_v = uv0.y.max(uv1.y).max(uv2.y);

            let (y0_f, y1_f) = if origin_bottom_left {
                (min_v * hf, max_v * hf)
            } else {
                ((1.0 - max_v) * hf, (1.0 - min_v) * hf)
            };
            let min_x = ((min_u * wf).floor() as i32 - 1).clamp(0, width as i32 - 1) as u32;
            let max_x = ((max_u * wf).ceil() as i32 + 1).clamp(0, width as i32 - 1) as u32;
            let min_y = (y0_f.floor() as i32 - 1).clamp(0, height as i32 - 1) as u32;
            let max_y = (y1_f.ceil() as i32 + 1).clamp(0, height as i32 - 1) as u32;

            for py in min_y..=max_y {
                let v = if origin_bottom_left {
                    (py as f32 + 0.5) * inv_h
                } else {
                    1.0 - (py as f32 + 0.5) * inv_h
                };
                for px in min_x..=max_x {
                    let u = (px as f32 + 0.5) * inv_w;
                    let pt = Vec2::new(u, v);
                    let w0 = edge_fn(uv1, uv2, pt) * inv_area;
                    let w1 = edge_fn(uv2, uv0, pt) * inv_area;
                    let w2 = 1.0 - w0 - w1;
                    let exact = w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4;
                    let idx = (py as usize) * (width as usize) + (px as usize);
                    if !exact && priority[idx] >= 2 {
                        continue;
                    }
                    let (bw0, bw1, bw2, prio) = if exact {
                        (w0, w1, w2, 2u8)
                    } else {
                        let cw0 = w0.max(0.0);
                        let cw1 = w1.max(0.0);
                        let cw2 = w2.max(0.0);
                        let sum = cw0 + cw1 + cw2;
                        if sum <= 1e-6 {
                            continue;
                        }
                        let (bw0, bw1, bw2) = (cw0 / sum, cw1 / sum, cw2 / sum);
                        let clamped_uv = uv0 * bw0 + uv1 * bw1 + uv2 * bw2;
                        let du_px = (clamped_uv.x - u) * wf;
                        let dv_px = (clamped_uv.y - v) * hf;
                        if du_px * du_px + dv_px * dv_px > 1.6 {
                            continue;
                        }
                        (bw0, bw1, bw2, 1u8)
                    };

                    priority[idx] = prio;
                    let pos = p0 * bw0 + p1 * bw1 + p2 * bw2;
                    let mut norm = (n0 * bw0 + n1 * bw1 + n2 * bw2).normalize_or_zero();
                    if norm.length_squared() < 0.25 {
                        norm = if face_n.length_squared() > 0.25 {
                            face_n
                        } else {
                            Vec3::Y
                        };
                    }
                    let base = idx * 4;
                    world_pos[base] = pos.x;
                    world_pos[base + 1] = pos.y;
                    world_pos[base + 2] = pos.z;
                    world_pos[base + 3] = 1.0;
                    world_normal[base] = norm.x;
                    world_normal[base + 1] = norm.y;
                    world_normal[base + 2] = norm.z;
                    world_normal[base + 3] = 1.0;
                }
            }
        }
    }

    UvGeometryBuffers {
        width,
        height,
        world_pos,
        world_normal,
    }
}
