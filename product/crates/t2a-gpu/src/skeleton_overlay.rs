use std::collections::HashMap;
use std::f32::consts::TAU;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use t2a_types::SkeletonIr;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct OverlayVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

impl OverlayVertex {
    pub const ATTRS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x4,
    ];

    pub const fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

const HIERARCHY_BONE_COLOR: [f32; 4] = [0.22, 0.74, 0.97, 0.92];
const CURVE_BONE_COLOR: [f32; 4] = [0.98, 0.72, 0.16, 0.98];
const JOINT_DIAMOND_COLOR: [f32; 4] = [1.0, 0.88, 0.35, 1.0];
const SPINE_AXIS_COLOR: [f32; 4] = [0.96, 0.45, 0.71, 0.95];
const SPINE_RING_COLOR: [f32; 4] = [0.18, 0.88, 0.76, 0.85];

fn push_segment(out: &mut Vec<OverlayVertex>, a: Vec3, b: Vec3, color: [f32; 4]) {
    if !(a.is_finite() && b.is_finite()) {
        return;
    }
    out.push(OverlayVertex {
        position: a.to_array(),
        color,
    });
    out.push(OverlayVertex {
        position: b.to_array(),
        color,
    });
}

fn push_octahedron(out: &mut Vec<OverlayVertex>, center: Vec3, radius: f32, color: [f32; 4]) {
    let r = radius.max(0.004);
    let px = center + Vec3::X * r;
    let nx = center - Vec3::X * r;
    let py = center + Vec3::Y * r;
    let ny = center - Vec3::Y * r;
    let pz = center + Vec3::Z * r;
    let nz = center - Vec3::Z * r;

    for &(a, b) in &[
        (py, px),
        (py, pz),
        (py, nx),
        (py, nz),
        (ny, px),
        (ny, pz),
        (ny, nx),
        (ny, nz),
        (px, pz),
        (pz, nx),
        (nx, nz),
        (nz, px),
    ] {
        push_segment(out, a, b, color);
    }
}

fn orthonormal_ring_frame(normal: Vec3, binormal: Vec3, tangent: Vec3) -> (Vec3, Vec3) {
    let mut n = normal.normalize_or_zero();
    let mut b = binormal.normalize_or_zero();
    let t = tangent.normalize_or_zero();
    if n.length_squared() < 0.25 {
        let ref_axis = if t.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        n = t.cross(ref_axis).normalize_or_zero();
        if n.length_squared() < 0.25 {
            n = Vec3::X;
        }
    }
    if b.length_squared() < 0.25 || n.dot(b).abs() > 0.98 {
        let axis = if t.length_squared() > 0.25 { t } else { Vec3::Y };
        b = axis.cross(n).normalize_or_zero();
        if b.length_squared() < 0.25 {
            let alt = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
            b = n.cross(alt).normalize_or_zero();
        }
    } else {
        b = (b - n * n.dot(b)).normalize_or_zero();
    }
    (n, b)
}

fn push_spine_ring(
    out: &mut Vec<OverlayVertex>,
    center: Vec3,
    normal: Vec3,
    binormal: Vec3,
    tangent: Vec3,
    radius: f32,
    segments: u32,
) {
    let r = radius.max(0.003);
    let (n, b) = orthonormal_ring_frame(normal, binormal, tangent);
    let segs = segments.max(8);
    let mut prev = center + n * r;
    for i in 1..=segs {
        let theta = (i as f32 / segs as f32) * TAU;
        let curr = center + (n * theta.cos() + b * theta.sin()) * r;
        push_segment(out, prev, curr, SPINE_RING_COLOR);
        prev = curr;
    }
}

pub fn build_skeleton_overlay_vertices(skeleton: &SkeletonIr) -> Vec<OverlayVertex> {
    let mut verts = Vec::new();
    let diag = Vec3::from(skeleton.pivot_normalization.normalized_bounds.size())
        .length()
        .max(0.25);
    let min_marker = (diag * 0.012).clamp(0.005, 0.05);
    let max_marker = (diag * 0.06).clamp(0.02, 0.35);

    let node_pos: HashMap<&str, Vec3> = skeleton
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), Vec3::from(n.pivot_origin)))
        .collect();
    for node in &skeleton.nodes {
        let pos = Vec3::from(node.pivot_origin);
        if let Some(pid) = &node.parent_id {
            if let Some(&ppos) = node_pos.get(pid.as_str()) {
                push_segment(&mut verts, ppos, pos, HIERARCHY_BONE_COLOR);
            }
        }
        push_octahedron(&mut verts, pos, min_marker * 0.85, HIERARCHY_BONE_COLOR);
    }

    let joint_pos: HashMap<&str, Vec3> = skeleton
        .curve_skeleton_joints
        .iter()
        .map(|j| (j.id.as_str(), Vec3::from(j.position)))
        .collect();
    for joint in &skeleton.curve_skeleton_joints {
        let pos = Vec3::from(joint.position);
        if let Some(pid) = &joint.parent_id {
            if let Some(&ppos) = joint_pos.get(pid.as_str()) {
                push_segment(&mut verts, ppos, pos, CURVE_BONE_COLOR);
            }
        }
        let marker_r = (joint.radius * 0.35).clamp(min_marker, max_marker);
        push_octahedron(&mut verts, pos, marker_r, JOINT_DIAMOND_COLOR);
    }

    for spine in &skeleton.primitive_spines {
        for pair in spine.samples.windows(2) {
            push_segment(
                &mut verts,
                Vec3::from(pair[0].position),
                Vec3::from(pair[1].position),
                SPINE_AXIS_COLOR,
            );
        }
        if spine.closed && spine.samples.len() >= 3 {
            let first = &spine.samples[0];
            let last = &spine.samples[spine.samples.len() - 1];
            push_segment(
                &mut verts,
                Vec3::from(last.position),
                Vec3::from(first.position),
                SPINE_AXIS_COLOR,
            );
        }
        let sample_count = spine.samples.len();
        let stride = (sample_count / 10).max(1);
        for (idx, sample) in spine.samples.iter().enumerate() {
            if idx == 0 || idx + 1 == sample_count || idx % stride == 0 {
                let ring_r = if sample.radius.is_finite() && sample.radius > 1e-4 {
                    sample.radius
                } else {
                    min_marker * 1.5
                };
                push_spine_ring(
                    &mut verts,
                    Vec3::from(sample.position),
                    Vec3::from(sample.normal),
                    Vec3::from(sample.binormal),
                    Vec3::from(sample.tangent),
                    ring_r,
                    16,
                );
            }
        }
    }

    verts
}
