use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use image::{Rgb, RgbImage, Rgba, RgbaImage};
use t2a_ir::validate_parity_report;
use t2a_qa::{
    ciede2000, compute_ldr_flip, compute_ssim, detect_inverted_green_channel,
    evaluate_parity_directories, extract_foreground_mask_rgba, magma_rgb, BG_DARK_SLATE,
};
use t2a_types::{ParityCameraViewKind, ParityComparisonMode, ParityReport, ParityThresholds};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(tag: &str) -> Self {
        let id = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("t2a_qa_{tag}_{}_{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp test dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Copy)]
struct SyntheticSpec {
    size: u32,
    shift_x: i32,
    color_delta: [i16; 3],
    invert_normal_green: bool,
    opaque_alpha_bg: bool,
}

impl Default for SyntheticSpec {
    fn default() -> Self {
        Self {
            size: 48,
            shift_x: 0,
            color_delta: [0, 0, 0],
            invert_normal_green: false,
            opaque_alpha_bg: false,
        }
    }
}

fn clamp_u8(v: i16) -> u8 {
    v.clamp(0, 255) as u8
}

fn render_synthetic_view(
    view_idx: usize,
    spec: SyntheticSpec,
) -> (RgbImage, RgbaImage, RgbImage, RgbImage) {
    let s = spec.size;
    let cx = (s as f64) * 0.5 + (spec.shift_x as f64);
    let cy = (s as f64) * 0.5;
    let r = (s as f64) * 0.36;
    let phase = (view_idx as f64) * 0.25;
    let bg_a = if spec.opaque_alpha_bg { 255 } else { 0 };

    let mut lit = RgbImage::from_pixel(s, s, Rgb([26, 30, 38]));
    let mut alpha = RgbaImage::from_pixel(s, s, Rgba([0, 0, 0, bg_a]));
    let mut albedo = RgbImage::from_pixel(s, s, Rgb([0, 0, 0]));
    let mut normal = RgbImage::from_pixel(s, s, Rgb([128, 128, 255]));

    for y in 0..s {
        for x in 0..s {
            let dx = (x as f64 + 0.5 - cx) / r;
            let dy = (y as f64 + 0.5 - cy) / r;
            let d2 = dx * dx + dy * dy;
            if d2 > 1.0 {
                continue;
            }
            let nz = (1.0 - d2).sqrt();
            let (nx, ny) = (dx, -dy);
            let len = (nx * nx + ny * ny + nz * nz).sqrt();
            let (ux, uy, uz) = (nx / len, ny / len, nz / len);

            let base = [
                (145.0 + 35.0 * (phase + ux * 2.0).sin()) as i16,
                (115.0 + 30.0 * (phase + uy * 2.0).cos()) as i16,
                (95.0 + 25.0 * uz) as i16,
            ];
            let alb = [
                clamp_u8(base[0] + spec.color_delta[0]),
                clamp_u8(base[1] + spec.color_delta[1]),
                clamp_u8(base[2] + spec.color_delta[2]),
            ];
            let ndl = (ux * 0.4 + uy * 0.55 + uz * 0.73).clamp(0.15, 1.0);
            let lit_px = [
                clamp_u8((f64::from(alb[0]) * ndl) as i16),
                clamp_u8((f64::from(alb[1]) * ndl) as i16),
                clamp_u8((f64::from(alb[2]) * ndl) as i16),
            ];
            let ny_enc = if spec.invert_normal_green { -uy } else { uy };
            let norm_px = [
                ((ux * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8,
                ((ny_enc * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8,
                ((uz * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8,
            ];

            lit.put_pixel(x, y, Rgb(lit_px));
            alpha.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            albedo.put_pixel(x, y, Rgb(alb));
            normal.put_pixel(x, y, Rgb(norm_px));
        }
    }
    (lit, alpha, albedo, normal)
}

fn write_synthetic_suite(root: &Path, spec: SyntheticSpec) {
    for pass in ["lit", "alpha", "albedo", "normal"] {
        fs::create_dir_all(root.join(pass)).expect("create pass dir");
    }
    for view in ParityCameraViewKind::ALL {
        let name = view.file_name();
        let (lit, alpha, albedo, normal) = render_synthetic_view(view.index(), spec);
        lit.save(root.join("lit").join(&name)).expect("save lit");
        alpha.save(root.join("alpha").join(&name)).expect("save alpha");
        albedo.save(root.join("albedo").join(&name)).expect("save albedo");
        normal.save(root.join("normal").join(&name)).expect("save normal");
    }
}

fn snapshot_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path.strip_prefix(root).expect("strip").to_string_lossy().replace('\\', "/");
                out.insert(rel, fs::read(&path).expect("read file"));
            }
        }
    }
    out
}

fn run_pair(tag: &str, ref_spec: SyntheticSpec, test_spec: SyntheticSpec) -> (TempDirGuard, ParityReport) {
    let tmp = TempDirGuard::new(tag);
    write_synthetic_suite(&tmp.path().join("ref"), ref_spec);
    write_synthetic_suite(&tmp.path().join("test"), test_spec);
    let t = ParityThresholds::for_mode(ParityComparisonMode::SameRenderer);
    let report = evaluate_parity_directories(
        &tmp.path().join("ref"),
        &tmp.path().join("test"),
        &tmp.path().join("out"),
        &t,
        ParityComparisonMode::SameRenderer,
    )
    .expect("evaluate suite");
    (tmp, report)
}

#[test]
fn ciede2000_matches_sharma_wu_dalal_2005_table1_pairs() {
    let cases = [
        ([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485], 2.0425),
        ([50.0, 3.1571, -77.2803], [50.0, 0.0, -82.7485], 2.8615),
        ([50.0, 2.8361, -74.0200], [50.0, 0.0, -82.7485], 3.4412),
        ([50.0, -1.3802, -84.2814], [50.0, 0.0, -82.7485], 1.0000),
        ([50.0, 2.5000, 0.0000], [73.0, 25.0, -18.0], 27.1492),
    ];
    for (lab1, lab2, expected) in cases {
        let got = ciede2000(lab1, lab2);
        assert!((got - expected).abs() < 1e-3, "dE00={got}, expected={expected}");
        assert!((got - ciede2000(lab2, lab1)).abs() < 1e-9);
    }
    assert!(ciede2000([50.0, 0.0, 0.0], [50.0, 0.0, 0.0]).abs() < 1e-12);
    assert_eq!(magma_rgb(0.0), [0, 0, 4]);
    assert_eq!(magma_rgb(1.0), [252, 253, 191]);
}

#[test]
fn identical_14_view_suite_passes_all_gates_and_preserves_inputs() {
    let tmp = TempDirGuard::new("identical");
    let (ref_dir, test_dir, out_dir) = (tmp.path().join("ref"), tmp.path().join("test"), tmp.path().join("out"));
    write_synthetic_suite(&ref_dir, SyntheticSpec::default());
    write_synthetic_suite(&test_dir, SyntheticSpec::default());
    let (ref_before, test_before) = (snapshot_tree(&ref_dir), snapshot_tree(&test_dir));
    let t = ParityThresholds::for_mode(ParityComparisonMode::SameRenderer);
    let mode = ParityComparisonMode::SameRenderer;
    let report = evaluate_parity_directories(&ref_dir, &test_dir, &out_dir, &t, mode).expect("eval");

    assert!(report.passed, "failures: {:?}", report.failed_reasons);
    assert_eq!(report.view_count, 14);
    assert!(validate_parity_report(&report).ok);
    assert!(report.aggregate.flip_mean.abs() < 1e-9);
    assert!((report.aggregate.silhouette_iou_mean - 1.0).abs() < 1e-9);
    assert!(report.aggregate.albedo_delta_e00_mean.abs() < 1e-9);
    assert!((report.aggregate.ssim_mean - 1.0).abs() < 1e-9);
    assert!(report.aggregate.world_normal_error_mean_deg.abs() < 1e-9);
    assert!(report.aggregate.world_normal_error_p95_deg.abs() < 1e-9);

    let sheet = image::open(out_dir.join("qa-contact-sheet.png")).expect("sheet").to_rgb8();
    assert!(sheet.width() >= 1000 && sheet.height() >= 1800);
    assert_eq!(sheet.get_pixel(4, sheet.height() - 4).0, BG_DARK_SLATE);
    for idx in 0..14 {
        let hm = image::open(out_dir.join("heatmaps").join(format!("view_{idx:02}_flip_magma.png")))
            .expect("hm")
            .to_rgb8();
        assert_eq!(hm.dimensions(), (48, 48));
        assert_eq!(hm.get_pixel(24, 24).0, [0, 0, 4]);
    }
    let parsed: ParityReport = serde_json::from_str(
        &fs::read_to_string(out_dir.join("parity-report.json")).expect("json"),
    )
    .expect("parse");
    assert_eq!(parsed.view_count, 14);
    assert!(parsed.passed);

    for bad_out in [&ref_dir, &ref_dir.join("nested/out"), &test_dir.join("child")] {
        assert!(evaluate_parity_directories(&ref_dir, &test_dir, bad_out, &t, mode).is_err());
    }
    assert_eq!(ref_before, snapshot_tree(&ref_dir), "ref_dir mutated");
    assert_eq!(test_before, snapshot_tree(&test_dir), "test_dir mutated");
}

#[test]
fn inverted_green_normal_channel_is_detected_and_fails_normal_gate() {
    let (_, ref_alpha, _, ref_norm) = render_synthetic_view(0, SyntheticSpec::default());
    let spec = SyntheticSpec { invert_normal_green: true, ..SyntheticSpec::default() };
    let (_, test_alpha, _, test_norm) = render_synthetic_view(0, spec);
    let check = detect_inverted_green_channel(
        &ref_norm,
        &test_norm,
        &extract_foreground_mask_rgba(&ref_alpha),
        &extract_foreground_mask_rgba(&test_alpha),
    )
    .expect("green check");
    assert!(check.inverted_green_detected && check.mean_deg > 10.0 && check.mean_deg_flipped < 1.0);

    let (_tmp, report) = run_pair("normal_flip", SyntheticSpec::default(), spec);
    assert!(!report.passed);
    assert!(report.aggregate.world_normal_error_mean_deg >= 2.0);
    assert!(report.aggregate.world_normal_error_p95_deg >= 5.0);
    assert!(report.failed_reasons.iter().any(|r| r.contains("inverted DirectX -Y green normal channel")));
}

#[test]
fn opaque_rgba_white_on_black_alpha_masks_and_shifts_enforce_iou_and_color_gates() {
    let empty_black = RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 255]));
    assert!(extract_foreground_mask_rgba(&empty_black).iter().all(|&v| !v));

    let mut aa_opaque = RgbaImage::from_pixel(4, 1, Rgba([0, 0, 0, 255]));
    aa_opaque.put_pixel(1, 0, Rgba([127, 127, 127, 255]));
    aa_opaque.put_pixel(2, 0, Rgba([128, 128, 128, 255]));
    aa_opaque.put_pixel(3, 0, Rgba([255, 255, 255, 255]));
    assert_eq!(extract_foreground_mask_rgba(&aa_opaque), vec![false, false, true, true]);

    let opaque_ref = SyntheticSpec { opaque_alpha_bg: true, ..SyntheticSpec::default() };
    let (_tmp_ok, ok_opaque) = run_pair("opaque_ok", opaque_ref, opaque_ref);
    assert!(ok_opaque.passed && (ok_opaque.aggregate.silhouette_iou_mean - 1.0).abs() < 1e-9);

    let opaque_shift = SyntheticSpec { shift_x: 4, opaque_alpha_bg: true, ..SyntheticSpec::default() };
    let (_tmp_oshift, oshift) = run_pair("opaque_shift", opaque_ref, opaque_shift);
    assert!(!oshift.passed && oshift.aggregate.silhouette_iou_mean < 0.99);
    assert!(oshift.failed_reasons.iter().any(|r| r.contains("silhouette IoU")));

    let (_tmp_iou, iou_rep) = run_pair(
        "iou_shift",
        SyntheticSpec::default(),
        SyntheticSpec { shift_x: 4, ..SyntheticSpec::default() },
    );
    assert!(!iou_rep.passed && iou_rep.aggregate.silhouette_iou_mean < 0.99);

    let color_spec = SyntheticSpec { color_delta: [70, -55, 65], ..SyntheticSpec::default() };
    let (tmp_col, col_rep) = run_pair("color_shift", SyntheticSpec::default(), color_spec);
    assert!(!col_rep.passed);
    assert!(col_rep.aggregate.albedo_delta_e00_mean >= 1.5 && col_rep.aggregate.albedo_delta_e00_p95 >= 3.0);
    assert!(col_rep.aggregate.flip_mean >= 0.05);
    assert!(col_rep.failed_reasons.iter().any(|r| r.contains("FLIP")));
    assert!(col_rep.failed_reasons.iter().any(|r| r.contains("dE00")));

    let hm = image::open(tmp_col.path().join("out/heatmaps/view_00_flip_magma.png")).expect("hm").to_rgb8();
    assert!(hm.get_pixel(24, 24).0[0] > 50);

    let (ref_lit, _, _, _) = render_synthetic_view(0, SyntheticSpec::default());
    let (test_lit, _, _, _) = render_synthetic_view(0, color_spec);
    let flip = compute_ldr_flip(&ref_lit, &test_lit).expect("flip");
    let ssim = compute_ssim(&ref_lit, &test_lit).expect("ssim");
    assert!(flip.mean > 0.05 && flip.mean <= 1.0 && ssim < 0.96);
}
