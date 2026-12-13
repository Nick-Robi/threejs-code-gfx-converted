use glam::{Mat3, Mat4, Quat, Vec3};
use gltf_json as json;
use gltf_json::scene::UnitQuaternion;
use t2a_types::{SpineSamplePoint, TransformTrs};

pub const EPS_IDENTITY: f32 = 1e-6;
const EPS_CONSISTENCY: f32 = 1e-3;

pub fn sanitize_vec3(v: [f32; 3], fallback: [f32; 3]) -> Vec3 {
    Vec3::new(
        if v[0].is_finite() { v[0] } else { fallback[0] },
        if v[1].is_finite() { v[1] } else { fallback[1] },
        if v[2].is_finite() { v[2] } else { fallback[2] },
    )
}

pub fn sanitize_quat(q: [f32; 4]) -> Quat {
    if !q.iter().all(|c| c.is_finite()) {
        return Quat::IDENTITY;
    }
    let raw = Quat::from_xyzw(q[0], q[1], q[2], q[3]);
    let len_sq = raw.length_squared();
    if len_sq > 1e-12 {
        raw / len_sq.sqrt()
    } else {
        Quat::IDENTITY
    }
}

pub fn sanitize_trs(trs: &TransformTrs) -> TransformTrs {
    TransformTrs {
        position: sanitize_vec3(trs.position, [0.0, 0.0, 0.0]).to_array(),
        rotation: sanitize_quat(trs.rotation).to_array(),
        scale: sanitize_vec3(trs.scale, [1.0, 1.0, 1.0]).to_array(),
    }
}

pub fn is_identity_trs(trs: &TransformTrs) -> bool {
    let clean = sanitize_trs(trs);
    let pos_id = clean.position.iter().all(|v| v.abs() <= EPS_IDENTITY);
    let q = clean.rotation;
    let rot_id = q[0].abs() <= EPS_IDENTITY
        && q[1].abs() <= EPS_IDENTITY
        && q[2].abs() <= EPS_IDENTITY
        && (q[3].abs() - 1.0).abs() <= EPS_IDENTITY;
    let scale_id = clean.scale.iter().all(|v| (*v - 1.0).abs() <= EPS_IDENTITY);
    pos_id && rot_id && scale_id
}

pub fn trs_to_mat4(trs: &TransformTrs) -> Mat4 {
    let clean = sanitize_trs(trs);
    Mat4::from_scale_rotation_translation(
        Vec3::from_array(clean.scale),
        Quat::from_xyzw(
            clean.rotation[0],
            clean.rotation[1],
            clean.rotation[2],
            clean.rotation[3],
        ),
        Vec3::from_array(clean.position),
    )
}

pub fn rigid_inverse_local(
    parent_pos: Vec3,
    parent_rot: Quat,
    child_pos: Vec3,
    child_rot: Quat,
) -> (Vec3, Quat) {
    let inv_rot = parent_rot.normalize().conjugate();
    let local_pos = inv_rot * (child_pos - parent_pos);
    let local_rot = (inv_rot * child_rot.normalize()).normalize();
    (local_pos, local_rot)
}

fn matrices_approx_equal(a: Mat4, b: Mat4, eps: f32) -> bool {
    a.to_cols_array()
        .iter()
        .zip(b.to_cols_array().iter())
        .all(|(x, y)| (x - y).abs() <= eps)
}

pub fn compute_parent_relative_trs(
    parent_world: &TransformTrs,
    child_local: &TransformTrs,
    child_world: &TransformTrs,
) -> TransformTrs {
    let p_clean = sanitize_trs(parent_world);
    let c_local = sanitize_trs(child_local);
    let c_world = sanitize_trs(child_world);
    let m_parent = trs_to_mat4(&p_clean);
    let m_world = trs_to_mat4(&c_world);
    if matrices_approx_equal(m_parent * trs_to_mat4(&c_local), m_world, EPS_CONSISTENCY) {
        return c_local;
    }
    if m_parent.determinant().abs() > 1e-8 {
        let m_rel = m_parent.inverse() * m_world;
        let trans = m_rel.w_axis.truncate();
        let (c0, c1, c2) = (
            m_rel.x_axis.truncate(),
            m_rel.y_axis.truncate(),
            m_rel.z_axis.truncate(),
        );
        let (mut sx, sy, sz) = (c0.length(), c1.length(), c2.length());
        if sx > 1e-8 && sy > 1e-8 && sz > 1e-8 {
            if m_rel.determinant() < 0.0 {
                sx = -sx;
            }
            let (x, y, z) = (c0 / sx, c1 / sy, c2 / sz);
            if x.dot(y).abs() < 1e-2 && y.dot(z).abs() < 1e-2 && z.dot(x).abs() < 1e-2 {
                let rot = Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize();
                return TransformTrs {
                    position: trans.to_array(),
                    rotation: rot.to_array(),
                    scale: [sx, sy, sz],
                };
            }
        }
    }
    let (l_pos, l_rot) = rigid_inverse_local(
        Vec3::from_array(p_clean.position),
        sanitize_quat(p_clean.rotation),
        Vec3::from_array(c_world.position),
        sanitize_quat(c_world.rotation),
    );
    let safe_div = |num: f32, den: f32| if den.abs() > 1e-8 { num / den } else { num };
    TransformTrs {
        position: l_pos.to_array(),
        rotation: l_rot.to_array(),
        scale: [
            safe_div(c_world.scale[0], p_clean.scale[0]),
            safe_div(c_world.scale[1], p_clean.scale[1]),
            safe_div(c_world.scale[2], p_clean.scale[2]),
        ],
    }
}

pub fn spine_sample_frame_quat(sample: &SpineSamplePoint) -> Quat {
    let y_raw = sanitize_vec3(sample.tangent, [0.0, 1.0, 0.0]);
    let y = if y_raw.length_squared() > 1e-12 {
        y_raw.normalize()
    } else {
        Vec3::Y
    };
    let n_raw = sanitize_vec3(sample.normal, [1.0, 0.0, 0.0]);
    let mut x = n_raw - y * n_raw.dot(y);
    if x.length_squared() <= 1e-12 {
        let fallback = if y.x.abs() < 0.9 { Vec3::X } else { Vec3::Z };
        x = fallback - y * fallback.dot(y);
    }
    x = x.normalize();
    let z = x.cross(y).normalize();
    Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize()
}

pub fn apply_trs(node: &mut json::Node, trs: &TransformTrs) {
    let clean = sanitize_trs(trs);
    if clean.position.iter().any(|v| v.abs() > EPS_IDENTITY) {
        node.translation = Some(clean.position);
    }
    let q = clean.rotation;
    let rot_id = q[0].abs() <= EPS_IDENTITY
        && q[1].abs() <= EPS_IDENTITY
        && q[2].abs() <= EPS_IDENTITY
        && (q[3].abs() - 1.0).abs() <= EPS_IDENTITY;
    if !rot_id {
        node.rotation = Some(UnitQuaternion(q));
    }
    if clean.scale.iter().any(|v| (*v - 1.0).abs() > EPS_IDENTITY) {
        node.scale = Some(clean.scale);
    }
}
