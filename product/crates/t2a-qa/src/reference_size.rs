use std::path::Path;

use t2a_types::{ParityCameraViewKind, T2aError, T2aResult};

pub fn reference_capture_size(ref_dir: &Path) -> T2aResult<(u32, u32)> {
    let path = ref_dir.join("lit").join(ParityCameraViewKind::ALL[0].file_name());
    if !path.is_file() {
        return Err(T2aError::NotFound(format!(
            "missing parity pass image: {}",
            path.display()
        )));
    }
    image::image_dimensions(&path)
        .map_err(|err| T2aError::Qa(format!("failed to read {}: {err}", path.display())))
}

pub fn require_reference_capture_size(ref_dir: &Path, width: u32, height: u32) -> T2aResult<()> {
    let (ref_width, ref_height) = reference_capture_size(ref_dir)?;
    if (ref_width, ref_height) == (width, height) {
        return Ok(());
    }
    Err(T2aError::Qa(format!(
        "capture size {width}x{height} does not match the {ref_width}x{ref_height} reference views in '{}'; \
         capture at {ref_width} or regenerate the reference at {width}",
        ref_dir.display()
    )))
}
