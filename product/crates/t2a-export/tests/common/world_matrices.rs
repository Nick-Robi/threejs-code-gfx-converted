use std::collections::HashMap;

use glam::{Mat4, Quat, Vec3};

pub fn compose_gltf_world_matrices(doc: &gltf::Gltf) -> HashMap<String, Mat4> {
    fn walk(node: gltf::Node<'_>, parent_mat: Mat4, out: &mut HashMap<String, Mat4>) {
        let (t, r, s) = node.transform().decomposed();
        let local = Mat4::from_scale_rotation_translation(
            Vec3::from_array(s),
            Quat::from_xyzw(r[0], r[1], r[2], r[3]),
            Vec3::from_array(t),
        );
        let world = parent_mat * local;
        if let Some(name) = node.name() {
            out.insert(name.to_string(), world);
        }
        for child in node.children() {
            walk(child, world, out);
        }
    }
    let mut map = HashMap::new();
    for scene in doc.scenes() {
        for root in scene.nodes() {
            walk(root, Mat4::IDENTITY, &mut map);
        }
    }
    map
}
