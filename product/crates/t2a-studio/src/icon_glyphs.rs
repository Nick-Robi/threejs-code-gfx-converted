use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

use crate::icons::IconKind;

fn pt(rect: Rect, nx: f32, ny: f32) -> Pos2 {
    Pos2::new(rect.left() + nx * rect.width(), rect.top() + ny * rect.height())
}

pub fn draw_extended_icon(painter: &Painter, rect: Rect, kind: IconKind, color: Color32) {
    let s = Stroke::new(1.5, color);
    let thin = Stroke::new(1.2, color);
    match kind {
        IconKind::FileNew => {
            let pts = vec![
                pt(rect, 0.22, 0.12),
                pt(rect, 0.62, 0.12),
                pt(rect, 0.80, 0.30),
                pt(rect, 0.80, 0.88),
                pt(rect, 0.22, 0.88),
            ];
            painter.add(Shape::closed_line(pts, s));
            painter.line_segment([pt(rect, 0.50, 0.48), pt(rect, 0.50, 0.72)], s);
            painter.line_segment([pt(rect, 0.38, 0.60), pt(rect, 0.62, 0.60)], s);
        }
        IconKind::Save => {
            let box_r = Rect::from_min_max(pt(rect, 0.16, 0.16), pt(rect, 0.84, 0.84));
            painter.rect_stroke(box_r, CornerRadius::same(2), s, StrokeKind::Inside);
            let label = Rect::from_min_max(pt(rect, 0.30, 0.16), pt(rect, 0.66, 0.42));
            painter.rect_stroke(label, CornerRadius::same(1), thin, StrokeKind::Inside);
            let slot = Rect::from_min_max(pt(rect, 0.30, 0.56), pt(rect, 0.70, 0.84));
            painter.rect_stroke(slot, CornerRadius::same(1), thin, StrokeKind::Inside);
        }
        IconKind::FolderJob => {
            let pts = vec![
                pt(rect, 0.10, 0.22),
                pt(rect, 0.42, 0.22),
                pt(rect, 0.52, 0.34),
                pt(rect, 0.90, 0.34),
                pt(rect, 0.90, 0.82),
                pt(rect, 0.10, 0.82),
            ];
            painter.add(Shape::closed_line(pts, s));
            painter.circle_filled(pt(rect, 0.50, 0.58), 2.1, color);
        }
        IconKind::CodeFile => {
            painter.line_segment([pt(rect, 0.36, 0.30), pt(rect, 0.14, 0.50)], s);
            painter.line_segment([pt(rect, 0.14, 0.50), pt(rect, 0.36, 0.70)], s);
            painter.line_segment([pt(rect, 0.64, 0.30), pt(rect, 0.86, 0.50)], s);
            painter.line_segment([pt(rect, 0.86, 0.50), pt(rect, 0.64, 0.70)], s);
            painter.line_segment([pt(rect, 0.56, 0.22), pt(rect, 0.44, 0.78)], s);
        }
        IconKind::Library => {
            for (x0, x1, top_y) in [(0.16, 0.34, 0.18), (0.41, 0.59, 0.18), (0.66, 0.84, 0.26)] {
                let r = Rect::from_min_max(pt(rect, x0, top_y), pt(rect, x1, 0.84));
                painter.rect_stroke(r, CornerRadius::same(1), s, StrokeKind::Inside);
            }
        }
        IconKind::SceneTree => {
            let root = Rect::from_min_max(pt(rect, 0.14, 0.16), pt(rect, 0.40, 0.36));
            painter.rect_stroke(root, CornerRadius::same(1), s, StrokeKind::Inside);
            painter.line_segment([pt(rect, 0.26, 0.36), pt(rect, 0.26, 0.78)], s);
            painter.line_segment([pt(rect, 0.26, 0.54), pt(rect, 0.52, 0.54)], s);
            painter.line_segment([pt(rect, 0.26, 0.78), pt(rect, 0.52, 0.78)], s);
            let c1 = Rect::from_min_max(pt(rect, 0.52, 0.44), pt(rect, 0.86, 0.62));
            let c2 = Rect::from_min_max(pt(rect, 0.52, 0.68), pt(rect, 0.86, 0.86));
            painter.rect_stroke(c1, CornerRadius::same(1), thin, StrokeKind::Inside);
            painter.rect_stroke(c2, CornerRadius::same(1), thin, StrokeKind::Inside);
        }
        IconKind::Settings => {
            let c = rect.center();
            let r_outer = rect.width().min(rect.height()) * 0.40;
            let r_mid = rect.width().min(rect.height()) * 0.29;
            let r_inner = rect.width().min(rect.height()) * 0.13;
            painter.circle_stroke(c, r_mid, s);
            painter.circle_stroke(c, r_inner, thin);
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (dx, dy) = (ang.cos(), ang.sin());
                painter.line_segment(
                    [
                        Pos2::new(c.x + dx * r_mid, c.y + dy * r_mid),
                        Pos2::new(c.x + dx * r_outer, c.y + dy * r_outer),
                    ],
                    s,
                );
            }
        }
        IconKind::Search => {
            let c = pt(rect, 0.43, 0.43);
            let r = rect.width().min(rect.height()) * 0.27;
            painter.circle_stroke(c, r, s);
            painter.line_segment([pt(rect, 0.62, 0.62), pt(rect, 0.86, 0.86)], s);
        }
        IconKind::Terminal => {
            let box_r = Rect::from_min_max(pt(rect, 0.12, 0.18), pt(rect, 0.88, 0.82));
            painter.rect_stroke(box_r, CornerRadius::same(2), s, StrokeKind::Inside);
            painter.line_segment([pt(rect, 0.26, 0.40), pt(rect, 0.42, 0.52)], s);
            painter.line_segment([pt(rect, 0.42, 0.52), pt(rect, 0.26, 0.64)], s);
            painter.line_segment([pt(rect, 0.50, 0.64), pt(rect, 0.72, 0.64)], s);
        }
        IconKind::PanelLeft => {
            let box_r = Rect::from_min_max(pt(rect, 0.12, 0.16), pt(rect, 0.88, 0.84));
            painter.rect_stroke(box_r, CornerRadius::same(2), s, StrokeKind::Inside);
            let side = Rect::from_min_max(pt(rect, 0.12, 0.16), pt(rect, 0.40, 0.84));
            painter.rect_filled(side, CornerRadius::same(1), color);
        }
        IconKind::PanelRight => {
            let box_r = Rect::from_min_max(pt(rect, 0.12, 0.16), pt(rect, 0.88, 0.84));
            painter.rect_stroke(box_r, CornerRadius::same(2), s, StrokeKind::Inside);
            let side = Rect::from_min_max(pt(rect, 0.60, 0.16), pt(rect, 0.88, 0.84));
            painter.rect_filled(side, CornerRadius::same(1), color);
        }
        IconKind::PanelBottom => {
            let box_r = Rect::from_min_max(pt(rect, 0.12, 0.16), pt(rect, 0.88, 0.84));
            painter.rect_stroke(box_r, CornerRadius::same(2), s, StrokeKind::Inside);
            let bar = Rect::from_min_max(pt(rect, 0.12, 0.58), pt(rect, 0.88, 0.84));
            painter.rect_filled(bar, CornerRadius::same(1), color);
        }
        IconKind::Grid => {
            for t in [0.34, 0.66] {
                painter.line_segment([pt(rect, t, 0.14), pt(rect, t, 0.86)], s);
                painter.line_segment([pt(rect, 0.14, t), pt(rect, 0.86, t)], s);
            }
        }
        IconKind::Camera => {
            let body = Rect::from_min_max(pt(rect, 0.12, 0.28), pt(rect, 0.68, 0.74));
            painter.rect_stroke(body, CornerRadius::same(2), s, StrokeKind::Inside);
            let pts = vec![
                pt(rect, 0.68, 0.42),
                pt(rect, 0.90, 0.30),
                pt(rect, 0.90, 0.72),
                pt(rect, 0.68, 0.60),
            ];
            painter.add(Shape::closed_line(pts, s));
        }
        IconKind::Check => {
            painter.line_segment([pt(rect, 0.18, 0.54), pt(rect, 0.40, 0.76)], s);
            painter.line_segment([pt(rect, 0.40, 0.76), pt(rect, 0.82, 0.26)], s);
        }
        IconKind::Copy => {
            let back = Rect::from_min_max(pt(rect, 0.34, 0.14), pt(rect, 0.84, 0.68));
            painter.rect_stroke(back, CornerRadius::same(2), thin, StrokeKind::Inside);
            let front = Rect::from_min_max(pt(rect, 0.16, 0.32), pt(rect, 0.66, 0.86));
            painter.rect_stroke(front, CornerRadius::same(2), s, StrokeKind::Inside);
        }
        IconKind::Refresh => {
            let c = rect.center();
            let r = rect.width().min(rect.height()) * 0.34;
            let mut pts = Vec::with_capacity(14);
            for i in 0..14 {
                let ang = 0.30 + (i as f32 / 13.0) * std::f32::consts::TAU * 0.78;
                pts.push(Pos2::new(c.x + ang.cos() * r, c.y + ang.sin() * r));
            }
            painter.add(Shape::line(pts, s));
            painter.line_segment([pt(rect, 0.72, 0.16), pt(rect, 0.82, 0.38)], s);
            painter.line_segment([pt(rect, 0.60, 0.36), pt(rect, 0.82, 0.38)], s);
        }
        IconKind::ChevronLeft => {
            painter.line_segment([pt(rect, 0.64, 0.22), pt(rect, 0.34, 0.50)], s);
            painter.line_segment([pt(rect, 0.34, 0.50), pt(rect, 0.64, 0.78)], s);
        }
        IconKind::ChevronRight => {
            painter.line_segment([pt(rect, 0.36, 0.22), pt(rect, 0.66, 0.50)], s);
            painter.line_segment([pt(rect, 0.66, 0.50), pt(rect, 0.36, 0.78)], s);
        }
        IconKind::Help => {
            let c = rect.center();
            let r = rect.width().min(rect.height()) * 0.40;
            painter.circle_stroke(c, r, s);
            painter.line_segment([pt(rect, 0.50, 0.32), pt(rect, 0.50, 0.56)], s);
            painter.circle_filled(pt(rect, 0.50, 0.70), 1.3, color);
        }
        IconKind::SparkPreset => {
            painter.line_segment([pt(rect, 0.50, 0.12), pt(rect, 0.50, 0.88)], thin);
            painter.line_segment([pt(rect, 0.12, 0.50), pt(rect, 0.88, 0.50)], thin);
            let pts = vec![
                pt(rect, 0.50, 0.24),
                pt(rect, 0.76, 0.50),
                pt(rect, 0.50, 0.76),
                pt(rect, 0.24, 0.50),
            ];
            painter.add(Shape::closed_line(pts, s));
        }
        IconKind::Close => {
            painter.line_segment([pt(rect, 0.22, 0.22), pt(rect, 0.78, 0.78)], s);
            painter.line_segment([pt(rect, 0.78, 0.22), pt(rect, 0.22, 0.78)], s);
        }
        _ => {}
    }
}
