use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use t2a_export::{discover_gltfpack, validate_canonical_glb};
use t2a_ir::load_gold_fixture_source;
use t2a_runtime::{
    run_conversion_pipeline, ArtifactAccessError, ColabBatchScriptRequest, ColabOffloadAdapter,
    LocalArtifactStore, PipelineRunRequest, SqliteJobStore, StoredJobRow,
};
use t2a_types::{
    ArtifactStore, ConversionOptions, EngineTarget, JobErrorDetail, JobEvent, JobRecord,
    JobRecordPatch, JobStage, JobStatus, RendererMode, SsaaFactor, TextureResolution,
};
use tokio::sync::broadcast;
use zip::ZipArchive;

static SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "t2a-runtime-test-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[tokio::test]
async fn e2e_kitbash_turret_all_seven_stages_and_parity_pass() {
    let out_dir = temp_dir("turret-e2e");
    let fixture = load_gold_fixture_source("01-kitbash-turret").expect("load turret fixture");

    // WHY(compat): 512x1 `ConversionOptions` avoids WebGL2 anisotropy=1 mip-blur divergence on turret_hull's repeat(2,2) CanvasTexture.
    let options = ConversionOptions {
        targets: vec![
            EngineTarget::CanonicalGlb,
            EngineTarget::Ue5,
            EngineTarget::Unity,
            EngineTarget::Godot,
            EngineTarget::Roblox,
            EngineTarget::Web,
        ],
        resolution: TextureResolution::Res512,
        ssaa_factor: SsaaFactor::X1,
        bake_ao: false,
        run_parity_qa: true,
        include_headless_recipe: true,
        ..ConversionOptions::default()
    };

    let (tx, mut rx) = broadcast::channel::<JobEvent>(256);
    let collector = tokio::spawn(async move {
        let mut events = Vec::new();
        while let Ok(ev) = rx.recv().await {
            events.push(ev);
        }
        events
    });

    let mut req = PipelineRunRequest::new(
        "test-turret-01",
        fixture.source,
        fixture.descriptor.file_name,
        options,
        out_dir.clone(),
    );
    req.enable_blender = false;

    let result = run_conversion_pipeline(req, Some(tx))
        .await
        .expect("7-stage pipeline must succeed on 01-kitbash-turret");
    let events = collector.await.expect("collect job events");

    assert!(events.len() >= 7, "expected >= 7 stage events, got {}", events.len());
    assert!(events.iter().any(|e| e.stage == JobStage::Analyzing));
    assert!(events.iter().any(|e| e.stage == JobStage::ExecutingSandbox));
    assert!(events.iter().any(|e| e.stage == JobStage::ConditioningClay));
    assert!(events.iter().any(|e| e.stage == JobStage::BakingMaterials));
    assert!(events.iter().any(|e| e.stage == JobStage::AssemblingGlb));
    assert!(events.iter().any(|e| e.stage == JobStage::RunningParityQa));
    assert_eq!(events.last().map(|e| e.status), Some(JobStatus::Completed));

    assert_eq!(result.asset_ir.clay_mesh.dual_uv.uv_attribute_name, "aBakeUv");
    assert_eq!(result.asset_ir.clay_mesh.dual_uv.preserved_source_uv_name, "uv");
    assert!(result.asset_ir.clay_mesh.total_triangles > 100);
    assert!(!result.asset_ir.skeleton.nodes.is_empty());
    assert!(!result.asset_ir.skeleton.primitive_spines.is_empty());

    assert_eq!(result.asset_ir.material_bake.pass_config.jfa_precision, "RGBA32F");
    assert_eq!(result.asset_ir.material_bake.pass_config.tone_mapping, "NoToneMapping");
    assert_eq!(result.asset_ir.material_bake.pass_config.msaa_samples, 0);
    assert!(!result.asset_ir.material_bake.materials.is_empty());
    for mat in &result.asset_ir.material_bake.materials {
        assert!(!mat.channels.is_empty());
        for ch in &mat.channels {
            assert!(out_dir.join(&ch.uri).is_file(), "missing texture {}", ch.uri);
        }
    }

    assert!(result.canonical_glb_path.is_file());
    let glb_bytes = fs::read(&result.canonical_glb_path).expect("read canonical glb");
    let glb_val = validate_canonical_glb(&glb_bytes).expect("validate canonical glb");
    assert!(glb_val.valid, "invalid canonical glb: {:?}", glb_val.issues);
    assert!(glb_val.has_tangents_on_all_primitives);
    assert!(glb_val.has_skeleton_extras);

    assert!(out_dir.join("presets/ue5/ue5_interchange_import.py").is_file());
    assert!(out_dir.join("presets/unity/Three2AssetImportPostprocessor.cs").is_file());
    assert!(out_dir.join("presets/roblox/textures").is_dir());
    if discover_gltfpack(None).is_some() {
        assert!(out_dir.join("presets/godot/asset_godot.glb").is_file());
        assert!(out_dir.join("presets/web/asset_web.glb").is_file());
    }

    let parity = result.parity_report.as_ref().expect("parity report");
    assert_eq!(parity.view_count, 14);
    assert!(parity.passed, "14-view parity failed: {:?}", parity.failed_reasons);
    assert!(parity.aggregate.flip_mean < 0.05, "FLIP {}", parity.aggregate.flip_mean);
    assert!(parity.aggregate.silhouette_iou_min >= 0.99, "IoU {}", parity.aggregate.silhouette_iou_min);
    assert!(
        parity.aggregate.world_normal_error_mean_deg < 2.0,
        "Normal {}",
        parity.aggregate.world_normal_error_mean_deg
    );
    for rel in [
        "qa-contact-sheet.png",
        "parity-report.json",
        "heatmaps/view_00_flip_magma.png",
        "heatmaps/view_13_flip_magma.png",
        "manifest.json",
        "recipe.json",
        "reproduce.ps1",
        "reproduce.sh",
    ] {
        assert!(out_dir.join(rel).is_file(), "missing {rel}");
    }
    assert!(result.zip_path.is_file());

    let mut archive = ZipArchive::new(File::open(&result.zip_path).expect("zip")).expect("parse zip");
    let names: Vec<String> = (0..archive.len())
        .map(|i| archive.by_index(i).expect("entry").name().expect("name").into_owned())
        .collect();
    for req_entry in [
        "canonical/asset.glb",
        "manifest.json",
        "recipe.json",
        "qa-contact-sheet.png",
        "parity-report.json",
    ] {
        assert!(names.iter().any(|n| n == req_entry), "zip missing {req_entry}");
    }
    assert!(!names.iter().any(|n| n.starts_with("qa-work/")), "qa-work/ in zip: {names:?}");

    let _ = fs::remove_dir_all(&out_dir);
}

#[tokio::test]
async fn e2e_procedural_relic_1024_x2_ssaa_parity_pass() {
    let out_dir = temp_dir("relic-1024-x2");
    let fixture = load_gold_fixture_source("02-procedural-relic").expect("load relic fixture");
    let options = ConversionOptions {
        targets: vec![EngineTarget::CanonicalGlb],
        resolution: TextureResolution::Res1024,
        ssaa_factor: SsaaFactor::X2,
        bake_ao: false,
        run_parity_qa: true,
        ..ConversionOptions::default()
    };
    let mut req = PipelineRunRequest::new(
        "test-relic-02",
        fixture.source,
        fixture.descriptor.file_name,
        options,
        out_dir.clone(),
    );
    req.enable_blender = false;
    let res = run_conversion_pipeline(req, None).await.expect("relic 1024x2 pipeline");
    let parity = res.parity_report.as_ref().expect("parity report");
    assert_eq!(res.asset_ir.material_bake.pass_config.ssaa_factor, SsaaFactor::X2);
    assert!(parity.passed, "relic parity failed: {:?}", parity.failed_reasons);
    assert!(parity.aggregate.flip_mean < 0.05);
    assert!(parity.aggregate.silhouette_iou_min >= 0.99);
    assert!(parity.aggregate.world_normal_error_mean_deg < 2.0);
    let _ = fs::remove_dir_all(&out_dir);
}

#[tokio::test]
async fn sqlite_wal_persistence_artifact_security_and_colab_policy() {
    let dir = temp_dir("store-security");
    let db_path = dir.join("jobs.sqlite3");

    let store = SqliteJobStore::open(&db_path).expect("open sqlite wal store");
    assert_eq!(store.journal_mode().expect("journal mode").to_ascii_lowercase(), "wal");

    let now = "2026-12-08T12:00:00.000Z".to_string();
    let row = StoredJobRow {
        record: JobRecord {
            job_id: "job-persist-1".to_string(),
            source_hash: "a".repeat(64),
            recipe_hash: "b".repeat(64),
            status: JobStatus::Queued,
            stage: JobStage::Queued,
            progress_pct: 0.0,
            options: ConversionOptions::default(),
            created_at_iso: now.clone(),
            updated_at_iso: now.clone(),
            completed_at_iso: None,
            asset_ir_uri: None,
            parity_report_uri: None,
            bundle_manifest_uri: None,
            error: None,
        },
        file_name: "demo.js".to_string(),
        asset_name: "demo".to_string(),
        renderer_mode: RendererMode::Webgl2,
        duration_ms: None,
        manifest: None,
        parity_report: None,
    };
    store.upsert_job(&row).expect("upsert job");
    store
        .insert_event(&JobEvent {
            job_id: "job-persist-1".to_string(),
            seq: 1,
            stage: JobStage::Queued,
            status: JobStatus::Queued,
            progress_pct: 0.0,
            message: "queued".to_string(),
            timestamp_iso: now,
            metrics: None,
            artifact_uris: None,
            error: None,
        })
        .expect("insert event");
    store
        .patch_job(
            "job-persist-1",
            &JobRecordPatch {
                status: Some(JobStatus::Failed),
                stage: Some(JobStage::Failed),
                progress_pct: Some(50.0),
                error: Some(JobErrorDetail {
                    code: "TEST_ERR".to_string(),
                    message: "boom".to_string(),
                    stage: JobStage::BakingMaterials,
                    retryable: false,
                    details: None,
                }),
                ..JobRecordPatch::default()
            },
        )
        .expect("patch job");
    drop(store);

    let reopened = SqliteJobStore::open(&db_path).expect("reopen sqlite wal store");
    let loaded = reopened.get_job("job-persist-1").expect("get").expect("exists");
    assert_eq!(loaded.status, JobStatus::Failed);
    assert_eq!(loaded.error.as_ref().map(|e| e.code.as_str()), Some("TEST_ERR"));
    assert_eq!(reopened.get_events("job-persist-1", None).expect("events").len(), 1);
    assert_eq!(reopened.list_summaries(Some(10)).expect("summaries").len(), 1);

    let artifacts = LocalArtifactStore::new(dir.join("artifacts")).expect("artifact store");
    let job_dir = artifacts.ensure_job_dir("job-safe").expect("ensure job dir");
    fs::write(job_dir.join("hello.txt"), b"ok").expect("write safe artifact");
    let resolved = artifacts.resolve_job_artifact("job-safe", "hello.txt").expect("resolve");
    assert_eq!(fs::read(resolved).expect("read artifact"), b"ok");

    for bad in [
        "../outside.txt",
        "sub/../../outside.txt",
        "/etc/passwd",
        r"C:\Windows\win.ini",
        r"sub\..\outside.txt",
        "%2e%2e/outside.txt",
    ] {
        let err = artifacts.resolve_job_artifact("job-safe", bad).expect_err("reject bad");
        assert!(matches!(err, ArtifactAccessError::Forbidden(_)), "expected Forbidden for {bad}");
        assert!(artifacts.resolve_local_path(bad).is_none());
    }
    assert!(matches!(
        artifacts.resolve_job_artifact("../escape", "hello.txt"),
        Err(ArtifactAccessError::Forbidden(_))
    ));

    let secret = dir.join("secret.txt");
    fs::write(&secret, b"top-secret").expect("write outside secret");
    let link_path = job_dir.join("escape_link.txt");
    #[cfg(windows)]
    let link_res = std::os::windows::fs::symlink_file(&secret, &link_path);
    #[cfg(unix)]
    let link_res = std::os::unix::fs::symlink(&secret, &link_path);
    if link_res.is_ok() {
        let err = artifacts.resolve_job_artifact("job-safe", "escape_link.txt").expect_err("symlink");
        assert!(matches!(err, ArtifactAccessError::Forbidden(_)));
    }

    let colab = ColabOffloadAdapter::default();
    let g4_req = ColabBatchScriptRequest {
        gpu: "G4".to_string(),
        fixtures: vec!["01-kitbash-turret".to_string()],
        resolution: Some(TextureResolution::Res2048),
        ssaa_factor: Some(SsaaFactor::X2),
        bake_ao: false,
        timeout_sec: Some(1800),
    };
    let script = colab.generate_batch_script(&g4_req).expect("generate G4 script");
    assert!(script.command.contains("colab-safe-run -Gpu G4"));
    assert!(script.powershell_script.contains("COLAB_PROJECT"));
    assert!(colab.generate_batch_script(&ColabBatchScriptRequest { gpu: "A100".to_string(), ..g4_req }).is_err());

    let _ = fs::remove_dir_all(&dir);
}
