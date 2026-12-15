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
