use std::collections::BTreeMap;

use gltf_json::validation::Checked::Valid;
use gltf_json::{Index, Value};
use t2a_gpu::encode_rgba8_png;
use t2a_types::{
    AnalyticalPrimitiveSpine, Box3Bounds, CurveSkeletonJoint, ForwardAxis, PivotNormalization,
    PrimitiveSpineKind, SkeletonExtractionMethod, SkeletonIr, SkeletonNodeIr, SkeletonNodeKind,
    SpineSamplePoint, TransformTrs, UpAxis, SCHEMA_VERSION,
};

fn vec3_json(v: [f64; 3]) -> Value {
    Value::Array(v.into_iter().map(Value::from).collect())
}

type CubeFace = ([f32; 3], [f32; 4], [[f32; 3]; 4]);

pub fn build_test_cube_glb() -> Vec<u8> {
    let faces: [CubeFace; 6] = [
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0], [[-0.5, 0.0, 0.5], [0.5, 0.0, 0.5], [0.5, 1.0, 0.5], [-0.5, 1.0, 0.5]]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0, 1.0], [[0.5, 0.0, -0.5], [-0.5, 0.0, -0.5], [-0.5, 1.0, -0.5], [0.5, 1.0, -0.5]]),
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0, 1.0], [[0.5, 0.0, 0.5], [0.5, 0.0, -0.5], [0.5, 1.0, -0.5], [0.5, 1.0, 0.5]]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 1.0], [[-0.5, 0.0, -0.5], [-0.5, 0.0, 0.5], [-0.5, 1.0, 0.5], [-0.5, 1.0, -0.5]]),
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0, 1.0], [[-0.5, 1.0, 0.5], [0.5, 1.0, 0.5], [0.5, 1.0, -0.5], [-0.5, 1.0, -0.5]]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0, 1.0], [[-0.5, 0.0, -0.5], [0.5, 0.0, -0.5], [0.5, 0.0, 0.5], [-0.5, 0.0, 0.5]]),
    ];
    let uvs_face = [[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let (mut pos, mut norm, mut tang, mut uv, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (n, t, corners) in faces {
        let base = pos.len() as u32;
        for (k, c) in corners.iter().enumerate() {
            pos.push(*c);
            norm.push(n);
            tang.push(t);
            uv.push(uvs_face[k]);
        }
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let tex_rgba = vec![
        220, 90, 45, 255, 240, 180, 70, 255, 50, 160, 210, 255, 210, 80, 140, 255,
    ];
    let png_bytes = encode_rgba8_png(&tex_rgba, 2, 2).expect("png");
    let mut bin = Vec::new();
    let push_aligned = |bin: &mut Vec<u8>, data: &[u8]| -> (usize, usize) {
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let off = bin.len();
        bin.extend_from_slice(data);
        (off, data.len())
    };
    let (p_off, p_len) = push_aligned(&mut bin, bytemuck::cast_slice(&pos));
    let (n_off, n_len) = push_aligned(&mut bin, bytemuck::cast_slice(&norm));
    let (t_off, t_len) = push_aligned(&mut bin, bytemuck::cast_slice(&tang));
    let (u_off, u_len) = push_aligned(&mut bin, bytemuck::cast_slice(&uv));
    let (i_off, i_len) = push_aligned(&mut bin, bytemuck::cast_slice(&idx));
    let (img_off, img_len) = push_aligned(&mut bin, &png_bytes);
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }

    let make_bv = |off, len| gltf_json::buffer::View {
        buffer: Index::new(0),
        byte_length: gltf_json::validation::USize64(len as u64),
        byte_offset: Some(gltf_json::validation::USize64(off as u64)),
        byte_stride: None,
        extensions: Default::default(),
        extras: Default::default(),
        name: None,
        target: None,
    };
    let make_acc = |view, count, comp, ty, min, max| gltf_json::Accessor {
        buffer_view: Some(Index::new(view)),
        byte_offset: Some(gltf_json::validation::USize64(0)),
        count: gltf_json::validation::USize64(count as u64),
        component_type: Valid(gltf_json::accessor::GenericComponentType(comp)),
        extensions: Default::default(),
        extras: Default::default(),
        type_: Valid(ty),
        min,
        max,
        name: None,
        normalized: false,
        sparse: None,
    };
    let mut attrs = BTreeMap::new();
    attrs.insert(Valid(gltf_json::mesh::Semantic::Positions), Index::new(0));
    attrs.insert(Valid(gltf_json::mesh::Semantic::Normals), Index::new(1));
    attrs.insert(Valid(gltf_json::mesh::Semantic::Tangents), Index::new(2));
    attrs.insert(Valid(gltf_json::mesh::Semantic::TexCoords(0)), Index::new(3));

    let root = gltf_json::Root {
        buffers: vec![gltf_json::Buffer {
            byte_length: gltf_json::validation::USize64(bin.len() as u64),
            extensions: Default::default(),
            extras: Default::default(),
            name: None,
            uri: None,
        }],
        buffer_views: vec![
            make_bv(p_off, p_len),
            make_bv(n_off, n_len),
            make_bv(t_off, t_len),
            make_bv(u_off, u_len),
            make_bv(i_off, i_len),
            make_bv(img_off, img_len),
        ],
        accessors: vec![
            make_acc(0, pos.len(), gltf_json::accessor::ComponentType::F32, gltf_json::accessor::Type::Vec3, Some(vec3_json([-0.5, 0.0, -0.5])), Some(vec3_json([0.5, 1.0, 0.5]))),
            make_acc(1, norm.len(), gltf_json::accessor::ComponentType::F32, gltf_json::accessor::Type::Vec3, None, None),
            make_acc(2, tang.len(), gltf_json::accessor::ComponentType::F32, gltf_json::accessor::Type::Vec4, None, None),
            make_acc(3, uv.len(), gltf_json::accessor::ComponentType::F32, gltf_json::accessor::Type::Vec2, None, None),
            make_acc(4, idx.len(), gltf_json::accessor::ComponentType::U32, gltf_json::accessor::Type::Scalar, None, None),
        ],
        images: vec![gltf_json::Image {
            buffer_view: Some(Index::new(5)),
            mime_type: Some(gltf_json::image::MimeType("image/png".to_string())),
            name: None,
            uri: None,
            extensions: Default::default(),
            extras: Default::default(),
        }],
        textures: vec![gltf_json::Texture {
            name: None,
            sampler: None,
            source: Index::new(0),
            extensions: Default::default(),
            extras: Default::default(),
        }],
        materials: vec![gltf_json::Material {
            name: Some("cube_mat".to_string()),
            pbr_metallic_roughness: gltf_json::material::PbrMetallicRoughness {
                base_color_factor: gltf_json::material::PbrBaseColorFactor([1.0, 1.0, 1.0, 1.0]),
                base_color_texture: Some(gltf_json::texture::Info {
                    index: Index::new(0),
                    tex_coord: 0,
                    extensions: Default::default(),
                    extras: Default::default(),
                }),
                metallic_factor: gltf_json::material::StrengthFactor(0.25),
                roughness_factor: gltf_json::material::StrengthFactor(0.45),
                ..Default::default()
            },
            ..Default::default()
        }],
        meshes: vec![gltf_json::Mesh {
            name: Some("cube".to_string()),
            primitives: vec![gltf_json::mesh::Primitive {
                attributes: attrs,
                indices: Some(Index::new(4)),
                material: Some(Index::new(0)),
                mode: Valid(gltf_json::mesh::Mode::Triangles),
                targets: None,
                extensions: Default::default(),
                extras: Default::default(),
            }],
            weights: None,
            extensions: Default::default(),
            extras: Default::default(),
        }],
        nodes: vec![gltf_json::Node {
            mesh: Some(Index::new(0)),
            name: Some("cube_node".to_string()),
            ..Default::default()
        }],
        scenes: vec![gltf_json::Scene {
            nodes: vec![Index::new(0)],
            name: Some("scene".to_string()),
            extensions: Default::default(),
            extras: Default::default(),
        }],
        scene: Some(Index::new(0)),
        ..Default::default()
    };

    let mut json_bytes = gltf_json::serialize::to_vec(&root).expect("serialize gltf");
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    glb.extend_from_slice(&bin);
    glb
}

pub fn build_test_skeleton() -> SkeletonIr {
    let bounds = Box3Bounds { min: [-0.5, 0.0, -0.5], max: [0.5, 1.0, 0.5] };
    SkeletonIr {
        schema_version: SCHEMA_VERSION.to_string(),
        root_node_id: "root".to_string(),
        extraction_method: SkeletonExtractionMethod::Hybrid,
        pivot_normalization: PivotNormalization {
            original_min_y: 0.0,
            translation_offset: [0.0, 0.0, 0.0],
            unit_scale: 1.0,
            up_axis: UpAxis::PlusY,
            forward_axis: ForwardAxis::MinusZ,
            normalized_bounds: bounds,
        },
        nodes: vec![SkeletonNodeIr {
            id: "root".to_string(),
            name: "root".to_string(),
            parent_id: None,
            child_ids: Vec::new(),
            node_kind: SkeletonNodeKind::Mesh,
            local_transform: TransformTrs::default(),
            world_transform: TransformTrs::default(),
            world_matrix: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            local_bounds: Some(bounds),
            world_bounds: Some(bounds),
            pivot_origin: [0.0, 0.0, 0.0],
            mesh_ids: vec!["cube".to_string()],
            primitive_spine_id: Some("spine_0".to_string()),
            determinant: 1.0,
            negative_scale: false,
        }],
        primitive_spines: vec![AnalyticalPrimitiveSpine {
            id: "spine_0".to_string(),
            kind: PrimitiveSpineKind::Cylinder,
            source_node_id: "root".to_string(),
            axis: [0.0, 1.0, 0.0],
            length: 1.0,
            closed: false,
            extrude_depth: None,
            profile_radii: vec![0.45, 0.45],
            samples: vec![
                SpineSamplePoint { t: 0.0, position: [0.0, 0.1, 0.0], tangent: [0.0, 1.0, 0.0], normal: [1.0, 0.0, 0.0], binormal: [0.0, 0.0, 1.0], radius: 0.45 },
                SpineSamplePoint { t: 0.5, position: [0.0, 0.5, 0.0], tangent: [0.0, 1.0, 0.0], normal: [1.0, 0.0, 0.0], binormal: [0.0, 0.0, 1.0], radius: 0.48 },
                SpineSamplePoint { t: 1.0, position: [0.0, 0.9, 0.0], tangent: [0.0, 1.0, 0.0], normal: [1.0, 0.0, 0.0], binormal: [0.0, 0.0, 1.0], radius: 0.45 },
            ],
        }],
        curve_skeleton_joints: vec![
            CurveSkeletonJoint { id: "j0".to_string(), name: "base".to_string(), parent_id: None, position: [0.0, 0.1, 0.0], radius: 0.2, source_mesh_ids: vec!["cube".to_string()], symmetry_pair_id: None },
            CurveSkeletonJoint { id: "j1".to_string(), name: "top".to_string(), parent_id: Some("j0".to_string()), position: [0.0, 0.9, 0.0], radius: 0.2, source_mesh_ids: vec!["cube".to_string()], symmetry_pair_id: None },
        ],
        symmetry_pairs: Vec::new(),
    }
}
