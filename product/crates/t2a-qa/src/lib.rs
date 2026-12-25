pub mod color;
pub mod contact_sheet;
pub mod flip;
pub mod font;
pub mod gates;
pub mod magma;
pub mod metrics;
pub mod reference_size;
pub mod runner;
pub mod ssim;
pub mod turnaround;

pub const CRATE_NAME: &str = "t2a-qa";

pub fn crate_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub use color::{
    ciede2000, hunt_adjust, hyab_distance, linear_rgb_to_xyz_d65, linear_to_srgb, srgb_to_linear,
    srgb_u8_to_lab, srgb_u8_to_linear_rgb, xyz_d65_to_lab, xyz_d65_to_linear_rgb, xyz_to_ycxcz,
    ycxcz_to_xyz,
};
pub use contact_sheet::{render_contact_sheet, view_kind_label, ContactSheetView, BG_DARK_SLATE};
pub use flip::{compute_ldr_flip, compute_ldr_flip_with_ppd, FlipResult, DEFAULT_PPD};
pub use gates::{describe_failed_view, view_failures, view_passes_thresholds};
pub use magma::{magma_rgb, render_flip_magma, MAGMA_LUT};
pub use metrics::{
    compute_albedo_delta_e00, compute_silhouette_iou, compute_silhouette_iou_masks,
    compute_world_normal_error, detect_inverted_green_channel, extract_foreground_mask,
    extract_foreground_mask_rgba, percentile_f64, DeltaE00Stats, GreenChannelCheck,
    NormalErrorStats,
};
pub use reference_size::{reference_capture_size, require_reference_capture_size};
pub use runner::{
    evaluate_parity_directories, evaluate_parity_directories_with_options,
    evaluate_parity_document, read_parity_document, ParityEvalOptions,
    DEFAULT_LIGHTING_PROFILE,
};
pub use ssim::compute_ssim;
