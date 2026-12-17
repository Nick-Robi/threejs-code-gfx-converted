use std::{collections::BTreeSet, f32::consts::FRAC_PI_2, path::PathBuf, sync::Arc, time::Duration};
use egui::{Context, Event, Pos2, RawInput, Rect, Vec2};
use egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor};
use serde_json::{json, Value};
use glam::{DVec3, Vec3};
use t2a_gpu::{GpuContext, LightingPreset, ShadingMode};
use t2a_ir::flagship::interpret_flagship;
use t2a_studio::backend::{BgMessage, StudioBackend};
use t2a_studio::creator_pane::{generate, poll, preview_scene};
use t2a_runtime::flagship_pipeline::{compute_sheet_head_camera_bounds, measure_loaded_scene_diagnostics};
use t2a_studio::physics_lighting_panel::{export_request, render_sheet, select_lighting, sheet_cameras};
use t2a_studio::theme::{apply_studio_theme, ThemeGrade};
use t2a_studio::turnaround_mcp_pane::{compute_bridge_proof, poll_bridge};
use t2a_studio::wgpu_callback::{ViewportGpuResources, ViewportPaintCallback};
use t2a_studio::{apply_flagship_to_workspace, compute_live_animated_vertices, render_workbench_ui,
    CharacterPose, LeftActivityTab, RightInspectorTab, StudioState, WorkbenchTab};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
fn design() -> StudioState { let mut state = StudioState::new(None); assert!(apply_flagship_to_workspace(&mut state)); state }
fn frame(ctx: &Context, state: &mut StudioState, backend: &StudioBackend, size: Vec2, events: Vec<Event>) -> Vec<(String, Rect)> {
    let screen = Rect::from_min_size(Pos2::ZERO, size);
    let mut out = ctx.run_ui(RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| render_workbench_ui(ui, state, backend));
    out.textures_delta.clear();
    out.shapes.into_iter().filter_map(|shape| match shape.shape {
        egui::Shape::Text(t) => {
            let rect = t.visual_bounding_rect();
            shape.clip_rect.contains(rect.center()).then(|| (t.galley.text().to_owned(), rect))
        }
        egui::Shape::Callback(cb) => { assert!(screen.contains_rect(cb.rect) && cb.rect.width() > 180. && cb.rect.height() > 90., "{:?}", cb.rect); None }
        _ => None,
    }).collect()
}
#[test] fn creator_panels_fit_light_dark_narrow_wide() {
    let backend = StudioBackend::new_offline();
    for size in [Vec2::new(780., 600.), Vec2::new(1080., 680.), Vec2::new(1600., 960.)] {
        for grade in [ThemeGrade::Light, ThemeGrade::Dark] {
            let (ctx, mut state) = (Context::default(), design());
            apply_studio_theme(&ctx, grade); state.theme_grade = grade;
            assert_eq!(state.left_activity, LeftActivityTab::Create);
            for (tab, inspector, show_left, modal, title) in [
                (WorkbenchTab::Viewport3D, RightInspectorTab::Customize, true, false, "Generate & Preview"),
                (WorkbenchTab::Viewport3D, RightInspectorTab::Customize, false, false, "Wardrobe"),
                (WorkbenchTab::Viewport3D, RightInspectorTab::PhysicsLight, false, false, "Shake Test"),
                (WorkbenchTab::Turnaround, RightInspectorTab::Customize, true, false, "8-view turnaround"),
                (WorkbenchTab::Turnaround, RightInspectorTab::PhysicsLight, true, true, "Studio MCP Bridge"),
            ] {
                (state.right_inspector, state.active_tab, state.creator.mcp_open) = (inspector, tab, modal);
                state.show_left_panel = show_left || size.x >= 880.;
                for _ in 0..2 { frame(&ctx, &mut state, &backend, size, vec![]); }
                let labels = frame(&ctx, &mut state, &backend, size, vec![]); assert!(labels.iter().any(|(text, _)| text == title), "{size:?} missing {title}");
                for (label, rect) in labels { assert!(rect.left() >= -1. && rect.right() <= size.x + 1., "{size:?} {label} {rect:?}"); }
            }
        }
    }
}
fn click(ctx: &Context, state: &mut StudioState, backend: &StudioBackend, label: &str) {
    let size = Vec2::new(1560., 1080.); frame(ctx, state, backend, size, vec![]);
    let pos = frame(ctx, state, backend, size, vec![]).into_iter().find(|(n, _)| n == label).unwrap_or_else(|| panic!("Missing {label}")).1.center();
    frame(ctx, state, backend, size, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(ctx, state, backend, size, vec![Event::PointerButton { pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE }]);
    }
}
#[test] fn clicks_generate_change_shader_lighting_and_play() {
    let (ctx, mut state, backend) = (Context::default(), StudioState::new(None), StudioBackend::new_offline());
    apply_studio_theme(&ctx, ThemeGrade::Light);
    for (mode, action) in [("GPT-6.3 Astra", "Open Astra Dialog"), ("MCP Bridge", "Open MCP Bridge"),
        ("Colab Burst", "Configure Colab Batch"), ("Local Presets", "Generate & Preview")] {
        click(&ctx, &mut state, &backend, mode);
        assert!(frame(&ctx, &mut state, &backend, Vec2::new(1560., 1080.), vec![]).iter().any(|(t, _)| t == action), "Missing {action}");
    }
    for (chip, expected) in [("Mossy Cobblestone 3D", ShadingMode::PomHexTile), ("GT Hypercar", ShadingMode::PbrNeutral), ("Shrine Maiden", ShadingMode::MToonCel)] {
        click(&ctx, &mut state, &backend, chip); click(&ctx, &mut state, &backend, "Generate & Preview");
        assert_eq!((&state.creator.spec, state.render_params.shading_mode), (&interpret_flagship(chip), expected));
        assert!(state.analysis.is_some(), "{:?}", state.analysis_error);
    }
    click(&ctx, &mut state, &backend, "Motion & light");
    for mood in LightingPreset::ALL { click(&ctx, &mut state, &backend, mood.label()); assert_eq!(state.render_params.lighting_preset, mood); }
    for (label, mode) in [("POM / Hex", ShadingMode::PomHexTile), ("MToon Cel", ShadingMode::MToonCel)] {
        click(&ctx, &mut state, &backend, label); assert_eq!(state.render_params.shading_mode, mode);
    }
    click(&ctx, &mut state, &backend, "Shake Test");
    assert_eq!((state.creator.pose, state.creator.animate_physics), (CharacterPose::ShakeTest, true));
}
#[test] fn edits_are_exclusive_and_preserve_manual_source() {
    let mut state = design(); let w = &mut state.creator.spec.wardrobe;
    (w.hair_style, w.top, w.outerwear, w.bottom) = ("twin_tails".into(), "blazer".into(), "cape".into(), "slacks".into());
    for mood in LightingPreset::ALL {
        select_lighting(&mut state, mood); assert!(apply_flagship_to_workspace(&mut state));
        assert_eq!((state.render_params.lighting_preset, state.entry_file.as_str()), (mood, "anime_vanguard.js"));
        assert!(state.source_code.contains(&serde_json::to_string(&state.creator.spec).unwrap()));
    }
    let req = export_request(&state, "out".into());
    assert!(req.export_vrm && req.export_physics_packs && req.export_rigged_glb && !req.enable_blender);
    state.creator.export_vrm1 = false; assert!(!export_request(&state, "out".into()).export_vrm);
    state.source_code.push_str("\nconst user_edit = 1;"); assert!(!apply_flagship_to_workspace(&mut state) && state.source_code.ends_with("user_edit = 1;"));
}
#[test] fn outline_width_tracks_the_full_millimetre_range() {
    let mut state = design();
    for (metres, mm) in [(0., 0.), (0.002, 2.), (0.006, 6.), (0.008, 8.)] {
        state.creator.spec.shading.outline_width = metres;
        assert!(apply_flagship_to_workspace(&mut state) && state.render_params.outline_width_mm == mm);
    }
}
#[test] fn preview_geometry_and_secondary_motion_are_finite() {
    let backend = StudioBackend::new_offline();
    for prompt in ["Anime Vanguard Girl", "Cyber Shrine", "GT Hypercar", "Ornate Lantern", "Mossy Cobblestone 3D"] {
        let scene = backend.runtime.block_on(preview_scene(&interpret_flagship(prompt), false)).unwrap();
        assert!(scene.primitives.len() > 1 && scene.bounds.is_finite());
        if prompt != "Anime Vanguard Girl" { assert_eq!(scene.skin_joint_count, 0); continue; }
        assert_eq!((scene.skin_joint_count, scene.bone_world_bases.len(), scene.bone_edges.len()), (104, 104, 103));
        let hips = scene.bone_world_positions["Hips"];
        assert!((0.94..0.97).contains(&hips[1]) && scene.bounds.center()[2].abs() < 1e-6 && scene.bone_edges.contains(&(hips, scene.bone_world_positions["Spine"])));
        let mat = scene.materials.iter().find(|m| m.shade_color.is_some()).unwrap();
        assert_eq!((mat.shading_toony, mat.shading_shift, mat.outline_width_m), (0.92, -0.08, interpret_flagship(prompt).shading.outline_width));
        assert!(mat.outline_color != t2a_gpu::LoadedMaterial::default().outline_color && scene.materials.iter().any(|m| m.name.starts_with("Hair/")));
        let positions = |phase| compute_live_animated_vertices(&scene, CharacterPose::ShakeTest, phase, 0.45, 0.3).into_iter().flatten().map(|v| v.position).collect::<Vec<_>>();
        let a = positions(0.4);
        assert!(a.iter().flatten().all(|v| v.is_finite()) && a != positions(1.3) && a == positions(0.4));
    }
}
fn call(state: &mut StudioState, backend: &StudioBackend, tool: &str, args: Value) -> Value {
    backend.runtime.block_on(async {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", state.creator.mcp_port)).await.unwrap();
        stream.write_all(format!("{}\n", json!({"tool":tool,"arguments":args})).as_bytes()).await.unwrap();
        let (mut reader, mut response, egui_ctx) = (BufReader::new(stream), String::new(), Context::default());
        tokio::select! {
            read = reader.read_line(&mut response) => { assert!(read.unwrap() > 0); }
            _ = async { loop { poll_bridge(&egui_ctx, state, backend); tokio::time::sleep(Duration::from_millis(3)).await; }} => unreachable!(),
            _ = tokio::time::sleep(Duration::from_secs(4)) => panic!("No bridge response"),
        }
        serde_json::from_str(&response).unwrap()
    })
}
const PAIR: &str = "t2a_studio_pair";
const COMMAND: &str = "t2a_studio_command";
const NONCE: &str = "nonce-0001";
fn proof(code: &str, nonce: &str) -> Value { json!({"action":"pair","nonce":nonce,"proofHex":compute_bridge_proof(code, "bridge", nonce)}) }
fn pair_and_edit(state: &mut StudioState, backend: &StudioBackend, test_denials: bool) -> Value {
    let code = state.creator.generate_pairing_code(); let pair = proof(&code, NONCE);
    let result = call(state, backend, PAIR, pair.clone())["result"].clone();
    assert_eq!((&result["paired"], &result["permission"]), (&json!(true), &json!("inspect")));
    assert!(result["studioProofHex"] == compute_bridge_proof(&code, "studio", NONCE) && state.creator.mcp_pairing_code.is_none());
    let session = result["sessionId"].clone();
    assert!(session.is_string() && call(state, backend, COMMAND, json!({"action":"inspect","sessionId":session}))["result"]["control"] == false);
    let args = json!({"action":"set_wardrobe","sessionId":session,"payload":{"top":"hoodie"}});
    if test_denials {
        assert!(call(state, backend, PAIR, pair)["error"].is_string());
        let mut forged = args.clone(); forged["readonly"] = json!(true);
        assert_eq!((call(state, backend, COMMAND, forged)["error"].as_str(), state.creator.spec.wardrobe.top.as_str()), (Some("Inspect only"), "tactical_crop"));
    }
    state.creator.set_control_allowed(true);
    assert_eq!((call(state, backend, COMMAND, args)["result"]["ok"].as_bool(), state.creator.spec.wardrobe.top.as_str()), (Some(true), "hoodie"));
    session
}
#[test] fn live_bridge_rejects_replay_and_gates_undo() {
    assert_eq!(compute_bridge_proof("T2A-ABCD-1234", "bridge", NONCE), "f7659444487a337a263870497085230a0554193757852d2bb82f8c2b22116a47");
    assert_eq!(compute_bridge_proof("T2A-ABCD-1234", "studio", NONCE), "90f41123356e6aec125a6d9939fec8ee443a43f9b906c722b0222d76dc02001d");
    let (mut state, backend) = (design(), StudioBackend::new_offline());
    state.creator.mcp_port = 0; state.creator.set_bridge(true, &backend, Context::default());
    let old = state.creator.generate_pairing_code_with_ttl(Duration::ZERO);
    assert!(call(&mut state, &backend, PAIR, proof(&old, NONCE))["error"].is_string() && state.creator.mcp_pairing_code.is_none());
    let code = state.creator.generate_pairing_code();
    assert!(old != code && code.starts_with("T2A-") && code.len() == 13);
    let mixed = json!({"action":"pair","nonce":NONCE,"code":code,"proofHex":compute_bridge_proof(&code,"bridge",NONCE)});
    for bad in [json!({"action":"pair","code":code}), mixed, proof(&code, "short"), proof(&code, &"x".repeat(129)), proof(&old, NONCE)] {
        assert!(state.creator.mcp_pairing_code.is_some() && call(&mut state, &backend, PAIR, bad)["error"].is_string());
    }
    assert!(state.creator.mcp_pairing_code.is_none() && call(&mut state, &backend, PAIR, proof(&code, NONCE))["error"].is_string());
    let session = pair_and_edit(&mut state, &backend, true); state.creator.mcp_open = true;
    let (ctx, mut labels) = (Context::default(), Vec::new());
    for _ in 0..3 { labels = frame(&ctx, &mut state, &backend, Vec2::new(1600., 1100.), vec![]); }
    for name in ["Client paired", "set_wardrobe", "Undo last edit"] { assert!(labels.iter().any(|(t, _)| t == name), "Missing {name}"); }
    let undo = |id| json!({"action":"undo","sessionId":id});
    assert!(call(&mut state, &backend, COMMAND, undo(json!("wrong")))["error"].is_string());
    assert_eq!(call(&mut state, &backend, COMMAND, undo(session.clone()))["result"]["ok"], true);
    assert_eq!((state.creator.spec.wardrobe.top.as_str(), state.creator.mcp_command_log.last().unwrap().action.as_str()), ("tactical_crop", "undo"));
    let code = state.creator.generate_pairing_code();
    assert!(call(&mut state, &backend, PAIR, proof(&code, NONCE))["error"].is_string());
    let paired = call(&mut state, &backend, PAIR, proof(&code, "nonce-0002"));
    assert_eq!(paired["result"]["permission"], "control");
    assert!(call(&mut state, &backend, COMMAND, json!({"action":"inspect","sessionId":session}))["error"].is_string());
    let (sid, mut pair) = (&paired["result"]["sessionId"], |args| call(&mut state, &backend, PAIR, args));
    for bad in [json!({"action":"disconnect"}), json!({"action":"disconnect","sessionId":"wrong"})] {
        assert_eq!(pair(bad)["error"], "Valid sessionId required");
        assert_eq!(pair(json!({"action":"status"})), json!({"result":{"paired":true,"pending":false,"permission":"control"}}));
    }
    assert_eq!(pair(json!({"action":"disconnect","sessionId":sid}))["result"], json!({"paired":false}));
    assert_eq!(pair(json!({"action":"status"}))["result"], json!({"paired":false,"pending":false,"permission":"inspect"}));
    assert!(call(&mut state, &backend, COMMAND, json!({"action":"inspect","sessionId":sid}))["error"].is_string());
    state.creator.set_bridge(false, &backend, Context::default());
    assert!(!state.creator.mcp_control_allowed && !state.creator.mcp_enabled);
}
#[test] fn studio_pose_switching_updates_renderer_overlay_transforms() {
    use CharacterPose::{APose, Stride, TPose};
    let (backend, mut state) = (StudioBackend::new_offline(), design());
    let spec = interpret_flagship("anime vanguard heroine");
    let mut scene = backend.runtime.block_on(preview_scene(&spec, true)).unwrap();
    assert_eq!(scene.primitive_skins.len(), scene.primitives.len());
    let modes = [(TPose, 0.), (APose, 0.), (Stride, FRAC_PI_2)];
    let mut physics = state.creator.physics_preview_ir.clone();
    for (mode, phase) in modes {
        let (pose, meshes) = scene.deform_scene(&scene, t2a_gpu::PoseMotionParams::for_preview(mode, phase, spec.height));
        let travel = scene.primitives.iter().flat_map(|p| &p.vertices).zip(meshes.iter().flatten()).map(|(a,b)| Vec3::from(a.position).distance(b.position.into()));
        assert_eq!(travel.fold(0., f32::max) > 0.4, mode != TPose);
        let hits = intersecting_pairs(&scene, &meshes);
        println!("{mode:?} intersecting pairs = {}", hits.len()); assert!(hits.is_empty(), "{mode:?} {hits:?}");
        let wire = t2a_gpu::build_physics_overlay_for_pose(&pose, &physics);
        let skirt = ["Skirt_F_1", "Skirt_F_2"].map(|key| pose.bone_world_positions[key]);
        assert!(wire.as_chunks::<2>().0.iter().any(|edge| edge.map(|v| v.position) == skirt));
        if mode == Stride { assert!(skirt[1][2] > scene.bone_world_positions["Skirt_F_2"][2] + 0.015); }
    }
    physics.springs.clear(); physics.jiggle_zones.clear();
    let (mut markers, mut skin) = (Vec::new(), t2a_gpu::PrimitiveSkin::default());
    let limbs = [("LeftLowerArm", "Col_LeftArm"), ("RightLowerArm", "Col_RightArm"),
        ("LeftLowerLeg", "Col_LeftThigh"), ("RightLowerLeg", "Col_RightThigh")];
    for (end, name) in limbs {
        let c = physics.colliders.iter().find(|c| c.name == name).unwrap();
        let mid = scene.transform(&c.bone_name).unwrap().transform_point3((Vec3::from(c.offset) + Vec3::from(c.tail)) * 0.5);
        let points = [scene.bone_world_positions[&c.bone_name], scene.bone_world_positions[end], mid.to_array()];
        skin.joints.extend([[skin.joint_names.len() as u16,0,0,0];3]); skin.joint_names.push(c.bone_name.clone());
        markers.extend(points.map(|position| t2a_gpu::MeshVertex { position, ..scene.primitives[0].vertices[0] }));
    }
    let probe = scene.primitives.len();
    skin.weights = vec![[1.,0.,0.,0.];12]; scene.primitive_skins.insert(probe, skin);
    scene.primitives.push(t2a_gpu::LoadedPrimitive { vertices: markers.clone(), indices: (0..12).collect(), material_index: 0 });
    state.install_preview_scene(Arc::new(scene)); state.render_params.show_physics_overlay = true;
    let (gpu, mut resources) = (GpuContext::new_headless().unwrap(), CallbackResources::new());
    resources.insert(ViewportGpuResources::new(gpu.device.clone(), gpu.queue.clone(), wgpu::TextureFormat::Rgba8Unorm));
    let desc = ScreenDescriptor { size_in_pixels: [256, 256], pixels_per_point: 1.0 };
    for (mode, phase) in modes {
        (state.creator.pose, state.creator.anim_phase) = (mode, phase);
        for (i, (end, name)) in limbs.into_iter().enumerate() {
            state.creator.physics_preview_ir = physics.clone(); state.creator.physics_preview_ir.colliders.retain(|c| c.name == name);
            let cb = ViewportPaintCallback::from_state(&state, [256., 256.]);
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            cb.prepare(&gpu.device, &gpu.queue, &desc, &mut enc, &mut resources); gpu.queue.submit([enc.finish()]);
            let vp = resources.get::<ViewportGpuResources>().unwrap().renderer();
            let ((bones, wire), mesh) = (vp.read_overlays(&gpu).unwrap(), vp.read_primitive_vertices(&gpu, probe).unwrap());
            let [start, tip, mid] = [0, 1, 2].map(|k| Vec3::from(mesh[i * 3 + k].position));
            let ctr = (wire.iter().map(|v| Vec3::from(v.position).as_dvec3()).sum::<DVec3>() / wire.len() as f64).as_vec3();
            assert!(bones.as_chunks::<2>().0.iter().any(|e| start.distance(e[0].position.into()) < 1e-6 && tip.distance(e[1].position.into()) < 1e-6));
            assert!(tip.distance(vp.active_pose().bone_world_positions[end].into()) < 1e-6 && mid.distance(ctr) < 1e-6);
            let (de, dc) = (tip - Vec3::from(markers[i * 3 + 1].position), ctr - Vec3::from(markers[i * 3 + 2].position));
            println!("STUDIO {mode:?} {name} dy={:.5}/{:.5} dz={:.5}/{:.5} err_mm={:.10}", de.y, dc.y, de.z, dc.z, mid.distance(ctr) * 1000.);
            if mode == TPose { assert!(de.length() < 1e-5 && dc.length() < 1e-5); }
            if mode == APose && i < 2 { assert!(de.y < -0.1 && dc.y < -0.1 && start.distance(markers[i*3].position.into()) > 0.04); }
            if mode == Stride { let sign = [-1., 1., 1., -1.][i]; assert!(de.z * sign > 0.09 && dc.z * sign > 0.04); }
        }
    }
}
#[test] fn studio_ui_and_sheet_match_measured_scene_diagnostics() {
    let path = std::env::temp_dir().join(format!("t2a_sheet_{}_{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir(&path).unwrap(); verify_creator_export(&path, false);
    std::fs::remove_dir_all(path).unwrap();
}
#[test] fn capture_creator_screens() {
    if let Some(path) = std::env::var_os("T2A_STUDIO_CAPTURE_DIR") { verify_creator_export(&PathBuf::from(path), true); }
}
fn verify_creator_export(path: &std::path::Path, capture: bool) {
    let (ctx, mut state, backend) = (Context::default(), StudioState::new(None), StudioBackend::new_offline());
    apply_studio_theme(&ctx, ThemeGrade::Dark);
    let await_preview = |state: &mut StudioState| {
        let rev = state.scene_revision;
        for _ in 0..500 { backend.runtime.block_on(async { tokio::time::sleep(Duration::from_millis(40)).await; }); poll(&ctx, state, &backend); if state.scene_revision != rev { return; } }
        panic!("No preview · {:?}", state.status_banner);
    };
    state.creator.detailed_mode = capture;
    generate(&mut state, &backend); await_preview(&mut state);
    let preview = state.shared_scene.clone().unwrap();
    assert!(preview.skin_joint_count == 104 && !t2a_gpu::build_physics_overlay_from_scene(&preview, &state.creator.physics_preview_ir).is_empty());
    let request = t2a_runtime::FlagshipRunRequest {
        spec: state.creator.spec.clone(), detailed: state.creator.detailed_mode, out_dir: path.join("flagship_export"),
        targets: vec![t2a_types::EngineTarget::CanonicalGlb], capture_res: 512, ..Default::default()
    };
    state.is_running_job = true;
    let report = backend.runtime.block_on(t2a_runtime::run_flagship_pipeline(request)).unwrap();
    assert!(!report.used_blender && report.turnaround_sheet_path.as_ref().unwrap().is_file());
    let glb = t2a_gpu::load_glb_file(&report.canonical_glb_path).unwrap();
    for (bone, p) in &preview.bone_world_positions {
        assert!(Vec3::from(*p).abs_diff_eq(glb.bone_world_positions[bone].into(), 1e-5) && preview.bone_world_bases[bone].abs_diff_eq(glb.bone_world_bases[bone], 1e-5), "{bone}");
    }
    state.handle_bg_message(BgMessage::FlagshipExportCompleted(Box::new(report))); assert_eq!((state.creator.vrm_verified, state.creator.nedo_penetrations), (Some(true), Some(0)));
    let (gd, d) = (measure_loaded_scene_diagnostics(&glb, &state.creator.spec), state.measured_scene_diagnostics().unwrap());
    let out = path.join("turnaround_sheet.png");
    let sheet = render_sheet(&preview, &state.creator.spec, state.effective_render_params(), &out).unwrap();
    assert!(sheet.views_loaded == 8 && std::fs::metadata(&out).unwrap().len() > 20_000);
    assert_eq!((sheet.height_cm, sheet.head_ratio), (d.height_cm, d.head_ratio));
    assert_eq!((d.height_cm, d.head_ratio, d.bone_count, d.triangle_count), (gd.height_cm, gd.head_ratio, gd.bone_count, gd.triangle_count));
    assert_eq!((d.degenerate_faces, d.non_manifold_edges), (gd.degenerate_faces, gd.non_manifold_edges));
    assert!(d.height_cm < 167.9 && (d.head_ratio - 6.55).abs() > 0.03);
    let (y, h, _) = compute_sheet_head_camera_bounds(&gd, glb.bounds.max[1]);
    for (i, (_, cam)) in sheet_cameras(&preview, &state.creator.spec).iter().enumerate() {
        if i < 4 { assert_eq!((cam.target, cam.ortho_half_height), (glb.bounds.center(), glb.bounds.size().into_iter().fold(0., f32::max) * 0.56)); }
        else { assert_eq!((cam.target[1], cam.ortho_half_height), (y, h)); }
    }
    state.active_tab = WorkbenchTab::Turnaround;
    let labels = frame(&ctx, &mut state, &backend, Vec2::new(1560., 960.), vec![]);
    let check = |label: String| assert!(labels.iter().any(|(t, _)| t == &label), "Missing {label}");
    check(format!("{:.1} cm   ·   {:.2} heads", gd.height_cm, gd.head_ratio));
    check(format!("{} tris · {} joints · {} degen · {} non-manifold", gd.triangle_count, gd.bone_count, gd.degenerate_faces, gd.non_manifold_edges));
    for mark in &gd.landmarks { check(format!("{} {:.1}", mark.label, mark.height_fraction * gd.height_cm)); }
    for name in ["create", "customize", "physics_lighting", "turnaround", "mcp_drawer"] {
        if !capture && name != "physics_lighting" { continue; }
        (state.show_left_panel, state.render_params.show_physics_overlay) = (name != "customize", name == "physics_lighting");
        state.theme_grade = if name == "create" { ThemeGrade::Light } else { ThemeGrade::Dark };
        if state.render_params.show_physics_overlay { state.creator.pose = CharacterPose::APose; }
        if name == "mcp_drawer" {
            state.creator.mcp_port = 0; state.creator.set_bridge(true, &backend, ctx.clone());
            pair_and_edit(&mut state, &backend, false); await_preview(&mut state); state.creator.mcp_open = true;
        }
        state.right_inspector = if name == "physics_lighting" { RightInspectorTab::PhysicsLight } else { RightInspectorTab::Customize };
        state.active_tab = if name == "turnaround" { state.textures.remove("turnaround"); WorkbenchTab::Turnaround } else { WorkbenchTab::Viewport3D };
        std::fs::write(path.join(format!("{name}.png")), t2a_studio::headless_capture::render_state_snapshot_png(&mut state, 1600, 1100, 1.5).unwrap()).unwrap();
    }
    state.creator.set_bridge(false, &backend, ctx);
}
#[test] fn dropdown_swaps_regenerate_the_active_model() {
    let (ctx, mut state, backend) = (Context::default(), design(), StudioBackend::new_offline());
    apply_studio_theme(&ctx, ThemeGrade::Light);
    for (original, replacement) in [("Layered bob", "Twin tails"), ("Tactical crop", "Blazer"), ("Off shoulder jacket", "Cape"), ("Asymmetric pleated skirt", "Slacks")] {
        let old = state.source_code.clone();
        click(&ctx, &mut state, &backend, original); click(&ctx, &mut state, &backend, replacement);
        assert!(old != state.source_code && state.analysis_error.is_none(), "Did not install {replacement}");
    }
    let w = &state.creator.spec.wardrobe;
    assert_eq!((&*w.hair_style, &*w.top, &*w.outerwear, &*w.bottom), ("twin_tails", "blazer", "cape", "slacks"));
}
#[test] fn flagship_export_completed_updates_badges_turnaround_and_banner() {
    let (ctx, mut state, backend) = (Context::default(), design(), StudioBackend::new_offline());
    apply_studio_theme(&ctx, ThemeGrade::Dark); state.is_running_job = true;
    let out_dir = PathBuf::from("out/test_flagship_export"); let sheet_path = out_dir.join("turnaround/turnaround_sheet.png");
    let report = t2a_runtime::FlagshipRunReport {
        category: "character".into(), preset: "anime_vanguard".into(), art_style: "anime".into(), detailed: true, used_blender: false, out_dir: out_dir.clone(),
        spec_path: out_dir.join("spec.json"), concept_path: out_dir.join("concept.js"), model_path: out_dir.join("model.js"), canonical_glb_path: out_dir.join("canonical/asset.glb"),
        rigged_glb_path: Some(out_dir.join("canonical/asset.glb")), engine_bundle_paths: Default::default(), vrm_path: Some(out_dir.join("vrm/character.vrm")), vrm_valid: Some(true),
        vrm_report: None, nedo_penetrations: Some(0), nedo_payload_path: None, nedo_report_path: None, physics_pack_files: Vec::new(), turnaround_sheet_path: Some(sheet_path.clone()),
        triangle_count: 40_088, material_count: 13, bone_count: 104, summary: "ok".into(), duration_ms: 420.0,
    };
    state.handle_bg_message(BgMessage::FlagshipExportCompleted(Box::new(report)));
    assert!(!state.is_running_job && state.creator.vrm_verified == Some(true) && state.creator.nedo_penetrations == Some(0));
    assert_eq!((state.creator.turnaround_png_path.as_ref(), state.creator.last_export_dir.as_ref()), (Some(&sheet_path), Some(&out_dir)));
    let banner = state.status_banner.as_deref().unwrap_or("");
    assert!(banner.contains("VRM 1.0 VERIFIED") && banner.contains("NeDO 0 Penetrations"), "{banner}");
    for (tab, inspector) in [(WorkbenchTab::Turnaround, RightInspectorTab::Customize), (WorkbenchTab::Viewport3D, RightInspectorTab::PhysicsLight)] {
        (state.active_tab, state.right_inspector) = (tab, inspector);
        let labels = frame(&ctx, &mut state, &backend, Vec2::new(1560., 960.), vec![]);
        for badge in ["VRM 1.0 VERIFIED", "NeDO 0 Penetrations", "Zero-Blender"] { assert!(labels.iter().any(|(t, _)| t == badge), "Missing {badge}"); }
    }
    state.is_running_job = true; state.handle_bg_message(BgMessage::FlagshipExportFailed("disk full".into()));
    assert!(!state.is_running_job && state.status_banner.as_deref().unwrap_or("").contains("disk full"));
}
fn intersecting_pairs(scene: &t2a_gpu::LoadedGlbScene, meshes: &[Vec<t2a_gpu::MeshVertex>]) -> BTreeSet<(usize, usize)> {
    let (mut triangles, mut hits) = (Vec::new(), BTreeSet::new());
    for (i, p) in scene.primitives.iter().enumerate() {
        let layer = scene.materials[p.material_index].name.split('/').next().unwrap();
        if !matches!(layer, "Body" | "Top" | "Outerwear" | "Bottom" | "Footwear" | "Accessory") { continue; }
        for tri in p.indices.as_chunks::<3>().0 {
            let [a,b,c] = tri.map(|k| Vec3::from(meshes[i][k as usize].position));
            triangles.push((a.min(b).min(c), a.max(b).max(c), i, layer, [a,b,c]));
        }
    }
    triangles.sort_unstable_by(|a,b| a.0.y.total_cmp(&b.0.y));
    for (k, &(min,max,i,layer,t)) in triangles.iter().enumerate() {
        for &(lo,hi,j,other,u) in &triangles[k+1..] {
            if lo.y > max.y { break; }
            if layer == other || lo.x > max.x || hi.x < min.x || lo.z > max.z || hi.z < min.z { continue; }
            let (a,b) = (t.map(|p| p.as_dvec3()),u.map(|p| p.as_dvec3()));
            let edges = |[x,y,z]: [DVec3;3]| [y-x,z-y,x-z];
            let (e,f) = (edges(a),edges(b));
            let (n,m) = (e[0].cross(e[1]),f[0].cross(f[1]));
            let mut axes = [n,m].into_iter().chain(e.map(|v| n.cross(v))).chain(f.map(|v| m.cross(v)))
                .chain(e.into_iter().flat_map(|v| f.map(|w| v.cross(w))));
            if axes.all(|axis| {
                let [p,q] = [a,b].map(|tri| DVec3::from_array(tri.map(|v| v.dot(axis))));
                p.min_element() <= q.max_element() && q.min_element() <= p.max_element()
            }) { hits.insert((i.min(j),i.max(j))); }
        }
    }
    hits
}
