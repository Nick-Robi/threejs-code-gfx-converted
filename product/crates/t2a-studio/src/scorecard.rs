use egui::{CornerRadius, Frame, Margin, Stroke, Ui};
use t2a_types::ParityReport;

use crate::channel_ops::evaluate_scorecard_gates;
use crate::fonts::{text_body, text_medium, text_mono, text_mono_medium};
use crate::theme::{
    section_heading, BG_SURFACE, BORDER_SUBTLE, CRIMSON, CRIMSON_BG, EMERALD, EMERALD_BG,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};

fn render_metric_row(
    ui: &mut Ui,
    label: &str,
    value: &str,
    threshold_line: &str,
    pass: bool,
) {
    let (row_bg, row_border, badge_bg, badge_fg) = if pass {
        (BG_SURFACE, BORDER_SUBTLE, EMERALD_BG, EMERALD)
    } else {
        (CRIMSON_BG, CRIMSON.linear_multiply(0.55), CRIMSON_BG, CRIMSON)
    };
    Frame::NONE
        .fill(row_bg)
        .stroke(Stroke::new(1.0, row_border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(9, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(text_medium(label, 12.0, TEXT_SECONDARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    Frame::NONE
                        .fill(badge_bg)
                        .stroke(Stroke::new(1.0, badge_fg.linear_multiply(0.55)))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(5, 1))
                        .show(ui, |ui| {
                            ui.label(text_mono_medium(if pass { "PASS" } else { "FAIL" }, 11.5, badge_fg));
                        });
                    ui.label(text_mono_medium(value, 13.5, TEXT_PRIMARY));
                });
            });
            ui.add_space(2.0);
            ui.label(text_mono(threshold_line, 11.5, TEXT_MUTED));
        });
}

pub fn render_parity_scorecard(ui: &mut Ui, report: Option<&ParityReport>) {
    ui.horizontal(|ui| {
        section_heading(ui, "Parity QA Scorecard");
        if let Some(r) = report {
            let (lbl, bg, col) = if r.passed {
                ("14/14 PASS", EMERALD_BG, EMERALD)
            } else {
                ("PARITY FAIL", CRIMSON_BG, CRIMSON)
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                Frame::NONE
                    .fill(bg)
                    .stroke(Stroke::new(1.0, col.linear_multiply(0.6)))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(7, 2))
                    .show(ui, |ui| {
                        ui.label(text_mono_medium(lbl, 11.5, col));
                    });
            });
        }
    });
    ui.add_space(6.0);

    let Some(r) = report else {
        ui.label(text_body(
            "Run Translate & Bake or load a job to inspect 14-view Khronos PBR Neutral metrics.",
            12.0,
            TEXT_MUTED,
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

    for (idx, (label, val, line, pass)) in rows.iter().enumerate() {
        if idx > 0 {
            ui.add_space(3.0);
        }
        render_metric_row(ui, label, val, line, *pass);
    }
}
