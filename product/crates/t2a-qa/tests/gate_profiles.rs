use t2a_qa::{describe_failed_view, view_failures, view_passes_thresholds};
use t2a_types::{
    ParityCameraViewKind as Camera, ParityComparisonMode as Mode, ParityFailedView,
    ParityGateProfile as Profile, ParityThresholds, ParityViewCheck as Check, ParityViewFailure,
    ParityViewMetrics,
};

fn clean_view(view: Camera) -> ParityViewMetrics {
    ParityViewMetrics {
        view,
        flip_mean: 0.005,
        flip_p95: 0.02,
        silhouette_iou: 1.0,
        albedo_delta_e00_mean: 0.6,
        albedo_delta_e00_p95: 1.2,
        ssim: 0.995,
        world_normal_error_mean_deg: 0.9,
        world_normal_error_p95_deg: 2.8,
        reference_image_uri: None,
        candidate_image_uri: None,
        flip_heatmap_uri: None,
    }
}

fn checks(view: &ParityViewMetrics, profile: Profile) -> Vec<Check> {
    view_failures(view, &profile.thresholds())
        .into_iter()
        .map(|f| f.check)
        .collect()
}

#[test]
fn a_missing_fin_fails_its_views_while_the_asset_mean_stays_above_the_limit() {
    let limits = Profile::SameRenderer.thresholds();
    let mut views: Vec<_> = Camera::ALL.into_iter().map(clean_view).collect();
    for (camera, iou) in [
        (Camera::OrthoFront, 0.9766),
        (Camera::OrthoBack, 0.9776),
        (Camera::Persp045, 0.9792),
        (Camera::Persp135, 0.9808),
        (Camera::Persp180, 0.9805),
    ] {
        views[camera.index()].silhouette_iou = iou;
    }
    views[Camera::OrthoRight.index()].world_normal_error_mean_deg = 2.8897;
    views[Camera::Persp090.index()].world_normal_error_mean_deg = 2.4887;
    let mean_iou = views.iter().map(|v| v.silhouette_iou).sum::<f64>() / 14.0;
    assert!(mean_iou >= limits.silhouette_iou_min, "{mean_iou}");
    let failed: Vec<_> = views
        .iter()
        .filter(|v| !view_passes_thresholds(v, &limits))
        .map(|v| v.view)
        .collect();
    assert_eq!(
        failed,
        [
            Camera::OrthoFront,
            Camera::OrthoBack,
            Camera::OrthoRight,
            Camera::Persp045,
            Camera::Persp090,
            Camera::Persp135,
            Camera::Persp180
        ]
    );
    assert_eq!(
        view_failures(&views[0], &limits),
        [ParityViewFailure {
            check: Check::SilhouetteIou,
            value: 0.9766,
            limit: 0.99
        }]
    );
}

#[test]
fn every_metric_is_gated_per_view_at_its_exact_limit() {
    let limits = Profile::SameRenderer.thresholds();
    let base = clean_view(Camera::OrthoTop);
    assert!(view_failures(&base, &limits).is_empty());
    type Setter = fn(&mut ParityViewMetrics, f64);
    let cases: [(Check, Setter, f64, f64); 7] = [
        (Check::FlipMean, |v, x| v.flip_mean = x, 0.05, 0.0499),
        (Check::SilhouetteIou, |v, x| v.silhouette_iou = x, 0.9899, 0.99),
        (Check::AlbedoDeltaE00Mean, |v, x| v.albedo_delta_e00_mean = x, 1.5, 1.499),
        (Check::AlbedoDeltaE00P95, |v, x| v.albedo_delta_e00_p95 = x, 3.0, 2.999),
        (Check::Ssim, |v, x| v.ssim = x, 0.9599, 0.96),
        (Check::WorldNormalErrorMean, |v, x| v.world_normal_error_mean_deg = x, 2.0, 1.999),
        (Check::WorldNormalErrorP95, |v, x| v.world_normal_error_p95_deg = x, 5.0, 4.999),
    ];
    for (check, set, bad, good) in cases {
        let mut view = base.clone();
        set(&mut view, bad);
        let failures = view_failures(&view, &limits);
        assert_eq!(failures.len(), 1, "{check:?}");
        assert_eq!((failures[0].check, failures[0].value), (check, bad));
        assert!(!view_passes_thresholds(&view, &limits));
        set(&mut view, good);
        assert!(view_passes_thresholds(&view, &limits), "{check:?}");
    }
}

#[test]
fn lod_profiles_relax_only_silhouette_and_normals() {
    let full = ParityThresholds::for_mode(Mode::SameRenderer);
    assert_eq!(Profile::SameRenderer.thresholds(), full);
    assert_eq!(Profile::for_mode(Mode::CrossEngine).thresholds(), ParityThresholds::for_mode(Mode::CrossEngine));
    let lod1 = Profile::Lod1.thresholds();
    let lod2 = Profile::Lod2.thresholds();
    for lod in [&lod1, &lod2] {
        assert_eq!(lod.silhouette_iou_min, 0.97);
        assert_eq!(lod.flip_mean_max, 0.05);
        assert_eq!(lod.albedo_delta_e00_mean_max, full.albedo_delta_e00_mean_max);
        assert_eq!(lod.albedo_delta_e00_p95_max, full.albedo_delta_e00_p95_max);
        assert_eq!(lod.ssim_min, full.ssim_min);
    }
    assert_eq!((lod1.world_normal_error_mean_deg_max, lod1.world_normal_error_p95_deg_max), (3.0, 7.5));
    assert_eq!((lod2.world_normal_error_mean_deg_max, lod2.world_normal_error_p95_deg_max), (4.0, 10.0));

    let mut view = clean_view(Camera::Persp090);
    view.silhouette_iou = 0.9779;
    view.world_normal_error_mean_deg = 2.52;
    view.world_normal_error_p95_deg = 5.87;
    assert_eq!(
        checks(&view, Profile::SameRenderer),
        [Check::SilhouetteIou, Check::WorldNormalErrorMean, Check::WorldNormalErrorP95]
    );
    assert!(checks(&view, Profile::Lod1).is_empty());
    view.world_normal_error_mean_deg = 3.8;
    assert_eq!(checks(&view, Profile::Lod1), [Check::WorldNormalErrorMean]);
    assert!(checks(&view, Profile::Lod2).is_empty());
    view.world_normal_error_p95_deg = 89.9;
    view.silhouette_iou = 0.9699;
    view.albedo_delta_e00_p95 = 3.37;
    assert_eq!(
        checks(&view, Profile::Lod2),
        [Check::SilhouetteIou, Check::AlbedoDeltaE00P95, Check::WorldNormalErrorP95]
    );
}

#[test]
fn failed_view_descriptions_carry_camera_metric_value_and_limit() {
    let line = describe_failed_view(&ParityFailedView {
        view: Camera::Persp135,
        failures: vec![
            ParityViewFailure { check: Check::SilhouetteIou, value: 0.9808, limit: 0.99 },
            ParityViewFailure { check: Check::NormalGreenChannel, value: 40.0, limit: 1.0 },
        ],
    });
    assert_eq!(
        line,
        "view_09 (persp-135) failed silhouette IoU 0.9808 (limit 0.9900), \
         inverted DirectX -Y green normal channel 40.0000 (limit 1.0000)"
    );
}
