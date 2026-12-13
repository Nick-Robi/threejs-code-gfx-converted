use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "t2a-cli-test-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).expect("create temp cli dir");
    dir
}

#[test]
fn cli_help_and_emit_colab_batch() {
    let bin = env!("CARGO_BIN_EXE_three2asset");

    let help = Command::new(bin)
        .arg("--help")
        .output()
        .expect("run three2asset --help");
    assert!(help.status.success());
    let stdout = String::from_utf8_lossy(&help.stdout);
    assert!(stdout.contains("convert"));
    assert!(stdout.contains("probe"));
    assert!(stdout.contains("gold-suite"));
    assert!(stdout.contains("serve"));
    assert!(stdout.contains("emit-colab-batch"));

    let out_dir = temp_dir("colab-batch");
    let emit = Command::new(bin)
        .args([
            "emit-colab-batch",
            "--out",
            out_dir.to_str().expect("utf8 path"),
            "--gpu",
            "G4",
            "--fixtures",
            "01-kitbash-turret,07-abyssal-sunken-galleon",
        ])
        .output()
        .expect("run emit-colab-batch");
    assert!(
        emit.status.success(),
        "emit-colab-batch failed: {}",
        String::from_utf8_lossy(&emit.stderr)
    );
    let ps1 = fs::read_to_string(out_dir.join("run_colab_batch.ps1")).expect("read ps1");
    let py = fs::read_to_string(out_dir.join("colab_batch_job.py")).expect("read py");
    assert!(ps1.contains("colab-safe-run -Gpu G4"));
    assert!(ps1.contains("COLAB_PROJECT"));
    assert!(py.contains("three2asset"));

    let blocked = Command::new(bin)
        .args([
            "emit-colab-batch",
            "--out",
            out_dir.to_str().expect("utf8 path"),
            "--gpu",
            "A100",
        ])
        .output()
        .expect("run blocked gpu");
    assert!(!blocked.status.success(), "A100 must be rejected");

    let conflict = Command::new(bin)
        .args(["convert", "in.js", "--out", "out", "--bake-ao", "--no-ao"])
        .output()
        .expect("run conflicting ao flags");
    assert!(!conflict.status.success(), "--bake-ao and --no-ao must conflict");

    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
fn cli_probe_json_succeeds() {
    let bin = env!("CARGO_BIN_EXE_three2asset");
    let out = Command::new(bin)
        .args(["probe", "--json"])
        .output()
        .expect("run three2asset probe --json");
    assert!(
        out.status.success(),
        "probe failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("probe output must be valid JSON");
    assert_eq!(val["pureRustQaAvailable"], true);
    assert_eq!(val["pureRustLaplacianAvailable"], true);
    assert!(val["nativeGpu"]["device"].is_string());
}
