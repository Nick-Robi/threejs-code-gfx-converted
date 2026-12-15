use serde_json::{json, Value};
use t2a_ir::design::{draft, revise, validate, Design};
use t2a_ir::{normalize_source_newlines, transpile_to_browser_esm, TranspileOptions};
use t2a_types::{EntryCodeShape, SourceInputKind};

const EXPLORER: &str = "Tall slim teal explorer with a backpack";
const PILOT: &str = "Short broad red pilot with a hat";
const DRAFT: &str = "const DETAILED = false;";
const DETAIL: &str = "const DETAILED = true;";

fn spec_text(module: &str) -> &str {
    let mut lines = module
        .lines()
        .filter_map(|line| line.strip_prefix("const SPEC = "));
    let json = lines.next().unwrap().strip_suffix(';').unwrap();
    assert!(lines.next().is_none());
    json
}

fn spec(module: &str) -> Value {
    serde_json::from_str(spec_text(module)).unwrap()
}

fn edited(module: &str, choices: &Value) -> String {
    module.replacen(spec_text(module), &choices.to_string(), 1)
}

fn assert_equal(left: &Design, right: &Design) {
    assert_eq!(left.summary, right.summary);
    assert!(left.concept == right.concept);
    assert!(left.model == right.model);
}

#[test]
fn local_starters_emit_only_the_selected_builders_as_browser_esm() {
    let builders = [
        include_str!("../src/design/character.js"),
        include_str!("../src/design/wardrobe.js"),
        include_str!("../src/design/vehicle.js"),
        include_str!("../src/design/environment.js"),
    ]
    .map(normalize_source_newlines);
    for (prompt, kind, style, accessory, included) in [
        (EXPLORER, "character", "explorer", "backpack", &[0, 1][..]),
        (PILOT, "character", "pilot", "hat", &[0, 1]),
        ("Orange backpack", "prop", "backpack", "backpack", &[0, 1]),
        ("Blue sports car", "vehicle", "sports", "none", &[2]),
        (
            "Green abandoned industrial workshop",
            "environment",
            "industrial",
            "none",
            &[3],
        ),
        ("Purple hat", "prop", "hat", "hat", &[0, 1]),
        ("Character", "character", "character", "none", &[0, 1]),
    ] {
        let design = draft(prompt).unwrap();
        validate(&design).unwrap();
        assert!(!design.concept.contains(prompt));
        assert_eq!(design.concept.lines().filter(|s| *s == DRAFT).count(), 1);
        assert!(design.concept.replacen(DRAFT, DETAIL, 1) == design.model);
        let data = spec(&design.concept);
        assert_eq!(data.as_object().unwrap().len(), 8);
        assert_eq!(data["kind"], kind);
        assert_eq!(data["style"], style);
        assert_eq!(data["accessory"], accessory);
        assert_eq!(data, spec(&design.model));
        assert!(data["seed"].is_u64());
        assert!(design
            .concept
            .contains("return buildAsset(THREE, SPEC, DETAILED);"));
        assert!(design.concept.contains("T2A_Assembly"));
        for (index, builder) in builders.iter().enumerate() {
            assert_eq!(
                design.concept.contains(builder.trim_end()),
                included.contains(&index)
            );
        }
        for module in [design.concept, design.model] {
            let result = transpile_to_browser_esm(
                &module,
                &TranspileOptions {
                    entry_file: "design.js".into(),
                    allow_unpinned_imports: false,
                },
            )
            .unwrap();
            assert_eq!(result.resolved_imports, ["three"]);
            assert_eq!(result.analysis.source_kind, SourceInputKind::ThreeJs);
            assert_eq!(result.entry_shape, EntryCodeShape::Factory);
        }
    }
}

#[test]
fn character_choices_and_palette_are_independent_and_deterministic() {
    let explorer = draft(EXPLORER).unwrap();
    assert_equal(&explorer, &draft(EXPLORER).unwrap());
    assert_equal(
        &explorer,
        &draft("  TALL, Slim teal EXPLORER with a backpack.").unwrap(),
    );
    let tall = spec(&explorer.concept);
    let short = spec(&draft(PILOT).unwrap().concept);
    assert!(tall["height"].as_f64() > short["height"].as_f64());
    assert_eq!(tall["build"], "slim");
    assert_eq!(short["build"], "broad");
    assert_ne!(tall["primary"], short["primary"]);
    let explicit = draft("185cm explorer in #123ABC with gold accents").unwrap();
    assert_equal(
        &explicit,
        &draft("1.85m #123abc and gold explorer").unwrap(),
    );
    let colors = spec(&explicit.model);
    assert_eq!(colors["primary"], "#123abc");
    assert_eq!(colors["accent"], "#dba442");
    assert_eq!(colors["height"], 1.85);
}

#[test]
fn revision_and_saved_json_keep_every_other_choice() {
    let initial = draft(PILOT).unwrap();
    assert_equal(&initial, &revise(&initial.concept).unwrap());
    let mut data = spec(&initial.concept);
    data["primary"] = json!("#012345");
    let source = edited(&initial.concept, &data);
    let revised = revise(&source.replace('\n', "\r\n")).unwrap();
    assert_eq!(spec(&revised.concept), data);
    assert_eq!(spec(&revised.model), data);
    assert!(revised.summary.contains("#012345"));
    assert_equal(&revised, &revise(&revised.concept).unwrap());
    let mut saved = serde_json::to_value(&revised).unwrap();
    let restored = serde_json::from_value(saved.clone()).unwrap();
    validate(&restored).unwrap();
    assert_equal(&revised, &restored);
    saved["extra"] = json!("not allowed");
    assert!(serde_json::from_value::<Design>(saved).is_err());
}

#[test]
fn reject_unsupported_ambiguous_or_malformed_descriptions() {
    for prompt in [
        "",
        " \t",
        "blue",
        "prop",
        "the carpet",
        "sports",
        "car with a hat",
        "pilot workshop",
        "short tall character",
        "slim broad explorer",
        "explorer pilot",
        "sports character",
        "hat and backpack",
        "tall car",
        "blue dragon explorer",
        "blue red green car",
        "0m explorer",
        "1.8mm character",
        "1e999m pilot",
        "99m pilot",
        "#ff00gg hat",
        "explorer\0",
        "car\u{1b}",
        "pilot\"; throw Error()",
        "backpack const DETAILED = true;",
    ] {
        assert!(draft(prompt).is_err(), "{prompt:?}");
    }
    assert!(draft(&format!("{}car", " ".repeat(2048))).is_err());
    let guide = draft("lunar observatory").unwrap_err();
    for choice in ["explorer", "pilot", "backpack", "car", "workshop"] {
        assert!(guide.contains(choice));
    }
}

#[test]
fn only_one_line_of_json_may_be_revised() {
    let design = draft(EXPLORER).unwrap();
    let source = &design.concept;
    let text = spec_text(source);
    for invalid in [
        design.model.clone(),
        format!("{source}\n"),
        format!("const SPEC = {text};\n{source}"),
        source.replace("T2A_Assembly", "Renamed"),
        source.replace("createScene()", "createScene(broken"),
        source.replace("from \"three\"", "from \"./three\""),
        source.replace(DRAFT, "const DETAILED = 0;"),
        source.replace(text, &format!("{text}; throw Error()")),
        source.replace(text, &text.replacen('{', "{\n", 1)),
        source.replace(text, &text.replacen('{', "{\"seed\":3,", 1)),
        source.replace(text, "[]"),
        source.replace(text, "{}"),
    ] {
        assert!(revise(&invalid).is_err());
    }
}

#[test]
fn local_spec_bounds_apply_to_both_revision_and_import() {
    let original = draft(EXPLORER).unwrap();
    for (key, invalid) in [
        ("kind", json!("other")),
        ("style", json!("sports")),
        ("style", json!("pilot\"; const DETAILED = true;")),
        ("height", json!(-1)),
        ("height", json!(2.31)),
        ("height", json!("1.7")),
        ("height", Value::Null),
        ("seed", json!(-1)),
        ("seed", json!(4294967296_u64)),
        ("seed", json!(1.2)),
        ("build", json!("narrow")),
        ("accessory", json!("car")),
        ("primary", json!("#ffg000")),
        ("accent", json!("#abc")),
        ("extra", json!(true)),
    ] {
        let mut choices = spec(&original.concept);
        choices[key] = invalid;
        let invalid_pair = Design {
            concept: edited(&original.concept, &choices),
            model: edited(&original.model, &choices),
            summary: original.summary.clone(),
        };
        assert!(revise(&invalid_pair.concept).is_err(), "{key}");
        assert!(validate(&invalid_pair).is_err(), "{key}");
    }
    let mut valid = spec(&original.concept);
    valid["height"] = json!(2.3);
    valid["seed"] = json!(u32::MAX);
    let revised = revise(&edited(&original.concept, &valid)).unwrap();
    assert_eq!(spec(&revised.model), valid);
    let car = draft("car").unwrap();
    let mut incompatible = spec(&car.concept);
    incompatible["build"] = json!("broad");
    assert!(revise(&edited(&car.concept, &incompatible)).is_err());
}

fn custom() -> Design {
    let choices = json!({
        "subject": "Observatory λ",
        "label": "const DETAILED = false; \"const SPEC = {};\" \nconst DETAILED = true;",
    });
    let module = |switch| {
        format!(
            r#"import * as THREE from "three";
const SPEC = {choices};
{switch}
export function createScene() {{
  const scene = new THREE.Scene();
  scene.name = SPEC.label;
  const dome = new THREE.SphereGeometry(1, DETAILED ? 64 : 8, 8);
  scene.add(new THREE.Mesh(dome, new THREE.MeshStandardMaterial()));
  return scene;
}}
"#
        )
    };
    Design {
        concept: module(DRAFT),
        model: module(DETAIL),
        summary: "An original observatory".into(),
    }
}

fn change_both(from: &str, to: &str) -> Design {
    let mut design = custom();
    design.concept = design.concept.replace(from, to);
    design.model = design.model.replace(from, to);
    design
}

#[test]
fn custom_modules_validate_without_local_builders_or_executing_code() {
    let mut design = custom();
    validate(&design).unwrap();
    assert!(revise(&design.concept).is_err());
    design.model = design.concept.replacen(DRAFT, DETAIL, 1);
    assert!(validate(&design).is_err());
    let throws = change_both(
        "return scene;",
        "throw new Error('static validation only'); return scene;",
    );
    validate(&throws).unwrap();
    let named = change_both(
        "* as THREE",
        "{ Scene, Mesh, MeshStandardMaterial, SphereGeometry }",
    );
    let named = Design {
        concept: named.concept.replace("THREE.", ""),
        model: named.model.replace("THREE.", ""),
        ..named
    };
    validate(&named).unwrap();
    validate(&change_both("\n", "\r\n")).unwrap();
    let without_starter_fields = change_both("SPEC", "OBSERVATORY");
    validate(&without_starter_fields).unwrap();
}

#[test]
fn syntax_errors_and_fake_factories_fail_even_when_both_modules_match() {
    for invalid in [
        "export function createScene( {",
        "export function createAsset() {",
        "export function* createScene() {",
        "export function createScene(...args) {",
        "function createScene() {",
        "export default function createScene() {",
        "export function createScene() { const duplicate = 1; const duplicate = 2;",
    ] {
        assert!(
            validate(&change_both("export function createScene() {", invalid)).is_err(),
            "{invalid}"
        );
    }
    assert!(validate(&change_both(
        "return scene;",
        "function nested() { return scene; }"
    ))
    .is_err());
    let mut fake_switch = custom();
    for module in [&mut fake_switch.concept, &mut fake_switch.model] {
        *module = module
            .replace("\nconst DETAILED", "\n// const DETAILED")
            .replace("DETAILED ?", "true ?");
    }
    assert!(validate(&fake_switch).is_err());
    for (from, to) in [
        ("DETAILED ?", "true ?"),
        ("return scene;", "DETAILED = true; return scene;"),
        ("const SPEC = ", "const SPEC =\n"),
        ("const SPEC = ", "const SPEC = 0, extra = "),
        ("return scene;", "return missingName;"),
    ] {
        assert!(validate(&change_both(from, to)).is_err(), "{to}");
    }
}

#[test]
fn reject_external_dependencies_and_unpaired_edits() {
    for addition in [
        "import './extra.js';",
        "import * as T from 'three';",
        "export * from 'three';",
        "export { Scene } from 'three';",
        "const other = import('three');",
        "const lazy = path => import(path);",
        "const path = import.meta.url;",
        "const get = require;",
        "const leak = () => fetch('x');",
        "const run = eval;",
    ] {
        let extra = change_both("const SPEC", &format!("{addition}\nconst SPEC"));
        assert!(validate(&extra).is_err(), "{addition}");
    }
    let mut design = custom();
    design.model = design.model.replace("64 : 8", "24 : 8");
    assert!(validate(&design).is_err());
    design.model = design.concept.clone();
    assert!(validate(&design).is_err());
}

#[test]
fn enforce_text_and_module_limits_before_import() {
    let mut design = custom();
    for summary in [String::new(), "  ".into(), "\0".into(), "x".repeat(1025)] {
        design.summary = summary;
        assert!(validate(&design).is_err());
    }
    let padding = " ".repeat(128 * 1024);
    let oversized = change_both("return scene;", &format!("{padding}return scene;"));
    assert!(validate(&oversized).is_err());
    assert!(revise(&oversized.concept).is_err());
    let nested = format!("return {}scene{};", "(".repeat(96), ")".repeat(96));
    assert!(validate(&change_both("return scene;", &nested)).is_err());
}
