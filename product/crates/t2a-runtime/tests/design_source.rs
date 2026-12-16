use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde_json::json;
use t2a_runtime::design::{author_brief, import_design};

const DRAFT: &str = "const DETAILED = false;";
const DETAIL: &str = "const DETAILED = true;";
const QUAY: &str = r##"import * as THREE from "three";
const SPEC = {"name":"Meridian Quay","bays":4,"enamel":"#126668","bronze":"#d5a052"};
const DETAILED = false;
export function createScene() {
  const scene = new THREE.Scene();
  const pier = new THREE.Group();
  pier.name = "T2A_Assembly";
  scene.add(pier);
  const enamel = new THREE.MeshStandardMaterial({color: SPEC.enamel});
  const bronze = new THREE.MeshStandardMaterial({color: SPEC.bronze, metalness: 0.8});
  for (let i = 0; i < SPEC.bays; i++) {
    const bay = new THREE.Group();
    bay.name = "T2A_Part_Bay_" + i;
    bay.position.x = 2 * i - SPEC.bays + 1;
    pier.add(bay);
    bay.add(new THREE.Mesh(new THREE.BoxGeometry(2, 0.3, 3), enamel));
    const post = new THREE.Mesh(new THREE.CylinderGeometry(0.1, 0.14, 1, DETAILED ? 32 : 8), bronze);
    post.position.set(0, 0.65, 1.2);
    bay.add(post);
    if (DETAILED) {
      const cap = new THREE.Mesh(new THREE.CylinderGeometry(0.16, 0.16, 0.08, 32), enamel);
      cap.position.set(0, 1.19, 1.2);
      bay.add(cap);
    }
  }
  return scene;
}
"##;

fn compact(source: &str) -> String {
    json!({"summary": "Meridian Quay", "source": source}).to_string()
}

#[test]
fn meridian_quay_expands_and_replays_byte_for_byte() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../out/prompt-to-playable/art/meridian.js");
    let original = match fs::read_to_string(path) {
        Ok(source) => source,
        Err(err) if err.kind() == ErrorKind::NotFound => QUAY.to_owned(),
        Err(err) => panic!("Cannot read Meridian Quay: {err}"),
    };
    assert!(original.contains("Meridian Quay"));
    let concept = original.replacen(DETAIL, DRAFT, 1);
    let model = original.replacen(DRAFT, DETAIL, 1);
    let input = compact(&concept);
    let pair = import_design(&input).unwrap();
    assert_eq!(pair.concept, concept);
    assert_eq!(pair.model, model);
    assert_eq!(pair.summary, "Meridian Quay");
    let saved = serde_json::to_string(&pair).unwrap();
    for json in [input, saved.clone()] {
        assert_eq!(
            serde_json::to_string(&import_design(&json).unwrap()).unwrap(),
            saved
        );
    }
}

#[test]
fn only_the_top_level_switch_changes_even_with_earlier_lookalikes() {
    let prefix = format!("const data = {{label: 'Quai é — {DRAFT}'}};\n// {DRAFT}\n");
    let source = format!("{prefix}{QUAY}").replace('\n', "\r\n");
    let pair = import_design(&compact(&source)).unwrap();
    assert_eq!(pair.concept, source);
    assert_eq!(
        pair.model,
        format!("{prefix}{}", QUAY.replace(DRAFT, DETAIL)).replace('\n', "\r\n")
    );
    let mut wrong = pair;
    wrong.model = source.replacen(DRAFT, DETAIL, 1);
    assert!(import_design(&serde_json::to_string(&wrong).unwrap()).is_err());
}

#[test]
fn fake_markers_and_invalid_modules_fail_before_expansion() {
    for marker in [
        format!("const data = {{label: '{DRAFT}'}};"),
        format!("const label = `\n{DRAFT}\n`;"),
        format!("// {DRAFT}"),
        format!("function nested() {{\n{DRAFT}\nreturn DETAILED;\n}}"),
    ] {
        let source = QUAY
            .replace(DRAFT, &marker)
            .replace("DETAILED ?", "true ?")
            .replace("(DETAILED)", "(true)");
        assert!(import_design(&compact(&source)).is_err(), "{marker}");
    }
    for source in [
        QUAY.replace(DRAFT, DETAIL),
        QUAY.replace("createScene()", "createScene( {"),
        QUAY.replace("return scene;", "return fetch('external');"),
        QUAY.replace("DETAILED ?", "true ?")
            .replace("(DETAILED)", "(true)"),
    ] {
        assert!(import_design(&compact(&source)).is_err());
    }
}

#[test]
fn strict_objects_reject_duplicates_unknown_fields_and_conflicting_pairs() {
    let model = QUAY.replace(DRAFT, DETAIL);
    let pair = json!({"summary":"Meridian Quay","concept":QUAY,"model":model}).to_string();
    let single = compact(QUAY);
    for valid in [&single, &pair] {
        assert!(import_design(valid).is_ok());
        for field in [
            r#""extra":null"#,
            r#""summary":"first""#,
            r#""summ\u0061ry":"again""#,
            r#""source":"""#,
            r#""concept":"""#,
            r#""model":"""#,
        ] {
            let invalid = format!("{{{field},{}", &valid[1..]);
            assert!(import_design(&invalid).is_err(), "{field}");
        }
    }
    let conflict =
        json!({"summary":"Meridian Quay","concept":QUAY,"model":model.replace("32 : 8", "24 : 8")});
    assert!(import_design(&conflict.to_string()).is_err());
    let mixed = json!({"summary":"Meridian Quay","concept":QUAY,"model":model,"source":QUAY});
    assert!(import_design(&mixed.to_string()).is_err());
    assert!(import_design(&json!(["Meridian Quay", QUAY]).to_string()).is_err());
    assert!(import_design(&json!({"source":QUAY,"summary":"  "}).to_string()).is_err());
}

#[test]
fn manual_brief_requests_one_module_and_exportable_parts() {
    let brief = author_brief("An anime courier with a brass satchel").unwrap();
    for term in [
        r#""summary""#,
        r#""source""#,
        DRAFT,
        "T2A_Part_",
        "skinIndex",
        "skinWeight",
        "anime",
        "realistic",
    ] {
        assert!(brief.contains(term), "{term}");
    }
    assert!(!brief.contains(r#""concept""#) && !brief.contains(r#""model""#));
}
