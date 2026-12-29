use egui::{Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

use crate::fonts::font_mono_medium;
use crate::theme::StudioPalette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Cube,
    Skeleton,
    SplitDiff,
    UvGrid,
    Outputs,
    FolderOpen,
    History,
    CloudCompute,
    Play,
    Stop,
    ResetCam,
    HealthOk,
    HealthWarn,
    HealthError,
    HealthProbe,
    ThemeLight,
    ThemeDark,
    FileNew,
    Save,
    FolderJob,
    CodeFile,
    Library,
    SceneTree,
    Settings,
    Search,
    Terminal,
    PanelLeft,
    PanelRight,
    PanelBottom,
    Grid,
    Camera,
    Check,
    Copy,
    Refresh,
    ChevronLeft,
    ChevronRight,
    Help,
    SparkPreset,
    Close,
}

fn map_icon_pt(rect: Rect, x: f32, y: f32) -> Pos2 {
    Pos2::new(
        rect.left() + (x / 64.0) * rect.width(),
        rect.top() + (y / 64.0) * rect.height(),
    )
}

pub fn draw_translation_prism(painter: &Painter, rect: Rect) {
    let radius = ((14.0 / 64.0) * rect.width()).round().clamp(3.0, 14.0) as u8;
    painter.rect_filled(rect, CornerRadius::same(radius), Color32::from_rgb(11, 12, 14));
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0, Color32::from_rgb(42, 46, 56)),
        StrokeKind::Inside,
    );

    let p = |x: f32, y: f32| map_icon_pt(rect, x, y);

    painter.add(Shape::convex_polygon(
        vec![p(32.0, 10.6), p(49.38, 20.64), p(32.0, 30.67), p(14.62, 20.64)],
        Color32::from_rgb(234, 240, 246),
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![p(32.0, 10.6), p(49.38, 20.64), p(32.0, 30.67)],
        Color32::from_rgb(203, 215, 228),
        Stroke::NONE,
    ));

    painter.add(Shape::convex_polygon(
        vec![p(13.47, 22.63), p(30.85, 32.66), p(30.85, 52.74), p(13.47, 42.7)],
        Color32::from_rgb(125, 180, 216),
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![p(17.12, 28.95), p(27.2, 34.77), p(27.2, 46.41), p(17.12, 40.59)],
        Color32::from_rgb(18, 22, 28),
        Stroke::NONE,
    ));
    let chev_stroke = Stroke::new((rect.width() / 20.0).clamp(1.2, 2.2), Color32::from_rgb(184, 219, 240));
    painter.line_segment([p(19.6, 33.4), p(24.6, 39.2)], chev_stroke);
    painter.line_segment([p(24.6, 39.2), p(19.6, 40.2)], chev_stroke);

    painter.add(Shape::convex_polygon(
        vec![p(33.15, 32.66), p(50.53, 22.63), p(50.53, 42.7), p(33.15, 52.74)],
        Color32::from_rgb(229, 160, 64),
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![p(33.15, 32.66), p(50.53, 22.63), p(50.53, 32.26), p(33.15, 42.3)],
        Color32::from_rgba_unmultiplied(246, 202, 131, 72),
        Stroke::NONE,
    ));
}

pub(crate) fn pt(rect: Rect, nx: f32, ny: f32) -> Pos2 {
    Pos2::new(rect.left() + nx * rect.width(), rect.top() + ny * rect.height())
}

pub fn draw_icon(painter: &Painter, rect: Rect, kind: IconKind, color: Color32) {
    let s = Stroke::new(1.5, color);
    match kind {
        IconKind::Cube => {
            let top = pt(rect, 0.50, 0.10);
            let rt = pt(rect, 0.88, 0.30);
            let rb = pt(rect, 0.88, 0.70);
            let bot = pt(rect, 0.50, 0.90);
            let lb = pt(rect, 0.12, 0.70);
            let lt = pt(rect, 0.12, 0.30);
            let mid = pt(rect, 0.50, 0.50);
            painter.add(Shape::closed_line(vec![top, rt, rb, bot, lb, lt], s));
            painter.line_segment([lt, mid], s);
            painter.line_segment([rt, mid], s);
            painter.line_segment([mid, bot], s);
        }
        IconKind::Skeleton => {
            let a = pt(rect, 0.50, 0.14);
            let b = pt(rect, 0.50, 0.50);
            let c = pt(rect, 0.24, 0.84);
            let d = pt(rect, 0.76, 0.84);
            painter.line_segment([a, b], s);
            painter.line_segment([b, c], s);
            painter.line_segment([b, d], s);
            for joint in [a, b, c, d] {
                painter.circle_filled(joint, 2.0, color);
            }
        }
        IconKind::SplitDiff => {
            let box_r = Rect::from_min_max(pt(rect, 0.10, 0.16), pt(rect, 0.90, 0.84));
            painter.rect_stroke(box_r, CornerRadius::same(2), s, StrokeKind::Inside);
            painter.line_segment([pt(rect, 0.50, 0.08), pt(rect, 0.50, 0.92)], s);
            painter.line_segment([pt(rect, 0.36, 0.40), pt(rect, 0.24, 0.50)], s);
            painter.line_segment([pt(rect, 0.24, 0.50), pt(rect, 0.36, 0.60)], s);
            painter.line_segment([pt(rect, 0.64, 0.40), pt(rect, 0.76, 0.50)], s);
            painter.line_segment([pt(rect, 0.76, 0.50), pt(rect, 0.64, 0.60)], s);
        }
        IconKind::UvGrid => {
            let box_r = Rect::from_min_max(pt(rect, 0.12, 0.12), pt(rect, 0.88, 0.88));
            painter.rect_stroke(box_r, CornerRadius::same(1), s, StrokeKind::Inside);
            painter.line_segment([pt(rect, 0.50, 0.12), pt(rect, 0.50, 0.88)], s);
            painter.line_segment([pt(rect, 0.12, 0.50), pt(rect, 0.88, 0.50)], s);
            painter.line_segment([pt(rect, 0.12, 0.50), pt(rect, 0.50, 0.12)], Stroke::new(1.1, color));
        }
        IconKind::Outputs => {
            let l1 = vec![pt(rect, 0.50, 0.14), pt(rect, 0.88, 0.34), pt(rect, 0.50, 0.54), pt(rect, 0.12, 0.34)];
            painter.add(Shape::closed_line(l1, s));
            painter.add(Shape::line(
                vec![pt(rect, 0.12, 0.56), pt(rect, 0.50, 0.76), pt(rect, 0.88, 0.56)],
                s,
            ));
            painter.add(Shape::line(
                vec![pt(rect, 0.12, 0.72), pt(rect, 0.50, 0.90), pt(rect, 0.88, 0.72)],
                s,
            ));
        }
        IconKind::FolderOpen => {
            let pts = vec![
                pt(rect, 0.10, 0.22),
                pt(rect, 0.42, 0.22),
                pt(rect, 0.52, 0.34),
                pt(rect, 0.90, 0.34),
                pt(rect, 0.90, 0.82),
                pt(rect, 0.10, 0.82),
            ];
            painter.add(Shape::closed_line(pts, s));
        }
        IconKind::History => {
            let c = rect.center();
            let r = rect.width().min(rect.height()) * 0.38;
            painter.circle_stroke(c, r, s);
            painter.line_segment([c, Pos2::new(c.x, c.y - r * 0.58)], s);
            painter.line_segment([c, Pos2::new(c.x + r * 0.48, c.y + r * 0.22)], s);
        }
        IconKind::CloudCompute => {
            let r1 = Rect::from_min_max(pt(rect, 0.14, 0.18), pt(rect, 0.86, 0.46));
            let r2 = Rect::from_min_max(pt(rect, 0.14, 0.54), pt(rect, 0.86, 0.82));
            painter.rect_stroke(r1, CornerRadius::same(2), s, StrokeKind::Inside);
            painter.rect_stroke(r2, CornerRadius::same(2), s, StrokeKind::Inside);
            painter.circle_filled(pt(rect, 0.28, 0.32), 1.4, color);
            painter.circle_filled(pt(rect, 0.28, 0.68), 1.4, color);
        }
        IconKind::Play => {
            // WHY(invariant): Optical right shift (+0.05) centers `IconKind::Play` triangular glyph visually inside button bounds.
            painter.add(Shape::convex_polygon(
                vec![pt(rect, 0.26, 0.16), pt(rect, 0.86, 0.50), pt(rect, 0.26, 0.84)],
                color,
                Stroke::NONE,
            ));
        }
        IconKind::Stop => {
            let r = Rect::from_min_max(pt(rect, 0.22, 0.22), pt(rect, 0.78, 0.78));
            painter.rect_filled(r, CornerRadius::same(2), color);
        }
        IconKind::ResetCam => {
            let c = rect.center();
            let r = rect.width().min(rect.height()) * 0.34;
            let mut pts = Vec::with_capacity(14);
            for i in 0..14 {
                let ang = -0.35 + (i as f32 / 13.0) * std::f32::consts::TAU * 0.80;
                pts.push(Pos2::new(c.x + ang.cos() * r, c.y + ang.sin() * r));
            }
            painter.add(Shape::line(pts, s));
            painter.line_segment([pt(rect, 0.78, 0.18), pt(rect, 0.84, 0.42)], s);
            painter.line_segment([pt(rect, 0.60, 0.36), pt(rect, 0.84, 0.42)], s);
        }
        IconKind::HealthOk => {
            painter.circle_filled(rect.center(), rect.width() * 0.27, color);
        }
        IconKind::HealthWarn => {
            let pts = vec![pt(rect, 0.50, 0.12), pt(rect, 0.90, 0.84), pt(rect, 0.10, 0.84)];
            painter.add(Shape::closed_line(pts, s));
            painter.line_segment([pt(rect, 0.50, 0.38), pt(rect, 0.50, 0.60)], s);
            painter.circle_filled(pt(rect, 0.50, 0.72), 1.1, color);
        }
        IconKind::HealthError => {
            painter.line_segment([pt(rect, 0.22, 0.22), pt(rect, 0.78, 0.78)], s);
            painter.line_segment([pt(rect, 0.78, 0.22), pt(rect, 0.22, 0.78)], s);
        }
        IconKind::HealthProbe => {
            painter.circle_stroke(rect.center(), rect.width() * 0.30, s);
        }
        IconKind::ThemeLight => {
            let c = rect.center();
            let r = rect.width().min(rect.height());
            painter.circle_stroke(c, r * 0.19, s);
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (dx, dy) = (ang.cos(), ang.sin());
                painter.line_segment(
                    [
                        Pos2::new(c.x + dx * r * 0.30, c.y + dy * r * 0.30),
                        Pos2::new(c.x + dx * r * 0.43, c.y + dy * r * 0.43),
                    ],
                    s,
                );
            }
        }
        IconKind::ThemeDark => {
            let c = rect.center();
            let r1 = rect.width().min(rect.height()) * 0.38;
            let c2 = Pos2::new(c.x + r1 * 0.48, c.y - r1 * 0.36);
            let r2 = r1 * 0.84;
            let dx = c2.x - c.x;
            let dy = c2.y - c.y;
            let d = (dx * dx + dy * dy).sqrt();
            let alpha = dy.atan2(dx);
            let cos_t = ((r1 * r1 + d * d - r2 * r2) / (2.0 * r1 * d)).clamp(-1.0, 1.0);
            let theta1 = cos_t.acos();
            let a_start = alpha + theta1;
            let a_end = alpha - theta1 + std::f32::consts::TAU;
            let mut pts = Vec::with_capacity(32);
            for i in 0..=18 {
                let ang = a_start + (i as f32 / 18.0) * (a_end - a_start);
                pts.push(Pos2::new(c.x + ang.cos() * r1, c.y + ang.sin() * r1));
            }
            let p_end = pts[pts.len() - 1];
            let p_start = pts[0];
            let b_start = (p_end.y - c2.y).atan2(p_end.x - c2.x);
            let mut b_end = (p_start.y - c2.y).atan2(p_start.x - c2.x);
            if b_end > b_start {
                b_end -= std::f32::consts::TAU;
            }
            for i in 1..12 {
                let ang = b_start + (i as f32 / 12.0) * (b_end - b_start);
                pts.push(Pos2::new(c2.x + ang.cos() * r2, c2.y + ang.sin() * r2));
            }
            painter.add(Shape::closed_line(pts, s));
        }
        other => crate::icon_glyphs::draw_extended_icon(painter, rect, other, color),
    }
}

pub fn draw_wipe_handle(painter: &Painter, center: Pos2, p: &StudioPalette) {
    let pill = Rect::from_center_size(center, egui::vec2(26.0, 26.0));
    painter.rect_filled(pill, CornerRadius::same(13), p.bg_card);
    painter.rect_stroke(pill, CornerRadius::same(13), Stroke::new(1.5, p.accent), StrokeKind::Inside);

    let s = Stroke::new(1.5, p.ink_primary);
    for seg in [
        [Pos2::new(center.x - 3.0, center.y - 4.0), Pos2::new(center.x - 7.0, center.y)],
        [Pos2::new(center.x - 7.0, center.y), Pos2::new(center.x - 3.0, center.y + 4.0)],
        [Pos2::new(center.x + 3.0, center.y - 4.0), Pos2::new(center.x + 7.0, center.y)],
        [Pos2::new(center.x + 7.0, center.y), Pos2::new(center.x + 3.0, center.y + 4.0)],
    ] {
        painter.line_segment(seg, s);
    }
}

fn sample_magma_lut(t: f32) -> Color32 {
    const STOPS: [(f32, [u8; 3]); 7] = [
        (0.00, [0, 0, 4]),
        (0.16, [28, 16, 68]),
        (0.33, [79, 18, 123]),
        (0.50, [129, 37, 129]),
        (0.67, [181, 54, 122]),
        (0.84, [241, 119, 93]),
        (1.00, [252, 253, 191]),
    ];
    let clamped = t.clamp(0.0, 1.0);
    for pair in STOPS.windows(2) {
        let (t0, c0) = pair[0];
        let (t1, c1) = pair[1];
        if clamped <= t1 {
            let f = ((clamped - t0) / (t1 - t0).max(1e-5)).clamp(0.0, 1.0);
            let lerp = |a: u8, b: u8| -> u8 { ((a as f32) + (b as f32 - a as f32) * f).round() as u8 };
            return Color32::from_rgb(lerp(c0[0], c1[0]), lerp(c0[1], c1[1]), lerp(c0[2], c1[2]));
        }
    }
    Color32::from_rgb(252, 253, 191)
}

pub fn draw_magma_scale_bar(painter: &Painter, rect: Rect, overlay_pct: Option<u32>, p: &StudioPalette) {
    painter.rect_filled(rect, CornerRadius::same(6), p.bg_card);
    painter.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, p.border), StrokeKind::Inside);

    let inner = rect.shrink2(egui::vec2(12.0, 4.0));
    let label_font = font_mono_medium(11.5);
    let compact = inner.width() < 380.0;
    let prefix = match (overlay_pct, compact) {
        (Some(pct), true) => format!("FLIP {pct}%"),
        (Some(pct), false) => format!("FLIP Magma {pct}%"),
        (None, true) => "FLIP".to_string(),
        (None, false) => "FLIP Magma".to_string(),
    };
    let prefix_w = painter.layout_no_wrap(prefix.clone(), label_font.clone(), p.ink_muted).rect.width();
    let zero_w = painter.layout_no_wrap("0.0".to_string(), label_font.clone(), p.ink_primary).rect.width();
    let one_w = painter.layout_no_wrap("1.0".to_string(), label_font.clone(), p.ink_primary).rect.width();

    let bar_left = inner.left() + prefix_w + 12.0 + zero_w + 8.0;
    let bar_right = (inner.right() - one_w - 6.0).max(bar_left + 24.0).min(inner.right());
    let bar_rect = Rect::from_min_max(Pos2::new(bar_left, inner.top() + 3.0), Pos2::new(bar_right, inner.top() + 11.0));

    painter.text(Pos2::new(inner.left(), bar_rect.center().y), Align2::LEFT_CENTER, prefix, label_font.clone(), p.ink_muted);
    painter.text(Pos2::new(bar_rect.left() - 6.0, bar_rect.center().y), Align2::RIGHT_CENTER, "0.0", label_font.clone(), p.ink_primary);
    if bar_rect.right() + 6.0 + one_w <= rect.right() {
        painter.text(Pos2::new(bar_rect.right() + 6.0, bar_rect.center().y), Align2::LEFT_CENTER, "1.0", label_font.clone(), p.ink_primary);
    }

    let steps = 40usize;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let seg = Rect::from_min_max(
            Pos2::new(bar_rect.left() + bar_rect.width() * t0, bar_rect.top()),
            Pos2::new((bar_rect.left() + bar_rect.width() * t1 + 0.5).min(bar_rect.right()), bar_rect.bottom()),
        );
        painter.rect_filled(seg, CornerRadius::ZERO, sample_magma_lut((t0 + t1) * 0.5));
    }
    painter.rect_stroke(bar_rect, CornerRadius::same(2), Stroke::new(1.0, p.image_outline), StrokeKind::Inside);

    let ticks: &[(f32, &str)] = if bar_rect.width() < 180.0 {
        &[(0.05, "0.05"), (0.50, "0.50")]
    } else {
        &[(0.05, "0.05"), (0.25, "0.25"), (0.50, "0.50"), (0.75, "0.75")]
    };
    for &(t, tick_label) in ticks {
        let x = bar_rect.left() + bar_rect.width() * t;
        let is_gate = (t - 0.05_f32).abs() < 0.01;
        let tick_col = if is_gate { p.pass } else { p.border_strong };
        painter.line_segment([Pos2::new(x, bar_rect.bottom()), Pos2::new(x, bar_rect.bottom() + 3.0)], Stroke::new(1.2, tick_col));
        let (label_x, align) = if is_gate { (x.max(bar_rect.left() + 2.0), Align2::LEFT_TOP) } else { (x, Align2::CENTER_TOP) };
        painter.text(Pos2::new(label_x, bar_rect.bottom() + 4.0), align, tick_label, font_mono_medium(11.5), if is_gate { tick_col } else { p.ink_muted });
    }
}
