use t2a_ir::{
    canonicalize_json, classify_scene_nodes, derive_asset_id, derive_asset_name_from_file,
    engine_target_profile, glsl_scan::find_ident_token, hash_headless_recipe, hash_source_code,
    sanitize_entry_file_name, validate_conversion_options, validate_job_event,
    validate_parity_report, RecipeHashInput,
};
use t2a_types::{
    Box3Bounds, ConversionOptions, EngineTarget, JobEvent, JobStage, JobStatus, MaterialSide,
    NormalConvention, ParityAggregateMetrics, ParityCameraViewKind, ParityComparisonMode,
    ParityReport, ParityThresholds, ParityViewMetrics, RendererMode, SceneNodeSnapshot,
    SourceInputKind, StudioFilterOverrides, StudioNodeClass, TextureResolution, SCHEMA_VERSION,
};

#[test]
fn canonical_hashing_normalizes_keys_newlines_and_negative_zero() {
    let a = canonicalize_json(&serde_json::json!({ "b": 1, "a": { "z": -0.0, "y": 2 } })).unwrap();
    let b = canonicalize_json(&serde_json::json!({ "a": { "y": 2, "z": 0 }, "b": 1 })).unwrap();
    assert_eq!(a, b);

    let h_lf = hash_source_code("const x = 1;\nconst y = 2;\n", "dir\\scene.tsx").unwrap();
    let h_crlf = hash_source_code("const x = 1;\r\nconst y = 2;\r\n", "dir/scene.tsx").unwrap();
    assert_eq!(h_lf, h_crlf);
    assert_eq!(h_lf.len(), 64);

    let recipe_hash = hash_headless_recipe(&RecipeHashInput {
        source_hash: h_lf,
        entry_file: "dir\\scene.tsx".to_string(),
        source_kind: SourceInputKind::R3fTsx,
        renderer_mode: RendererMode::R3f,
        freeze_time_sec: 1.5,
        freeze_frame_index: 90,
        seed: 1337,
        options: ConversionOptions::default(),
        three_version: "0.187.0".to_string(),
        compiler_version: "0.2.0".to_string(),
    })
    .unwrap();
    assert_eq!(recipe_hash.len(), 64);
    assert_eq!(
        derive_asset_id(&recipe_hash, "Kitbash Turret!"),
        format!("kitbash-turret-{}", &recipe_hash[..12])
    );
}

#[test]
fn engine_target_profiles_enforce_hard_3d_gates() {
    let unity = engine_target_profile(EngineTarget::Unity);
    assert!(!unity.gltfpack_args.iter().any(|a| a == "-cz" || a == "-tw"));
    assert!(!unity.gltfpack_args.windows(2).any(|w| w[0] == "-ce" && w[1] == "khr"));

    let ue5 = engine_target_profile(EngineTarget::Ue5);
    assert!(ue5.gltfpack_args.iter().any(|a| a == "-noq"));
    assert_eq!(ue5.normal_convention, NormalConvention::DirectxMinusY);
    assert!((ue5.unit_scale_from_meters - 100.0).abs() < 1e-4);

    let godot = engine_target_profile(EngineTarget::Godot);
    assert!(godot.gltfpack_args.iter().any(|a| a == "-noq"));

    let roblox = engine_target_profile(EngineTarget::Roblox);
    assert_eq!(roblox.max_triangles_per_part, Some(20_000));
    assert_eq!(roblox.max_texture_resolution, TextureResolution::Res1024);
    assert!((roblox.unit_scale_from_meters - 3.5714).abs() < 1e-4);

    assert_eq!(sanitize_entry_file_name(Some("../foo/bar?.tsx")), "bar_.tsx");
    assert_eq!(derive_asset_name_from_file("01-kitbash-turret.tsx", None), "01-kitbash-turret");
}

#[test]
fn studio_classifier_filters_lights_helpers_floor_skybox_and_honors_overrides() {
    let nodes = vec![
        SceneNodeSnapshot {
            id: "root".into(),
            name: "scene".into(),
            object_type: "Scene".into(),
            parent_id: None,
            visible: true,
            is_light: false,
            is_camera: false,
            is_helper: false,
            is_mesh: false,
            material_type: None,
            material_side: None,
            geometry_type: None,
            world_bounds: None,
            triangle_count: 0,
            user_data_studio_tag: None,
        },
        SceneNodeSnapshot {
            id: "root/turret#0".into(),
            name: "turret_hull".into(),
            object_type: "Mesh".into(),
            parent_id: Some("root".into()),
            visible: true,
            is_light: false,
            is_camera: false,
            is_helper: false,
            is_mesh: true,
            material_type: Some("MeshPhysicalMaterial".into()),
            material_side: Some(MaterialSide::FrontSide),
            geometry_type: Some("BoxGeometry".into()),
            world_bounds: Some(Box3Bounds {
                min: [-0.5, 0.0, -0.5],
                max: [0.5, 1.2, 0.5],
            }),
            triangle_count: 1200,
            user_data_studio_tag: None,
        },
        SceneNodeSnapshot {
            id: "root/floor#1".into(),
            name: "studio_floor".into(),
            object_type: "Mesh".into(),
            parent_id: Some("root".into()),
            visible: true,
            is_light: false,
            is_camera: false,
            is_helper: false,
            is_mesh: true,
            material_type: Some("MeshStandardMaterial".into()),
            material_side: Some(MaterialSide::FrontSide),
            geometry_type: Some("PlaneGeometry".into()),
            world_bounds: Some(Box3Bounds {
                min: [-20.0, 0.0, -20.0],
                max: [20.0, 0.0, 20.0],
            }),
            triangle_count: 2,
            user_data_studio_tag: None,
        },
        SceneNodeSnapshot {
            id: "root/key#2".into(),
            name: "key_light".into(),
            object_type: "DirectionalLight".into(),
            parent_id: Some("root".into()),
            visible: true,
            is_light: true,
            is_camera: false,
            is_helper: false,
            is_mesh: false,
            material_type: None,
            material_side: None,
            geometry_type: None,
            world_bounds: None,
            triangle_count: 0,
            user_data_studio_tag: None,
        },
        SceneNodeSnapshot {
            id: "root/grid#3".into(),
            name: "grid".into(),
            object_type: "GridHelper".into(),
            parent_id: Some("root".into()),
            visible: true,
            is_light: false,
            is_camera: false,
            is_helper: true,
            is_mesh: false,
            material_type: None,
            material_side: None,
            geometry_type: None,
            world_bounds: None,
            triangle_count: 0,
            user_data_studio_tag: None,
        },
    ];

    let res = classify_scene_nodes(&nodes, None);
    assert!(res.asset_node_ids.contains(&"root/turret#0".to_string()));
    assert!(res.excluded_node_ids.contains(&"root/floor#1".to_string()));
    assert!(res.excluded_node_ids.contains(&"root/key#2".to_string()));
    assert!(res.excluded_node_ids.contains(&"root/grid#3".to_string()));

    let overrides = StudioFilterOverrides {
        force_include_node_ids: vec!["root/floor#1".to_string()],
        force_exclude_node_ids: vec!["root/turret#0".to_string()],
        include_invisible_nodes: None,
    };
    let overridden = classify_scene_nodes(&nodes, Some(&overrides));
    let floor_dec = overridden
        .summary
        .decisions
        .iter()
        .find(|d| d.node_id == "root/floor#1")
        .unwrap();
    assert_eq!(floor_dec.classification, StudioNodeClass::Asset);
    assert!(overridden.excluded_node_ids.contains(&"root/turret#0".to_string()));

    let mut with_tagged_studio = nodes.clone();
    with_tagged_studio.push(SceneNodeSnapshot {
        id: "root/huge_rig#4".into(),
        name: "rig_cage".into(),
        object_type: "Mesh".into(),
        parent_id: Some("root".into()),
        visible: true,
        is_light: false,
        is_camera: false,
        is_helper: false,
        is_mesh: true,
        material_type: Some("MeshStandardMaterial".into()),
        material_side: Some(MaterialSide::FrontSide),
        geometry_type: Some("BoxGeometry".into()),
        world_bounds: Some(Box3Bounds {
            min: [-50.0, 0.0, -50.0],
            max: [50.0, 50.0, 50.0],
        }),
        triangle_count: 12,
        user_data_studio_tag: Some("studio".into()),
    });
    let tagged_res = classify_scene_nodes(&with_tagged_studio, None);
    assert!(tagged_res.excluded_node_ids.contains(&"root/huge_rig#4".to_string()));
    assert!(tagged_res.excluded_node_ids.contains(&"root/floor#1".to_string()));
}

#[test]
fn validators_accept_valid_inputs_and_reject_out_of_bounds_values() {
    let mut opts = ConversionOptions::default();
    assert!(validate_conversion_options(&opts).ok);
    opts.crease_angle_deg = 220.0;
    opts.targets.clear();
    let bad_opts = validate_conversion_options(&opts);
    assert!(!bad_opts.ok);
    assert!(bad_opts.issues.len() >= 2);

    let report = ParityReport {
        schema_version: SCHEMA_VERSION.to_string(),
        asset_id: "turret-123".to_string(),
        target: EngineTarget::CanonicalGlb,
        comparison_mode: ParityComparisonMode::SameRenderer,
        lighting_profile: "khronos-pbr-neutral".to_string(),
        view_count: 1,
        passed: true,
        aggregate: ParityAggregateMetrics {
            flip_mean: 0.004,
            flip_max_view: 0.006,
            silhouette_iou_min: 0.995,
            silhouette_iou_mean: 0.998,
            albedo_delta_e00_mean: 0.4,
            albedo_delta_e00_p95: 1.1,
            ssim_mean: 0.994,
            ssim_min: 0.991,
            world_normal_error_mean_deg: 0.4,
            world_normal_error_p95_deg: 0.7,
        },
        thresholds: ParityThresholds::for_mode(ParityComparisonMode::SameRenderer),
        views: vec![ParityViewMetrics {
            view: ParityCameraViewKind::OrthoFront,
            flip_mean: 0.004,
            flip_p95: 0.01,
            silhouette_iou: 0.998,
            albedo_delta_e00_mean: 0.4,
            albedo_delta_e00_p95: 1.1,
            ssim: 0.994,
            world_normal_error_mean_deg: 0.4,
            world_normal_error_p95_deg: 0.7,
            reference_image_uri: None,
            candidate_image_uri: None,
            flip_heatmap_uri: None,
        }],
        failed_reasons: Vec::new(),
        duration_ms: 120.0,
        evaluated_at_iso: "2026-12-08T15:00:00Z".to_string(),
    };
    assert!(validate_parity_report(&report).ok);
    let mut bad_report = report.clone();
    bad_report.view_count = 14;
    assert!(!validate_parity_report(&bad_report).ok);

    assert_eq!(find_ident_token("x_é_x é", &["é"], false), Some((7, "é")));
    assert_eq!(find_ident_token("αβγ uTime", &["uTime"], false), Some((7, "uTime")));

    let evt = JobEvent {
        job_id: "job_1".to_string(),
        seq: 1,
        stage: JobStage::Analyzing,
        status: JobStatus::Running,
        progress_pct: 15.0,
        message: "Analyzing".to_string(),
        timestamp_iso: "2026-12-08T15:00:00Z".to_string(),
        metrics: None,
        artifact_uris: None,
        error: None,
    };
    assert!(validate_job_event(&evt).ok);
}
