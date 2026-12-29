use std::process::Command;
use t2a_runtime::{ColabOffloadAdapter, LocalArtifactStore};
use t2a_types::ArtifactStore;

#[tokio::test]
async fn stable_artifact_time() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let store = LocalArtifactStore::new(&dir).unwrap();
    let written = store
        .put("job/a.json", b"{}", "example/json")
        .await
        .unwrap();
    assert_eq!(written.content_type, "example/json");
    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    let head = store.head("job/a.json").await.unwrap().unwrap();
    assert_eq!(head.created_at_iso, written.created_at_iso);
    assert_eq!(head.content_type, "application/json");
    assert_eq!(
        head,
        store.get("job/a.json").await.unwrap().unwrap().metadata
    );
    assert_eq!(vec![head], store.list(None).await.unwrap());
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn artifact_prefix_separator() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let store = LocalArtifactStore::new(&dir).unwrap();
    for key in ["job1/a", "job10/b"] {
        store.put(key, b"x", "text/plain").await.unwrap();
    }
    assert_eq!(store.list(Some("job1")).await.unwrap().len(), 2);
    let dir_files = store.list(Some("job1/")).await.unwrap();
    assert_eq!(dir_files.len(), 1);
    assert_eq!(dir_files[0].key, "job1/a");
    assert!(store.list(Some("/")).await.is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn parse_generated_batch() {
    let req = serde_json::from_value(
        serde_json::json!({"gpu":"cpu","fixtures":["sample"],"bakeAo":true}),
    )
    .unwrap();
    let output = ColabOffloadAdapter::default()
        .generate_batch_script(&req)
        .unwrap();
    let parsed = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args([
            "-IB",
            "-c",
            "import ast,sys; ast.parse(sys.argv[1])",
            &output.python_script,
        ])
        .output()
        .unwrap();
    assert!(
        parsed.status.success(),
        "{}",
        String::from_utf8_lossy(&parsed.stderr)
    );
}
