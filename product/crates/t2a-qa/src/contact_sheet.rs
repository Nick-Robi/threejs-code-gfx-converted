use image::imageops::{self, FilterType};
use image::{Rgb, RgbImage};
use t2a_types::{ParityCameraViewKind, ParityComparisonMode, ParityReport, ParityViewMetrics};

use crate::font::{draw_rect_outline, draw_text, fill_rect, measure_text_width, GLYPH_H};

pub const BG_DARK_SLATE: [u8; 3] = [20, 24, 32];
const HEADER_BG: [u8; 3] = [15, 19, 26];
const CARD_BG: [u8; 3] = [28, 34, 46];
const DIVIDER_COLOR: [u8; 3] = [45, 55, 72];
const TILE_FRAME_COLOR: [u8; 3] = [51, 65, 85];
const TEXT_PRIMARY: [u8; 3] = [241, 245, 249];
const TEXT_SECONDARY: [u8; 3] = [148, 163, 184];
const PASS_BORDER: [u8; 3] = [34, 197, 94];
const PASS_BG: [u8; 3] = [20, 83, 45];
const PASS_TEXT: [u8; 3] = [220, 252, 231];
const FAIL_BORDER: [u8; 3] = [239, 68, 68];
const FAIL_BG: [u8; 3] = [127, 29, 29];
const FAIL_TEXT: [u8; 3] = [254, 226, 226];

const COLS: u32 = 2;
const OUTER_PAD: u32 = 16;
const COL_GAP: u32 = 16;
const ROW_GAP: u32 = 12;
const HEADER_H: u32 = 84;
const TILE_SIZE: u32 = 160;
const TILE_GAP: u32 = 6;
const CARD_PAD: u32 = 10;
const CARD_W: u32 = CARD_PAD * 2 + TILE_SIZE * 3 + TILE_GAP * 2;
const CARD_H: u32 = 246;

pub struct ContactSheetView<'a> {
    pub metrics: &'a ParityViewMetrics,
    pub ref_lit: &'a RgbImage,
    pub test_lit: &'a RgbImage,
    pub flip_magma: &'a RgbImage,
    pub passed: bool,
}

fn mode_label(mode: ParityComparisonMode) -> &'static str {
    match mode {
        ParityComparisonMode::SameRenderer => "same-renderer",
        ParityComparisonMode::CrossEngine => "cross-engine",
    }
}

pub fn view_kind_label(kind: ParityCameraViewKind) -> &'static str {
    match kind {
        ParityCameraViewKind::OrthoFront => "ortho-front",
        ParityCameraViewKind::OrthoBack => "ortho-back",
        ParityCameraViewKind::OrthoLeft => "ortho-left",
        ParityCameraViewKind::OrthoRight => "ortho-right",
        ParityCameraViewKind::OrthoTop => "ortho-top",
        ParityCameraViewKind::OrthoBottom => "ortho-bottom",
        ParityCameraViewKind::Persp000 => "persp-000",
        ParityCameraViewKind::Persp045 => "persp-045",
        ParityCameraViewKind::Persp090 => "persp-090",
        ParityCameraViewKind::Persp135 => "persp-135",
        ParityCameraViewKind::Persp180 => "persp-180",
        ParityCameraViewKind::Persp225 => "persp-225",
        ParityCameraViewKind::Persp270 => "persp-270",
        ParityCameraViewKind::Persp315 => "persp-315",
    }
}

pub fn render_contact_sheet(report: &ParityReport, views: &[ContactSheetView<'_>]) -> RgbImage {
    let rows = ((views.len() as u32).div_ceil(COLS)).max(1);
    let sheet_w = OUTER_PAD * 2 + CARD_W * COLS + COL_GAP * (COLS - 1);
    let sheet_h = HEADER_H + OUTER_PAD * 2 + CARD_H * rows + ROW_GAP * rows.saturating_sub(1);

    let mut canvas = RgbImage::from_pixel(sheet_w, sheet_h, Rgb(BG_DARK_SLATE));
    draw_header(&mut canvas, report, sheet_w);

    for (idx, view) in views.iter().enumerate() {
        let col = (idx as u32) % COLS;
        let row = (idx as u32) / COLS;
        let card_x = (OUTER_PAD + col * (CARD_W + COL_GAP)) as i32;
        let card_y = (HEADER_H + OUTER_PAD + row * (CARD_H + ROW_GAP)) as i32;
        draw_view_card(&mut canvas, card_x, card_y, view);
    }

    canvas
}

fn draw_badge(
    canvas: &mut RgbImage,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    passed: bool,
    scale: u32,
) {
    let (bg, border, fg, label) = if passed {
        (PASS_BG, PASS_BORDER, PASS_TEXT, "PASS")
    } else {
        (FAIL_BG, FAIL_BORDER, FAIL_TEXT, "FAIL")
    };
    fill_rect(canvas, x, y, w, h, bg);
    draw_rect_outline(canvas, x, y, w, h, 2, border);
    let tw = measure_text_width(label, scale);
    let th = GLYPH_H * scale;
    let tx = x + ((w.saturating_sub(tw)) / 2) as i32;
    let ty = y + ((h.saturating_sub(th)) / 2) as i32;
    draw_text(canvas, tx, ty, label, fg, scale);
}

fn draw_header(canvas: &mut RgbImage, report: &ParityReport, sheet_w: u32) {
    fill_rect(canvas, 0, 0, sheet_w, HEADER_H, HEADER_BG);
    fill_rect(canvas, 0, (HEADER_H - 2) as i32, sheet_w, 2, DIVIDER_COLOR);

    let title = format!(
        "Three2Asset Visual Parity QA | Mode: {} | Views: {}",
        mode_label(report.comparison_mode),
        report.view_count
    );
    draw_text(canvas, OUTER_PAD as i32, 14, &title, TEXT_PRIMARY, 2);

    let badge_w = 96;
    let badge_h = 30;
    let badge_x = (sheet_w - OUTER_PAD - badge_w) as i32;
    draw_badge(canvas, badge_x, 10, badge_w, badge_h, report.passed, 2);

    let agg = &report.aggregate;
    let stats_line = format!(
        "FLIP: {:.4} (max {:.4}) | IoU: {:.4} (min {:.4}) | dE00: {:.2} (p95 {:.2}) | SSIM: {:.4} (min {:.4}) | Norm: {:.2}\u{00B0} (p95 {:.2}\u{00B0})",
        agg.flip_mean,
        agg.flip_max_view,
        agg.silhouette_iou_mean,
        agg.silhouette_iou_min,
        agg.albedo_delta_e00_mean,
        agg.albedo_delta_e00_p95,
        agg.ssim_mean,
        agg.ssim_min,
        agg.world_normal_error_mean_deg,
        agg.world_normal_error_p95_deg,
    );
    draw_text(canvas, OUTER_PAD as i32, 46, &stats_line, TEXT_PRIMARY, 1);

    let t = &report.thresholds;
    let gates_line = format!(
        "Asset: {} | Lighting: {} | Gates: FLIP<{:.2} IoU>={:.2} dE00<{:.1}/{:.1} SSIM>={:.2} Norm<{:.1}/{:.1}\u{00B0}",
        report.asset_id,
        report.lighting_profile,
        t.flip_mean_max,
        t.silhouette_iou_min,
        t.albedo_delta_e00_mean_max,
        t.albedo_delta_e00_p95_max,
        t.ssim_min,
        t.world_normal_error_mean_deg_max,
        t.world_normal_error_p95_deg_max,
    );
    draw_text(canvas, OUTER_PAD as i32, 62, &gates_line, TEXT_SECONDARY, 1);
}

fn draw_view_card(canvas: &mut RgbImage, x: i32, y: i32, view: &ContactSheetView<'_>) {
    let border = if view.passed { PASS_BORDER } else { FAIL_BORDER };
    fill_rect(canvas, x, y, CARD_W, CARD_H, CARD_BG);
    draw_rect_outline(canvas, x, y, CARD_W, CARD_H, 2, border);

    let v = view.metrics;
    let header = format!(
        "VIEW {:02} | {}",
        v.view.index(),
        view_kind_label(v.view)
    );
    draw_text(canvas, x + CARD_PAD as i32, y + 10, &header, TEXT_PRIMARY, 1);
    draw_badge(
        canvas,
        x + (CARD_W - CARD_PAD - 44) as i32,
        y + 6,
        44,
        15,
        view.passed,
        1,
    );

    let labels = ["REF", "EXPORTED", "FLIP MAGMA"];
    let tiles = [view.ref_lit, view.test_lit, view.flip_magma];
    let label_y = y + 28;
    let tile_y = y + 40;

    for (i, (&label, &tile)) in labels.iter().zip(tiles.iter()).enumerate() {
        let tx = x + (CARD_PAD + (i as u32) * (TILE_SIZE + TILE_GAP)) as i32;
        let lw = measure_text_width(label, 1);
        let lx = tx + ((TILE_SIZE.saturating_sub(lw)) / 2) as i32;
        draw_text(canvas, lx, label_y, label, TEXT_SECONDARY, 1);
        blit_tile(canvas, tile, tx, tile_y);
        draw_rect_outline(canvas, tx, tile_y, TILE_SIZE, TILE_SIZE, 1, TILE_FRAME_COLOR);
    }

    let metrics_line = format!(
        "FLIP {:.4} | IoU {:.4} | dE00 {:.2} | SSIM {:.4} | Norm {:.2}\u{00B0} (p95 {:.2}\u{00B0})",
        v.flip_mean,
        v.silhouette_iou,
        v.albedo_delta_e00_mean,
        v.ssim,
        v.world_normal_error_mean_deg,
        v.world_normal_error_p95_deg,
    );
    draw_text(
        canvas,
        x + CARD_PAD as i32,
        tile_y + TILE_SIZE as i32 + 12,
        &metrics_line,
        TEXT_PRIMARY,
        1,
    );

    let p95_line = format!(
        "FLIP p95 {:.4} | dE00 p95 {:.2}",
        v.flip_p95, v.albedo_delta_e00_p95
    );
    draw_text(
        canvas,
        x + CARD_PAD as i32,
        tile_y + TILE_SIZE as i32 + 26,
        &p95_line,
        TEXT_SECONDARY,
        1,
    );
}

fn blit_tile(canvas: &mut RgbImage, src: &RgbImage, dst_x: i32, dst_y: i32) {
    if src.dimensions() == (TILE_SIZE, TILE_SIZE) {
        imageops::overlay(canvas, src, i64::from(dst_x), i64::from(dst_y));
    } else {
        let resized = imageops::resize(src, TILE_SIZE, TILE_SIZE, FilterType::Lanczos3);
        imageops::overlay(canvas, &resized, i64::from(dst_x), i64::from(dst_y));
    }
}
