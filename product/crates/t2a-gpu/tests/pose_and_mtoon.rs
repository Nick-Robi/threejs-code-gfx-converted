use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

use glam::{Mat3, Vec3};
use t2a_gpu::{
    build_physics_overlay_for_pose, build_posed_skeleton_overlay, CpuTexture, GpuContext,
    LightingPreset, LoadedGlbScene, LoadedMaterial, LoadedPrimitive, MeshVertex, OrbitCamera,
    PoseMotionParams, PreviewPose, ScenePose, ShadingMode, ViewportRenderParams, ViewportRenderer,
};
use t2a_types::{
    Box3Bounds, CharacterPhysicsIr, ColliderShapeKind, JiggleZoneSpec, PhysicsCollider,
    SpringBoneChain, SpringChainKind, SpringJointSpec,
};

fn build_sphere_scene(vcol: [f32; 4], mat: LoadedMaterial) -> LoadedGlbScene {
    let (rings, sectors, radius) = (36u32, 48u32, 0.50_f32);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let (sin_p, cos_p) = (v * PI).sin_cos();
        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let (sin_t, cos_t) = (u * TAU).sin_cos();
            let (nx, ny, nz) = (sin_p * cos_t, cos_p, sin_p * sin_t);
            vertices.push(MeshVertex {
                position: [nx * radius, ny * radius, nz * radius], normal: [nx, ny, nz],
                tangent: [-sin_t, 0.0, cos_t, 1.0],
                uv: [u, v], color: vcol,
            });
        }
    }
    let stride = sectors + 1;
    for r in 0..rings {
        for s in 0..sectors {
            let (i0, i1, i2, i3) = (r * stride + s, r * stride + s + 1, (r + 1) * stride + s, (r + 1) * stride + s + 1);
            indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
        }
    }
    LoadedGlbScene {
        primitives: vec![LoadedPrimitive { vertices, indices, material_index: 0 }],
        materials: vec![mat],
        bounds: Box3Bounds { min: [-radius; 3], max: [radius; 3] },
    }
}

fn silk_strand_texture(size: u32) -> CpuTexture {
    let mut rgba8 = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        let v = y as f32 / size as f32;
        for x in 0..size {
            let u = (x as f32 / size as f32) * TAU;
            let strand = 0.02 * (19.0 * u + 3.0 * v).cos() + 0.02 * (9.0 * u + 6.0 * v).sin();
            let val = ((0.78 + strand).clamp(0.0, 1.0) * 255.0) as u8;
            rgba8.extend_from_slice(&[val, val, val, 255]);
        }
    }
    CpuTexture { width: size, height: size, rgba8 }
}

fn iris_texture(size: u32) -> CpuTexture {
    let mut rgba8 = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        let ny = ((y as f32 + 0.5) / size as f32) * 2.0 - 1.0;
        for x in 0..size {
            let nx = ((x as f32 + 0.5) / size as f32) * 2.0 - 1.0;
            let r = nx.hypot(ny);
            let px = if r < 0.34 { [16u8, 12, 18, 255] } else if r < 0.92 { [224, 54, 48, 255] } else { [36, 18, 24, 255] };
            rgba8.extend_from_slice(&px);
        }
    }
    CpuTexture { width: size, height: size, rgba8 }
}

fn hemisphere_means(rgba: &[u8], w: u32, h: u32) -> ([f64; 3], usize, [f64; 3], usize) {
    let key = Vec3::new(0.58, 0.72, 0.38).normalize();
    let (mut lit, mut lit_n, mut shade, mut shade_n) = ([0.0f64; 3], 0usize, [0.0f64; 3], 0usize);
    let r_px = (w as f32) * (0.50 / 1.24);
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let px = &rgba[idx..idx + 4];
            if px[0] < 4 && px[1] < 4 && px[2] < 4 { continue; }
            let nx = (x as f32 + 0.5 - cx) / r_px;
            let ny = (cy - (y as f32 + 0.5)) / r_px;
            let z2 = 1.0 - nx * nx - ny * ny;
            if z2 <= 0.08 { continue; }
            let ndotl = Vec3::new(nx, ny, z2.sqrt()).dot(key);
            if !(-0.18..=0.15).contains(&ndotl) {
                assert!(px[0] > px[1].max(px[2]), "gray pixel ({x}, {y}): {px:?}");
            }
            if ndotl > 0.15 {
                for c in 0..3 { lit[c] += px[c] as f64; }
                lit_n += 1;
            } else if ndotl < -0.18 {
                for c in 0..3 { shade[c] += px[c] as f64; }
                shade_n += 1;
            }
        }
    }
    let avg = |sum: [f64; 3], n: usize| sum.map(|v| v / n.max(1) as f64);
    (avg(lit, lit_n), lit_n, avg(shade, shade_n), shade_n)
}

#[test]
fn mtoon_red_hair_and_iris_preserve_hue_without_gray_collapse() {
    let ctx = GpuContext::new_headless().expect("headless gpu");
    let mut renderer = ViewportRenderer::new(Arc::clone(&ctx.device), Arc::clone(&ctx.queue), wgpu::TextureFormat::Rgba8Unorm);
    let cam = OrbitCamera { target: [0.0; 3], yaw: 0.0, pitch: 0.0, distance: 3.0, orthographic: true, ortho_half_height: 0.62, ..Default::default() };
    let params = ViewportRenderParams {
        shading_mode: ShadingMode::MToonCel, lighting_preset: LightingPreset::Studio,
        show_grid: false, clear_color: [0.0, 0.0, 0.0, 1.0], ..Default::default()
    };
    for (label, shade_col) in [("authored_crimson", [0.333, 0.026, 0.024]), ("neutral_shade_factor", [0.64, 0.64, 0.64])] {
        let mat = LoadedMaterial {
            name: "Hair/hair#ffffff".into(),
            base_color_factor: [1.0, 1.0, 1.0, 1.0],
            roughness_factor: 0.52,
            shade_color: Some(shade_col),
            shading_toony: 0.92,
            shading_shift: -0.08,
            base_color_tex: Some(silk_strand_texture(64)),
            ..Default::default()
        };
        let scene = build_sphere_scene([0.82, 0.065, 0.048, 1.0], mat);
        renderer.load_scene(&scene);
        let rgba = renderer.render_offscreen_rgba8(&ctx, 192, 192, &cam, &params).expect("render hair");
        let (lit, lit_n, shaded, shaded_n) = hemisphere_means(&rgba, 192, 192);
        println!(
            "MTOON_HAIR {label}: lit=[{:.1},{:.1},{:.1}] (r/g={:.2}, r/b={:.2}) shaded=[{:.1},{:.1},{:.1}] (r/g={:.2}, r/b={:.2})",
            lit[0], lit[1], lit[2], lit[0] / lit[1].max(0.1), lit[0] / lit[2].max(0.1),
            shaded[0], shaded[1], shaded[2], shaded[0] / shaded[1].max(0.1), shaded[0] / shaded[2].max(0.1),
        );
        assert!(lit_n > 500 && shaded_n > 500, "{label}: lit_n={lit_n} shaded_n={shaded_n}");
        assert!(lit[0] > lit[1] * 1.4 && lit[0] > lit[2] * 1.4, "{label} lit lost red hue: {lit:?}");
        assert!(shaded[0] > shaded[1] * 1.4 && shaded[0] > shaded[2] * 1.4, "{label} shaded collapsed to gray: {shaded:?}");
        assert!(shaded[0] > 40.0 && shaded[0] < lit[0] * 0.9, "{label} shaded contrast invalid: lit={lit:?} shaded={shaded:?}");
    }
    let iris_mat = LoadedMaterial {
        name: "Face/iris#ffffff".into(),
        base_color_factor: [1.0, 1.0, 1.0, 1.0],
        roughness_factor: 0.08,
        shade_color: Some([0.72, 0.76, 0.86]),
        shading_toony: 0.92,
        shading_shift: -0.08,
        base_color_tex: Some(iris_texture(64)),
        ..Default::default()
    };
    let mut flat_iris = LoadedGlbScene {
        primitives: vec![LoadedPrimitive {
            vertices: [[-0.4,-0.4,0.], [0.4,-0.4,0.], [0.4,0.4,0.], [-0.4,0.4,0.]].map(|p| MeshVertex {
                uv: [if p[0] > 0. { 1. } else { 0. }, if p[1] > 0. { 1. } else { 0. }], ..mesh_landmark(p)
            }).to_vec(),
            indices: vec![0, 1, 2, 0, 2, 3],
            material_index: 0,
        }],
        materials: vec![iris_mat],
        bounds: Box3Bounds { min: [-0.4, -0.4, -0.05], max: [0.4, 0.4, 0.05] },
    };
    renderer.load_scene(&flat_iris);
    let iris_lit = renderer.render_offscreen_rgba8(&ctx, 128, 128, &cam, &params).expect("render lit iris");
    for v in &mut flat_iris.primitives[0].vertices { v.normal = [-0.55, -0.68, 0.48]; }
    renderer.load_scene(&flat_iris);
    let iris_shaded = renderer.render_offscreen_rgba8(&ctx, 128, 128, &cam, &params).expect("render shaded iris");
    let highlight = (Vec3::Z + Vec3::new(0.58, 0.72, 0.38).normalize()).normalize();
    for v in &mut flat_iris.primitives[0].vertices { v.normal = highlight.to_array(); }
    renderer.load_scene(&flat_iris);
    let glossy = renderer.render_offscreen_rgba8(&ctx, 128, 128, &cam, &params).unwrap();
    for (tag, buf) in [("lit_iris", &iris_lit), ("shaded_iris", &iris_shaded), ("glossy_iris", &glossy)] {
        let center = &buf[(64 * 128 + 64) * 4..][..3];
        let ring = &buf[(64 * 128 + 86) * 4..][..3];
        println!("MTOON {tag} pupil={center:?} ring={ring:?}");
        assert!(center[0] < 95 && center[1] < 95 && center[2] < 95, "{tag} pupil washed out: {center:?}");
        assert!(ring[0] as f32 > ring[1] as f32 * 1.4 && ring[0] as f32 > ring[2] as f32 * 1.4, "{tag} ring lost chroma: {ring:?}");
    }
}

fn humanoid_rest_pose() -> ScenePose {
    let joints: [(&str, Option<&str>, [f32; 3]); 24] = [
        ("Hips", None, [0.0, 0.955, -0.005]), ("Spine", Some("Hips"), [0.0, 1.080, 0.005]),
        ("Chest", Some("Spine"), [0.0, 1.200, -0.008]), ("UpperChest", Some("Chest"), [0.0, 1.320, -0.012]),
        ("Neck", Some("UpperChest"), [0.0, 1.388, -0.008]), ("Head", Some("Neck"), [0.0, 1.462, 0.0]),
        ("LeftShoulder", Some("UpperChest"), [0.050, 1.380, -0.007]), ("LeftUpperArm", Some("LeftShoulder"), [0.162, 1.365, 0.0]),
        ("LeftLowerArm", Some("LeftUpperArm"), [0.427, 1.365, -0.011]), ("LeftHand", Some("LeftLowerArm"), [0.675, 1.364, 0.0]),
        ("RightShoulder", Some("UpperChest"), [-0.050, 1.380, -0.007]), ("RightUpperArm", Some("RightShoulder"), [-0.162, 1.365, 0.0]),
        ("RightLowerArm", Some("RightUpperArm"), [-0.427, 1.365, -0.011]), ("RightHand", Some("RightLowerArm"), [-0.675, 1.364, 0.0]),
        ("LeftUpperLeg", Some("Hips"), [0.091, 0.930, -0.003]), ("LeftLowerLeg", Some("LeftUpperLeg"), [0.083, 0.567, 0.014]),
        ("LeftFoot", Some("LeftLowerLeg"), [0.081, 0.123, -0.008]), ("RightUpperLeg", Some("Hips"), [-0.091, 0.930, -0.003]),
        ("RightLowerLeg", Some("RightUpperLeg"), [-0.083, 0.567, 0.014]), ("RightFoot", Some("RightLowerLeg"), [-0.081, 0.123, -0.008]),
        ("Hair_Back_0", Some("Head"), [0.0, 1.610, -0.084]), ("Hair_Back_1", Some("Hair_Back_0"), [0.0, 1.534, -0.095]),
        ("Bust_L", Some("Chest"), [0.062, 1.250, 0.073]), ("Bust_R", Some("Chest"), [-0.062, 1.250, 0.073]),
    ];
    let mut pose = ScenePose { skin_joint_count: joints.len(), ..Default::default() };
    for (name, parent, pos) in joints {
        if let Some(p) = parent { pose.bone_edges.push((pose.bone_world_positions[p], pos)); }
        pose.bone_world_positions.insert(name.into(), pos);
        pose.bone_world_bases.insert(name.into(), Mat3::IDENTITY);
    }
    pose
}

fn humanoid_physics() -> CharacterPhysicsIr {
    let mut phys = CharacterPhysicsIr::default_anime_humanoid();
    phys.colliders = [
        ("Col_Head", "Head", ColliderShapeKind::Sphere, [0.0, 0.09, 0.0], [0.0; 3], 0.10),
        ("Col_Chest", "Chest", ColliderShapeKind::Capsule, [0.0; 3], [0.0, 0.18, 0.0], 0.11),
        ("Col_Hips", "Hips", ColliderShapeKind::Capsule, [0.0, -0.02, 0.0], [0.0, 0.11, 0.0], 0.12),
        ("Col_LeftArm", "LeftUpperArm", ColliderShapeKind::Capsule, [0.0; 3], [0.25, 0.0, 0.0], 0.044),
        ("Col_RightArm", "RightUpperArm", ColliderShapeKind::Capsule, [0.0; 3], [-0.25, 0.0, 0.0], 0.044),
        ("Col_LeftThigh", "LeftUpperLeg", ColliderShapeKind::Capsule, [0.0; 3], [0.0, -0.35, 0.0], 0.072),
        ("Col_RightThigh", "RightUpperLeg", ColliderShapeKind::Capsule, [0.0; 3], [0.0, -0.35, 0.0], 0.072),
    ].into_iter().map(|(n, b, shape, offset, tail, radius)| PhysicsCollider {
        name: n.into(), bone_name: b.into(), shape, offset, tail, radius,
    }).collect();
    phys.springs = vec![SpringBoneChain {
        name: "Hair_Back".into(), kind: SpringChainKind::Hair, collider_groups: vec!["head".into()], wind_scale: 1.0,
        joints: ["Hair_Back_0", "Hair_Back_1"].into_iter().map(|b| SpringJointSpec {
            bone_name: b.into(), stiffness: 0.45, drag: 0.24, gravity_power: 0.28, gravity_dir: [0.0, -1.0, 0.0], hit_radius: 0.02,
        }).collect(),
    }];
    phys.jiggle_zones = ["Bust_L", "Bust_R"].into_iter().map(|b| JiggleZoneSpec {
        name: b.into(), bone_name: b.into(), stiffness: 1.4, damping: 0.5, squash_limit: 0.012, gravity_scale: 0.14,
    }).collect();
    phys.collider_groups = BTreeMap::new();
    phys
}

fn mesh_landmark(position: [f32; 3]) -> MeshVertex {
    MeshVertex { position, normal: Vec3::Z.to_array(), tangent: [1., 0., 0., 1.], uv: [0.; 2], color: [1.; 4] }
}

#[test]
fn animated_pose_drives_bones_and_colliders_in_lockstep() {
    let rest = humanoid_rest_pose();
    let physics = humanoid_physics();
    let limbs = [
        ("LeftUpperArm", "LeftLowerArm", "Col_LeftArm"),
        ("RightUpperArm", "RightLowerArm", "Col_RightArm"),
        ("LeftUpperLeg", "LeftLowerLeg", "Col_LeftThigh"),
        ("RightUpperLeg", "RightLowerLeg", "Col_RightThigh"),
    ];
    let mut vertices = Vec::new();
    let center = |pose: &ScenePose, name: &str| {
        let col = physics.colliders.iter().find(|c| c.name == name).unwrap();
        let mid = (Vec3::from(col.offset) + Vec3::from(col.tail)) * 0.5;
        pose.transform(&col.bone_name).unwrap().transform_point3(mid)
    };
    for (start, end, col) in limbs {
        vertices.extend([rest.bone_world_positions[start], rest.bone_world_positions[end], center(&rest, col).to_array()].map(mesh_landmark));
    }
    let springs = ["Hair_Back_0", "Hair_Back_1"];
    let hair = springs.map(|b| mesh_landmark(rest.bone_world_positions[b]));
    let scene = LoadedGlbScene {
        primitives: vec![
            LoadedPrimitive { vertices, indices: (0..12).collect(), material_index: 0 },
            LoadedPrimitive { vertices: hair.to_vec(), indices: vec![0, 1, 0], material_index: 1 },
        ],
        materials: vec![LoadedMaterial { scene_pose: Some(Arc::new(rest)), ..Default::default() },
            LoadedMaterial { name: "Hair/hair".into(), ..Default::default() }],
        bounds: Box3Bounds { min: [-0.7, 0.0, -0.3], max: [0.7, 1.7, 0.3] },
    };
    let ctx = GpuContext::new_headless().expect("headless gpu");
    let mut vp = ViewportRenderer::new(ctx.device.clone(), ctx.queue.clone(), wgpu::TextureFormat::Rgba8Unorm);
    vp.load_scene(&scene);
    vp.set_physics_overlay(Some(&physics));
    vp.set_skeleton(Some(&t2a_types::SkeletonIr {
        schema_version: t2a_types::SCHEMA_VERSION.into(),
        root_node_id: "root".into(),
        extraction_method: t2a_types::SkeletonExtractionMethod::Analytical,
        pivot_normalization: t2a_types::PivotNormalization {
            original_min_y: 0., translation_offset: [0.; 3], unit_scale: 1.,
            up_axis: t2a_types::UpAxis::PlusY, forward_axis: t2a_types::ForwardAxis::MinusZ,
            normalized_bounds: scene.bounds,
        },
        nodes: vec![], primitive_spines: vec![], curve_skeleton_joints: vec![], symmetry_pairs: vec![],
    }));
    assert_eq!(vp.skeleton_overlay_vertex_count(), 0);
    let cam = OrbitCamera { target: [0.0, 0.9, 0.0], yaw: 0.45, pitch: 0.1, distance: 3.1, ..Default::default() };
    let params = ViewportRenderParams {
        show_grid: false, show_skeleton_xray: true, show_physics_overlay: true, clear_color: [0.0, 0.0, 0.0, 1.0],
        ..Default::default()
    };
    let mut images = Vec::new();
    for (mode, phase) in [(PreviewPose::TPose, 0.), (PreviewPose::APose, 0.), (PreviewPose::Stride, FRAC_PI_2)] {
        let (pose, parts) = scene.deform_scene(&scene, PoseMotionParams::for_preview(mode, phase, 1.68));
        for (i, part) in parts.iter().enumerate() { vp.update_primitive_vertices(i, part); }
        vp.set_active_pose(pose);
        images.push(vp.render_offscreen_rgba8(&ctx, 192, 192, &cam, &params).unwrap());
        let pose = vp.active_pose();
        let mesh = vp.read_primitive_vertices(&ctx, 0).unwrap();
        let (bones, overlays) = vp.read_overlays(&ctx).unwrap();
        assert!(bones == build_posed_skeleton_overlay(pose));
        assert!(overlays == build_physics_overlay_for_pose(pose, &physics));
        for (i, (start, end, col)) in limbs.into_iter().enumerate() {
            let joint = |b: &str| Vec3::from(pose.bone_world_positions[b]);
            let marker = |k: usize| Vec3::from(mesh[3 * i + k].position);
            assert!(marker(0).distance(joint(start)) < 1e-5, "{mode:?} {start} mesh drift {}", marker(0).distance(joint(start)));
            assert!(marker(1).distance(joint(end)) < 1e-5);
            assert!(bones.as_chunks::<2>().0.iter().any(|e| e[0].position == joint(start).to_array() && e[1].position == joint(end).to_array()));
            let mut one = physics.clone();
            one.springs.clear();
            one.jiggle_zones.clear();
            one.colliders.retain(|c| c.name == col);
            let wire = build_physics_overlay_for_pose(pose, &one);
            let ctr = (wire.iter().map(|v| Vec3::from(v.position).as_dvec3()).sum::<glam::DVec3>() / wire.len() as f64).as_vec3();
            let err = ctr.distance(marker(2));
            assert!(err < 1e-6 && ctr.distance(center(pose, col)) < 1e-6, "{mode:?} {col} drift {err}");
            let dc = ctr - center(&scene, col);
            let de = marker(1) - Vec3::from(scene.bone_world_positions[end]);
            println!("{mode:?} {col} end_dy={:.5} col_dy={:.5} end_dz={:.5} col_dz={:.5} err_mm={:.5}", de.y, dc.y, de.z, dc.z, err * 1000.);
            match mode {
                PreviewPose::TPose => assert!(de.length() < 1e-6 && dc.length() < 1e-5),
                PreviewPose::APose if i < 2 => {
                    assert!((joint(start).y - joint(end).y - 0.265 * 0.80_f32.sin()).abs() < 1e-5);
                    assert!(de.y < -0.1 && dc.y < -0.1);
                }
                PreviewPose::Stride => {
                    let sign = [-1., 1., 1., -1.][i];
                    assert!(sign * de.z > 0.09 && sign * dc.z > 0.04);
                }
                _ => {}
            }
        }
        let hair = vp.read_primitive_vertices(&ctx, 1).unwrap();
        assert!(overlays.as_chunks::<2>().0.iter().any(|e| e[0].position == hair[0].position && e[1].position == hair[1].position));
        if mode == PreviewPose::Stride {
            assert_ne!(hair[1].position, scene.bone_world_positions[springs[1]]);
            assert!(center(pose, "Col_LeftThigh").z - center(pose, "Col_RightThigh").z > 0.08);
        }
    }
    vp.reset_active_pose();
    assert_eq!(vp.skeleton_overlay_vertex_count(), 0);
    vp.set_skeleton(None);
    assert!(vp.read_overlays(&ctx).unwrap().0 == build_posed_skeleton_overlay(&scene));
    for pair in images.windows(2) {
        let diff = pair[0].as_chunks::<4>().0.iter().zip(pair[1].as_chunks::<4>().0.iter()).filter(|(x, y)| x != y).count();
        assert!(diff > 300, "pose overlay did not move");
    }
}

#[test]
fn glb_skin_uses_joint_palette_and_inherited_arm_motion() {
    use gltf::binary::{Glb, Header};
    let json = br#"{
      "asset":{"version":"2.0"},"scenes":[{"nodes":[0,3]}],
      "nodes":[{"name":"Spine","children":[1]},{"name":"LeftUpperArm","translation":[0.16,1.36,0],"children":[2]},
               {"name":"Grip","translation":[0.2,0,0]},{"mesh":0,"skin":0}],
      "skins":[{"joints":[2,0,1]}],"meshes":[{"primitives":[{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}}]}],
      "buffers":[{"byteLength":96}],"bufferViews":[{"buffer":0,"byteLength":96}],
      "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0.4,1.36,0],"max":[0.5,1.4,0.1]},
        {"bufferView":0,"byteOffset":36,"componentType":5121,"count":3,"type":"VEC4"},
        {"bufferView":0,"byteOffset":48,"componentType":5126,"count":3,"type":"VEC4"}]
    }"#;
    let mut bytes = bytemuck::cast_slice(&[0.4f32,1.36,0., 0.5,1.36,0., 0.4,1.4,0.1]).to_vec();
    bytes.extend([1,0,0,0, 0,0,0,0, 0,1,0,0]);
    bytes.extend_from_slice(bytemuck::cast_slice(&[1f32,0.,0.,0., 1.,0.,0.,0., 0.25,0.5,0.,0.]));
    let header = Header { magic: *b"glTF", version: 2, length: 0 };
    let glb = Glb { header, json: json.as_slice().into(), bin: Some(bytes.into()) }.to_vec().unwrap();
    let scene = t2a_gpu::load_glb_bytes(&glb).unwrap();
    assert_eq!(scene.primitive_skins[&0].joint_names, ["Grip","Spine","LeftUpperArm"]);
    let (pose, meshes) = scene.deform_scene(&scene, PoseMotionParams::default());
    let rot = Mat3::from_rotation_z(-0.8);
    for (i, weight) in [0., 1., 1./3.].into_iter().enumerate() {
        let (v, out) = (&scene.primitives[0].vertices[i], &meshes[0][i]);
        let p = Vec3::from(v.position);
        let arm = Vec3::from(pose.bone_world_positions["LeftUpperArm"]) + rot * (p - Vec3::new(0.16,1.36,0.));
        let direction = |x: Vec3| x.lerp(rot * x, weight).normalize();
        assert!(p.lerp(arm, weight).distance(out.position.into()) < 1e-6);
        assert!(direction(v.normal.into()).distance(out.normal.into()) < 1e-6);
        assert!(direction(glam::Vec4::from(v.tangent).truncate()).extend(v.tangent[3]).distance(out.tangent.into()) < 1e-6);
    }
}
