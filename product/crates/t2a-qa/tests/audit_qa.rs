use std::{fs, path::Path};

use image::RgbImage;
use t2a_qa::{
    compute_ldr_flip_with_ppd, evaluate_parity_directories,
    turnaround::{
        compose_turnaround_sheet, JointMarker2D, SkeletonOverlay2D, TurnaroundSheetConfig,
        TurnaroundViews,
    },
    DEFAULT_PPD,
};
use t2a_types::{ParityComparisonMode, ParityThresholds, T2aError};

#[test]
fn overlapping_captures_fail_before_reading_passes() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("qa-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let reference = root.join("reference");
    let nested = reference.join("nested");
    let candidate = root.join("candidate");
    fs::create_dir_all(&nested).unwrap();
    fs::create_dir(&candidate).unwrap();
    let mode = ParityComparisonMode::SameRenderer;
    let compare = |a: &Path, b: &Path| {
        evaluate_parity_directories(a, b, &root, &ParityThresholds::for_mode(mode), mode)
    };
    assert!(matches!(
        compare(&reference, &candidate),
        Err(T2aError::NotFound(_))
    ));
    for (a, b) in [
        (&reference, &nested.join("..")),
        (&reference, &nested),
        (&nested, &reference),
    ] {
        assert!(
            matches!(compare(a, b), Err(T2aError::Qa(message)) if message.contains("disjoint"))
        );
    }
    assert!(!root.join("parity-report.json").exists());
    fs::remove_dir(&nested).unwrap();
    fs::remove_dir(&reference).unwrap();
    fs::remove_dir(&candidate).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
fn custom_flip_rejects_impossible_kernels() {
    let px = RgbImage::new(1, 1);
    for ppd in [DEFAULT_PPD, DEFAULT_PPD * 4.0, 1024.0] {
        assert_eq!(compute_ldr_flip_with_ppd(&px, &px, ppd).unwrap().mean, 0.);
    }
    for ppd in [
        1e30,
        f64::MAX,
        f64::MIN_POSITIVE,
        1e-153,
        f64::from(u32::MAX),
    ] {
        assert!(matches!(
            compute_ldr_flip_with_ppd(&px, &px, ppd),
            Err(T2aError::Qa(_))
        ));
    }
}

#[test]
fn side_joints_mirror_on_opposite_views() {
    let cfg = TurnaroundSheetConfig {
        head_tile_size: 64,
        body_tile_width: 101,
        body_tile_height: 129,
        side_skeleton: Some(SkeletonOverlay2D {
            joints: vec![JointMarker2D {
                x_norm: 0.18,
                y_norm: 0.5,
            }],
            bones: vec![],
        }),
        ..Default::default()
    };
    let sheet = compose_turnaround_sheet(&TurnaroundViews::default(), &cfg);
    let y = 76 + 20 + 40 + 64 + 22 + 40 + 64;
    let joint = [250, 204, 21];
    assert_eq!(sheet.get_pixel(144 + 113 + 18, y).0, joint);
    assert_eq!(sheet.get_pixel(144 + 226 + 82, y).0, joint);
    assert_ne!(sheet.get_pixel(144 + 226 + 18, y).0, joint);
}

#[test]
fn unknown_topology_is_neither_measured_clean_nor_a_measured_defect() {
    let mut cfg = TurnaroundSheetConfig::default();
    let badge = |cfg: &TurnaroundSheetConfig| {
        let sheet = compose_turnaround_sheet(&TurnaroundViews::default(), cfg);
        sheet.get_pixel(sheet.width() - 21, 37).0
    };
    cfg.metadata.degenerate_faces = 0;
    cfg.metadata.non_manifold_edges = 0;
    assert_eq!(badge(&cfg), [52, 211, 153]);
    cfg.metadata.degenerate_faces = 1;
    assert_eq!(badge(&cfg), [248, 113, 113]);
    cfg.metadata.degenerate_faces = u32::MAX;
    cfg.metadata.non_manifold_edges = u32::MAX;
    assert_eq!(badge(&cfg), [203, 213, 225]);
}
