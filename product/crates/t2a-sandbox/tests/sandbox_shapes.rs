use t2a_ir::load_gold_fixture_source;
use t2a_sandbox::{ExtractSceneOptions, SandboxLaunchOptions, SandboxSession};
use t2a_types::{
    EntryCodeShape, PrepareBakeGroupsPayload, PrepareBakeOptions, SerializedBakeSubmesh, SsaaFactor,
};

#[tokio::test]
async fn live_mount_bare_r3f_lantern_shape() {
    let fixture =
        load_gold_fixture_source("06-bare-r3f-lantern").expect("load 06-bare-r3f-lantern");
    let session = SandboxSession::launch(
        &fixture.source,
        &fixture.descriptor.file_name,
        &SandboxLaunchOptions::default(),
    )
    .await
    .expect("launch 06-bare-r3f-lantern");

    assert_eq!(session.transpile_result().entry_shape, EntryCodeShape::R3fBare);
    assert!(session.summary.asset_mesh_count >= 5);
    assert!(
        session.console_errors.is_empty(),
        "unexpected console errors: {:?}",
        session.console_errors
    );
    session.close().await.expect("close lantern session");
}

#[tokio::test]
async fn live_mount_vanilla_side_effect_and_deterministic_freeze() {
    let source = r#"
import * as THREE from "three";
const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(45, 1, 0.1, 100);
camera.position.set(0, 1, 3);
const renderer = new THREE.WebGLRenderer({ antialias: true });
renderer.setSize(256, 256);
document.body.appendChild(renderer.domElement);
const mesh = new THREE.Mesh(
  new THREE.BoxGeometry(1, 1, 1),
  new THREE.MeshStandardMaterial({ color: 0x5588cc })
);
mesh.name = "spin_box";
scene.add(mesh);
function tick() {
  mesh.rotation.y = performance.now() * 0.001;
  renderer.render(scene, camera);
  requestAnimationFrame(tick);
}
tick();
"#;
    let opts = SandboxLaunchOptions {
        width: 256,
        height: 256,
        freeze_time_sec: 1.5,
        freeze_frame_index: 30,
        seed: 4242,
        ..SandboxLaunchOptions::default()
    };
    let session = SandboxSession::launch(source, "vanilla.js", &opts)
        .await
        .expect("launch vanilla side-effect");

    assert_eq!(
        session.transpile_result().entry_shape,
        EntryCodeShape::VanillaSideEffect
    );
    assert_eq!(session.summary.freeze_time_sec, 1.5);
    assert!(session.summary.stepped_frames >= 30);
    assert!(session.summary.elapsed_virtual_ms >= 1490.0);
    assert!(session.summary.asset_mesh_count >= 1);
    session.close().await.expect("close vanilla session");
}

#[tokio::test]
async fn live_mount_and_extract_50k_hero_galleon_webgpu() {
    let fixture =
        load_gold_fixture_source("07-abyssal-sunken-galleon").expect("load 07-abyssal-sunken-galleon");
    let opts = SandboxLaunchOptions {
        freeze_time_sec: 1.25,
        timeout_ms: 60_000,
        ..SandboxLaunchOptions::default()
    };
    let session = SandboxSession::launch(&fixture.source, &fixture.descriptor.file_name, &opts)
        .await
        .expect("launch 07-abyssal-sunken-galleon");

    assert!(session.summary.is_web_gpu);
    assert!(session.summary.total_triangles >= 20_000);
    let extracted = session
        .extract_raw_scene(&ExtractSceneOptions {
            timeout_ms: 90_000,
            ..ExtractSceneOptions::default()
        })
        .await
        .expect("extract 07-abyssal-sunken-galleon");
    let total_tris: u32 = extracted.parts.iter().map(|p| p.triangle_count).sum();
    assert!(total_tris >= 20_000, "expected >= 20k extracted tris, got {total_tris}");
    assert!(extracted.materials.iter().any(|m| m.is_node_material));
    session.close().await.expect("close galleon session");
}

#[tokio::test]
async fn live_binary_upload_512_stylized_orb_survives_cdp_fetch_surrogates() {
    let fixture =
        load_gold_fixture_source("04-shader-stylized-orb").expect("load 04-shader-stylized-orb");
    let mut session = SandboxSession::launch(
        &fixture.source,
        &fixture.descriptor.file_name,
        &SandboxLaunchOptions::default(),
    )
    .await
    .expect("launch 04-shader-stylized-orb");

    let extracted = session
        .extract_raw_scene(&ExtractSceneOptions::default())
        .await
        .expect("extract 04-shader-stylized-orb");
    let part = extracted
        .parts
        .iter()
        .find(|p| p.uvs_b64.is_some() && p.normals_b64.is_some())
        .expect("orb part with uvs and normals");

    let payload = PrepareBakeGroupsPayload {
        submeshes: vec![SerializedBakeSubmesh {
            source_vertices_b64: None,
            id: part.id.clone(),
            name: part.name.clone(),
            source_node_id: part.source_node_id.clone(),
            material_id: part.material_id.clone(),
            positions_b64: part.positions_b64.clone(),
            normals_b64: part.normals_b64.clone().expect("normals"),
            bake_local_positions_b64: part.bake_local_positions_b64.clone(),
            bake_local_normals_b64: part.bake_local_normals_b64.clone(),
            bake_uvs_b64: part.uvs_b64.clone().expect("uvs"),
            source_uvs_b64: part.uvs_b64.clone(),
            tangents_b64: None,
            colors_b64: part.colors_b64.clone(),
            indices_b64: part.indices_b64.clone(),
            orig_world_matrix: Some(part.world_matrix),
        }],
        pivot_normalization: Some(extracted.skeleton.pivot_normalization.clone()),
        options: PrepareBakeOptions {
            resolution: 1024,
            ssaa_factor: SsaaFactor::X2,
            skip_browser_jfa: true,
            browser_bake_ao: false,
            browser_downsample: false,
            ao_ray_count: 16,
            force_multipass: false,
            upload_base_url: None,
            source_code: None,
            entry_file: None,
            ..PrepareBakeOptions::default()
        },
    };
    let groups = session
        .prepare_bake_groups(&payload)
        .await
        .expect("prepare_bake_groups on orb");
    assert_eq!(groups, 1);

    let (meta, buffers) = session
        .bake_material_raw_aov(0)
        .await
        .expect("1024@2xSSAA (64 MiB/channel) binary AOV upload must complete without Mojo stall");
    assert!(meta.channels_uploaded);
    assert!(!meta.jfa_applied);
    assert_eq!(meta.bake_width, 2048);
    assert_eq!(meta.bake_height, 2048);
    let expected = 2048 * 2048 * 4;
    assert_eq!(buffers.base_color.len(), expected);
    assert_eq!(buffers.normal.len(), expected);
    assert_eq!(buffers.orm.len(), expected);
    assert_eq!(buffers.emissive.len(), expected);
    assert_eq!(buffers.coverage.len(), expected);

    session.dispose_bake_groups().await.expect("dispose orb bake groups");
    session.close().await.expect("close orb session");
}
