use std::fs;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
use t2a_gpu::{CpuTexture, LoadedGlbScene, LoadedMaterial, LoadedPrimitive, MeshVertex};
use t2a_runtime::EnvironmentProbeReport;
use t2a_studio::app::render_workbench_ui;
use t2a_studio::backend::StudioBackend;
use t2a_studio::channel_ops::{
    compute_material_swatch_rgba, compute_material_swatch_with_emissive, count_material_uv_charts,
    derive_semantic_material_name,
};
use t2a_studio::fonts::{
    build_studio_font_definitions, FAMILY_MEDIUM, FAMILY_MONO_MEDIUM, FAMILY_SEMIBOLD,
};
use t2a_studio::hardware_health::compact_gpu_device_name;
use t2a_studio::headless_capture::{
    capture_studio_proof_views, render_state_snapshot_png, HeadlessCaptureConfig,
};
use t2a_studio::right_pane::EXPORT_TARGET_PRESETS;
use t2a_studio::state::{ConsoleDrawerTab, LeftActivityTab, StudioState, WorkbenchTab};
use t2a_studio::syntax::{color_for_token, highlight_code_layout_job, SyntaxTokenKind};
use t2a_studio::theme::{apply_dcc_theme, ThemeGrade};
use t2a_studio::top_bar::{evaluate_hardware_health, HealthLevel};
use t2a_types::{Box3Bounds, EngineTarget, GpuAdapterInfo, GpuBackendKind, HostGpuProbeResult};

fn sample_gpu(backend: GpuBackendKind, is_sw: bool, device: &str) -> GpuAdapterInfo {
    GpuAdapterInfo {
        backend,
        vendor: "TestVendor".to_string(),
        architecture: "arch".to_string(),
        device: device.to_string(),
        description: format!("{device} ({})", if is_sw { "SW" } else { "HW" }),
        renderer_string: device.to_string(),
        is_software_fallback: is_sw,
        max_texture_dimension_2d: 8192,
        max_color_attachments: 8,
    }
}

fn sample_probe(browser_sw: bool, browser_fallback_flag: bool) -> EnvironmentProbeReport {
    EnvironmentProbeReport {
        native_gpu: sample_gpu(GpuBackendKind::Webgpu, false, "RTX 5080"),
        browser_gpu: Some(HostGpuProbeResult {
            adapter: sample_gpu(GpuBackendKind::Webgpu, browser_sw, "SwiftShader"),
            webgpu_available: true,
            webgpu_fallback_adapter: browser_fallback_flag,
            webgl2_available: true,
            webgl2_unmasked_renderer: "ANGLE".to_string(),
            webgl2_max_texture_size: 8192,
            webgl2_max_draw_buffers: 8,
            webgl2_color_buffer_float: true,
        }),
        browser_gpu_error: None,
        chromium_available: true,
        chromium_path: None,
        gltfpack_available: true,
        gltfpack_path: None,
        gltfpack_version: Some("gltfpack 1.3".to_string()),
        blender_available: true,
        blender_path: None,
        blender_version: Some("Blender 5.2.3 LTS".to_string()),
        pure_rust_qa_available: true,
        pure_rust_laplacian_available: true,
        ready_for_local_conversion: true,
        probed_at_iso: "2026-01-01T00:00:00.000Z".to_string(),
    }
}

#[test]
fn bundled_geist_fonts_register_all_required_weights() {
    let defs = build_studio_font_definitions();
    for key in [
        "geist_regular",
        "geist_medium",
        "geist_semibold",
        "geist_mono_regular",
        "geist_mono_medium",
    ] {
        let data = defs.font_data.get(key).expect("font data must be embedded");
        let bytes: &[u8] = data.font.as_ref().as_ref();
        assert!(bytes.len() > 50_000, "font {key} looks truncated");
    }
    assert!(defs.families.contains_key(&egui::FontFamily::Name(FAMILY_MEDIUM.into())));
    assert!(defs.families.contains_key(&egui::FontFamily::Name(FAMILY_SEMIBOLD.into())));
    assert!(defs.families.contains_key(&egui::FontFamily::Name(FAMILY_MONO_MEDIUM.into())));
}

#[test]
fn hardware_health_flags_software_webgpu_as_amber_warning_never_green() {
    let sw_probe = sample_probe(true, false);
    let health = evaluate_hardware_health(Some(&sw_probe), false);
    assert_eq!(health.level, HealthLevel::Warning);
    assert_eq!(health.badge_label, "WebGPU (SW)");
    assert!(health.browser_is_software);

    let fb_probe = sample_probe(false, true);
    let fb_health = evaluate_hardware_health(Some(&fb_probe), false);
    assert_eq!(fb_health.level, HealthLevel::Warning);
    assert_eq!(fb_health.badge_label, "WebGPU (SW)");

    let hw_probe = sample_probe(false, false);
    let hw_health = evaluate_hardware_health(Some(&hw_probe), false);
    assert_eq!(hw_health.level, HealthLevel::Ready);
    assert!(!hw_health.browser_is_software);
}

#[test]
fn semantic_material_names_swatches_and_per_material_uv_charts() {
    assert_eq!(
        derive_semantic_material_name("MeshPhysicalMaterial", &["turret_hull"], 2),
        "turret_hull"
    );
    assert_eq!(
        derive_semantic_material_name(
            "MeshPhysicalNodeMaterial",
            &["kelp_fronds_0", "kelp_fronds_1", "kelp_fronds_2"],
            2
        ),
        "kelp_fronds (3)"
    );
    assert_eq!(
        derive_semantic_material_name(
            "MeshPhysicalNodeMaterial",
            &["manta_body", "manta_tail", "manta_wing_left"],
            8
        ),
        "manta_body +2"
    );
    assert_eq!(
        derive_semantic_material_name("BrushedBronze", &["barrel_left"], 0),
        "BrushedBronze"
    );

    let tex = CpuTexture {
        width: 2,
        height: 1,
        rgba8: vec![200, 100, 50, 255, 180, 120, 70, 255],
    };
    assert_eq!(compute_material_swatch_rgba(Some(&tex), [1.0; 4]), [190, 110, 60, 255]);

    let v = |u: f32, w: f32| MeshVertex {
        position: [0.0; 3],
        normal: [0.0, 1.0, 0.0],
        tangent: [1.0, 0.0, 0.0, 1.0],
        uv: [u, w],
        color: [1.0; 4],
    };
    let scene = LoadedGlbScene {
        primitives: vec![
            LoadedPrimitive {
                vertices: vec![
                    v(0.0, 0.0), v(0.2, 0.0), v(0.1, 0.2),
                    v(0.6, 0.6), v(0.8, 0.6), v(0.7, 0.8),
                ],
                indices: vec![0, 1, 2, 3, 4, 5],
                material_index: 1,
            },
            LoadedPrimitive {
                vertices: vec![v(0.1, 0.1), v(0.3, 0.1), v(0.2, 0.3)],
                indices: vec![0, 1, 2],
                material_index: 2,
            },
        ],
        materials: vec![LoadedMaterial::default(); 3],
        bounds: Box3Bounds { min: [0.0; 3], max: [1.0; 3] },
    };
    assert_eq!(count_material_uv_charts(&scene, 1), 2);
    assert_eq!(count_material_uv_charts(&scene, 2), 1);
    assert_eq!(count_material_uv_charts(&scene, 3), 0);
}

#[test]
fn syntax_palette_eliminates_violet_and_r3f_target_is_exposed() {
    for kind in [
        SyntaxTokenKind::Keyword,
        SyntaxTokenKind::ThreeOrTsl,
        SyntaxTokenKind::StringLit,
        SyntaxTokenKind::NumberLit,
        SyntaxTokenKind::Comment,
        SyntaxTokenKind::Punctuation,
        SyntaxTokenKind::Identifier,
    ] {
        let c = color_for_token(kind);
        let is_violet = c.b() > c.g().saturating_add(40) && c.r() > c.g().saturating_add(20);
        assert!(!is_violet, "syntax token {kind:?} rendered banned violet {c:?}");
    }
    assert!(EXPORT_TARGET_PRESETS.iter().any(|(t, lbl)| *t == EngineTarget::R3f && lbl.contains("R3F")));
}

#[test]
fn headless_capture_supports_hidpi_scale_2x_dimensions() {
    let tmp = std::env::temp_dir().join(format!("t2a-studio-hidpi-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let report = capture_studio_proof_views(&HeadlessCaptureConfig {
        capture_dir: tmp.clone(),
        job_dir: None,
        fixture_id: Some("01-kitbash-turret".to_string()),
        width: 1440,
        height: 900,
        scale: 2.0,
        probe_hardware: false,
    })
    .expect("2x HiDPI capture should succeed");
    assert_eq!((report.width, report.height), (2880, 1800));
    let img = image::open(&report.viewport_png).expect("valid png").to_rgba8();
    assert_eq!(img.dimensions(), (2880, 1800));
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn emissive_swatch_compact_gpu_and_non_coalesced_operator_sections() {
    let dark_base = CpuTexture { width: 1, height: 1, rgba8: vec![8, 12, 18, 255] };
    let cyan_emissive = CpuTexture { width: 1, height: 1, rgba8: vec![80, 180, 255, 255] };
    let sw = compute_material_swatch_with_emissive(Some(&dark_base), Some(&cyan_emissive), [1.0; 4]);
    assert!(sw[2] >= 250 && sw[1] >= 180, "emissive swatch should be cyan, got {sw:?}");

    assert_eq!(compact_gpu_device_name("NVIDIA GeForce RTX 5080"), "RTX 5080");
    assert_eq!(compact_gpu_device_name("AMD Radeon RX 7900 XTX"), "RX 7900 XTX");

    let job = highlight_code_layout_job("const f = (x) => x !== 1;", 12.5, f32::INFINITY);
    assert!(
        !job.sections.iter().any(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0] == "=>"),
        "'=>' must stay split across sections so calt ligatures do not collapse adjacent space"
    );
    assert!(
        !job.sections.iter().any(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0] == "!=="),
        "'!==' must stay split across sections"
    );
}

#[test]
fn popover_click_outside_escape_and_narrow_1080x680_panels_succeed() {
    let ctx = egui::Context::default();
    apply_dcc_theme(&ctx);
    let backend = StudioBackend::new_offline();
    let mut state = StudioState::new(Some("04-shader-stylized-orb"));
    state.env_probe = Some(sample_probe(true, false));
    state.show_hw_popover = true;
    state.hw_popover_anchor = Some(Pos2::new(420.0, 48.0));
    state.hw_trigger_rect = Some(Rect::from_min_size(Pos2::new(420.0, 8.0), Vec2::new(110.0, 28.0)));
    state.status_banner = Some("Read error: synthetic test".to_string());

    let run_frame = |events: Vec<Event>, st: &mut StudioState| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1080.0, 680.0))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| render_workbench_ui(ui, st, &backend));
        out.textures_delta.clear();
    };

    run_frame(vec![], &mut state);
    assert!(state.show_hw_popover, "popover stays open without outside click");

    let outside_click = vec![Event::PointerButton {
        pos: Pos2::new(20.0, 500.0),
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }];
    run_frame(outside_click, &mut state);
    assert!(!state.show_hw_popover, "clicking outside must dismiss hardware popover");

    state.colab_modal.open = true;
    state.active_tab = WorkbenchTab::OutputsRecipe;
    run_frame(vec![], &mut state);
    assert!(state.colab_modal.open);
    let esc = vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }];
    run_frame(esc, &mut state);
    assert!(!state.colab_modal.open, "pressing Escape must close Colab modal");

    state.show_hw_popover = true;
    let png = render_state_snapshot_png(&mut state, 1440, 900, 1.0).expect("snapshot png");
    let img = image::load_from_memory(&png).expect("valid png").to_rgba8();
    assert_eq!(img.dimensions(), (1440, 900));
    if let Ok(dump_dir) = std::env::var("T2A_STUDIO_AUDIT_DUMP_DIR") {
        let dir = std::path::PathBuf::from(dump_dir);
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join("outputs-popover-banner.png"), &png);
        state.show_hw_popover = false;
        state.colab_modal.open = true;
        state.colab_modal.status_is_error = true;
        state.colab_modal.status_msg = Some("Save failed: synthetic permission error".to_string());
        if let Ok(colab_png) = render_state_snapshot_png(&mut state, 1440, 900, 1.0) {
            let _ = fs::write(dir.join("colab-modal.png"), colab_png);
        }
        if let Ok(job_path) = std::env::var("T2A_STUDIO_AUDIT_JOB_DIR") {
            state.colab_modal.open = false;
            state.show_history = true;
            state.left_activity = LeftActivityTab::History;
            state.show_console_drawer = true;
            state.console_tab = ConsoleDrawerTab::Telemetry;
            state.load_fixture("01-kitbash-turret");
            state.load_job_from_dir(std::path::Path::new(&job_path));
            state.active_tab = WorkbenchTab::OutputsRecipe;
            if let Ok(out_png) = render_state_snapshot_png(&mut state, 1440, 900, 1.0) {
                let _ = fs::write(dir.join("outputs-real-job.png"), out_png);
            }
            state.show_history = false;
            state.left_activity = LeftActivityTab::Code;
            state.show_console_drawer = false;
            state.status_banner = None;
            state.active_tab = WorkbenchTab::Viewport3D;
            if let Ok(narrow_png) = render_state_snapshot_png(&mut state, 1080, 680, 1.0) {
                let _ = fs::write(dir.join("narrow-1080x680.png"), narrow_png);
            }
            state.command_palette_open = true;
            state.command_palette_query = "preset".to_string();
            if let Ok(pal_png) = render_state_snapshot_png(&mut state, 1440, 900, 1.0) {
                let _ = fs::write(dir.join("command-palette.png"), pal_png);
            }
            state.command_palette_open = false;
            state.show_settings_modal = true;
            if let Ok(set_png) = render_state_snapshot_png(&mut state, 1440, 900, 1.0) {
                let _ = fs::write(dir.join("settings-modal.png"), set_png);
            }
            state.show_settings_modal = false;
            state.new_script_modal.open = true;
            if let Ok(new_png) = render_state_snapshot_png(&mut state, 1440, 900, 1.0) {
                let _ = fs::write(dir.join("new-script-modal.png"), new_png);
            }
            state.new_script_modal.open = false;
            state.left_activity = LeftActivityTab::Fixtures;
            state.code_dirty = true;
            state.request_load_fixture("07-abyssal-sunken-galleon");
            if let Ok(fix_png) = render_state_snapshot_png(&mut state, 1440, 900, 1.0) {
                let _ = fs::write(dir.join("fixtures-confirm.png"), fix_png);
            }
            state.confirm_prompt = None;
            state.code_dirty = false;
            state.left_activity = LeftActivityTab::Code;
            state.theme_grade = ThemeGrade::Dark;
            if let Ok(dark_png) = render_state_snapshot_png(&mut state, 1440, 900, 1.0) {
                let _ = fs::write(dir.join("dark-viewport.png"), dark_png);
            }
        }
    }
}
