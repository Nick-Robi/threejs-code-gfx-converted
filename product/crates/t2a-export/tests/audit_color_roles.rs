#[path = "common/pbr_material.rs"]
mod pbr_material;
#[path = "common/png.rs"]
mod png;

use t2a_export::glb_materials::append_materials;
use t2a_types::BakeChannelKind::*;

#[test]
fn identical_bytes_share_glb_images_only_with_matching_color_roles() {
    let mut material = pbr_material::make_baked_pbr_material("test", "Test", true);
    let pixel = png::encode_solid_png(1, 1, [128, 96, 64, 32]);
    for (kind, expected) in [
        (Unlit, 1), (Emissive, 1), (Sheen, 1), (Specular, 1), (Coverage, 1),
        (Orm, 2), (Ao, 2), (Normal, 2), (Clearcoat, 2), (ClearcoatNormal, 2),
        (Transmission, 2), (Iridescence, 2), (Anisotropy, 2),
    ] {
        material.textures_by_channel = [(BaseColor, pixel.clone()), (kind, pixel.clone())].into();
        let mut root = gltf_json::Root::default();
        append_materials(
            &mut root,
            &mut Vec::new(),
            std::slice::from_ref(&material),
            &mut Default::default(),
        );
        assert_eq!(root.images.len(), expected, "{kind:?}");
    }
}
