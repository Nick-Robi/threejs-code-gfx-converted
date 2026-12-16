use std::fs;
use std::path::PathBuf;

use serde_json::json;
use t2a_ir::design::Design;
use t2a_runtime::design::{author, author_brief, import_design, preview};
use t2a_types::ParityCameraViewKind;
use uuid::Uuid;

const CONCEPT: &str = r#"import * as THREE from "three";
const SPEC = {"color":14963057};
const DETAILED = false;
export function createScene() {
    const scene = new THREE.Scene();
    const root = new THREE.Group();
    root.name = "T2A_Assembly";
    const shade = new THREE.Mesh(
        new THREE.CylinderGeometry(0.27, 0.48, 0.72, DETAILED ? 48 : 8),
        new THREE.MeshStandardMaterial({ color: SPEC.color })
    );
    shade.position.y = 0.36;
    root.add(shade);
    scene.add(root);
    return scene;
}
"#;

fn custom(source: &str) -> Design {
    Design {
        concept: source.into(),
        model: source.replacen("const DETAILED = false;", "const DETAILED = true;", 1),
        summary: "Ochre pendant shade".into(),
    }
}

fn encoded(design: &Design) -> String {
    serde_json::to_string(design).unwrap()
}

struct Output(PathBuf);

impl Output {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("t2a-views-{}", Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[tokio::test]
async fn local_drafts_are_reproducible_and_replay_without_a_provider() {
    for prompt in [
        "Tall slim teal explorer with a backpack",
        "Short broad red pilot with a hat",
        "Orange backpack",
        "Blue sports car",
        "Green abandoned industrial workshop",
    ] {
        let pair = author(prompt, false).await.unwrap();
        let saved = encoded(&pair);
        assert_eq!(saved, encoded(&author(prompt, false).await.unwrap()));
        assert_eq!(saved, encoded(&import_design(&saved).unwrap()));
        assert_ne!(pair.concept, pair.model);
    }
    assert!(author("Ochre pendant shade", false).await.is_err());
}

#[test]
fn copyable_brief_accepts_custom_subjects_as_bounded_data() {
    let prompt = "An ochre \"pendant\" shade\n--flag & $value";
    let brief = author_brief(prompt).unwrap();
    assert!(brief.ends_with(&serde_json::to_string(prompt).unwrap()));
    for required in [
        "concept",
        "model",
        "summary",
        "const DETAILED = true;",
        "createScene()",
    ] {
        assert!(brief.contains(required));
    }
    for invalid in ["", " \t\n", "x\u{1b}y", "a\0b", &"é".repeat(1025)] {
        assert!(author_brief(invalid).is_err());
    }
    assert!(author_brief(&"é".repeat(1024)).is_ok());
}

#[test]
fn custom_pair_survives_replay_but_malformed_esm_fails_in_either_module() {
    let original = custom(CONCEPT);
    let saved = encoded(&original);
    assert_eq!(encoded(&import_design(&saved).unwrap()), saved);
    let invalid = CONCEPT.replace("createScene()", "createScene( {");
    for pair in [
        Design {
            concept: invalid.clone(),
            ..original.clone()
        },
        Design {
            model: invalid.clone(),
            ..original.clone()
        },
        custom(&invalid),
        custom(&CONCEPT.replace("createScene()", "buildScene()")),
        custom(&CONCEPT.replace("return scene;", "return missingName;")),
        custom(&CONCEPT.replace("DETAILED = false", "DETAILED = true")),
    ] {
        assert!(import_design(&encoded(&pair)).is_err());
    }
}

#[test]
fn unicode_scene_labels_survive_jsx_lookahead() {
    let label = format!("Label <T {}", "é".repeat(120));
    let source = CONCEPT.replace(
        "root.add(shade);",
        &format!(r#"shade.name = "{label}"; root.add(shade);"#),
    );
    let saved = encoded(&custom(&source));
    assert_eq!(encoded(&import_design(&saved).unwrap()), saved);
}

#[test]
fn imports_and_global_access_are_rejected_before_execution() {
    for extra in [
        "import './other.js';",
        "import 'react';",
        "import 'https://invalid.example/module.js';",
        "const load = (name) => import(name);",
        "const meta = import.meta;",
        "const data = fetch('/private');",
        "const leaked = process.env;",
        "const code = eval('0');",
        "export default createScene;",
    ] {
        let pair = custom(&format!("{extra}\n{CONCEPT}"));
        let error = import_design(&encoded(&pair)).unwrap_err();
        assert!(!error.contains(extra));
    }
    let harmless = custom(&CONCEPT.replace("T2A_Assembly", "Decorative import(name) label"));
    assert!(import_design(&encoded(&harmless)).is_ok());
}

#[test]
fn malformed_envelopes_are_rejected_without_echoing_input() {
    let pair = custom(CONCEPT);
    let mut extra = json!(pair);
    extra["private-diagnostic"] = json!("unrecognized");
    for bad in [
        "{".to_owned(),
        extra.to_string(),
        json!([pair.concept, pair.model, pair.summary]).to_string(),
        json!({"summary":"private-diagnostic"}).to_string(),
        format!("{} trailing", encoded(&pair)),
        encoded(&Design {
            summary: " \t".into(),
            ..pair.clone()
        }),
        encoded(&Design {
            summary: "private-diagnostic\u{1b}".into(),
            ..pair.clone()
        }),
        encoded(&custom(&CONCEPT.replace("Assembly", "Assembly\u{7}"))),
        " ".repeat(512 * 1024) + &encoded(&pair),
    ] {
        assert!(!import_design(&bad)
            .unwrap_err()
            .contains("private-diagnostic"));
    }
}

#[tokio::test]
async fn preview_rejects_bad_sources_and_stale_frames_without_writing() {
    let out = Output::new();
    assert!(preview("export function createScene( {", &out.0)
        .await
        .is_err());
    assert_eq!(fs::read_dir(&out.0).unwrap().count(), 0);
    let path = out.0.join("missing");
    assert!(preview(CONCEPT, &path).await.is_err());
    assert!(!path.exists());
    let stale = out.0.join("old.png");
    fs::write(&stale, b"prior work").unwrap();
    assert!(preview(CONCEPT, &out.0).await.is_err());
    assert_eq!(fs::read(&stale).unwrap(), b"prior work");
    assert_eq!(fs::read_dir(&out.0).unwrap().count(), 1);
}

#[tokio::test]
async fn preview_captures_all_lit_cameras_in_a_real_sandbox() {
    let out = Output::new();
    let pair = import_design(&encoded(&custom(CONCEPT))).unwrap();
    let frames = preview(&pair.concept, &out.0).await.unwrap();
    assert_eq!(fs::read_dir(&out.0).unwrap().count(), 1);
    assert_eq!(frames.len(), ParityCameraViewKind::ALL.len());
    for (frame, view) in frames.iter().zip(ParityCameraViewKind::ALL) {
        assert_eq!(*frame, out.0.join("lit").join(view.file_name()));
        let png = fs::read(frame).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[16..20], &512u32.to_be_bytes());
        assert_eq!(&png[20..24], &512u32.to_be_bytes());
    }
    assert_ne!(fs::read(&frames[0]).unwrap(), fs::read(&frames[4]).unwrap());
}

#[tokio::test]
async fn local_model_and_concept_render_different_silhouettes_or_detail() {
    let pair = author("Tall slim teal explorer with a backpack", false)
        .await
        .unwrap();
    let concept = Output::new();
    let detail = Output::new();
    let draft = preview(&pair.concept, &concept.0).await.unwrap();
    let model = preview(&pair.model, &detail.0).await.unwrap();
    let view = ParityCameraViewKind::Persp045.index();
    assert_ne!(
        fs::read(&draft[view]).unwrap(),
        fs::read(&model[view]).unwrap()
    );
}
