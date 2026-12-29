#[path = "common/cube.rs"]
mod cube;

use std::borrow::Cow;

use gltf::binary::{Glb, Header};
use serde_json::{json, Value};
use t2a_export::vrm_writer::{write_vrm1_glb, VrmMetadata, VRM1_REQUIRED_BONES};
use t2a_export::{
    build_headless_recipe, consolidate_static_submeshes_by_material, render_r3f_component_tsx,
    render_reproduce_ps1, render_reproduce_sh, sanitize_component_name, RecipeBuildInput,
};
use t2a_types::{
    CharacterPhysicsIr, ConversionOptions, HeadlessRecipe, RendererMode, SourceInputKind,
};

fn recipe(generate_lods: bool) -> HeadlessRecipe {
    build_headless_recipe(&RecipeBuildInput {
        source_code: "export default function Hero() { return null; }".into(),
        entry_file: "hero.tsx".into(),
        source_kind: SourceInputKind::R3fTsx,
        renderer_mode: RendererMode::WebgpuTsl,
        options: ConversionOptions {
            generate_lods,
            ..Default::default()
        },
        created_at_iso: None,
    })
    .unwrap()
}

#[test]
fn powershell_input_default_is_a_literal() {
    let mut input = recipe(false);
    let script = render_reproduce_ps1(&input);
    assert!(script.contains("$InputFile = 'hero.tsx',"));
    input.entry_file = "a'b.tsx".into();
    let escaped = render_reproduce_ps1(&input);
    assert!(escaped.contains("$InputFile = 'a''b.tsx',"));
    #[cfg(windows)]
    for code in [script, escaped] {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut parser = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", "$errors=$null; $null=[System.Management.Automation.Language.Parser]::ParseInput([Console]::In.ReadToEnd(),[ref]$null,[ref]$errors); if ($errors) { $errors; exit 1 }"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        parser
            .stdin
            .take()
            .unwrap()
            .write_all(code.as_bytes())
            .unwrap();
        assert!(parser.wait().unwrap().success());
    }
}

#[test]
fn replay_always_has_one_output_directory() {
    let recipe = recipe(false);
    assert!(recipe.cli_command.contains("--out-dir ./out"));
    for command in [
        recipe.cli_command.clone(),
        render_reproduce_ps1(&recipe),
        render_reproduce_sh(&recipe),
    ] {
        assert_eq!(command.matches("--out").count(), 1);
    }
}

#[test]
fn replay_keeps_lod_selection() {
    for lods in [false, true] {
        let recipe = recipe(lods);
        for command in [
            recipe.cli_command.clone(),
            render_reproduce_ps1(&recipe),
            render_reproduce_sh(&recipe),
        ] {
            assert_eq!(
                command
                    .split_whitespace()
                    .filter(|&s| s == "--lods")
                    .count(),
                usize::from(lods)
            );
        }
    }
}

#[test]
fn static_triangle_limit_is_a_ceiling() {
    let mut sub = cube::make_watertight_cube_submesh("cube", "mat", true);
    sub.indices = sub.indices[..3].repeat(750);
    for (cap, sizes) in [(1000, vec![750]), (500, vec![500, 250])] {
        let parts = consolidate_static_submeshes_by_material(std::slice::from_ref(&sub), cap);
        assert_eq!(
            parts
                .iter()
                .map(|p| p.indices.len() / 3)
                .collect::<Vec<_>>(),
            sizes
        );
        assert!(parts.iter().all(|p| p.colors.is_some()));
    }
}

fn glb(root: Value, bin: Option<Vec<u8>>) -> Vec<u8> {
    Glb {
        header: Header {
            magic: *b"glTF",
            version: 2,
            length: 0,
        },
        json: Cow::Owned(serde_json::to_vec(&root).unwrap()),
        bin: bin.map(Cow::Owned),
    }
    .to_vec()
    .unwrap()
}

fn avatar(names: &[&str]) -> t2a_export::vrm_writer::VrmExportOutput {
    let nodes: Vec<_> = names.iter().map(|name| json!({"name":name})).collect();
    let bytes = glb(json!({"asset":{"version":"2.0"},"nodes":nodes}), None);
    write_vrm1_glb(
        &bytes,
        &CharacterPhysicsIr::default_anime_humanoid(),
        &[],
        &VrmMetadata::default(),
    )
    .unwrap()
}

#[test]
fn incomplete_humanoid_is_inspectable_but_invalid() {
    assert!(avatar(VRM1_REQUIRED_BONES).report.valid);
    for bones in [&[][..], &VRM1_REQUIRED_BONES[1..]] {
        let report = avatar(bones).report;
        assert!(!report.required_bones_present);
        assert!(!report.valid);
        assert!(report.issues.iter().any(|issue| issue.contains("hips")));
    }
}

#[test]
fn bip_limb_sides_resolve_to_distinct_nodes() {
    let mut bones = VRM1_REQUIRED_BONES.to_vec();
    let left = bones.iter().position(|&n| n == "leftUpperArm").unwrap();
    let right = bones.iter().position(|&n| n == "rightUpperArm").unwrap();
    bones[left] = "J_Bip_L_UpperArm";
    bones[right] = "J_Bip_R_UpperArm";
    let result = avatar(&bones);
    assert!(result.report.required_bones_present && result.report.valid);
    let root: Value =
        serde_json::from_slice(&Glb::from_slice(&result.bytes).unwrap().json).unwrap();
    let mapped = &root["extensions"]["VRMC_vrm"]["humanoid"]["humanBones"];
    assert_eq!(mapped["leftUpperArm"]["node"], left);
    assert_eq!(mapped["rightUpperArm"]["node"], right);
}

#[test]
fn quoted_jsx_names_are_expressions() {
    let data = json!({
        "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
        "nodes":[{"name":"a\"b","children":[1]}, {"name":"n\"m","mesh":0,"children":[2]}, {"name":"$child1","mesh":0,"skin":0}],
        "skins":[{"joints":[0]}], "meshes":[{"primitives":[{"attributes":{}}]}]
    });
    let (_, tsx) =
        render_r3f_component_tsx(&serde_json::to_vec(&data).unwrap(), "Hero", "./hero.glb")
            .unwrap();
    for tag in [
        r#"<group name={"a\"b"}"#,
        r#"<group name={"n\"m"}"#,
        r#"<mesh name={"n\"m"}"#,
        r#"<skinnedMesh name={"$child1"}"#,
        r#"nodes["n\"m"].geometry"#,
        "nodes.$child1.geometry",
        "$child1: THREE.SkinnedMesh",
    ] {
        assert!(tsx.contains(tag), "missing {tag}");
    }
}

#[test]
fn component_does_not_shadow_imports() {
    assert_eq!(sanitize_component_name("hero rig"), "HeroRig");
    for name in [
        "React",
        "THREE",
        "GLTF",
        "ThreeElements",
        "Three2AssetViewRim",
    ] {
        assert_ne!(sanitize_component_name(name), name);
    }
}

fn image_input(extension: Value, fallback_buffer: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(16, 2, |x, _| image::Rgba([(x % 2 * 255) as u8; 4]));
    let mut bin = t2a_export::pixel_ops::encode_optimized_png_bytes(&image).unwrap();
    let png_len = bin.len();
    bin.resize(png_len.next_multiple_of(4) + 32, 0);
    let fallback = bin.len();
    bin.extend_from_slice(b"DATApack");
    glb(
        json!({
            "asset":{"version":"2.0"}, "buffers":[{"byteLength":bin.len()}, {"byteLength":4096}],
            "textures":[{"source":0}], "materials":[{"extensions":extension}],
            "images":[{"bufferView":0,"mimeType":"image/png"}],
            "bufferViews":[{"buffer":0,"byteLength":png_len},
                {"buffer":fallback_buffer,"byteOffset":if fallback_buffer==0 {fallback} else {1024},"byteLength":4,
                 "extensions":{"EXT_meshopt_compression":{"buffer":0,"byteOffset":fallback+4,"byteLength":4,"count":1,"mode":"ATTRIBUTES","byteStride":4}}}]
        }),
        Some(bin),
    )
}

#[test]
fn color_extensions_use_linear_light_and_linear_alpha() {
    for (family, slot, expected) in [
        ("KHR_materials_specular", "specularTexture", 128),
        ("KHR_materials_specular", "specularColorTexture", 188),
        ("KHR_materials_sheen", "sheenColorTexture", 188),
    ] {
        let bytes = image_input(json!({(family):{(slot):{"index":0}}}), 1);
        let (optimized, _) = t2a_export::optimize_glb_images_bytes(&bytes, 1).unwrap();
        let out = Glb::from_slice(&optimized).unwrap();
        let pixel = image::load_from_memory(out.bin.as_deref().unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(
            pixel.get_pixel(0, 0).0,
            [expected, expected, expected, 128],
            "{slot}"
        );
    }
}

#[test]
fn meshopt_retains_embedded_fallback_and_placeholder() {
    for buffer in [1, 0] {
        let bytes = image_input(json!({}), buffer);
        let (optimized, report) = t2a_export::optimize_glb_images_bytes(&bytes, 1).unwrap();
        assert_eq!(report.images_downscaled, 1);
        let out = Glb::from_slice(&optimized).unwrap();
        let root: Value = serde_json::from_slice(&out.json).unwrap();
        let bin = out.bin.unwrap();
        let view = &root["bufferViews"][1];
        let packed = &view["extensions"]["EXT_meshopt_compression"];
        let offset = |v: &Value| v["byteOffset"].as_u64().unwrap() as usize;
        assert_eq!(&bin[offset(packed)..offset(packed) + 4], b"pack");
        if buffer == 0 {
            assert_eq!(
                bin.get(offset(view)..offset(view) + 4),
                Some(b"DATA".as_slice())
            );
        } else {
            assert_eq!(offset(view), 1024);
        }
    }
}

#[test]
fn repeated_mesh_groups_are_emitted_in_index_order() {
    let mut nodes = vec![json!({"children":(1..=16).collect::<Vec<u32>>()})];
    nodes.extend(
        (0..16)
            .rev()
            .map(|n| json!({"mesh":n%8,"translation":[n,0,0]})),
    );
    let bytes = glb(
        json!({
            "asset":{"version":"2.0"}, "nodes":nodes,
            "meshes":vec![json!({"primitives":[{"attributes":{}}]});8],
            "accessors":[], "bufferViews":[], "buffers":[{"byteLength":4}]
        }),
        Some(vec![0; 4]),
    );
    let convert =
        || t2a_export::apply_ext_mesh_gpu_instancing(&bytes, &Default::default()).unwrap();
    let (result, report) = convert();
    assert_eq!(report.instanced_groups, 8);
    let root: Value = serde_json::from_slice(&Glb::from_slice(&result).unwrap().json).unwrap();
    for i in 0..8 {
        assert_eq!(root["accessors"][i * 3]["name"], format!("INST_T_{i}"));
    }
    assert_eq!(result, convert().0);
}

#[test]
fn native_texture_stems_are_unique_on_case_insensitive_filesystems() {
    let names = t2a_export::allocate_unique_material_names([
        "Paint", "Paint", "paint", "PAINT_2", "glass!", "GLASS", "Blue",
    ]);
    assert_eq!(
        names,
        [
            "Paint",
            "Paint_2",
            "paint_3",
            "PAINT_2_2",
            "glass",
            "GLASS_2",
            "Blue"
        ]
    );
}
