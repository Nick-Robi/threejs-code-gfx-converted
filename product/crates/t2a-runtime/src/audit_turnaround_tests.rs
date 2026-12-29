use super::*;

#[test]
fn audit_freeform_palette() {
    assert_eq!(hex_to_rgb_u8("a\u{e9}bcd"), [128; 3]);
    assert_eq!(hex_to_rgb_u8("#4080ff"), [64, 128, 255]);
}

#[test]
fn audit_mtoon_color() {
    let mut spec = FlagshipSpec::default();
    spec.palette.outline = "#808080".into();
    let profile = &build_character_physics_for_spec(&spec).mtoon_profiles[0];
    assert!((profile.outline_color[0] - 0.21586).abs() < 0.00001);
    assert_eq!(hex_to_linear_f32("#00ffff", 0.68), [0., 0.68, 0.68]);
}

#[test]
fn audit_image_only_topology() {
    let cfg = image_turnaround_config("sample".into(), 168.0, 6.55, 12, 5, Vec::new());
    assert_eq!(
        (
            cfg.metadata.degenerate_faces,
            cfg.metadata.non_manifold_edges
        ),
        (u32::MAX, u32::MAX)
    );
    assert_eq!(cfg.metadata.triangle_count, 12);
}
