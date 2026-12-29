use t2a_ir::analyze_code_capabilities;
use t2a_types::SourceInputKind;

#[test]
fn jsx_lookahead_handles_multibyte_text_in_scene_labels() {
    for label in [
        "é".repeat(120),
        "塔".repeat(80),
        "🌉".repeat(60),
        "a".repeat(240),
    ] {
        let scene = format!(
            r#"import * as THREE from "three";
export function createScene() {{
    const scene = new THREE.Scene();
    scene.name = "Label <T {label}";
    return scene;
}}"#
        );
        let analysis = analyze_code_capabilities(&scene, "model.js").unwrap();
        assert_eq!(analysis.source_kind, SourceInputKind::ThreeJs);
        assert!(analysis.features.has_factory_export);
    }
}

#[test]
fn jsx_lookahead_still_finds_custom_elements_with_unicode_props() {
    let scene = r#"export default function Harbor() { return <Quay label="北港" />; }"#;
    let analysis = analyze_code_capabilities(scene, "harbor.js").unwrap();
    assert_eq!(analysis.source_kind, SourceInputKind::R3fJsx);
}
