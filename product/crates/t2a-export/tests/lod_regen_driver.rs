use std::fs;
use std::path::PathBuf;

use t2a_export::{generate_lod_chain, GltfpackOptions, LodChainRequest};

#[test]
fn regenerate_lod_chain_from_env_source() {
    let (Some(source), Some(out_dir)) = (
        std::env::var_os("T2A_LOD_REGEN_SRC").map(PathBuf::from),
        std::env::var_os("T2A_LOD_REGEN_OUT").map(PathBuf::from),
    ) else {
        return;
    };
    let report = generate_lod_chain(&LodChainRequest {
        source_glb: &source,
        out_dir: &out_dir,
        gltfpack: &GltfpackOptions::default(),
    })
    .expect("regenerate LOD chain");
    let json = serde_json::to_string_pretty(&report).expect("serialize LOD chain report");
    fs::write(out_dir.join("lod-chain-report.json"), &json).expect("write LOD chain report");
    println!("{json}");
}
