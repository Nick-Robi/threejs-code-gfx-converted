use egui::{Context, Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use t2a_ir::analyze_code_capabilities;
use t2a_studio::app::render_workbench_ui;
use t2a_studio::backend::StudioBackend;
use t2a_studio::presets::{BakePresetKind, CameraPreset, ScriptTemplateKind};
use t2a_studio::state::{LeftActivityTab, StudioState, WorkbenchTab};
use t2a_studio::theme::apply_dcc_theme;
use t2a_types::{EngineTarget, RendererMode, SsaaFactor, TextureResolution};

fn run_ui_frame(ctx: &Context, state: &mut StudioState, backend: &StudioBackend, events: Vec<Event>) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| render_workbench_ui(ui, state, backend));
    out.textures_delta.clear();
}

#[test]
fn bake_presets_and_camera_presets_update_state_cleanly() {
    let mut state = StudioState::new(Some("01-kitbash-turret"));

    BakePresetKind::Draft1K.apply_to(&mut state.options);
    assert_eq!(state.options.resolution, TextureResolution::Res1024);
    assert_eq!(state.options.ssaa_factor, SsaaFactor::X1);
    assert!(!state.options.bake_ao);
    assert_eq!(BakePresetKind::detect(&state.options), BakePresetKind::Draft1K);

    BakePresetKind::Hero4K.apply_to(&mut state.options);
    assert_eq!(state.options.resolution, TextureResolution::Res4096);
    assert_eq!(state.options.ssaa_factor, SsaaFactor::X4);
    assert_eq!(state.options.ao_ray_count, 128);
    assert_eq!(BakePresetKind::detect(&state.options), BakePresetKind::Hero4K);

    BakePresetKind::Roblox20K.apply_to(&mut state.options);
    assert!(state.options.targets.contains(&EngineTarget::Roblox));
    assert_eq!(state.options.max_triangles_per_part, 20_000);
    assert_eq!(BakePresetKind::detect(&state.options), BakePresetKind::Roblox20K);

    state.apply_camera_preset(CameraPreset::Front);
    assert!((state.camera.yaw - 0.0).abs() < 1e-4);
    state.apply_camera_preset(CameraPreset::Top);
    assert!((state.camera.pitch - 1.50).abs() < 1e-4);
    state.apply_camera_preset(CameraPreset::Iso);
    assert!((state.camera.yaw - 0.65).abs() < 1e-4);
}

#[test]
fn unsaved_edit_triggers_confirmation_prompt_and_new_script_template_analyzes() {
    let mut state = StudioState::new(Some("01-kitbash-turret"));
    assert!(!state.code_dirty);
    state.code_dirty = true;
    let target = t2a_ir::load_gold_fixture_source("02-procedural-relic").expect("load relic fixture");
    state.request_load_fixture(&target.descriptor.id);
    assert!(state.confirm_prompt.is_some());
    assert_eq!(state.selected_fixture_id, "01-kitbash-turret");

    let action = state.confirm_prompt.take().unwrap().action;
    state.execute_pending_action(action);
    assert_eq!(state.selected_fixture_id, "02-procedural-relic");
    assert_eq!(state.entry_file, target.descriptor.file_name);
    assert_eq!(state.source_code, target.source);
    assert!(!state.source_code.is_empty());
    assert!(!state.code_dirty);

    for tmpl in ScriptTemplateKind::ALL {
        let analyzed = analyze_code_capabilities(tmpl.starter_source(), tmpl.default_filename())
            .expect("all starter templates must parse without AST error");
        assert!(!analyzed.imports.is_empty());
        let expected_mode = match tmpl {
            ScriptTemplateKind::R3fTsx => RendererMode::R3f,
            ScriptTemplateKind::WebGpuTsl => RendererMode::WebgpuTsl,
            ScriptTemplateKind::ThreeWebGl2 | ScriptTemplateKind::MinimalBlank => RendererMode::Webgl2,
        };
        assert_eq!(analyzed.renderer_mode, expected_mode);
        state.apply_new_script(tmpl.default_filename().to_string(), tmpl);
        assert_eq!(state.entry_file, tmpl.default_filename());
        assert_eq!(state.left_activity, LeftActivityTab::Code);
    }
}

#[test]
fn keyboard_shortcuts_toggle_panels_command_palette_and_tabs() {
    let ctx = Context::default();
    apply_dcc_theme(&ctx);
    let backend = StudioBackend::new_offline();
    let mut state = StudioState::new(Some("01-kitbash-turret"));
    assert!(state.show_left_panel);
    assert!(state.show_right_panel);
    assert!(!state.show_console_drawer);
    assert!(!state.command_palette_open);

    let key = |k: Key, cmd: bool| -> Event {
        Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers { command: cmd, ctrl: cmd, ..Default::default() },
        }
    };

    run_ui_frame(&ctx, &mut state, &backend, vec![key(Key::B, true)]);
    assert!(!state.show_left_panel);
    run_ui_frame(&ctx, &mut state, &backend, vec![key(Key::I, true)]);
    assert!(!state.show_right_panel);
    run_ui_frame(&ctx, &mut state, &backend, vec![key(Key::J, true)]);
    assert!(state.show_console_drawer);
    run_ui_frame(&ctx, &mut state, &backend, vec![key(Key::Num3, true)]);
    assert_eq!(state.active_tab, WorkbenchTab::ParityDiff);
    run_ui_frame(&ctx, &mut state, &backend, vec![key(Key::K, true)]);
    assert!(state.command_palette_open);
    run_ui_frame(&ctx, &mut state, &backend, vec![key(Key::Escape, false)]);
    assert!(!state.command_palette_open);
}

#[test]
fn command_palette_settings_modal_and_dialogs_dismiss_on_escape() {
    let ctx = Context::default();
    apply_dcc_theme(&ctx);
    let backend = StudioBackend::new_offline();
    let mut state = StudioState::new(Some("01-kitbash-turret"));
    let esc = || vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }];

    state.show_settings_modal = true;
    run_ui_frame(&ctx, &mut state, &backend, vec![]);
    assert!(state.show_settings_modal);
    run_ui_frame(&ctx, &mut state, &backend, esc());
    assert!(!state.show_settings_modal);

    state.new_script_modal.open = true;
    run_ui_frame(&ctx, &mut state, &backend, vec![]);
    assert!(state.new_script_modal.open);
    run_ui_frame(&ctx, &mut state, &backend, esc());
    assert!(!state.new_script_modal.open);

    state.show_shortcuts_modal = true;
    run_ui_frame(&ctx, &mut state, &backend, vec![]);
    assert!(state.show_shortcuts_modal);
    run_ui_frame(&ctx, &mut state, &backend, esc());
    assert!(!state.show_shortcuts_modal);
}
