use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use glam::{Mat4, Quat, Vec3};
use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder, ImageFormat, Rgba, RgbaImage};
use t2a_types::{
    AnalyticalPrimitiveSpine, BakeChannelKind, BakedMaterialIr, Box3Bounds, ConditionedSubmeshData,
    CurveSkeletonJoint, EncodedMaterialTextures, ForwardAxis, KhrMaterialExtensionsIr,
    MaterialAlphaMode, MaterialRendererPath, PivotNormalization, PrimitiveSpineKind, SkeletonIr,
    SkeletonExtractionMethod, SkeletonNodeIr, SkeletonNodeKind, SpineSamplePoint, TransformTrs,
    UpAxis, SCHEMA_VERSION,
};

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn fresh_temp_dir(tag: &str) -> PathBuf {
    let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("t2a_export_test_{}_{}_{n}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

pub fn encode_solid_png(w: u32, h: u32, px: [u8; 4]) -> Vec<u8> {
    let img = RgbaImage::from_pixel(w, h, Rgba(px));
    encode_rgba_png(&img)
}

pub fn encode_rgba_png(img: &RgbaImage) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png).expect("encode png");
    buf.into_inner()
}

type CubeFaceSpec = ([f32; 3], [f32; 4], [[f32; 3]; 4]);

pub fn make_watertight_cube_submesh(id: &str, material_id: &str, with_colors: bool) -> ConditionedSubmeshData {
    let faces: [CubeFaceSpec; 6] = [
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0], [[-0.5, 0.0, 0.5], [0.5, 0.0, 0.5], [0.5, 1.0, 0.5], [-0.5, 1.0, 0.5]]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0, 1.0], [[0.5, 0.0, -0.5], [-0.5, 0.0, -0.5], [-0.5, 1.0, -0.5], [0.5, 1.0, -0.5]]),
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0, 1.0], [[0.5, 0.0, 0.5], [0.5, 0.0, -0.5], [0.5, 1.0, -0.5], [0.5, 1.0, 0.5]]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 1.0], [[-0.5, 0.0, -0.5], [-0.5, 0.0, 0.5], [-0.5, 1.0, 0.5], [-0.5, 1.0, -0.5]]),
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0, 1.0], [[-0.5, 1.0, 0.5], [0.5, 1.0, 0.5], [0.5, 1.0, -0.5], [-0.5, 1.0, -0.5]]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0, 1.0], [[-0.5, 0.0, -0.5], [0.5, 0.0, -0.5], [0.5, 0.0, 0.5], [-0.5, 0.0, 0.5]]),
    ];

    let mut positions = Vec::with_capacity(24 * 3);
    let mut normals = Vec::with_capacity(24 * 3);
    let mut tangents = Vec::with_capacity(24 * 4);
    let mut bake_uvs = Vec::with_capacity(24 * 2);
    let mut source_uvs = Vec::with_capacity(24 * 2);
    let mut colors = Vec::with_capacity(24 * 4);
    let mut indices = Vec::with_capacity(36);

    for (fi, (nrm, tan, corners)) in faces.iter().enumerate() {
        let base = (fi as u32) * 4;
        let col = (fi % 3) as f32;
        let row = (fi / 3) as f32;
        let u0 = col * (1.0 / 3.0) + 0.03;
        let u1 = (col + 1.0) * (1.0 / 3.0) - 0.03;
        let v0 = row * 0.5 + 0.04;
        let v1 = (row + 1.0) * 0.5 - 0.04;
        let tile = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
        let raw_uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        for ci in 0..4 {
            positions.extend_from_slice(&corners[ci]);
            normals.extend_from_slice(nrm);
            tangents.extend_from_slice(tan);
            bake_uvs.extend_from_slice(&tile[ci]);
            source_uvs.extend_from_slice(&raw_uv[ci]);
            colors.extend_from_slice(&[0.9, 0.3, 0.2, 1.0]);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    ConditionedSubmeshData {
        id: id.to_string(),
        name: format!("SM_{id}"),
        source_node_id: "node_parent".to_string(),
        material_id: material_id.to_string(),
        positions,
        normals,
        bake_uvs,
        source_uvs: Some(source_uvs),
        tangents: Some(tangents),
        colors: if with_colors { Some(colors) } else { None },
        indices,
        bake_local_positions: None,
        bake_local_normals: None,
        orig_world_matrix: None,
        skin_joints: None,
        skin_weights: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    }
}

pub fn make_baked_pbr_material(id: &str, name: &str, full_khr: bool) -> EncodedMaterialTextures {
    let mut textures = BTreeMap::new();
    textures.insert(BakeChannelKind::BaseColor, encode_solid_png(16, 16, [210, 120, 60, 255]));
    textures.insert(BakeChannelKind::Normal, encode_solid_png(16, 16, [128, 128, 255, 255]));
    textures.insert(BakeChannelKind::Orm, encode_solid_png(16, 16, [230, 100, 40, 255]));
    if full_khr {
        textures.insert(BakeChannelKind::Emissive, encode_solid_png(16, 16, [255, 180, 64, 255]));
        textures.insert(BakeChannelKind::Specular, encode_solid_png(16, 16, [200, 200, 200, 255]));
        textures.insert(BakeChannelKind::Sheen, encode_solid_png(16, 16, [180, 160, 220, 255]));
        textures.insert(BakeChannelKind::Anisotropy, encode_solid_png(16, 16, [255, 128, 200, 255]));
    }
    let extensions = if full_khr {
        KhrMaterialExtensionsIr {
            unlit: None,
            emissive_strength: Some(3.5),
            ior: Some(1.33),
            transmission_factor: Some(0.65),
            thickness_factor: Some(0.4),
            attenuation_distance: Some(2.0),
            attenuation_color: Some([0.8, 0.9, 1.0]),
            clearcoat_factor: Some(0.9),
            clearcoat_roughness_factor: Some(0.15),
            specular_factor: Some(0.85),
            specular_color_factor: Some([0.95, 0.95, 1.0]),
            ..Default::default()
        }
    } else {
        KhrMaterialExtensionsIr::default()
    };

    EncodedMaterialTextures {
        material_ir: BakedMaterialIr {
            id: id.to_string(),
            name: name.to_string(),
            source_material_type: "MeshPhysicalMaterial".to_string(),
            renderer_path: MaterialRendererPath::WebgpuTsl,
            alpha_mode: MaterialAlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
            base_color_factor: [0.5, 0.25, 0.1, 1.0],
            metallic_factor: 0.3,
            roughness_factor: 0.7,
            emissive_factor: [0.0, 0.0, 0.0],
            extensions,
            channels: Vec::new(),
            uses_vertex_colors: true,
            uses_source_uv_transform: false,
            uses_world_space_shading: false,
            synthetic_ao_baked: false,
            diagnostics: Vec::new(),
        },
        textures_by_channel: textures,
        max_emissive_channel: if full_khr { 3.5 } else { 0.0 },
        emissive_strength: if full_khr { 3.5 } else { 1.0 },
        coverage_ratio: 1.0,
        dispersion: if full_khr { Some(0.05) } else { None },
    }
}

pub fn make_unbaked_unlit_material(id: &str, name: &str) -> EncodedMaterialTextures {
    EncodedMaterialTextures {
        material_ir: BakedMaterialIr {
            id: id.to_string(),
            name: name.to_string(),
            source_material_type: "MeshBasicMaterial".to_string(),
            renderer_path: MaterialRendererPath::Unlit,
            alpha_mode: MaterialAlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: true,
            base_color_factor: [1.0, 1.0, 1.0, 1.0],
            metallic_factor: 0.0,
            roughness_factor: 1.0,
            emissive_factor: [0.0, 0.0, 0.0],
            extensions: KhrMaterialExtensionsIr { unlit: Some(true), ..Default::default() },
            channels: Vec::new(),
            uses_vertex_colors: true,
            uses_source_uv_transform: false,
            uses_world_space_shading: false,
            synthetic_ao_baked: false,
            diagnostics: Vec::new(),
        },
        textures_by_channel: BTreeMap::new(),
        max_emissive_channel: 0.0,
        emissive_strength: 1.0,
        coverage_ratio: 1.0,
        dispersion: None,
    }
}

pub fn make_test_skeleton() -> SkeletonIr {
    let parent_rot = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2).to_array();
    let parent_world = TransformTrs {
        position: [2.0, 0.5, -1.0],
        rotation: parent_rot,
        scale: [1.0, 1.0, 1.0],
    };
    let child_world = TransformTrs {
        position: [2.0, 2.5, -1.0],
        rotation: parent_rot,
        scale: [1.0, 1.0, 1.0],
    };
    let id_mat = Mat4::IDENTITY.to_cols_array();
    SkeletonIr {
        schema_version: SCHEMA_VERSION.to_string(),
        root_node_id: "node_parent".to_string(),
        extraction_method: SkeletonExtractionMethod::Hybrid,
        pivot_normalization: PivotNormalization {
            original_min_y: -0.5,
            translation_offset: [0.0, 0.5, 0.0],
            unit_scale: 1.0,
            up_axis: UpAxis::PlusY,
            forward_axis: ForwardAxis::MinusZ,
            normalized_bounds: Box3Bounds { min: [-0.5, 0.0, -0.5], max: [0.5, 1.0, 0.5] },
        },
        nodes: vec![
            SkeletonNodeIr {
                id: "node_parent".to_string(),
                name: "HierarchyParent".to_string(),
                parent_id: None,
                child_ids: vec!["node_child".to_string()],
                node_kind: SkeletonNodeKind::Group,
                local_transform: parent_world,
                world_transform: parent_world,
                world_matrix: id_mat,
                local_bounds: None,
                world_bounds: None,
                pivot_origin: [2.0, 0.5, -1.0],
                mesh_ids: vec!["cube_a".to_string()],
                primitive_spine_id: Some("spine_0".to_string()),
                determinant: 1.0,
                negative_scale: false,
            },
            SkeletonNodeIr {
                id: "node_child".to_string(),
                name: "HierarchyChild".to_string(),
                parent_id: Some("node_parent".to_string()),
                child_ids: Vec::new(),
                node_kind: SkeletonNodeKind::Mesh,
                local_transform: child_world,
                world_transform: child_world,
                world_matrix: id_mat,
                local_bounds: None,
                world_bounds: None,
                pivot_origin: [2.0, 2.5, -1.0],
                mesh_ids: Vec::new(),
                primitive_spine_id: None,
                determinant: 1.0,
                negative_scale: false,
            },
        ],
        primitive_spines: vec![AnalyticalPrimitiveSpine {
            id: "spine_0".to_string(),
            kind: PrimitiveSpineKind::Tube,
            source_node_id: "node_parent".to_string(),
            axis: [0.0, 1.0, 0.0],
            length: 1.2,
            closed: false,
            extrude_depth: None,
            profile_radii: vec![0.2, 0.15],
            samples: vec![
                SpineSamplePoint {
                    t: 0.0,
                    position: [2.0, 0.5, -1.0],
                    tangent: [0.0, 1.0, 0.0],
                    normal: [0.70710677, 0.0, 0.70710677],
                    binormal: [0.70710677, 0.0, -0.70710677],
                    radius: 0.2,
                },
                SpineSamplePoint {
                    t: 1.0,
                    position: [2.5, 1.5, -0.5],
                    tangent: [0.0, 0.70710677, 0.70710677],
                    normal: [1.0, 0.0, 0.0],
                    binormal: [0.0, 0.70710677, -0.70710677],
                    radius: 0.15,
                },
            ],
        }],
        curve_skeleton_joints: vec![
            CurveSkeletonJoint {
                id: "j0".to_string(),
                name: "JointRoot".to_string(),
                parent_id: None,
                position: [0.0, 0.2, 0.0],
                radius: 0.1,
                source_mesh_ids: vec!["cube_a".to_string()],
                symmetry_pair_id: None,
            },
            CurveSkeletonJoint {
                id: "j1".to_string(),
                name: "JointMid".to_string(),
                parent_id: Some("j0".to_string()),
                position: [0.0, 1.0, 0.5],
                radius: 0.08,
                source_mesh_ids: vec!["cube_a".to_string()],
                symmetry_pair_id: None,
            },
        ],
        symmetry_pairs: Vec::new(),
    }
}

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

pub fn encode_legacy_rgba8_png(img: &RgbaImage) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    let (w, h) = img.dimensions();
    PngEncoder::new(&mut buf)
        .write_image(img.as_raw(), w, h, ColorType::Rgba8.into())
        .expect("legacy rgba8 png");
    buf.into_inner()
}

pub fn decode_glb_images(glb_bytes: &[u8]) -> Vec<Vec<u8>> {
    let glb = gltf::binary::Glb::from_slice(glb_bytes).expect("glb parse");
    let root: serde_json::Value = serde_json::from_slice(&glb.json).expect("json");
    let bin = glb.bin.as_deref().unwrap_or(&[]);
    let bvs = root["bufferViews"].as_array().expect("bufferViews");
    root["images"]
        .as_array()
        .expect("images")
        .iter()
        .map(|img| {
            let bv_idx = img["bufferView"].as_u64().unwrap() as usize;
            let bv = &bvs[bv_idx];
            let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize;
            let len = bv["byteLength"].as_u64().unwrap() as usize;
            assert_eq!(off % 4, 0, "image bufferView {bv_idx} not 4-byte aligned");
            bin[off..off + len].to_vec()
        })
        .collect()
}
