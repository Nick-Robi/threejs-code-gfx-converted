use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::backend::{BgMessage, StudioBackend};
use crate::state::{PendingAction, ScriptTemplateKind, StudioState};
use egui::{Context, Event, Pos2, RawInput, Rect, Vec2};
use t2a_types::{JobEvent, JobStage, JobStatus};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("studio-{}-{stamp}-{id}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn studio() -> StudioState {
    let mut state = StudioState::new(Some("audit-studio-missing"));
    state.status_banner = None;
    state.source_code = "const entry = 1;".to_owned();
    state.entry_file = "entry.js".into();
    state.selected_fixture_id = "audit-studio-original".into();
    state
        .extra_files
        .insert("mod.js".into(), "one\ntwo\nunique\nfour".into());
    state.active_file_tab = Some("mod.js".into());
    state.source_file_path = Some("unsaved.js".into());
    state.code_dirty = true;
    state
}

#[test]
fn fixture_failure_preserves_document_and_warns_on_revert() {
    let mut s = studio();
    s.load_fixture("audit-studio-absent");
    assert_eq!(s.selected_fixture_id, "audit-studio-original");
    assert_eq!(s.source_file_path.as_deref(), Some(std::path::Path::new("unsaved.js")));
    s.execute_pending_action(PendingAction::RevertToFixture);
    assert!(s.status_banner.as_deref().unwrap().contains("Fixture load warning"));
    assert!(s.code_dirty && s.source_file_path.is_some());
    assert_eq!(s.active_file_tab.as_deref(), Some("mod.js"));
    assert_eq!(s.source_code, "const entry = 1;");
    s.request_new_script();
    assert!(s.confirm_prompt.is_some());
}

#[test]
fn template_has_no_fixture_baseline() {
    let mut s = studio();
    s.request_revert_fixture();
    assert!(s.confirm_prompt.take().is_some());
    s.apply_new_script("new.js".into(), ScriptTemplateKind::MinimalBlank);
    s.request_revert_fixture();
    assert!(s.confirm_prompt.is_none() && s.selected_fixture_id.is_empty());
    assert!(s.active_file_tab.is_none() && !s.code_dirty);
}

pub(crate) fn event(status: JobStatus) -> JobEvent {
    JobEvent {
        job_id: "current".into(),
        seq: 1,
        stage: JobStage::RunningParityQa,
        status,
        progress_pct: 85.,
        message: format!("QA {status:?}"),
        timestamp_iso: String::new(),
        metrics: None,
        artifact_uris: None,
        error: None,
    }
}

fn job_state() -> StudioState {
    let mut s = studio();
    s.handle_bg_message(BgMessage::JobEnqueued {
        job_id: "current".into(),
    });
    s
}

#[test]
fn completion_requires_success_and_readable_artifact() {
    let dir = Scratch::new();
    fs::create_dir(dir.0.join("canonical")).unwrap();
    let asset = dir.0.join("canonical/asset.glb");
    fs::write(&asset, b"broken").unwrap();
    let complete = || BgMessage::JobCompletedDir {
        job_id: "current".into(),
        dir: dir.0.clone(),
    };
    let mut s = job_state();
    s.handle_bg_message(complete());
    assert!(s.is_running_job);
    s.handle_bg_message(BgMessage::JobEvent(event(JobStatus::Completed)));
    s.handle_bg_message(BgMessage::JobCompletedDir {
        job_id: "current".into(),
        dir: dir.0.join("canonical"),
    });
    assert!(s.status_banner.as_deref().unwrap().contains("Missing canonical GLB"));
    s.handle_bg_message(complete());
    assert!(s.status_banner.as_deref().unwrap().contains("failed to parse GLB"));
    assert!(s.loaded_job.is_none());
    fs::write(&asset, br#"{"asset":{"version":"2.0"}}"#).unwrap();
    for status in [JobStatus::Failed, JobStatus::Cancelled] {
        let mut failed = job_state();
        failed.handle_bg_message(BgMessage::JobEvent(event(status)));
        failed.handle_bg_message(complete());
        assert_eq!(failed.status_banner.unwrap(), event(status).message);
        assert!(failed.loaded_job.is_none());
    }
    s.handle_bg_message(complete());
    assert_eq!(s.status_banner.as_deref(), Some("Completed & loaded current"));
    assert!(s.shared_scene.is_some());
}

#[test]
fn history_initialization_failure_reaches_ui() {
    let dir = Scratch::new();
    let file = dir.0.join("file");
    fs::write(&file, b"x").unwrap();
    let broken = StudioBackend::new(file);
    broken.spawn_refresh_history();
    let message = broken
        .rx
        .recv_timeout(Duration::from_secs(2))
        .expect("missing initialization failure");
    let mut s = studio();
    s.handle_bg_message(message);
    assert!(s.history_error.as_deref().unwrap().contains("Job store unavailable"));
    s.handle_bg_message(BgMessage::HistoryFailed("refresh failed".into()));
    assert_eq!(s.history_error.as_deref(), Some("refresh failed"));
    s.handle_bg_message(BgMessage::HistoryLoaded(Vec::new()));
    assert!(s.history_error.is_none());
    let offline = StudioBackend::new_offline();
    let ctx = ui::context();
    let labels = ui::text(&ui_frame(&ctx, vec![], |ui| {
        crate::activity_bar::show_history_browser(ui, &mut s, &offline)
    }));
    assert!(labels.contains("offline") && !labels.contains("No recorded"));
    offline.spawn_refresh_history();
    assert!(offline.rx.try_recv().is_err());
    let backend = StudioBackend::new(dir.0.clone());
    backend.spawn_refresh_history();
    assert!(
        matches!(backend.rx.recv_timeout(Duration::from_secs(3)), Ok(BgMessage::HistoryLoaded(rows)) if rows.is_empty())
    );
}

pub(crate) fn ui_frame(ctx: &Context, events: Vec<Event>, mut render: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1500., 920.))),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| render(ui));
    output.textures_delta.clear();
    output
}

#[test]
fn no_scene_skips_gpu_callback() {
    let ctx = Context::default();
    crate::theme::apply_dcc_theme(&ctx);
    let mut s = studio();
    let count = |s: &mut StudioState| {
        let frame = ui_frame(&ctx, vec![], |ui| crate::viewport_pane::show_3d_viewport_pane(ui, s));
        frame
            .shapes
            .iter()
            .filter(|c| matches!(c.shape, egui::Shape::Callback(_)))
            .count()
    };
    s.shared_scene = Some(Arc::new(Default::default()));
    assert_eq!(count(&mut s), 1);
    s.shared_scene = None;
    assert_eq!(count(&mut s), 0);
}

#[test]
fn cancel_failure_does_not_finish_a_job() {
    let mut s = job_state();
    s.handle_bg_message(BgMessage::CancelResult("Cancel failed".into()));
    assert!(s.is_running_job);
    let cancel = |id: &str, result| BgMessage::JobCancellation {
        job_id: id.into(),
        result,
    };
    s.handle_bg_message(cancel("current", Err("disk full".into())));
    assert!(s.is_running_job && s.status_banner.as_deref().unwrap().contains("disk full"));
    s.handle_bg_message(cancel("previous", Ok(true)));
    assert!(s.is_running_job && s.status_banner.as_deref().unwrap().contains("disk full"));
    s.handle_bg_message(cancel("current", Ok(false)));
    assert!(s.is_running_job);
    s.handle_bg_message(cancel("current", Ok(true)));
    assert!(!s.is_running_job);
}

#[test]
fn invalid_capture_fails_before_creating_output() {
    let dir = Scratch::new();
    let mut cfg = crate::HeadlessCaptureConfig {
        capture_dir: dir.0.join("blocked"),
        job_dir: Some(dir.0.join("missing")),
        fixture_id: None,
        width: 640,
        height: 480,
        scale: 1.,
        probe_hardware: false,
    };
    fs::write(&cfg.capture_dir, b"keep").unwrap();
    let err = crate::capture_studio_proof_views(&cfg).unwrap_err();
    assert!(err.to_string().contains("job directory"), "{err}");
    fs::create_dir(dir.0.join("canonical")).unwrap();
    fs::write(dir.0.join("canonical/asset.glb"), b"garbage").unwrap();
    cfg.job_dir = Some(dir.0.clone());
    let err = crate::capture_studio_proof_views(&cfg).unwrap_err();
    assert!(err.to_string().contains("failed to parse GLB"), "{err}");
    cfg.job_dir = None;
    let err = crate::capture_studio_proof_views(&cfg).unwrap_err();
    assert!(err.to_string().contains("create capture dir"), "{err}");
}

#[test]
fn outputs_skip_links_and_preserve_nested_presets() {
    let dir = Scratch::new();
    let job = dir.0.join("job");
    let outside = dir.0.join("outside");
    let link = job.join("redirect");
    fs::create_dir_all(job.join("presets/a")).unwrap();
    fs::create_dir(job.join("qa-work")).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(job.join("presets/a/inside"), b"inside").unwrap();
    fs::write(job.join("qa-work/ignored"), b"local").unwrap();
    fs::write(outside.join("foreign"), b"outside").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        std::os::unix::fs::symlink(outside.join("foreign"), job.join("file-link")).unwrap();
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        assert!(std::process::Command::new("powershell.exe")
            .creation_flags(0x08000000)
            .args(["-NoProfile", "-NonInteractive", "-Command", "$ErrorActionPreference='Stop'; New-Item -ItemType Junction -Path $env:AUDIT_LINK -Target $env:AUDIT_TARGET | Out-Null"])
            .env("AUDIT_LINK", &link).env("AUDIT_TARGET", &outside)
            .status().unwrap().success());
    }
    assert!(link.join("foreign").is_file());
    let loaded = crate::load_job_directory(&job).unwrap();
    let names: Vec<_> = loaded.output_files.iter().map(|f| f.relative_path.as_str()).collect();
    assert_eq!(names, ["presets/a/inside"]);
    assert_eq!(loaded.output_files[0].group, "Engine Presets");
}

#[path = "audit_studio_ui.rs"]
pub(crate) mod ui;

#[test]
fn resolves_relocated_preview_modules() {
    use crate::creator_pane::preview_modules;
    let dir = Scratch::new();
    let modules = dir.0.join("product/sandbox-js");
    fs::create_dir_all(modules.join("node_modules/three")).unwrap();
    fs::write(modules.join("node_modules/three/package.json"), b"{}").unwrap();
    assert_eq!(preview_modules(&dir.0.join("bin")), Some(modules.clone()));
    assert_eq!(preview_modules(&dir.0.join("product/crates/t2a-studio")), Some(modules));
}

#[test]
fn sheet_views_cleanup_is_scoped() {
    use crate::physics_lighting_panel::SheetViews;
    let dir = Scratch::new();
    fs::write(dir.0.join("keep"), b"keep").unwrap();
    assert!(SheetViews::create(dir.0.clone()).is_err());
    let path = dir.0.join("frames");
    let interrupted = || -> std::io::Result<()> {
        let mut views = SheetViews::create(path.clone())?;
        std::io::Write::write_all(&mut views.create_frame("frame")?, b"frame")?;
        fs::read(path.join("missing"))?;
        Ok(())
    };
    assert!(interrupted().is_err());
    assert!(!path.exists());
    {
        let mut views = SheetViews::create(path.clone()).unwrap();
        assert!(views.create_frame("../foreign").is_err());
        views.create_frame("frame").unwrap();
        fs::write(path.join("other"), b"keep").unwrap();
        assert!(views.create_frame("other").is_err());
    }
    assert!(!path.join("frame").exists());
    assert_eq!(fs::read(path.join("other")).unwrap(), b"keep");
    assert_eq!(fs::read(dir.0.join("keep")).unwrap(), b"keep");
}

#[test]
fn variance_samples_full_rgba_chunks_only() {
    use crate::{pick_richest_material_index, ChannelKindTab, MaterialTextureSet};
    let mat = |bytes: Vec<u8>| MaterialTextureSet {
        name: "m".into(),
        display_name: "m".into(),
        swatch_rgba: [0; 4],
        chart_count: 0,
        glb_material_index: 1,
        ir: None,
        jfa_dilated: false,
        triangle_count: 0,
        channels: [(
            ChannelKindTab::BaseColor,
            t2a_gpu::CpuTexture {
                width: (bytes.len() / 4) as u32,
                height: 1,
                rgba8: bytes,
            },
        )]
        .into_iter()
        .collect(),
    };
    for len in [0, 1, 15, 16, 17, 1023, 1024, 2048] {
        let uniform = mat(vec![0; len]);
        let rich = mat(vec![0, 0, 0, 0, 255, 255, 255, 0, 0, 0, 0, 0, 255, 255, 255, 0]);
        assert_eq!(pick_richest_material_index(&[rich, uniform]), 0);
    }
    let transparent = t2a_gpu::CpuTexture {
        width: 4,
        height: 1,
        rgba8: vec![0; 16],
    };
    assert_eq!(
        crate::compute_material_swatch_rgba(Some(&transparent), [1.; 4]),
        [255; 4]
    );
}
