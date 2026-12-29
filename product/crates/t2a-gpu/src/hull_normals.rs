use std::collections::HashMap;

use glam::Vec3;
use wgpu::util::DeviceExt;

use crate::MeshVertex;

pub(crate) struct HullNormals {
    pub buffer: wgpu::Buffer,
    splits: Vec<(usize, usize)>,
}

impl HullNormals {
    pub fn new(device: &wgpu::Device, vertices: &[MeshVertex]) -> Self {
        let mut first = HashMap::with_capacity(vertices.len());
        let mut splits = Vec::new();
        for (i, vertex) in vertices.iter().enumerate() {
            let key = vertex.position.map(|v| if v == 0. { 0 } else { v.to_bits() });
            let other = *first.entry(key).or_insert(i);
            if other != i {
                splits.push((other, i));
            }
        }
        let normals = smooth(vertices, &splits);
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("t2a-vp-hull-normals"),
            contents: bytemuck::cast_slice(&normals),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        Self { buffer, splits }
    }

    pub fn update(&self, queue: &wgpu::Queue, vertices: &[MeshVertex]) {
        let normals = smooth(vertices, &self.splits);
        queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&normals));
    }

    pub const fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![5 => Float32x3];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<[f32; 3]>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRS,
        }
    }
}

fn smooth(vertices: &[MeshVertex], splits: &[(usize, usize)]) -> Vec<[f32; 3]> {
    let mut normals: Vec<_> = vertices.iter().map(|v| v.normal).collect();
    let count = splits.partition_point(|&(_, i)| i < vertices.len());
    for &(root, i) in &splits[..count] {
        normals[root] = (Vec3::from(normals[root]) + Vec3::from(normals[i])).to_array();
    }
    for &(root, i) in &splits[..count] {
        if Vec3::from(normals[root]).length_squared() > 1e-10 {
            normals[i] = normals[root];
        }
    }
    for (normal, vertex) in normals.iter_mut().zip(vertices) {
        if Vec3::from(*normal).length_squared() <= 1e-10 {
            *normal = vertex.normal;
        }
    }
    normals
}
