mod common;

use std::sync::Arc;

use common::{build_test_cube_glb, build_test_skeleton};
use t2a_gpu::{
    build_lbvh_from_submeshes, build_material_bake_ir, compute_coverage_ratio, linear_to_srgb,
    probe_wgpu_adapter, rasterize_uv_geometry, render_glb_offscreen_png, srgb_to_linear,
    AoBakeOptions, GpuAoBaker, GpuContext, JfaChannelsMut, JfaDilator, MaterialFinalizeOptions,
    MaterialFinalizer, OrbitCamera, ShadingMode, ViewportRenderParams, ViewportRenderer,
};
use t2a_ir::validate_material_bake_ir;
use t2a_types::{
    BakeChannelKind, ConditionedSubmeshData, GpuBackendKind, KhrMaterialExtensionsIr,
    MaterialAlphaMode, MaterialRendererPath, RawBakedAovBuffers, RawBakedAovMeta,
    RawMaterialPbrMetadata, RendererMode, SsaaFactor, TextureResolution,
};

#[test]
fn hardware_adapter_probe_reports_rtx_gpu() {
    let probed = probe_wgpu_adapter();
    assert_eq!(probed.backend, GpuBackendKind::Webgpu);
    assert!(!probed.device.is_empty());
    assert!(probed.max_texture_dimension_2d >= 4096);
    assert!(probed.renderer_string.contains("Vulkan") || probed.renderer_string.contains("Dx12"));
    assert!(!probed.is_software_fallback, "expected hardware GPU, got {:?}", probed);
    let ctx = GpuContext::new_headless().expect("headless wgpu context");
    assert_eq!(ctx.adapter_info.device, probed.device);
}

#[test]
fn jfa_512_two_island_dilation_and_empty_atlas_fallback() {
    let ctx = GpuContext::new_headless().expect("gpu ctx");
    let dilator = JfaDilator::new(&ctx);
    let (w, h) = (512u32, 512u32);
    let n = (w as usize) * (h as usize);
    let (mut base, mut norm, mut orm, mut emit, mut cov) = (
        vec![0.0f32; n * 4], vec![0.0f32; n * 4], vec![0.0f32; n * 4], vec![0.0f32; n * 4], vec![0.0f32; n * 4],
    );
    let col_a = [0.95f32, 0.10, 0.05, 1.0];
    let col_b = [0.05f32, 0.20, 0.95, 1.0];
    let mut paint = |x0: u32, y0: u32, col: [f32; 4], nv: [f32; 4]| {
        for y in y0..(y0 + 16) {
            for x in x0..(x0 + 16) {
                let b = ((y * w + x) as usize) * 4;
                base[b..b + 4].copy_from_slice(&col);
                norm[b..b + 4].copy_from_slice(&nv);
                orm[b..b + 4].copy_from_slice(&[0.9, 0.4, 0.1, 1.0]);
                emit[b..b + 4].copy_from_slice(&[col[0] * 0.2, 0.0, col[2] * 0.2, 1.0]);
                cov[b..b + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
            }
        }
    };
    paint(64, 64, col_a, [0.6, 0.5, 0.9, 1.0]);
    paint(432, 432, col_b, [0.4, 0.6, 0.9, 1.0]);

    let res = dilator
        .dilate_host_buffers(&ctx, w, h, &mut JfaChannelsMut { base_color: &mut base, normal: &mut norm, orm: &mut orm, emissive: &mut emit, coverage: &cov })
        .expect("jfa dilate");
    assert_eq!(res.passes, 9);
    for y in 0..h {
        for x in 0..w {
            let b = ((y * w + x) as usize) * 4;
            let da = (x.clamp(64, 79) as i64 - x as i64).pow(2) + (y.clamp(64, 79) as i64 - y as i64).pow(2);
            let db = (x.clamp(432, 447) as i64 - x as i64).pow(2) + (y.clamp(432, 447) as i64 - y as i64).pow(2);
            assert!(base[b + 3] > 0.99, "gutter pixel ({x},{y}) unfilled");
            if da < db {
                assert!((base[b] - col_a[0]).abs() < 1e-4, "expected island A at ({x},{y})");
            } else if db < da {
                assert!((base[b + 2] - col_b[2]).abs() < 1e-4, "expected island B at ({x},{y})");
            }
        }
    }

    let (mut eb, mut en, mut eo, mut ee, ec) = (vec![0.0; 64], vec![0.0; 64], vec![0.0; 64], vec![0.0; 64], vec![0.0; 64]);
    dilator
        .dilate_host_buffers(&ctx, 4, 4, &mut JfaChannelsMut { base_color: &mut eb, normal: &mut en, orm: &mut eo, emissive: &mut ee, coverage: &ec })
        .expect("empty atlas jfa");
    assert_eq!(&en[0..4], &[0.5, 0.5, 1.0, 1.0]);
}

#[test]
fn jfa_webgpu_opaque_alpha_background_dilates_every_gutter() {
    let ctx = GpuContext::new_headless().expect("gpu ctx");
    let dilator = JfaDilator::new(&ctx);
    let (w, h) = (64u32, 64u32);
    let n = (w as usize) * (h as usize);
    let bg_opaque = || (0..n).flat_map(|_| [0.0f32, 0.0, 0.0, 1.0]).collect::<Vec<f32>>();
    let (mut base, mut norm, mut orm, mut emit, mut cov) = (bg_opaque(), bg_opaque(), bg_opaque(), bg_opaque(), bg_opaque());
    let (col_a, col_b) = ([0.9f32, 0.1, 0.1, 1.0], [0.1f32, 0.2, 0.9, 1.0]);
    let (na, nb) = ([0.6f32, 0.5, 0.9, 1.0], [0.4f32, 0.6, 0.9, 1.0]);
    for (x0, y0, col, nv) in [(8u32, 8u32, col_a, na), (48, 48, col_b, nb)] {
        for y in y0..(y0 + 8) {
            for x in x0..(x0 + 8) {
                let b = ((y * w + x) as usize) * 4;
                base[b..b + 4].copy_from_slice(&col);
                norm[b..b + 4].copy_from_slice(&nv);
                orm[b..b + 4].copy_from_slice(&[1.0, 0.5, 0.0, 1.0]);
                cov[b..b + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
            }
        }
    }
    assert!((compute_coverage_ratio(&cov) - (128.0 / 4096.0)).abs() < 1e-5);
    let mut chans = JfaChannelsMut { base_color: &mut base, normal: &mut norm, orm: &mut orm, emissive: &mut emit, coverage: &cov };
    assert_eq!(dilator.dilate_host_buffers(&ctx, w, h, &mut chans).expect("webgpu bg jfa").passes, 6);
    for y in 0..h {
        for x in 0..w {
            let b = ((y * w + x) as usize) * 4;
            let da = (x.clamp(8, 15) as i64 - x as i64).pow(2) + (y.clamp(8, 15) as i64 - y as i64).pow(2);
            let db = (x.clamp(48, 55) as i64 - x as i64).pow(2) + (y.clamp(48, 55) as i64 - y as i64).pow(2);
            assert!(norm[b + 2] > 0.85, "opaque-alpha gutter normal unfilled at ({x},{y})");
            if da < db {
                assert!((base[b] - col_a[0]).abs() < 1e-4 && (norm[b] - na[0]).abs() < 1e-4);
            } else if db < da {
                assert!((base[b + 2] - col_b[2]).abs() < 1e-4 && (norm[b] - nb[0]).abs() < 1e-4);
            }
        }
    }
}

#[test]
fn bvh_ao_concave_l_corner_occludes_crease_more_than_outer_face() {
    let ctx = GpuContext::new_headless().expect("gpu ctx");
    let submesh = ConditionedSubmeshData {
        id: "l_corner".to_string(),
        name: "l_corner".to_string(),
        source_node_id: "n0".to_string(),
        material_id: "m0".to_string(),
        positions: vec![
            0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 0.0, 2.0, 0.0, 0.0, 2.0,
            0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 2.0, 2.0, 0.0, 2.0, 0.0,
            0.0, -0.2, 0.0, 2.0, -0.2, 0.0, 2.0, -0.2, 2.0, 0.0, -0.2, 2.0,
        ],
        normals: vec![
            0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0,
            1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0,
            0.0, -1.0, 0.0, 0.0, -1.0, 0.0, 0.0, -1.0, 0.0, 0.0, -1.0, 0.0,
        ],
        bake_uvs: vec![
            0.05, 0.05, 0.45, 0.05, 0.45, 0.95, 0.05, 0.95,
            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
            0.55, 0.05, 0.95, 0.05, 0.95, 0.95, 0.55, 0.95,
        ],
        source_uvs: None,
        tangents: None,
        colors: None,
        indices: vec![0, 2, 1, 0, 3, 2, 4, 6, 5, 4, 7, 6, 8, 9, 10, 8, 10, 11],
        bake_local_positions: None,
        bake_local_normals: None,
        orig_world_matrix: None,
        skin_joints: None,
        skin_weights: None,
        skin_bone_node_ids: Vec::new(),
        skin_inverse_bind_matrices: None,
    };
    let bvh = build_lbvh_from_submeshes(std::slice::from_ref(&submesh));
    let uv_geom = rasterize_uv_geometry(&[&submesh], 64, 64, true);
    let mut orm = vec![0.0f32; 64 * 64 * 4];
    let baker = GpuAoBaker::new(&ctx);
    let opts = AoBakeOptions { ray_count: 128, max_distance: 1.8, bias: 2e-3, seed: 42, multiply_existing_ao: false };
    let stats = baker.bake_ao_host(&ctx, &uv_geom, &bvh, &mut orm, &opts).expect("ao bake");
    assert_eq!(stats.triangle_count, 6);
    let crease_ao = orm[(32 * 64 + 5) * 4];
    let open_floor_ao = orm[(32 * 64 + 26) * 4];
    let outer_face_ao = orm[(32 * 64 + 48) * 4];
    assert!(crease_ao < 0.65, "inner crease AO too bright: {crease_ao}");
    assert!(outer_face_ao > 0.95, "outer face AO unexpectedly occluded: {outer_face_ao}");
    assert!(outer_face_ao - crease_ao > 0.35, "crease {crease_ao} vs outer {outer_face_ao}");
    assert!(open_floor_ao > crease_ao + 0.15, "open floor {open_floor_ao} vs crease {crease_ao}");
}

#[test]
fn iec_srgb_unit_normal_ssaa_and_gltf_flip_y_finalize() {
    assert!((linear_to_srgb(0.214_041) - 0.5).abs() < 1e-3);
    assert!((srgb_to_linear(0.5) - 0.214_041).abs() < 1e-3);
    let ctx = GpuContext::new_headless().expect("gpu ctx");
    let finalizer = MaterialFinalizer::new(&ctx);
    let (bw, bh) = (64u32, 64u32);
    let n = (bw * bh) as usize;
    let (mut base, mut norm, mut orm, mut emit, mut cov) = (
        vec![0.0f32; n * 4],
        vec![0.0f32; n * 4],
        vec![0.0f32; n * 4],
        vec![0.0f32; n * 4],
        vec![0.0f32; n * 4],
    );
    let nz = (1.0f32 - 0.25f32).sqrt();
    for y in 0..bh {
        for x in 0..bw {
            let b = ((y * bw + x) as usize) * 4;
            cov[b..b + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
            orm[b..b + 4].copy_from_slice(&[1.0, 0.5, 0.25, 1.0]);
            if y < bh / 2 {
                base[b..b + 4].copy_from_slice(&[0.214_041, 0.0, 0.0, 1.0]);
                let nx = if (x % 2) == 0 { 0.5 } else { -0.5 };
                norm[b..b + 4].copy_from_slice(&[nx * 0.5 + 0.5, 0.5, nz * 0.5 + 0.5, 1.0]);
            } else {
                base[b..b + 4].copy_from_slice(&[0.0, 0.214_041, 0.0, 1.0]);
                norm[b..b + 4].copy_from_slice(&[0.5, 0.75, nz * 0.5 + 0.5, 1.0]);
                emit[b..b + 4].copy_from_slice(&[2.5, 0.5, 0.0, 1.0]);
            }
        }
    }
    let raw = RawBakedAovBuffers {
        meta: RawBakedAovMeta {
            material_id: "mat_0".to_string(),
            material_name: "TestMat".to_string(),
            source_material_type: "MeshStandardMaterial".to_string(),
            renderer_path: MaterialRendererPath::WebgpuTsl,
            width: 32,
            height: 32,
            bake_width: bw,
            bake_height: bh,
            ssaa_factor: SsaaFactor::X2,
            origin_bottom_left: false,
            used_mrt: true,
            jfa_passes: 0,
            jfa_applied: false,
            downsampled: false,
            channels_uploaded: false,
            base_color_is_srgb: false,
            has_source_ao: false,
            extra_channels: Vec::new(),
            extra_channels_b64: Default::default(),
            pbr: RawMaterialPbrMetadata {
                alpha_mode: MaterialAlphaMode::Opaque,
                alpha_cutoff: 0.5,
                double_sided: false,
                uses_vertex_colors: false,
                uses_source_uv_transform: false,
                uses_world_space_shading: false,
                base_color_factor: [0.5, 0.5, 0.5, 1.0],
                metallic_factor: 0.3,
                roughness_factor: 0.7,
                emissive_factor: [0.0, 0.0, 0.0],
                dispersion: None,
                extensions: KhrMaterialExtensionsIr::default(),
                diagnostics: Vec::new(),
            },
            bake_duration_ms: 1.5,
            jfa_duration_ms: 0.0,
            ao_duration_ms: 0.0,
            base_color_b64: None,
            normal_b64: None,
            orm_b64: None,
            emissive_b64: None,
            coverage_b64: None,
        },
        base_color: base,
        normal: norm,
        orm,
        emissive: emit,
        coverage: cov,
        extra_channels: Default::default(),
    };
    let fin = finalizer
        .finalize_material(&ctx, &raw, None, None, &MaterialFinalizeOptions::default())
        .expect("finalize");
    let ir = build_material_bake_ir(RendererMode::WebgpuTsl, TextureResolution::Res512, SsaaFactor::X2, 64, std::slice::from_ref(&fin));
    let val = validate_material_bake_ir(&ir);
    assert!(val.ok, "MaterialBakeIr validation failed: {:?}", val.issues);
    assert_eq!(fin.encoded.material_ir.base_color_factor, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(fin.encoded.material_ir.metallic_factor, 1.0);
    assert_eq!(fin.encoded.material_ir.roughness_factor, 1.0);
    assert!((fin.encoded.emissive_strength - 2.5).abs() < 1e-3);

    let base_img = image::load_from_memory(&fin.encoded.textures_by_channel[&BakeChannelKind::BaseColor]).expect("base png").to_rgba8();
    let norm_img = image::load_from_memory(&fin.encoded.textures_by_channel[&BakeChannelKind::Normal]).expect("norm png").to_rgba8();
    let top_px = base_img.get_pixel(16, 2);
    let bot_px = base_img.get_pixel(16, 29);
    assert!((126..=130).contains(&top_px[1]) && top_px[0] <= 2, "flip_y top should be sRGB green, got {:?}", top_px);
    assert!((126..=130).contains(&bot_px[0]) && bot_px[1] <= 2, "flip_y bot should be sRGB red, got {:?}", bot_px);
    let bot_n = norm_img.get_pixel(16, 29);
    assert_eq!(bot_n[2], 255, "re-normalized SSAA normal Z must be 255, got {:?}", bot_n);
}

#[test]
fn offscreen_pbr_neutral_and_proto_skeleton_xray_png_renders() {
    let ctx = GpuContext::new_headless().expect("gpu ctx");
    let glb = build_test_cube_glb();
    let skel = build_test_skeleton();

    let params_no_xray = ViewportRenderParams { shading_mode: ShadingMode::PbrNeutral, show_grid: true, show_skeleton_xray: false, ..Default::default() };
    let params_xray = ViewportRenderParams { show_skeleton_xray: true, ..params_no_xray };
    let png_plain = render_glb_offscreen_png(&ctx, &glb, Some(&skel), 320, 240, None, &params_no_xray).expect("render plain");
    let png_xray = render_glb_offscreen_png(&ctx, &glb, Some(&skel), 320, 240, None, &params_xray).expect("render xray");
    assert_eq!(&png_plain[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png_xray[..8], b"\x89PNG\r\n\x1a\n");

    let img_plain = image::load_from_memory(&png_plain).expect("decode plain").to_rgba8();
    let img_xray = image::load_from_memory(&png_xray).expect("decode xray").to_rgba8();
    assert_eq!(img_plain.dimensions(), (320, 240));
    let non_bg = img_plain.pixels().filter(|p| p[0] > 30 || p[1] > 30 || p[2] > 30).count();
    assert!(non_bg > 3000, "rendered mesh too sparse: {non_bg} lit pixels");
    let xray_diff = img_plain.pixels().zip(img_xray.pixels()).filter(|(a, b)| a != b).count();
    assert!(xray_diff > 150, "proto-skeleton X-Ray overlay produced too few changed pixels: {xray_diff}");

    let mut vp = ViewportRenderer::new(Arc::clone(&ctx.device), Arc::clone(&ctx.queue), wgpu::TextureFormat::Rgba8Unorm);
    let bounds = vp.load_glb(&glb).expect("load glb");
    let mut cam = OrbitCamera::fit_bounds(&bounds);
    cam.orbit(0.3, 0.1);
    cam.pan(0.05, -0.02);
    cam.zoom(0.95);
    for mode in [ShadingMode::Wireframe, ShadingMode::WorldNormal, ShadingMode::FlatClay] {
        let rgba = vp.render_offscreen_rgba8(&ctx, 160, 120, &cam, &ViewportRenderParams { shading_mode: mode, ..Default::default() }).expect("mode render");
        assert_eq!(rgba.len(), 160 * 120 * 4);
    }
}
