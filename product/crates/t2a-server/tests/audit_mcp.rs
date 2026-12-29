use serde_json::{json, Value};
use std::sync::Arc;
use t2a_runtime::StoredJobRow;
use t2a_server::mcp_protocol::mcp_tool_definitions;
use t2a_server::{
    compute_role_proof, handle_rpc_request, AppState, BridgeCommandRequest, BridgePermission,
    BridgeRole, McpBridge, PairRequest, ServerConfig,
};
use t2a_types::{JobRecord, JobStage, JobStatus, RendererMode};

fn state() -> Arc<AppState> {
    let data_dir = std::env::temp_dir().join(t2a_server::mcp_bridge::generate_uuid_v4());
    Arc::new(
        AppState::from_config(&ServerConfig {
            data_dir,
            enable_blender: false,
            ..Default::default()
        })
        .unwrap(),
    )
}
async fn tool(app: &Arc<AppState>, name: &str, args: Value) -> Value {
    let request=serde_json::from_value(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}})).unwrap();
    handle_rpc_request(app, request)
        .await
        .unwrap()
        .result
        .unwrap()["structuredContent"]
        .clone()
}
const SOURCE: &str =
    "import * as THREE from 'three'; export function createScene(){return new THREE.Scene();}";
const EXPORT: &str = "t2a_translate_export";

#[tokio::test]
async fn source_is_never_replaced() {
    let app = state();
    let source = tool(&app, EXPORT, json!({"sourceCode":SOURCE,"dryRun":true})).await;
    assert!(source["sourceHash"].is_string());
    let prompt = tool(
        &app,
        EXPORT,
        json!({"prompt":"anime character","dryRun":true}),
    )
    .await;
    assert_eq!(prompt["mode"], "flagship");
    for extra in [
        json!({"exportVrm":true,"outDir":"unused"}),
        json!({"prompt":"other"}),
        json!({"spec":{}}),
    ] {
        let mut args = extra;
        args["sourceCode"] = json!(SOURCE);
        args["dryRun"] = json!(true);
        let reply = tool(&app, EXPORT, args).await;
        assert!(reply["error"]
            .as_str()
            .is_some_and(|s| s.contains("sourceCode")));
    }
}

#[tokio::test]
async fn targets_are_checked() {
    let app = state();
    for mut input in [
        json!({"sourceCode":SOURCE,"dryRun":true}),
        json!({"prompt":"anime character","dryRun":true}),
    ] {
        input["targets"] = json!(["canonical-glb"]);
        assert!(tool(&app, EXPORT, input.clone()).await["error"].is_null());
        for bad in [
            json!(["canonical-glb", "unknown"]),
            json!(["unknown"]),
            json!(null),
            json!("unity"),
        ] {
            input["targets"] = bad;
            assert!(tool(&app, EXPORT, input.clone()).await["error"].is_string());
        }
    }
    let mut verify =
        json!({"inputGlb":"missing.glb","refDir":"unused","outDir":"unused","target":"unknown"});
    assert!(
        tool(&app, "t2a_verify_quality", verify.clone()).await["error"]
            .as_str()
            .unwrap()
            .contains("target")
    );
    verify.as_object_mut().unwrap().remove("target");
    assert!(tool(&app, "t2a_verify_quality", verify).await["error"]
        .as_str()
        .unwrap()
        .contains("GLB file not found"));
}

#[tokio::test]
async fn explicit_jobs_and_capture_frames() {
    let app = state();
    let render = "t2a_render_turnaround";
    assert_eq!(
        tool(&app, render, json!({})).await["capturedViews"],
        json!([])
    );
    assert!(tool(&app, render, json!({"jobId":"unknown"})).await["error"].is_string());
    let job = JobRecord {
        job_id: "example".into(),
        source_hash: "a".repeat(64),
        recipe_hash: "b".repeat(64),
        status: JobStatus::Completed,
        stage: JobStage::Completed,
        progress_pct: 100.0,
        options: Default::default(),
        created_at_iso: String::new(),
        updated_at_iso: String::new(),
        completed_at_iso: None,
        asset_ir_uri: None,
        parity_report_uri: None,
        bundle_manifest_uri: None,
        error: None,
    };
    app.jobs
        .store()
        .upsert_job(&StoredJobRow {
            record: job,
            file_name: "test.js".into(),
            asset_name: "test".into(),
            renderer_mode: RendererMode::Webgl2,
            duration_ms: None,
            manifest: None,
            parity_report: None,
        })
        .unwrap();
    let dir = app.jobs.artifact_store().ensure_job_dir("example").unwrap();
    let frame = "qa-work/candidate/lit/view_02.png";
    for name in [
        frame,
        "textures/color.png",
        "canonical/asset.glb",
        "manifest.json",
        "qa-contact-sheet.png",
        "qa-work/ref/lit/view_99.png",
    ] {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, []).unwrap();
    }
    assert_eq!(
        tool(&app, render, json!({"jobId":"example"})).await["capturedViews"],
        json!([frame])
    );
}

#[tokio::test]
async fn explicit_height_adjustment() {
    let app = state();
    for height in [1.3, 2.3] {
        let reply = tool(&app, "t2a_customize_character", json!({"heightM":height})).await;
        assert!(reply["summary"].as_str().unwrap().contains("heightM"));
    }
    let valid = tool(&app, "t2a_customize_character", json!({"heightM":1.65})).await;
    assert!((valid["spec"]["height"].as_f64().unwrap() - 1.65).abs() < 0.0001);
}

#[tokio::test]
async fn seed_bounds() {
    let app = state();
    for name in ["t2a_customize_character", "t2a_generate_material_3d"] {
        for value in [0, u32::MAX] {
            let result = tool(&app, name, json!({"seed":value})).await;
            assert_eq!(result["spec"]["seed"], value);
        }
        for value in [json!(4294967296u64), json!(-1), json!(0.5)] {
            assert!(tool(&app, name, json!({"seed":value})).await["error"].is_string());
        }
        let schema = mcp_tool_definitions()
            .into_iter()
            .find(|d| d.name == name)
            .unwrap()
            .input_schema;
        assert_eq!(schema["properties"]["seed"]["maximum"], u32::MAX);
    }
}

fn pair(bridge: &McpBridge, nonce: &str) -> String {
    let challenge = bridge.start_pairing(BridgePermission::Control);
    let role = BridgeRole::Bridge;
    bridge
        .pair(PairRequest {
            nonce: nonce.into(),
            role,
            proof_hex: compute_role_proof(&challenge.code, role, nonce),
        })
        .unwrap()
        .session_id
}
async fn command(bridge: &McpBridge, sid: &str, action: &str, payload: Value) -> Value {
    bridge
        .execute_command(BridgeCommandRequest {
            session_id: Some(sid.into()),
            action: action.into(),
            payload,
            readonly: None,
        })
        .await
        .unwrap()
        .result
}

#[tokio::test]
async fn session_changes_and_undo() {
    for disconnect in [true, false] {
        let bridge = McpBridge::new();
        let id = pair(&bridge, "first-test");
        command(
            &bridge,
            &id,
            "edit",
            json!({"activeScene":"a.js","extra":{"private":[id]}}),
        )
        .await;
        command(&bridge, &id, "edit", json!({"activeScene":"b.js"})).await;
        if disconnect {
            assert!(!bridge.disconnect().studio_state.to_string().contains(&id));
        }
        let next = pair(&bridge, "next-test");
        assert!(!bridge.status().studio_state.to_string().contains(&id));
        let undo = command(&bridge, &next, "undo", Value::Null).await;
        assert_eq!(undo["studioState"]["activeScene"], "a.js");
        assert!(!undo.to_string().contains(&id));
        assert!(!command(&bridge, &next, "journal", Value::Null)
            .await
            .to_string()
            .contains(&id));
    }
}
