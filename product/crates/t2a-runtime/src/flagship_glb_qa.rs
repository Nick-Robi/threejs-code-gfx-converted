use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::{fs, path::{Path, PathBuf}, time::Instant};
use serde_json::Value;
use t2a_geom::nedo_solver::{BodyCollider, NedoClothSolver};
use t2a_gpu::load_glb_bytes;
use t2a_ir::{flagship::FlagshipSpec, sha256_hex};
use t2a_qa::turnaround::AnatomicalLandmark;
use t2a_types::{BundleFileEntry, ExportBundleManifest, NedoClothSpec, NedoFabricPreset, T2aError, T2aResult};
use crate::flagship_pipeline::{parse_cloth_preset, NedoDrapeOutcome};

const FLAGSHIP_TOP_FILES: &[&str] = &["recipe.json", "reproduce.ps1", "reproduce.sh", "qa-contact-sheet.png", "parity-report.json", "flagship_report.json", "spec.json", "concept.js", "model.js"];
const FLAGSHIP_DIRS: &[&str] = &["canonical", "textures", "presets", "vrm", "physics", "physics-packs"];
const MAT4_ID: [f32; 16] = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

#[derive(Debug, Clone)]
pub struct GlbMeshInstance {
    pub node_name: String, pub mesh_name: String, pub part_ancestors: Vec<String>,
    pub positions: Vec<[f32; 3]>, pub uvs: Vec<[f32; 2]>, pub indices: Vec<u32>,
}
#[derive(Debug, Clone)]
pub struct ExtractedGlbGarment {
    pub mesh_name: String, pub positions: Vec<[f32; 3]>, pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>, pub pins: Vec<u32>, pub seams: Vec<[u32; 2]>,
    pub pleat_edges: Vec<[u32; 2]>, pub colliders: Vec<BodyCollider>,
}
#[derive(Debug, Clone)]
pub struct GlbTurnaroundDiagnostics {
    pub triangle_count: u32, pub bone_count: usize, pub degenerate_faces: u32, pub non_manifold_edges: u32,
    pub height_cm: f64, pub head_ratio: f64, pub landmarks: Vec<AnatomicalLandmark>,
    pub body_min_y: f32, pub body_max_y: f32, pub head_center_y: f32, pub head_height_m: f32,
}

fn le_u32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }
fn parse_glb_chunks(bytes: &[u8]) -> T2aResult<(Value, &[u8])> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" { return Err(T2aError::Validation("invalid GLB magic header".into())); }
    let (ver, total, jlen) = (le_u32(bytes, 4), le_u32(bytes, 8) as usize, le_u32(bytes, 12) as usize);
    if ver != 2 || total != bytes.len() { return Err(T2aError::Validation(format!("invalid GLB v{ver} length {total} vs {}", bytes.len()))); }
    if &bytes[16..20] != b"JSON" || 20 + jlen > bytes.len() { return Err(T2aError::Validation("invalid GLB JSON chunk".into())); }
    let (root, off) = (serde_json::from_slice(&bytes[20..20 + jlen])?, 20 + jlen);
    let bin = if off + 8 <= bytes.len() && &bytes[off + 4..off + 8] == b"BIN\0" { &bytes[off + 8..(off + 8 + le_u32(bytes, off) as usize).min(bytes.len())] } else { &[] };
    Ok((root, bin))
}
fn mul_mat4(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for c in 0..4 { for r in 0..4 { out[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum(); } }
    out
}
fn arr3(v: Option<&Value>, def: [f32; 3]) -> [f32; 3] {
    v.and_then(Value::as_array).filter(|a| a.len() == 3)
        .map(|a| [0, 1, 2].map(|i| a[i].as_f64().unwrap_or(f64::from(def[i])) as f32)).unwrap_or(def)
}
fn node_local_mat4(node: &Value) -> [f32; 16] {
    if let Some(arr) = node.get("matrix").and_then(Value::as_array).filter(|a| a.len() == 16) {
        let mut m = MAT4_ID;
        for (i, v) in arr.iter().enumerate() { m[i] = v.as_f64().unwrap_or(0.0) as f32; }
        return m;
    }
    let (t, s) = (arr3(node.get("translation"), [0., 0., 0.]), arr3(node.get("scale"), [1., 1., 1.]));
    let q = node.get("rotation").and_then(Value::as_array).filter(|a| a.len() == 4)
        .map(|a| [0, 1, 2, 3].map(|i| a[i].as_f64().unwrap_or(if i == 3 { 1. } else { 0. }) as f32)).unwrap_or([0., 0., 0., 1.]);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (xx, xy, xz, yy, yz, zz, wx, wy, wz) = (x * x2, x * y2, x * z2, y * y2, y * z2, z * z2, w * x2, w * y2, w * z2);
    [(1. - (yy + zz)) * s[0], (xy + wz) * s[0], (xz - wy) * s[0], 0., (xy - wz) * s[1], (1. - (xx + zz)) * s[1], (yz + wx) * s[1], 0., (xz + wy) * s[2], (yz - wx) * s[2], (1. - (xx + yy)) * s[2], 0., t[0], t[1], t[2], 1.]
}
fn xform_pt(m: &[f32; 16], p: [f32; 3]) -> [f32; 3] {
    [m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12], m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13], m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14]]
}
fn mat4_det3(m: &[f32; 16]) -> f32 {
    m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2]) + m[8] * (m[1] * m[6] - m[5] * m[2])
}
fn accessor_slice(root: &Value, idx: usize) -> Option<(usize, usize, usize, u64)> {
    let acc = root.get("accessors")?.as_array()?.get(idx)?;
    let bv = root.get("bufferViews")?.as_array()?.get(acc.get("bufferView")?.as_u64()? as usize)?;
    let off = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize + acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    Some((off, acc.get("count")?.as_u64()? as usize, bv.get("byteStride").and_then(Value::as_u64).unwrap_or(0) as usize, acc.get("componentType")?.as_u64()?))
}
fn read_f32_vec<const N: usize>(root: &Value, bin: &[u8], idx: usize) -> Vec<[f32; N]> {
    let Some((off, count, raw_stride, 5126)) = accessor_slice(root, idx) else { return Vec::new(); };
    let (stride, mut out) = (raw_stride.max(N * 4), Vec::with_capacity(count));
    for i in 0..count {
        let base = off + i * stride;
        if base + N * 4 > bin.len() { break; }
        let mut item = [0.0f32; N];
        for (c, slot) in item.iter_mut().enumerate() { *slot = f32::from_bits(le_u32(bin, base + c * 4)); }
        out.push(item);
    }
    out
}
fn read_indices(root: &Value, bin: &[u8], idx: usize) -> Vec<u32> {
    let Some((off, count, raw_stride, ctype)) = accessor_slice(root, idx) else { return Vec::new(); };
    let elem = match ctype { 5121 => 1, 5123 => 2, 5125 => 4, _ => return Vec::new() };
    let (stride, mut out) = (raw_stride.max(elem), Vec::with_capacity(count));
    for i in 0..count {
        let p = off + i * stride;
        if p + elem > bin.len() { break; }
        out.push(match ctype { 5121 => u32::from(bin[p]), 5123 => u32::from(u16::from_le_bytes([bin[p], bin[p + 1]])), 5125 => le_u32(bin, p), _ => 0 });
    }
    out
}
type GlbInstances = (Vec<GlbMeshInstance>, BTreeMap<String, [f32; 3]>);
fn extract_glb_instances(glb_bytes: &[u8]) -> T2aResult<GlbInstances> {
    let (root, bin) = parse_glb_chunks(glb_bytes)?;
    let nodes = root.get("nodes").and_then(Value::as_array).cloned().unwrap_or_default();
    let meshes = root.get("meshes").and_then(Value::as_array).cloned().unwrap_or_default();
    let scene_idx = root.get("scene").and_then(Value::as_u64).unwrap_or(0) as usize;
    let roots: Vec<usize> = root.get("scenes").and_then(Value::as_array).and_then(|s| s.get(scene_idx))
        .and_then(|sc| sc.get("nodes")).and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(|v| v.as_u64().map(|n| n as usize)).collect())
        .unwrap_or_else(|| {
            let kids: BTreeSet<usize> = nodes.iter().flat_map(|n| n.get("children").and_then(Value::as_array).into_iter().flatten().filter_map(|v| v.as_u64().map(|c| c as usize))).collect();
            (0..nodes.len()).filter(|i| !kids.contains(i)).collect()
        });
    let (mut instances, mut node_pos, mut visited) = (Vec::new(), BTreeMap::new(), BTreeSet::new());
    let mut stack: Vec<(usize, [f32; 16], Vec<String>)> = roots.into_iter().rev().map(|r| (r, MAT4_ID, Vec::new())).collect();
    while let Some((ni, parent_m, mut parts)) = stack.pop() {
        if !visited.insert(ni) || ni >= nodes.len() { continue; }
        let node = &nodes[ni];
        let world = mul_mat4(&parent_m, &node_local_mat4(node));
        let nname = node.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        if !nname.is_empty() {
            node_pos.insert(nname.clone(), [world[12], world[13], world[14]]);
            if nname.starts_with("T2A_Part_") { parts.push(nname.clone()); }
        }
        if let Some(mi) = node.get("mesh").and_then(Value::as_u64).map(|v| v as usize).filter(|&m| m < meshes.len()) {
            let mesh = &meshes[mi];
            let (mname, flip) = (mesh.get("name").and_then(Value::as_str).unwrap_or(&nname).to_string(), mat4_det3(&world) < 0.0);
            for prim in mesh.get("primitives").and_then(Value::as_array).into_iter().flatten() {
                if prim.get("mode").and_then(Value::as_u64).unwrap_or(4) != 4 { continue; }
                let Some(pos_acc) = prim.pointer("/attributes/POSITION").and_then(Value::as_u64).map(|v| v as usize) else { continue; };
                let raw_pos = read_f32_vec::<3>(&root, bin, pos_acc);
                if raw_pos.is_empty() { continue; }
                let positions: Vec<[f32; 3]> = raw_pos.into_iter().map(|p| xform_pt(&world, p)).collect();
                let mut indices = prim.get("indices").and_then(Value::as_u64).map(|v| read_indices(&root, bin, v as usize)).unwrap_or_else(|| (0..positions.len() as u32).collect());
                if flip { for t in indices.as_chunks_mut::<3>().0 { t.swap(1, 2); } }
                let uvs = prim.pointer("/attributes/TEXCOORD_0").and_then(Value::as_u64).map(|v| read_f32_vec::<2>(&root, bin, v as usize)).unwrap_or_default();
                instances.push(GlbMeshInstance { node_name: nname.clone(), mesh_name: mname.clone(), part_ancestors: parts.clone(), positions, uvs, indices });
            }
        }
        if let Some(kids) = node.get("children").and_then(Value::as_array) {
            for kid in kids.iter().rev().filter_map(|v| v.as_u64().map(|c| c as usize)) { stack.push((kid, world, parts.clone())); }
        }
    }
    Ok((instances, node_pos))
}
fn topology_stats_for_instances(instances: &[GlbMeshInstance]) -> (u32, u32) {
    let (mut deg, mut non_manifold) = (0u32, 0u32);
    for inst in instances {
        let mut qmap: HashMap<(i64, i64, i64), u32> = HashMap::with_capacity(inst.positions.len());
        let wids: Vec<u32> = inst.positions.iter().map(|p| {
            let k = ((f64::from(p[0]) * 1e5).round() as i64, (f64::from(p[1]) * 1e5).round() as i64, (f64::from(p[2]) * 1e5).round() as i64);
            let next = qmap.len() as u32;
            *qmap.entry(k).or_insert(next)
        }).collect();
        let mut edges: HashMap<(u32, u32), u32> = HashMap::with_capacity(inst.indices.len());
        for tri in inst.indices.as_chunks::<3>().0 {
            let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if ia >= inst.positions.len() || ib >= inst.positions.len() || ic >= inst.positions.len() { deg += 1; continue; }
            let (p0, p1, p2) = (inst.positions[ia], inst.positions[ib], inst.positions[ic]);
            let (e1, e2) = ([p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]], [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]]);
            let cx = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
            let area = 0.5 * (cx[0] * cx[0] + cx[1] * cx[1] + cx[2] * cx[2]).sqrt();
            if !area.is_finite() || area <= 1e-10 { deg += 1; continue; }
            let (wa, wb, wc) = (wids[ia], wids[ib], wids[ic]);
            if wa == wb || wb == wc || wc == wa { continue; }
            for (u, v) in [(wa, wb), (wb, wc), (wc, wa)] { *edges.entry((u.min(v), u.max(v))).or_insert(0) += 1; }
        }
        non_manifold += edges.values().filter(|&&c| c > 2).count() as u32;
    }
    (deg, non_manifold)
}
pub fn compute_glb_topology_stats(glb_bytes: &[u8]) -> T2aResult<(u32, u32)> {
    Ok(topology_stats_for_instances(&extract_glb_instances(glb_bytes)?.0))
}
fn seg_dist(p: [f32; 3], a: [f32; 3], b: [f32; 3]) -> f32 {
    let (ab, ap) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [p[0] - a[0], p[1] - a[1], p[2] - a[2]]);
    let t = ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / (ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2]).max(1e-12)).clamp(0.0, 1.0);
    let (dx, dy, dz) = (ap[0] - ab[0] * t, ap[1] - ab[1] * t, ap[2] - ab[2] * t);
    (dx * dx + dy * dy + dz * dz).sqrt()
}
fn min_mesh_dist(positions: &[[f32; 3]], indices: &[u32], a: [f32; 3], b: [f32; 3]) -> f32 {
    let mut d = positions.iter().fold(f32::INFINITY, |m, &p| m.min(seg_dist(p, a, b)));
    for tri in indices.as_chunks::<3>().0 {
        let (p0, p1, p2) = (positions[tri[0] as usize], positions[tri[1] as usize], positions[tri[2] as usize]);
        let mid = |u: [f32; 3], v: [f32; 3]| [(u[0] + v[0]) * 0.5, (u[1] + v[1]) * 0.5, (u[2] + v[2]) * 0.5];
        let cen = [(p0[0] + p1[0] + p2[0]) / 3.0, (p0[1] + p1[1] + p2[1]) / 3.0, (p0[2] + p1[2] + p2[2]) / 3.0];
        for s in [mid(p0, p1), mid(p1, p2), mid(p2, p0), cen] { d = d.min(seg_dist(s, a, b)); }
    }
    d
}
fn detect_coincident_seams(positions: &[[f32; 3]]) -> Vec<[u32; 2]> {
    let (inv_cell, eps_sq, mut seams) = (1.0 / 4e-4_f32, 1e-8_f32, Vec::new());
    let mut buckets: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::with_capacity(positions.len());
    for (i, p) in positions.iter().enumerate() {
        let (cx, cy, cz) = ((p[0] * inv_cell).floor() as i64, (p[1] * inv_cell).floor() as i64, (p[2] * inv_cell).floor() as i64);
        let mut matched = None;
        'scan: for dx in -1..=1 { for dy in -1..=1 { for dz in -1..=1 {
            if let Some(list) = buckets.get(&(cx + dx, cy + dy, cz + dz)) {
                for &o in list {
                    let q = positions[o as usize];
                    if (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2) <= eps_sq { matched = Some(o); break 'scan; }
                }
            }
        }}}
        if let Some(o) = matched { seams.push([o, i as u32]); }
        buckets.entry((cx, cy, cz)).or_default().push(i as u32);
    }
    seams
}
fn match_garment_instances<'a>(instances: &'a [GlbMeshInstance], spec: &FlagshipSpec) -> (String, Vec<&'a GlbMeshInstance>) {
    let under = |i: &GlbMeshInstance, part: &str| i.part_ancestors.iter().any(|p| p == part);
    let has_key = |i: &GlbMeshInstance, key: &str| {
        let (n, m, k) = (i.node_name.to_ascii_lowercase(), i.mesh_name.to_ascii_lowercase(), key.to_ascii_lowercase());
        !k.is_empty() && k != "none" && (n == k || m == k || n.starts_with(&k) || m.starts_with(&k))
    };
    for (label, list) in [
        (&spec.wardrobe.bottom, instances.iter().filter(|i| under(i, "T2A_Part_Bottom") && has_key(i, &spec.wardrobe.bottom)).collect::<Vec<_>>()),
        (&spec.wardrobe.bottom, instances.iter().filter(|i| has_key(i, &spec.wardrobe.bottom)).collect::<Vec<_>>()),
        (&spec.wardrobe.outerwear, instances.iter().filter(|i| under(i, "T2A_Part_Outerwear") && has_key(i, &spec.wardrobe.outerwear)).collect::<Vec<_>>()),
        (&spec.wardrobe.outerwear, instances.iter().filter(|i| has_key(i, &spec.wardrobe.outerwear)).collect::<Vec<_>>()),
    ] {
        if !list.is_empty() { return (if list.len() == 1 { list[0].mesh_name.clone() } else { label.clone() }, list); }
    }
    instances.iter().filter(|i| (under(i, "T2A_Part_Bottom") || under(i, "T2A_Part_Outerwear")) && !matches!(i.mesh_name.as_str(), "Belt" | "Buckle" | "Enamel" | "Clasp" | "Snap"))
        .max_by_key(|i| i.positions.len()).map(|f| (f.mesh_name.clone(), vec![f])).unwrap_or_else(|| (spec.wardrobe.bottom.clone(), Vec::new()))
}
pub fn extract_glb_garment(glb_bytes: &[u8], spec: &FlagshipSpec) -> T2aResult<ExtractedGlbGarment> {
    let ((instances, node_pos), scene) = (extract_glb_instances(glb_bytes)?, load_glb_bytes(glb_bytes)?);
    let (mesh_name, matched) = match_garment_instances(&instances, spec);
    if matched.is_empty() { return Err(T2aError::Geometry(format!("no exported garment mesh found in GLB for '{}'", spec.wardrobe.bottom))); }
    let (mut positions, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for inst in matched {
        let base = positions.len() as u32;
        positions.extend_from_slice(&inst.positions);
        if inst.uvs.len() == inst.positions.len() { uvs.extend_from_slice(&inst.uvs); } else { uvs.resize(positions.len(), [0.0, 0.0]); }
        indices.extend(inst.indices.iter().map(|&idx| base + idx));
    }
    let (min_y, max_y) = positions.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p[1]), hi.max(p[1])));
    let pin_cutoff = max_y - 0.08 * (max_y - min_y).max(1e-4);
    let mut pins: Vec<u32> = (0..positions.len() as u32).filter(|&i| positions[i as usize][1] >= pin_cutoff).collect();
    if pins.is_empty() { pins.push(0); }
    let bone = |names: &[&str], def: [f32; 3]| names.iter().find_map(|n| scene.bone_world_positions.get(*n).or_else(|| node_pos.get(*n)).copied()).unwrap_or(def);
    let (s, hip, chest) = ((spec.height / 1.68).clamp(0.8, 1.35), spec.proportions.hip, spec.proportions.chest);
    let (hips, spine, chest_b) = (bone(&["Hips", "hips"], [0., 0.955 * s, -0.005 * s]), bone(&["Spine", "spine"], [0., 1.080 * s, 0.005 * s]), bone(&["Chest", "chest"], [0., 1.200 * s, -0.008 * s]));
    let (l_hip, r_hip) = (bone(&["LeftUpperLeg", "leftUpperLeg"], [0.091 * s * hip, 0.930 * s, 0.]), bone(&["RightUpperLeg", "rightUpperLeg"], [-0.091 * s * hip, 0.930 * s, 0.]));
    let (l_knee, r_knee) = (bone(&["LeftLowerLeg", "leftLowerLeg"], [0.083 * s * hip, 0.567 * s, 0.014 * s]), bone(&["RightLowerLeg", "rightLowerLeg"], [-0.083 * s * hip, 0.567 * s, 0.014 * s]));
    let (l_foot, r_foot) = (bone(&["LeftFoot", "leftFoot"], [0.081 * s * hip, 0.123 * s, -0.008 * s]), bone(&["RightFoot", "rightFoot"], [-0.081 * s * hip, 0.123 * s, -0.008 * s]));
    let lerp3 = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let mut specs = vec![("Col_Hips", hips, lerp3(hips, spine, 0.45), 0.115 * s * hip), ("Col_LeftThigh", l_hip, l_knee, 0.072 * s * hip), ("Col_RightThigh", r_hip, r_knee, 0.072 * s * hip)];
    if min_y < l_knee[1] + 0.05 { specs.extend([("Col_LeftShin", l_knee, l_foot, 0.046 * s), ("Col_RightShin", r_knee, r_foot, 0.046 * s)]); }
    if max_y > spine[1] + 0.05 { specs.push(("Col_Chest", spine, chest_b, 0.110 * s * chest)); }
    let mut colliders = Vec::new();
    for (name, a, b, nominal) in specs {
        let (mut pa, mut pb) = (a, b);
        let mut rad = nominal.min(min_mesh_dist(&positions, &indices, pa, pb) - 0.010);
        if name == "Col_Hips" && rad < 0.018 { (pa, pb) = (lerp3(hips, spine, 0.35), lerp3(hips, spine, 0.85)); rad = nominal.min(min_mesh_dist(&positions, &indices, pa, pb) - 0.010); }
        if rad >= 0.015 { colliders.push(BodyCollider::capsule(name, pa, pb, rad)); }
    }
    let pleat_edges = if parse_cloth_preset(&spec.physics.cloth_preset) == NedoFabricPreset::Pleated {
        indices.as_chunks::<3>().0.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
            .filter(|&(u, v)| { let (p, q) = (positions[u as usize], positions[v as usize]); let dy = (q[1] - p[1]).abs(); dy > 2.0 * (q[0] - p[0]).hypot(q[2] - p[2]) && dy > 0.005 })
            .map(|(u, v)| [u, v]).collect()
    } else { Vec::new() };
    Ok(ExtractedGlbGarment { mesh_name, seams: detect_coincident_seams(&positions), positions, uvs, indices, pins, pleat_edges, colliders })
}
pub fn simulate_nedo_on_garment(garment: &ExtractedGlbGarment, spec: &FlagshipSpec, steps: u32, wind_override: Option<[f32; 3]>) -> T2aResult<NedoDrapeOutcome> {
    let (started, fabric) = (Instant::now(), parse_cloth_preset(&spec.physics.cloth_preset));
    let cloth = NedoClothSpec { mesh_name: garment.mesh_name.clone(), fabric, pins: garment.pins.clone(), seams: garment.seams.clone(), pleat_edges: garment.pleat_edges.clone(), layer_order: 2, clearance_m: 0.004, iterations: 8 };
    let (sim_steps, wind) = (steps.clamp(1, 240), wind_override.unwrap_or(spec.physics.wind));
    let mut solver = NedoClothSolver::new(&garment.positions, &garment.indices, &cloth, 1e-4);
    let m = solver.settle_drape(sim_steps, 1.0 / 60.0, [0.0, -9.81, 0.0], wind, &garment.colliders);
    if !m.all_finite || m.penetrating_vertices > 0 { return Err(T2aError::Geometry(format!("NeDO drape failed: finite={} penetrations={}", m.all_finite, m.penetrating_vertices))); }
    let payload = solver.to_webgpu_payload(&garment.colliders);
    Ok(NedoDrapeOutcome { fabric, steps: sim_steps, particle_count: payload.particle_count, welded_seams: payload.welded_seams.len(), penetrations: m.penetrating_vertices, max_penetration_m: m.max_penetration_m, mean_stretch_error: m.mean_stretch_error, max_velocity: m.max_velocity, all_finite: m.all_finite, duration_ms: started.elapsed().as_secs_f64() * 1000.0, report_path: None, payload_path: None, payload })
}
pub fn extract_glb_diagnostics(glb_bytes: &[u8], spec: &FlagshipSpec) -> T2aResult<GlbTurnaroundDiagnostics> {
    let ((instances, node_pos), scene) = (extract_glb_instances(glb_bytes)?, load_glb_bytes(glb_bytes)?);
    let (degenerate_faces, non_manifold_edges) = topology_stats_for_instances(&instances);
    let (triangle_count, bone_count) = (instances.iter().map(|i| (i.indices.len() / 3) as u32).sum(), scene.skin_joint_count);
    let (mut body_min_y, mut body_max_y, mut face_min_y) = (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY);
    for inst in &instances {
        if !inst.part_ancestors.iter().any(|p| p == "T2A_Part_Headwear" || p == "T2A_Part_Accessory") { for p in &inst.positions { body_min_y = body_min_y.min(p[1]); body_max_y = body_max_y.max(p[1]); } }
        if inst.mesh_name == "FaceSculpt" || inst.node_name == "FaceSculpt" { for p in &inst.positions { face_min_y = face_min_y.min(p[1]); } }
    }
    if !body_min_y.is_finite() || !body_max_y.is_finite() || body_max_y <= body_min_y { (body_min_y, body_max_y) = (scene.bounds.min[1], scene.bounds.max[1]); }
    let height_m = (body_max_y - body_min_y).max(0.05);
    let bone_y = |names: &[&str]| -> Option<f32> {
        let ys: Vec<f32> = names.iter().filter_map(|n| scene.bone_world_positions.get(*n).or_else(|| node_pos.get(*n)).map(|p| p[1])).collect();
        (!ys.is_empty()).then(|| ys.iter().sum::<f32>() / ys.len() as f32)
    };
    let frac = |y: f32| f64::from(((y - body_min_y) / height_m).clamp(0.0, 1.0));
    let (head_y, neck_y, eye_y) = (bone_y(&["Head", "head"]), bone_y(&["Neck", "neck"]), bone_y(&["LeftEye", "RightEye", "leftEye", "rightEye"]));
    let chin_y = if face_min_y.is_finite() { face_min_y } else if let (Some(h), Some(n)) = (head_y, neck_y) { n + (h - n) * 0.45 } else { body_max_y - height_m / spec.head_ratio.clamp(4.0, 9.0) };
    let head_height_m = (body_max_y - chin_y).max(height_m / spec.head_ratio.clamp(4.0, 9.0));
    let head_ratio = if spec.category == "character" && body_max_y > chin_y + 0.05 { f64::from(height_m / (body_max_y - chin_y)).clamp(4.0, 9.5) } else { f64::from(spec.head_ratio) };
    let landmarks = if bone_count > 0 {
        let chin_f = frac(chin_y);
        [
            ("Crown", 1.0), ("Eyeline", eye_y.map(frac).unwrap_or(chin_f + (1.0 - chin_f) * 0.38)), ("Chin", chin_f),
            ("Shoulder", bone_y(&["LeftUpperArm", "RightUpperArm", "leftUpperArm", "rightUpperArm"]).map(frac).unwrap_or(chin_f * 138.8 / 142.3)),
            ("Waist", bone_y(&["Spine", "spine"]).map(frac).unwrap_or(chin_f * 110.8 / 142.3)),
            ("Hips", bone_y(&["Hips", "hips"]).map(frac).unwrap_or(chin_f * 95.5 / 142.3)),
            ("Knee", bone_y(&["LeftLowerLeg", "RightLowerLeg", "leftLowerLeg", "rightLowerLeg"]).map(frac).unwrap_or(chin_f * 56.7 / 142.3)),
            ("Ankle", bone_y(&["LeftFoot", "RightFoot", "leftFoot", "rightFoot"]).map(frac).unwrap_or(chin_f * 12.3 / 142.3)), ("Sole", 0.0),
        ].into_iter().map(|(l, f)| AnatomicalLandmark { label: l.into(), height_fraction: f }).collect()
    } else { Vec::new() };
    Ok(GlbTurnaroundDiagnostics { triangle_count, bone_count, degenerate_faces, non_manifold_edges, height_cm: f64::from(height_m) * 100.0, head_ratio, landmarks, body_min_y, body_max_y, head_center_y: (body_max_y + chin_y) * 0.5, head_height_m })
}
fn collect_recursive(dir: &Path, prefix: &str, out: &mut BTreeMap<String, PathBuf>) -> T2aResult<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let ft = entry.file_type()?;
        if ft.is_symlink() { continue; }
        let rel = format!("{prefix}/{}", entry.file_name().to_string_lossy());
        if ft.is_dir() { collect_recursive(&entry.path(), &rel, out)?; } else if ft.is_file() { out.insert(rel, entry.path()); }
    }
    Ok(())
}
fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes { crc ^= u32::from(b); for _ in 0..8 { crc = if (crc & 1) != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 }; } }
    !crc
}
fn write_deterministic_stored_zip(entries: &[(String, Vec<u8>)], zip_path: &Path) -> T2aResult<()> {
    // WHY(spec): IEEE 802.3 CRC32 stored ZIP headers with fixed DOS date keep bundle archives deterministic.
    let (mut buf, mut central) = (Vec::new(), Vec::new());
    for (rel, data) in entries {
        let (off, crc, size, name) = (buf.len() as u32, crc32_ieee(data), data.len() as u32, rel.as_bytes());
        buf.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        for w in [20u16, 0x0800, 0, 0, 0x5A21] { buf.extend_from_slice(&w.to_le_bytes()); }
        for d in [crc, size, size] { buf.extend_from_slice(&d.to_le_bytes()); }
        for w in [name.len() as u16, 0] { buf.extend_from_slice(&w.to_le_bytes()); }
        buf.extend_from_slice(name); buf.extend_from_slice(data);
        let ext_attr = (if rel.ends_with(".sh") { 0o100755u32 } else { 0o100644u32 }) << 16;
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        for w in [(3u16 << 8) | 20, 20, 0x0800, 0, 0, 0x5A21] { central.extend_from_slice(&w.to_le_bytes()); }
        for d in [crc, size, size] { central.extend_from_slice(&d.to_le_bytes()); }
        for w in [name.len() as u16, 0, 0, 0, 0] { central.extend_from_slice(&w.to_le_bytes()); }
        for d in [ext_attr, off] { central.extend_from_slice(&d.to_le_bytes()); }
        central.extend_from_slice(name);
    }
    let (cd_off, cd_size, count) = (buf.len() as u32, central.len() as u32, entries.len() as u16);
    buf.extend_from_slice(&central); buf.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    for w in [0u16, 0, count, count] { buf.extend_from_slice(&w.to_le_bytes()); }
    for d in [cd_size, cd_off] { buf.extend_from_slice(&d.to_le_bytes()); }
    buf.extend_from_slice(&0u16.to_le_bytes());
    fs::write(zip_path, &buf)?;
    Ok(())
}
pub fn update_flagship_manifest_and_zip(out_dir: &Path, base: &ExportBundleManifest) -> T2aResult<ExportBundleManifest> {
    let mut paths = BTreeMap::new();
    for entry in &base.files { let p = out_dir.join(&entry.relative_path); if p.is_file() { paths.insert(entry.relative_path.clone(), p); } }
    for &name in FLAGSHIP_TOP_FILES { let p = out_dir.join(name); if p.is_file() { paths.insert(name.into(), p); } }
    for &dir in FLAGSHIP_DIRS { let d = out_dir.join(dir); if d.is_dir() { collect_recursive(&d, dir, &mut paths)?; } }
    let sheet = out_dir.join("turnaround").join("turnaround_sheet.png");
    if sheet.is_file() { paths.insert("turnaround/turnaround_sheet.png".into(), sheet); }
    let (mut files, mut zip_entries) = (Vec::with_capacity(paths.len()), Vec::with_capacity(paths.len() + 1));
    for (rel, full) in paths {
        let bytes = fs::read(&full)?;
        files.push(BundleFileEntry { relative_path: rel.clone(), byte_length: bytes.len() as u64, sha256: sha256_hex(&bytes) });
        zip_entries.push((rel, bytes));
    }
    let mut manifest = base.clone();
    manifest.files = files;
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    fs::write(out_dir.join("manifest.json"), &manifest_bytes)?;
    zip_entries.push(("manifest.json".into(), manifest_bytes));
    zip_entries.sort_by(|a, b| a.0.cmp(&b.0));
    write_deterministic_stored_zip(&zip_entries, &out_dir.join("asset-bundle.zip"))?;
    Ok(manifest)
}
