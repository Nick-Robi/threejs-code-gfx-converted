use egui::{CornerRadius, Frame, Margin, Pos2, Rect, Stroke, Ui};
use t2a_types::ParityReport;

use crate::channel_ops::evaluate_scorecard_gates;
use crate::fonts::{text_body, text_medium, text_mono, text_mono_medium};
use crate::theme::{hairline_divider, section_heading, StudioPalette};

fn render_metric_row(
    ui: &mut Ui,
    p: &StudioPalette,
    label: &str,
    value: &str,
    threshold_line: &str,
    pass: bool,
) {
    let row_bg = if pass { p.bg_card } else { p.fail_bg };
    let status_col = if pass { p.pass } else { p.fail };
    let resp = Frame::NONE
        .fill(row_bg)
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(text_medium(label, 12.0, p.ink_primary));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(text_mono_medium(
                        if pass { "PASS" } else { "FAIL" },
                        11.0,
                        status_col,
                    ));
                    let (dot_rect, _) =
                        ui.allocate_exact_size(egui::vec2(6.0, 14.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 2.5, status_col);
                    ui.label(text_mono_medium(value, 13.5, p.ink_primary));
                });
            });
            ui.add_space(1.0);
            ui.label(text_mono(threshold_line, 11.0, p.ink_muted));
        })
        .response;
    if !pass {
        let r = resp.rect;
        ui.painter().rect_filled(
            Rect::from_min_max(Pos2::new(r.left(), r.top() + 2.0), Pos2::new(r.left() + 2.5, r.bottom() - 2.0)),
            CornerRadius::ZERO,
            p.fail,
        );
    }
}

pub fn render_parity_scorecard(ui: &mut Ui, p: &StudioPalette, report: Option<&ParityReport>) {
    ui.horizontal(|ui| {
        section_heading(ui, p, "Parity QA");
        if let Some(r) = report {
            let (lbl, bg, col, border) = if r.passed {
                ("14/14 PASS", p.pass_bg, p.pass, p.pass_border)
            } else {
                ("PARITY FAIL", p.fail_bg, p.fail, p.fail_border)
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                Frame::NONE
                    .fill(bg)
                    .stroke(Stroke::new(1.0, border))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(7, 2))
                    .show(ui, |ui| {
                        ui.label(text_mono_medium(lbl, 11.0, col));
                    });
            });
        }
    });
    ui.add_space(6.0);

    let Some(r) = report else {
        ui.label(text_body(
            "Run Translate & Bake or load a job to inspect 14-view Khronos PBR Neutral metrics.",
            12.0,
            p.ink_muted,
        ));
        return;
    };

    let (a, t) = (&r.aggregate, &r.thresholds);
    let gates = evaluate_scorecard_gates(a, t);
    let rows = [
        (
            "NVIDIA FLIP",
            format!("{:.4}", a.flip_mean),
            format!("Gate < {:.2}  ·  max {:.3}", t.flip_mean_max, a.flip_max_view),
            gates.flip,
        ),
        (
            "Silhouette IoU",
            format!("{:.4}", a.silhouette_iou_mean),
            format!("Gate ≥ {:.2}  ·  min {:.3}", t.silhouette_iou_min, a.silhouette_iou_min),
            gates.iou,
        ),
        (
            "Unlit Albedo dE00",
            format!("{:.2}", a.albedo_delta_e00_mean),
            format!(
                "Gate < {:.1}  ·  p95 {:.2} (< {:.1})",
                t.albedo_delta_e00_mean_max, a.albedo_delta_e00_p95, t.albedo_delta_e00_p95_max
            ),
            gates.albedo,
        ),
        (
            "Structural SSIM",
            format!("{:.4}", a.ssim_mean),
            format!("Gate ≥ {:.2}  ·  min {:.3}", t.ssim_min, a.ssim_min),
            gates.ssim,
        ),
        (
            "World Normal Err",
            format!("{:.2}°", a.world_normal_error_mean_deg),
            format!(
                "Gate < {:.1}°  ·  p95 {:.2}° (< {:.1}°)",
                t.world_normal_error_mean_deg_max,
                a.world_normal_error_p95_deg,
                t.world_normal_error_p95_deg_max
            ),
            gates.normal,
        ),
    ];

    Frame::NONE
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(1))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (idx, (label, val, line, pass)) in rows.iter().enumerate() {
                if idx > 0 {
                    hairline_divider(ui, p);
                }
                render_metric_row(ui, p, label, val, line, *pass);
            }
        });
}
