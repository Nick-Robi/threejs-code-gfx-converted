use schemars::schema_for;
use serde_json::{from_value, json, to_value};
use t2a_types::{
    InstanceExpansionStats, ParityComparisonMode, ParityThresholds, SsaaFactor, TextureResolution,
    LOD1_THRESHOLDS,
};

#[test]
fn resolution_schema_matches_wire_choices() {
    let choices = [512, 1024, 2048, 4096, 8192];
    for value in choices {
        assert!(from_value::<TextureResolution>(json!(value)).is_ok());
    }
    assert!(from_value::<TextureResolution>(json!(1234)).is_err());
    assert_eq!(
        to_value(schema_for!(TextureResolution)).unwrap()["enum"],
        json!(choices)
    );
}

#[test]
fn ssaa_schema_matches_wire_choices() {
    let choices = [1, 2, 4];
    for value in choices {
        assert!(from_value::<SsaaFactor>(json!(value)).is_ok());
    }
    assert!(from_value::<SsaaFactor>(json!(3)).is_err());
    assert_eq!(
        to_value(schema_for!(SsaaFactor)).unwrap()["enum"],
        json!(choices)
    );
}

#[test]
fn unpacked_instance_reasons_round_trip() {
    let mut stats = json!({
        "instancedMeshCount": 1, "batchedMeshCount": 0, "expandedInstanceCount": 2,
        "preservedInstancingCount": 0, "reasons": ["unknown"]
    });
    assert!(from_value::<InstanceExpansionStats>(stats.clone()).is_err());
    for reason in ["instance-color", "transfer-requires-unpacked"] {
        stats["reasons"][0] = json!(reason);
        let parsed = from_value::<InstanceExpansionStats>(stats.clone()).unwrap();
        assert_eq!(to_value(parsed).unwrap(), stats);
    }
}

#[test]
fn lod1_only_relaxes_silhouette_and_normals() {
    assert_eq!(
        LOD1_THRESHOLDS,
        ParityThresholds {
            silhouette_iou_min: 0.97,
            world_normal_error_mean_deg_max: 3.0,
            world_normal_error_p95_deg_max: 7.5,
            ..ParityThresholds::for_mode(ParityComparisonMode::SameRenderer)
        }
    );
}
