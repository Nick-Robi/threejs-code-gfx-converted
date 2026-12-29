use glam::Vec3;
use gltf::binary::{Glb, Header};
use t2a_gpu::{build_physics_overlay_from_scene, load_glb_bytes, OverlayVertex};
use t2a_types::CharacterPhysicsIr;

fn fixture() -> Vec<u8> {
    let json = br#"{
        "asset":{"version":"2.0"}, "scene":0, "scenes":[{"nodes":[0]}],
        "extensionsUsed":["VRMC_vrm","VRMC_materials_mtoon"],
        "extensions":{"VRMC_vrm":{"humanoid":{"humanBones":{"head":{"node":1}}}}},
        "nodes":[
            {"translation":[3,2,1],"rotation":[0,0,0.70710678,0.70710678],"scale":[2,2,2],"children":[1]},
            {"name":"Skull","translation":[0.25,0,0],"children":[2]},
            {"translation":[0,0.25,0],"children":[3]},
            {"name":"HairBack_0","translation":[0,0.1,0.04],"children":[4]},
            {"name":"HairBack_1","translation":[-0.2,0.05,0.1]}
        ],
        "skins":[{"joints":[1,3,4]}],
        "materials":[
            {"extensions":{"VRMC_materials_mtoon":{
                "shadeColorFactor":[0.2,0.3,0.4],"shadingToonyFactor":0.85,"shadingShiftFactor":-0.2,
                "outlineWidthMode":"worldCoordinates","outlineWidthFactor":0.006,"outlineColorFactor":[0.3,0.2,0.1]
            }}},
            {"extras":{"vrmMtoon":{"outlineWidth":0.002,"shadeColor":[0.3,0.4,0.5]}}},
            {"extras":{"t2aMtoon":{"shadingShift":0.3,"shadingToony":0.4,"outlineColor":[0,1,0]}}},
            {}
        ]
    }"#;
    Glb {
        header: Header { magic: *b"glTF", version: 2, length: 0 },
        json: json.as_slice().into(), bin: None,
    }.to_vec().unwrap()
}

fn assert_center(vertices: &[OverlayVertex], expected: [f32; 3]) {
    let center = vertices.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>() / vertices.len() as f32;
    assert!(center.distance(expected.into()) < 1e-4, "{center} vs {expected:?}");
}

#[test]
fn posed_joints_and_transformed_collider_offsets_match_the_glb() {
    let scene = load_glb_bytes(&fixture()).unwrap();
    let mut physics = CharacterPhysicsIr::default_anime_humanoid();
    assert_eq!(scene.skin_joint_count, 3);
    assert_eq!(scene.bone_edges.len(), 2);
    assert_eq!(scene.bone_edges[0].1, scene.bone_world_positions["HairBack_0"]);
    assert_eq!(scene.bone_world_positions["head"], scene.bone_world_positions["Skull"]);
    let verts = build_physics_overlay_from_scene(&scene, &physics);
    assert_eq!(verts.len(), 108 + 24 + 2 + 24);
    assert_center(&verts[..108], [2.84, 2.5, 1.]);
    assert_center(&verts[108..132], [2.3, 2.5, 1.08]);
    assert_center(&verts[132..133], [2.3, 2.5, 1.08]);
    assert_center(&verts[133..134], [2.2, 2.1, 1.28]);
    assert_center(&verts[134..], [2.2, 2.1, 1.28]);

    physics.springs.clear();
    physics.colliders.remove(0);
    assert!(build_physics_overlay_from_scene(&scene, &physics).is_empty());
    physics.colliders[0].bone_name = "Skull".into();
    let capsule = build_physics_overlay_from_scene(&scene, &physics);
    assert_center(&capsule[..96], [2.96, 2.5, 1.]);
    assert_center(&capsule[96..192], [2.6, 2.5, 1.]);
}

#[test]
fn material_profiles_read_vrm_and_both_studio_extras_with_defaults() {
    let scene = load_glb_bytes(&fixture()).unwrap();
    let m = &scene.materials;
    assert_eq!(m[1].shade_color, Some([0.2, 0.3, 0.4]));
    assert_eq!((m[1].shading_toony, m[1].shading_shift), (0.85, -0.2));
    assert_eq!((m[1].outline_width_m, m[1].outline_color), (0.006, [0.3, 0.2, 0.1]));
    assert_eq!(m[2].shade_color, Some([0.3, 0.4, 0.5]));
    assert_eq!(m[2].outline_width_m, 0.002);
    assert_eq!((m[3].shading_toony, m[3].shading_shift), (0.4, 0.3));
    assert_eq!(m[3].outline_color, [0., 1., 0.]);
    assert_eq!((m[4].shade_color, m[4].outline_width_m), (None, 0.));
}
