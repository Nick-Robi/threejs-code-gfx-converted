use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::{fs, path::Path, time::Instant};
use serde_json::Value;
use t2a_geom::nedo_solver::{BodyCollider, NedoClothSolver, ObstacleSurface, weld_seams};
use t2a_gpu::{load_glb_bytes, LoadedGlbScene};
use t2a_ir::{flagship::FlagshipSpec, sha256_hex};
use t2a_qa::turnaround::AnatomicalLandmark;
use t2a_types::{BundleFileEntry, ExportBundleManifest, NedoClothSpec, NedoFabricPreset, T2aError, T2aResult};
use crate::flagship_pipeline::{parse_cloth_preset, NedoDrapeOutcome};
#[derive(Debug, Clone)]
pub struct GlbMeshInstance {
    pub node_name: String, pub mesh_name: String, pub part_ancestors: Vec<String>,
    pub positions: Vec<[f32; 3]>, pub uvs: Vec<[f32; 2]>, pub indices: Vec<u32>,
}
#[derive(Debug, Clone)]
pub struct ExtractedGlbGarment {
    pub mesh_name: String, pub positions: Vec<[f32; 3]>, pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>, pub pins: Vec<u32>, pub seams: Vec<[u32; 2]>,
    pub garment_meshes: Vec<String>, pub body: ObstacleSurface, pub layers: ObstacleSurface,
    pub pleat_edges: Vec<[u32; 2]>, pub colliders: Vec<BodyCollider>,
}
#[derive(Debug, Clone)]
pub struct MeasuredTurnaroundDiagnostics {
    pub skin_joint_count: usize,
    pub triangle_count: u32, pub bone_count: usize, pub degenerate_faces: u32, pub non_manifold_edges: u32,
    pub height_cm: f64, pub head_ratio: f64, pub landmarks: Vec<AnatomicalLandmark>,
    pub body_min_y: f32, pub body_max_y: f32, pub head_center_y: f32, pub head_height_m: f32,
}
pub type GlbTurnaroundDiagnostics = MeasuredTurnaroundDiagnostics;
fn le_u32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }
fn parse_glb_chunks(bytes: &[u8]) -> T2aResult<(Value, &[u8])> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" { return Err(T2aError::Validation("invalid GLB magic header".into())); }
    let (ver, total, jlen) = (le_u32(bytes, 4), le_u32(bytes, 8) as usize, le_u32(bytes, 12) as usize);
    if ver != 2 || total != bytes.len() { return Err(T2aError::Validation(format!("invalid GLB v{ver} length {total} vs {}", bytes.len()))); }
    if &bytes[16..20] != b"JSON" || 20 + jlen > bytes.len() { return Err(T2aError::Validation("invalid GLB JSON chunk".into())); }
    let (root, off) = (serde_json::from_slice(&bytes[20..20 + jlen])?, 20 + jlen);
    let bin = if bytes.get(off + 4..off + 8) == Some(b"BIN\0") {
        let start = off + 8;
        let end = start.checked_add(le_u32(bytes, off) as usize)
            .ok_or_else(|| T2aError::Validation("invalid GLB BIN length".into()))?;
        bytes.get(start..end).ok_or_else(|| T2aError::Validation("truncated GLB BIN chunk".into()))?
    } else { &[] };
    Ok((root, bin))
}

fn read_accessor(root: &Value, bin: &[u8], idx: usize, width: usize) -> Option<Vec<u32>> {
    let acc = root.get("accessors")?.get(idx)?;
    let view = root.get("bufferViews")?.get(usize::try_from(acc.get("bufferView")?.as_u64()?).ok()?)?;
    let buffer = root.get("buffers")?.get(0)?;
    if view["buffer"].as_u64()? != 0 || buffer.get("uri").is_some() || acc.get("sparse").is_some() {
        return None;
    }
    let size = match (width, acc["type"].as_str()?, acc["componentType"].as_u64()?) {
        (3, "VEC3", 5126) | (1, "SCALAR", 5125) => 4,
        (1, "SCALAR", 5123) => 2,
        (1, "SCALAR", 5121) => 1,
        _ => return None,
    };
    let number = |v: &Value| usize::try_from(v.as_u64()?).ok();
    let start = view.get("byteOffset").map_or(Some(0), number)?;
    let length = number(&view["byteLength"])?;
    let bytes = bin.get(..number(&buffer["byteLength"])?)?.get(start..start.checked_add(length)?)?;
    let offset = acc.get("byteOffset").map_or(Some(0), number)?;
    let stride = view.get("byteStride").map_or(Some(size * width), number)?;
    let count = number(&acc["count"])?;
    if stride < size * width || count == 0 { return None; }
    let last = offset.checked_add((count - 1).checked_mul(stride)?)?;
    bytes.get(last..last.checked_add(size * width)?)?;
    let mut data = Vec::new();
    for item in bytes.get(offset..)?.chunks(stride).take(count) {
        for part in item.get(..size * width)?.chunks_exact(size) {
            let mut word = [0; 4];
            word[..size].copy_from_slice(part);
            data.push(u32::from_le_bytes(word));
        }
    }
    Some(data)
}
fn scene_instances(scene: &LoadedGlbScene) -> Vec<GlbMeshInstance> {
    scene.primitives.iter().map(|p| GlbMeshInstance {
        node_name: String::new(), mesh_name: String::new(), part_ancestors: Vec::new(),
        positions: p.vertices.iter().map(|v| v.position).collect(), uvs: p.vertices.iter().map(|v| v.uv).collect(), indices: p.indices.clone(),
    }).collect()
}
fn extract_glb_instances(glb_bytes: &[u8], scene: &LoadedGlbScene) -> T2aResult<Vec<GlbMeshInstance>> {
    let (root, _) = parse_glb_chunks(glb_bytes)?;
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
    let mut instances = scene_instances(scene);
    let mut primitives = instances.iter_mut();
    let mut visited = BTreeSet::new();
    let mut stack: Vec<(usize, Vec<String>)> = roots.into_iter().rev().map(|r| (r, Vec::new())).collect();
    while let Some((ni, mut parts)) = stack.pop() {
        if !visited.insert(ni) || ni >= nodes.len() { continue; }
        let node = &nodes[ni];
        let nname = node.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        if nname.starts_with("T2A_Part_") { parts.push(nname.clone()); }
        if let Some(mesh) = node["mesh"].as_u64().and_then(|mi| meshes.get(mi as usize)) {
            for prim in mesh["primitives"].as_array().into_iter().flatten() {
                if prim["mode"].as_u64().unwrap_or(4) != 4 || prim["attributes"]["POSITION"].is_null() { continue; }
                let inst = primitives.next().ok_or_else(|| T2aError::Geometry("missing loaded GLB primitive".into()))?;
                inst.node_name.clone_from(&nname);
                inst.mesh_name = mesh["name"].as_str().unwrap_or(&nname).to_owned();
                inst.part_ancestors.clone_from(&parts);
            }
        }
        if let Some(kids) = node.get("children").and_then(Value::as_array) {
            for kid in kids.iter().rev().filter_map(|v| v.as_u64().map(|c| c as usize)) { stack.push((kid, parts.clone())); }
        }
    }
    if primitives.next().is_some() { return Err(T2aError::Geometry("unmapped GLB primitive".into())); }
    Ok(instances)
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
    let invalid = || T2aError::Geometry("missing or incomplete GLB triangle geometry".into());
    let instances = if let Ok(scene) = load_glb_bytes(glb_bytes) {
        scene_instances(&scene)
    } else {
        let (root, bin) = parse_glb_chunks(glb_bytes)?;
        let mut instances = Vec::new();
        for mesh in root["meshes"].as_array().ok_or_else(invalid)? {
            for prim in mesh["primitives"].as_array().ok_or_else(invalid)? {
                if prim["mode"].as_u64().unwrap_or(4) != 4 { continue; }
                let id = prim["attributes"]["POSITION"].as_u64().ok_or_else(invalid)?;
                let raw = read_accessor(&root, bin, id as usize, 3).ok_or_else(invalid)?;
                let positions: Vec<_> = raw.as_chunks::<3>().0.iter().map(|t| t.map(f32::from_bits)).collect();
                let indices = if let Some(i) = prim.get("indices") {
                    read_accessor(&root, bin, i.as_u64().ok_or_else(invalid)? as usize, 1).ok_or_else(invalid)?
                } else {
                    (0..positions.len() as u32).collect()
                };
                instances.push(GlbMeshInstance { positions, indices, node_name: String::new(), mesh_name: String::new(), uvs: vec![], part_ancestors: vec![] });
            }
        }
        instances
    };
    if instances.is_empty() || instances.iter().any(|i| i.positions.is_empty() || i.indices.is_empty()
        || !i.indices.len().is_multiple_of(3) || i.indices.iter().any(|&n| n as usize >= i.positions.len())) {
        return Err(invalid());
    }
    Ok(topology_stats_for_instances(&instances))
}
fn seg_dist(p: [f32; 3], a: [f32; 3], b: [f32; 3]) -> f32 {
    let (ab, ap) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [p[0] - a[0], p[1] - a[1], p[2] - a[2]]);
    let t = ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / (ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2]).max(1e-12)).clamp(0.0, 1.0);
    let (dx, dy, dz) = (ap[0] - ab[0] * t, ap[1] - ab[1] * t, ap[2] - ab[2] * t);
    (dx * dx + dy * dy + dz * dz).sqrt()
}
fn match_garment_instances<'a>(instances: &'a [GlbMeshInstance], spec: &FlagshipSpec) -> (String, Vec<&'a GlbMeshInstance>) {
    let under = |i: &GlbMeshInstance, part: &str| i.part_ancestors.iter().any(|p| p == part);
    for (label, part) in [(&spec.wardrobe.bottom,"T2A_Part_Bottom"),(&spec.wardrobe.outerwear,"T2A_Part_Outerwear")] {
        let key = label.to_ascii_lowercase();
        if key.is_empty() || key == "none" {continue;}
        for grouped in [true,false] {
            let list: Vec<_> = instances.iter().filter(|i| (!grouped || under(i,part)) &&
                [&i.node_name,&i.mesh_name].iter().any(|s| s.to_ascii_lowercase().starts_with(&key))).collect();
            if !list.is_empty() {return (if list.len() == 1 {list[0].mesh_name.clone()} else {label.clone()},list);}
        }
    }
    instances.iter().filter(|i| (under(i, "T2A_Part_Bottom") || under(i, "T2A_Part_Outerwear")) && !matches!(i.mesh_name.as_str(), "Belt" | "Buckle" | "Enamel" | "Clasp" | "Snap"))
        .max_by_key(|i| i.positions.len()).map(|f| (f.mesh_name.clone(), vec![f])).unwrap_or_else(|| (spec.wardrobe.bottom.clone(), Vec::new()))
}
pub fn extract_glb_garment(glb_bytes: &[u8], spec: &FlagshipSpec) -> T2aResult<ExtractedGlbGarment> {
    let scene = load_glb_bytes(glb_bytes)?;
    let instances = extract_glb_instances(glb_bytes, &scene)?;
    let (mesh_name, matched) = match_garment_instances(&instances, spec);
    if matched.is_empty() { return Err(T2aError::Geometry(format!("no exported garment mesh found in GLB for '{}'", spec.wardrobe.bottom))); }
    let (mut positions, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    let garment_meshes = matched.iter().map(|i| i.mesh_name.clone()).collect();
    let (mut layers,mut body) = (ObstacleSurface::default(),ObstacleSurface::default());
    let mut colliders = Vec::new();
    for (label,mesh,start,end) in [
        ("Hips","Torso","Hips","Spine"), ("Chest","Torso","Spine","Neck"),
        ("LeftThigh","LeftLeg","LeftUpperLeg","LeftLowerLeg"), ("RightThigh","RightLeg","RightUpperLeg","RightLowerLeg"),
        ("LeftShin","LeftLeg","LeftLowerLeg","LeftFoot"), ("RightShin","RightLeg","RightLowerLeg","RightFoot"),
        ("LeftFoot","LeftInstep","LeftFoot","LeftToes"), ("RightFoot","RightInstep","RightFoot","RightToes"),
    ] {
        let (Some(&a),Some(&b)) = (scene.bone_world_positions.get(start),scene.bone_world_positions.get(end)) else {continue};
        let r = instances.iter().filter(|i| i.mesh_name == mesh).flat_map(|i| &i.positions)
            .filter(|p| match (mesh,start) { ("Torso","Hips") => p[1] <= b[1], ("Torso",_) => p[1] >= a[1],
                _ if label.ends_with("Thigh") => p[1] >= b[1], _ if label.ends_with("Shin") => p[1] <= a[1], _ => true })
            .map(|&p| seg_dist(p,a,b)).fold(0.,f32::max);
        if r>0. { colliders.push(BodyCollider::capsule(format!("Col_{label}"),a,b,r+0.002)); }
    }
    body.capsules.clone_from(&colliders);
    for inst in instances.iter().filter(|i| !matched.iter().any(|j| std::ptr::eq(*i,*j))) {
        let is_body = inst.part_ancestors.iter().any(|a| a == "T2A_Part_Body") || ["Torso","Leg","Instep","Foot","Pelvis"].iter().any(|k| inst.mesh_name.ends_with(k));
        let surface = if is_body {&mut body} else {&mut layers};
        for t in inst.indices.as_chunks::<3>().0 { surface.push(t.map(|i| inst.positions[i as usize])); }
    }
    for inst in matched {
        let base = positions.len() as u32;
        positions.extend_from_slice(&inst.positions); uvs.extend_from_slice(&inst.uvs);
        indices.extend(inst.indices.iter().map(|&idx| base + idx));
    }
    let (min_y, max_y) = positions.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| (lo.min(p[1]), hi.max(p[1])));
    let span = max_y - min_y;
    let trousers = mesh_name == "slacks" || mesh_name == "cargo_pants";
    let pins = positions.iter().enumerate().filter(|(_,p)| p[1] >= max_y - 0.08*span ||
        (trousers && (p[1] <= min_y + 0.03*span || p[0].abs() < 0.012))).map(|(i,_)| i as u32).collect();
    let pleat_edges = if parse_cloth_preset(&spec.physics.cloth_preset) == NedoFabricPreset::Pleated {
        indices.as_chunks::<3>().0.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
            .filter(|&(u, v)| { let (p, q) = (positions[u as usize], positions[v as usize]); let dy = (q[1] - p[1]).abs(); dy > 2.0 * (q[0] - p[0]).hypot(q[2] - p[2]) && dy > 0.005 })
            .map(|(u, v)| [u, v]).collect()
    } else { Vec::new() };
    Ok(ExtractedGlbGarment { mesh_name, garment_meshes, body, layers,
        seams: weld_seams(&positions,&[],&[],1e-5).welded_seams, positions, uvs, indices, pins, pleat_edges, colliders })
}
pub fn simulate_nedo_on_garment(garment: &ExtractedGlbGarment, spec: &FlagshipSpec, steps: u32, wind_override: Option<[f32; 3]>) -> T2aResult<NedoDrapeOutcome> {
    let (started, fabric) = (Instant::now(), parse_cloth_preset(&spec.physics.cloth_preset));
    let cloth = NedoClothSpec { mesh_name: garment.mesh_name.clone(), fabric, pins: garment.pins.clone(), seams: garment.seams.clone(), pleat_edges: garment.pleat_edges.clone(), layer_order: 2, clearance_m: 0.004, iterations: 8 };
    let (sim_steps, wind) = (steps.clamp(1, 240), wind_override.unwrap_or(spec.physics.wind));
    let mut solver = NedoClothSolver::new(&garment.positions, &garment.indices, &cloth, 1e-5);
    solver.garment_meshes.clone_from(&garment.garment_meshes);
    solver.fit_surfaces(&garment.body,&garment.layers,8,true);
    let extra: Vec<_> = garment.colliders.iter().filter(|c| !garment.body.capsules.contains(c)).cloned().collect();
    let mut m = solver.measure_metrics(&extra);
    if m.penetrating_vertices > 0 {return Err(T2aError::Geometry(format!("NeDO initial collider penetrations: {}", m.penetrating_vertices)));}
    for block in (0..sim_steps).step_by(7) {
        if block > 0 { solver.fit_surfaces(&garment.body,&garment.layers,3,false); }
        let step = solver.settle_drape((sim_steps-block).min(7), 1.0 / 60.0, [0.0, -9.81, 0.0], wind, &extra);
        m.penetrating_vertices = m.penetrating_vertices.max(step.penetrating_vertices);
        m.max_penetration_m = m.max_penetration_m.max(step.max_penetration_m);
        m.max_velocity = m.max_velocity.max(step.max_velocity); m.all_finite &= step.all_finite;
    }
    solver.fit_surfaces(&garment.body,&garment.layers,10,false);
    let body_triangle_intersections = solver.check_inter_layer_clearance(&garment.body,0.0025);
    let inter_layer_intersections = solver.check_inter_layer_clearance(&garment.layers,0.0025);
    let (mean_relative_edge_stretch,max_relative_edge_stretch) = solver.relative_stretch();
    let runtime_colliders: Vec<BodyCollider> = garment.colliders.iter().filter_map(|c| {
        let min_dist = solver.positions.iter().map(|p| seg_dist(p.to_array(), c.point_a.to_array(), c.point_b.to_array())).fold(f32::INFINITY, f32::min);
        let radius = (min_dist - solver.clearance_m - 0.0025).min(c.radius);
        (radius >= 0.015).then(|| BodyCollider { radius, ..c.clone() })
    }).collect();
    let settled = solver.measure_metrics(&runtime_colliders);
    m.mean_stretch_error = settled.mean_stretch_error;
    m.penetrating_vertices = m.penetrating_vertices.max(settled.penetrating_vertices);
    if !m.all_finite || m.penetrating_vertices > 0 || body_triangle_intersections > 0 || inter_layer_intersections > 0 || mean_relative_edge_stretch >= 0.025 || max_relative_edge_stretch >= 0.06 {
        return Err(T2aError::Geometry(format!("NeDO drape failed: {m:?} body={body_triangle_intersections} layers={inter_layer_intersections} mean={mean_relative_edge_stretch} max={max_relative_edge_stretch}")));
    }
    let payload = solver.to_webgpu_payload(&runtime_colliders);
    Ok(NedoDrapeOutcome { body_triangle_intersections, inter_layer_intersections, mean_relative_edge_stretch, max_relative_edge_stretch, fabric, steps: sim_steps, particle_count: payload.particle_count, welded_seams: payload.welded_seams.len(), penetrations: m.penetrating_vertices, max_penetration_m: m.max_penetration_m, mean_stretch_error: m.mean_stretch_error, max_velocity: m.max_velocity, all_finite: m.all_finite, duration_ms: started.elapsed().as_secs_f64() * 1000.0, report_path: None, payload_path: None, payload })
}
pub fn extract_glb_diagnostics(glb_bytes: &[u8], spec: &FlagshipSpec) -> T2aResult<GlbTurnaroundDiagnostics> {
    measure_glb_diagnostics(glb_bytes, spec)
}
pub fn measure_glb_diagnostics(glb_bytes: &[u8], spec: &FlagshipSpec) -> T2aResult<MeasuredTurnaroundDiagnostics> {
    Ok(measure_loaded_scene_diagnostics(&load_glb_bytes(glb_bytes)?, spec))
}
pub fn measure_loaded_scene_diagnostics(scene: &LoadedGlbScene, spec: &FlagshipSpec) -> MeasuredTurnaroundDiagnostics {
    let instances = scene_instances(scene);
    let (degenerate_faces, non_manifold_edges) = topology_stats_for_instances(&instances);
    let (triangle_count, bone_count) = (instances.iter().map(|i| (i.indices.len() / 3) as u32).sum(), scene.skin_joint_count);
    let (body_min_y, mut body_max_y, mut face_min_y) = (scene.bounds.min[1], scene.bounds.max[1], f32::INFINITY);
    if bone_count > 0 {
        let (mut crown,mut face_top) = (f32::NEG_INFINITY,f32::NEG_INFINITY);
        let axis = scene.bone_world_positions.get("Head").map_or(scene.bounds.center()[0], |p| p[0]);
        for (inst, prim) in instances.iter().zip(&scene.primitives) {
            let Some(mat) = scene.materials.get(prim.material_index) else { continue; };
            let skin = mat.name.starts_with("skin");
            if !skin && !mat.name.starts_with("hair") { continue; }
            let (lo, hi, left, right) = inst.positions.iter().fold((f32::INFINITY, f32::NEG_INFINITY, false, false), |(lo, hi, l, r), p|
                (lo.min(p[1]), hi.max(p[1]), l || p[0] < axis, r || p[0] > axis));
            if !left || !right { continue; }
            crown = crown.max(hi);
            if skin && hi > face_top { face_top = hi; face_min_y = lo; }
        }
        if crown.is_finite() && crown > body_min_y { body_max_y = crown; }
    }
    let height_m = (body_max_y - body_min_y).max(0.05);
    let bone_y = |names: &[&str]| -> Option<f32> {
        let ys: Vec<f32> = names.iter().filter_map(|n| scene.bone_world_positions.get(*n).map(|p| p[1])).collect();
        (!ys.is_empty()).then(|| ys.iter().sum::<f32>() / ys.len() as f32)
    };
    let frac = |y: f32| f64::from(((y - body_min_y) / height_m).clamp(0.0, 1.0));
    let (head_y, neck_y, eye_y) = (bone_y(&["Head", "head"]), bone_y(&["Neck", "neck"]), bone_y(&["LeftEye", "RightEye", "leftEye", "rightEye"]));
    let chin_y = if face_min_y.is_finite() { face_min_y } else if let (Some(h), Some(n)) = (head_y, neck_y) { n + (h - n) * 0.45 } else { body_max_y - height_m / spec.head_ratio.clamp(4.0, 9.0) };
    let head_height_m = (body_max_y - chin_y).max(0.01);
    let head_ratio = if spec.category == "character" && body_max_y > chin_y + 0.05 { f64::from(height_m / head_height_m) } else { f64::from(spec.head_ratio) };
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
    MeasuredTurnaroundDiagnostics { skin_joint_count: bone_count, triangle_count, bone_count, degenerate_faces, non_manifold_edges, height_cm: f64::from(height_m) * 100.0, head_ratio, landmarks, body_min_y, body_max_y, head_center_y: (body_max_y + chin_y) * 0.5, head_height_m }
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
    for entry in &base.files {
        let path = Path::new(&entry.relative_path);
        if !path.components().all(|c| matches!(c, std::path::Component::Normal(_))) || entry.relative_path.contains('\\') {
            return Err(T2aError::Validation("invalid bundle path".into()));
        }
        paths.insert(entry.relative_path.clone(), out_dir.join(path));
    }
    let (mut files, mut zip_entries) = (Vec::with_capacity(paths.len()), Vec::with_capacity(paths.len() + 1));
    for (rel, full) in paths {
        let bytes = fs::read(&full)?;
        files.push(BundleFileEntry { relative_path: rel.clone(), byte_length: bytes.len() as u64, sha256: sha256_hex(&bytes) });
        zip_entries.push((rel, bytes));
    }
    let manifest = ExportBundleManifest { files, ..base.clone() };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    fs::write(out_dir.join("manifest.json"), &manifest_bytes)?;
    zip_entries.push(("manifest.json".into(), manifest_bytes));
    zip_entries.sort_by(|a, b| a.0.cmp(&b.0));
    write_deterministic_stored_zip(&zip_entries, &out_dir.join("asset-bundle.zip"))?;
    Ok(manifest)
}
#[cfg(test)]
#[path = "audit_outputs.rs"]
mod audit_outputs;

pub(crate) fn package_run(report: &crate::flagship_pipeline::FlagshipRunReport, mut manifest: ExportBundleManifest) -> T2aResult<()> {
    let out = &report.out_dir;
    let extra = [Some(out.join("flagship_report.json")), Some(report.spec_path.clone()), Some(report.concept_path.clone()),
        Some(report.model_path.clone()), report.turnaround_sheet_path.clone(), report.rigged_glb_path.clone(),
        report.vrm_path.clone(), report.vrm_path.as_ref().map(|_| out.join("canonical/character.vrm")),
        report.nedo_payload_path.clone(), report.nedo_report_path.clone()];
    for path in extra.into_iter().flatten().chain(report.physics_pack_files.iter().cloned()) {
        let rel = path.strip_prefix(out).map_err(|e| T2aError::Validation(e.to_string()))?;
        manifest.files.push(BundleFileEntry { relative_path: rel.to_string_lossy().replace('\\', "/"), byte_length: 0, sha256: String::new() });
    }
    update_flagship_manifest_and_zip(out, &manifest)?;
    Ok(())
}
