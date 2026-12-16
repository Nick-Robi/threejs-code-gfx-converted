use std::collections::HashMap;
use std::f32::consts::TAU;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use t2a_types::{CharacterPhysicsIr, ColliderShapeKind, SkeletonIr};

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
const COLLIDER_EMERALD_COLOR: [f32; 4] = [0.16, 0.90, 0.56, 0.95];
const SPRING_CYAN_COLOR: [f32; 4] = [0.12, 0.88, 0.98, 0.96];
const JIGGLE_CORAL_COLOR: [f32; 4] = [1.0, 0.44, 0.38, 0.98];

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

fn push_circle_ring(
    out: &mut Vec<OverlayVertex>,
    center: Vec3,
    u: Vec3,
    v: Vec3,
    radius: f32,
    segments: u32,
    color: [f32; 4],
) {
    let r = radius.max(0.004);
    let segs = segments.max(8);
    let mut prev = center + u * r;
    for i in 1..=segs {
        let theta = (i as f32 / segs as f32) * TAU;
        let curr = center + (u * theta.cos() + v * theta.sin()) * r;
        push_segment(out, prev, curr, color);
        prev = curr;
    }
}

fn push_sphere_wireframe(out: &mut Vec<OverlayVertex>, center: Vec3, radius: f32, color: [f32; 4]) {
    push_circle_ring(out, center, Vec3::X, Vec3::Y, radius, 18, color);
    push_circle_ring(out, center, Vec3::Y, Vec3::Z, radius, 18, color);
    push_circle_ring(out, center, Vec3::X, Vec3::Z, radius, 18, color);
}

fn push_capsule_wireframe(out: &mut Vec<OverlayVertex>, a: Vec3, b: Vec3, radius: f32, color: [f32; 4]) {
    let axis = b - a;
    if axis.length_squared() < 1e-6 {
        push_sphere_wireframe(out, a, radius, color);
        return;
    }
    let dir = axis.normalize();
    let ref_ax = if dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = dir.cross(ref_ax).normalize();
    let v = dir.cross(u).normalize();
    let r = radius.max(0.004);
    push_circle_ring(out, a, u, v, r, 16, color);
    push_circle_ring(out, a, u, dir, r, 16, color);
    push_circle_ring(out, a, v, dir, r, 16, color);
    push_circle_ring(out, b, u, v, r, 16, color);
    push_circle_ring(out, b, u, dir, r, 16, color);
    push_circle_ring(out, b, v, dir, r, 16, color);
    for side in [u, -u, v, -v] {
        push_segment(out, a + side * r, b + side * r, color);
    }
}

fn bone_anchor(name: &str) -> Vec3 {
    let lower = name.to_ascii_lowercase();
    if lower.contains("head") {
        Vec3::new(0.0, 1.54, 0.0)
    } else if lower.contains("neck") {
        Vec3::new(0.0, 1.44, 0.0)
    } else if lower.contains("chestjiggle_l") || (lower.contains("chest") && lower.contains("left")) {
        Vec3::new(-0.085, 1.28, 0.11)
    } else if lower.contains("chestjiggle_r") || (lower.contains("chest") && lower.contains("right")) {
        Vec3::new(0.085, 1.28, 0.11)
    } else if lower.contains("chest") || lower.contains("upperchest") {
        Vec3::new(0.0, 1.22, 0.0)
    } else if lower.contains("spine") {
        Vec3::new(0.0, 1.06, 0.0)
    } else if lower.contains("hips") || lower.contains("pelvis") {
        Vec3::new(0.0, 0.92, 0.0)
    } else if lower.contains("left") && (lower.contains("upperleg") || lower.contains("thigh")) {
        Vec3::new(-0.10, 0.88, 0.0)
    } else if lower.contains("right") && (lower.contains("upperleg") || lower.contains("thigh")) {
        Vec3::new(0.10, 0.88, 0.0)
    } else if lower.contains("hair") && lower.contains("left") {
        Vec3::new(-0.11, 1.52, -0.02)
    } else if lower.contains("hair") && lower.contains("right") {
        Vec3::new(0.11, 1.52, -0.02)
    } else if lower.contains("hair") {
        Vec3::new(0.0, 1.52, -0.11)
    } else if lower.contains("skirt") {
        Vec3::new(0.0, 0.86, -0.11)
    } else if lower.contains("left") {
        Vec3::new(-0.14, 1.15, 0.0)
    } else if lower.contains("right") {
        Vec3::new(0.14, 1.15, 0.0)
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    }
}

pub fn build_physics_overlay_vertices(physics: &CharacterPhysicsIr) -> Vec<OverlayVertex> {
    let mut verts = Vec::new();

    for col in &physics.colliders {
        let base = bone_anchor(&col.bone_name);
        let p0 = base + Vec3::from(col.offset);
        let p1 = base + Vec3::from(col.tail);
        let r = if col.radius.is_finite() { col.radius.max(0.008) } else { 0.05 };
        match col.shape {
            ColliderShapeKind::Sphere => push_sphere_wireframe(&mut verts, p0, r, COLLIDER_EMERALD_COLOR),
            ColliderShapeKind::Capsule => push_capsule_wireframe(&mut verts, p0, p1, r, COLLIDER_EMERALD_COLOR),
        }
    }

    for (chain_idx, chain) in physics.springs.iter().enumerate() {
        let mut prev_pos: Option<Vec3> = None;
        let lateral = ((chain_idx as f32) - (physics.springs.len().saturating_sub(1) as f32) * 0.5) * 0.025;
        for (j_idx, joint) in chain.joints.iter().enumerate() {
            let gdir = Vec3::from(joint.gravity_dir).normalize_or_zero();
            let step_dir = if gdir.length_squared() > 0.25 { gdir } else { Vec3::NEG_Y };
            let pos = if j_idx == 0 {
                bone_anchor(&joint.bone_name) + Vec3::new(lateral, 0.0, 0.0)
            } else {
                prev_pos.unwrap_or_else(|| bone_anchor(&joint.bone_name)) + step_dir * 0.14
            };
            if let Some(prev) = prev_pos {
                push_segment(&mut verts, prev, pos, SPRING_CYAN_COLOR);
            }
            let hr = if joint.hit_radius.is_finite() { joint.hit_radius.clamp(0.012, 0.08) } else { 0.024 };
            push_octahedron(&mut verts, pos, hr, SPRING_CYAN_COLOR);
            prev_pos = Some(pos);
        }
    }

    for zone in &physics.jiggle_zones {
        let mut pos = bone_anchor(&zone.bone_name);
        let lower_name = zone.name.to_ascii_lowercase();
        if pos.x.abs() < 1e-4 {
            if lower_name.contains("left") {
                pos.x = -0.085;
            } else if lower_name.contains("right") {
                pos.x = 0.085;
            }
        }
        let r = if zone.squash_limit.is_finite() {
            (zone.squash_limit * 0.32).clamp(0.024, 0.085)
        } else {
            0.04
        };
        push_octahedron(&mut verts, pos, r, JIGGLE_CORAL_COLOR);
        push_circle_ring(&mut verts, pos, Vec3::X, Vec3::Z, r * 1.15, 14, JIGGLE_CORAL_COLOR);
    }

    verts
}
