use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use t2a_ir::load_gold_fixture_source;
use t2a_sandbox::{
    capture_glb_views, probe_browser_gpu, CaptureViewsOptions, ExtractSceneOptions,
    SandboxLaunchOptions, SandboxSession,
};
use t2a_types::{
    CapturePassKind, GpuBackendKind, PrepareBakeGroupsPayload, PrepareBakeOptions,
    SerializedBakeSubmesh, SsaaFactor,
};

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn unique_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "t2a-sandbox-test-{tag}-{}-{}",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("create test temp dir");
    dir
}

fn assert_valid_png(path: &Path, expected_w: u32, expected_h: u32) {
    let bytes = std::fs::read(path).expect("read captured PNG");
    assert!(bytes.len() > 32, "PNG too small: {}", path.display());
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "invalid PNG magic");
    assert_eq!(&bytes[12..16], b"IHDR", "missing PNG IHDR chunk");
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    assert_eq!(width, expected_w, "PNG width mismatch for {}", path.display());
    assert_eq!(height, expected_h, "PNG height mismatch for {}", path.display());
}

fn build_minimal_triangle_glb() -> Vec<u8> {
    let positions: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.5, 1.0, 0.0];
    let normals: [f32; 9] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0];
    let mut bin = Vec::with_capacity(72);
    for v in positions {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    for v in normals {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let gltf_json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1}}}}]}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36,"target":34962}},{{"buffer":0,"byteOffset":36,"byteLength":36,"target":34962}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}},{{"bufferView":1,"componentType":5126,"count":3,"type":"VEC3"}}]}}"#,
        bin.len()
    );
    let mut json_bytes = gltf_json.into_bytes();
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

#[tokio::test]
async fn live_probe_browser_gpu() {
    let adapter = probe_browser_gpu(20_000)
        .await
        .expect("probe_browser_gpu must succeed on local Chromium");
    assert_ne!(adapter.backend, GpuBackendKind::Unavailable);
    assert!(adapter.max_texture_dimension_2d >= 2048);
    assert!(adapter.max_color_attachments >= 4);
    assert!(!adapter.renderer_string.trim().is_empty());
}

#[tokio::test]
async fn live_mount_extract_capture_and_bake_kitbash_turret() {
    let fixture = load_gold_fixture_source("01-kitbash-turret").expect("load 01-kitbash-turret");
    let mut session = SandboxSession::launch(
        &fixture.source,
        &fixture.descriptor.file_name,
        &SandboxLaunchOptions::default(),
    )
    .await
    .expect("launch 01-kitbash-turret");

    assert!(session.summary.asset_mesh_count >= 5);
    assert!(session.summary.total_triangles > 100);
    assert!(
        session.console_errors.is_empty(),
        "unexpected console errors: {:?}",
        session.console_errors
    );

    let extracted = session
        .extract_raw_scene(&ExtractSceneOptions::default())
        .await
        .expect("extract 01-kitbash-turret");
    assert!(extracted.parts.len() >= 5);
    assert!(extracted.materials.len() >= 2);
    assert!(extracted.skeleton.primitive_spines.len() >= 5);

    let out_dir = unique_test_dir("turret-views");
    let capture_opts = CaptureViewsOptions {
        width: 256,
        height: 256,
        ..CaptureViewsOptions::default()
    };
    let captured = session
        .capture_live_views(&out_dir, &capture_opts)
        .await
        .expect("capture 14 views on 01-kitbash-turret");

    assert_eq!(captured.width, 256);
    assert_eq!(captured.height, 256);
    assert!(captured.asset_bounds.is_finite());
    let size = captured.asset_bounds.size();
    assert!(size[0] > 0.2 && size[0] < 5.0, "expected tight X bounds, got {:?}", size);
    assert!(size[1] > 0.2 && size[1] < 5.0, "expected tight Y bounds, got {:?}", size);
    assert!(size[2] > 0.2 && size[2] < 5.0, "expected tight Z bounds, got {:?}", size);

    for pass in CapturePassKind::ALL {
        let files = captured
            .files_by_pass
            .get(&pass)
            .expect("all 4 capture passes must exist");
        assert_eq!(files.len(), 14, "expected 14 views for pass {pass:?}");
        for path in files {
            assert_valid_png(path, 256, 256);
        }
    }

    let first_part = extracted
        .parts
        .iter()
        .find(|p| p.uvs_b64.is_some() && p.normals_b64.is_some())
        .expect("turret must have a textured part with UVs and normals");
    let submesh = SerializedBakeSubmesh {
        source_vertices_b64: None,
        id: first_part.id.clone(),
        name: first_part.name.clone(),
        source_node_id: first_part.source_node_id.clone(),
        material_id: first_part.material_id.clone(),
        positions_b64: first_part.positions_b64.clone(),
        normals_b64: first_part.normals_b64.clone().expect("normals"),
        bake_local_positions_b64: first_part.bake_local_positions_b64.clone(),
        bake_local_normals_b64: first_part.bake_local_normals_b64.clone(),
        bake_uvs_b64: first_part.uvs_b64.clone().expect("uvs"),
        source_uvs_b64: first_part.uvs_b64.clone(),
        tangents_b64: None,
        colors_b64: first_part.colors_b64.clone(),
        indices_b64: first_part.indices_b64.clone(),
        orig_world_matrix: Some(first_part.world_matrix),
    };
    let payload = PrepareBakeGroupsPayload {
        submeshes: vec![submesh],
        pivot_normalization: Some(extracted.skeleton.pivot_normalization.clone()),
        options: PrepareBakeOptions {
            resolution: 64,
            ssaa_factor: SsaaFactor::X1,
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
    let group_count = session
        .prepare_bake_groups(&payload)
        .await
        .expect("prepare_bake_groups");
    assert_eq!(group_count, 1);

    let (meta, buffers) = session
        .bake_material_raw_aov(0)
        .await
        .expect("bake_material_raw_aov");
    assert!(meta.channels_uploaded, "AOVs must stream via binary loopback upload");
    assert!(!meta.jfa_applied, "skipBrowserJfa must be true");
    let expected_len = (meta.bake_width * meta.bake_height * 4) as usize;
    assert_eq!(buffers.base_color.len(), expected_len);
    assert_eq!(buffers.normal.len(), expected_len);
    assert_eq!(buffers.orm.len(), expected_len);
    assert_eq!(buffers.emissive.len(), expected_len);
    assert_eq!(buffers.coverage.len(), expected_len);

    session.dispose_bake_groups().await.expect("dispose_bake_groups");
    session.close().await.expect("close turret session");
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[tokio::test]
async fn live_mount_and_extract_procedural_relic_displacement() {
    let fixture = load_gold_fixture_source("02-procedural-relic").expect("load 02-procedural-relic");
    let session = SandboxSession::launch(
        &fixture.source,
        &fixture.descriptor.file_name,
        &SandboxLaunchOptions::default(),
    )
    .await
    .expect("launch 02-procedural-relic");

    let extracted = session
        .extract_raw_scene(&ExtractSceneOptions::default())
        .await
        .expect("extract 02-procedural-relic");
    assert!(
        extracted.displacement_stats.displaced_vertex_count > 300,
        "expected > 300 displaced verts, got {}",
        extracted.displacement_stats.displaced_vertex_count
    );
    assert!(extracted.displacement_stats.max_displacement_meters > 0.005);
    assert!(extracted.parts.iter().any(|p| p.displaced_vertex_count > 300));
    session.close().await.expect("close relic session");
}

#[tokio::test]
async fn live_mount_and_extract_tsl_webgpu_crystal() {
    let fixture =
        load_gold_fixture_source("03-tsl-webgpu-crystal").expect("load 03-tsl-webgpu-crystal");
    let session = SandboxSession::launch(
        &fixture.source,
        &fixture.descriptor.file_name,
        &SandboxLaunchOptions::default(),
    )
    .await
    .expect("launch 03-tsl-webgpu-crystal");

    let extracted = session
        .extract_raw_scene(&ExtractSceneOptions::default())
        .await
        .expect("extract 03-tsl-webgpu-crystal");
    assert!(extracted.parts.len() >= 5);
    assert!(extracted.materials.iter().any(|m| m.is_node_material));
    assert!(extracted.skeleton.primitive_spines.len() >= 5);
    assert!(
        session.summary.is_web_gpu,
        "03-tsl-webgpu-crystal must execute on WebGPU backend"
    );
    assert!(
        extracted.displacement_stats.displaced_vertex_count > 300,
        "expected WebGPU TSL positionNode displacement > 300 verts, got {}",
        extracted.displacement_stats.displaced_vertex_count
    );
    session.close().await.expect("close crystal session");
}

#[tokio::test]
async fn live_ssrf_guard_blocks_external_fetch() {
    let source = r#"
import * as THREE from "three";
export async function createScene() {
  try {
    await fetch("https://example.com/ssrf-probe");
  } catch {}
  const scene = new THREE.Scene();
  const mesh = new THREE.Mesh(
    new THREE.BoxGeometry(1, 1, 1),
    new THREE.MeshStandardMaterial({ color: 0x33aa77 })
  );
  mesh.name = "ssrf_box";
  scene.add(mesh);
  return scene;
}
"#;
    let session = SandboxSession::launch(source, "ssrf.js", &SandboxLaunchOptions::default())
        .await
        .expect("launch ssrf test scene");

    assert!(
        session
            .blocked_requests
            .iter()
            .any(|r| r.url.starts_with("https://example.com/ssrf-probe")
                && r.reason == "BlockedByClient"),
        "expected SSRF guard to block https://example.com/ssrf-probe, got: {:?}",
        session.blocked_requests
    );
    assert_eq!(session.summary.blocked_requests, session.blocked_requests);
    session.close().await.expect("close ssrf session");
}

#[tokio::test]
async fn live_capture_glb_views_roundtrip() {
    let dir = unique_test_dir("glb-views");
    let glb_path = dir.join("triangle.glb");
    std::fs::write(&glb_path, build_minimal_triangle_glb()).expect("write minimal GLB");

    let out_dir = dir.join("views");
    let opts = CaptureViewsOptions {
        width: 128,
        height: 128,
        ..CaptureViewsOptions::default()
    };
    let captured = capture_glb_views(&glb_path, &out_dir, &opts)
        .await
        .expect("capture_glb_views");

    assert!(captured.asset_bounds.is_finite());
    for pass in CapturePassKind::ALL {
        let files = captured.files_by_pass.get(&pass).expect("pass exists");
        assert_eq!(files.len(), 14);
        assert_valid_png(&files[0], 128, 128);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
