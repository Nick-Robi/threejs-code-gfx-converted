use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use t2a_gpu::encode_rgba8_png;
use t2a_studio::channel_ops::{
    evaluate_scorecard_gates, isolate_rgba_channel, pick_richest_material_index, truncate_chars,
    view_passes_all_gates, ChannelIsolation, ChannelKindTab, MaterialTextureSet,
};
use t2a_studio::headless_capture::{capture_studio_proof_views, HeadlessCaptureConfig};
use t2a_studio::state::{StudioState, WorkbenchTab};
use t2a_studio::syntax::{highlight_code_layout_job, tokenize_code_spans, SyntaxTokenKind};
use t2a_types::{
    AnalyticalPrimitiveSpine, Box3Bounds, CurveSkeletonJoint, EngineTarget, ForwardAxis,
    ParityAggregateMetrics, ParityCameraViewKind, ParityComparisonMode, ParityReport,
    ParityThresholds, ParityViewMetrics, PivotNormalization, PrimitiveSpineKind,
    SkeletonExtractionMethod, SkeletonIr, SkeletonNodeIr, SkeletonNodeKind, SpineSamplePoint,
    StudioNodeClass, TransformTrs, UpAxis, SCHEMA_VERSION,
};

fn build_minimal_textured_glb() -> Vec<u8> {
    let positions: [[f32; 3]; 4] = [[-0.8, 0.0, 0.0], [0.8, 0.0, 0.0], [0.8, 1.4, 0.0], [-0.8, 1.4, 0.0]];
    let normals: [[f32; 3]; 4] = [[0.0, 0.0, 1.0]; 4];
    let uvs: [[f32; 2]; 4] = [[0.05, 0.05], [0.95, 0.05], [0.95, 0.95], [0.05, 0.95]];
    let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];
    let mut tex_rgba = vec![0u8; 32 * 32 * 4];
    for y in 0..32usize {
        for x in 0..32usize {
            let i = (y * 32 + x) * 4;
            tex_rgba[i..i + 4].copy_from_slice(&[((x * 8) as u8).saturating_add(40), ((y * 7) as u8).saturating_add(50), 210, 255]);
        }
    }
    let png = encode_rgba8_png(&tex_rgba, 32, 32).expect("encode test png");
    let mut bin = Vec::new();
    let (pos_off, pos_len) = (bin.len(), std::mem::size_of_val(&positions));
    bin.extend_from_slice(bytemuck::cast_slice(&positions));
    let (norm_off, norm_len) = (bin.len(), std::mem::size_of_val(&normals));
    bin.extend_from_slice(bytemuck::cast_slice(&normals));
    let (uv_off, uv_len) = (bin.len(), std::mem::size_of_val(&uvs));
    bin.extend_from_slice(bytemuck::cast_slice(&uvs));
    let (idx_off, idx_len) = (bin.len(), std::mem::size_of_val(&indices));
    bin.extend_from_slice(bytemuck::cast_slice(&indices));
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let (img_off, img_len) = (bin.len(), png.len());
    bin.extend_from_slice(&png);
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let gltf_json = serde_json::json!({
        "asset": { "version": "2.0" }, "scene": 0, "scenes": [{ "nodes": [0] }],
        "nodes": [{ "name": "TestMesh", "mesh": 0 }],
        "meshes": [{ "name": "TestQuad", "primitives": [{ "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 }, "indices": 3, "material": 0 }] }],
        "materials": [{ "name": "HeroHull", "doubleSided": true, "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 }, "metallicFactor": 0.2, "roughnessFactor": 0.45 } }],
        "textures": [{ "source": 0 }], "images": [{ "bufferView": 4, "mimeType": "image/png" }],
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": pos_off, "byteLength": pos_len, "target": 34962 },
            { "buffer": 0, "byteOffset": norm_off, "byteLength": norm_len, "target": 34962 },
            { "buffer": 0, "byteOffset": uv_off, "byteLength": uv_len, "target": 34962 },
            { "buffer": 0, "byteOffset": idx_off, "byteLength": idx_len, "target": 34963 },
            { "buffer": 0, "byteOffset": img_off, "byteLength": img_len }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [-0.8, 0.0, 0.0], "max": [0.8, 1.4, 0.0] },
            { "bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC2" },
            { "bufferView": 3, "componentType": 5123, "count": 6, "type": "SCALAR" }
        ]
    });
    let mut jb = serde_json::to_vec(&gltf_json).expect("serialize gltf");
    while !jb.len().is_multiple_of(4) {
        jb.push(b' ');
    }
    let total = 28 + jb.len() + bin.len();
    let mut glb = Vec::with_capacity(total);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total as u32).to_le_bytes());
    glb.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    glb.extend_from_slice(&jb);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E4942u32.to_le_bytes());
    glb.extend_from_slice(&bin);
    glb
}

fn write_synthetic_job_dir(job_dir: &Path) {
    for sub in ["canonical", "qa-work/ref/lit", "qa-work/candidate/lit", "heatmaps"] {
        fs::create_dir_all(job_dir.join(sub)).expect("mkdir");
    }
    fs::write(job_dir.join("canonical/asset.glb"), build_minimal_textured_glb()).unwrap();
    let bounds = Box3Bounds { min: [-0.8, 0.0, -0.2], max: [0.8, 1.4, 0.2] };
    let id_mat = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    let node = |id: &str, name: &str, parent: Option<&str>, pivot: [f32; 3], kind: SkeletonNodeKind| SkeletonNodeIr {
        id: id.into(), name: name.into(), parent_id: parent.map(Into::into), child_ids: vec![],
        node_kind: kind, local_transform: TransformTrs::default(), world_transform: TransformTrs::default(),
        world_matrix: id_mat, local_bounds: Some(bounds), world_bounds: Some(bounds),
        pivot_origin: pivot, mesh_ids: vec![], primitive_spine_id: None, determinant: 1.0, negative_scale: false,
    };
    let skel = SkeletonIr {
        schema_version: SCHEMA_VERSION.to_string(),
        root_node_id: "root".to_string(),
        extraction_method: SkeletonExtractionMethod::Hybrid,
        pivot_normalization: PivotNormalization {
            original_min_y: 0.0, translation_offset: [0.0; 3], unit_scale: 1.0,
            up_axis: UpAxis::PlusY, forward_axis: ForwardAxis::MinusZ, normalized_bounds: bounds,
        },
        nodes: vec![
            node("root", "Root", None, [0.0, 0.0, 0.0], SkeletonNodeKind::Group),
            node("top", "Mast", Some("root"), [0.0, 1.2, 0.0], SkeletonNodeKind::Mesh),
        ],
        primitive_spines: vec![AnalyticalPrimitiveSpine {
            id: "sp0".into(), kind: PrimitiveSpineKind::Cylinder, source_node_id: "top".into(),
            axis: [0.0, 1.0, 0.0], length: 1.2, closed: false, extrude_depth: None, profile_radii: vec![0.35, 0.25],
            samples: vec![
                SpineSamplePoint { t: 0.0, position: [0.0, 0.1, 0.0], tangent: [0.0, 1.0, 0.0], normal: [1.0, 0.0, 0.0], binormal: [0.0, 0.0, 1.0], radius: 0.35 },
                SpineSamplePoint { t: 1.0, position: [0.0, 1.2, 0.0], tangent: [0.0, 1.0, 0.0], normal: [1.0, 0.0, 0.0], binormal: [0.0, 0.0, 1.0], radius: 0.25 },
            ],
        }],
        curve_skeleton_joints: vec![
            CurveSkeletonJoint { id: "j0".into(), name: "Base".into(), parent_id: None, position: [0.0, 0.2, 0.0], radius: 0.3, source_mesh_ids: vec!["m0".into()], symmetry_pair_id: None },
            CurveSkeletonJoint { id: "j1".into(), name: "Tip".into(), parent_id: Some("j0".into()), position: [0.0, 1.3, 0.0], radius: 0.2, source_mesh_ids: vec!["m0".into()], symmetry_pair_id: None },
        ],
        symmetry_pairs: vec![],
    };
    fs::write(job_dir.join("canonical/skeleton-ir.json"), serde_json::to_string_pretty(&skel).unwrap()).unwrap();
    fs::write(job_dir.join("qa-work/ref/lit/view_07.png"), encode_rgba8_png(&[45, 160, 210, 255].repeat(4096), 64, 64).unwrap()).unwrap();
    fs::write(job_dir.join("qa-work/candidate/lit/view_07.png"), encode_rgba8_png(&[230, 165, 55, 255].repeat(4096), 64, 64).unwrap()).unwrap();
    fs::write(job_dir.join("heatmaps/view_07_flip_magma.png"), encode_rgba8_png(&[220, 40, 120, 255].repeat(4096), 64, 64).unwrap()).unwrap();

    let report = ParityReport {
        schema_version: SCHEMA_VERSION.to_string(), asset_id: "test-asset".into(), target: EngineTarget::CanonicalGlb,
        comparison_mode: ParityComparisonMode::SameRenderer, lighting_profile: "studio-neutral".into(),
        view_count: 14, passed: true,
        aggregate: ParityAggregateMetrics {
            flip_mean: 0.018, flip_max_view: 0.029, silhouette_iou_min: 0.996, silhouette_iou_mean: 0.998,
            albedo_delta_e00_mean: 0.42, albedo_delta_e00_p95: 0.85, ssim_mean: 0.991, ssim_min: 0.985,
            world_normal_error_mean_deg: 0.55, world_normal_error_p95_deg: 1.25,
        },
        thresholds: ParityThresholds::for_mode(ParityComparisonMode::SameRenderer),
        views: vec![ParityViewMetrics {
            view: ParityCameraViewKind::Persp045, flip_mean: 0.018, flip_p95: 0.032, silhouette_iou: 0.997,
            albedo_delta_e00_mean: 0.42, albedo_delta_e00_p95: 0.85, ssim: 0.991,
            world_normal_error_mean_deg: 0.55, world_normal_error_p95_deg: 1.25,
            reference_image_uri: None, candidate_image_uri: None, flip_heatmap_uri: None,
        }],
        failed_reasons: vec![], duration_ms: 420.0, evaluated_at_iso: "2026-01-01T00:00:00.000Z".into(),
    };
    fs::write(job_dir.join("parity-report.json"), serde_json::to_string_pretty(&report).unwrap()).unwrap();
}

#[test]
fn syntax_highlighter_classifies_tsl_js_tokens_losslessly() {
    let code = "import { colorNode } from 'three/tsl';\n// rim\nconst x = 1.5;\nnew THREE.MeshPhysicalNodeMaterial();";
    let spans = tokenize_code_spans(code);
    let reconstructed: String = spans.iter().map(|s| &code[s.start..s.end]).collect();
    assert_eq!(reconstructed, code);
    assert!(spans.iter().any(|s| s.kind == SyntaxTokenKind::Keyword && &code[s.start..s.end] == "import"));
    assert!(spans.iter().any(|s| s.kind == SyntaxTokenKind::ThreeOrTsl && &code[s.start..s.end] == "colorNode"));
    assert!(spans.iter().any(|s| s.kind == SyntaxTokenKind::StringLit));
    assert!(spans.iter().any(|s| s.kind == SyntaxTokenKind::Comment));
    assert!(spans.iter().any(|s| s.kind == SyntaxTokenKind::NumberLit && &code[s.start..s.end] == "1.5"));
    let job = highlight_code_layout_job(code, 11.5, 420.0);
    assert_eq!(job.text, code);
    assert!(!job.sections.is_empty());
}

#[test]
fn studio_state_transitions_and_filter_overrides() {
    let mut state = StudioState::new(Some("04-shader-stylized-orb"));
    assert_eq!(state.fixtures.len(), 10);
    assert!(state.analysis.as_ref().is_some_and(|a| !a.diagnostics.is_empty()));
    state.load_fixture("09-celestial-armillary-chronometer");
    assert!(state.analysis.as_ref().is_some_and(|a| a.features.has_web_gpu_tsl));
    state.set_node_override("floor_01", StudioNodeClass::StudioExcluded, true);
    assert!(state.effective_node_included("floor_01", StudioNodeClass::StudioExcluded));
    assert!(state.options.studio_filter_overrides.is_some());
    state.set_node_override("turret_01", StudioNodeClass::Asset, false);
    assert!(!state.effective_node_included("turret_01", StudioNodeClass::Asset));
    state.active_tab = WorkbenchTab::SkeletonXRay;
    assert!(state.effective_render_params().show_skeleton_xray);
    state.colab_modal.gpu_tier = "L4".to_string();
    state.colab_modal.regenerate_preview();
    assert!(state.colab_modal.preview.as_ref().is_some_and(|p| p.command.contains("-Gpu L4")));
}

#[test]
fn channel_isolation_and_richest_material_selection() {
    let rgba = [200u8, 120, 40, 250, 10, 220, 80, 128];
    let red = isolate_rgba_channel(&rgba, 2, 1, ChannelIsolation::Red);
    let rpx = red.pixels();
    assert_eq!((rpx[0].r(), rpx[0].g(), rpx[0].a()), (200, 200, 255));
    let alpha = isolate_rgba_channel(&rgba, 2, 1, ChannelIsolation::Alpha);
    let apx = alpha.pixels();
    assert_eq!((apx[1].r(), apx[1].a()), (128, 255));
    let t = t2a_gpu::CpuTexture { width: 1, height: 1, rgba8: vec![255; 4] };
    let rich = BTreeMap::from([(ChannelKindTab::BaseColor, t.clone()), (ChannelKindTab::Normal, t.clone()), (ChannelKindTab::Orm, t.clone())]);
    let mats = vec![
        MaterialTextureSet { name: "Sparse".into(), display_name: "Sparse".into(), swatch_rgba: [255; 4], chart_count: 1, glb_material_index: 1, ir: None, channels: BTreeMap::from([(ChannelKindTab::BaseColor, t)]), jfa_dilated: false, triangle_count: 100 },
        MaterialTextureSet { name: "RichPBR".into(), display_name: "RichPBR".into(), swatch_rgba: [255; 4], chart_count: 4, glb_material_index: 2, ir: None, channels: rich, jfa_dilated: true, triangle_count: 500 },
    ];
    assert_eq!(pick_richest_material_index(&mats), 1);
}

#[test]
fn utf8_truncation_and_seven_gate_parity_alignment() {
    assert_eq!(truncate_chars("Intel® Arc™ B580 Graphics", 14), "Intel® Arc™ B5");
    assert_eq!(truncate_chars("Mármol™_Émissif_01", 11), "Mármol™_Émi");
    assert_eq!(truncate_chars("RTX 5080", 14), "RTX 5080");

    let t = ParityThresholds::for_mode(ParityComparisonMode::SameRenderer);
    let mut vm = ParityViewMetrics {
        view: ParityCameraViewKind::OrthoTop, flip_mean: 0.02, flip_p95: 0.04, silhouette_iou: 0.995,
        albedo_delta_e00_mean: 0.8, albedo_delta_e00_p95: 2.1, ssim: 0.985,
        world_normal_error_mean_deg: 1.1, world_normal_error_p95_deg: 3.5,
        reference_image_uri: None, candidate_image_uri: None, flip_heatmap_uri: None,
    };
    assert!(view_passes_all_gates(&vm, &t));
    vm.albedo_delta_e00_p95 = t.albedo_delta_e00_p95_max;
    assert!(!view_passes_all_gates(&vm, &t));
    vm.albedo_delta_e00_p95 = 2.0;
    vm.world_normal_error_p95_deg = t.world_normal_error_p95_deg_max;
    assert!(!view_passes_all_gates(&vm, &t));

    let mut agg = ParityAggregateMetrics {
        flip_mean: 0.03, flip_max_view: 0.04, silhouette_iou_min: 0.94, silhouette_iou_mean: 0.991,
        albedo_delta_e00_mean: 0.55, albedo_delta_e00_p95: 3.73, ssim_mean: 0.99, ssim_min: 0.95,
        world_normal_error_mean_deg: 0.4, world_normal_error_p95_deg: 5.0,
    };
    let g = evaluate_scorecard_gates(&agg, &t);
    assert!(g.flip && g.iou && g.ssim);
    assert!(!g.albedo, "albedo p95 >= 3.0 must fail tile");
    assert!(!g.normal, "normal p95 == 5.0 must fail strict < gate");
    agg.albedo_delta_e00_p95 = 2.9;
    agg.world_normal_error_p95_deg = 4.9;
    let g2 = evaluate_scorecard_gates(&agg, &t);
    assert!(g2.flip && g2.iou && g2.albedo && g2.ssim && g2.normal);
}

#[test]
fn headless_offscreen_egui_wgpu_renders_four_distinct_1440x900_pngs() {
    let tmp = std::env::temp_dir().join(format!("t2a-studio-test-{}", std::process::id()));
    let (job_dir, out_dir) = (tmp.join("job"), tmp.join("captures"));
    let _ = fs::remove_dir_all(&tmp);
    write_synthetic_job_dir(&job_dir);
    let report = capture_studio_proof_views(&HeadlessCaptureConfig {
        capture_dir: out_dir,
        job_dir: Some(job_dir),
        fixture_id: Some("01-kitbash-turret".to_string()),
        width: 1440,
        height: 900,
        scale: 1.0,
        probe_hardware: false,
    })
    .expect("headless offscreen studio capture should succeed");

    let mut frames = Vec::new();
    for path in [&report.viewport_png, &report.skeleton_png, &report.diff_png, &report.uv_png] {
        let img = image::open(path).expect("valid png").to_rgba8();
        assert_eq!(img.dimensions(), (1440, 900));
        let raw = img.into_raw();
        let non_bg = raw.as_chunks::<4>().0.iter().filter(|px| px[0] > 35 || px[1] > 35 || px[2] > 35).count();
        assert!(non_bg > 20_000, "rendered screenshot {} looks blank", path.display());
        frames.push(raw);
    }
    assert_ne!(frames[0], frames[1]);
    assert_ne!(frames[0], frames[2]);
    assert_ne!(frames[2], frames[3]);
    let _ = fs::remove_dir_all(&tmp);
}
