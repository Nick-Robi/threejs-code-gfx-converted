use std::collections::BTreeMap;
use image::{Rgb, RgbImage, Rgba, RgbaImage};
use t2a_qa::turnaround::{
    compose_silhouette_diff, compose_turnaround_from_14_views, compose_turnaround_sheet,
    compose_turnaround_sheet_png, default_anatomical_landmarks, detect_foreground_bounds,
    JointMarker2D, PaletteSwatch, SkeletonOverlay2D, TurnaroundMetadata, TurnaroundSheetConfig,
    TurnaroundViews, project_orthographic_ticks,
};
use t2a_types::ParityCameraViewKind;

fn solid_rgb(w: u32, h: u32, color: [u8; 3]) -> RgbImage { RgbImage::from_pixel(w, h, Rgb(color)) }

fn padded_sprite_rgb(w: u32, h: u32, bg: [u8; 3], fg: [u8; 3], [x0, y0, x1, y1]: [u32; 4]) -> RgbImage {
    let mut img = RgbImage::from_pixel(w, h, Rgb(bg));
    for y in y0..=y1.min(h - 1) { for x in x0..=x1.min(w - 1) { img.put_pixel(x, y, Rgb(fg)); } }
    img
}

fn rgba_rect(w: u32, h: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(w, h, Rgba([0, 0, 0, 0]));
    for y in y0..y1.min(h) { for x in x0..x1.min(w) { img.put_pixel(x, y, Rgba([220, 220, 220, 255])); } }
    img
}

fn is_close(a: [u8; 3], b: [u8; 3], tol: u8) -> bool {
    a[0].abs_diff(b[0]) <= tol && a[1].abs_diff(b[1]) <= tol && a[2].abs_diff(b[2]) <= tol
}

fn measure_tile_fg_bounds(sheet: &RgbImage, tx: u32, ty: u32, tw: u32, th: u32, fg: [u8; 3]) -> (u32, u32, u32, u32, usize) {
    let (mut min_x, mut min_y, mut max_x, mut max_y, mut count) = (u32::MAX, u32::MAX, 0u32, 0u32, 0usize);
    for y in (ty + 1)..(ty + th - 1) {
        for x in (tx + 2)..(tx + tw - 2) {
            if is_close(sheet.get_pixel(x, y).0, fg, 28) {
                min_x = min_x.min(x); min_y = min_y.min(y); max_x = max_x.max(x); max_y = max_y.max(y); count += 1;
            }
        }
    }
    (min_x, min_y, max_x, max_y, count)
}

#[test]
fn turnaround_sheet_composites_calibrated_png_with_rulers_skeleton_and_swatches() {
    let views = TurnaroundViews {
        head_front: Some(solid_rgb(128, 128, [180, 140, 120])), head_left: Some(solid_rgb(128, 128, [170, 130, 110])),
        head_right: Some(solid_rgb(128, 128, [160, 120, 100])), head_back: Some(solid_rgb(128, 128, [110, 90, 80])),
        body_front: Some(solid_rgb(128, 256, [64, 128, 160])), body_left: Some(solid_rgb(128, 256, [58, 118, 150])),
        body_right: Some(solid_rgb(128, 256, [52, 112, 144])), body_back: Some(solid_rgb(128, 256, [44, 96, 128])),
    };
    let skeleton = SkeletonOverlay2D {
        joints: vec![
            JointMarker2D { x_norm: 0.5, y_norm: 0.92 }, JointMarker2D { x_norm: 0.5, y_norm: 0.80 },
            JointMarker2D { x_norm: 0.5, y_norm: 0.56 }, JointMarker2D { x_norm: 0.42, y_norm: 0.05 },
            JointMarker2D { x_norm: 0.58, y_norm: 0.05 },
        ],
        bones: vec![(0, 1), (1, 2), (2, 3), (2, 4)],
    };
    let cfg = TurnaroundSheetConfig {
        metadata: TurnaroundMetadata { title: "Anime Hero VRM Calibration".into(), height_cm: 168.0, head_ratio: 6.55, triangle_count: 11_420, bone_count: 54, degenerate_faces: 0, non_manifold_edges: 0 },
        head_ruler_ticks: None, body_camera_y_bounds: None, head_tile_size: 160, body_tile_width: 160, body_tile_height: 300,
        landmarks: default_anatomical_landmarks(), front_skeleton: Some(skeleton.clone()), side_skeleton: Some(skeleton),
        palette: vec![PaletteSwatch { name: "Hair Navy".into(), rgb: [28, 42, 74] }, PaletteSwatch { name: "Coat Teal".into(), rgb: [20, 126, 128] }, PaletteSwatch { name: "Accent Gold".into(), rgb: [219, 164, 66] }],
    };
    let png_bytes = compose_turnaround_sheet_png(&views, &cfg).expect("png encoding");
    assert!(png_bytes.len() > 2048);
    assert_eq!(&png_bytes[0..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    let decoded = image::load_from_memory(&png_bytes).expect("decode png").to_rgb8();
    assert!(decoded.width() >= 760 && decoded.height() >= 680);
    assert!(decoded.pixels().any(|p| p.0 == [219, 164, 66]));
    assert!(decoded.pixels().any(|p| p.0 == [56, 189, 248]));
    assert!(decoded.pixels().any(|p| p.0 == [250, 204, 21]));
}

#[test]
fn turnaround_sheet_auto_maps_from_14_view_parity_subset() {
    let mut parity_map = BTreeMap::new();
    parity_map.insert(ParityCameraViewKind::OrthoFront, solid_rgb(100, 200, [100, 150, 200]));
    parity_map.insert(ParityCameraViewKind::OrthoLeft, solid_rgb(100, 200, [90, 140, 190]));
    parity_map.insert(ParityCameraViewKind::Persp045, solid_rgb(100, 200, [200, 50, 50]));
    let views = TurnaroundViews::from_parity_views(&parity_map);
    assert!(views.body_front.is_some() && views.head_front.is_some() && views.body_left.is_some());
    assert!(views.body_right.is_none() && views.body_back.is_none());
    assert_eq!(views.head_front.as_ref().expect("auto cropped head").height(), 56);
    let sheet = compose_turnaround_sheet(&views, &TurnaroundSheetConfig::default());
    assert!(sheet.width() > 1000 && sheet.height() > 800);
}

#[test]
fn padded_character_aligns_crown_sole_and_populates_head_cells() {
    let (bg, fg) = ([11, 14, 20], [225, 86, 118]);
    let mut rgba = RgbaImage::from_pixel(512, 512, Rgba([bg[0], bg[1], bg[2], 255]));
    for y in 154..=358 { for x in 200..=312 { rgba.put_pixel(x, y, Rgba([fg[0], fg[1], fg[2], 255])); } }
    assert_eq!(detect_foreground_bounds(&rgba), Some((200, 154, 312, 358)));
    assert_eq!(detect_foreground_bounds(&RgbaImage::from_pixel(32, 32, Rgba([15, 20, 30, 255]))), None);
    let char_img = padded_sprite_rgb(512, 512, bg, fg, [200, 154, 312, 358]);
    let mut map = BTreeMap::new();
    for kind in [ParityCameraViewKind::OrthoFront, ParityCameraViewKind::OrthoLeft, ParityCameraViewKind::OrthoRight, ParityCameraViewKind::OrthoBack] {
        map.insert(kind, char_img.clone());
    }
    let cfg = TurnaroundSheetConfig::default();
    let sheet = compose_turnaround_from_14_views(&map, &cfg);
    let (tile_w, grid_x) = (cfg.head_tile_size.max(cfg.body_tile_width), 20 + 112 + 12);
    let head_tile_y = 76 + 20 + 22 + 18;
    let body_tile_y = (76 + 20) + (22 + 18 + cfg.head_tile_size) + 22 + 22 + 18;
    let sole_y = body_tile_y + cfg.body_tile_height - 1;
    for col in 0..4u32 {
        let tx = grid_x + col * (tile_w + 12);
        let (_, _, _, _, head_fg) = measure_tile_fg_bounds(&sheet, tx, head_tile_y, tile_w, cfg.head_tile_size, fg);
        assert!(head_fg > 1500, "head cell {col} missing foreground pixels ({head_fg})");
        let (_, min_y, _, max_y, _) = measure_tile_fg_bounds(&sheet, tx, body_tile_y, tile_w, cfg.body_tile_height, fg);
        assert!(min_y.abs_diff(body_tile_y) <= 3, "col {col} crown misaligned: {min_y} vs {body_tile_y}");
        assert!(max_y.abs_diff(sole_y) <= 3, "col {col} sole misaligned: {max_y} vs {sole_y}");
    }
}

#[test]
fn character_full_body_shares_uniform_vertical_scale_across_cardinals() {
    let (bg, fg) = ([14, 18, 26], [220, 92, 130]);
    let tall = padded_sprite_rgb(512, 512, bg, fg, [200, 100, 312, 412]);
    let shorter = padded_sprite_rgb(512, 512, bg, fg, [210, 160, 302, 412]);
    let mut map = BTreeMap::new();
    map.insert(ParityCameraViewKind::OrthoFront, tall.clone());
    map.insert(ParityCameraViewKind::OrthoLeft, shorter);
    map.insert(ParityCameraViewKind::OrthoRight, tall.clone());
    map.insert(ParityCameraViewKind::OrthoBack, tall);
    let cfg = TurnaroundSheetConfig::default();
    let sheet = compose_turnaround_from_14_views(&map, &cfg);
    let (tile_w, grid_x) = (cfg.head_tile_size.max(cfg.body_tile_width), 20 + 112 + 12);
    let body_tile_y = (76 + 20) + (22 + 18 + cfg.head_tile_size) + 22 + 22 + 18;
    let (_, f_min_y, _, f_max_y, _) = measure_tile_fg_bounds(&sheet, grid_x, body_tile_y, tile_w, cfg.body_tile_height, fg);
    let (_, l_min_y, _, l_max_y, _) = measure_tile_fg_bounds(&sheet, grid_x + tile_w + 12, body_tile_y, tile_w, cfg.body_tile_height, fg);
    let (f_h, l_h) = (f_max_y - f_min_y + 1, l_max_y - l_min_y + 1);
    assert!(f_max_y.abs_diff(l_max_y) <= 3, "shared sole datum broken: {f_max_y} vs {l_max_y}");
    assert!(l_h < (f_h * 88) / 100, "shorter cardinal view was independently rescaled: {l_h} vs {f_h}");
}

#[test]
fn non_character_sheet_populates_all_eight_cells_and_preserves_uniform_elevation_scale() {
    let (bg, fg) = ([20, 24, 34], [235, 165, 52]);
    let mut map = BTreeMap::new();
    let narrow_front = padded_sprite_rgb(256, 256, bg, fg, [114, 108, 142, 148]);
    let wide_side = padded_sprite_rgb(256, 256, bg, fg, [32, 108, 224, 148]);
    map.insert(ParityCameraViewKind::OrthoFront, narrow_front.clone());
    map.insert(ParityCameraViewKind::OrthoBack, narrow_front);
    map.insert(ParityCameraViewKind::OrthoLeft, wide_side.clone());
    map.insert(ParityCameraViewKind::OrthoRight, wide_side.clone());
    for kind in [ParityCameraViewKind::OrthoTop, ParityCameraViewKind::Persp000, ParityCameraViewKind::Persp045, ParityCameraViewKind::Persp090] {
        map.insert(kind, wide_side.clone());
    }
    let mut cfg = TurnaroundSheetConfig::default();
    cfg.metadata.title = "gt hypercar (vehicle / stylized)".into();
    cfg.metadata.bone_count = 0;
    let sheet = compose_turnaround_from_14_views(&map, &cfg);
    let (tile_w, grid_x) = (cfg.head_tile_size.max(cfg.body_tile_width), 20 + 112 + 12);
    let top_tile_y = 76 + 20 + 22 + 18;
    let bot_tile_y = (76 + 20) + (22 + 18 + cfg.head_tile_size) + 22 + 22 + 18;
    for (row_name, tile_y, tile_h) in [("top", top_tile_y, cfg.head_tile_size), ("bottom", bot_tile_y, cfg.body_tile_height)] {
        for col in 0..4u32 {
            let tx = grid_x + col * (tile_w + 12);
            let (_, _, _, _, fg_px) = measure_tile_fg_bounds(&sheet, tx, tile_y, tile_w, tile_h, fg);
            assert!(fg_px > 500, "{row_name} cell {col} blank ({fg_px} fg px)");
        }
    }
    let (f_min_x, _, f_max_x, _, _) = measure_tile_fg_bounds(&sheet, grid_x, bot_tile_y, tile_w, cfg.body_tile_height, fg);
    let (l_min_x, _, l_max_x, _, _) = measure_tile_fg_bounds(&sheet, grid_x + tile_w + 12, bot_tile_y, tile_w, cfg.body_tile_height, fg);
    let (f_w, l_w) = (f_max_x - f_min_x + 1, l_max_x - l_min_x + 1);
    assert!(l_w >= f_w * 4, "non-character elevations failed uniform scale (tight_crop rescaled front): front={f_w} left={l_w}");
}

#[test]
fn silhouette_diff_computes_exact_iou_and_cyan_red_overlap_colors() {
    let (ref_img, test_img) = (rgba_rect(64, 64, 10, 10, 40, 40), rgba_rect(64, 64, 20, 10, 50, 40));
    let diff = compose_silhouette_diff(&ref_img, &test_img).expect("silhouette diff");
    assert_eq!((diff.intersection_pixels, diff.ref_only_pixels, diff.test_only_pixels, diff.union_pixels), (600, 300, 300, 1200));
    assert!((diff.iou - 0.5).abs() < 1e-9);
    assert_eq!(diff.image.get_pixel(15, 20).0, [0, 224, 240]);
    assert_eq!(diff.image.get_pixel(25, 20).0, [230, 236, 244]);
    assert_eq!(diff.image.get_pixel(45, 20).0, [240, 56, 68]);
    let perfect = compose_silhouette_diff(&ref_img, &ref_img).expect("perfect diff");
    assert!((perfect.iou - 1.0).abs() < 1e-9 && perfect.ref_only_pixels == 0 && perfect.test_only_pixels == 0);
    assert!(compose_silhouette_diff(&ref_img, &rgba_rect(32, 32, 0, 0, 10, 10)).is_err());
}

#[test]
fn camera_padding_preserves_head_and_body_guide_alignment() {
    let fg = [228, 103, 79];
    let sprite = padded_sprite_rgb(400, 400, [12, 15, 25], fg, [110, 48, 290, 295]);
    let views = TurnaroundViews { head_front: Some(sprite.clone()), body_front: Some(sprite), ..Default::default() };
    let ticks = project_orthographic_ticks(1., 1.5, &[("Crown", 1.44, false), ("Eyeline", 1.28, false), ("Chin", 1.13, true)]);
    let cfg = TurnaroundSheetConfig {
        head_ruler_ticks: Some(ticks), body_camera_y_bounds: Some((-0.52, 1.48)),
        metadata: TurnaroundMetadata { height_cm: 124., ..Default::default() }, ..Default::default()
    };
    let sheet = compose_turnaround_sheet(&views, &cfg);
    for (y, height) in [(136, 280), (478, 360)] {
        let (_, crown, _, chin, pixels) = measure_tile_fg_bounds(&sheet, 144, y, 368, height, fg);
        assert!(pixels > 5000);
        for (row, tick, guide) in [(crown, [214, 224, 238], [74, 100, 138]), (chin, [125, 168, 224], [125, 168, 224])] {
            assert!((row-2..=row+2).any(|r| sheet.get_pixel(128, r).0 == tick && sheet.get_pixel(145, r).0 == guide), "guide missing near {row}");
        }
    }
}
