use t2a_types::{
    ParityAggregateMetrics, ParityCameraViewKind, ParityFailedView, ParityThresholds,
    ParityViewCheck, ParityViewFailure, ParityViewMetrics, T2aError, T2aResult,
};

use crate::contact_sheet::view_kind_label;
use crate::metrics::{percentile_f64, GreenChannelCheck};

pub(crate) struct ViewGateSummary<'a> {
    pub metrics: &'a ParityViewMetrics,
    pub albedo_samples: &'a [f64],
    pub normal_samples: &'a [f64],
    pub green_check: GreenChannelCheck,
}

pub(crate) fn camera_id(view: ParityCameraViewKind) -> String {
    format!("view_{:02} ({})", view.index(), view_kind_label(view))
}

fn valid_distance(value: f64) -> bool {
    value.is_finite() && value >= 0.0
}

fn valid_thresholds(t: &ParityThresholds) -> bool {
    (0.0..=1.0).contains(&t.flip_mean_max)
        && (0.0..=1.0).contains(&t.silhouette_iou_min)
        && valid_distance(t.albedo_delta_e00_mean_max)
        && valid_distance(t.albedo_delta_e00_p95_max)
        && (-1.0..=1.0).contains(&t.ssim_min)
        && (0.0..=180.0).contains(&t.world_normal_error_mean_deg_max)
        && (0.0..=180.0).contains(&t.world_normal_error_p95_deg_max)
}

fn valid_metrics(v: &ParityViewMetrics) -> bool {
    (0.0..=1.0).contains(&v.flip_mean)
        && (0.0..=1.0).contains(&v.flip_p95)
        && v.silhouette_iou > 0.0
        && v.silhouette_iou <= 1.0
        && valid_distance(v.albedo_delta_e00_mean)
        && valid_distance(v.albedo_delta_e00_p95)
        && (-1.0..=1.0).contains(&v.ssim)
        && (0.0..=180.0).contains(&v.world_normal_error_mean_deg)
        && (0.0..=180.0).contains(&v.world_normal_error_p95_deg)
}

pub fn view_failures(v: &ParityViewMetrics, t: &ParityThresholds) -> Vec<ParityViewFailure> {
    use ParityViewCheck as Check;
    let below = |check, value: f64, limit: f64| (check, value, limit, value < limit);
    let at_least = |check, value: f64, limit: f64| (check, value, limit, value >= limit);
    [
        below(Check::FlipMean, v.flip_mean, t.flip_mean_max),
        at_least(Check::SilhouetteIou, v.silhouette_iou, t.silhouette_iou_min),
        below(
            Check::AlbedoDeltaE00Mean,
            v.albedo_delta_e00_mean,
            t.albedo_delta_e00_mean_max,
        ),
        below(
            Check::AlbedoDeltaE00P95,
            v.albedo_delta_e00_p95,
            t.albedo_delta_e00_p95_max,
        ),
        at_least(Check::Ssim, v.ssim, t.ssim_min),
        below(
            Check::WorldNormalErrorMean,
            v.world_normal_error_mean_deg,
            t.world_normal_error_mean_deg_max,
        ),
        below(
            Check::WorldNormalErrorP95,
            v.world_normal_error_p95_deg,
            t.world_normal_error_p95_deg_max,
        ),
    ]
    .into_iter()
    .filter(|&(_, _, _, passed)| !passed)
    .map(|(check, value, limit, _)| ParityViewFailure {
        check,
        value,
        limit,
    })
    .collect()
}

pub fn view_passes_thresholds(v: &ParityViewMetrics, t: &ParityThresholds) -> bool {
    valid_thresholds(t) && valid_metrics(v) && view_failures(v, t).is_empty()
}

pub fn describe_failed_view(failed: &ParityFailedView) -> String {
    let parts: Vec<String> = failed
        .failures
        .iter()
        .map(|f| format!("{} {:.4} (limit {:.4})", f.check.label(), f.value, f.limit))
        .collect();
    format!("{} failed {}", camera_id(failed.view), parts.join(", "))
}

fn failed_views(t: &ParityThresholds, views: &[ViewGateSummary<'_>]) -> Vec<ParityFailedView> {
    views
        .iter()
        .filter_map(|e| {
            let mut failures = view_failures(e.metrics, t);
            if e.green_check.inverted_green_detected {
                failures.push(ParityViewFailure {
                    check: ParityViewCheck::NormalGreenChannel,
                    value: e.green_check.mean_deg,
                    limit: e.green_check.mean_deg_flipped,
                });
            }
            (!failures.is_empty()).then_some(ParityFailedView {
                view: e.metrics.view,
                failures,
            })
        })
        .collect()
}

pub(crate) struct GateOutcome {
    pub aggregate: ParityAggregateMetrics,
    pub failed_views: Vec<ParityFailedView>,
    pub reasons: Vec<String>,
}

fn validate_views(views: &[ViewGateSummary<'_>]) -> T2aResult<()> {
    for view in ParityCameraViewKind::ALL {
        let count = views.iter().filter(|e| e.metrics.view == view).count();
        if count != 1 {
            return Err(T2aError::Qa(format!(
                "{} expected one comparison, got {count}",
                camera_id(view)
            )));
        }
    }
    for e in views {
        if e.albedo_samples.is_empty() || e.albedo_samples.len() != e.normal_samples.len() {
            return Err(T2aError::Qa(format!(
                "{} missing or inconsistent foreground samples",
                camera_id(e.metrics.view)
            )));
        }
        if !valid_metrics(e.metrics)
            || !e.green_check.mean_deg.is_finite()
            || !e.green_check.mean_deg_flipped.is_finite()
        {
            return Err(T2aError::Qa(format!(
                "{} invalid or non-finite parity metrics",
                camera_id(e.metrics.view)
            )));
        }
    }
    Ok(())
}

fn aggregate_metrics(views: &[ViewGateSummary<'_>]) -> T2aResult<ParityAggregateMetrics> {
    validate_views(views)?;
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
    let silhouette_iou_mean = views.iter().map(|e| e.metrics.silhouette_iou).sum::<f64>() / n;
    let albedo_delta_e00_mean = views
        .iter()
        .map(|e| e.metrics.albedo_delta_e00_mean)
        .sum::<f64>()
        / n;
    let ssim_mean = views.iter().map(|e| e.metrics.ssim).sum::<f64>() / n;
    let ssim_min = views.iter().map(|e| e.metrics.ssim).fold(1.0_f64, f64::min);
    let world_normal_error_mean_deg = views
        .iter()
        .map(|e| e.metrics.world_normal_error_mean_deg)
        .sum::<f64>()
        / n;

    let mut all_albedo: Vec<f64> = views
        .iter()
        .flat_map(|e| e.albedo_samples.iter().copied())
        .collect();
    let albedo_delta_e00_p95 = percentile_f64(&mut all_albedo, 95.0);

    let mut all_normal: Vec<f64> = views
        .iter()
        .flat_map(|e| e.normal_samples.iter().copied())
        .collect();
    let world_normal_error_p95_deg = percentile_f64(&mut all_normal, 95.0);

    if ![
        flip_mean,
        silhouette_iou_mean,
        albedo_delta_e00_mean,
        albedo_delta_e00_p95,
        ssim_mean,
        world_normal_error_mean_deg,
        world_normal_error_p95_deg,
    ]
    .into_iter()
    .all(f64::is_finite)
    {
        return Err(T2aError::Qa(
            "non-finite aggregate parity metrics".to_string(),
        ));
    }

    Ok(ParityAggregateMetrics {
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
    })
}

pub(crate) fn evaluate_gates(
    t: &ParityThresholds,
    views: &[ViewGateSummary<'_>],
) -> T2aResult<GateOutcome> {
    if !valid_thresholds(t) {
        return Err(T2aError::Qa(
            "invalid or non-finite parity thresholds".to_string(),
        ));
    }
    let agg = aggregate_metrics(views)?;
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

    let failed_views = failed_views(t, views);
    reasons.extend(failed_views.iter().map(describe_failed_view));
    Ok(GateOutcome {
        aggregate: agg,
        failed_views,
        reasons,
    })
}
