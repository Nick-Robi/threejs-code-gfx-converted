use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use t2a_types::{
    AssetIr, ClayMeshIr, ConversionOptions, HeadlessRecipe, JobEvent, MaterialBakeIr,
    ParityReport, SkeletonIr, SCHEMA_VERSION,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ValidationResult {
    pub ok: bool,
    pub issues: Vec<String>,
}

impl ValidationResult {
    fn from_issues(issues: Vec<String>) -> Self {
        Self {
            ok: issues.is_empty(),
            issues,
        }
    }
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn check_schema_version(issues: &mut Vec<String>, field: &str, version: &str) {
    if version != SCHEMA_VERSION {
        issues.push(format!("{field}: expected '{SCHEMA_VERSION}', got '{version}'"));
    }
}

pub fn validate_conversion_options(opts: &ConversionOptions) -> ValidationResult {
    let mut issues = Vec::new();
    if opts.targets.is_empty() {
        issues.push("targets: must specify at least one engine target".to_string());
    }
    if !opts.texels_per_unit.is_finite() || opts.texels_per_unit <= 0.0 {
        issues.push("texelsPerUnit: must be a positive finite number".to_string());
    }
    if !opts.crease_angle_deg.is_finite() || !(0.0..=180.0).contains(&opts.crease_angle_deg) {
        issues.push("creaseAngleDeg: must be within [0, 180]".to_string());
    }
    if opts.ao_ray_count > 1024 {
        issues.push("aoRayCount: must be <= 1024".to_string());
    }
    if !opts.freeze_time_sec.is_finite() || opts.freeze_time_sec < 0.0 {
        issues.push("freezeTimeSec: must be finite and >= 0".to_string());
    }
    if !opts.roblox_stud_scale.is_finite() || opts.roblox_stud_scale <= 0.0 {
        issues.push("robloxStudScale: must be a positive finite number".to_string());
    }
    if opts.max_triangles_per_part == 0 {
        issues.push("maxTrianglesPerPart: must be > 0".to_string());
    }
    if let Some(q) = opts.quad_target_faces {
        if !(256..=500_000).contains(&q) {
            issues.push("quadTargetFaces: must be within [256, 500000]".to_string());
        }
    }
    ValidationResult::from_issues(issues)
}

pub fn validate_skeleton_ir(skel: &SkeletonIr) -> ValidationResult {
    let mut issues = Vec::new();
    check_schema_version(&mut issues, "skeleton.schemaVersion", &skel.schema_version);
    if skel.root_node_id.is_empty() {
        issues.push("skeleton.rootNodeId: must not be empty".to_string());
    }
    if skel.nodes.is_empty() {
        issues.push("skeleton.nodes: must contain at least one node".to_string());
    }
    if !skel.pivot_normalization.unit_scale.is_finite()
        || skel.pivot_normalization.unit_scale <= 0.0
    {
        issues.push("skeleton.pivotNormalization.unitScale: must be positive finite".to_string());
    }
    if !skel.pivot_normalization.normalized_bounds.is_finite() {
        issues.push("skeleton.pivotNormalization.normalizedBounds: contains non-finite values".to_string());
    }
    for spine in &skel.primitive_spines {
        if spine.samples.len() < 2 {
            issues.push(format!("skeleton.primitiveSpines[{}]: requires >= 2 samples", spine.id));
        }
    }
    ValidationResult::from_issues(issues)
}

pub fn validate_clay_mesh_ir(clay: &ClayMeshIr) -> ValidationResult {
    let mut issues = Vec::new();
    check_schema_version(&mut issues, "clayMesh.schemaVersion", &clay.schema_version);
    if clay.total_vertices == 0 || clay.total_triangles == 0 {
        issues.push("clayMesh: totalVertices and totalTriangles must be > 0".to_string());
    }
    if clay.submeshes.is_empty() {
        issues.push("clayMesh.submeshes: must contain at least one submesh".to_string());
    }
    if !clay.world_bounds.is_finite() {
        issues.push("clayMesh.worldBounds: contains non-finite values".to_string());
    }
    if clay.dual_uv.uv_attribute_name != "aBakeUv" {
        issues.push("clayMesh.dualUv.uvAttributeName: must be 'aBakeUv'".to_string());
    }
    if clay.dual_uv.preserved_source_uv_name != "uv" {
        issues.push("clayMesh.dualUv.preservedSourceUvName: must be 'uv'".to_string());
    }
    if clay.dual_uv.chart_count == 0 {
        issues.push("clayMesh.dualUv.chartCount: must be >= 1".to_string());
    }
    if clay.tangent_stats.algorithm != "mikktspace" || clay.tangent_stats.component_count != 4 {
        issues.push("clayMesh.tangentStats: must use 4-component mikktspace".to_string());
    }
    for sub in &clay.submeshes {
        if sub.vertex_count == 0 || sub.triangle_count == 0 || sub.index_count == 0 {
            issues.push(format!("clayMesh.submeshes[{}]: counts must be > 0", sub.id));
        }
    }
    ValidationResult::from_issues(issues)
}

pub fn validate_material_bake_ir(bake: &MaterialBakeIr) -> ValidationResult {
    let mut issues = Vec::new();
    check_schema_version(&mut issues, "materialBake.schemaVersion", &bake.schema_version);
    if bake.materials.is_empty() {
        issues.push("materialBake.materials: must contain at least one material".to_string());
    }
    if bake.pass_config.jfa_precision != "RGBA32F" {
        issues.push("materialBake.passConfig.jfaPrecision: must be 'RGBA32F'".to_string());
    }
    if bake.pass_config.tone_mapping != "NoToneMapping" {
        issues.push("materialBake.passConfig.toneMapping: must be 'NoToneMapping'".to_string());
    }
    if bake.pass_config.msaa_samples != 0 {
        issues.push("materialBake.passConfig.msaaSamples: must be 0".to_string());
    }
    for mat in &bake.materials {
        for ch in &mat.channels {
            if !is_sha256_hex(&ch.sha256) {
                issues.push(format!(
                    "materialBake.materials[{}].channels[{:?}]: invalid sha256",
                    mat.id, ch.channel
                ));
            }
        }
    }
    ValidationResult::from_issues(issues)
}

pub fn validate_headless_recipe(recipe: &HeadlessRecipe) -> ValidationResult {
    let mut issues = Vec::new();
    check_schema_version(&mut issues, "recipe.schemaVersion", &recipe.schema_version);
    if !is_sha256_hex(&recipe.recipe_hash) {
        issues.push("recipe.recipeHash: must be 64-char lowercase sha256 hex".to_string());
    }
    if !is_sha256_hex(&recipe.source_hash) {
        issues.push("recipe.sourceHash: must be 64-char lowercase sha256 hex".to_string());
    }
    if recipe.entry_file.is_empty() || recipe.cli_command.is_empty() {
        issues.push("recipe: entryFile and cliCommand must not be empty".to_string());
    }
    issues.extend(validate_conversion_options(&recipe.options).issues);
    ValidationResult::from_issues(issues)
}

pub fn validate_asset_ir(asset: &AssetIr) -> ValidationResult {
    let mut issues = Vec::new();
    check_schema_version(&mut issues, "schemaVersion", &asset.schema_version);
    if asset.asset_id.is_empty() || asset.name.is_empty() {
        issues.push("assetId and name must not be empty".to_string());
    }
    if !is_sha256_hex(&asset.source_hash) {
        issues.push("sourceHash: must be 64-char lowercase sha256 hex".to_string());
    }
    if !is_sha256_hex(&asset.recipe_hash) {
        issues.push("recipeHash: must be 64-char lowercase sha256 hex".to_string());
    }
    issues.extend(validate_skeleton_ir(&asset.skeleton).issues);
    issues.extend(validate_clay_mesh_ir(&asset.clay_mesh).issues);
    issues.extend(validate_material_bake_ir(&asset.material_bake).issues);
    issues.extend(validate_headless_recipe(&asset.recipe).issues);
    ValidationResult::from_issues(issues)
}

pub fn validate_parity_report(report: &ParityReport) -> ValidationResult {
    let mut issues = Vec::new();
    check_schema_version(&mut issues, "schemaVersion", &report.schema_version);
    if report.lighting_profile != "khronos-pbr-neutral" {
        issues.push("lightingProfile: must be 'khronos-pbr-neutral'".to_string());
    }
    if report.views.is_empty() || report.view_count == 0 {
        issues.push("views: must contain at least one camera view".to_string());
    } else if report.view_count as usize != report.views.len() {
        issues.push(format!(
            "viewCount: declared {} does not match views.len() {}",
            report.view_count,
            report.views.len()
        ));
    }
    if !report.aggregate.flip_mean.is_finite() || !(0.0..=1.0).contains(&report.aggregate.flip_mean)
    {
        issues.push("aggregate.flipMean: must be within [0, 1]".to_string());
    }
    if !report.aggregate.silhouette_iou_min.is_finite()
        || !(0.0..=1.0).contains(&report.aggregate.silhouette_iou_min)
    {
        issues.push("aggregate.silhouetteIoUMin: must be within [0, 1]".to_string());
    }
    ValidationResult::from_issues(issues)
}

pub fn validate_job_event(event: &JobEvent) -> ValidationResult {
    let mut issues = Vec::new();
    if event.job_id.is_empty() {
        issues.push("jobId: must not be empty".to_string());
    }
    if !event.progress_pct.is_finite() || !(0.0..=100.0).contains(&event.progress_pct) {
        issues.push("progressPct: must be within [0, 100]".to_string());
    }
    ValidationResult::from_issues(issues)
}
