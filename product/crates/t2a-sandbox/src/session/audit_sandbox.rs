use super::*;

#[test]
fn extra_module_cannot_replace_analyzed_entry() {
    let mut opts = SandboxLaunchOptions::default();
    opts.extra_files
        .insert("dir/helper.js".into(), "export const helper = 2;".into());
    let launch = |opts: &SandboxLaunchOptions| {
        prepare_modules("export const value = 1;", "dir/main.js", opts)
    };
    let valid = launch(&opts).unwrap();
    assert_eq!(
        valid.user_files["module.js"],
        valid.user_files["dir/main.js"]
    );
    assert!(valid.user_files.contains_key("dir/helper.js"));
    opts.renderer_mode = Some(RendererMode::WebgpuTsl);
    assert_eq!(
        launch(&opts).unwrap().renderer_mode,
        RendererMode::WebgpuTsl
    );
    opts.extra_files
        .insert("dir/./main.js".into(), "export const value = 3;".into());
    assert!(matches!(launch(&opts), Err(T2aError::Validation(_))));
}

#[test]
fn invalidation_removes_materials_before_preparation_can_fail() {
    let mut state = BakeState {
        upload_prefix: Some("previous".into()),
        material_ids: vec!["first".into()],
    };
    assert_eq!(state.invalidate().as_deref(), Some("previous"));
    assert!(state.material_ids.is_empty());
    assert_eq!(state.invalidate(), None);
}
