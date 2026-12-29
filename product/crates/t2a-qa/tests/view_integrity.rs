use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use image::{Rgb, RgbImage, Rgba, RgbaImage};
use t2a_qa::{
    compute_albedo_delta_e00, compute_silhouette_iou_masks, compute_world_normal_error,
    evaluate_parity_directories, evaluate_parity_directories_with_options,
    evaluate_parity_document, percentile_f64, read_parity_document, view_passes_thresholds,
    ParityEvalOptions, DEFAULT_PPD,
};
use t2a_types::{
    ParityCameraViewKind as Camera, ParityComparisonMode as Mode, ParityFailedView,
    ParityGateProfile as Profile, ParityReport, ParityReportDocument, ParityThresholds,
    ParityViewCheck, ParityViewFailure, T2aResult,
};

struct Captures(PathBuf);

impl Captures {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("view-integrity-{}-{id}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let captures = Self(root);
        for side in ["reference", "candidate"] {
            for (pass, color) in [
                ("lit", [110, 140, 160]),
                ("alpha", [255; 3]),
                ("albedo", [120, 170, 190]),
                ("normal", [128, 128, 255]),
            ] {
                fs::create_dir_all(captures.0.join(side).join(pass)).unwrap();
                let image = RgbImage::from_pixel(8, 8, Rgb(color));
                for camera in Camera::ALL {
                    image.save(captures.file(side, pass, camera)).unwrap();
                }
            }
        }
        captures
    }

    fn file(&self, side: &str, pass: &str, camera: Camera) -> PathBuf {
        self.0.join(side).join(pass).join(camera.file_name())
    }

    fn compare(&self, mode: Mode) -> T2aResult<ParityReport> {
        evaluate_parity_directories(
            &self.0.join("reference"),
            &self.0.join("candidate"),
            &self.0.join("out"),
            &ParityThresholds::for_mode(mode),
            mode,
        )
    }

    fn document(&self, profile: Profile) -> ParityReportDocument {
        let options = ParityEvalOptions {
            gate_profile: Some(profile),
            ..Default::default()
        };
        evaluate_parity_document(
            &self.0.join("reference"),
            &self.0.join("candidate"),
            &self.0.join("out"),
            &profile.thresholds(),
            Mode::SameRenderer,
            &options,
        )
        .unwrap()
    }

    fn invalid(&self) -> String {
        match self.compare(Mode::SameRenderer) {
            Err(err) => err.to_string(),
            Ok(report) => panic!(
                "invalid comparison passed={} IoU={}",
                report.passed, report.aggregate.silhouette_iou_mean
            ),
        }
    }
}

impl Drop for Captures {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn matching_captures_preserve_all_fourteen_camera_ids() {
    let report = Captures::new().compare(Mode::SameRenderer).unwrap();
    assert!(report.passed, "{:?}", report.failed_reasons);
    assert_eq!(report.view_count, 14);
    let ids: Vec<_> = report.views.iter().map(|v| v.view).collect();
    assert_eq!(ids, Camera::ALL);
    assert!(report
        .views
        .iter()
        .all(|v| view_passes_thresholds(v, &report.thresholds)));
}

#[test]
fn blanking_one_pair_invalidates_the_comparison() {
    let captures = Captures::new();
    for side in ["reference", "candidate"] {
        RgbaImage::from_pixel(8, 8, Rgba([0, 0, 0, 255]))
            .save(captures.file(side, "alpha", Camera::OrthoBottom))
            .unwrap();
    }
    let err = captures.invalid();
    assert!(
        err.contains("view_05") && err.contains("ortho-bottom") && err.contains("foreground"),
        "{err}"
    );
    assert!(!captures.0.join("out/parity-report.json").exists());
}

#[test]
fn every_camera_requires_visible_pixels_on_both_sides() {
    let captures = Captures::new();
    let transparent = RgbaImage::from_pixel(8, 8, Rgba([255, 255, 255, 0]));
    for camera in Camera::ALL {
        let side = ["reference", "candidate"][camera.index() % 2];
        transparent
            .save(captures.file(side, "alpha", camera))
            .unwrap();
    }
    let err = captures.invalid();
    for camera in Camera::ALL {
        let label = serde_json::to_value(camera).unwrap();
        let id = format!("view_{:02}", camera.index());
        assert!(
            err.lines().any(|line| {
                line.contains(&id)
                    && line.contains(label.as_str().unwrap())
                    && line.contains("foreground")
            }),
            "{err}"
        );
    }
}

#[test]
fn one_corrupt_view_fails_even_when_the_mean_passes() {
    let captures = Captures::new();
    let mut alpha = RgbImage::from_pixel(8, 8, Rgb([255; 3]));
    alpha.put_pixel(0, 0, Rgb([0; 3]));
    alpha
        .save(captures.file("candidate", "alpha", Camera::Persp225))
        .unwrap();
    let report = captures.compare(Mode::SameRenderer).unwrap();
    let mean = report.aggregate.silhouette_iou_mean;
    let bad = &report.views[Camera::Persp225.index()];
    assert_eq!(bad.silhouette_iou, 63.0 / 64.0);
    assert!(mean >= report.thresholds.silhouette_iou_min);
    assert!(!view_passes_thresholds(bad, &report.thresholds));
    assert!(
        !report.passed,
        "view_11 IoU={} passed with mean={mean}",
        bad.silhouette_iou
    );
    assert!(
        report.failed_reasons.iter().any(|r| {
            r.contains("view_11") && r.contains("persp-225") && r.contains("silhouette IoU")
        }),
        "{:?}",
        report.failed_reasons
    );
    let cross = captures.compare(Mode::CrossEngine).unwrap();
    assert!(cross.passed, "{:?}", cross.failed_reasons);
}

#[test]
fn the_report_lists_each_failed_view_with_metric_value_and_limit() {
    let captures = Captures::new();
    let mut alpha = RgbImage::from_pixel(8, 8, Rgb([255; 3]));
    alpha.put_pixel(0, 0, Rgb([0; 3]));
    alpha
        .save(captures.file("candidate", "alpha", Camera::Persp225))
        .unwrap();
    let strict = captures.document(Profile::SameRenderer);
    let expected = vec![ParityFailedView {
        view: Camera::Persp225,
        failures: vec![ParityViewFailure {
            check: ParityViewCheck::SilhouetteIou,
            value: 63.0 / 64.0,
            limit: 0.99,
        }],
    }];
    assert!(strict.report.aggregate.silhouette_iou_mean >= 0.99);
    assert!(!strict.report.passed);
    assert_eq!(strict.failed_views, expected);
    assert_eq!(
        strict.report.failed_reasons,
        ["view_11 (persp-225) failed silhouette IoU 0.9844 (limit 0.9900)"]
    );
    let saved = read_parity_document(&captures.0.join("out/parity-report.json")).unwrap();
    assert_eq!(saved.failed_views, expected);
    assert_eq!(saved.report.failed_reasons, strict.report.failed_reasons);
    assert!(!saved.report.passed);
    let raw: serde_json::Value =
        serde_json::from_slice(&fs::read(captures.0.join("out/parity-report.json")).unwrap())
            .unwrap();
    assert_eq!(raw["gateProfile"], "same-renderer");
    assert_eq!(raw["failedViews"][0]["view"], "persp-225");
    assert_eq!(raw["failedViews"][0]["failures"][0]["check"], "silhouette-iou");

    let lod = captures.document(Profile::Lod1);
    assert!(lod.report.passed, "{:?}", lod.report.failed_reasons);
    assert!(lod.failed_views.is_empty());
    assert_eq!(lod.gate_profile, Profile::Lod1);
    assert_eq!(lod.report.thresholds.silhouette_iou_min, 0.97);
}

#[test]
fn individual_lighting_and_tail_errors_survive_passing_aggregates() {
    let captures = Captures::new();
    RgbImage::from_pixel(8, 8, Rgb([70, 100, 120]))
        .save(captures.file("candidate", "lit", Camera::OrthoTop))
        .unwrap();
    for (camera, pass, color) in [
        (Camera::OrthoFront, "albedo", [170, 170, 190]),
        (Camera::Persp090, "normal", [155, 128, 255]),
    ] {
        let path = captures.file("candidate", pass, camera);
        let mut img = image::open(&path).unwrap().into_rgb8();
        for x in 0..5 {
            img.put_pixel(x, 0, Rgb(color));
        }
        img.save(path).unwrap();
    }
    let report = captures.compare(Mode::SameRenderer).unwrap();
    assert!(!report.passed);
    let a = &report.aggregate;
    let t = &report.thresholds;
    assert!(
        a.flip_mean < t.flip_mean_max && a.ssim_mean >= t.ssim_min,
        "{a:?}"
    );
    assert!(a.albedo_delta_e00_mean < t.albedo_delta_e00_mean_max);
    assert!(a.albedo_delta_e00_p95 < t.albedo_delta_e00_p95_max);
    assert!(a.world_normal_error_mean_deg < t.world_normal_error_mean_deg_max);
    assert!(a.world_normal_error_p95_deg < t.world_normal_error_p95_deg_max);
    for (camera, metric) in [
        ("ortho-top", "FLIP mean"),
        ("ortho-top", "SSIM"),
        ("ortho-front", "albedo dE00 p95"),
        ("persp-090", "world normal error p95"),
    ] {
        assert!(
            report
                .failed_reasons
                .iter()
                .any(|s| s.contains(camera) && s.contains(metric)),
            "{:?}",
            report.failed_reasons
        );
    }
    let saved: ParityReport =
        serde_json::from_slice(&fs::read(captures.0.join("out/parity-report.json")).unwrap())
            .unwrap();
    assert!(!saved.passed);
    assert_eq!(saved.failed_reasons, report.failed_reasons);
}

#[test]
fn missing_unreadable_and_mismatched_passes_identify_the_cameras() {
    let captures = Captures::new();
    fs::remove_file(captures.file("candidate", "lit", Camera::Persp315)).unwrap();
    fs::write(captures.file("reference", "normal", Camera::Persp000), []).unwrap();
    RgbImage::new(1, 2)
        .save(captures.file("candidate", "albedo", Camera::OrthoLeft))
        .unwrap();
    let err = captures.invalid();
    for (id, name) in [
        ("view_02", "ortho-left"),
        ("view_06", "persp-000"),
        ("view_13", "persp-315"),
    ] {
        assert!(err.contains(id) && err.contains(name), "{err}");
    }
}

#[test]
fn zero_overlap_cannot_supply_silhouette_color_or_normal_scores() {
    for (a, b) in [
        (&[][..], &[][..]),
        (&[false, false], &[false, false]),
        (&[true, false], &[false, false]),
        (&[false, false], &[true, false]),
        (&[true, false], &[false, true]),
    ] {
        let img = RgbImage::from_pixel(a.len() as u32, 1, Rgb([128, 128, 255]));
        assert!(compute_silhouette_iou_masks(a, b).is_err());
        assert!(compute_albedo_delta_e00(&img, &img, a, b).is_err());
        assert!(compute_world_normal_error(&img, &img, a, b).is_err());
    }
}

#[test]
fn invalid_metrics_and_thresholds_cannot_pass() {
    let report = Captures::new().compare(Mode::SameRenderer).unwrap();
    let original = &report.views[0];
    let mut view = original.clone();
    view.flip_p95 = 1.0;
    view.silhouette_iou = report.thresholds.silhouette_iou_min;
    view.ssim = report.thresholds.ssim_min;
    assert!(view_passes_thresholds(&view, &report.thresholds));
    view.flip_mean = report.thresholds.flip_mean_max;
    assert!(!view_passes_thresholds(&view, &report.thresholds));
    view = original.clone();
    view.flip_p95 = f64::NAN;
    assert!(!view_passes_thresholds(&view, &report.thresholds));
    view = original.clone();
    view.world_normal_error_mean_deg = f64::NEG_INFINITY;
    assert!(!view_passes_thresholds(&view, &report.thresholds));
    view = original.clone();
    view.silhouette_iou = 1.1;
    assert!(!view_passes_thresholds(&view, &report.thresholds));
    let mut thresholds = report.thresholds;
    thresholds.albedo_delta_e00_p95_max = f64::INFINITY;
    assert!(!view_passes_thresholds(original, &thresholds));
    assert!(percentile_f64(&mut [], 95.0).is_nan());
    assert!(percentile_f64(&mut [0.0, 1.0, f64::INFINITY], 0.0).is_nan());
    assert_eq!(percentile_f64(&mut [0.0, 1.0], 95.0), 0.95);
}

#[test]
fn nonfinite_settings_are_rejected_before_report_serialization() {
    let captures = Captures::new();
    let mode = Mode::SameRenderer;
    let defaults = ParityThresholds::for_mode(mode);
    for (flip_mean_max, ppd) in [
        (f64::NAN, DEFAULT_PPD),
        (f64::INFINITY, DEFAULT_PPD),
        (defaults.flip_mean_max, f64::NAN),
        (defaults.flip_mean_max, 0.0),
        (defaults.flip_mean_max, f64::MIN_POSITIVE),
        (defaults.flip_mean_max, f64::MAX),
    ] {
        let thresholds = ParityThresholds {
            flip_mean_max,
            ..defaults
        };
        let options = ParityEvalOptions {
            ppd,
            ..Default::default()
        };
        let result = evaluate_parity_directories_with_options(
            &captures.0.join("reference"),
            &captures.0.join("candidate"),
            &captures.0.join("out"),
            &thresholds,
            mode,
            &options,
        );
        assert!(result.is_err(), "flip_mean_max={flip_mean_max} ppd={ppd}");
        assert!(!captures.0.join("out/parity-report.json").exists());
    }
}
