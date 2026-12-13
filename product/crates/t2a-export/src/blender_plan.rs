use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use t2a_types::EngineTarget;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GltfpackPartitionJob {
    pub target: EngineTarget,
    pub output_path: PathBuf,
    pub runs_after_blender: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPartitionPlan {
    pub gltfpack_jobs: Vec<GltfpackPartitionJob>,
    pub blender_targets: Vec<EngineTarget>,
    pub blender_expected_outputs: BTreeMap<EngineTarget, Vec<PathBuf>>,
}

pub fn plan_export_partitions(
    requested_targets: &[EngineTarget],
    presets_root: &Path,
    use_blender: bool,
    use_gltfpack: bool,
) -> ExportPartitionPlan {
    let unique: BTreeSet<EngineTarget> = requested_targets.iter().copied().collect();
    let mut gltfpack_jobs = Vec::new();
    let mut blender_targets = Vec::new();
    let mut blender_expected_outputs: BTreeMap<EngineTarget, Vec<PathBuf>> = BTreeMap::new();

    for target in unique {
        match target {
            EngineTarget::CanonicalGlb => {}
            EngineTarget::Ue5 => {
                let dir = presets_root.join("ue5");
                if use_gltfpack {
                    gltfpack_jobs.push(GltfpackPartitionJob {
                        target,
                        output_path: dir.join("asset_ue5_interchange.glb"),
                        runs_after_blender: false,
                    });
                }
                if use_blender {
                    blender_targets.push(target);
                    blender_expected_outputs.insert(
                        target,
                        vec![dir.join("asset_ue5.fbx"), dir.join("asset_ue5.usd")],
                    );
                }
            }
            EngineTarget::Unity => {
                let dir = presets_root.join("unity");
                if use_gltfpack {
                    gltfpack_jobs.push(GltfpackPartitionJob {
                        target,
                        output_path: dir.join("asset_unity_gltfast.glb"),
                        runs_after_blender: false,
                    });
                }
                if use_blender {
                    blender_targets.push(target);
                    blender_expected_outputs.insert(target, vec![dir.join("asset_unity.fbx")]);
                }
            }
            EngineTarget::Godot => {
                let dir = presets_root.join("godot");
                if use_gltfpack {
                    gltfpack_jobs.push(GltfpackPartitionJob {
                        target,
                        output_path: dir.join("asset_godot.glb"),
                        runs_after_blender: false,
                    });
                } else if use_blender {
                    blender_targets.push(target);
                    blender_expected_outputs.insert(target, vec![dir.join("asset_godot.glb")]);
                }
            }
            EngineTarget::Roblox => {
                let dir = presets_root.join("roblox");
                if use_blender {
                    blender_targets.push(target);
                    blender_expected_outputs.insert(target, vec![dir.join("asset_roblox.glb")]);
                    if use_gltfpack {
                        gltfpack_jobs.push(GltfpackPartitionJob {
                            target,
                            output_path: dir.join("asset_roblox_opt.glb"),
                            runs_after_blender: true,
                        });
                    }
                } else if use_gltfpack {
                    gltfpack_jobs.push(GltfpackPartitionJob {
                        target,
                        output_path: dir.join("asset_roblox.glb"),
                        runs_after_blender: false,
                    });
                }
            }
            EngineTarget::Web => {
                if use_gltfpack {
                    gltfpack_jobs.push(GltfpackPartitionJob {
                        target,
                        output_path: presets_root.join("web").join("asset_web.glb"),
                        runs_after_blender: false,
                    });
                }
            }
            EngineTarget::R3f => {
                if use_gltfpack {
                    gltfpack_jobs.push(GltfpackPartitionJob {
                        target,
                        output_path: presets_root.join("r3f").join("asset_r3f.glb"),
                        runs_after_blender: false,
                    });
                }
            }
            EngineTarget::Usdz => {
                if use_blender {
                    blender_targets.push(target);
                    blender_expected_outputs
                        .insert(target, vec![presets_root.join("usdz").join("asset.usdz")]);
                }
            }
        }
    }

    ExportPartitionPlan {
        gltfpack_jobs,
        blender_targets,
        blender_expected_outputs,
    }
}
