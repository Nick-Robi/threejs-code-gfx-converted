use std::path::PathBuf;
use std::time::Duration;
use egui::{Context, Event, Pos2, RawInput, Rect, Vec2};
use serde_json::{json, Value};
use t2a_gpu::{LightingPreset, ShadingMode};
use t2a_ir::flagship::interpret_flagship;
use t2a_studio::backend::{BgMessage, StudioBackend};
use t2a_studio::creator_pane::{generate, poll, preview_scene};
use t2a_studio::physics_lighting_panel::{export_request, select_lighting};
use t2a_studio::theme::{apply_studio_theme, ThemeGrade};
use t2a_studio::turnaround_mcp_pane::poll_bridge;
use t2a_studio::{apply_flagship_to_workspace, compute_live_animated_vertices, render_workbench_ui,
    CharacterPose, LeftActivityTab, RightInspectorTab, StudioState, WorkbenchTab};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

fn design() -> StudioState {
    let mut state = StudioState::new(None);
    assert!(apply_flagship_to_workspace(&mut state));
    state
}

fn frame(ctx: &Context, state: &mut StudioState, backend: &StudioBackend, size: Vec2, events: Vec<Event>) -> Vec<(String, Rect)> {
    let screen = Rect::from_min_size(Pos2::ZERO, size);
    let input = RawInput { screen_rect: Some(screen), events, ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| render_workbench_ui(ui, state, backend));
    out.textures_delta.clear();
    let mut labels = vec![];
    for shape in out.shapes {
        match shape.shape {
            egui::Shape::Text(t) => {
                let rect = t.visual_bounding_rect();
                if shape.clip_rect.contains(rect.center()) {
                    labels.push((t.galley.text().to_owned(), rect));
                }
            }
            egui::Shape::Callback(cb) => {
                assert!(screen.contains_rect(cb.rect) && cb.rect.width() > 180. && cb.rect.height() > 90., "{:?}", cb.rect);
            }
            _ => (),
        }
    }
    labels
}

#[test]
fn creator_panels_fit_light_dark_narrow_wide() {
    let backend = StudioBackend::new_offline();
    for size in [Vec2::new(780., 600.), Vec2::new(1080., 680.), Vec2::new(1600., 960.)] {
        for grade in [ThemeGrade::Light, ThemeGrade::Dark] {
            let ctx = Context::default();
            apply_studio_theme(&ctx, grade);
            let mut state = design();
            state.theme_grade = grade;
            assert_eq!(state.left_activity, LeftActivityTab::Create);
            for (tab, inspector, show_left, modal, title) in [
                (WorkbenchTab::Viewport3D, RightInspectorTab::Customize, true, false, "Generate & Preview"),
                (WorkbenchTab::Viewport3D, RightInspectorTab::Customize, false, false, "Wardrobe"),
                (WorkbenchTab::Viewport3D, RightInspectorTab::PhysicsLight, false, false, "Shake Test"),
                (WorkbenchTab::Turnaround, RightInspectorTab::Customize, true, false, "8-view turnaround"),
                (WorkbenchTab::Turnaround, RightInspectorTab::PhysicsLight, true, true, "Studio MCP Bridge"),
            ] {
                state.right_inspector = inspector;
                state.active_tab = tab;
                state.show_left_panel = show_left || size.x >= 880.;
                state.creator.mcp_open = modal;
                for _ in 0..2 { frame(&ctx, &mut state, &backend, size, vec![]); }
                let labels = frame(&ctx, &mut state, &backend, size, vec![]);
                assert!(labels.iter().any(|(text, _)| text == title), "{size:?} missing {title}");
                for (label, rect) in labels {
                    assert!(rect.left() >= -1. && rect.right() <= size.x + 1., "{size:?} {label} {rect:?}");
                }
            }
        }
    }
}

fn click(ctx: &Context, state: &mut StudioState, backend: &StudioBackend, label: &str) {
    let size = Vec2::new(1560., 1080.);
    frame(ctx, state, backend, size, vec![]);
    let pos = frame(ctx, state, backend, size, vec![]).into_iter()
        .find(|(name, _)| name == label).unwrap_or_else(|| panic!("Missing {label}")).1.center();
    frame(ctx, state, backend, size, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(ctx, state, backend, size, vec![Event::PointerButton {
            pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
        }]);
    }
}

#[test]
fn clicks_generate_change_shader_lighting_and_play() {
    let ctx = Context::default();
    apply_studio_theme(&ctx, ThemeGrade::Light);
    let mut state = StudioState::new(None);
    let backend = StudioBackend::new_offline();
    for (chip, expected) in [("Mossy Cobblestone 3D", ShadingMode::PomHexTile), ("GT Hypercar", ShadingMode::PbrNeutral),
        ("Shrine Maiden", ShadingMode::MToonCel)] {
        click(&ctx, &mut state, &backend, chip);
        click(&ctx, &mut state, &backend, "Generate & Preview");
        assert_eq!(state.creator.spec, interpret_flagship(chip));
        assert_eq!(state.render_params.shading_mode, expected);
        assert!(state.analysis.is_some(), "{:?}", state.analysis_error);
    }
    click(&ctx, &mut state, &backend, "Motion & light");
    for mood in LightingPreset::ALL {
        click(&ctx, &mut state, &backend, mood.label());
        assert_eq!(state.render_params.lighting_preset, mood);
    }
    for (label, mode) in [("POM / Hex", ShadingMode::PomHexTile), ("MToon Cel", ShadingMode::MToonCel)] {
        click(&ctx, &mut state, &backend, label);
        assert_eq!(state.render_params.shading_mode, mode);
    }
    click(&ctx, &mut state, &backend, "Shake Test");
    assert_eq!(state.creator.pose, CharacterPose::ShakeTest);
    assert!(state.creator.animate_physics);
}

#[test]
fn edits_are_exclusive_and_preserve_manual_source() {
    let mut state = design();
    let w = &mut state.creator.spec.wardrobe;
    w.hair_style = "twin_tails".into();
    w.top = "blazer".into();
    w.outerwear = "cape".into();
    w.bottom = "slacks".into();
    for mood in LightingPreset::ALL {
        select_lighting(&mut state, mood);
        assert!(apply_flagship_to_workspace(&mut state));
        assert_eq!(state.render_params.lighting_preset, mood);
        assert!(state.source_code.contains(&serde_json::to_string(&state.creator.spec).unwrap()));
        assert_eq!(state.entry_file, "anime_vanguard.js");
    }
    let req = export_request(&state, "out".into());
    assert!(req.export_vrm && req.export_physics_packs && req.export_rigged_glb && !req.enable_blender);
    state.creator.export_vrm1 = false;
    assert!(!export_request(&state, "out".into()).export_vrm);
    state.source_code.push_str("\nconst user_edit = 1;");
    assert!(!apply_flagship_to_workspace(&mut state));
    assert!(state.source_code.ends_with("user_edit = 1;"));
}

#[test]
fn preview_geometry_and_secondary_motion_are_finite() {
    let backend = StudioBackend::new_offline();
    for prompt in ["Anime Vanguard Girl", "Cyber Shrine", "GT Hypercar", "Ornate Lantern", "Mossy Cobblestone 3D"] {
        let scene = backend.runtime.block_on(preview_scene(&interpret_flagship(prompt), false)).unwrap();
        assert!(scene.primitives.len() > 1 && scene.bounds.is_finite());
        if prompt != "Anime Vanguard Girl" { continue; }
        assert!(scene.materials.iter().any(|m| m.name.starts_with("Hair/")));
        let positions = |phase| compute_live_animated_vertices(&scene, CharacterPose::ShakeTest, phase, 0.45, 0.3)
            .into_iter().flatten().map(|v| v.position).collect::<Vec<_>>();
        let a = positions(0.4);
        assert!(a.iter().flatten().all(|v| v.is_finite()));
        assert_ne!(a, positions(1.3));
        assert_eq!(a, positions(0.4));
    }
}

fn call(state: &mut StudioState, backend: &StudioBackend, tool: &str, args: Value) -> Value {
    let ctx = Context::default();
    backend.runtime.block_on(async {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", state.creator.mcp_port)).await.unwrap();
        let req = json!({"tool":tool,"arguments":args});
        stream.write_all(format!("{req}\n").as_bytes()).await.unwrap();
        let mut reader = BufReader::new(stream);
        let mut response = String::new();
        for _ in 0..100 {
            poll_bridge(&ctx, state, backend);
            if tokio::time::timeout(Duration::from_millis(5), reader.read_line(&mut response)).await.is_ok() {
                return serde_json::from_str(&response).unwrap();
            }
        }
        panic!("No bridge response");
    })
}

#[test]
fn live_bridge_rejects_replay_and_gates_undo() {
    let mut state = design();
    let backend = StudioBackend::new_offline();
    state.creator.mcp_port = 0;
    state.creator.set_bridge(true, &backend, Context::default());
    let old = state.creator.generate_pairing_code();
    let code = state.creator.generate_pairing_code();
    assert_ne!(old, code);
    assert!(code.starts_with("T2A-") && code.len() == 13);
    let pair = json!({"action":"pair","code":code});
    let session = call(&mut state, &backend, "t2a_studio_pair", pair.clone())["result"]["sessionId"].clone();
    assert!(session.is_string());
    assert!(call(&mut state, &backend, "t2a_studio_pair", pair)["error"].is_string());
    let args = json!({"action":"set_wardrobe","sessionId":session,"readonly":true,"payload":{"top":"hoodie"}});
    let tool = "t2a_studio_command";
    assert_eq!(call(&mut state, &backend, tool, args.clone())["error"], "Inspect only");
    state.creator.mcp_control_allowed = true;
    assert_eq!(call(&mut state, &backend, tool, args)["result"]["ok"], true);
    assert_eq!(state.creator.spec.wardrobe.top, "hoodie");
    call(&mut state, &backend, tool, json!({"action":"undo","sessionId":session}));
    assert_eq!(state.creator.spec.wardrobe.top, "tactical_crop");
    assert_eq!(state.creator.mcp_command_log.last().unwrap().action, "undo");
    state.creator.set_bridge(false, &backend, Context::default());
    assert!(!state.creator.mcp_control_allowed && !state.creator.mcp_enabled);
}

#[test]
fn capture_creator_screens() {
    let Some(path) = std::env::var_os("T2A_STUDIO_CAPTURE_DIR").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&path).unwrap();
    let backend = StudioBackend::new_offline();
    let mut state = design();
    generate(&mut state, &backend);
    let ctx = Context::default();
    for _ in 0..200 {
        backend.runtime.block_on(async { tokio::time::sleep(Duration::from_millis(40)).await; });
        poll(&ctx, &mut state, &backend);
        if state.shared_scene.is_some() { break; }
    }
    assert!(state.shared_scene.is_some(), "{:?}", state.status_banner);
    let sheet = path.join("turnaround_sheet.png");
    t2a_studio::physics_lighting_panel::render_sheet(state.shared_scene.as_ref().unwrap(),
        &state.creator.spec, state.effective_render_params(), &sheet).unwrap();
    state.creator.turnaround_png_path = Some(sheet);
    for name in ["create", "customize", "physics_lighting", "turnaround", "mcp_drawer"] {
        state.show_left_panel = name != "customize";
        state.theme_grade = if name == "create" { ThemeGrade::Light } else { ThemeGrade::Dark };
        state.creator.mcp_open = name == "mcp_drawer";
        state.right_inspector = if name == "physics_lighting" { RightInspectorTab::PhysicsLight } else { RightInspectorTab::Customize };
        state.active_tab = if name == "turnaround" { WorkbenchTab::Turnaround } else { WorkbenchTab::Viewport3D };
        let png = t2a_studio::headless_capture::render_state_snapshot_png(&mut state, 1600, 1100, 1.5).unwrap();
        std::fs::write(path.join(format!("{name}.png")), png).unwrap();
    }
}


#[test]
fn dropdown_swaps_regenerate_the_active_model() {
    let ctx = Context::default();
    apply_studio_theme(&ctx, ThemeGrade::Light);
    let mut state = design();
    let backend = StudioBackend::new_offline();
    for (original, replacement) in [
        ("Layered bob", "Twin tails"), ("Tactical crop", "Blazer"),
        ("Off shoulder jacket", "Cape"), ("Asymmetric pleated skirt", "Slacks"),
    ] {
        let old = state.source_code.clone();
        click(&ctx, &mut state, &backend, original);
        click(&ctx, &mut state, &backend, replacement);
        assert_ne!(old, state.source_code, "Did not install {replacement}");
        assert!(state.analysis_error.is_none());
    }
    let w = &state.creator.spec.wardrobe;
    assert_eq!((&*w.hair_style, &*w.top, &*w.outerwear, &*w.bottom), ("twin_tails", "blazer", "cape", "slacks"));
}

#[test]
fn flagship_export_completed_updates_badges_turnaround_and_banner() {
    let ctx = Context::default();
    apply_studio_theme(&ctx, ThemeGrade::Dark);
    let mut state = design();
    let backend = StudioBackend::new_offline();
    state.is_running_job = true;
    let out_dir = PathBuf::from("out/test_flagship_export");
    let sheet_path = out_dir.join("turnaround/turnaround_sheet.png");
    let report = t2a_runtime::FlagshipRunReport {
        category: "character".into(), preset: "anime_vanguard".into(), art_style: "anime".into(),
        detailed: true, used_blender: false, out_dir: out_dir.clone(),
        spec_path: out_dir.join("spec.json"), concept_path: out_dir.join("concept.js"),
        model_path: out_dir.join("model.js"), canonical_glb_path: out_dir.join("canonical/asset.glb"),
        rigged_glb_path: Some(out_dir.join("canonical/asset.glb")), engine_bundle_paths: Default::default(),
        vrm_path: Some(out_dir.join("vrm/character.vrm")), vrm_valid: Some(true), vrm_report: None,
        nedo_penetrations: Some(0), nedo_payload_path: None, nedo_report_path: None,
        physics_pack_files: Vec::new(), turnaround_sheet_path: Some(sheet_path.clone()),
        triangle_count: 68_288, material_count: 10, bone_count: 105, summary: "ok".into(), duration_ms: 420.0,
    };
    state.handle_bg_message(BgMessage::FlagshipExportCompleted(Box::new(report)));
    assert!(!state.is_running_job);
    assert_eq!(state.creator.vrm_verified, Some(true));
    assert_eq!(state.creator.nedo_penetrations, Some(0));
    assert_eq!(state.creator.turnaround_png_path.as_ref(), Some(&sheet_path));
    assert_eq!(state.creator.last_export_dir.as_ref(), Some(&out_dir));
    let banner = state.status_banner.as_deref().unwrap_or("");
    assert!(banner.contains("VRM 1.0 VERIFIED") && banner.contains("NeDO 0 Penetrations"), "{banner}");
    state.active_tab = WorkbenchTab::Turnaround;
    state.right_inspector = RightInspectorTab::PhysicsLight;
    let labels = frame(&ctx, &mut state, &backend, Vec2::new(1560., 960.), vec![]);
    assert!(labels.iter().any(|(t, _)| t == "VRM 1.0 VERIFIED"));
    assert!(labels.iter().any(|(t, _)| t == "NeDO 0 Penetrations"));
    assert!(labels.iter().any(|(t, _)| t == "Zero-Blender"));
    state.is_running_job = true;
    state.handle_bg_message(BgMessage::FlagshipExportFailed("disk full".into()));
    assert!(!state.is_running_job);
    assert!(state.status_banner.as_deref().unwrap_or("").contains("disk full"));
}
