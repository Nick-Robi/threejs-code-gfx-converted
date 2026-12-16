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
use t2a_studio::turnaround_mcp_pane::{compute_bridge_proof, poll_bridge};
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
    out.shapes.into_iter().filter_map(|shape| match shape.shape {
        egui::Shape::Text(t) => {
            let rect = t.visual_bounding_rect();
            shape.clip_rect.contains(rect.center()).then(|| (t.galley.text().to_owned(), rect))
        }
        egui::Shape::Callback(cb) => {
            assert!(screen.contains_rect(cb.rect) && cb.rect.width() > 180. && cb.rect.height() > 90., "{:?}", cb.rect);
            None
        }
        _ => None,
    }).collect()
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
    let (ctx, mut state, backend) = (Context::default(), StudioState::new(None), StudioBackend::new_offline());
    apply_studio_theme(&ctx, ThemeGrade::Light);
    for (mode, action) in [("GPT-6.3 Astra", "Open Astra Dialog"), ("MCP Bridge", "Open MCP Bridge"),
        ("Colab Burst", "Configure Colab Batch"), ("Local Presets", "Generate & Preview")] {
        click(&ctx, &mut state, &backend, mode);
        let labels = frame(&ctx, &mut state, &backend, Vec2::new(1560., 1080.), vec![]);
        assert!(labels.iter().any(|(text, _)| text == action), "Missing {action}");
    }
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
    (w.hair_style, w.top, w.outerwear, w.bottom) = ("twin_tails".into(), "blazer".into(), "cape".into(), "slacks".into());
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
fn outline_width_tracks_the_full_millimetre_range() {
    let mut state = design();
    for (metres, mm) in [(0., 0.), (0.002, 2.), (0.006, 6.), (0.008, 8.)] {
        state.creator.spec.shading.outline_width = metres;
        assert!(apply_flagship_to_workspace(&mut state));
        assert_eq!(state.render_params.outline_width_mm, mm);
    }
}

#[test]
fn preview_geometry_and_secondary_motion_are_finite() {
    let backend = StudioBackend::new_offline();
    for prompt in ["Anime Vanguard Girl", "Cyber Shrine", "GT Hypercar", "Ornate Lantern", "Mossy Cobblestone 3D"] {
        let scene = backend.runtime.block_on(preview_scene(&interpret_flagship(prompt), false)).unwrap();
        assert!(scene.primitives.len() > 1 && scene.bounds.is_finite());
        if prompt != "Anime Vanguard Girl" { assert_eq!(scene.skin_joint_count, 0); continue; }
        assert_eq!((scene.skin_joint_count, scene.bone_world_bases.len(), scene.bone_edges.len()), (104, 104, 103));
        let hips = scene.bone_world_positions["Hips"];
        assert!((0.94..0.97).contains(&hips[1]) && scene.bounds.center()[2].abs() < 1e-6);
        assert!(scene.bone_edges.contains(&(hips, scene.bone_world_positions["Spine"])));
        let mat = scene.materials.iter().find(|m| m.shade_color.is_some()).unwrap();
        assert_eq!((mat.shading_toony, mat.shading_shift), (0.92, -0.08));
        assert_eq!(mat.outline_width_m, interpret_flagship(prompt).shading.outline_width);
        assert_ne!(mat.outline_color, t2a_gpu::LoadedMaterial::default().outline_color);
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
        tokio::select! {
            read = reader.read_line(&mut response) => { assert!(read.unwrap() > 0); }
            _ = async { loop {
                poll_bridge(&ctx, state, backend);
                tokio::time::sleep(Duration::from_millis(3)).await;
            }} => unreachable!(),
            _ = tokio::time::sleep(Duration::from_secs(4)) => panic!("No bridge response"),
        }
        serde_json::from_str(&response).unwrap()
    })
}

const PAIR: &str = "t2a_studio_pair";
const COMMAND: &str = "t2a_studio_command";
const NONCE: &str = "nonce-0001";

fn proof(code: &str, nonce: &str) -> Value {
    json!({"action":"pair","nonce":nonce,"proofHex":compute_bridge_proof(code, "bridge", nonce)})
}

fn pair_and_edit(state: &mut StudioState, backend: &StudioBackend, test_denials: bool) -> Value {
    let code = state.creator.generate_pairing_code();
    let pair = proof(&code, NONCE);
    let result = call(state, backend, PAIR, pair.clone())["result"].clone();
    assert_eq!(result["paired"], true);
    assert_eq!(result["permission"], "inspect");
    assert_eq!(result["studioProofHex"], compute_bridge_proof(&code, "studio", NONCE));
    assert!(state.creator.mcp_pairing_code.is_none());
    let session = result["sessionId"].clone();
    assert!(session.is_string());
    assert_eq!(call(state, backend, COMMAND, json!({"action":"inspect","sessionId":session}))["result"]["control"], false);
    let args = json!({"action":"set_wardrobe","sessionId":session,"payload":{"top":"hoodie"}});
    if test_denials {
        assert!(call(state, backend, PAIR, pair)["error"].is_string());
        let mut forged = args.clone();
        forged["readonly"] = json!(true);
        assert_eq!(call(state, backend, COMMAND, forged)["error"], "Inspect only");
        assert_eq!(state.creator.spec.wardrobe.top, "tactical_crop");
    }
    state.creator.set_control_allowed(true);
    assert_eq!(call(state, backend, COMMAND, args)["result"]["ok"], true);
    assert_eq!(state.creator.spec.wardrobe.top, "hoodie");
    session
}

#[test]
fn live_bridge_rejects_replay_and_gates_undo() {
    assert_eq!(compute_bridge_proof("T2A-ABCD-1234", "bridge", NONCE), "f7659444487a337a263870497085230a0554193757852d2bb82f8c2b22116a47");
    assert_eq!(compute_bridge_proof("T2A-ABCD-1234", "studio", NONCE), "90f41123356e6aec125a6d9939fec8ee443a43f9b906c722b0222d76dc02001d");
    let (mut state, backend) = (design(), StudioBackend::new_offline());
    state.creator.mcp_port = 0;
    state.creator.set_bridge(true, &backend, Context::default());
    let old = state.creator.generate_pairing_code_with_ttl(Duration::ZERO);
    assert!(call(&mut state, &backend, PAIR, proof(&old, NONCE))["error"].is_string());
    assert!(state.creator.mcp_pairing_code.is_none());
    let code = state.creator.generate_pairing_code();
    assert_ne!(old, code);
    assert!(code.starts_with("T2A-") && code.len() == 13);
    let mixed = json!({"action":"pair","nonce":NONCE,"code":code,"proofHex":compute_bridge_proof(&code,"bridge",NONCE)});
    for bad in [json!({"action":"pair","code":code}), mixed, proof(&code, "short"), proof(&code, &"x".repeat(129)), proof(&old, NONCE)] {
        assert!(state.creator.mcp_pairing_code.is_some());
        assert!(call(&mut state, &backend, PAIR, bad)["error"].is_string());
    }
    assert!(state.creator.mcp_pairing_code.is_none());
    assert!(call(&mut state, &backend, PAIR, proof(&code, NONCE))["error"].is_string());
    let session = pair_and_edit(&mut state, &backend, true);
    state.creator.mcp_open = true;
    let (ctx, mut labels) = (Context::default(), Vec::new());
    for _ in 0..3 { labels = frame(&ctx, &mut state, &backend, Vec2::new(1600., 1100.), vec![]); }
    for name in ["Client paired", "set_wardrobe", "Undo last edit"] { assert!(labels.iter().any(|(t, _)| t == name), "Missing {name}"); }
    let undo = |id| json!({"action":"undo","sessionId":id});
    assert!(call(&mut state, &backend, COMMAND, undo(json!("wrong")))["error"].is_string());
    assert_eq!(call(&mut state, &backend, COMMAND, undo(session.clone()))["result"]["ok"], true);
    assert_eq!(state.creator.spec.wardrobe.top, "tactical_crop");
    assert_eq!(state.creator.mcp_command_log.last().unwrap().action, "undo");
    let code = state.creator.generate_pairing_code();
    assert!(call(&mut state, &backend, PAIR, proof(&code, NONCE))["error"].is_string());
    assert_eq!(call(&mut state, &backend, PAIR, proof(&code, "nonce-0002"))["result"]["permission"], "control");
    assert!(call(&mut state, &backend, COMMAND, json!({"action":"inspect","sessionId":session}))["error"].is_string());
    state.creator.set_bridge(false, &backend, Context::default());
    assert!(!state.creator.mcp_control_allowed && !state.creator.mcp_enabled);
}

#[test]
fn capture_creator_screens() {
    let Some(path) = std::env::var_os("T2A_STUDIO_CAPTURE_DIR").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&path).unwrap();
    let (ctx, mut state, backend) = (Context::default(), StudioState::new(None), StudioBackend::new_offline());
    let await_preview = |state: &mut StudioState| {
        let revision = state.scene_revision;
        for _ in 0..500 {
            backend.runtime.block_on(async { tokio::time::sleep(Duration::from_millis(40)).await; });
            poll(&ctx, state, &backend);
            if state.scene_revision != revision { return; }
        }
        panic!("No preview · {:?}", state.status_banner);
    };
    state.creator.prompt = "Anime Vanguard Girl".into();
    generate(&mut state, &backend);
    await_preview(&mut state);
    let preview = state.shared_scene.as_ref().unwrap();
    assert_eq!(preview.skin_joint_count, 104);
    assert!(!t2a_gpu::build_physics_overlay_from_scene(preview, &state.creator.physics_preview_ir).is_empty());
    let request = t2a_runtime::FlagshipRunRequest {
        spec: state.creator.spec.clone(), out_dir: path.join("flagship_export"),
        targets: vec![t2a_types::EngineTarget::CanonicalGlb], export_vrm: true, run_nedo_drape: true,
        export_physics_packs: true, render_turnaround: true, enable_blender: false, capture_res: 512, ..Default::default()
    };
    state.is_running_job = true;
    let report = backend.runtime.block_on(t2a_runtime::run_flagship_pipeline(request)).unwrap();
    assert!(!report.used_blender && report.turnaround_sheet_path.as_ref().unwrap().is_file());
    let glb = t2a_gpu::load_glb_file(&report.canonical_glb_path).unwrap();
    assert_eq!(glb.skin_joint_count, preview.skin_joint_count);
    for (bone, p) in &preview.bone_world_positions {
        assert!(glam::Vec3::from(*p).abs_diff_eq(glb.bone_world_positions[bone].into(), 1e-5), "{bone}");
        assert!(preview.bone_world_bases[bone].abs_diff_eq(glb.bone_world_bases[bone], 1e-5), "{bone}");
    }
    state.handle_bg_message(BgMessage::FlagshipExportCompleted(Box::new(report)));
    assert_eq!(state.creator.vrm_verified, Some(true));
    assert_eq!(state.creator.nedo_penetrations, Some(0));
    let sheet = path.join("turnaround_sheet.png");
    t2a_studio::physics_lighting_panel::render_sheet(state.shared_scene.as_ref().unwrap(),
        &state.creator.spec, state.effective_render_params(), &sheet).unwrap();
    assert!(sheet.is_file());
    for name in ["create", "customize", "physics_lighting", "turnaround", "mcp_drawer"] {
        state.show_left_panel = name != "customize";
        state.theme_grade = if name == "create" { ThemeGrade::Light } else { ThemeGrade::Dark };
        state.render_params.show_physics_overlay = name == "physics_lighting";
        if state.render_params.show_physics_overlay { state.creator.pose = CharacterPose::TPose; }
        if name == "mcp_drawer" {
            state.creator.mcp_port = 0;
            state.creator.set_bridge(true, &backend, ctx.clone());
            pair_and_edit(&mut state, &backend, false);
            await_preview(&mut state);
            state.creator.mcp_open = true;
        }
        state.right_inspector = if name == "physics_lighting" { RightInspectorTab::PhysicsLight } else { RightInspectorTab::Customize };
        state.active_tab = if name == "turnaround" { WorkbenchTab::Turnaround } else { WorkbenchTab::Viewport3D };
        let png = t2a_studio::headless_capture::render_state_snapshot_png(&mut state, 1600, 1100, 1.5).unwrap();
        std::fs::write(path.join(format!("{name}.png")), png).unwrap();
    }
    state.creator.set_bridge(false, &backend, ctx);
}

#[test]
fn dropdown_swaps_regenerate_the_active_model() {
    let (ctx, mut state, backend) = (Context::default(), design(), StudioBackend::new_offline());
    apply_studio_theme(&ctx, ThemeGrade::Light);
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
    let (ctx, mut state, backend) = (Context::default(), design(), StudioBackend::new_offline());
    apply_studio_theme(&ctx, ThemeGrade::Dark);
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
        triangle_count: 40_088, material_count: 13, bone_count: 104, summary: "ok".into(), duration_ms: 420.0,
    };
    state.handle_bg_message(BgMessage::FlagshipExportCompleted(Box::new(report)));
    assert!(!state.is_running_job);
    assert_eq!(state.creator.vrm_verified, Some(true));
    assert_eq!(state.creator.nedo_penetrations, Some(0));
    assert_eq!(state.creator.turnaround_png_path.as_ref(), Some(&sheet_path));
    assert_eq!(state.creator.last_export_dir.as_ref(), Some(&out_dir));
    let banner = state.status_banner.as_deref().unwrap_or("");
    assert!(banner.contains("VRM 1.0 VERIFIED") && banner.contains("NeDO 0 Penetrations"), "{banner}");
    for (tab, inspector) in [(WorkbenchTab::Turnaround, RightInspectorTab::Customize), (WorkbenchTab::Viewport3D, RightInspectorTab::PhysicsLight)] {
        (state.active_tab, state.right_inspector) = (tab, inspector);
        let labels = frame(&ctx, &mut state, &backend, Vec2::new(1560., 960.), vec![]);
        for badge in ["VRM 1.0 VERIFIED", "NeDO 0 Penetrations", "Zero-Blender"] {
            assert!(labels.iter().any(|(t, _)| t == badge), "Missing {badge}");
        }
    }
    state.is_running_job = true;
    state.handle_bg_message(BgMessage::FlagshipExportFailed("disk full".into()));
    assert!(!state.is_running_job);
    assert!(state.status_banner.as_deref().unwrap_or("").contains("disk full"));
}
