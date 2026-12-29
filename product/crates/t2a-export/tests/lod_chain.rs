use std::borrow::Cow;
use std::f32::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};

use gltf::binary::{Glb, Header};
use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{json, Value};
use t2a_export::{
    audit_lod_glb, build_lod_level, generate_lod_chain, qualifies_for_lods, run_gltfpack_lod, GltfpackOptions,
    LodChainReport, LodChainRequest, LodDefectKind, LodLevelSpec, LOD_LEVEL_SPECS, LOD_MIN_SOURCE_TRIANGLES,
};
use t2a_types::T2aResult;

struct MeshSpec {
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

fn push_view(root: &mut Value, bin: &mut Vec<u8>, bytes: &[u8]) -> usize {
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let views = root["bufferViews"].as_array_mut().expect("bufferViews");
    views.push(json!({ "buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len() }));
    bin.extend_from_slice(bytes);
    views.len() - 1
}

fn push_accessor(root: &mut Value, bin: &mut Vec<u8>, bytes: &[u8], layout: (u32, &str, usize)) -> usize {
    let view = push_view(root, bin, bytes);
    let accessors = root["accessors"].as_array_mut().expect("accessors");
    accessors.push(json!({ "bufferView": view, "componentType": layout.0, "type": layout.1, "count": layout.2 }));
    accessors.len() - 1
}

fn pack_glb(root: &Value, bin: Vec<u8>) -> Vec<u8> {
    Glb {
        header: Header { magic: *b"glTF", version: 2, length: 0 },
        json: Cow::Owned(serde_json::to_vec(root).expect("glb json")),
        bin: Some(Cow::Owned(bin)),
    }
    .to_vec()
    .expect("pack glb")
}

fn build_glb(meshes: &[MeshSpec], material: Value, images: &[Vec<u8>]) -> Vec<u8> {
    let mut root = json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [] }],
        "nodes": [],
        "meshes": [],
        "materials": [material],
        "accessors": [],
        "bufferViews": [],
        "extensionsUsed": ["KHR_materials_transmission"],
    });
    let mut bin = Vec::new();
    for (idx, mesh) in meshes.iter().enumerate() {
        let flat = |rows: &[f32]| rows.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let pos_bytes = flat(mesh.positions.as_flattened());
        let pos = push_accessor(&mut root, &mut bin, &pos_bytes, (5126, "VEC3", mesh.positions.len()));
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in &mesh.positions {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(p[axis]);
                hi[axis] = hi[axis].max(p[axis]);
            }
        }
        root["accessors"][pos]["min"] = json!(lo);
        root["accessors"][pos]["max"] = json!(hi);
        let uv = push_accessor(&mut root, &mut bin, &flat(mesh.uvs.as_flattened()), (5126, "VEC2", mesh.uvs.len()));
        let index_bytes: Vec<u8> = mesh.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let indices = push_accessor(&mut root, &mut bin, &index_bytes, (5125, "SCALAR", mesh.indices.len()));
        let prim = json!({ "attributes": { "POSITION": pos, "TEXCOORD_0": uv }, "indices": indices, "material": 0 });
        let named = [
            ("meshes", json!({ "name": format!("mesh_{idx}"), "primitives": [prim] })),
            ("nodes", json!({ "name": format!("node_{idx}"), "mesh": idx })),
        ];
        for (key, entry) in named {
            root[key].as_array_mut().expect("glTF list").push(entry);
        }
        root["scenes"][0]["nodes"].as_array_mut().expect("scene nodes").push(json!(idx));
    }
    let image_views: Vec<usize> = images.iter().map(|png| push_view(&mut root, &mut bin, png)).collect();
    root["images"] = image_views.iter().map(|view| json!({ "bufferView": view, "mimeType": "image/png" })).collect();
    root["textures"] = (0..images.len()).map(|source| json!({ "source": source })).collect();
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    root["buffers"] = json!([{ "byteLength": bin.len() }]);
    pack_glb(&root, bin)
}

fn parse_glb(bytes: &[u8]) -> (Value, Vec<u8>) {
    let glb = Glb::from_slice(bytes).expect("parse glb");
    (serde_json::from_slice(&glb.json).expect("glb json"), glb.bin.expect("glb bin").into_owned())
}

fn view_bytes<'a>(root: &Value, bin: &'a [u8], view: &Value) -> &'a [u8] {
    let view = &root["bufferViews"][view.as_u64().expect("view index") as usize];
    let start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
    &bin[start..start + view["byteLength"].as_u64().expect("view length") as usize]
}

fn grid_plane(cells: usize, origin: [f32; 2], size: f32, z: f32) -> MeshSpec {
    let side = cells + 1;
    let at = |i: usize| i as f32 / cells as f32 * size;
    let positions: Vec<[f32; 3]> = (0..side * side).map(|v| [origin[0] + at(v % side), origin[1] + at(v / side), z]).collect();
    let uvs = positions.iter().map(|p| [p[0] * 0.4 + 0.05 + z * 200.0, p[1] * 0.9 + 0.05]).collect();
    let indices = (0..cells * cells)
        .flat_map(|c| {
            let a = (c / cells * side + c % cells) as u32;
            let (b, d) = (a + 1, a + side as u32);
            [a, b, d, b, d + 1, d]
        })
        .collect();
    MeshSpec { positions, uvs, indices }
}

fn uv_sphere(segments: usize, rings: usize) -> MeshSpec {
    let cols = segments + 1;
    let mut mesh = MeshSpec { positions: Vec::new(), uvs: Vec::new(), indices: Vec::new() };
    for ring in 0..=rings {
        let pole_shift = if ring == 0 || ring == rings { 0.5 } else { 0.0 };
        for col in 0..cols {
            let (u, v) = ((col as f32 + pole_shift) / segments as f32, ring as f32 / rings as f32);
            let (theta, phi) = (u * 2.0 * PI, v * PI);
            mesh.positions.push([phi.sin() * theta.cos(), phi.cos() + 1.0, phi.sin() * theta.sin()]);
            mesh.uvs.push([u.min(1.0) * 0.98 + 0.01, v * 0.98 + 0.01]);
        }
    }
    for ring in 0..rings {
        for col in 0..segments {
            let (a, b) = ((ring * cols + col) as u32, ((ring + 1) * cols + col) as u32);
            if ring > 0 {
                mesh.indices.extend([a, a + 1, b + 1]);
            }
            if ring + 1 < rings {
                mesh.indices.extend([a, b + 1, b]);
            }
        }
    }
    mesh
}

fn png(side: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut bytes = Vec::new();
    RgbaImage::from_fn(side, side, |x, y| Rgba(pixel(x, y)))
        .write_to(&mut std::io::Cursor::new(&mut bytes), ImageFormat::Png)
        .expect("encode png");
    bytes
}

fn pass_through(input: &[u8], _spec: &LodLevelSpec) -> T2aResult<Vec<u8>> {
    Ok(input.to_vec())
}

#[test]
fn lod_levels_embed_a_linear_light_texture_pyramid() {
    let ramp = |x: u32, y: u32| [(x / 8) as u8, (y / 8) as u8, ((x + y) / 16) as u8, 255];
    let checker = |x: u32, y: u32| if (x + y).is_multiple_of(2) { [0, 0, 0, 255] } else { [255, 255, 255, 255] };
    let images = vec![png(2048, checker), png(2048, ramp), png(2048, ramp), png(2048, ramp)];
    let material = json!({
        "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 }, "metallicRoughnessTexture": { "index": 2 } },
        "normalTexture": { "index": 1 },
        "emissiveTexture": { "index": 3 },
        "emissiveFactor": [1.0, 1.0, 1.0],
    });
    let source = build_glb(&[grid_plane(1, [0.0, 0.0], 1.0, 0.0)], material, &images);
    for (spec, expected) in LOD_LEVEL_SPECS.iter().zip([[1024u32, 1024, 512, 512], [512, 512, 256, 256]]) {
        let (bytes, _) = build_lod_level(&source, spec, &pass_through).expect("build LOD level");
        let (root, bin) = parse_glb(&bytes);
        let image_bytes = |img: usize| view_bytes(&root, &bin, &root["images"][img]["bufferView"]);
        let sides: Vec<u32> = (0..4)
            .map(|img| u32::from_be_bytes(image_bytes(img)[16..20].try_into().expect("IHDR width")))
            .collect();
        assert_eq!(sides, expected, "LOD{} base colour, normal, ORM, emissive sides", spec.level);
        let grey = image::load_from_memory(image_bytes(0)).expect("decode base colour").to_rgba8().get_pixel(3, 5)[0];
        assert!((186..=189).contains(&grey), "LOD{} base colour must average in linear light, got {grey}", spec.level);
        assert!(bytes.len() * 3 < source.len(), "LOD{} must be far smaller than its 2K source", spec.level);
    }
}

fn node_positions(root: &Value, bin: &[u8], node_name: &str) -> (usize, Vec<[f32; 3]>) {
    let node = root["nodes"].as_array().expect("nodes").iter().find(|n| n["name"] == node_name).expect("named node");
    let accessor = &root["meshes"][node["mesh"].as_u64().expect("mesh") as usize]["primitives"][0]["attributes"]["POSITION"];
    let accessor = &root["accessors"][accessor.as_u64().expect("accessor") as usize];
    let view = &root["bufferViews"][accessor["bufferView"].as_u64().expect("view") as usize];
    let start = view["byteOffset"].as_u64().unwrap_or(0) as usize + accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
    let stride = view["byteStride"].as_u64().unwrap_or(12) as usize;
    assert_eq!(stride, 12, "test reader expects tightly packed positions");
    let rows = (0..accessor["count"].as_u64().expect("count") as usize)
        .map(|row| {
            let at = |axis: usize| start + row * stride + axis * 4;
            [0, 1, 2].map(|axis| f32::from_le_bytes(bin[at(axis)..at(axis) + 4].try_into().expect("f32")))
        })
        .collect();
    (start + 8, rows)
}

fn sink_decal_into_base(input: &[u8], _spec: &LodLevelSpec) -> T2aResult<Vec<u8>> {
    let (root, mut bin) = parse_glb(input);
    if root["nodes"].as_array().expect("nodes").iter().any(|n| n["name"] == "t2a_lod_p1") {
        let (first_z, rows) = node_positions(&root, &bin, "t2a_lod_p1");
        for (row, pos) in rows.iter().enumerate() {
            bin[first_z + row * 12..first_z + row * 12 + 4].copy_from_slice(&(pos[2] - 0.002).to_le_bytes());
        }
    }
    Ok(pack_glb(&root, bin))
}

#[test]
fn lod_repair_restores_source_geometry_where_decimation_creates_z_fighting() {
    let layers = |decal_z: f32| {
        let meshes = [grid_plane(8, [0.0, 0.0], 1.0, 0.0), grid_plane(4, [0.25, 0.25], 0.5, decal_z)];
        build_glb(&meshes, json!({ "name": "layers" }), &[])
    };
    let z_fights = |glb: &[u8]| audit_lod_glb(glb).expect("audit").get(&LodDefectKind::ZFighting).copied().unwrap_or(0);
    assert_eq!(z_fights(&layers(0.0025)), 0, "a decal 2.5 mm above its base is a legitimate neighbour");
    assert!(z_fights(&layers(0.0005)) > 0, "a decal 0.5 mm above its base must be reported as z-fighting");

    let (bytes, report) =
        build_lod_level(&layers(0.0025), &LOD_LEVEL_SPECS[1], &sink_decal_into_base).expect("build LOD level");
    assert!(report.repaired_defects.get(&LodDefectKind::ZFighting).is_some_and(|&n| n > 0), "{report:?}");
    assert!(report.residual_defects.is_empty(), "{report:?}");
    assert_eq!(z_fights(&bytes), 0, "repaired LOD must not z-fight");
    let (root, bin) = parse_glb(&bytes);
    let (_, decal) = node_positions(&root, &bin, "node_1");
    assert!(decal.iter().all(|p| p[2] == 0.0025), "the fighting decal region must be restored from the source");
}

#[test]
fn lod_trigger_covers_assets_from_2500_triangles() {
    assert_eq!(LOD_MIN_SOURCE_TRIANGLES, 2_500);
    assert!(qualifies_for_lods(2_500) && qualifies_for_lods(9_999));
    assert!(!qualifies_for_lods(2_499));
}

fn frosted_glass() -> Value {
    json!({
        "name": "frosted_glass",
        "alphaMode": "BLEND",
        "doubleSided": true,
        "pbrMetallicRoughness": { "baseColorTexture": { "index": 0, "texCoord": 0 }, "roughnessFactor": 0.35 },
        "extensions": { "KHR_materials_transmission": { "transmissionFactor": 0.8 } },
        "extras": { "t2aSourceMaterial": "MeshPhysicalMaterial" },
    })
}

fn solid_alpha_sphere_glb(segments: usize, rings: usize) -> (Vec<u8>, usize) {
    let sphere = uv_sphere(segments, rings);
    let triangles = sphere.indices.len() / 3;
    assert!(
        qualifies_for_lods(triangles as u32) && triangles < 10_000,
        "fixture must sit in the newly covered 2.5k..10k band, got {triangles}"
    );
    let solid_alpha = png(4, |x, y| [(x * 60) as u8, (y * 60) as u8, 128, 255]);
    (build_glb(&[sphere], frosted_glass(), &[solid_alpha]), triangles)
}

fn stage_dir(tag: &str, source: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("t2a_lod_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    fs::write(dir.join("asset.glb"), source).expect("write source");
    dir
}

fn run_chain(dir: &Path) -> LodChainReport {
    let report = generate_lod_chain(&LodChainRequest {
        source_glb: &dir.join("asset.glb"),
        out_dir: &dir.join("lods"),
        gltfpack: &GltfpackOptions::default(),
    })
    .expect("generate LOD chain");
    let mut ceiling = report.levels[0].source_triangles;
    for level in &report.levels {
        assert!(level.written && level.triangles < ceiling, "each level must hold strictly fewer triangles: {report:?}");
        ceiling = level.triangles;
        let bytes = fs::read(dir.join("lods").join(&level.file_name)).expect("read LOD");
        assert!(audit_lod_glb(&bytes).expect("audit LOD").is_empty(), "LOD{} must be defect free", level.level);
    }
    report
}

#[test]
fn lod_chain_reduces_a_small_asset_and_keeps_material_fidelity() {
    let (source, full_triangles) = solid_alpha_sphere_glb(84, 48);
    let dir = stage_dir("chain", &source);
    let report = run_chain(&dir);
    assert!(report.warnings.is_empty(), "{report:?}");
    for (level, max_share) in report.levels.iter().zip([0.6f64, 0.35]) {
        assert!((level.triangles as f64) <= max_share * full_triangles as f64, "reduction must be meaningful: {level:?}");
        assert_eq!(level.max_error, LOD_LEVEL_SPECS[0].max_error, "a dense mesh needs no relaxed bound: {level:?}");
        let (root, _) = parse_glb(&fs::read(dir.join("lods").join(&level.file_name)).expect("read LOD"));
        assert_eq!(root["materials"][0], frosted_glass(), "LOD{} must keep the material untouched", level.level);
        assert_eq!(root["materials"][0]["alphaMode"], "BLEND");
        assert_eq!(root["extensionsUsed"], json!(["KHR_materials_transmission"]));
        let prim = &root["meshes"][0]["primitives"][0];
        assert!(prim["attributes"]["TEXCOORD_0"].is_u64() && prim["material"] == 0, "LOD{} must keep UV0", level.level);
        let index_count = &root["accessors"][prim["indices"].as_u64().expect("indices") as usize]["count"];
        assert_eq!(*index_count, json!(level.triangles * 3));
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn lod_chain_relaxes_the_error_bound_instead_of_dropping_a_level() {
    let (source, full_triangles) = solid_alpha_sphere_glb(48, 28);
    assert_eq!(full_triangles, 2_592);
    let dir = stage_dir("coarse", &source);
    let report = run_chain(&dir);
    assert_eq!(report.levels.len(), LOD_LEVEL_SPECS.len(), "{report:?}");
    assert_eq!(report.levels[0].max_error, LOD_LEVEL_SPECS[0].max_error, "{report:?}");
    assert!(report.levels[1].max_error > LOD_LEVEL_SPECS[1].max_error, "{report:?}");
    assert!(report.warnings.iter().any(|w| w.starts_with("LOD2 error bound relaxed")), "{report:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn legacy_gltfpack_lod_keeps_blend_without_an_alpha_channel() {
    let clear_glass = json!({ "name": "clear_glass", "alphaMode": "BLEND", "doubleSided": true });
    let dir = stage_dir("legacy", &build_glb(&[uv_sphere(84, 48)], clear_glass, &[]));
    let out = dir.join("legacy_lod.glb");
    run_gltfpack_lod(&dir.join("asset.glb"), &out, 0.5, 0.004, &GltfpackOptions::default()).expect("legacy LOD");
    let (root, _) = parse_glb(&fs::read(&out).expect("read legacy LOD"));
    assert_eq!(root["materials"][0]["alphaMode"], "BLEND", "{}", root["materials"]);
    let _ = fs::remove_dir_all(&dir);
}
