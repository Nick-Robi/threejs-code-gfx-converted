use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use t2a_ir::design::from_source;
use t2a_ir::flagship::{build_from_spec, interpret_flagship};
use t2a_ir::glsl_scan::scan_glsl_snippet;
use t2a_ir::{
    analyze_code_capabilities, discover_fixtures_in, engine_target_profile, load_fixture_by_id,
    transpile_to_browser_esm, TranspileOptions,
};
use t2a_types::{EngineTarget, RendererMode, SourceInputKind, UnbakeableTermKind};

#[test]
fn cts_obeys_the_typescript_classification_for_every_renderer() {
    for (source, kind) in [
        ("const n: number = 1;", SourceInputKind::ThreeTs),
        (
            "import 'three/tsl'; const n: number = 1;",
            SourceInputKind::WebgpuTslTs,
        ),
        (
            "import '@react-three/fiber'; const n: number = 1;",
            SourceInputKind::R3fTsx,
        ),
    ] {
        for name in ["entry.mts", "entry.cts", "entry.CTS"] {
            assert_eq!(
                analyze_code_capabilities(source, name).unwrap().source_kind,
                kind
            );
        }
    }
}

#[test]
fn analysis_and_transpilation_agree_on_mixed_jsx() {
    let opts = TranspileOptions {
        entry_file: "scene.ts".into(),
        ..Default::default()
    };
    let source = "import 'three/tsl'; import 'three'; import 'three/tsl'; export default () => <Instances><meshPhysicalNodeMaterial/></Instances>;";
    let result = transpile_to_browser_esm(source, &opts).unwrap();
    assert_eq!(
        result.analysis,
        analyze_code_capabilities(source, &opts.entry_file).unwrap()
    );
    assert_eq!(result.analysis.renderer_mode, RendererMode::WebgpuTsl);
    assert_eq!(result.analysis.source_kind, SourceInputKind::R3fTsx);
    assert!(result.analysis.needs_canvas_wrap);
    assert_eq!(result.resolved_imports, ["three", "three/tsl"]);
    assert!(result.code.contains("react/jsx-runtime"));
    let profile = engine_target_profile(EngineTarget::R3f);
    assert!(profile.requires_unquantized_positions);
    assert!(profile.gltfpack_args.iter().any(|arg| arg == "-noq"));
    assert!(transpile_to_browser_esm("const = ;", &opts)
        .unwrap_err()
        .to_string()
        .contains("failed to parse scene.ts"));
}

#[test]
fn glsl_comment_boundaries_keep_tokens_and_line_numbers() {
    let scan = scan_glsl_snippet(
        "vec3/*cameraPosition\n*/cameraPosition; vec3/**/viewDir;",
        8,
    );
    assert_eq!(scan.diagnostics.len(), 1);
    assert_eq!(scan.diagnostics[0].line, Some(9));
    assert!(
        scan_glsl_snippet("/*cameraPosition*/ vec3 mycameraPosition;", 1)
            .diagnostics
            .is_empty()
    );
    let one = scan_glsl_snippet("vec3/**/cameraPosition;", 8);
    assert_eq!(one.diagnostics.len(), 1);
    assert_eq!(one.diagnostics[0].kind, UnbakeableTermKind::ViewDependent);
}

#[test]
fn glsl_march_expressions_can_follow_origin_declarations() {
    for (origin, dir) in [("ro", "rd"), ("rayOrigin", "rayDir")] {
        let text = format!("vec3 {origin} = start;\nvec3 p = {origin} + {dir} * t;");
        let scan = scan_glsl_snippet(&text, 30);
        assert_eq!(scan.diagnostics.len(), 1);
        assert_eq!(scan.diagnostics[0].line, Some(31));
        assert_eq!(scan.diagnostics[0].kind, UnbakeableTermKind::RaymarchSdf);
    }
    assert!(scan_glsl_snippet("vec3 ro = start; zero + rd * t;", 1)
        .diagnostics
        .is_empty());
}

fn module(extra: &str) -> Result<(), String> {
    let src = format!("import * as THREE from 'three';\nconst DETAILED = false;\n{extra}\nexport function createScene() {{ return DETAILED ? new THREE.Scene() : new THREE.Group(); }}");
    from_source(src, "Scene".into()).map(|_| ())
}

#[test]
fn only_ordinary_functions_bind_arguments() {
    module("function helper() { return () => arguments[0]; }").unwrap();
    module("const helper = function () { return arguments.length; };").unwrap();
    for extra in [
        "const copy = arguments;",
        "const helper = () => arguments[0];",
        "function f(){return arguments;} const x = arguments;",
    ] {
        assert!(module(extra).unwrap_err().contains("self-contained"));
    }
}

#[test]
fn parse_limits_apply_to_code_and_template_expressions_only() {
    let deep = format!("{}1{}", "(".repeat(65), ")".repeat(65));
    let ops = "!".repeat(257);
    for extra in [
        format!("// {deep}"),
        format!("/* {ops} */"),
        format!("const s = 'a\\'{deep}';"),
        format!("const s = \"{ops}\";"),
        format!("const s = `{deep}`;"),
    ] {
        module(&extra).unwrap();
    }
    for extra in [
        format!("const x = {deep};"),
        format!("const x = {ops}x;"),
        format!("const x = `text ${{{deep}}}`;"),
    ] {
        assert!(module(&extra).unwrap_err().contains("Reduce nesting"));
    }
}

#[test]
fn duplicate_dynamic_ids_use_sorted_paths_for_discovery_and_lookup() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("t2a-selection-{}-{unique}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let id = "box--model";
    let js = dir.join("box--model.js");
    let ts = dir.join("box--model.TS");
    fs::write(&js, "export const x = 1;").unwrap();
    fs::write(&ts, "export const x: number = 2;").unwrap();
    let found = discover_fixtures_in(&dir).unwrap();
    let loaded = load_fixture_by_id(id, &dir).unwrap();
    fs::remove_file(js).unwrap();
    fs::remove_file(&ts).unwrap();
    fs::remove_dir(dir).unwrap();
    assert_eq!(found.as_slice(), std::slice::from_ref(&loaded));
    assert_eq!(loaded.descriptor.title, "Box Model");
    assert_eq!(loaded.file_path, ts);
}

#[test]
fn jacket_negation_cannot_select_a_jacket_top() {
    let jacket = interpret_flagship("character wearing a jacket");
    assert_eq!(jacket.wardrobe.top, "tech_jacket");
    for phrase in [
        "no jacket",
        "without a jacket",
        "without jacket",
        "no tech jacket",
    ] {
        let s = interpret_flagship(&format!("character with {phrase}"));
        assert_eq!(s.wardrobe.outerwear, "none");
        assert_ne!(s.wardrobe.top, "tech_jacket");
    }
    assert_eq!(
        interpret_flagship("character with no jacket and a sweater")
            .wardrobe
            .top,
        "sweater"
    );
}

#[test]
fn known_presets_require_the_matching_category() {
    let mut s = interpret_flagship("ornate lantern");
    assert!(build_from_spec(&s).is_ok());
    s.category = "vehicle".into();
    assert!(build_from_spec(&s).is_err());
    s.preset = "custom_roadster".into();
    assert!(build_from_spec(&s).is_ok());
    s.category = "prop".into();
    s.preset = "vintage_fighter".into();
    assert!(build_from_spec(&s).is_err());
}

#[test]
fn greenhouse_tint_does_not_change_coachwork() {
    let mut s = interpret_flagship("gt hypercar");
    s.palette.primary = "#152735".into();
    let design = build_from_spec(&s).unwrap();
    let (_, source) = design.model.split_once('\n').unwrap();
    let mut child = Command::new("node")
        .arg("--input-type=module")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(source.as_bytes()).unwrap();
    input
        .write_all(
            br##"
import assert from "node:assert/strict";
class Paint {
  color = { set() {} };
  opacity = 1;
  depthWrite = true;
  clone() { return Object.assign(new Paint(), this); }
}
const cachedFinish = finish;
finish = (c, color, type) => type === "paint" ? cachedFinish(c, color, type) : {};
const materials = new Map();
const c = { T: { MeshPhysicalMaterial: Paint, MeshStandardMaterial: Paint }, materials };
part = () => ({});
loftClosed = () => ({});
const done = Symbol();
put = (_, group, name, geometry, mat) => {
  if (name === "Greenhouse") {
    assert.equal(mat.opacity, .42);
    assert.equal(mat.depthWrite, false);
    throw done;
  }
};
for (const color of ["#152736", SPEC.palette.primary]) {
  const paint = finish(c, color, "paint");
  assert.throws(() => grandTourer({ ...c, paint }), err => err === done);
  assert.equal(paint.opacity, 1);
  assert.equal(paint.depthWrite, true);
}
"##,
        )
        .unwrap();
    drop(input);
    assert!(child.wait().unwrap().success());
}
