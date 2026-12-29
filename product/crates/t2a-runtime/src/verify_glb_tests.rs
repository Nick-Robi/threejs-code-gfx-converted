use super::*;
use serde_json::json;

fn write_minimal_glb(path: &Path, min: [f64; 3], max: [f64; 3]) {
    let gltf = json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
        "accessors": [{ "type": "VEC3", "componentType": 5126, "count": 3, "min": min, "max": max }]
    });
    let mut json_bytes = serde_json::to_vec(&gltf).unwrap();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(0x20);
    }
    let total_len = 12 + 8 + json_bytes.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    fs::write(path, out).unwrap();
}

#[test]
fn roblox_stud_scaled_glb_adjusts_meter_framing_bounds() {
    let dir = std::env::temp_dir().join(format!("t2a-verify-glb-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let ref_bounds = Box3Bounds { min: [-1.0, 0.0, -0.5], max: [1.0, 2.0, 0.5] };
    let s = ROBLOX_METERS_TO_STUDS as f32;
    let stud_glb = dir.join("stud.glb");
    write_minimal_glb(
        &stud_glb,
        [-f64::from(s), 0.0, -0.5 * f64::from(s)],
        [f64::from(s), 2.0 * f64::from(s), 0.5 * f64::from(s)],
    );

    let adj = adjust_framing_bounds_for_target(&stud_glb, EngineTarget::Roblox, Some(ref_bounds))
        .expect("adjusted bounds");
    assert!((adj.max[1] - 2.0 * s).abs() < 1e-4);
    assert!((adj.min[0] + s).abs() < 1e-4);

    let web_unchanged = adjust_framing_bounds_for_target(&stud_glb, EngineTarget::Web, Some(ref_bounds))
        .expect("web bounds");
    assert!((web_unchanged.max[1] - 2.0).abs() < 1e-6);

    let bad_glb = dir.join("bad_scale.glb");
    write_minimal_glb(&bad_glb, [-2.0, 0.0, -1.0], [2.0, 4.0, 1.0]);
    let bad_unchanged = adjust_framing_bounds_for_target(&bad_glb, EngineTarget::Roblox, Some(ref_bounds))
        .expect("bad scale kept unadjusted");
    assert!((bad_unchanged.max[1] - 2.0).abs() < 1e-6);

    let _ = fs::remove_dir_all(&dir);
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn write_reference_view(ref_dir: &Path, size: u32) {
    let mut header = b"IHDR".to_vec();
    header.extend(size.to_be_bytes());
    header.extend(size.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    for chunk in [header, b"IDAT".to_vec(), b"IEND".to_vec()] {
        png.extend((chunk.len() as u32 - 4).to_be_bytes());
        png.extend(&chunk);
        png.extend(crc32(&chunk).to_be_bytes());
    }
    fs::create_dir_all(ref_dir.join("lit")).unwrap();
    fs::write(ref_dir.join("lit").join("view_00.png"), png).unwrap();
}

fn verify_error(dir: &Path, capture_res: Option<u32>) -> String {
    let req = VerifyGlbRequest {
        input_glb: dir.join("asset.glb"),
        ref_dir: dir.join("qa-work").join("ref"),
        out_dir: dir.join("out"),
        target: EngineTarget::Web,
        framing_json: None,
        capture_res,
    };
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let err = runtime.block_on(verify_glb_with_profile(req, ParityGateProfile::Lod1)).unwrap_err();
    assert!(!dir.join("out").exists(), "the size check must run before any capture");
    err.to_string()
}

#[test]
fn a_capture_size_that_differs_from_the_reference_is_rejected_before_capturing() {
    let dir = std::env::temp_dir().join(format!("t2a-verify-size-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let ref_dir = dir.join("qa-work").join("ref");
    write_reference_view(&ref_dir, 1024);
    write_minimal_glb(&dir.join("asset.glb"), [-1.0, 0.0, -1.0], [1.0, 2.0, 1.0]);

    let unstated = verify_error(&dir, None);
    assert!(unstated.contains("capture size 512x512") && unstated.contains("1024x1024 reference"), "{unstated}");
    let explicit = verify_error(&dir, Some(2048));
    assert!(explicit.contains("capture size 2048x2048") && explicit.contains("capture at 1024"), "{explicit}");

    let framing = json!({"captureWidth": 512, "captureHeight": 512, "useWebGpu": false, "disableSyntheticAo": true});
    fs::write(dir.join("qa-work").join("qa-framing.json"), framing.to_string()).unwrap();
    let stale = verify_error(&dir, None);
    assert!(stale.contains("capture size 512x512") && stale.contains("1024x1024 reference"), "{stale}");
    write_reference_view(&ref_dir, 512);
    let finer = verify_error(&dir, Some(1024));
    assert!(finer.contains("capture size 1024x1024") && finer.contains("512x512 reference"), "{finer}");

    fs::remove_file(ref_dir.join("lit").join("view_00.png")).unwrap();
    assert!(verify_error(&dir, Some(512)).contains("missing parity pass image"));
    let _ = fs::remove_dir_all(&dir);
}
