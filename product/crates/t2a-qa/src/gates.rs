use t2a_types::{ParityAggregateMetrics, ParityThresholds, ParityViewMetrics};

use crate::metrics::{percentile_f64, GreenChannelCheck};

pub(crate) struct ViewGateSummary<'a> {
    pub metrics: &'a ParityViewMetrics,
    pub albedo_samples: &'a [f64],
    pub normal_samples: &'a [f64],
    pub green_check: GreenChannelCheck,
}

pub fn view_passes_thresholds(v: &ParityViewMetrics, t: &ParityThresholds) -> bool {
    v.flip_mean < t.flip_mean_max
        && v.silhouette_iou >= t.silhouette_iou_min
        && v.albedo_delta_e00_mean < t.albedo_delta_e00_mean_max
        && v.albedo_delta_e00_p95 < t.albedo_delta_e00_p95_max
        && v.ssim >= t.ssim_min
        && v.world_normal_error_mean_deg < t.world_normal_error_mean_deg_max
        && v.world_normal_error_p95_deg < t.world_normal_error_p95_deg_max
}

pub(crate) fn aggregate_metrics(views: &[ViewGateSummary<'_>]) -> ParityAggregateMetrics {
    let n = views.len() as f64;
    let flip_mean = views.iter().map(|e| e.metrics.flip_mean).sum::<f64>() / n;
    let flip_max_view = views
        .iter()
        .map(|e| e.metrics.flip_mean)
        .fold(0.0_f64, f64::max);
    let silhouette_iou_min = views
        .iter()
        .map(|e| e.metrics.silhouette_iou)
        .fold(1.0_f64, f64::min);
    let silhouette_iou_mean = views
        .iter()
        .map(|e| e.metrics.silhouette_iou)
        .sum::<f64>()
        / n;
    let albedo_delta_e00_mean = views
        .iter()
        .map(|e| e.metrics.albedo_delta_e00_mean)
        .sum::<f64>()
        / n;
    let ssim_mean = views.iter().map(|e| e.metrics.ssim).sum::<f64>() / n;
    let ssim_min = views
        .iter()
        .map(|e| e.metrics.ssim)
        .fold(1.0_f64, f64::min);
    let world_normal_error_mean_deg = views
        .iter()
        .map(|e| e.metrics.world_normal_error_mean_deg)
        .sum::<f64>()
        / n;

    let mut all_albedo: Vec<f64> = views
        .iter()
        .flat_map(|e| e.albedo_samples.iter().copied())
        .collect();
    let albedo_delta_e00_p95 = if all_albedo.is_empty() {
        views
            .iter()
            .map(|e| e.metrics.albedo_delta_e00_p95)
            .fold(0.0_f64, f64::max)
    } else {
        percentile_f64(&mut all_albedo, 95.0)
    };

    let mut all_normal: Vec<f64> = views
        .iter()
        .flat_map(|e| e.normal_samples.iter().copied())
        .collect();
    let world_normal_error_p95_deg = if all_normal.is_empty() {
        views
            .iter()
            .map(|e| e.metrics.world_normal_error_p95_deg)
            .fold(0.0_f64, f64::max)
    } else {
        percentile_f64(&mut all_normal, 95.0)
    };

    ParityAggregateMetrics {
        flip_mean,
        flip_max_view,
        silhouette_iou_min,
        silhouette_iou_mean,
        albedo_delta_e00_mean,
        albedo_delta_e00_p95,
        ssim_mean,
        ssim_min,
        world_normal_error_mean_deg,
        world_normal_error_p95_deg,
    }
}

pub(crate) fn evaluate_gates(
    agg: &ParityAggregateMetrics,
    t: &ParityThresholds,
    views: &[ViewGateSummary<'_>],
) -> Vec<String> {
    let mut reasons = Vec::new();
    if agg.flip_mean >= t.flip_mean_max {
        reasons.push(format!(
            "FLIP mean {:.4} >= threshold {:.4}",
            agg.flip_mean, t.flip_mean_max
        ));
    }
    if agg.silhouette_iou_mean < t.silhouette_iou_min {
        reasons.push(format!(
            "silhouette IoU mean {:.4} < threshold {:.4}",
            agg.silhouette_iou_mean, t.silhouette_iou_min
        ));
    }
    if agg.albedo_delta_e00_mean >= t.albedo_delta_e00_mean_max {
        reasons.push(format!(
            "albedo dE00 mean {:.3} >= threshold {:.3}",
            agg.albedo_delta_e00_mean, t.albedo_delta_e00_mean_max
        ));
    }
    if agg.albedo_delta_e00_p95 >= t.albedo_delta_e00_p95_max {
        reasons.push(format!(
            "albedo dE00 p95 {:.3} >= threshold {:.3}",
            agg.albedo_delta_e00_p95, t.albedo_delta_e00_p95_max
        ));
    }
    if agg.ssim_mean < t.ssim_min {
        reasons.push(format!(
            "SSIM mean {:.4} < threshold {:.4}",
            agg.ssim_mean, t.ssim_min
        ));
    }
    if agg.world_normal_error_mean_deg >= t.world_normal_error_mean_deg_max {
        reasons.push(format!(
            "world normal error mean {:.3} deg >= threshold {:.3} deg",
            agg.world_normal_error_mean_deg, t.world_normal_error_mean_deg_max
        ));
    }
    if agg.world_normal_error_p95_deg >= t.world_normal_error_p95_deg_max {
        reasons.push(format!(
            "world normal error p95 {:.3} deg >= threshold {:.3} deg",
            agg.world_normal_error_p95_deg, t.world_normal_error_p95_deg_max
        ));
    }

    let flipped_views: Vec<String> = views
        .iter()
        .filter(|e| e.green_check.inverted_green_detected)
        .map(|e| format!("view_{:02}", e.metrics.view.index()))
        .collect();
    if !flipped_views.is_empty() {
        reasons.push(format!(
            "inverted DirectX -Y green normal channel detected on views: {}",
            flipped_views.join(", ")
        ));
    }
    reasons
}
