use super::*;

pub(super) fn text(frame: &egui::FullOutput) -> String {
    frame
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn click(label: &str, mut render: impl FnMut(Vec<Event>) -> egui::FullOutput) -> egui::FullOutput {
    render(vec![]);
    render(vec![]);
    let frame = render(vec![]);
    let pos = frame
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect().center()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {label} in {}", text(&frame)));
    let button = |pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    render(vec![Event::PointerMoved(pos), button(true)]);
    render(vec![button(false)])
}

pub(crate) fn context() -> Context {
    let ctx = Context::default();
    crate::theme::apply_dcc_theme(&ctx);
    ctx
}

#[test]
fn find_uses_current_query_and_displayed_file() {
    for (tab, query, footer) in [
        (Some("mod.js"), "unique", "mod.js · 4L"),
        (None, "needle", "entry.js · 3L"),
    ] {
        let ctx = context();
        let mut s = studio();
        s.source_code = "first\nmiddle\nneedle".into();
        s.active_file_tab = tab.map(String::from);
        s.code_find_open = true;
        let mut show = |events| ui_frame(&ctx, events, |ui| crate::code_pane::show_code_pane(ui, &mut s));
        click("Find in script...", &mut show);
        let out = show(vec![Event::Text(query.into())]);
        assert_eq!(s.code_find_query, query);
        assert_eq!(s.active_code_line, 2);
        let labels = text(&out);
        assert!(labels.contains("1/1") && labels.contains(footer), "{labels}");
    }
}

#[test]
fn edit_copies_displayed_module() {
    let ctx = context();
    let mut s = studio();
    let backend = StudioBackend::new_offline();
    let mut show = |events| ui_frame(&ctx, events, |ui| crate::menu_bar::show_menu_bar(ui, &mut s, &backend));
    click("Edit", &mut show);
    let output = click("Copy Active Script", &mut show);
    assert!(output.platform_output.commands.iter().any(|command| {
        matches!(command,egui::OutputCommand::CopyText(value) if value == &s.extra_files["mod.js"])
    }));
    assert_eq!(s.status_banner.as_deref(), Some("Copied mod.js to clipboard"));
}

#[test]
fn palette_enter_selects_updated_results() {
    for (query, matches) in [("floor grid", true), ("absent command", false)] {
        let ctx = context();
        let mut s = studio();
        s.command_palette_open = true;
        s.command_palette_just_opened = true;
        let before = s.render_params.show_grid;
        let backend = StudioBackend::new_offline();
        let mut show = |events| {
            ui_frame(&ctx, events, |ui| {
                crate::command_palette::show_command_palette(ui.ctx(), &mut s, &backend)
            })
        };
        show(vec![]);
        show(vec![]);
        show(vec![
            Event::Text(query.into()),
            Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        assert_eq!(s.command_palette_query, query);
        assert!(!s.is_running_job && backend.rx.try_recv().is_err());
        assert_eq!(s.render_params.show_grid != before, matches);
        assert_ne!(s.command_palette_open, matches);
    }
}

#[test]
fn diagnostics_success_requires_analysis() {
    let ctx = context();
    let mut s = studio();
    s.console_tab = crate::ConsoleDrawerTab::Diagnostics;
    let render = |s: &mut StudioState| {
        text(&ui_frame(&ctx, vec![], |ui| {
            crate::console_drawer::show_console_drawer(ui, s)
        }))
    };
    s.reanalyze_code();
    assert!(render(&mut s).contains("full deterministic bake path"));
    s.analysis = None;
    assert!(!render(&mut s).contains("full deterministic bake path"));
    s.analysis_error = Some("unexpected brace".into());
    let failed = render(&mut s);
    assert!(failed.contains("unexpected brace") && !failed.contains("full deterministic bake path"));
}

#[test]
fn empty_batch_has_no_exportable_preview() {
    let mut s = studio();
    let batch = &mut s.colab_modal;
    assert!(batch.preview.is_some());
    batch.selected_fixtures.clear();
    batch.regenerate_preview();
    assert!(batch.preview.is_none() && batch.error.is_some());
    batch.selected_fixtures.insert(s.fixtures[0].id.clone());
    batch.regenerate_preview();
    assert!(batch.preview.is_some() && batch.error.is_none());
}

#[test]
fn apply_closes_settings() {
    let ctx = context();
    let mut s = studio();
    s.show_settings_modal = true;
    let original = s.options.clone();
    click("Apply & Close", |events| {
        ui_frame(&ctx, events, |ui| {
            crate::settings_modal::show_settings_modal(ui.ctx(), &mut s)
        })
    });
    assert_eq!(s.options, original);
    assert!(!s.show_settings_modal);
}

#[test]
fn unavailable_browser_outranks_software() {
    use crate::{evaluate_hardware_health, HealthLevel};
    use t2a_types::{GpuAdapterInfo, GpuBackendKind, HostGpuProbeResult};
    let gpu = GpuAdapterInfo {
        backend: GpuBackendKind::Webgpu,
        is_software_fallback: true,
        description: "test adapter".into(),
        device: "test".into(),
        renderer_string: String::new(),
        vendor: String::new(),
        architecture: String::new(),
        max_texture_dimension_2d: 8192,
        max_color_attachments: 8,
    };
    let mut probe = t2a_runtime::EnvironmentProbeReport {
        native_gpu: gpu.clone(),
        browser_gpu: None,
        browser_gpu_error: Some("offline".into()),
        chromium_available: true,
        chromium_path: None,
        gltfpack_available: true,
        gltfpack_path: None,
        gltfpack_version: None,
        blender_available: true,
        blender_path: None,
        blender_version: None,
        pure_rust_qa_available: true,
        pure_rust_laplacian_available: true,
        ready_for_local_conversion: false,
        probed_at_iso: String::new(),
    };
    let health = |p: &t2a_runtime::EnvironmentProbeReport| evaluate_hardware_health(Some(p), false);
    assert_eq!(health(&probe).level, HealthLevel::Error);
    probe.browser_gpu = Some(HostGpuProbeResult {
        adapter: gpu,
        webgpu_available: true,
        webgpu_fallback_adapter: true,
        webgl2_available: true,
        webgl2_unmasked_renderer: String::new(),
        webgl2_max_texture_size: 8192,
        webgl2_max_draw_buffers: 8,
        webgl2_color_buffer_float: true,
    });
    probe.ready_for_local_conversion = true;
    assert_eq!(health(&probe).level, HealthLevel::Warning);
    assert!(health(&probe).detail.contains("test adapter"));
    probe.native_gpu.is_software_fallback = false;
    probe.browser_gpu.as_mut().unwrap().adapter.is_software_fallback = false;
    probe.browser_gpu.as_mut().unwrap().webgpu_fallback_adapter = false;
    assert_eq!(health(&probe).level, HealthLevel::Ready);
    probe.ready_for_local_conversion = false;
    assert_eq!(health(&probe).level, HealthLevel::Error);
    probe.browser_gpu.as_mut().unwrap().adapter.backend = GpuBackendKind::Unavailable;
    assert_eq!(health(&probe).level, HealthLevel::Error);
}

#[test]
fn missing_invalid_and_unreadable_metadata_differ() {
    let dir = Scratch::new();
    let ctx = context();
    let mut s = studio();
    s.selected_recipe_tab = 1;
    let render = |s: &mut StudioState| {
        s.load_job_from_dir(&dir.0);
        text(&ui_frame(&ctx, vec![], |ui| {
            crate::outputs_pane::show_outputs_pane(ui, s)
        }))
    };
    assert!(render(&mut s).contains("manifest.json not present"));
    fs::write(dir.0.join("manifest.json"), b"{broken").unwrap();
    fs::create_dir(dir.0.join("parity-report.json")).unwrap();
    let labels = render(&mut s);
    assert!(
        labels.contains("manifest.json") && labels.contains("invalid JSON"),
        "{labels}"
    );
    assert!(
        labels.contains("parity-report.json") && labels.contains("unreadable"),
        "{labels}"
    );
    assert!(s.loaded_job.as_ref().unwrap().manifest.is_none());
}

#[test]
fn baked_summary_distinguishes_missing_qa_from_bad_qa() {
    let dir = Scratch::new();
    let ctx = context();
    let mut s = studio();
    let backend = StudioBackend::new_offline();
    s.right_inspector = crate::RightInspectorTab::BakeExport;
    let labels = |s: &mut StudioState| {
        text(&ui_frame(&ctx, vec![], |ui| {
            crate::right_pane::show_right_pane(ui, s, &backend)
        }))
    };
    assert!(labels(&mut s).contains("UNBAKED"));
    fs::create_dir(dir.0.join("canonical")).unwrap();
    fs::write(dir.0.join("canonical/asset.glb"), br#"{"asset":{"version":"2.0"}}"#).unwrap();
    s.load_job_from_dir(&dir.0);
    let no_report = labels(&mut s);
    assert!(
        no_report.contains("BAKED") && no_report.contains("NO QA") && !no_report.contains("UNBAKED"),
        "{no_report}"
    );
    fs::write(dir.0.join("parity-report.json"), b"{}").unwrap();
    s.load_job_from_dir(&dir.0);
    assert!(labels(&mut s).contains("QA ERROR"));
}

#[test]
fn flagship_export_has_no_queue_cancel() {
    let backend = StudioBackend::new_offline();
    let ctx = context();
    let mut s = studio();
    s.code_dirty = false;
    assert!(crate::apply_flagship_to_workspace(&mut s));
    s.active_job_id = Some("old".into());
    let labels = |s: &mut StudioState| {
        text(&ui_frame(&ctx, vec![], |ui| {
            crate::top_bar::show_top_bar(ui, s, &backend)
        }))
    };
    crate::physics_lighting_panel::start_export(&mut s, &backend);
    let running = labels(&mut s);
    assert!(
        running.contains("Exporting") && !running.contains("Cancel Bake"),
        "{running}"
    );
    assert!(s.active_job_id.is_none());
    s.handle_bg_message(BgMessage::FlagshipExportFailed("failure".into()));
    assert!(!s.is_running_job);
    s.handle_bg_message(BgMessage::JobEnqueued {
        job_id: "queued".into(),
    });
    assert!(labels(&mut s).contains("Cancel Bake"));
}

#[test]
fn unmeasured_charts_are_not_zero() {
    let dir = Scratch::new();
    let ctx = context();
    let mut s = studio();
    s.load_job_from_dir(&dir.0);
    let mut material = crate::MaterialTextureSet {
        name: "Test".into(),
        display_name: "Test".into(),
        swatch_rgba: [0; 4],
        chart_count: 0,
        glb_material_index: 1,
        ir: None,
        channels: Default::default(),
        jfa_dilated: false,
        triangle_count: 0,
    };
    s.loaded_job.as_mut().unwrap().materials.push(material.clone());
    let render = |s: &mut StudioState| text(&ui_frame(&ctx, vec![], |ui| crate::uv_pane::show_uv_pane(ui, s)));
    let labels = render(&mut s);
    assert!(labels.contains("Charts\n—"), "{labels}");
    material.chart_count = 4;
    s.loaded_job.as_mut().unwrap().materials[0] = material;
    assert!(render(&mut s).contains("Charts\n4"));
}

#[test]
fn target_chips_preserve_canonical_and_order() {
    use t2a_types::EngineTarget::{CanonicalGlb, Ue5, Web};
    for modal in [false, true] {
        let ctx = context();
        let backend = StudioBackend::new_offline();
        let mut s = studio();
        s.options.targets = vec![Web];
        s.show_settings_modal = modal;
        s.settings_tab = crate::SettingsModalTab::Targets;
        s.right_inspector = crate::RightInspectorTab::BakeExport;
        let toggle = |s: &mut StudioState| {
            click("UE5", |events| {
                ui_frame(&ctx, events, |ui| {
                    if modal {
                        crate::settings_modal::show_settings_modal(ui.ctx(), s);
                    } else {
                        crate::right_pane::show_right_pane(ui, s, &backend);
                    }
                })
            });
        };
        toggle(&mut s);
        assert_eq!(s.options.targets, [CanonicalGlb, Web, Ue5]);
        toggle(&mut s);
        assert_eq!(s.options.targets, [CanonicalGlb, Web]);
    }
}

#[test]
fn folder_job_adds_dot_to_folder_outline() {
    use crate::icons::{draw_icon, IconKind};
    let ctx = context();
    let paint = |kind| {
        ui_frame(&ctx, vec![], |ui| {
            draw_icon(
                ui.painter(),
                Rect::from_min_size(Pos2::ZERO, Vec2::splat(20.)),
                kind,
                egui::Color32::WHITE,
            )
        })
        .shapes
    };
    let open = paint(IconKind::FolderOpen);
    let job = paint(IconKind::FolderJob);
    assert_eq!(job.len(), open.len() + 1);
    assert_eq!(job[0].shape, open[0].shape);
    assert!(matches!(job.last().unwrap().shape, egui::Shape::Circle(_)));
}
