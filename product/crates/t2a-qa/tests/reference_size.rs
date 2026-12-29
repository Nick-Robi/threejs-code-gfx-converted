use std::fs;
use std::path::PathBuf;

use image::{Rgb, RgbImage};
use t2a_qa::{reference_capture_size, require_reference_capture_size};
use t2a_types::{ParityCameraViewKind as Camera, T2aError};

fn reference_dir(name: &str, size: Option<(u32, u32)>) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("reference-size-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("lit")).unwrap();
    if let Some((width, height)) = size {
        RgbImage::from_pixel(width, height, Rgb([110, 140, 160]))
            .save(dir.join("lit").join(Camera::ALL[0].file_name()))
            .unwrap();
    }
    dir
}

#[test]
fn a_matching_capture_size_is_accepted() {
    let dir = reference_dir("match", Some((1024, 1024)));
    assert_eq!(reference_capture_size(&dir).unwrap(), (1024, 1024));
    require_reference_capture_size(&dir, 1024, 1024).unwrap();
}

#[test]
fn a_differing_capture_size_names_both_sizes_and_the_reference_directory() {
    let dir = reference_dir("differ", Some((1024, 1024)));
    for (width, height) in [(512, 512), (1024, 512), (512, 1024), (2048, 2048)] {
        let err = require_reference_capture_size(&dir, width, height).unwrap_err();
        assert!(matches!(err, T2aError::Qa(_)), "{err:?}");
        let text = err.to_string();
        assert!(text.contains(&format!("capture size {width}x{height}")), "{text}");
        assert!(text.contains("1024x1024 reference views"), "{text}");
        assert!(text.contains(&dir.display().to_string()), "{text}");
    }
    let wide = reference_dir("wide", Some((1024, 512)));
    assert!(require_reference_capture_size(&wide, 1024, 1024).is_err());
    require_reference_capture_size(&wide, 1024, 512).unwrap();
}

#[test]
fn a_reference_without_its_first_view_is_reported_as_missing() {
    let dir = reference_dir("missing", None);
    let err = require_reference_capture_size(&dir, 512, 512).unwrap_err();
    assert!(matches!(err, T2aError::NotFound(_)), "{err:?}");
    fs::write(dir.join("lit").join(Camera::ALL[0].file_name()), b"not a png").unwrap();
    let err = require_reference_capture_size(&dir, 512, 512).unwrap_err();
    assert!(matches!(err, T2aError::Qa(_)), "{err:?}");
}
