use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;
use t2a_runtime::verify_glb::{read_parity_document, verify_glb_with_profile};
use t2a_runtime::VerifyGlbRequest;
use t2a_types::{EngineTarget, ParityGateProfile};

use crate::args::{parse_targets, VerifyGlbArgs};

pub fn parse_verify_target(raw: &str) -> Result<(EngineTarget, ParityGateProfile)> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "lod1" => Ok((EngineTarget::CanonicalGlb, ParityGateProfile::Lod1)),
        "lod2" => Ok((EngineTarget::CanonicalGlb, ParityGateProfile::Lod2)),
        _ => {
            let targets = parse_targets(raw).context("verify-glb --target also accepts lod1|lod2")?;
            if targets.len() != 1 {
                anyhow::bail!("verify-glb --target takes exactly one target, got '{raw}'");
            }
            Ok((targets[0], ParityGateProfile::SameRenderer))
        }
    }
}

pub fn parity_gate_error(subject: &str, passed: bool, reasons: &[String]) -> Option<String> {
    if passed {
        return None;
    }
    let detail = if reasons.is_empty() {
        "report marked failed without reasons".to_string()
    } else {
        reasons.join("\n  ")
    };
    Some(format!("{subject} failed strict parity:\n  {detail}"))
}

pub fn failed_views_json(report_path: &Path) -> Result<Value> {
    let document = read_parity_document(report_path)?;
    Ok(serde_json::to_value(document.failed_views)?)
}

pub async fn run_verify_glb(args: VerifyGlbArgs) -> Result<()> {
    let (target, profile) = parse_verify_target(&args.target)?;
    let strict = args.strict;
    let subject = format!("verify-glb {} ({})", args.input.display(), args.target.trim());
    let res = verify_glb_with_profile(
        VerifyGlbRequest {
            input_glb: args.input,
            ref_dir: args.ref_dir,
            out_dir: args.out,
            target,
            framing_json: args.framing_json,
            capture_res: args.capture_res,
        },
        profile,
    )
    .await?;
    let flip_p95 = res
        .report
        .views
        .iter()
        .map(|v| v.flip_p95)
        .fold(0.0_f64, f64::max);
    let summary = serde_json::json!({
        "passed": res.report.passed,
        "target": res.report.target,
        "gateProfile": res.gate_profile,
        "thresholds": res.report.thresholds,
        "flipMean": res.report.aggregate.flip_mean,
        "flipP95": flip_p95,
        "silhouetteIoUMin": res.report.aggregate.silhouette_iou_min,
        "worldNormalMeanDeg": res.report.aggregate.world_normal_error_mean_deg,
        "worldNormalP95Deg": res.report.aggregate.world_normal_error_p95_deg,
        "albedoDeltaE00Mean": res.report.aggregate.albedo_delta_e00_mean,
        "albedoDeltaE00P95": res.report.aggregate.albedo_delta_e00_p95,
        "failedViewCount": res.failed_views.len(),
        "failedViews": res.failed_views,
        "failedReasons": res.report.failed_reasons,
        "reportPath": res.report_path,
        "contactSheetPath": res.contact_sheet_path,
    });
    println!("{}", serde_json::to_string_pretty(&summary)?);
    if strict {
        if let Some(message) =
            parity_gate_error(&subject, res.report.passed, &res.report.failed_reasons)
        {
            anyhow::bail!(message);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lod_targets_select_their_own_gate_profile() {
        assert_eq!(
            parse_verify_target("lod1").unwrap(),
            (EngineTarget::CanonicalGlb, ParityGateProfile::Lod1)
        );
        assert_eq!(
            parse_verify_target(" LOD2 ").unwrap(),
            (EngineTarget::CanonicalGlb, ParityGateProfile::Lod2)
        );
        for (raw, target) in [
            ("roblox", EngineTarget::Roblox),
            ("web", EngineTarget::Web),
            ("canonical-glb", EngineTarget::CanonicalGlb),
        ] {
            assert_eq!(
                parse_verify_target(raw).unwrap(),
                (target, ParityGateProfile::SameRenderer)
            );
        }
        let err = format!("{:#}", parse_verify_target("lod3").unwrap_err());
        assert!(err.contains("lod1|lod2") && err.contains("lod3"), "{err}");
        assert!(parse_verify_target("web,unity").is_err());
    }

    #[test]
    fn strict_gate_fails_on_any_failed_report_and_names_the_views() {
        assert_eq!(parity_gate_error("convert a.js", true, &[]), None);
        let reasons = vec![
            "view_00 (ortho-front) failed silhouette IoU 0.9766 (limit 0.9900)".to_string(),
            "view_03 (ortho-right) failed world normal error mean 2.8897 (limit 2.0000)".to_string(),
        ];
        let message = parity_gate_error("verify-glb a.glb (roblox)", false, &reasons).unwrap();
        assert!(message.starts_with("verify-glb a.glb (roblox) failed strict parity"));
        for reason in &reasons {
            assert!(message.contains(reason), "{message}");
        }
        let bare = parity_gate_error("convert a.js", false, &[]).unwrap();
        assert!(bare.contains("without reasons"), "{bare}");
    }

    #[test]
    fn failed_views_json_reads_the_typed_list_from_a_report_file() {
        let dir = std::env::temp_dir().join(format!("t2a-cli-verify-cmd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("parity-report.json");
        let zero = serde_json::json!({
            "flipMean": 0.0, "flipMaxView": 0.0, "silhouetteIoUMin": 0.98, "silhouetteIoUMean": 0.99,
            "albedoDeltaE00Mean": 0.0, "albedoDeltaE00P95": 0.0, "ssimMean": 1.0, "ssimMin": 1.0,
            "worldNormalErrorMeanDeg": 0.0, "worldNormalErrorP95Deg": 0.0
        });
        let document = serde_json::json!({
            "schemaVersion": "1.0.0", "assetId": "synthetic", "target": "roblox",
            "comparisonMode": "same-renderer", "lightingProfile": "khronos-pbr-neutral",
            "viewCount": 0, "passed": false, "aggregate": zero,
            "thresholds": ParityGateProfile::SameRenderer.thresholds(), "views": [],
            "failedReasons": ["view_09 (persp-135) failed silhouette IoU 0.9808 (limit 0.9900)"],
            "durationMs": 1.0, "evaluatedAtIso": "2026-01-01T00:00:00.000Z",
            "gateProfile": "same-renderer",
            "failedViews": [{ "view": "persp-135", "failures": [
                { "check": "silhouette-iou", "value": 0.9808, "limit": 0.99 }
            ]}]
        });
        std::fs::write(&path, serde_json::to_vec(&document).unwrap()).unwrap();
        let listed = failed_views_json(&path).unwrap();
        assert_eq!(listed, document["failedViews"]);
        std::fs::write(&path, b"{}").unwrap();
        assert!(failed_views_json(&path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
