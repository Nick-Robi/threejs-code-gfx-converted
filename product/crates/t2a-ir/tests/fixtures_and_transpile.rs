use std::fs;

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use t2a_ir::{
    analyze_code_capabilities, build_recommended_options, discover_fixtures_in, gold_fixtures,
    load_gold_fixture_source, resolve_fixtures_dir, transpile_to_browser_esm, TranspileOptions,
};
use t2a_types::{
    ClayTopologyMode, EntryCodeShape, PrimitiveSpineKind, RendererMode, SourceInputKind,
    UnbakeableTermKind,
};

fn assert_valid_browser_esm(code: &str, label: &str) {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, code, SourceType::mjs()).parse();
    assert!(
        parsed.diagnostics.is_empty(),
        "{label} emitted invalid browser ESM: {:?}",
        parsed.diagnostics
    );
}

#[test]
fn all_eight_gold_fixtures_load_analyze_and_transpile_cleanly() {
    let dir = resolve_fixtures_dir().expect("resolve product/fixtures");
    let discovered = discover_fixtures_in(&dir).expect("discover fixtures");
    let gold = gold_fixtures();
    assert_eq!(gold.len(), 18, "expected all 18 registered gold + ultra-HD fixtures");
    assert!(discovered.len() >= 18, "expected at least 18 discovered fixtures");

    for desc in gold {
        let loaded = load_gold_fixture_source(&desc.id).expect("load fixture");
        assert_eq!(loaded.descriptor.id, desc.id);
        assert!(loaded.file_path.is_file());

        let analysis = analyze_code_capabilities(&loaded.source, &desc.file_name)
            .expect("analyze fixture");
        assert_eq!(analysis.renderer_mode, desc.expected_renderer_mode, "{}", desc.id);
        assert_eq!(analysis.source_kind, desc.expected_source_kind, "{}", desc.id);
        assert_eq!(analysis.needs_canvas_wrap, desc.expects_canvas_wrap, "{}", desc.id);
        for term in &desc.expected_unbakeable_terms {
            assert!(
                analysis.unbakeable_terms.contains(term),
                "{} missing expected unbakeable term {:?}",
                desc.id,
                term
            );
        }
        if desc.expected_unbakeable_terms.is_empty() {
            assert!(
                analysis.unbakeable_terms.is_empty(),
                "{} had unexpected unbakeable terms {:?}",
                desc.id,
                analysis.unbakeable_terms
            );
        }

        let transpiled = transpile_to_browser_esm(
            &loaded.source,
            &TranspileOptions {
                entry_file: desc.file_name.clone(),
                allow_unpinned_imports: false,
            },
        )
        .expect("transpile fixture");
        assert_valid_browser_esm(&transpiled.code, &desc.id);
        for (rel, extra_src) in &loaded.extra_files {
            let extra_tx = transpile_to_browser_esm(
                extra_src,
                &TranspileOptions {
                    entry_file: rel.clone(),
                    allow_unpinned_imports: false,
                },
            )
            .expect("transpile imported local helper");
            assert_valid_browser_esm(&extra_tx.code, rel);
        }

        if desc.expected_renderer_mode == RendererMode::R3f {
            assert!(
                transpiled.code.contains("react/jsx-runtime"),
                "{} must import react/jsx-runtime after JSX transform",
                desc.id
            );
            assert!(
                !transpiled.code.contains("<mesh") && !transpiled.code.contains("<group"),
                "{} still contains raw JSX tags",
                desc.id
            );
            assert!(
                !transpiled.code.contains("as const") && !transpiled.code.contains(": THREE."),
                "{} still contains TypeScript annotations",
                desc.id
            );
        }
    }
}

#[test]
fn fixture_specific_ast_features_and_entry_shapes_match_spec() {
    let f01 = load_gold_fixture_source("01-kitbash-turret").unwrap();
    let a01 = analyze_code_capabilities(&f01.source, &f01.descriptor.file_name).unwrap();
    assert_eq!(a01.entry_shape, EntryCodeShape::R3fCanvas);
    assert!(a01.features.has_canvas_tag);
    assert!(a01.features.has_clearcoat);
    assert!(a01.features.has_canvas_texture);
    assert!(a01.features.has_texture_transform);
    assert!(a01.features.primitive_spines.contains(&PrimitiveSpineKind::Cylinder));
    assert!(a01.features.primitive_spines.contains(&PrimitiveSpineKind::Lathe));
    assert!(a01.features.primitive_spines.contains(&PrimitiveSpineKind::Extrude));

    let f02 = load_gold_fixture_source("02-procedural-relic").unwrap();
    let a02 = analyze_code_capabilities(&f02.source, &f02.descriptor.file_name).unwrap();
    assert_eq!(a02.entry_shape, EntryCodeShape::Factory);
    assert!(a02.features.has_on_before_compile);
    assert!(a02.features.has_vertex_displacement);

    let f03 = load_gold_fixture_source("03-tsl-webgpu-crystal").unwrap();
    let a03 = analyze_code_capabilities(&f03.source, &f03.descriptor.file_name).unwrap();
    assert_eq!(a03.renderer_mode, RendererMode::WebgpuTsl);
    assert!(a03.features.has_web_gpu_tsl);
    assert!(a03.features.has_vertex_displacement);
    assert!(a03.features.has_physical_material);

    let f04 = load_gold_fixture_source("04-shader-stylized-orb").unwrap();
    let a04 = analyze_code_capabilities(&f04.source, &f04.descriptor.file_name).unwrap();
    assert!(a04.features.has_shader_material);
    assert!(!a04.features.has_texture_transform);
    assert!(a04.unbakeable_terms.contains(&UnbakeableTermKind::ViewDependent));
    assert!(a04.unbakeable_terms.contains(&UnbakeableTermKind::TimeVarying));
    assert!(a04.unbakeable_terms.contains(&UnbakeableTermKind::CustomShaderUnlit));
    let rec04 = build_recommended_options(&a04);
    assert!(!rec04.bake_ao);

    let f05 = load_gold_fixture_source("05-instanced-flora").unwrap();
    let a05 = analyze_code_capabilities(&f05.source, &f05.descriptor.file_name).unwrap();
    assert!(a05.features.has_instanced_mesh);
    assert!(a05.features.has_instance_color);
    assert!(a05.features.has_alpha_test);
    assert!(a05.features.primitive_spines.contains(&PrimitiveSpineKind::Tube));

    let f06 = load_gold_fixture_source("06-bare-r3f-lantern").unwrap();
    let a06 = analyze_code_capabilities(&f06.source, &f06.descriptor.file_name).unwrap();
    assert_eq!(a06.entry_shape, EntryCodeShape::R3fBare);
    assert!(a06.needs_canvas_wrap);
    assert!(a06.features.has_transmission);
    assert!(!a06.features.has_texture_transform);
    let rec06 = build_recommended_options(&a06);
    assert_eq!(rec06.clay_mode, ClayTopologyMode::HardSurface);

    let f07 = load_gold_fixture_source("07-abyssal-sunken-galleon").unwrap();
    let a07 = analyze_code_capabilities(&f07.source, &f07.descriptor.file_name).unwrap();
    assert_eq!(a07.renderer_mode, RendererMode::WebgpuTsl);
    assert_eq!(a07.source_kind, SourceInputKind::WebgpuTslJs);
    assert_eq!(a07.entry_shape, EntryCodeShape::Factory);
    assert!(a07.features.has_web_gpu_tsl);
    assert!(a07.features.has_physical_material);
    assert!(a07.features.has_clearcoat);
    assert!(a07.unbakeable_terms.is_empty());
    assert!(a07.features.primitive_spines.contains(&PrimitiveSpineKind::Tube));
    assert!(a07.features.primitive_spines.contains(&PrimitiveSpineKind::Lathe));
    assert!(a07.features.primitive_spines.contains(&PrimitiveSpineKind::Cylinder));
    assert!(a07.features.primitive_spines.contains(&PrimitiveSpineKind::Cone));

    let f08 = load_gold_fixture_source("08-wasteland-war-interceptor").unwrap();
    let a08 = analyze_code_capabilities(&f08.source, &f08.descriptor.file_name).unwrap();
    assert_eq!(a08.renderer_mode, RendererMode::WebgpuTsl);
    assert_eq!(a08.source_kind, SourceInputKind::WebgpuTslJs);
    assert_eq!(a08.entry_shape, EntryCodeShape::Factory);
    assert!(a08.features.has_web_gpu_tsl);
    assert!(a08.features.has_physical_material);
    assert!(a08.features.has_clearcoat);
    assert!(a08.features.has_instanced_mesh);
    assert!(a08.features.has_instance_color);
    assert!(a08.unbakeable_terms.is_empty());
    assert!(a08.features.primitive_spines.contains(&PrimitiveSpineKind::Tube));
    assert!(a08.features.primitive_spines.contains(&PrimitiveSpineKind::Lathe));
    assert!(a08.features.primitive_spines.contains(&PrimitiveSpineKind::Extrude));
    assert!(a08.features.primitive_spines.contains(&PrimitiveSpineKind::Cylinder));
    assert!(a08.features.primitive_spines.contains(&PrimitiveSpineKind::Cone));

    let f09 = load_gold_fixture_source("09-celestial-armillary-chronometer").unwrap();
    let a09 = analyze_code_capabilities(&f09.source, &f09.descriptor.file_name).unwrap();
    assert_eq!(a09.renderer_mode, RendererMode::WebgpuTsl);
    assert_eq!(a09.source_kind, SourceInputKind::WebgpuTslJs);
    assert_eq!(a09.entry_shape, EntryCodeShape::Factory);
    assert!(a09.features.has_web_gpu_tsl);
    assert!(a09.features.has_physical_material);
    assert!(a09.features.has_vertex_displacement);
    assert!(a09.features.has_instanced_mesh);
    assert!(a09.unbakeable_terms.is_empty());

    let f10 = load_gold_fixture_source("10-karakuri-shogun-mecha-shrine").unwrap();
    assert!(!f10.extra_files.is_empty(), "expected multi-file detail imports on f10");
    let a10 = analyze_code_capabilities(&f10.source, &f10.descriptor.file_name).unwrap();
    assert_eq!(a10.renderer_mode, RendererMode::R3f);
    assert_eq!(a10.source_kind, SourceInputKind::R3fTsx);
    assert_eq!(a10.entry_shape, EntryCodeShape::R3fCanvas);
    assert!(a10.features.has_canvas_tag);
    assert!(a10.features.has_physical_material);
    assert!(a10.features.has_transmission);
    assert!(a10.unbakeable_terms.is_empty());

    let tsl_time_src = r#"
import * as THREE from "three/webgpu";
import { sin, time, positionLocal } from "three/tsl";
export function createScene() {
  const m = new THREE.MeshStandardNodeMaterial();
  m.positionNode = positionLocal.add(sin(time));
  return new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), m);
}
"#;
    let a_tsl = analyze_code_capabilities(tsl_time_src, "anim.js").unwrap();
    assert!(a_tsl.unbakeable_terms.contains(&UnbakeableTermKind::TimeVarying));
}

#[test]
fn sandbox_import_policy_rejects_remote_and_unpinned_imports() {
    let remote = r#"import * as THREE from "https://esm.sh/three"; export default () => THREE;"#;
    let err = transpile_to_browser_esm(remote, &TranspileOptions::default()).unwrap_err();
    assert!(err.to_string().contains("remote URL import blocked"));

    let unpinned = r#"import _ from "lodash"; export default () => _;"#;
    let err2 = transpile_to_browser_esm(unpinned, &TranspileOptions::default()).unwrap_err();
    assert!(err2.to_string().contains("unsupported bare module specifier"));

    let bgu = r#"
import * as THREE from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
export function createScene() {
  const s = new THREE.Scene();
  const g = mergeGeometries([new THREE.BoxGeometry(1, 1, 1)]);
  s.add(new THREE.Mesh(g, new THREE.MeshStandardMaterial()));
  return s;
}
"#;
    let ok = transpile_to_browser_esm(
        bgu,
        &TranspileOptions {
            entry_file: "hero.js".to_string(),
            allow_unpinned_imports: false,
        },
    )
    .expect("BufferGeometryUtils must be allowed");
    assert_valid_browser_esm(&ok.code, "hero.js");
    assert_eq!(ok.entry_shape, EntryCodeShape::Factory);
}

#[test]
fn dynamic_fixture_discovery_supports_wave2_hero_benchmarks() {
    let temp_dir = std::env::temp_dir().join(format!(
        "t2a_ir_dyn_fixtures_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();
    let sample = r#"
import * as THREE from "three/webgpu";
import { sin, positionLocal } from "three/tsl";
export function createScene() {
  const s = new THREE.Scene();
  const m = new THREE.MeshPhysicalNodeMaterial();
  m.positionNode = positionLocal.add(sin(positionLocal.y));
  s.add(new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), m));
  return s;
}
"#;
    fs::write(temp_dir.join("07-abyssal-sunken-galleon.js"), sample).unwrap();
    fs::write(temp_dir.join("09-custom-dynamic-hero.js"), sample).unwrap();
    let found = discover_fixtures_in(&temp_dir).expect("discover dynamic fixture");
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].descriptor.id, "07-abyssal-sunken-galleon");
    assert_eq!(found[0].descriptor.expected_renderer_mode, RendererMode::WebgpuTsl);
    assert_eq!(found[0].descriptor.expected_source_kind, SourceInputKind::WebgpuTslJs);
    assert_eq!(found[1].descriptor.id, "09-custom-dynamic-hero");
    assert_eq!(found[1].descriptor.expected_renderer_mode, RendererMode::WebgpuTsl);
    assert_eq!(found[1].descriptor.expected_source_kind, SourceInputKind::WebgpuTslJs);
    let _ = fs::remove_dir_all(&temp_dir);
}
