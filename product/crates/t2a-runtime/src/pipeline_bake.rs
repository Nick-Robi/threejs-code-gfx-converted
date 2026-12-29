use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use t2a_geom::{serialize_bake_submesh, ConditionedGeometryOutput};
use t2a_gpu::{
    build_lbvh_from_submeshes, build_material_bake_ir, AoBakeOptions, FinalizedMaterialOutput,
    GpuContext, LinearBvh, MaterialFinalizeOptions, MaterialFinalizer,
};
use t2a_ir::validate_material_bake_ir;
use t2a_sandbox::SandboxSession;
use t2a_types::{
    ConditionedSubmeshData, ConversionOptions, EncodedMaterialTextures, GpuAdapterInfo,
    MaterialBakeIr, PrepareBakeGroupsPayload, PrepareBakeOptions, RendererMode, T2aError,
    T2aResult,
};

use crate::pipeline::CancelToken;

pub struct StreamingBakeOutput {
    pub material_bake: MaterialBakeIr,
    pub encoded_materials: Vec<EncodedMaterialTextures>,
    pub native_gpu: GpuAdapterInfo,
}

fn check_cancelled(token: Option<&CancelToken>) -> T2aResult<()> {
    if token.is_some_and(CancelToken::is_cancelled) {
        return Err(T2aError::Cancelled(
            "conversion cancelled during material baking".to_string(),
        ));
    }
    Ok(())
}

pub(crate) fn persist_material_textures(
    output_dir: &Path,
    encoded: &EncodedMaterialTextures,
) -> T2aResult<()> {
    for desc in &encoded.material_ir.channels {
        if let Some(png_bytes) = encoded.textures_by_channel.get(&desc.channel) {
            let target = output_dir.join(&desc.uri);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&target, png_bytes)?;
        }
    }
    Ok(())
}

#[derive(Clone)]
pub struct BakeStageContext<'a> {
    pub conditioned: &'a ConditionedGeometryOutput,
    pub options: &'a ConversionOptions,
    pub renderer_mode: RendererMode,
    pub source_code: &'a str,
    pub entry_file: &'a str,
    pub output_dir: &'a Path,
    pub per_material_resolutions: &'a BTreeMap<String, u32>,
    pub cancel: Option<&'a CancelToken>,
}

pub async fn run_streaming_hybrid_bake<F>(
    session: &mut SandboxSession,
    ctx: &BakeStageContext<'_>,
    mut on_progress: F,
) -> T2aResult<StreamingBakeOutput>
where
    F: FnMut(usize, usize, &str),
{
    check_cancelled(ctx.cancel)?;

    let serialized_submeshes = ctx
        .conditioned
        .submeshes
        .iter()
        .zip(&ctx.conditioned.source_vertices)
        .map(|(sub, sources)| serialize_bake_submesh(sub, sources))
        .collect();

    let payload = PrepareBakeGroupsPayload {
        submeshes: serialized_submeshes,
        pivot_normalization: Some(ctx.conditioned.pivot_normalization.clone()),
        options: PrepareBakeOptions {
            resolution: ctx.options.resolution.pixels(),
            ssaa_factor: ctx.options.ssaa_factor,
            skip_browser_jfa: true,
            browser_bake_ao: false,
            browser_downsample: false,
            ao_ray_count: ctx.options.ao_ray_count,
            force_multipass: false,
            upload_base_url: None,
            source_code: Some(ctx.source_code.to_string()),
            entry_file: Some(ctx.entry_file.to_string()),
            per_material_resolutions: ctx.per_material_resolutions.clone(),
        },
    };

    let group_count = session.prepare_bake_groups(&payload).await?;
    if group_count == 0 {
        return Err(T2aError::Gpu(
            "prepare_bake_groups returned zero material groups".to_string(),
        ));
    }

    let gpu_ctx = Arc::new(
        tokio::task::spawn_blocking(GpuContext::new_headless)
            .await
            .map_err(|err| T2aError::Gpu(format!("wgpu init task failed: {err}")))??,
    );
    let finalizer = Arc::new(MaterialFinalizer::new(&gpu_ctx));

    let shared_submeshes: Arc<Vec<ConditionedSubmeshData>> =
        Arc::new(ctx.conditioned.submeshes.clone());
    let mut submesh_indices_by_mat: HashMap<String, Vec<usize>> = HashMap::new();
    for (idx, sub) in shared_submeshes.iter().enumerate() {
        submesh_indices_by_mat
            .entry(sub.material_id.clone())
            .or_default()
            .push(idx);
    }

    let occluder_bvh: Option<Arc<LinearBvh>> = if ctx.options.bake_ao {
        let subs_for_bvh = Arc::clone(&shared_submeshes);
        let bvh = tokio::task::spawn_blocking(move || build_lbvh_from_submeshes(&subs_for_bvh))
            .await
            .map_err(|err| T2aError::Gpu(format!("BVH build task failed: {err}")))?;
        Some(Arc::new(bvh))
    } else {
        None
    };

    let mut finalized_outputs: Vec<FinalizedMaterialOutput> = Vec::with_capacity(group_count);
    let mut encoded_materials: Vec<EncodedMaterialTextures> = Vec::with_capacity(group_count);

    for mat_idx in 0..group_count {
        check_cancelled(ctx.cancel)?;
        let bake_started = Instant::now();
        let (meta, mut raw_buffers) = session.bake_material_raw_aov(mat_idx).await?;
        let wall_bake_ms = bake_started.elapsed().as_secs_f64() * 1000.0;
        if raw_buffers.meta.bake_duration_ms <= 0.0 {
            raw_buffers.meta.bake_duration_ms = wall_bake_ms;
        }
        let mat_name = meta.material_name.clone();
        on_progress(mat_idx, group_count, &mat_name);

        let mat_sub_indices = submesh_indices_by_mat
            .get(&meta.material_id)
            .cloned()
            .unwrap_or_default();
        let fin_opts = MaterialFinalizeOptions {
            bake_ao: ctx.options.bake_ao,
            ao_options: AoBakeOptions {
                ray_count: ctx.options.ao_ray_count.max(1),
                seed: ctx.options.seed as u32,
                multiply_existing_ao: true,
                ..AoBakeOptions::default()
            },
            include_coverage_map: false,
            include_empty_emissive: false,
            uri_prefix: "textures".to_string(),
        };

        let gpu_ref = Arc::clone(&gpu_ctx);
        let fin_ref = Arc::clone(&finalizer);
        let subs_ref = Arc::clone(&shared_submeshes);
        let bvh_ref = occluder_bvh.clone();
        let out_dir = ctx.output_dir.to_path_buf();

        let finalized = tokio::task::spawn_blocking(move || -> T2aResult<FinalizedMaterialOutput> {
            let mat_subs: Vec<&ConditionedSubmeshData> = mat_sub_indices
                .iter()
                .filter_map(|&i| subs_ref.get(i))
                .collect();
            let subs_opt = (!mat_subs.is_empty()).then_some(mat_subs.as_slice());
            let out = fin_ref.finalize_material(
                &gpu_ref,
                &raw_buffers,
                subs_opt,
                bvh_ref.as_deref(),
                &fin_opts,
            )?;
            drop(raw_buffers);
            persist_material_textures(&out_dir, &out.encoded)?;
            Ok(out)
        })
        .await
        .map_err(|err| T2aError::Gpu(format!("material finalize task panicked: {err}")))??;

        encoded_materials.push(finalized.encoded.clone());
        finalized_outputs.push(finalized);
    }

    let ao_rays = if ctx.options.bake_ao {
        ctx.options.ao_ray_count
    } else {
        0
    };
    let material_bake = build_material_bake_ir(
        ctx.renderer_mode,
        ctx.options.resolution,
        ctx.options.ssaa_factor,
        ao_rays,
        &finalized_outputs,
    );
    let check = validate_material_bake_ir(&material_bake);
    if !check.ok {
        return Err(T2aError::Gpu(format!(
            "MaterialBakeIR validation failed: {}",
            check.issues.join("; ")
        )));
    }

    Ok(StreamingBakeOutput {
        material_bake,
        encoded_materials,
        native_gpu: gpu_ctx.adapter_info.clone(),
    })
}
