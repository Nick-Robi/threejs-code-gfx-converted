use std::fs;
use std::path::PathBuf;
use std::process::{self, Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use t2a_ir::design::Design;

const EXPLORER: &str = "Tall slim teal explorer with a backpack";
const FILES: [&str; 3] = ["concept.js", "model.js", "design.json"];

struct Workspace(PathBuf);

impl Workspace {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("t2a-design-cli-{}-{id}", process::id()));
        fs::create_dir(&dir).expect("create isolated CLI workspace");
        Self(dir)
    }

    fn run(&self, out: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_three2asset"))
            .current_dir(&self.0)
            .env("T2A_CHROME_PATH", self.0.join("missing-chromium"))
            .env("T2A_CODEX_PATH", self.0.join("missing-codex"))
            .env("PATH", self.0.join("empty-path"))
            .args(["design", "--out", out])
            .args(args)
            .output()
            .expect("run three2asset design")
    }

    fn success(&self, out: &str, args: &[&str]) -> String {
        let result = self.run(out, args);
        assert!(result.status.success(), "design failed: {result:?}");
        String::from_utf8(result.stdout).expect("read design output")
    }

    fn reject(&self, out: &str, args: &[&str], code: i32) -> String {
        let result = self.run(out, args);
        assert_eq!(result.status.code(), Some(code), "{args:?} gave {result:?}");
        assert!(!result.stderr.is_empty(), "expected an actionable error");
        assert!(!String::from_utf8_lossy(&result.stdout).contains("three2asset convert"));
        String::from_utf8_lossy(&result.stderr).into_owned()
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).expect("read generated file")
    }

    fn bundle(&self, out: &str) -> [String; 3] {
        let dir = self.0.join(out);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), FILES.len());
        FILES.map(|name| fs::read_to_string(dir.join(name)).expect("read design bundle"))
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove isolated CLI workspace");
    }
}

#[test]
fn deterministic_modules_and_metadata_replay_as_a_design() {
    let ws = Workspace::new();
    let message = ws.success("out/first draft", &["--prompt", EXPLORER]);
    assert!(message.contains("three2asset convert"));
    assert!(message.contains("model.js") && message.contains("first draft-job"));
    assert!(message.contains("--targets canonical-glb,unity,ue5"));
    let original = ws.bundle("out/first draft");
    let design: Design = serde_json::from_str(&original[2]).expect("complete design");
    assert!(!design.summary.trim().is_empty());
    assert_eq!(design.concept, original[0]);
    assert_eq!(design.model, original[1]);
    assert_ne!(design.concept, design.model);
    assert!(design.concept.contains("const DETAILED = false;"));
    assert!(design.model.contains("const DETAILED = true;"));

    ws.success("again", &["--prompt", EXPLORER]);
    assert_eq!(ws.bundle("again"), original);
    ws.success(
        "replayed",
        &["--from-design", "out/first draft/design.json"],
    );
    assert_eq!(ws.bundle("replayed"), original);
}

fn spec(source: &str) -> &str {
    source
        .lines()
        .find_map(|line| line.strip_prefix("const SPEC = ")?.strip_suffix(';'))
        .expect("single-line editable SPEC")
}

#[test]
fn revision_keeps_unedited_choices_and_rejects_source_drift() {
    let ws = Workspace::new();
    ws.success("original", &["--prompt", EXPLORER]);
    let source = ws.read("original/concept.js");
    let mut choices: Value = serde_json::from_str(spec(&source)).unwrap();
    choices["primary"] = json!("#13579b");
    let edited = source.replacen(spec(&source), &choices.to_string(), 1);
    assert_ne!(source, edited);
    fs::write(ws.0.join("edited.js"), &edited).unwrap();
    ws.success("revised", &["--from-concept", "edited.js"]);
    let [concept, model, metadata] = ws.bundle("revised");
    for module in [&concept, &model] {
        assert_eq!(
            serde_json::from_str::<Value>(spec(module)).unwrap(),
            choices
        );
    }
    let revised: Design = serde_json::from_str(&metadata).unwrap();
    assert_eq!(revised.concept, concept);
    assert_eq!(revised.model, model);
    assert_eq!(ws.read("edited.js"), edited);
    assert_eq!(ws.read("original/concept.js"), source);

    let drift = format!("{edited}\nexport const unexpected = 1;\n");
    fs::write(ws.0.join("edited.js"), &drift).unwrap();
    ws.reject("drift", &["--from-concept", "edited.js"], 1);
    assert!(!ws.0.join("drift").exists());
    assert_eq!(ws.read("edited.js"), drift);
}

#[test]
fn manual_brief_is_separate_and_never_overwritten() {
    let ws = Workspace::new();
    let message = ws.success("manual", &["--author-brief", "--prompt", EXPLORER]);
    assert!(message.contains("three2asset design --from-design"));
    assert!(!message.contains("three2asset convert"));
    assert_eq!(fs::read_dir(ws.0.join("manual")).unwrap().count(), 1);
    let brief = ws.read("manual/author-brief.txt");
    assert!(brief.contains(EXPLORER));
    assert_eq!(brief, t2a_runtime::design::author_brief(EXPLORER).unwrap());
    ws.reject(
        "manual",
        &["--author-brief", "--prompt", "Blue sports car"],
        1,
    );
    assert_eq!(ws.read("manual/author-brief.txt"), brief);
}

#[test]
fn custom_pair_import_preserves_source_and_rejects_invalid_esm() {
    let ws = Workspace::new();
    let concept = r#"import * as THREE from "three";
const SPEC = {"radius":0.3};
const DETAILED = false;
export function createScene() {
  const scene = new THREE.Scene();
  const group = new THREE.Group();
  group.name = "T2A_Assembly";
  const ring = new THREE.TorusGeometry(SPEC.radius, 0.04, DETAILED ? 12 : 6, 32);
  group.add(new THREE.Mesh(ring, new THREE.MeshStandardMaterial()));
  scene.add(group);
  return scene;
}
"#;
    let design = Design {
        concept: concept.into(),
        model: concept.replace("DETAILED = false", "DETAILED = true"),
        summary: "A machined ring".into(),
    };
    let json = serde_json::to_string(&design).unwrap();
    let path = ws.0.join("manual.json");
    fs::write(&path, &json).unwrap();
    ws.success("ring", &["--from-design", "manual.json"]);
    let [draft, detailed, saved] = ws.bundle("ring");
    assert_eq!(draft, design.concept);
    assert_eq!(detailed, design.model);
    assert_eq!(
        serde_json::from_str::<Design>(&saved).unwrap().summary,
        design.summary
    );
    assert_eq!(ws.read("manual.json"), json);
    for invalid in [
        json.replace("createScene()", "createScene("),
        json.replacen("0.04", "0.08", 1),
    ] {
        assert_ne!(invalid, json);
        fs::write(&path, &invalid).unwrap();
        ws.reject("broken", &["--from-design", "manual.json"], 1);
        assert!(!ws.0.join("broken").exists());
        assert_eq!(ws.read("manual.json"), invalid);
    }
}

#[test]
fn invalid_sources_and_flag_combinations_leave_no_files() {
    let ws = Workspace::new();
    for args in [
        &[][..],
        &["--author-brief"],
        &["--codex"],
        &["--prompt", EXPLORER, "--from-design", "a.json"],
        &["--from-concept", "a.js", "--prompt", EXPLORER],
        &["--from-concept", "a.js", "--from-design", "a.json"],
        &["--from-design", "a.json", "--author-brief"],
        &["--from-concept", "a.js", "--author-brief"],
        &["--author-brief", "--prompt", EXPLORER, "--preview"],
        &["--author-brief", "--prompt", EXPLORER, "--codex"],
        &["--from-concept", "a.js", "--codex"],
        &["--from-design", "a.json", "--codex"],
    ] {
        ws.reject("bad", args, 2);
    }
    for args in [
        &["--prompt", "   "][..],
        &["--prompt", "An unsupported subject"],
        &["--prompt", "   ", "--author-brief"],
        &["--from-concept", "missing.js"],
        &["--from-design", "."],
    ] {
        ws.reject("bad", args, 1);
        assert!(!ws.0.join("bad").exists());
    }
    assert_eq!(fs::read_dir(&ws.0).unwrap().count(), 0);
}

#[test]
fn codex_without_a_provider_never_falls_back_to_local_authoring() {
    let ws = Workspace::new();
    let error = ws.reject("custom", &["--prompt", EXPLORER, "--codex"], 1);
    assert!(error.contains("T2A_CODEX_PATH"), "{error}");
    assert!(!ws.0.join("custom").exists());
    ws.success("custom", &["--prompt", EXPLORER]);
    let before = ws.bundle("custom");
    let occupied = ws.reject("custom", &["--prompt", EXPLORER, "--codex"], 1);
    assert!(occupied.contains("--out"), "{occupied}");
    assert_eq!(ws.bundle("custom"), before);
}

#[test]
fn malformed_or_untrusted_design_never_becomes_an_output() {
    let ws = Workspace::new();
    ws.success("valid", &["--prompt", "Blue sports car"]);
    let original = ws.read("valid/design.json");
    let mut extra: Value = serde_json::from_str(&original).unwrap();
    extra["unexpected"] = json!(true);
    let mut external: Design = serde_json::from_str(&original).unwrap();
    for source in [&mut external.concept, &mut external.model] {
        source.insert_str(0, "import './untrusted.js';\n");
    }
    let path = ws.0.join("input.json");
    for invalid in [
        b"{".to_vec(),
        vec![0xff],
        serde_json::to_vec(&extra).unwrap(),
        serde_json::to_vec(&external).unwrap(),
    ] {
        fs::write(&path, &invalid).unwrap();
        ws.reject("rejected", &["--from-design", "input.json"], 1);
        assert!(!ws.0.join("rejected").exists());
        assert_eq!(fs::read(&path).unwrap(), invalid);
    }
    fs::File::create(&path)
        .unwrap()
        .set_len(512 * 1024 + 1)
        .unwrap();
    let error = ws.reject("rejected", &["--from-design", "input.json"], 1);
    assert!(error.contains("512 KiB"), "{error}");
    assert!(!ws.0.join("rejected").exists());
    assert_eq!(ws.read("valid/design.json"), original);
}

#[test]
fn existing_destinations_are_never_reused_even_when_empty() {
    let ws = Workspace::new();
    fs::create_dir(ws.0.join("empty")).unwrap();
    fs::write(ws.0.join("file"), "preserve").unwrap();
    ws.success("asset", &["--prompt", EXPLORER]);
    fs::write(ws.0.join("asset/model.js"), "owner edits").unwrap();
    let before = ws.bundle("asset");
    for out in ["empty", "asset", "file"] {
        let error = ws.reject(out, &["--prompt", "Orange backpack"], 1);
        assert!(error.contains("--out"), "{error}");
    }
    assert_eq!(ws.bundle("asset"), before);
    assert_eq!(fs::read_dir(ws.0.join("empty")).unwrap().count(), 0);
    assert_eq!(ws.read("file"), "preserve");
}

#[test]
fn preview_failure_rolls_back_the_bundle_and_allows_retry() {
    let ws = Workspace::new();
    let error = ws.reject("draft", &["--prompt", EXPLORER, "--preview"], 1);
    assert!(
        error.contains("Chromium") && error.contains("sandbox"),
        "{error}"
    );
    assert_eq!(fs::read_dir(&ws.0).unwrap().count(), 0);
    ws.success("draft", &["--prompt", EXPLORER]);
    ws.bundle("draft");
}
