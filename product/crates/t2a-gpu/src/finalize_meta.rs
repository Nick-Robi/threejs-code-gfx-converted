use t2a_types::{
    BakeChannelKind, BakePassConfig, BakedTextureFormat, ColorSpace, MaterialBakeIr,
    NormalConvention, RendererMode, ShaderDiagnosticSeverity, SsaaFactor, TextureChannelDescriptor,
    TextureResolution, SCHEMA_VERSION,
};

use crate::color::sha256_hex_bytes;
use crate::finalize::FinalizedMaterialOutput;

pub(crate) fn channel_suffix(kind: BakeChannelKind) -> &'static str {
    match kind {
        BakeChannelKind::BaseColor => "baseColor",
        BakeChannelKind::Unlit => "unlit",
        BakeChannelKind::Normal => "normal",
        BakeChannelKind::Orm => "orm",
        BakeChannelKind::Emissive => "emissive",
        BakeChannelKind::Coverage => "coverage",
        BakeChannelKind::Clearcoat => "clearcoat",
        BakeChannelKind::ClearcoatNormal => "clearcoatNormal",
        BakeChannelKind::Transmission => "transmission",
        BakeChannelKind::Sheen => "sheen",
        BakeChannelKind::Iridescence => "iridescence",
        BakeChannelKind::Anisotropy => "anisotropy",
        BakeChannelKind::Specular => "specular",
        BakeChannelKind::Ao => "ao",
    }
}

pub(crate) fn extra_channel_force_opaque(kind: BakeChannelKind) -> bool {
    !matches!(kind, BakeChannelKind::Sheen | BakeChannelKind::Specular)
}

pub(crate) fn make_descriptor(
    mat_id: &str,
    prefix: &str,
    channel: BakeChannelKind,
    width: u32,
    height: u32,
    ssaa_factor: SsaaFactor,
    png_bytes: &[u8],
) -> TextureChannelDescriptor {
    let color_space = if channel.uses_srgb_rgb() {
        ColorSpace::Srgb
    } else {
        ColorSpace::Linear
    };
    let normal_convention = matches!(
        channel,
        BakeChannelKind::Normal | BakeChannelKind::ClearcoatNormal
    )
    .then_some(NormalConvention::OpenglPlusY);
    let safe_id: String = mat_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let uri = format!(
        "{}/{}_{}.png",
        prefix.trim_end_matches('/'),
        safe_id,
        channel_suffix(channel)
    );
    TextureChannelDescriptor {
        channel,
        uri,
        width,
        height,
        color_space,
        format: BakedTextureFormat::Png8,
        bit_depth: 8,
        normal_convention,
        jfa_dilated: true,
        ssaa_factor,
        sha256: sha256_hex_bytes(png_bytes),
    }
}

pub fn build_material_bake_ir(
    renderer_mode: RendererMode,
    resolution: TextureResolution,
    ssaa_factor: SsaaFactor,
    ao_ray_count: u32,
    finalized: &[FinalizedMaterialOutput],
) -> MaterialBakeIr {
    let mut materials = Vec::with_capacity(finalized.len());
    let mut diagnostics = Vec::new();
    let mut max_jfa_passes = 0u32;
    let mut bake_duration_ms = 0.0f64;
    let mut ao_duration_ms = 0.0f64;
    let mut jfa_duration_ms = 0.0f64;

    for item in finalized {
        materials.push(item.encoded.material_ir.clone());
        diagnostics.extend(item.encoded.material_ir.diagnostics.iter().cloned());
        max_jfa_passes = max_jfa_passes.max(item.jfa_passes);
        bake_duration_ms += item.bake_duration_ms;
        ao_duration_ms += item.ao_duration_ms;
        jfa_duration_ms += item.jfa_duration_ms;
    }

    let unbakeable_warnings_count = diagnostics
        .iter()
        .filter(|d| {
            matches!(
                d.severity,
                ShaderDiagnosticSeverity::Warning | ShaderDiagnosticSeverity::Error
            )
        })
        .count() as u32;

    MaterialBakeIr {
        schema_version: SCHEMA_VERSION.to_string(),
        renderer_mode,
        pass_config: BakePassConfig {
            resolution,
            ssaa_factor,
            jfa_passes: max_jfa_passes,
            jfa_precision: "RGBA32F".to_string(),
            tone_mapping: "NoToneMapping".to_string(),
            msaa_samples: 0,
            ao_ray_count,
            coverage_channel_format: "RGBA32F".to_string(),
        },
        materials,
        diagnostics,
        unbakeable_warnings_count,
        bake_duration_ms,
        ao_duration_ms,
        jfa_duration_ms,
    }
}

#[test]
fn audit_descriptor_transfer_and_alpha_are_independent() {
    use BakeChannelKind::*;
    for (space, channels) in [
        (ColorSpace::Srgb, &[BaseColor, Emissive, Unlit, Specular, Sheen][..]),
        (ColorSpace::Linear, &[Normal, Orm, Coverage, Transmission, Clearcoat, ClearcoatNormal, Iridescence, Anisotropy, Ao][..]),
    ] {
        for &channel in channels {
            let desc = make_descriptor("material", "maps", channel, 1, 1, SsaaFactor::X1, &[1, 2, 3]);
            assert_eq!(desc.color_space, space, "{channel:?}");
            assert_eq!(extra_channel_force_opaque(channel), !matches!(channel, Sheen | Specular));
        }
    }
}
