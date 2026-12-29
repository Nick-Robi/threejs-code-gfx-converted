use std::{collections::BTreeMap, io::Cursor, path::Path};
use image::imageops::{self, FilterType};
use image::{ImageFormat, Rgb, RgbImage, RgbaImage};
use t2a_types::{ParityCameraViewKind, T2aError, T2aResult};
use crate::font::{draw_rect_outline, draw_text, fill_rect, measure_text_width, GLYPH_H};
use crate::metrics::{compute_silhouette_iou_masks, extract_foreground_mask_rgba};
const BG_CANVAS: [u8; 3] = [16, 20, 28]; const BG_HEADER: [u8; 3] = [11, 15, 22];
const BG_PANEL: [u8; 3] = [24, 30, 41]; const BG_RULER: [u8; 3] = [18, 24, 34];
const BORDER: [u8; 3] = [64, 78, 102]; const GUIDE_LINE: [u8; 3] = [74, 100, 138];
const GUIDE_SOLE: [u8; 3] = [125, 168, 224]; const TICK_COLOR: [u8; 3] = [214, 224, 238];
const TEXT_PRIMARY: [u8; 3] = [248, 250, 252]; const TEXT_MUTED: [u8; 3] = [203, 213, 225];
const STATUS_OK: [u8; 3] = [52, 211, 153]; const STATUS_WARN: [u8; 3] = [248, 113, 113];
const BONE_COLOR: [u8; 3] = [56, 189, 248]; const JOINT_CORE: [u8; 3] = [250, 204, 21];
const JOINT_RING: [u8; 3] = [15, 23, 42]; const DIFF_BOTH: [u8; 3] = [230, 236, 244];
const DIFF_CYAN: [u8; 3] = [0, 224, 240]; const DIFF_RED: [u8; 3] = [240, 56, 68];
const OUTER_PAD: u32 = 20; const HEADER_H: u32 = 76; const SECTION_LABEL_H: u32 = 22;
const VIEW_LABEL_H: u32 = 18; const RULER_W: u32 = 112; const VIEW_GAP: u32 = 12;
const ROW_GAP: u32 = 22; const SWATCH_STRIP_H: u32 = 72;
#[derive(Debug, Clone)]
pub struct TurnaroundMetadata {
    pub title: String, pub height_cm: f64, pub head_ratio: f64,
    pub triangle_count: u32, pub bone_count: u32, pub degenerate_faces: u32, pub non_manifold_edges: u32,
}
impl Default for TurnaroundMetadata {
    fn default() -> Self {
        Self { title: "Three2Asset Calibrated Character".into(), height_cm: 168.0, head_ratio: 6.55, triangle_count: 11_420, bone_count: 54, degenerate_faces: u32::MAX, non_manifold_edges: u32::MAX }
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
    pub head_ruler_ticks: Option<Vec<(f64, String, bool)>>, pub body_camera_y_bounds: Option<(f64, f64)>,
    pub metadata: TurnaroundMetadata, pub head_tile_size: u32, pub body_tile_width: u32, pub body_tile_height: u32,
    pub landmarks: Vec<AnatomicalLandmark>, pub front_skeleton: Option<SkeletonOverlay2D>,
    pub side_skeleton: Option<SkeletonOverlay2D>, pub palette: Vec<PaletteSwatch>,
}
impl Default for TurnaroundSheetConfig {
    fn default() -> Self {
        Self { head_ruler_ticks: None, body_camera_y_bounds: None, metadata: TurnaroundMetadata::default(), head_tile_size: 280, body_tile_width: 368, body_tile_height: 360, landmarks: default_anatomical_landmarks(), front_skeleton: None, side_skeleton: None, palette: Vec::new() }
    }
}
#[derive(Debug, Clone, Default)]
pub struct TurnaroundViews {
    pub head_front: Option<RgbImage>, pub head_left: Option<RgbImage>, pub head_right: Option<RgbImage>, pub head_back: Option<RgbImage>,
    pub body_front: Option<RgbImage>, pub body_left: Option<RgbImage>, pub body_right: Option<RgbImage>, pub body_back: Option<RgbImage>,
}
impl TurnaroundViews {
    pub fn from_parity_views(views: &BTreeMap<ParityCameraViewKind, RgbImage>) -> Self {
        use ParityCameraViewKind::*;
        let (bf, bl, br, bb) = (views.get(&OrthoFront).cloned(), views.get(&OrthoLeft).cloned(), views.get(&OrthoRight).cloned(), views.get(&OrthoBack).cloned());
        Self {
            head_front: bf.as_ref().map(crop_head_region), head_left: bl.as_ref().map(crop_head_region),
            head_right: br.as_ref().map(crop_head_region), head_back: bb.as_ref().map(crop_head_region),
            body_front: bf, body_left: bl, body_right: br, body_back: bb,
        }
    }
    pub fn from_parity_views_with_config(views: &BTreeMap<ParityCameraViewKind, RgbImage>, cfg: &TurnaroundSheetConfig) -> Self {
        use ParityCameraViewKind::*;
        let (bf, bl, br, bb) = (views.get(&OrthoFront).cloned(), views.get(&OrthoLeft).cloned(), views.get(&OrthoRight).cloned(), views.get(&OrthoBack).cloned());
        if cfg.metadata.bone_count == 0 {
            Self {
                head_front: views.get(&Persp000).or_else(|| views.get(&Persp045)).or(bf.as_ref()).cloned(),
                head_left: views.get(&Persp045).or_else(|| views.get(&Persp135)).or(bl.as_ref()).cloned(),
                head_right: views.get(&OrthoTop).or_else(|| views.get(&Persp180)).or(br.as_ref()).cloned(),
                head_back: views.get(&Persp090).or_else(|| views.get(&Persp315)).cloned().or_else(|| bf.as_ref().map(crop_macro_detail)).or_else(|| bb.clone()),
                body_front: bf, body_left: bl, body_right: br, body_back: bb,
            }
        } else {
            let r = cfg.metadata.head_ratio;
            Self {
                head_front: bf.as_ref().map(|b| crop_head_region_with_ratio(b, r)), head_left: bl.as_ref().map(|b| crop_head_region_with_ratio(b, r)),
                head_right: br.as_ref().map(|b| crop_head_region_with_ratio(b, r)), head_back: bb.as_ref().map(|b| crop_head_region_with_ratio(b, r)),
                body_front: bf, body_left: bl, body_right: br, body_back: bb,
            }
        }
    }
    fn resolved_top_views(&self, cfg: &TurnaroundSheetConfig) -> [Option<RgbImage>; 4] {
        let (r, is_char) = (cfg.metadata.head_ratio, cfg.metadata.bone_count > 0);
        let fb = |h: &Option<RgbImage>, b: &Option<RgbImage>, macro_fb: bool| -> Option<RgbImage> {
            h.clone().or_else(|| if is_char { b.as_ref().map(|i| crop_head_region_with_ratio(i, r)) }
                else if macro_fb { self.body_front.as_ref().map(crop_macro_detail).or_else(|| b.clone()) } else { b.clone() })
        };
        [fb(&self.head_front, &self.body_front, false), fb(&self.head_left, &self.body_left, false), fb(&self.head_right, &self.body_right, false), fb(&self.head_back, &self.body_back, true)]
    }
}
#[derive(Debug, Clone)]
pub struct SilhouetteDiffResult {
    pub image: RgbImage, pub iou: f64, pub intersection_pixels: u64,
    pub union_pixels: u64, pub ref_only_pixels: u64, pub test_only_pixels: u64,
}
#[derive(Clone, Copy)]
struct RowLayout { grid_x: u32, sec_y: u32, tile_w: u32, tile_h: u32, span_w: u32, align_crown_sole: bool }
#[inline]
fn max_channel_diff(a: [u8; 3], b: [u8; 3]) -> u8 { a[0].abs_diff(b[0]).max(a[1].abs_diff(b[1])).max(a[2].abs_diff(b[2])) }
fn pick_corner_bg(corners: [[u8; 3]; 4]) -> [u8; 3] {
    corners.iter().enumerate().min_by_key(|&(i, &c)| corners.iter().enumerate().filter(|&(j, _)| j != i).map(|(_, &o)| u32::from(max_channel_diff(c, o))).sum::<u32>()).map_or(corners[0], |(_, &c)| c)
}
fn sample_corner_bg_rgb(img: &RgbImage) -> [u8; 3] {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 { BG_PANEL } else { pick_corner_bg([img.get_pixel(0, 0).0, img.get_pixel(w - 1, 0).0, img.get_pixel(0, h - 1).0, img.get_pixel(w - 1, h - 1).0]) }
}
fn scan_fg_bounds(w: u32, h: u32, mut is_fg: impl FnMut(u32, u32) -> bool) -> Option<(u32, u32, u32, u32)> {
    let (mut min_x, mut min_y, mut max_x, mut max_y, mut found) = (w, h, 0u32, 0u32, false);
    for y in 0..h { for x in 0..w { if is_fg(x, y) { min_x = min_x.min(x); min_y = min_y.min(y); max_x = max_x.max(x); max_y = max_y.max(y); found = true; } } }
    found.then_some((min_x, min_y, max_x, max_y))
}
pub fn detect_foreground_bounds(img: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 { return None; }
    let corners = [img.get_pixel(0, 0).0, img.get_pixel(w - 1, 0).0, img.get_pixel(0, h - 1).0, img.get_pixel(w - 1, h - 1).0];
    let (transparent_bg, bg) = (corners.iter().filter(|c| c[3] <= 8).count() >= 2, pick_corner_bg(corners.map(|c| [c[0], c[1], c[2]])));
    scan_fg_bounds(w, h, |x, y| { let p = img.get_pixel(x, y).0; p[3] > 8 && (transparent_bg || max_channel_diff([p[0], p[1], p[2]], bg) > 12) })
}
fn detect_foreground_bounds_rgb(img: &RgbImage) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 { return None; }
    let bg = sample_corner_bg_rgb(img);
    scan_fg_bounds(w, h, |x, y| max_channel_diff(img.get_pixel(x, y).0, bg) > 12)
}
pub fn project_orthographic_ticks(cam_y_min: f64, cam_y_max: f64, points: &[(&str, f64, bool)]) -> Vec<(f64, String, bool)> {
    let span = cam_y_max - cam_y_min;
    if !span.is_finite() || span <= 0.0 { return Vec::new(); }
    points.iter().map(|&(name, y, major)| (((y - cam_y_min) / span).clamp(0., 1.), name.to_owned(), major)).collect()
}
pub fn default_anatomical_landmarks() -> Vec<AnatomicalLandmark> {
    [("Crown", 1.0), ("Eyeline", 150.9 / 168.0), ("Chin", 142.3 / 168.0), ("Shoulder", 138.8 / 168.0),
     ("Waist", 110.8 / 168.0), ("Hips", 95.5 / 168.0), ("Knee", 56.7 / 168.0), ("Ankle", 12.3 / 168.0), ("Sole", 0.0)]
        .into_iter().map(|(l, f)| AnatomicalLandmark { label: l.into(), height_fraction: f }).collect()
}
pub fn crop_head_region(body: &RgbImage) -> RgbImage { crop_head_region_with_ratio(body, 6.55) }
pub fn crop_head_region_with_ratio(body: &RgbImage, head_ratio: f64) -> RgbImage {
    let (w, h) = body.dimensions();
    if w == 0 || h == 0 { return RgbImage::from_pixel(1, 1, Rgb(BG_PANEL)); }
    let Some((min_x, min_y, max_x, max_y)) = detect_foreground_bounds_rgb(body) else {
        let crop_h = ((h as f64) * 0.28).round().max(1.0) as u32;
        let crop_w = crop_h.min(w);
        return imageops::crop_imm(body, w.saturating_sub(crop_w) / 2, 0, crop_w, crop_h.min(h)).to_image();
    };
    let (fg_h, ratio) = ((max_y.saturating_sub(min_y) + 1) as f32, (head_ratio as f32).clamp(4.0, 9.0));
    let head_h = (fg_h * (1.55 / ratio)).round().max(16.0) as u32;
    let (pad, bg, band_end) = (((head_h as f32) * 0.08).round().max(2.0) as u32, sample_corner_bg_rgb(body), (min_y + ((fg_h / ratio).round().max(8.0) as u32)).min(h - 1));
    let (mut sum_x, mut count) = (0u64, 0u64);
    for y in min_y..=band_end {
        for x in min_x..=max_x { if max_channel_diff(body.get_pixel(x, y).0, bg) > 12 { sum_x += u64::from(x); count += 1; } }
    }
    let cx = sum_x.checked_div(count).map_or((min_x + max_x) / 2, |v| v as u32);
    let side = head_h.min(w).min(h).max(1);
    imageops::crop_imm(body, cx.saturating_sub(side / 2).min(w.saturating_sub(side)), min_y.saturating_sub(pad).min(h.saturating_sub(side)), side, side).to_image()
}
fn crop_macro_detail(src: &RgbImage) -> RgbImage {
    let (w, h) = src.dimensions();
    if w == 0 || h == 0 { return RgbImage::from_pixel(1, 1, Rgb(BG_PANEL)); }
    let (min_x, min_y, max_x, max_y) = detect_foreground_bounds_rgb(src).unwrap_or((0, 0, w - 1, h - 1));
    let (cx, cy) = ((min_x + max_x) / 2, (min_y + max_y) / 2);
    let side = (((max_x - min_x + 1).min(max_y - min_y + 1) as f32 * 0.60).round().max(16.0) as u32).min(w).min(h).max(1);
    imageops::crop_imm(src, cx.saturating_sub(side / 2).min(w - side), cy.saturating_sub(side / 2).min(h - side), side, side).to_image()
}
pub fn compose_turnaround_from_14_views(views: &BTreeMap<ParityCameraViewKind, RgbImage>, cfg: &TurnaroundSheetConfig) -> RgbImage {
    compose_turnaround_sheet(&TurnaroundViews::from_parity_views_with_config(views, cfg), cfg)
}
pub fn compose_turnaround_sheet(views: &TurnaroundViews, cfg: &TurnaroundSheetConfig) -> RgbImage {
    let (head_h, body_h) = (cfg.head_tile_size.max(64), cfg.body_tile_height.max(128));
    let tile_w = head_h.max(cfg.body_tile_width.max(64));
    let span_w = tile_w * 4 + VIEW_GAP * 3;
    let sheet_w = OUTER_PAD * 2 + RULER_W + VIEW_GAP + span_w;
    let swatch_h = if cfg.palette.is_empty() { 0 } else { SWATCH_STRIP_H };
    let (head_row_h, body_row_h) = (SECTION_LABEL_H + VIEW_LABEL_H + head_h, SECTION_LABEL_H + VIEW_LABEL_H + body_h);
    let sheet_h = HEADER_H + OUTER_PAD * 2 + head_row_h + ROW_GAP + body_row_h + if swatch_h > 0 { ROW_GAP + swatch_h } else { 0 };
    let mut canvas = RgbImage::from_pixel(sheet_w, sheet_h, Rgb(BG_CANVAS));
    draw_header_bar(&mut canvas, &cfg.metadata, sheet_w);
    let (grid_x, head_y, is_char) = (OUTER_PAD + RULER_W + VIEW_GAP, HEADER_H + OUTER_PAD, cfg.metadata.bone_count > 0);
    let head_mm = if cfg.metadata.head_ratio > 0.1 { (cfg.metadata.height_cm * 10.0) / cfg.metadata.head_ratio } else { 257.0 };
    let top_l = RowLayout { grid_x, sec_y: head_y, tile_w, tile_h: head_h, span_w, align_crown_sole: false };
    let top_imgs = views.resolved_top_views(cfg);
    let top_refs = [top_imgs[0].as_ref(), top_imgs[1].as_ref(), top_imgs[2].as_ref(), top_imgs[3].as_ref()];
    let top_heading = if is_char { format!("HEAD 4-VIEW ORTHOGRAPHIC CALIBRATION ({:.0} mm)", head_mm.round()) } else { "HERO 3/4, ISOMETRIC & TOP-DOWN CALIBRATION".into() };
    let top_labels = if is_char { ["HEAD FRONT", "HEAD LEFT", "HEAD RIGHT", "HEAD BACK"] } else { ["HERO 3/4", "ALT 3/4", "TOP-DOWN", "MACRO DETAIL"] };
    let top_ticks = if let Some(ticks) = &cfg.head_ruler_ticks { ticks.clone() } else if is_char { vec![(1.0, format!("{:.0} mm", head_mm.round()), false), (171.0 / 257.0, format!("{:.0} mm", (head_mm * 171.0 / 257.0).round()), false), (0.0, "0 mm".into(), false)] }
        else { vec![(1.0, "100%".into(), false), (0.5, "50%".into(), false), (0.0, "0%".into(), false)] };
    draw_calibrated_row(&mut canvas, &top_heading, top_labels, top_refs, top_l, &top_ticks);
    let body_y = head_y + head_row_h + ROW_GAP;
    let bot_l = RowLayout { grid_x, sec_y: body_y, tile_w, tile_h: body_h, span_w, align_crown_sole: is_char && cfg.body_camera_y_bounds.is_none() };
    let bot_refs = [views.body_front.as_ref(), views.body_left.as_ref(), views.body_right.as_ref(), views.body_back.as_ref()];
    let bot_heading = if is_char { format!("FULL-BODY 4-VIEW ORTHOGRAPHIC CALIBRATION ({:.1} cm)", cfg.metadata.height_cm) } else { "ORTHOGRAPHIC ELEVATIONS (FRONT / LEFT / RIGHT / BACK)".into() };
    let bot_ticks: Vec<(f64, String, bool)> = if is_char {
        let height = cfg.metadata.height_cm / 100.;
        let (lo, hi) = cfg.body_camera_y_bounds.unwrap_or((0., height));
        cfg.landmarks.iter().map(|lm| {
            let f = lm.height_fraction.clamp(0., 1.);
            ((height * f - lo) / (hi - lo), format!("{} {:.1}", lm.label, cfg.metadata.height_cm * f), f <= 0.001)
        }).collect()
    } else {
        [("100%", 1.0), ("75%", 0.75), ("50%", 0.50), ("25%", 0.25), ("0%", 0.0)].into_iter().map(|(l, f)| (f, l.into(), f <= 0.001)).collect()
    };
    draw_calibrated_row(&mut canvas, &bot_heading, ["FRONT", "LEFT", "RIGHT", "BACK"], bot_refs, bot_l, &bot_ticks);
    if is_char {
        let tile_y = body_y + SECTION_LABEL_H + VIEW_LABEL_H;
        if let Some(skel) = &cfg.front_skeleton { draw_skeleton_overlay(&mut canvas, grid_x, tile_y, tile_w, body_h, skel, false); }
        if let Some(skel) = &cfg.side_skeleton {
            draw_skeleton_overlay(&mut canvas, grid_x + tile_w + VIEW_GAP, tile_y, tile_w, body_h, skel, false);
            draw_skeleton_overlay(&mut canvas, grid_x + 2 * (tile_w + VIEW_GAP), tile_y, tile_w, body_h, skel, true);
        }
    }
    if swatch_h > 0 { draw_palette_strip(&mut canvas, &cfg.palette, OUTER_PAD, body_y + body_row_h + ROW_GAP, sheet_w - OUTER_PAD * 2); }
    canvas
}

pub fn compose_turnaround_sheet_png(views: &TurnaroundViews, cfg: &TurnaroundSheetConfig) -> T2aResult<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    compose_turnaround_sheet(views, cfg).write_to(&mut buf, ImageFormat::Png).map_err(|e| T2aError::Qa(format!("failed encoding turnaround PNG: {e}")))?;
    Ok(buf.into_inner())
}
pub fn write_turnaround_sheet_png(path: &Path, views: &TurnaroundViews, cfg: &TurnaroundSheetConfig) -> T2aResult<RgbImage> {
    let img = compose_turnaround_sheet(views, cfg);
    img.save(path).map_err(|e| T2aError::Qa(format!("failed saving {}: {e}", path.display())))?;
    Ok(img)
}
pub fn compose_silhouette_diff(ref_rgba: &RgbaImage, test_rgba: &RgbaImage) -> T2aResult<SilhouetteDiffResult> {
    let (w, h) = ref_rgba.dimensions();
    if (w, h) != test_rgba.dimensions() { return Err(T2aError::Qa(format!("silhouette diff dimension mismatch: {:?} vs {:?}", (w, h), test_rgba.dimensions()))); }
    let (ref_mask, test_mask) = (extract_foreground_mask_rgba(ref_rgba), extract_foreground_mask_rgba(test_rgba));
    let iou = compute_silhouette_iou_masks(&ref_mask, &test_mask)?;
    let (mut image, mut inter, mut uni, mut ref_only, mut test_only) = (RgbImage::from_pixel(w, h, Rgb(BG_CANVAS)), 0u64, 0u64, 0u64, 0u64);
    for py in 0..h {
        for px in 0..w {
            let idx = (py as usize) * (w as usize) + (px as usize);
            let color = match (ref_mask[idx], test_mask[idx]) {
                (true, true) => { inter += 1; uni += 1; DIFF_BOTH } (true, false) => { ref_only += 1; uni += 1; DIFF_CYAN }
                (false, true) => { test_only += 1; uni += 1; DIFF_RED } (false, false) => BG_CANVAS,
            };
            image.put_pixel(px, py, Rgb(color));
        }
    }
    if w >= 120 && h >= 28 { fill_rect(&mut image, 0, (h - 20) as i32, w, 20, BG_HEADER); draw_text(&mut image, 6, (h - 14) as i32, &format!("IoU {:.4} | CYAN:REF RED:CAND", iou), TEXT_PRIMARY, 1); }
    Ok(SilhouetteDiffResult { image, iou, intersection_pixels: inter, union_pixels: uni, ref_only_pixels: ref_only, test_only_pixels: test_only })
}

fn infer_asset_category(title: &str) -> &'static str {
    let t = title.to_ascii_lowercase();
    if t.contains("building") || t.contains("shrine") || t.contains("pavilion") || t.contains("sanctuary") { "Building" }
    else if t.contains("vehicle") || t.contains("hypercar") || t.contains("strider") || t.contains("fighter") { "Vehicle" }
    else if t.contains("material") || t.contains("cobblestone") || t.contains("brick") || t.contains("hull") || t.contains("plaid") { "3D Material" }
    else if t.contains("prop") || t.contains("lantern") || t.contains("katana") { "Prop" }
    else { "Asset" }
}

fn draw_header_bar(canvas: &mut RgbImage, m: &TurnaroundMetadata, sheet_w: u32) {
    fill_rect(canvas, 0, 0, sheet_w, HEADER_H, BG_HEADER);
    fill_rect(canvas, 0, (HEADER_H - 2) as i32, sheet_w, 2, BORDER);
    draw_text(canvas, OUTER_PAD as i32, 11, &m.title, TEXT_PRIMARY, 2);
    let (topo, accent) = match (m.degenerate_faces, m.non_manifold_edges) {
        (u32::MAX, u32::MAX) => ("Topology: unmeasured".to_owned(), TEXT_MUTED),
        (deg, edges) => (format!("Topology: {deg} deg / {edges} non-manifold"),
            if deg == 0 && edges == 0 { STATUS_OK } else { STATUS_WARN }),
    };
    let badge_w = measure_text_width(&topo, 1) + 20;
    let badge_x = sheet_w.saturating_sub(OUTER_PAD + badge_w);
    let raw_metrics = if m.bone_count > 0 { format!("Height: {:.1} cm  |  Head Ratio: {:.2}H  |  Tris: {}  |  Bones: {}", m.height_cm, m.head_ratio, m.triangle_count, m.bone_count) }
        else { format!("Category: {}  |  Tris: {}  |  Bones: 0  |  Zero-Blender", infer_asset_category(&m.title), m.triangle_count) };
    let max_chars = (badge_x.saturating_sub(OUTER_PAD + 16) / 6) as usize;
    let metrics: String = raw_metrics.chars().take(max_chars.max(12)).collect();
    draw_text(canvas, OUTER_PAD as i32, 44, &metrics, TEXT_MUTED, 1);
    fill_rect(canvas, badge_x as i32, 37, badge_w, 22, BG_PANEL);
    draw_rect_outline(canvas, badge_x as i32, 37, badge_w, 22, 1, accent);
    draw_text(canvas, badge_x as i32 + 10, 44, &topo, accent, 1);
}

fn shared_vertical_span(imgs: &[Option<&RgbImage>; 4]) -> Option<(f64, f64)> {
    // WHY(invariant): Shared normalized Y bounds in `draw_view_panel` enforce one uniform scale across all 4 cardinal views.
    imgs.iter().flatten().filter_map(|im| {
        let (_, min_y, _, max_y) = detect_foreground_bounds_rgb(im)?;
        let h = f64::from(im.height().max(1));
        Some((f64::from(min_y) / h, f64::from(max_y + 1) / h))
    }).fold(None, |acc, (y0, y1)| Some(match acc { Some((lo, hi)) => (lo.min(y0), hi.max(y1)), None => (y0, y1) }))
}

fn draw_calibrated_row(canvas: &mut RgbImage, heading: &str, labels: [&str; 4], imgs: [Option<&RgbImage>; 4], l: RowLayout, ticks: &[(f64, String, bool)]) {
    draw_text(canvas, OUTER_PAD as i32, l.sec_y as i32, heading, TEXT_PRIMARY, 1);
    let tile_y = l.sec_y + SECTION_LABEL_H + VIEW_LABEL_H;
    fill_rect(canvas, OUTER_PAD as i32, tile_y as i32, RULER_W, l.tile_h, BG_RULER);
    draw_rect_outline(canvas, OUTER_PAD as i32, tile_y as i32, RULER_W, l.tile_h, 1, BORDER);
    let shared_y = l.align_crown_sole.then(|| shared_vertical_span(&imgs)).flatten();
    for (i, (label, img)) in labels.iter().zip(imgs.iter()).enumerate() {
        draw_view_panel(canvas, l.grid_x + (i as u32) * (l.tile_w + VIEW_GAP), l, label, *img, shared_y);
    }
    let mut ordered: Vec<&(f64, String, bool)> = ticks.iter().collect();
    ordered.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (mut next_y, max_ty) = (tile_y as i32 + 2, (tile_y + l.tile_h - GLYPH_H - 2) as i32);
    for (frac, label, is_sole) in ordered {
        let y = (tile_y as f64 + (1.0 - frac.clamp(0.0, 1.0)) * (l.tile_h.saturating_sub(1) as f64)).round() as u32;
        draw_dashed_hline(canvas, l.grid_x, y, l.span_w, if *is_sole { GUIDE_SOLE } else { GUIDE_LINE });
        fill_rect(canvas, (OUTER_PAD + RULER_W - 10) as i32, y as i32, 10, 1, if *is_sole { GUIDE_SOLE } else { TICK_COLOR });
        let ty = (y as i32 - (GLYPH_H as i32 / 2)).max(next_y).clamp(tile_y as i32 + 2, max_ty);
        draw_text(canvas, (OUTER_PAD + 5) as i32, ty, label, if *is_sole { GUIDE_SOLE } else { TICK_COLOR }, 1);
        next_y = ty + GLYPH_H as i32 + 4;
    }
}

fn draw_view_panel(canvas: &mut RgbImage, x: u32, l: RowLayout, label: &str, src: Option<&RgbImage>, shared_y: Option<(f64, f64)>) {
    let (label_y, w, h) = (l.sec_y + SECTION_LABEL_H, l.tile_w, l.tile_h);
    draw_text(canvas, x as i32 + (w.saturating_sub(measure_text_width(label, 1)) / 2) as i32, (label_y + 4) as i32, label, TEXT_MUTED, 1);
    let tile_y = label_y + VIEW_LABEL_H;
    fill_rect(canvas, x as i32, tile_y as i32, w, h, src.map_or(BG_PANEL, sample_corner_bg_rgb));
    if let Some(img) = src {
        let (inner_w, inner_h) = (w.saturating_sub(2).max(1), h.saturating_sub(2).max(1));
        if let Some((y0_f, y1_f)) = shared_y {
            let (sw, sh) = (img.width().max(1), img.height().max(1));
            let u_min_y = ((y0_f * f64::from(sh)).floor() as u32).min(sh - 1);
            let u_max_y = ((y1_f * f64::from(sh)).ceil() as u32).clamp(u_min_y + 1, sh);
            let fg_h = (u_max_y - u_min_y).max(1);
            let scale = f64::from(inner_h) / f64::from(fg_h);
            let crop_w = ((f64::from(inner_w) / scale).round().max(1.0) as u32).min(sw).max(1);
            let cx = detect_foreground_bounds_rgb(img).map_or(sw / 2, |(min_x, _, max_x, _)| (min_x + max_x) / 2);
            let crop_x = cx.saturating_sub(crop_w / 2).min(sw.saturating_sub(crop_w));
            let dst_w = ((f64::from(crop_w) * scale).round() as u32).clamp(1, inner_w);
            let scaled = imageops::resize(&imageops::crop_imm(img, crop_x, u_min_y, crop_w, fg_h).to_image(), dst_w, inner_h, FilterType::Lanczos3);
            imageops::overlay(canvas, &scaled, i64::from(x + 1 + (inner_w - dst_w) / 2), i64::from(tile_y + 1));
        } else {
            let fitted = resize_contain(img, inner_w, inner_h);
            imageops::overlay(canvas, &fitted, i64::from(x + 1 + (inner_w - fitted.width()) / 2), i64::from(tile_y + 1 + (inner_h - fitted.height()) / 2));
        }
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
    let slot_w = (total_w.saturating_sub(20 + 10 * count.saturating_sub(1))) / count;
    for (i, sw) in palette.iter().take(10).enumerate() {
        let sx = x + 10 + (i as u32) * (slot_w + 10);
        fill_rect(canvas, sx as i32, (y + 22) as i32, slot_w, 22, sw.rgb);
        draw_rect_outline(canvas, sx as i32, (y + 22) as i32, slot_w, 22, 1, BORDER);
        draw_text(canvas, sx as i32, (y + 48) as i32, &format!("#{:02X}{:02X}{:02X}", sw.rgb[0], sw.rgb[1], sw.rgb[2]), TEXT_PRIMARY, 1);
        draw_text(canvas, sx as i32, (y + 58) as i32, &sw.name.chars().take(14).collect::<String>(), TEXT_MUTED, 1);
    }
}

fn draw_skeleton_overlay(canvas: &mut RgbImage, x: u32, y: u32, w: u32, h: u32, skel: &SkeletonOverlay2D, mirror: bool) {
    let to_px = |j: JointMarker2D| {
        let span = w.saturating_sub(1) as i32;
        let dx = (j.x_norm.clamp(0.0, 1.0) * span as f32).round() as i32;
        let dy = ((1.0 - j.y_norm.clamp(0.0, 1.0)) * h.saturating_sub(1) as f32).round() as i32;
        (x as i32 + if mirror { span - dx } else { dx }, y as i32 + dy)
    };
    for &(a, b) in &skel.bones { if let (Some(&ja), Some(&jb)) = (skel.joints.get(a), skel.joints.get(b)) { let ((x0, y0), (x1, y1)) = (to_px(ja), to_px(jb)); draw_line(canvas, x0, y0, x1, y1, BONE_COLOR); } }
    for &j in &skel.joints { let (cx, cy) = to_px(j); draw_disk(canvas, cx, cy, 3, JOINT_RING); draw_disk(canvas, cx, cy, 2, JOINT_CORE); }
}
fn resize_contain(src: &RgbImage, max_w: u32, max_h: u32) -> RgbImage {
    let (sw, sh) = src.dimensions();
    if sw == 0 || sh == 0 { return RgbImage::from_pixel(1, 1, Rgb(BG_PANEL)); }
    let scale = (f64::from(max_w) / f64::from(sw)).min(f64::from(max_h) / f64::from(sh));
    imageops::resize(src, ((f64::from(sw) * scale).round() as u32).clamp(1, max_w), ((f64::from(sh) * scale).round() as u32).clamp(1, max_h), FilterType::Lanczos3)
}
fn draw_dashed_hline(canvas: &mut RgbImage, x: u32, y: u32, len: u32, color: [u8; 3]) {
    if y < canvas.height() { for px in x..(x + len).min(canvas.width()) { if ((px - x) % 8) < 4 { canvas.put_pixel(px, y, Rgb(color)); } } }
}
fn draw_line(canvas: &mut RgbImage, mut x0: i32, mut y0: i32, x1: i32, y1: i32, color: [u8; 3]) {
    let (cw, ch, rgb, dx, dy) = (canvas.width() as i32, canvas.height() as i32, Rgb(color), (x1 - x0).abs(), -(y1 - y0).abs());
    let (sx, sy, mut err) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 }, dx + dy);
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
    for dy in -r..=r { for dx in -r..=r { if dx * dx + dy * dy <= r * r { let (px, py) = (cx + dx, cy + dy); if px >= 0 && py >= 0 && px < cw && py < ch { canvas.put_pixel(px as u32, py as u32, rgb); } } } }
}
