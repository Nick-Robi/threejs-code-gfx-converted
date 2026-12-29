use super::*;
use crate::pipeline::conversion_stage::{retire_character_outputs, ConversionStage};
use crate::pipeline_export::{
    finalize_recipe_manifest_and_zip, prepare_r3f_glb, roblox_studs_flag,
};
use crate::{verify_glb_against_reference, VerifyGlbRequest};
use serde_json::json;
use t2a_export::{build_headless_recipe, RecipeBuildInput};
use t2a_types::{ConversionOptions, EngineTarget, RendererMode, SourceInputKind};

fn scene(name: &str, bin: usize) -> Vec<u8> {
    let root = json!({
        "asset":{"version":"2.0"},"meshes":[{"name":name,"primitives":[{"attributes":{"POSITION":0}}]}],
        "buffers":[{"byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}]
    });
    let mut bytes = serde_json::to_vec(&root).unwrap();
    bytes.resize(bytes.len().next_multiple_of(4), b' ');
    let len = 20 + bytes.len() + if bin == 0 { 0 } else { 8 + bin };
    let mut data = b"glTF".to_vec();
    for n in [2, len as u32, bytes.len() as u32] {
        data.extend(n.to_le_bytes());
    }
    data.extend(b"JSON");
    data.extend(bytes);
    if bin != 0 {
        data.extend((bin as u32).to_le_bytes());
        data.extend(b"BIN\0");
        data.extend(
            [0f32, 0., 0., 1., 0., 0., 0., 1., 0.]
                .into_iter()
                .flat_map(f32::to_le_bytes)
                .take(bin),
        );
    }
    data
}

#[test]
fn incomplete_geometry_is_not_clean() {
    assert_eq!(
        compute_glb_topology_stats(&scene("triangle", 36)).unwrap(),
        (0, 0)
    );
    for len in [0, 24, 32] {
        assert!(compute_glb_topology_stats(&scene("missing", len)).is_err());
    }
}

#[test]
fn r3f_uses_current_scene() {
    let stage = ConversionStage::new(&std::env::temp_dir()).unwrap();
    let base = stage.0.join("canonical.glb");
    let dest = stage.0.join("asset_r3f.glb");
    for name in ["first", "second"] {
        fs::write(&base, scene(name, 36)).unwrap();
        prepare_r3f_glb(&base, &dest, None).unwrap();
        let bytes = fs::read(&dest).unwrap();
        assert_eq!(
            parse_glb_chunks(&bytes).unwrap().0["meshes"][0]["name"],
            name
        );
    }
    fs::write(&base, scene("changed", 36)).unwrap();
    prepare_r3f_glb(&base, &dest, Some(&dest)).unwrap();
    assert_eq!(
        parse_glb_chunks(&fs::read(&dest).unwrap()).unwrap().0["meshes"][0]["name"],
        "second"
    );
}

#[test]
fn blender_scale_is_explicit() {
    assert!(!roblox_studs_flag(1.0).unwrap());
    assert!(roblox_studs_flag(3.5714).unwrap());
    assert!(roblox_studs_flag(1.0 / 0.28).unwrap());
    assert!(roblox_studs_flag(2.0).is_err());
    assert!(roblox_studs_flag(10.0).is_err());
}

fn package(dir: &Path, recipe_enabled: bool) -> ExportBundleManifest {
    let options = ConversionOptions {
        include_headless_recipe: recipe_enabled,
        targets: vec![EngineTarget::CanonicalGlb],
        ..Default::default()
    };
    let recipe = build_headless_recipe(&RecipeBuildInput {
        source_code: "export function createScene() {}".into(),
        entry_file: "scene.js".into(),
        source_kind: SourceInputKind::ThreeJs,
        renderer_mode: RendererMode::Webgl2,
        options: options.clone(),
        created_at_iso: None,
    })
    .unwrap();
    fs::create_dir_all(dir.join("canonical")).unwrap();
    fs::write(dir.join("canonical/asset.glb"), scene("current", 36)).unwrap();
    finalize_recipe_manifest_and_zip(dir, "id", "example", &recipe, &options)
        .unwrap()
        .0
}

#[test]
fn optional_recipe_path() {
    for enabled in [true, false] {
        let dir = ConversionStage::new(&std::env::temp_dir()).unwrap();
        let manifest = package(&dir.0, enabled);
        assert_eq!(
            manifest.headless_recipe,
            if enabled { "recipe.json" } else { "" }
        );
        let parsed: ExportBundleManifest =
            serde_json::from_slice(&fs::read(dir.0.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(parsed, manifest);
        let mut zip =
            zip::ZipArchive::new(fs::File::open(dir.0.join("asset-bundle.zip")).unwrap()).unwrap();
        assert_eq!(zip.by_name("recipe.json").is_ok(), enabled);
        assert_eq!(dir.0.join("recipe.json").exists(), enabled);
    }
}

#[test]
fn current_run_only() {
    let out = ConversionStage::new(&std::env::temp_dir()).unwrap();
    let stage = ConversionStage::new(&out.0).unwrap();
    for rel in [
        "parity-report.json",
        "qa-contact-sheet.png",
        "presets/r3f/asset_r3f.glb",
    ] {
        let path = stage.0.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"first").unwrap();
    }
    let first = package(&stage.0, true);
    assert!(first
        .files
        .iter()
        .any(|f| f.relative_path == "parity-report.json"));
    stage.publish_files(&out.0, true).unwrap();
    fs::write(out.0.join("canonical/user.txt"), b"preserve").unwrap();
    let second = ConversionStage::new(&out.0).unwrap();
    let current = package(&second.0, false);
    second.publish_files(&out.0, true).unwrap();
    assert_eq!(current.files.len(), 1);
    let parsed: ExportBundleManifest =
        serde_json::from_slice(&fs::read(out.0.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(parsed, current);
    let zip =
        zip::ZipArchive::new(fs::File::open(out.0.join("asset-bundle.zip")).unwrap()).unwrap();
    assert_eq!(zip.len(), 2);
    assert_eq!(
        fs::read(out.0.join("canonical/user.txt")).unwrap(),
        b"preserve"
    );
    assert!(!out.0.join("parity-report.json").exists());
    assert!(!out.0.join("recipe.json").exists());
}

#[test]
fn merge_preserves_unowned_output() {
    let out = ConversionStage::new(&std::env::temp_dir()).unwrap();
    for rel in [
        "physics/custom-settings.json",
        "physics/generated.json",
        "physics-packs/old.py",
        "qa-work/user.png",
        "renders/mine.png",
        "renders/frame.png",
        "vrm/character.vrm",
    ] {
        let path = out.0.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"previous").unwrap();
    }
    let mut old = package(&out.0, true);
    for rel in [
        "physics/generated.json",
        "physics-packs/old.py",
        "vrm/character.vrm",
    ] {
        old.files.push(BundleFileEntry {
            relative_path: rel.into(),
            byte_length: 8,
            sha256: sha256_hex(b"previous"),
        });
    }
    fs::write(
        out.0.join("manifest.json"),
        serde_json::to_vec(&old).unwrap(),
    )
    .unwrap();
    fs::write(out.0.join("vrm/character.vrm"), b"edited").unwrap();
    let stage = ConversionStage::new(&out.0).unwrap();
    for rel in ["qa-work", "renders"] {
        fs::create_dir_all(stage.0.join(rel)).unwrap();
        fs::write(stage.0.join(rel).join("frame.png"), b"new").unwrap();
    }
    stage.publish_files(&out.0, false).unwrap();
    retire_character_outputs(&out.0).unwrap();
    for rel in [
        "physics/custom-settings.json",
        "qa-work/user.png",
        "renders/mine.png",
    ] {
        assert_eq!(fs::read(out.0.join(rel)).unwrap(), b"previous");
    }
    assert_eq!(
        fs::read(out.0.join("vrm/character.vrm")).unwrap(),
        b"edited"
    );
    assert_eq!(fs::read(out.0.join("renders/frame.png")).unwrap(), b"new");
    assert!(fs::read_dir(&out.0).unwrap().flatten().any(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .starts_with(".previous-")
            && fs::read(entry.path().join("renders/frame.png"))
                .is_ok_and(|bytes| bytes == b"previous")
    }));
    assert!(!out.0.join("physics/generated.json").exists());
    assert!(!out.0.join("physics-packs").exists());
}

#[test]
fn audit_reference_overlap_before_capture() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let stage = ConversionStage::new(&std::env::temp_dir()).unwrap();
    let out = &stage.0;
    let reference = out.join("candidate");
    fs::create_dir_all(reference.join("lit")).unwrap();
    let sentinel = reference.join("lit/view_00.png");
    fs::write(&sentinel, b"original").unwrap();
    for (ref_dir, out_dir) in [
        (reference.clone(), out.clone()),
        (reference.clone(), reference.join("new")),
        (reference.join("lit"), out.clone()),
    ] {
        let request = VerifyGlbRequest {
            input_glb: sentinel.clone(),
            ref_dir,
            out_dir,
            target: EngineTarget::CanonicalGlb,
            framing_json: None,
            capture_res: None,
        };
        let err = runtime
            .block_on(verify_glb_against_reference(request))
            .unwrap_err();
        assert!(err.to_string().contains("disjoint"), "{err}");
    }
    let separate = VerifyGlbRequest {
        input_glb: sentinel.clone(),
        ref_dir: reference.clone(),
        out_dir: out.join("other"),
        target: EngineTarget::CanonicalGlb,
        framing_json: None,
        capture_res: None,
    };
    let err = runtime
        .block_on(verify_glb_against_reference(separate))
        .unwrap_err();
    assert!(!err.to_string().contains("disjoint"));
    assert!(!reference.join("new").exists());
    assert_eq!(fs::read(sentinel).unwrap(), b"original");
}
