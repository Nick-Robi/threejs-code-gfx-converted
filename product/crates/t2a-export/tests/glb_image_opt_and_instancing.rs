mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Cursor;

use glam::{Mat3, Mat4, Quat, Vec3};
use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder, Rgba, RgbaImage};
use t2a_export::{
    apply_ext_mesh_gpu_instancing, discover_blender, discover_gltfpack, optimize_glb_images,
    optimize_glb_images_bytes, pack_roblox_textures, pack_ue5_textures, pack_unity_textures,
    run_blender_convert_engines, validate_canonical_glb, write_canonical_glb,
    write_canonical_glb_to_file, BlenderBridgeConfig, BlenderConvertRequest, CanonicalGlbInput,
};
use t2a_types::{BakeChannelKind, EngineTarget, KhrMaterialExtensionsIr};

use common::{
    compose_gltf_world_matrices, fresh_temp_dir, make_baked_pbr_material, make_test_skeleton,
    make_unbaked_unlit_material, make_watertight_cube_submesh,
};

fn encode_legacy_rgba8_png(img: &RgbaImage) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    let (w, h) = img.dimensions();
    PngEncoder::new(&mut buf)
        .write_image(img.as_raw(), w, h, ColorType::Rgba8.into())
        .expect("legacy rgba8 png");
    buf.into_inner()
}

fn decode_glb_images(glb_bytes: &[u8]) -> Vec<Vec<u8>> {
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

#[test]
fn glb_image_opt_downscales_normalizes_normals_and_strips_opaque_alpha() {
    let sub_a = make_watertight_cube_submesh("cube_a", "mat_opaque", false);
    let sub_b = make_watertight_cube_submesh("cube_b", "mat_alpha", false);

    let mut bc_wide = RgbaImage::new(2048, 1024);
    for (x, y, px) in bc_wide.enumerate_pixels_mut() {
        *px = Rgba([((x * 3) % 256) as u8, ((y * 5) % 256) as u8, 140, 255]);
    }
    let mut norm_sq = RgbaImage::new(2048, 2048);
    for (x, y, px) in norm_sq.enumerate_pixels_mut() {
        let nx = if (x + y) % 2 == 0 {
            std::f32::consts::FRAC_1_SQRT_2
        } else {
            -std::f32::consts::FRAC_1_SQRT_2
        };
        let nz = std::f32::consts::FRAC_1_SQRT_2;
        *px = Rgba([
            ((nx * 0.5 + 0.5) * 255.0).round() as u8,
            128,
            ((nz * 0.5 + 0.5) * 255.0).round() as u8,
            255,
        ]);
    }
    let orm_sq = RgbaImage::from_pixel(2048, 2048, Rgba([220, 128, 32, 255]));
    let cc_norm = RgbaImage::from_pixel(2048, 2048, Rgba([180, 180, 240, 255]));

    let mut mat_opaque = make_baked_pbr_material("mat_opaque", "OpaquePbr", false);
    mat_opaque.material_ir.extensions = KhrMaterialExtensionsIr {
        clearcoat_factor: Some(1.0),
        ..Default::default()
    };
    mat_opaque.textures_by_channel = BTreeMap::from([
        (BakeChannelKind::BaseColor, encode_legacy_rgba8_png(&bc_wide)),
        (BakeChannelKind::Normal, encode_legacy_rgba8_png(&norm_sq)),
        (BakeChannelKind::Orm, encode_legacy_rgba8_png(&orm_sq)),
        (BakeChannelKind::ClearcoatNormal, encode_legacy_rgba8_png(&cc_norm)),
    ]);

    let mut mat_alpha = make_baked_pbr_material("mat_alpha", "Translucent", false);
    let mut alpha_img = RgbaImage::from_pixel(512, 512, Rgba([100, 180, 220, 128]));
    alpha_img.put_pixel(10, 10, Rgba([200, 50, 50, 64]));
    mat_alpha.textures_by_channel = BTreeMap::from([
        (BakeChannelKind::BaseColor, encode_legacy_rgba8_png(&alpha_img)),
    ]);

    let skel = make_test_skeleton();
    let canonical = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "OptImages",
        submeshes: &[sub_a, sub_b],
        materials: &[mat_opaque, mat_alpha],
        skeleton: &skel,
        generator: None,
        include_source_uv: false,
    })
    .expect("write canonical");

    let (opt_1024, rep_1024) = optimize_glb_images_bytes(&canonical.bytes, 1024).expect("opt 1024");
    assert_eq!(rep_1024.images_total, 5);
    assert_eq!(rep_1024.images_downscaled, 4);
    assert_eq!(rep_1024.images_reencoded, 5);
    assert!(opt_1024.len() < canonical.bytes.len());

    let doc = gltf::Gltf::from_slice(&opt_1024).expect("valid gltf after opt");
    assert_eq!(doc.materials().count(), 2);
    let val = validate_canonical_glb(&opt_1024).expect("validate opt glb");
    assert!(val.valid, "opt glb validation issues: {:?}", val.issues);

    let pngs = decode_glb_images(&opt_1024);
    for (idx, png) in pngs.iter().enumerate() {
        let decoded = image::load_from_memory(png).expect("decode opt png");
        assert!(decoded.width() <= 1024 && decoded.height() <= 1024, "img {idx} exceeds 1024");
    }
    let bc_img = image::load_from_memory(&pngs[0]).unwrap();
    assert_eq!((bc_img.width(), bc_img.height()), (1024, 512));
    assert_eq!(pngs[0][25], 2, "opaque BaseColor must become Rgb8");

    let nrm_png = &pngs[1];
    assert_eq!(nrm_png[25], 2, "normal map must become Rgb8");
    let nrm_rgba = image::load_from_memory(nrm_png).unwrap().to_rgba8();
    assert_eq!(nrm_rgba.dimensions(), (1024, 1024));
    for px in nrm_rgba.pixels().take(256) {
        let nx = (px[0] as f32 / 255.0) * 2.0 - 1.0;
        let ny = (px[1] as f32 / 255.0) * 2.0 - 1.0;
        let nz = (px[2] as f32 / 255.0) * 2.0 - 1.0;
        let len = (nx * nx + ny * ny + nz * nz).sqrt();
        assert!((len - 1.0).abs() < 0.03, "normal pixel not unit length: {px:?} (len={len})");
    }

    let alpha_out = &pngs[4];
    assert_eq!(alpha_out[25], 6, "translucent BaseColor must remain Rgba8");

    let dir = fresh_temp_dir("glb_img_opt");
    let in_p = dir.join("in.glb");
    let out_p = dir.join("out.glb");
    fs::write(&in_p, &canonical.bytes).unwrap();
    let file_rep = optimize_glb_images(&in_p, &out_p, 1024).expect("file opt");
    assert_eq!(file_rep.output_bytes, opt_1024.len() as u64);
    assert!(out_p.is_file());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn glb_instancing_shares_non_world_space_meshes_and_preserves_world_space_meshes() {
    let mut sub_a = make_watertight_cube_submesh("inst_a", "mat_std", false);
    let mut sub_b = make_watertight_cube_submesh("inst_b", "mat_std", false);
    let mut sub_ws_a = make_watertight_cube_submesh("ws_a", "mat_ws", false);
    let mut sub_ws_b = make_watertight_cube_submesh("ws_b", "mat_ws", false);

    let m_a = Mat4::from_translation([1.0, 0.0, 0.0].into());
    let m_b = Mat4::from_translation([3.0, 0.0, 0.0].into());
    let transform_pos = |pos: &mut Vec<f32>, m: Mat4| {
        for chunk in pos.as_chunks_mut::<3>().0 {
            let p = m.transform_point3([chunk[0], chunk[1], chunk[2]].into());
            chunk.copy_from_slice(&p.to_array());
        }
    };
    transform_pos(&mut sub_a.positions, m_a);
    transform_pos(&mut sub_b.positions, m_b);
    sub_a.orig_world_matrix = Some(m_a.to_cols_array());
    sub_b.orig_world_matrix = Some(m_b.to_cols_array());

    transform_pos(&mut sub_ws_a.positions, m_a);
    transform_pos(&mut sub_ws_b.positions, m_b);
    sub_ws_a.orig_world_matrix = Some(m_a.to_cols_array());
    sub_ws_b.orig_world_matrix = Some(m_b.to_cols_array());

    let mat_std = make_baked_pbr_material("mat_std", "StandardMat", false);
    let mut mat_ws = make_baked_pbr_material("mat_ws", "WorldSpaceMat", false);
    mat_ws.material_ir.uses_world_space_shading = true;

    let mut skel = make_test_skeleton();
    skel.nodes.retain(|n| n.id == "node_parent");
    skel.nodes[0].child_ids.clear();
    skel.nodes[0].mesh_ids.clear();

    let canonical = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "InstancingTest",
        submeshes: &[sub_a, sub_b, sub_ws_a, sub_ws_b],
        materials: &[mat_std, mat_ws],
        skeleton: &skel,
        generator: None,
        include_source_uv: false,
    })
    .expect("canonical glb");

    let doc = gltf::Gltf::from_slice(&canonical.bytes).expect("parse glb");
    assert_eq!(doc.meshes().count(), 3, "2 non-world instances share 1 mesh; 2 world-space stay separate");
    let world_mats = compose_gltf_world_matrices(&doc);
    assert!(world_mats["SM_inst_a"].abs_diff_eq(m_a, 1e-4));
    assert!(world_mats["SM_inst_b"].abs_diff_eq(m_b, 1e-4));

    let unlit = make_unbaked_unlit_material("m_unlit", "UnlitCheck");
    assert!(!unlit.material_ir.uses_world_space_shading);

    let mut excluded = BTreeSet::new();
    excluded.insert(1usize);
    let (inst_bytes, inst_rep) = apply_ext_mesh_gpu_instancing(&canonical.bytes, &excluded)
        .expect("apply EXT_mesh_gpu_instancing");
    assert_eq!(inst_rep.instanced_groups, 1);
    assert_eq!(inst_rep.collapsed_nodes, 1);
    let inst_doc = gltf::Gltf::from_slice(&inst_bytes).expect("valid gltf with EXT_mesh_gpu_instancing");
    assert!(inst_doc.extensions_used().any(|e| e == "EXT_mesh_gpu_instancing"));
}

#[test]
fn glb_instancing_non_uniform_scale_preserves_covariant_normals_and_tangent_orthogonality() {
    let base = make_watertight_cube_submesh("base", "mat_std", false);
    let mut sub_a = base.clone();
    sub_a.id = "nu_a".to_string();
    sub_a.name = "SM_nu_a".to_string();
    let mut sub_b = base.clone();
    sub_b.id = "nu_b".to_string();
    sub_b.name = "SM_nu_b".to_string();

    let m_a = Mat4::from_scale_rotation_translation(
        Vec3::new(2.0, 0.5, 1.5),
        Quat::from_euler(glam::EulerRot::XYZ, 0.35, -0.6, 0.25),
        Vec3::new(1.5, 0.2, -0.8),
    );
    let m_b = Mat4::from_scale_rotation_translation(
        Vec3::new(1.0, 3.0, 0.75),
        Quat::from_euler(glam::EulerRot::XYZ, -0.4, 0.85, -0.15),
        Vec3::new(-2.0, 1.1, 0.5),
    );
    let transform_world = |sub: &mut t2a_types::ConditionedSubmeshData, m: Mat4| {
        let n_mat = Mat3::from_mat4(m.inverse()).transpose();
        for c in sub.positions.as_chunks_mut::<3>().0 {
            *c = m.transform_point3(Vec3::from_array(*c)).to_array();
        }
        for c in sub.normals.as_chunks_mut::<3>().0 {
            *c = (n_mat * Vec3::from_array(*c)).normalize().to_array();
        }
        if let Some(tans) = sub.tangents.as_mut() {
            for c in tans.as_chunks_mut::<4>().0 {
                let tv = m.transform_vector3(Vec3::new(c[0], c[1], c[2])).normalize();
                c[0] = tv.x;
                c[1] = tv.y;
                c[2] = tv.z;
            }
        }
        sub.orig_world_matrix = Some(m.to_cols_array());
    };
    transform_world(&mut sub_a, m_a);
    transform_world(&mut sub_b, m_b);

    let expected_a_n = sub_a.normals.clone();
    let expected_a_t = sub_a.tangents.clone().unwrap();
    let expected_b_n = sub_b.normals.clone();
    let expected_b_t = sub_b.tangents.clone().unwrap();

    let mat_std = make_baked_pbr_material("mat_std", "StandardMat", false);
    let mut skel = make_test_skeleton();
    skel.nodes.retain(|n| n.id == "node_parent");
    skel.nodes[0].child_ids.clear();
    skel.nodes[0].mesh_ids.clear();

    let canonical = write_canonical_glb(&CanonicalGlbInput {
        asset_name: "NonUniformInst",
        submeshes: &[sub_a, sub_b],
        materials: &[mat_std],
        skeleton: &skel,
        generator: None,
        include_source_uv: false,
    })
    .expect("canonical glb");

    let doc = gltf::Gltf::from_slice(&canonical.bytes).expect("parse glb");
    assert_eq!(doc.meshes().count(), 1, "non-uniformly scaled identical instances must share 1 mesh");
    let bin = doc.blob.as_deref().unwrap();
    let prim = doc.meshes().next().unwrap().primitives().next().unwrap();
    let reader = prim.reader(|b| (b.index() == 0).then_some(bin));
    let local_normals: Vec<[f32; 3]> = reader.read_normals().unwrap().collect();
    let local_tangents: Vec<[f32; 4]> = reader.read_tangents().unwrap().collect();

    let world_mats = compose_gltf_world_matrices(&doc);
    for (name, exp_m, exp_n, exp_t) in [
        ("SM_nu_a", m_a, &expected_a_n, &expected_a_t),
        ("SM_nu_b", m_b, &expected_b_n, &expected_b_t),
    ] {
        let got_m = world_mats[name];
        assert!(got_m.abs_diff_eq(exp_m, 1e-4), "{name} world matrix mismatch");
        let n_mat = Mat3::from_mat4(got_m.inverse()).transpose();
        for (vi, (ln, lt)) in local_normals.iter().zip(local_tangents.iter()).enumerate() {
            let wn = (n_mat * Vec3::from_array(*ln)).normalize();
            let wt = got_m.transform_vector3(Vec3::new(lt[0], lt[1], lt[2])).normalize();
            let target_n = Vec3::from_slice(&exp_n[vi * 3..vi * 3 + 3]);
            let target_t = Vec3::from_slice(&exp_t[vi * 4..vi * 4 + 3]);
            assert!((wn - target_n).length() < 1e-4, "{name} v{vi} normal mismatch: {wn:?} vs {target_n:?}");
            assert!((wt - target_t).length() < 1e-4, "{name} v{vi} tangent mismatch: {wt:?} vs {target_t:?}");
            assert!(wn.dot(wt).abs() < 1e-4, "{name} v{vi} non-orthogonal: dot={}", wn.dot(wt));
        }
    }
}

#[test]
fn engine_packers_emit_rgb8_and_blender_roblox_isolates_shared_images_from_usdz() {
    let dir = fresh_temp_dir("packer_rgb8_blender");
    let sub = make_watertight_cube_submesh("cube", "m1", false);
    let mut mat = make_baked_pbr_material("m1", "IsoMat", false);
    let img_2k = RgbaImage::from_pixel(2048, 2048, Rgba([180, 90, 45, 255]));
    mat.textures_by_channel.insert(BakeChannelKind::BaseColor, encode_legacy_rgba8_png(&img_2k));
    mat.textures_by_channel.insert(
        BakeChannelKind::Normal,
        encode_legacy_rgba8_png(&RgbaImage::from_pixel(2048, 2048, Rgba([128, 128, 255, 255]))),
    );
    mat.textures_by_channel.insert(
        BakeChannelKind::Orm,
        encode_legacy_rgba8_png(&RgbaImage::from_pixel(2048, 2048, Rgba([255, 128, 32, 255]))),
    );

    let ue5_dir = dir.join("ue5_pack");
    let ue5 = pack_ue5_textures(std::slice::from_ref(&mat), &ue5_dir).unwrap();
    assert_eq!(fs::read(ue5_dir.join(&ue5.materials["IsoMat"]["base_color"])).unwrap()[25], 2);
    assert_eq!(fs::read(ue5_dir.join(&ue5.materials["IsoMat"]["normal_dx"])).unwrap()[25], 2);

    let unity_dir = dir.join("unity_pack");
    let unity = pack_unity_textures(std::slice::from_ref(&mat), &unity_dir).unwrap();
    assert_eq!(fs::read(unity_dir.join(&unity.materials["IsoMat"]["base_map"])).unwrap()[25], 2);
    assert_eq!(fs::read(unity_dir.join(&unity.materials["IsoMat"]["urp_metallic_smoothness"])).unwrap()[25], 6);

    let rbx_dir = dir.join("rbx_pack");
    let rbx = pack_roblox_textures(std::slice::from_ref(&mat), std::slice::from_ref(&sub), &rbx_dir, 1024).unwrap();
    assert_eq!(fs::read(rbx_dir.join(&rbx.materials["IsoMat"].color_map)).unwrap()[25], 2);

    if discover_blender(None).is_some() {
        let skel = make_test_skeleton();
        let in_glb = dir.join("canonical_2k.glb");
        write_canonical_glb_to_file(
            &CanonicalGlbInput {
                asset_name: "Iso2K",
                submeshes: &[sub],
                materials: &[mat],
                skeleton: &skel,
                generator: None,
                include_source_uv: false,
            },
            &in_glb,
        )
        .unwrap();
        let cfg = BlenderBridgeConfig { gltfpack_path: discover_gltfpack(None), ..Default::default() };
        let conv_dir = dir.join("presets");
        let conv = run_blender_convert_engines(
            &cfg,
            &BlenderConvertRequest {
                input_glb: in_glb,
                out_dir: conv_dir.clone(),
                targets: vec![EngineTarget::Roblox, EngineTarget::Usdz],
                roblox_studs: false,
                roblox_max_res: 1024,
            },
        )
        .expect("blender roblox + usdz");
        assert!(conv.ok);
        let rbx_glb = fs::read(conv_dir.join("roblox/asset_roblox.glb")).unwrap();
        for png in decode_glb_images(&rbx_glb) {
            let decoded = image::load_from_memory(&png).unwrap();
            assert!(decoded.width() <= 1024 && decoded.height() <= 1024);
        }
        assert!(conv_dir.join("usdz/asset.usdz").is_file());
    }
    let _ = fs::remove_dir_all(&dir);
}
