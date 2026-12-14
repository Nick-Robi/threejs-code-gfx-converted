use std::collections::BTreeMap;

use t2a_gpu::{GpuContext, MaterialFinalizeOptions, MaterialFinalizer};
use t2a_types::{
    BakeChannelKind, ColorSpace, KhrMaterialExtensionsIr, MaterialAlphaMode, MaterialRendererPath,
    NormalConvention, RawBakedAovBuffers, RawBakedAovMeta, RawMaterialPbrMetadata, SsaaFactor,
};

fn ssaa_mult(ssaa: SsaaFactor) -> u32 {
    match ssaa {
        SsaaFactor::X1 => 1,
        SsaaFactor::X2 => 2,
        SsaaFactor::X4 => 4,
    }
}

fn make_raw_buffers(
    res: u32,
    ssaa: SsaaFactor,
    base_color_is_srgb: bool,
    base_val: [f32; 4],
    extra_channels: BTreeMap<BakeChannelKind, Vec<f32>>,
) -> RawBakedAovBuffers {
    let bw = res * ssaa_mult(ssaa);
    let bh = bw;
    let n = (bw as usize) * (bh as usize);
    let mut base_color = vec![0.0f32; n * 4];
    let mut normal = vec![0.0f32; n * 4];
    let mut orm = vec![0.0f32; n * 4];
    let mut emissive = vec![0.0f32; n * 4];
    let mut coverage = vec![0.0f32; n * 4];

    for y in 0..bh {
        for x in 0..(bw / 2) {
            let b = ((y * bw + x) as usize) * 4;
            base_color[b..b + 4].copy_from_slice(&base_val);
            normal[b..b + 4].copy_from_slice(&[0.5, 0.5, 1.0, 1.0]);
            orm[b..b + 4].copy_from_slice(&[1.0, 0.5, 0.25, 1.0]);
            emissive[b..b + 4].copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
            coverage[b..b + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
        }
    }

    RawBakedAovBuffers {
        meta: RawBakedAovMeta {
            material_id: "mat_test".to_string(),
            material_name: "TestPhysical".to_string(),
            source_material_type: "MeshPhysicalMaterial".to_string(),
            renderer_path: if base_color_is_srgb {
                MaterialRendererPath::Unlit
            } else {
                MaterialRendererPath::Webgl2Mrt
            },
            width: res,
            height: res,
            bake_width: bw,
            bake_height: bh,
            ssaa_factor: ssaa,
            origin_bottom_left: false,
            used_mrt: true,
            jfa_passes: 0,
            jfa_applied: false,
            downsampled: false,
            channels_uploaded: false,
            base_color_is_srgb,
            has_source_ao: false,
            bake_duration_ms: 12.5,
            jfa_duration_ms: 0.0,
            ao_duration_ms: 0.0,
            base_color_b64: None,
            normal_b64: None,
            orm_b64: None,
            emissive_b64: None,
            coverage_b64: None,
            extra_channels: extra_channels.keys().copied().collect(),
            extra_channels_b64: BTreeMap::new(),
            pbr: RawMaterialPbrMetadata {
                alpha_mode: MaterialAlphaMode::Opaque,
                alpha_cutoff: 0.5,
                double_sided: false,
                uses_vertex_colors: false,
                uses_source_uv_transform: false,
                uses_world_space_shading: false,
                base_color_factor: [1.0, 1.0, 1.0, 1.0],
                metallic_factor: 0.25,
                roughness_factor: 0.5,
                emissive_factor: [0.0, 0.0, 0.0],
                dispersion: None,
                extensions: KhrMaterialExtensionsIr::default(),
                diagnostics: Vec::new(),
            },
        },
        base_color,
        normal,
        orm,
        emissive,
        coverage,
        extra_channels,
    }
}

#[test]
fn base_color_is_srgb_skips_double_gamma_encoding() {
    let ctx = GpuContext::new_headless().expect("gpu ctx");
    let finalizer = MaterialFinalizer::new(&ctx);
    let opts = MaterialFinalizeOptions {
        bake_ao: false,
        ..MaterialFinalizeOptions::default()
    };

    let raw_srgb = make_raw_buffers(16, SsaaFactor::X1, true, [0.1, 0.2, 0.5, 1.0], BTreeMap::new());
    let out_srgb = finalizer
        .finalize_material(&ctx, &raw_srgb, None, None, &opts)
        .expect("finalize srgb");
    let png_srgb = out_srgb
        .encoded
        .textures_by_channel
        .get(&BakeChannelKind::Unlit)
        .expect("unlit png");
    let img_srgb = image::load_from_memory(png_srgb).expect("decode srgb").to_rgba8();
    let px_srgb = img_srgb.get_pixel(2, 2).0;
    assert!((px_srgb[0] as i32 - 26).abs() <= 1, "expected ~26, got {px_srgb:?}");
    assert!((px_srgb[1] as i32 - 51).abs() <= 1, "expected ~51, got {px_srgb:?}");
    assert!((px_srgb[2] as i32 - 128).abs() <= 1, "expected ~128, got {px_srgb:?}");

    let raw_lin = make_raw_buffers(16, SsaaFactor::X1, false, [0.1, 0.2, 0.5, 1.0], BTreeMap::new());
    let out_lin = finalizer
        .finalize_material(&ctx, &raw_lin, None, None, &opts)
        .expect("finalize linear");
    let png_lin = out_lin
        .encoded
        .textures_by_channel
        .get(&BakeChannelKind::BaseColor)
        .expect("baseColor png");
    let img_lin = image::load_from_memory(png_lin).expect("decode lin").to_rgba8();
    let px_lin = img_lin.get_pixel(2, 2).0;
    assert!((px_lin[0] as i32 - 89).abs() <= 2, "expected sRGB(0.1)~89, got {px_lin:?}");
}

#[test]
fn extra_physical_extension_aovs_dilate_downsample_and_encode() {
    let ctx = GpuContext::new_headless().expect("gpu ctx");
    let finalizer = MaterialFinalizer::new(&ctx);
    let (res, ssaa) = (32u32, SsaaFactor::X2);
    let bw = res * ssaa_mult(ssaa);
    let n = (bw as usize) * (bw as usize);

    let specs: [(BakeChannelKind, [f32; 4], ColorSpace); 7] = [
        (BakeChannelKind::Clearcoat, [0.8, 0.2, 0.0, 1.0], ColorSpace::Linear),
        (BakeChannelKind::ClearcoatNormal, [0.5, 0.6, 0.9, 1.0], ColorSpace::Linear),
        (BakeChannelKind::Transmission, [0.7, 0.4, 0.0, 1.0], ColorSpace::Linear),
        (BakeChannelKind::Sheen, [0.5, 0.25, 0.1, 0.6], ColorSpace::Srgb),
        (BakeChannelKind::Iridescence, [0.9, 0.5, 0.0, 1.0], ColorSpace::Linear),
        (BakeChannelKind::Anisotropy, [0.8, 0.5, 0.7, 1.0], ColorSpace::Linear),
        (BakeChannelKind::Specular, [0.6, 0.3, 0.2, 0.8], ColorSpace::Srgb),
    ];

    let mut extras = BTreeMap::new();
    for (kind, val, _) in &specs {
        let mut buf = vec![0.0f32; n * 4];
        let val_b = [
            (val[0] * 0.65).max(0.25),
            (val[1] * 0.75 + 0.15).min(1.0),
            (val[2] * 0.5 + 0.2).min(1.0),
            val[3],
        ];
        for y in 0..bw {
            let px = if y < bw / 2 { val } else { &val_b };
            for x in 0..(bw / 2) {
                let b = ((y * bw + x) as usize) * 4;
                buf[b..b + 4].copy_from_slice(px);
            }
        }
        extras.insert(*kind, buf);
    }

    let raw = make_raw_buffers(res, ssaa, false, [0.4, 0.5, 0.6, 1.0], extras);
    let opts = MaterialFinalizeOptions {
        bake_ao: false,
        ..MaterialFinalizeOptions::default()
    };
    let out = finalizer
        .finalize_material(&ctx, &raw, None, None, &opts)
        .expect("finalize with all 7 extras");

    for (kind, _, expected_cs) in specs {
        let desc = out
            .encoded
            .material_ir
            .channels
            .iter()
            .find(|c| c.channel == kind)
            .unwrap_or_else(|| panic!("missing descriptor for {kind:?}"));
        assert_eq!(desc.width, res);
        assert_eq!(desc.height, res);
        assert_eq!(desc.color_space, expected_cs);
        assert_eq!(desc.ssaa_factor, SsaaFactor::X2);
        assert!(desc.jfa_dilated);
        if kind == BakeChannelKind::ClearcoatNormal {
            assert_eq!(desc.normal_convention, Some(NormalConvention::OpenglPlusY));
        }
        let bytes = out
            .encoded
            .textures_by_channel
            .get(&kind)
            .expect("encoded extra png");
        let img = image::load_from_memory(bytes).expect("decode extra png").to_rgba8();
        assert_eq!(img.dimensions(), (res, res));
        let gutter_px = img.get_pixel(res - 2, res / 2).0;
        assert!(
            gutter_px[0] > 40,
            "expected JFA dilation into right gutter for {kind:?}, got {gutter_px:?}"
        );
    }
}

#[test]
fn constant_uniform_map_folds_to_4x4_and_encodes_rgb8_when_opaque() {
    let ctx = GpuContext::new_headless().expect("gpu ctx");
    let finalizer = MaterialFinalizer::new(&ctx);
    let mut raw = make_raw_buffers(32, SsaaFactor::X1, false, [0.2, 0.4, 0.6, 1.0], BTreeMap::new());
    raw.meta.pbr.uses_world_space_shading = true;
    let out = finalizer
        .finalize_material(&ctx, &raw, None, None, &MaterialFinalizeOptions::default())
        .expect("finalize constant");
    assert!(out.encoded.material_ir.uses_world_space_shading);

    for kind in [BakeChannelKind::BaseColor, BakeChannelKind::Normal, BakeChannelKind::Orm] {
        let desc = out
            .encoded
            .material_ir
            .channels
            .iter()
            .find(|c| c.channel == kind)
            .expect("channel descriptor");
        assert_eq!((desc.width, desc.height), (4, 4), "{kind:?} should fold to 4x4");
        let png = &out.encoded.textures_by_channel[&kind];
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(png[25], 2, "{kind:?} opaque PNG must use ColorType::Rgb8 (2)");
        let img = image::load_from_memory(png).expect("decode folded png");
        assert_eq!((img.width(), img.height()), (4, 4));
    }

    let mut alpha_raw = make_raw_buffers(16, SsaaFactor::X1, false, [0.5, 0.5, 0.5, 0.5], BTreeMap::new());
    alpha_raw.meta.pbr.alpha_mode = MaterialAlphaMode::Blend;
    let bw = alpha_raw.meta.bake_width;
    for x in 0..(bw / 4) {
        let b = (x as usize) * 4;
        alpha_raw.base_color[b..b + 4].copy_from_slice(&[0.9, 0.1, 0.1, 0.25]);
    }
    let alpha_out = finalizer
        .finalize_material(&ctx, &alpha_raw, None, None, &MaterialFinalizeOptions::default())
        .expect("finalize alpha");
    let bc_desc = alpha_out
        .encoded
        .material_ir
        .channels
        .iter()
        .find(|c| c.channel == BakeChannelKind::BaseColor)
        .expect("baseColor desc");
    assert_eq!((bc_desc.width, bc_desc.height), (16, 16));
    let bc_png = &alpha_out.encoded.textures_by_channel[&BakeChannelKind::BaseColor];
    assert_eq!(bc_png[25], 6, "translucent PNG must keep ColorType::Rgba8 (6)");
}
