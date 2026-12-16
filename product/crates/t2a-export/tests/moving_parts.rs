pub mod common;

use std::collections::HashSet;

use glam::{Mat4, Quat, Vec3};
use gltf::{Gltf, Node};
use t2a_export::{glb_merge::consolidate_scene, write_canonical_glb, CanonicalGlbInput};
use t2a_types::{
    ConditionedSubmeshData, EncodedMaterialTextures, SkeletonIr, SkeletonNodeIr, SkeletonNodeKind,
    T2aResult, TransformTrs,
};

const EPS: f32 = 1e-5;

struct Scene {
    skeleton: SkeletonIr,
    parts: Vec<ConditionedSubmeshData>,
    owners: Vec<usize>,
}

fn trs(matrix: Mat4) -> TransformTrs {
    let (scale, rotation, position) = matrix.to_scale_rotation_translation();
    TransformTrs {
        position: position.to_array(),
        rotation: rotation.to_array(),
        scale: scale.to_array(),
    }
}

impl Scene {
    fn new() -> Self {
        let mut scene = Self {
            skeleton: SkeletonIr {
                root_node_id: "node_0".into(),
                nodes: vec![],
                primitive_spines: vec![],
                curve_skeleton_joints: vec![],
                ..common::make_test_skeleton()
            },
            parts: vec![],
            owners: vec![],
        };
        let offset = Vec3::from_array(scene.skeleton.pivot_normalization.translation_offset);
        scene.node(None, "Scene", Mat4::from_translation(offset));
        scene
    }

    fn node(&mut self, parent: Option<usize>, name: &str, local: Mat4) -> usize {
        let nodes = &mut self.skeleton.nodes;
        let index = nodes.len();
        let id = format!("node_{index}");
        let world = parent.map_or(local, |i| {
            nodes[i].child_ids.push(id.clone());
            Mat4::from_cols_array(&nodes[i].world_matrix) * local
        });
        nodes.push(SkeletonNodeIr {
            id,
            name: name.into(),
            parent_id: parent.map(|i| nodes[i].id.clone()),
            child_ids: vec![],
            node_kind: SkeletonNodeKind::Group,
            local_transform: trs(local),
            world_transform: trs(world),
            world_matrix: world.to_cols_array(),
            local_bounds: None,
            world_bounds: None,
            pivot_origin: world.w_axis.truncate().to_array(),
            mesh_ids: vec![],
            primitive_spine_id: None,
            determinant: world.determinant(),
            negative_scale: world.determinant() < 0.0,
        });
        index
    }

    fn piece(&mut self, owner: usize, name: &str, material: &str, extent: f32) {
        let node = &mut self.skeleton.nodes[owner];
        node.node_kind = SkeletonNodeKind::Mesh;
        let mut part = common::make_watertight_cube_submesh(name, material, false);
        part.source_node_id = format!("mesh_ref_{owner}");
        if node.mesh_ids.is_empty() {
            node.mesh_ids.push(part.source_node_id.clone());
        }
        let world = Mat4::from_cols_array(&node.world_matrix);
        let offset = Vec3::from_array(self.skeleton.pivot_normalization.translation_offset);
        part.orig_world_matrix = Some((Mat4::from_translation(-offset) * world).to_cols_array());
        for p in part.positions.as_chunks_mut::<3>().0 {
            let centered = (Vec3::from_slice(p) - Vec3::Y * 0.5) * extent;
            p.copy_from_slice(&world.transform_point3(centered).to_array());
        }
        let normals = world.inverse().transpose();
        for n in part.normals.as_chunks_mut::<3>().0 {
            let normal = normals.transform_vector3(Vec3::from_slice(n)).normalize();
            n.copy_from_slice(&normal.to_array());
        }
        for t in part.tangents.as_mut().unwrap().as_chunks_mut::<4>().0 {
            let tangent = world.transform_vector3(Vec3::from_slice(t)).normalize();
            t[..3].copy_from_slice(&tangent.to_array());
        }
        self.parts.push(part);
        self.owners.push(owner);
    }

    fn consolidate(&self, cap: u32) -> (Vec<ConditionedSubmeshData>, SkeletonIr) {
        consolidate_scene(&self.skeleton, &self.parts, cap)
    }

    fn export(&self, materials: &[EncodedMaterialTextures]) -> T2aResult<Vec<u8>> {
        let (parts, skeleton) = self.consolidate(20_000);
        let output = write_canonical_glb(&CanonicalGlbInput {
            asset_name: "Vehicle",
            submeshes: &parts,
            materials,
            skeleton: &skeleton,
            generator: None,
            include_source_uv: true,
        })?;
        Ok(output.bytes)
    }

    fn check_roundtrip(&self) {
        let materials = [
            common::make_baked_pbr_material("shared", "Graphite", false),
            common::make_baked_pbr_material("accent", "Copper", false),
        ];
        let doc = Gltf::from_slice(&self.export(&materials).unwrap()).unwrap();
        let worlds = common::compose_gltf_world_matrices(&doc);
        let count = doc.nodes().filter(|n| n.mesh().is_some()).count();
        assert_eq!(count, self.parts.len(), "independent mesh nodes");
        for source in &self.skeleton.nodes {
            let parent = source.parent_id.as_ref().map_or("T2A_SkeletonRoot", |id| {
                &self
                    .skeleton
                    .nodes
                    .iter()
                    .find(|n| n.id == *id)
                    .unwrap()
                    .name
            });
            let node = child(&doc, parent, &source.name);
            let world = worlds[&source.name];
            let expected = Mat4::from_cols_array(&source.world_matrix);
            assert!(
                world.abs_diff_eq(expected, EPS),
                "transform {}",
                source.name
            );
            let extras: serde_json::Value =
                serde_json::from_str(node.extras().as_ref().unwrap().get()).unwrap();
            let pivot: [f32; 3] =
                serde_json::from_value(extras["three2assetNode"]["pivotOrigin"].clone()).unwrap();
            near(&pivot, &source.pivot_origin, "pivot");
            near(
                &world.w_axis.to_array()[..3],
                &source.pivot_origin,
                "origin",
            );
        }
        let mut meshes = HashSet::new();
        for (source, &owner) in self.parts.iter().zip(&self.owners) {
            let mesh = child(&doc, &self.skeleton.nodes[owner].name, &source.name);
            let geometry = mesh.mesh().unwrap();
            meshes.insert(geometry.index());
            assert_eq!(geometry.primitives().count(), 1);
            let prim = geometry.primitives().next().unwrap();
            let mat = &materials[prim.material().index().unwrap()].material_ir;
            assert_eq!(mat.id, source.material_id);
            assert_eq!(prim.material().name(), Some(mat.name.as_str()));
            check_corners(
                source,
                prim,
                worlds[&source.name],
                doc.blob.as_deref().unwrap(),
            );
        }
        assert_eq!(meshes.len(), self.parts.len(), "distinct authored meshes");
    }
}

fn child<'a>(doc: &'a Gltf, parent: &str, name: &str) -> Node<'a> {
    let parent_node = doc.nodes().find(|n| n.name() == Some(parent)).unwrap();
    parent_node
        .children()
        .find(|n| n.name() == Some(name))
        .unwrap_or_else(|| panic!("missing {name} under {parent}"))
}

fn near(actual: &[f32], expected: &[f32], label: &str) {
    assert_eq!(actual.len(), expected.len(), "{label}");
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() <= EPS),
        "{label}: {actual:?} != {expected:?}"
    );
}

fn check_corners(
    source: &ConditionedSubmeshData,
    primitive: gltf::Primitive<'_>,
    world: Mat4,
    bin: &[u8],
) {
    assert_eq!(primitive.mode(), gltf::mesh::Mode::Triangles);
    let reader = primitive.reader(|_| Some(bin));
    let indices: Vec<_> = reader.read_indices().unwrap().into_u32().collect();
    let positions: Vec<_> = reader.read_positions().unwrap().collect();
    let normals: Vec<_> = reader.read_normals().unwrap().collect();
    let tangents: Vec<_> = reader.read_tangents().unwrap().collect();
    let uv0: Vec<_> = reader.read_tex_coords(0).unwrap().into_f32().collect();
    let uv1: Vec<_> = reader.read_tex_coords(1).unwrap().into_f32().collect();
    assert_eq!(indices.len(), source.indices.len());
    assert_eq!(
        positions.len() * 3,
        source.positions.len(),
        "split vertices"
    );
    let normal_matrix = world.inverse().transpose();
    for (&actual, &expected) in indices.iter().zip(&source.indices) {
        let i = actual as usize;
        let j = expected as usize;
        let p = world.transform_point3(positions[i].into());
        let n = normal_matrix
            .transform_vector3(normals[i].into())
            .normalize();
        let t = world
            .transform_vector3(Vec3::from_slice(&tangents[i]))
            .normalize();
        near(
            &p.to_array(),
            &source.positions[3 * j..3 * j + 3],
            "oriented corner",
        );
        near(&n.to_array(), &source.normals[3 * j..3 * j + 3], "normal");
        near(
            &t.extend(tangents[i][3]).to_array(),
            &source.tangents.as_ref().unwrap()[4 * j..4 * j + 4],
            "tangent",
        );
        near(&uv0[i], &source.bake_uvs[2 * j..2 * j + 2], "bake UV0");
        near(
            &uv1[i],
            &source.source_uvs.as_ref().unwrap()[2 * j..2 * j + 2],
            "source UV1",
        );
    }
}

#[test]
fn four_shared_material_wheels_keep_nested_meshes_and_pivots() {
    let mut scene = Scene::new();
    let frame = scene.node(
        Some(0),
        "Frame",
        Mat4::from_rotation_y(0.31) * Mat4::from_scale(Vec3::splat(1.1)),
    );
    for (side, x, z) in [
        ("FL", -1., 2.),
        ("FR", 1., 2.),
        ("RL", -1., -2.),
        ("RR", 1., -2.),
    ] {
        let local =
            Mat4::from_rotation_translation(Quat::from_rotation_x(0.37), Vec3::new(x, 0., z));
        let wheel = scene.node(Some(frame), &format!("T2A_Part_Wheel_{side}"), local);
        let rim = scene.node(
            Some(wheel),
            &format!("Rim_{side}"),
            Mat4::from_rotation_z(0.23),
        );
        let extent = if side == "FL" { 0.80008 } else { 0.8 };
        scene.piece(rim, &format!("Rim_{side}"), "shared", extent);
        let hub = scene.node(
            Some(rim),
            &format!("Hub_{side}"),
            Mat4::from_translation(Vec3::X * x * 0.4),
        );
        scene.piece(hub, &format!("Hub_{side}"), "shared", 0.2);
    }
    scene.check_roundtrip();
}

#[test]
fn assembly_preserves_static_siblings_submeshes_and_empty_descendants() {
    let mut scene = Scene::new();
    let root = scene.node(Some(0), "T2A_Assembly", Mat4::from_rotation_y(0.61));
    let body = scene.node(Some(root), "Body", Mat4::from_translation(Vec3::Y));
    scene.piece(body, "Shell", "shared", 1.0);
    let shell = &mut scene.parts[0];
    assert_eq!(shell.indices[3], 0);
    shell.indices[3] = (shell.positions.len() / 3) as u32;
    shell.positions.extend_from_within(..3);
    shell.normals.extend_from_within(..3);
    shell.tangents.as_mut().unwrap().extend_from_within(..4);
    shell.bake_uvs.extend_from_within(..2);
    shell.source_uvs.as_mut().unwrap().extend([0.25, 0.125]);
    scene.piece(body, "Lining", "shared", 0.9);
    let lining = &mut scene.parts[1];
    for uv in lining.bake_uvs.as_chunks_mut::<2>().0 {
        uv[1] = 1.0 - uv[1];
    }
    for t in lining.tangents.as_mut().unwrap().as_chunks_mut::<4>().0 {
        t[3] = -1.0;
    }
    let scaled = Mat4::from_translation(Vec3::Y * 0.6) * Mat4::from_scale(Vec3::new(1.2, 0.5, 1.6));
    let roof = scene.node(Some(body), "Roof", scaled);
    scene.piece(roof, "Panel", "shared", 0.2);
    scene.parts[2].source_node_id = scene.skeleton.nodes[roof].id.clone();
    let door = scene.node(Some(root), "T2A_Part_Door", Mat4::from_rotation_x(0.4));
    scene.piece(door, "Hinge", "accent", 0.1);
    scene.node(Some(door), "Locator", Mat4::from_translation(Vec3::Z));
    scene.check_roundtrip();
}

#[test]
fn unmarked_static_peers_still_merge_and_prune() {
    let mut scene = Scene::new();
    for name in ["T2A_AssemblyExtra", "T2A_Partition"] {
        let owner = scene.node(Some(0), name, Mat4::IDENTITY);
        scene.piece(owner, name, "shared", 1.0);
    }
    let (parts, skeleton) = scene.consolidate(20_000);
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].indices.len(), 72);
    assert_eq!(skeleton.nodes.len(), 1);
    assert!(skeleton.nodes[0].child_ids.is_empty());
}

#[test]
fn an_oversized_marked_mesh_splits_only_within_its_owner() {
    let mut scene = Scene::new();
    let owner = scene.node(Some(0), "T2A_Part_Floor", Mat4::IDENTITY);
    scene.piece(owner, "Tiles", "shared", 1.0);
    let floor = &mut scene.parts[0];
    floor.indices = floor.indices.repeat(84);
    scene.skeleton.nodes[owner].mesh_ids = vec![floor.id.clone()];
    for name in ["Outside", "Steps"] {
        let peer = scene.node(Some(0), name, Mat4::IDENTITY);
        scene.piece(peer, name, "shared", 0.5);
    }
    let (parts, skeleton) = scene.consolidate(1000);
    assert_eq!(skeleton.nodes.len(), 2);
    assert_eq!(parts.len(), 3);
    assert_ne!(parts[0].id, parts[1].id);
    for chunk in &parts[..2] {
        assert_eq!(chunk.source_node_id, scene.skeleton.nodes[owner].id);
        assert!(chunk.indices.len() <= 3000);
        assert_eq!(chunk.orig_world_matrix, scene.parts[0].orig_world_matrix);
    }
    assert_eq!(parts[0].indices.len() + parts[1].indices.len(), 1008 * 3);
    assert_eq!(parts[2].indices.len(), 24 * 3);
}

#[test]
fn inverse_binds_alone_survive_consolidation_for_writer_rejection() {
    let mut scene = Scene::new();
    scene.piece(0, "Incomplete", "shared", 1.0);
    scene.piece(0, "Static", "shared", 0.5);
    scene.parts[0].skin_inverse_bind_matrices = Some(vec![Mat4::IDENTITY.to_cols_array()]);
    let (parts, _) = scene.consolidate(20_000);
    assert_eq!(parts.len(), 2, "incomplete skin merged with static peer");
    assert_eq!(parts[0], scene.parts[0]);
    let error = scene.export(&[]).unwrap_err();
    assert!(error.to_string().contains("skin"), "{error}");
}
