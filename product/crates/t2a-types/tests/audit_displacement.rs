use schemars::schema_for;
use serde_json::{from_value, json, to_value};
use t2a_types::{DisplacementReadbackMethod, DisplacementReadbackStats};

#[test]
fn displacement_methods_round_trip_in_both_wire_generations() {
    let mut stats = json!({
        "method": "unknown", "displacedMeshCount": 1, "displacedVertexCount": 4,
        "maxDisplacementMeters": 1.0, "readbackMs": 0.5, "sourceFeatures": ["displacementMap"]
    });
    assert!(from_value::<DisplacementReadbackStats>(stats.clone()).is_err());
    let schema = to_value(schema_for!(DisplacementReadbackMethod)).unwrap();
    for tag in [
        "none",
        "webgpu-storage-buffer",
        "webgl2-vertex-id-rt",
        "cpu-displacement-map",
        "webgpu-render-target",
        "mixed",
    ] {
        stats["method"] = json!(tag);
        let result = from_value::<DisplacementReadbackStats>(stats.clone()).unwrap();
        assert_eq!(to_value(result).unwrap(), stats);
        assert!(schema["enum"].as_array().unwrap().contains(&json!(tag)));
    }
}
