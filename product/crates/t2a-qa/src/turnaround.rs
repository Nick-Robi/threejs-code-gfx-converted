use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::Path;

use image::imageops::{self, FilterType};
use image::{ImageFormat, Rgb, RgbImage, RgbaImage};
use t2a_types::{ParityCameraViewKind, T2aError, T2aResult};

use crate::font::{draw_rect_outline, draw_text, fill_rect, measure_text_width, GLYPH_H};
use crate::metrics::{compute_silhouette_iou_masks, extract_foreground_mask_rgba};

const BG_CANVAS: [u8; 3] = [18, 22, 30]; const BG_HEADER: [u8; 3] = [12, 16, 23];
const BG_PANEL: [u8; 3] = [26, 32, 43]; const BG_RULER: [u8; 3] = [20, 25, 35];
const BORDER: [u8; 3] = [56, 68, 88]; const GUIDE_LINE: [u8; 3] = [68, 92, 126];
const GUIDE_SOLE: [u8; 3] = [110, 146, 196]; const TICK_COLOR: [u8; 3] = [148, 163, 184];
const TEXT_PRIMARY: [u8; 3] = [241, 245, 249]; const TEXT_MUTED: [u8; 3] = [148, 163, 184];
const STATUS_OK: [u8; 3] = [34, 197, 94]; const STATUS_WARN: [u8; 3] = [239, 68, 68];
const BONE_COLOR: [u8; 3] = [56, 189, 248]; const JOINT_CORE: [u8; 3] = [250, 204, 21];
const JOINT_RING: [u8; 3] = [15, 23, 42]; const DIFF_BOTH: [u8; 3] = [230, 236, 244];
const DIFF_CYAN: [u8; 3] = [0, 224, 240]; const DIFF_RED: [u8; 3] = [240, 56, 68];
const OUTER_PAD: u32 = 20; const HEADER_H: u32 = 76; const SECTION_LABEL_H: u32 = 22;
const VIEW_LABEL_H: u32 = 18; const RULER_W: u32 = 112; const VIEW_GAP: u32 = 12;
const ROW_GAP: u32 = 22; const SWATCH_STRIP_H: u32 = 72;

#[derive(Debug, Clone)]
pub struct TurnaroundMetadata {
    pub title: String,
    pub height_cm: f64,
    pub head_ratio: f64,
    pub triangle_count: u32,
    pub bone_count: u32,
    pub degenerate_faces: u32,
    pub non_manifold_edges: u32,
}

impl Default for TurnaroundMetadata {
    fn default() -> Self {
        Self { title: "Three2Asset Calibrated Character".into(), height_cm: 168.0, head_ratio: 6.55, triangle_count: 11_420, bone_count: 54, degenerate_faces: 0, non_manifold_edges: 0 }
    }
}

#[derive(Debug, Clone)]
pub struct AnatomicalLandmark { pub label: String, pub height_fraction: f64 }

#[derive(Debug, Clone, Copy)]
pub struct JointMarker2D { pub x_norm: f32, pub y_norm: f32 }

#[derive(Debug, Clone, Default)]
pub struct SkeletonOverlay2D { pub joints: Vec<JointMarker2D>, pub bones: Vec<(usize, usize)> }

#[derive(Debug, Clone)]
pub struct PaletteSwatch { pub name: String, pub rgb: [u8; 3] }

#[derive(Debug, Clone)]
pub struct TurnaroundSheetConfig {
    pub metadata: TurnaroundMetadata,
    pub head_tile_size: u32,
    pub body_tile_width: u32,
    pub body_tile_height: u32,
    pub landmarks: Vec<AnatomicalLandmark>,
    pub front_skeleton: Option<SkeletonOverlay2D>,
    pub side_skeleton: Option<SkeletonOverlay2D>,
    pub palette: Vec<PaletteSwatch>,
}

impl Default for TurnaroundSheetConfig {
    fn default() -> Self {
        Self { metadata: TurnaroundMetadata::default(), head_tile_size: 240, body_tile_width: 240, body_tile_height: 440, landmarks: default_anatomical_landmarks(), front_skeleton: None, side_skeleton: None, palette: Vec::new() }
    }
}

#[derive(Debug, Clone, Default)]
pub struct TurnaroundViews {
    pub head_front: Option<RgbImage>,
    pub head_left: Option<RgbImage>,
    pub head_right: Option<RgbImage>,
    pub head_back: Option<RgbImage>,
    pub body_front: Option<RgbImage>,
    pub body_left: Option<RgbImage>,
    pub body_right: Option<RgbImage>,
    pub body_back: Option<RgbImage>,
}

impl TurnaroundViews {
    pub fn from_parity_views(views: &BTreeMap<ParityCameraViewKind, RgbImage>) -> Self {
        let body_front = views.get(&ParityCameraViewKind::OrthoFront).cloned();
        let body_left = views.get(&ParityCameraViewKind::OrthoLeft).cloned();
        let body_right = views.get(&ParityCameraViewKind::OrthoRight).cloned();
        let body_back = views.get(&ParityCameraViewKind::OrthoBack).cloned();
        Self {
            head_front: body_front.as_ref().map(crop_head_region),
            head_left: body_left.as_ref().map(crop_head_region),
            head_right: body_right.as_ref().map(crop_head_region),
            head_back: body_back.as_ref().map(crop_head_region),
            body_front,
            body_left,
            body_right,
            body_back,
        }
    }

    fn resolved_heads(&self) -> [Option<RgbImage>; 4] {
        [
            self.head_front.clone().or_else(|| self.body_front.as_ref().map(crop_head_region)),
            self.head_left.clone().or_else(|| self.body_left.as_ref().map(crop_head_region)),
            self.head_right.clone().or_else(|| self.body_right.as_ref().map(crop_head_region)),
            self.head_back.clone().or_else(|| self.body_back.as_ref().map(crop_head_region)),
        ]
    }
}

#[derive(Debug, Clone)]
pub struct SilhouetteDiffResult {
    pub image: RgbImage,
    pub iou: f64,
    pub intersection_pixels: u64,
    pub union_pixels: u64,
    pub ref_only_pixels: u64,
    pub test_only_pixels: u64,
}

#[derive(Clone, Copy)]
struct RowLayout { grid_x: u32, sec_y: u32, tile_w: u32, tile_h: u32, span_w: u32 }

pub fn default_anatomical_landmarks() -> Vec<AnatomicalLandmark> {
    [
        ("Crown", 1.0), ("Eyeline", 150.9 / 168.0), ("Chin", 142.3 / 168.0),
        ("Shoulder", 138.8 / 168.0), ("Waist", 110.8 / 168.0), ("Hips", 95.5 / 168.0),
        ("Knee", 56.7 / 168.0), ("Ankle", 12.3 / 168.0), ("Sole", 0.0),
    ]
    .into_iter()
    .map(|(l, f)| AnatomicalLandmark { label: l.into(), height_fraction: f })
    .collect()
}

pub fn crop_head_region(body: &RgbImage) -> RgbImage {
    let (w, h) = body.dimensions();
    if w == 0 || h == 0 { return RgbImage::from_pixel(1, 1, Rgb(BG_PANEL)); }
    let crop_h = ((h as f64) * 0.28).round().max(1.0) as u32;
    let crop_w = crop_h.min(w);
    imageops::crop_imm(body, w.saturating_sub(crop_w) / 2, 0, crop_w, crop_h.min(h)).to_image()
}

pub fn compose_turnaround_sheet(views: &TurnaroundViews, cfg: &TurnaroundSheetConfig) -> RgbImage {
    let head_h = cfg.head_tile_size.max(64);
    let body_h = cfg.body_tile_height.max(128);
    let tile_w = head_h.max(cfg.body_tile_width.max(64));
    let span_w = tile_w * 4 + VIEW_GAP * 3;
    let sheet_w = OUTER_PAD * 2 + RULER_W + VIEW_GAP + span_w;
    let swatch_h = if cfg.palette.is_empty() { 0 } else { SWATCH_STRIP_H };
    let head_row_h = SECTION_LABEL_H + VIEW_LABEL_H + head_h;
    let body_row_h = SECTION_LABEL_H + VIEW_LABEL_H + body_h;
    let sheet_h = HEADER_H + OUTER_PAD * 2 + head_row_h + ROW_GAP + body_row_h
        + if swatch_h > 0 { ROW_GAP + swatch_h } else { 0 };
    let mut canvas = RgbImage::from_pixel(sheet_w, sheet_h, Rgb(BG_CANVAS));
    draw_header_bar(&mut canvas, &cfg.metadata, sheet_w);
    let grid_x = OUTER_PAD + RULER_W + VIEW_GAP;
    let head_y = HEADER_H + OUTER_PAD;
    draw_head_row(&mut canvas, views, cfg, RowLayout { grid_x, sec_y: head_y, tile_w, tile_h: head_h, span_w });
    let body_y = head_y + head_row_h + ROW_GAP;
    draw_body_row(&mut canvas, views, cfg, RowLayout { grid_x, sec_y: body_y, tile_w, tile_h: body_h, span_w });
    if swatch_h > 0 {
        draw_palette_strip(&mut canvas, &cfg.palette, OUTER_PAD, body_y + body_row_h + ROW_GAP, sheet_w - OUTER_PAD * 2);
    }
    canvas
}

pub fn compose_turnaround_sheet_png(views: &TurnaroundViews, cfg: &TurnaroundSheetConfig) -> T2aResult<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    compose_turnaround_sheet(views, cfg)
        .write_to(&mut buf, ImageFormat::Png)
        .map_err(|e| T2aError::Qa(format!("failed encoding turnaround PNG: {e}")))?;
    Ok(buf.into_inner())
}

pub fn write_turnaround_sheet_png(path: &Path, views: &TurnaroundViews, cfg: &TurnaroundSheetConfig) -> T2aResult<RgbImage> {
    let img = compose_turnaround_sheet(views, cfg);
    img.save(path).map_err(|e| T2aError::Qa(format!("failed saving {}: {e}", path.display())))?;
    Ok(img)
}

pub fn compose_silhouette_diff(ref_rgba: &RgbaImage, test_rgba: &RgbaImage) -> T2aResult<SilhouetteDiffResult> {
    let (w, h) = ref_rgba.dimensions();
    if (w, h) != test_rgba.dimensions() {
        return Err(T2aError::Qa(format!("silhouette diff dimension mismatch: {:?} vs {:?}", (w, h), test_rgba.dimensions())));
    }
    let (ref_mask, test_mask) = (extract_foreground_mask_rgba(ref_rgba), extract_foreground_mask_rgba(test_rgba));
    let iou = compute_silhouette_iou_masks(&ref_mask, &test_mask)?;
    let mut image = RgbImage::from_pixel(w, h, Rgb(BG_CANVAS));
    let (mut inter, mut uni, mut ref_only, mut test_only) = (0u64, 0u64, 0u64, 0u64);
    for py in 0..h {
        for px in 0..w {
            let idx = (py as usize) * (w as usize) + (px as usize);
            let color = match (ref_mask[idx], test_mask[idx]) {
                (true, true) => { inter += 1; uni += 1; DIFF_BOTH }
                (true, false) => { ref_only += 1; uni += 1; DIFF_CYAN }
                (false, true) => { test_only += 1; uni += 1; DIFF_RED }
                (false, false) => BG_CANVAS,
            };
            image.put_pixel(px, py, Rgb(color));
        }
    }
    if w >= 120 && h >= 28 {
        fill_rect(&mut image, 0, (h - 20) as i32, w, 20, BG_HEADER);
        draw_text(&mut image, 6, (h - 14) as i32, &format!("IoU {:.4} | CYAN:REF RED:CAND", iou), TEXT_PRIMARY, 1);
    }
    Ok(SilhouetteDiffResult { image, iou, intersection_pixels: inter, union_pixels: uni, ref_only_pixels: ref_only, test_only_pixels: test_only })
}

fn draw_header_bar(canvas: &mut RgbImage, m: &TurnaroundMetadata, sheet_w: u32) {
    fill_rect(canvas, 0, 0, sheet_w, HEADER_H, BG_HEADER);
    fill_rect(canvas, 0, (HEADER_H - 2) as i32, sheet_w, 2, BORDER);
    draw_text(canvas, OUTER_PAD as i32, 12, &m.title, TEXT_PRIMARY, 2);
    let metrics = format!("Height: {:.1} cm | Head Ratio: {:.2}H | Tris: {} | Bones: {}", m.height_cm, m.head_ratio, m.triangle_count, m.bone_count);
    draw_text(canvas, OUTER_PAD as i32, 42, &metrics, TEXT_MUTED, 1);
    let topo = format!("Topology: {} deg / {} non-manifold", m.degenerate_faces, m.non_manifold_edges);
    let badge_w = measure_text_width(&topo, 1) + 18;
    let badge_x = sheet_w.saturating_sub(OUTER_PAD + badge_w) as i32;
    let accent = if m.degenerate_faces == 0 && m.non_manifold_edges == 0 { STATUS_OK } else { STATUS_WARN };
    fill_rect(canvas, badge_x, 34, badge_w, 20, BG_PANEL);
    draw_rect_outline(canvas, badge_x, 34, badge_w, 20, 1, accent);
    draw_text(canvas, badge_x + 9, 41, &topo, accent, 1);
}

fn draw_head_row(canvas: &mut RgbImage, views: &TurnaroundViews, cfg: &TurnaroundSheetConfig, l: RowLayout) {
    let head_mm = if cfg.metadata.head_ratio > 0.1 { (cfg.metadata.height_cm * 10.0) / cfg.metadata.head_ratio } else { 257.0 };
    draw_text(canvas, OUTER_PAD as i32, l.sec_y as i32, &format!("HEAD 4-VIEW ORTHOGRAPHIC CALIBRATION ({:.0} mm)", head_mm.round()), TEXT_PRIMARY, 1);
    let tile_y = l.sec_y + SECTION_LABEL_H + VIEW_LABEL_H;
    fill_rect(canvas, OUTER_PAD as i32, tile_y as i32, RULER_W, l.tile_h, BG_RULER);
    draw_rect_outline(canvas, OUTER_PAD as i32, tile_y as i32, RULER_W, l.tile_h, 1, BORDER);
    let heads = views.resolved_heads();
    for (i, (label, img)) in ["HEAD FRONT", "HEAD LEFT", "HEAD RIGHT", "HEAD BACK"].iter().zip(heads.iter()).enumerate() {
        draw_view_panel(canvas, l.grid_x + (i as u32) * (l.tile_w + VIEW_GAP), l.sec_y + SECTION_LABEL_H, l.tile_w, l.tile_h, label, img.as_ref());
    }
    let ticks = [(0.0, format!("{:.0} mm", head_mm.round())), (1.0 - 171.0 / 257.0, format!("{:.0} mm", (head_mm * 171.0 / 257.0).round())), (1.0, "0 mm".into())];
    for (frac, label) in ticks {
        let y = (tile_y as f64 + frac * (l.tile_h.saturating_sub(1) as f64)).round() as u32;
        fill_rect(canvas, (OUTER_PAD + RULER_W - 14) as i32, y as i32, 14, 1, TICK_COLOR);
        draw_dashed_hline(canvas, l.grid_x, y, l.span_w, GUIDE_LINE);
        let ty = (y as i32 - (GLYPH_H as i32 / 2)).clamp(tile_y as i32 + 2, (tile_y + l.tile_h - GLYPH_H - 2) as i32);
        draw_text(canvas, (OUTER_PAD + 6) as i32, ty, &label, TICK_COLOR, 1);
    }
}

fn draw_body_row(canvas: &mut RgbImage, views: &TurnaroundViews, cfg: &TurnaroundSheetConfig, l: RowLayout) {
    draw_text(canvas, OUTER_PAD as i32, l.sec_y as i32, &format!("FULL-BODY 4-VIEW ORTHOGRAPHIC CALIBRATION ({:.1} cm)", cfg.metadata.height_cm), TEXT_PRIMARY, 1);
    let tile_y = l.sec_y + SECTION_LABEL_H + VIEW_LABEL_H;
    fill_rect(canvas, OUTER_PAD as i32, tile_y as i32, RULER_W, l.tile_h, BG_RULER);
    draw_rect_outline(canvas, OUTER_PAD as i32, tile_y as i32, RULER_W, l.tile_h, 1, BORDER);
    let bodies = [&views.body_front, &views.body_left, &views.body_right, &views.body_back];
    for (i, (label, img)) in ["FRONT", "LEFT", "RIGHT", "BACK"].iter().zip(bodies.iter()).enumerate() {
        draw_view_panel(canvas, l.grid_x + (i as u32) * (l.tile_w + VIEW_GAP), l.sec_y + SECTION_LABEL_H, l.tile_w, l.tile_h, label, img.as_ref());
    }
    for lm in &cfg.landmarks {
        let frac = lm.height_fraction.clamp(0.0, 1.0);
        let y = (tile_y as f64 + (1.0 - frac) * (l.tile_h.saturating_sub(1) as f64)).round() as u32;
        draw_dashed_hline(canvas, l.grid_x, y, l.span_w, if frac <= 0.001 { GUIDE_SOLE } else { GUIDE_LINE });
        fill_rect(canvas, (OUTER_PAD + RULER_W - 8) as i32, y as i32, 8, 1, TICK_COLOR);
        let ty = (y as i32 - (GLYPH_H as i32 / 2)).clamp(tile_y as i32 + 2, (tile_y + l.tile_h - GLYPH_H - 2) as i32);
        draw_text(canvas, (OUTER_PAD + 4) as i32, ty, &format!("{} {:.1}", lm.label, cfg.metadata.height_cm * frac), TICK_COLOR, 1);
    }
    if let Some(skel) = &cfg.front_skeleton { draw_skeleton_overlay(canvas, l.grid_x, tile_y, l.tile_w, l.tile_h, skel); }
    if let Some(skel) = &cfg.side_skeleton {
        draw_skeleton_overlay(canvas, l.grid_x + l.tile_w + VIEW_GAP, tile_y, l.tile_w, l.tile_h, skel);
        draw_skeleton_overlay(canvas, l.grid_x + 2 * (l.tile_w + VIEW_GAP), tile_y, l.tile_w, l.tile_h, skel);
    }
}

fn draw_view_panel(canvas: &mut RgbImage, x: u32, label_y: u32, w: u32, h: u32, label: &str, src: Option<&RgbImage>) {
    draw_text(canvas, x as i32 + (w.saturating_sub(measure_text_width(label, 1)) / 2) as i32, (label_y + 4) as i32, label, TEXT_MUTED, 1);
    let tile_y = label_y + VIEW_LABEL_H;
    fill_rect(canvas, x as i32, tile_y as i32, w, h, BG_PANEL);
    if let Some(img) = src {
        let fitted = resize_contain(img, w, h);
        imageops::overlay(canvas, &fitted, i64::from(x + (w - fitted.width()) / 2), i64::from(tile_y + (h - fitted.height()) / 2));
    } else {
        draw_text(canvas, x as i32 + (w.saturating_sub(measure_text_width("NO VIEW", 1)) / 2) as i32, tile_y as i32 + (h.saturating_sub(GLYPH_H) / 2) as i32, "NO VIEW", TEXT_MUTED, 1);
    }
    draw_rect_outline(canvas, x as i32, tile_y as i32, w, h, 1, BORDER);
}

fn draw_palette_strip(canvas: &mut RgbImage, palette: &[PaletteSwatch], x: u32, y: u32, total_w: u32) {
    fill_rect(canvas, x as i32, y as i32, total_w, SWATCH_STRIP_H, BG_HEADER);
    draw_rect_outline(canvas, x as i32, y as i32, total_w, SWATCH_STRIP_H, 1, BORDER);
    draw_text(canvas, (x + 10) as i32, (y + 8) as i32, "CALIBRATED COLOR PALETTE", TEXT_MUTED, 1);
    let count = palette.len().min(10) as u32;
    if count == 0 { return; }
    let slot_w = (total_w.saturating_sub(20 + 10 * count.saturating_sub(1))) / count;
    for (i, sw) in palette.iter().take(10).enumerate() {
        let sx = x + 10 + (i as u32) * (slot_w + 10);
        fill_rect(canvas, sx as i32, (y + 22) as i32, slot_w, 22, sw.rgb);
        draw_rect_outline(canvas, sx as i32, (y + 22) as i32, slot_w, 22, 1, BORDER);
        draw_text(canvas, sx as i32, (y + 48) as i32, &format!("#{:02X}{:02X}{:02X}", sw.rgb[0], sw.rgb[1], sw.rgb[2]), TEXT_PRIMARY, 1);
        let name: String = sw.name.chars().take(14).collect();
        draw_text(canvas, sx as i32, (y + 58) as i32, &name, TEXT_MUTED, 1);
    }
}

fn draw_skeleton_overlay(canvas: &mut RgbImage, x: u32, y: u32, w: u32, h: u32, skel: &SkeletonOverlay2D) {
    let to_px = |j: JointMarker2D| -> (i32, i32) {
        (x as i32 + (j.x_norm.clamp(0.0, 1.0) * (w.saturating_sub(1) as f32)).round() as i32,
         y as i32 + ((1.0 - j.y_norm.clamp(0.0, 1.0)) * (h.saturating_sub(1) as f32)).round() as i32)
    };
    for &(a, b) in &skel.bones {
        if let (Some(&ja), Some(&jb)) = (skel.joints.get(a), skel.joints.get(b)) {
            let ((x0, y0), (x1, y1)) = (to_px(ja), to_px(jb));
            draw_line(canvas, x0, y0, x1, y1, BONE_COLOR);
        }
    }
    for &j in &skel.joints {
        let (cx, cy) = to_px(j);
        draw_disk(canvas, cx, cy, 3, JOINT_RING);
        draw_disk(canvas, cx, cy, 2, JOINT_CORE);
    }
}

fn resize_contain(src: &RgbImage, max_w: u32, max_h: u32) -> RgbImage {
    let (sw, sh) = src.dimensions();
    if sw == 0 || sh == 0 { return RgbImage::from_pixel(1, 1, Rgb(BG_PANEL)); }
    let scale = (f64::from(max_w) / f64::from(sw)).min(f64::from(max_h) / f64::from(sh));
    imageops::resize(src, ((f64::from(sw) * scale).round() as u32).clamp(1, max_w), ((f64::from(sh) * scale).round() as u32).clamp(1, max_h), FilterType::Lanczos3)
}

fn draw_dashed_hline(canvas: &mut RgbImage, x: u32, y: u32, len: u32, color: [u8; 3]) {
    if y >= canvas.height() { return; }
    let rgb = Rgb(color);
    for px in x..(x + len).min(canvas.width()) {
        if ((px - x) % 8) < 4 { canvas.put_pixel(px, y, rgb); }
    }
}

fn draw_line(canvas: &mut RgbImage, mut x0: i32, mut y0: i32, x1: i32, y1: i32, color: [u8; 3]) {
    let (cw, ch, rgb) = (canvas.width() as i32, canvas.height() as i32, Rgb(color));
    let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
    let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
    let mut err = dx + dy;
    loop {
        if x0 >= 0 && y0 >= 0 && x0 < cw && y0 < ch { canvas.put_pixel(x0 as u32, y0 as u32, rgb); }
        if x0 == x1 && y0 == y1 { break; }
        let e2 = 2 * err;
        if e2 >= dy { err += dy; x0 += sx; }
        if e2 <= dx { err += dx; y0 += sy; }
    }
}

fn draw_disk(canvas: &mut RgbImage, cx: i32, cy: i32, r: i32, color: [u8; 3]) {
    let (cw, ch, rgb) = (canvas.width() as i32, canvas.height() as i32, Rgb(color));
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r {
                let (px, py) = (cx + dx, cy + dy);
                if px >= 0 && py >= 0 && px < cw && py < ch { canvas.put_pixel(px as u32, py as u32, rgb); }
            }
        }
    }
}
