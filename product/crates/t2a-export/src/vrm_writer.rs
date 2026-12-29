use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use t2a_types::{CharacterPhysicsIr, ColliderShapeKind, T2aError, T2aResult, VrmMtoonProfile};

use crate::vrm_morphs::{
    apply_mtoon_profiles, build_expressions, synthesize_vrm_face_morphs,
    validate_vrm_expressions_and_mtoon,
};

pub const VRM1_REQUIRED_BONES: &[&str] = &[
    "hips", "spine", "head", "leftUpperLeg", "leftLowerLeg", "leftFoot",
    "rightUpperLeg", "rightLowerLeg", "rightFoot", "leftUpperArm", "leftLowerArm", "leftHand",
    "rightUpperArm", "rightLowerArm", "rightHand",
];

pub const VRM1_HUMANOID_BONES: &[&str] = &[
    "hips", "spine", "chest", "upperChest", "neck", "head", "leftEye", "rightEye", "jaw",
    "leftUpperLeg", "leftLowerLeg", "leftFoot", "leftToes",
    "rightUpperLeg", "rightLowerLeg", "rightFoot", "rightToes",
    "leftShoulder", "leftUpperArm", "leftLowerArm", "leftHand",
    "rightShoulder", "rightUpperArm", "rightLowerArm", "rightHand",
    "leftThumbMetacarpal", "leftThumbProximal", "leftThumbDistal",
    "leftIndexProximal", "leftIndexIntermediate", "leftIndexDistal",
    "leftMiddleProximal", "leftMiddleIntermediate", "leftMiddleDistal",
    "leftRingProximal", "leftRingIntermediate", "leftRingDistal",
    "leftLittleProximal", "leftLittleIntermediate", "leftLittleDistal",
    "rightThumbMetacarpal", "rightThumbProximal", "rightThumbDistal",
    "rightIndexProximal", "rightIndexIntermediate", "rightIndexDistal",
    "rightMiddleProximal", "rightMiddleIntermediate", "rightMiddleDistal",
    "rightRingProximal", "rightRingIntermediate", "rightRingDistal",
    "rightLittleProximal", "rightLittleIntermediate", "rightLittleDistal",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VrmMetadata {
    pub title: String,
    pub version: String,
    pub authors: Vec<String>,
    pub license_url: String,
    pub commercial_usage: String,
    pub avatar_permission: String,
    pub allow_redistribution: bool,
}

impl Default for VrmMetadata {
    fn default() -> Self {
        Self {
            title: "Three2Asset Avatar".into(), version: "1.0.0".into(), authors: vec!["Three2Asset".into()],
            license_url: "https://vrm.dev/licenses/1.0/".into(), commercial_usage: "personalNonProfit".into(),
            avatar_permission: "everyone".into(), allow_redistribution: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VrmValidationReport {
    pub valid: bool,
    pub spec_version: String,
    pub humanoid_bone_count: usize,
    pub required_bones_present: bool,
    pub spring_chain_count: usize,
    pub spring_joint_count: usize,
    pub collider_count: usize,
    pub mtoon_material_count: usize,
    pub has_t2a_physics: bool,
    pub has_meshopt_compression: bool,
    pub node_count: usize,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct VrmExportOutput { pub bytes: Vec<u8>, pub report: VrmValidationReport }

fn normalize_bone_key(raw: &str) -> String {
    let mut s = raw.trim().to_ascii_lowercase();
    for p in ["mixamorig:", "mixamorig_", "j_bip_c_", "j_bip_l_", "j_bip_r_", "bip01_", "def-", "def_", "org-", "bone_"] {
        if let Some(rest) = s.strip_prefix(p) {
            s = match p {
                "j_bip_l_" => format!("left{rest}"),
                "j_bip_r_" => format!("right{rest}"),
                _ => rest.to_string(),
            };
        }
    }
    let clean: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    match clean.as_str() {
        "pelvis" => "hips".into(),
        "leftthigh" | "thighl" => "leftupperleg".into(),
        "rightthigh" | "thighr" => "rightupperleg".into(),
        "leftshin" | "leftcalf" | "shinl" => "leftlowerleg".into(),
        "rightshin" | "rightcalf" | "shinr" => "rightlowerleg".into(),
        _ => clean,
    }
}

struct GlbChunks<'a> { json: &'a [u8], bin: Option<&'a [u8]> }

fn parse_glb_chunks(bytes: &[u8]) -> Result<GlbChunks<'_>, String> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" { return Err("invalid GLB header or missing glTF magic".into()); }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let total_len = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if version != 2 || total_len != bytes.len() || !total_len.is_multiple_of(4) {
        return Err(format!("invalid GLB version ({version}) or length ({total_len} vs {})", bytes.len()));
    }
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    if &bytes[16..20] != b"JSON" || !json_len.is_multiple_of(4) || 20 + json_len > bytes.len() {
        return Err("invalid or unaligned GLB JSON chunk".into());
    }
    let json_slice = &bytes[20..20 + json_len];
    let offset = 20 + json_len;
    let bin = if offset < bytes.len() {
        if offset + 8 > bytes.len() { return Err("truncated GLB BIN chunk header".into()); }
        let bin_len = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        if &bytes[offset + 4..offset + 8] != b"BIN\0" || !bin_len.is_multiple_of(4) || offset + 8 + bin_len != bytes.len() {
            return Err("invalid or unaligned GLB BIN chunk".into());
        }
        Some(&bytes[offset + 8..offset + 8 + bin_len])
    } else { None };
    Ok(GlbChunks { json: json_slice, bin })
}

fn assemble_glb(json_raw: &[u8], bin_raw: Option<&[u8]>) -> Vec<u8> {
    // WHY(spec): glTF 2.0 binary requires 4-byte chunk alignment with 0x20 JSON padding and 0x00 BIN padding.
    let json_pad = (4 - (json_raw.len() % 4)) % 4;
    let json_chunk_len = json_raw.len() + json_pad;
    let (bin_len, bin_pad) = bin_raw.map_or((0, 0), |b| (b.len(), (4 - (b.len() % 4)) % 4));
    let bin_chunk_total = if bin_raw.is_some() { 8 + bin_len + bin_pad } else { 0 };
    let total_len = 12 + 8 + json_chunk_len + bin_chunk_total;
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_chunk_len as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(json_raw);
    out.resize(out.len() + json_pad, 0x20);
    if let Some(b) = bin_raw {
        out.extend_from_slice(&((bin_len + bin_pad) as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(b);
        out.resize(out.len() + bin_pad, 0x00);
    }
    out
}

fn contains_meshopt(root: &Value) -> bool {
    let has_in_arr = |k: &str| root.get(k).and_then(Value::as_array).is_some_and(|a| a.iter().any(|v| v.as_str() == Some("EXT_meshopt_compression")));
    let has_in_bv = root.get("bufferViews").and_then(Value::as_array)
        .is_some_and(|bvs| bvs.iter().any(|bv| bv.get("extensions").and_then(|e| e.get("EXT_meshopt_compression")).is_some()));
    has_in_arr("extensionsUsed") || has_in_arr("extensionsRequired") || has_in_bv
}

fn build_node_lookup(nodes: &[Value]) -> (HashMap<String, usize>, HashMap<String, usize>) {
    let (mut exact, mut norm) = (HashMap::with_capacity(nodes.len()), HashMap::with_capacity(nodes.len()));
    for (idx, node) in nodes.iter().enumerate() {
        if let Some(name) = node.get("name").and_then(Value::as_str) {
            exact.entry(name.to_string()).or_insert(idx);
            norm.entry(normalize_bone_key(name)).or_insert(idx);
        }
    }
    (exact, norm)
}

fn resolve_node(name: &str, exact: &HashMap<String, usize>, norm: &HashMap<String, usize>) -> Option<usize> {
    exact.get(name).copied().or_else(|| norm.get(&normalize_bone_key(name)).copied())
}

fn build_t2a_physics_value(physics: &CharacterPhysicsIr) -> Value {
    json!({
        "specVersion": "1.0", "wind": physics.wind, "springs": physics.springs,
        "colliders": physics.colliders, "colliderGroups": physics.collider_groups,
        "clothSpecs": physics.cloth_specs, "jiggleZones": physics.jiggle_zones,
        "wardrobe": physics.wardrobe, "lightingMood": physics.lighting_mood,
        "turnaround": physics.turnaround
    })
}

pub fn embed_t2a_physics_glb(glb_bytes: &[u8], physics: &CharacterPhysicsIr) -> T2aResult<Vec<u8>> {
    let chunks = parse_glb_chunks(glb_bytes).map_err(T2aError::Export)?;
    let mut root: Value = serde_json::from_slice(chunks.json)?;
    let root_obj = root.as_object_mut().ok_or_else(|| T2aError::Export("glTF root is not a JSON object".into()))?;
    let mut ext_used: BTreeSet<String> = root_obj.get("extensionsUsed").and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default();
    ext_used.insert("T2A_physics".into());
    root_obj.insert("extensionsUsed".into(), json!(ext_used.into_iter().collect::<Vec<_>>()));
    let ext_map = root_obj.entry("extensions").or_insert_with(|| Value::Object(Map::new())).as_object_mut()
        .ok_or_else(|| T2aError::Export("root extensions must be an object".into()))?;
    ext_map.insert("T2A_physics".into(), build_t2a_physics_value(physics));
    let out = assemble_glb(&serde_json::to_vec(&root)?, chunks.bin);
    gltf::Gltf::from_slice(&out).map_err(|e| T2aError::Validation(format!("embedded physics GLB invalid: {e}")))?;
    Ok(out)
}

pub fn write_vrm1_glb(
    canonical_glb: &[u8],
    physics: &CharacterPhysicsIr,
    mtoon_profiles: &[VrmMtoonProfile],
    meta: &VrmMetadata,
) -> T2aResult<VrmExportOutput> {
    let chunks = parse_glb_chunks(canonical_glb).map_err(T2aError::Export)?;
    let mut root: Value = serde_json::from_slice(chunks.json)?;
    if contains_meshopt(&root) {
        return Err(T2aError::Validation("VRM 1.0 forbids EXT_meshopt_compression; never run gltfpack on VRM inputs".into()));
    }
    let mut bin: Vec<u8> = chunks.bin.unwrap_or(&[]).to_vec();
    let doc = gltf::Gltf::from_slice(chunks.json).map_err(|e| T2aError::Validation(e.to_string()))?;
    synthesize_vrm_face_morphs(&mut root, &mut bin, &doc).map_err(T2aError::Export)?;
    let nodes = root.get("nodes").and_then(Value::as_array).cloned().unwrap_or_default();
    let (exact, norm) = build_node_lookup(&nodes);

    let human_bones: Map<String, Value> = VRM1_HUMANOID_BONES.iter()
        .filter_map(|&bone| resolve_node(bone, &exact, &norm).map(|idx| (bone.into(), json!({ "node": idx })))).collect();
    let range_map = json!({ "inputMaxValue": 90.0, "outputScale": 10.0 });
    let vrmc_vrm = json!({
        "specVersion": "1.0",
        "meta": {
            "name": meta.title, "version": meta.version, "authors": meta.authors, "licenseUrl": meta.license_url,
            "avatarPermission": meta.avatar_permission, "allowExcessivelyViolentUsage": false, "allowExcessivelySexualUsage": false,
            "commercialUsage": meta.commercial_usage, "allowPoliticalOrReligiousUsage": false, "allowAntisocialOrHateUsage": false,
            "creditNotation": "unnecessary", "allowRedistribution": meta.allow_redistribution, "modification": "allowModificationRedistribution"
        },
        "humanoid": { "humanBones": human_bones },
        "lookAt": {
            "offsetFromHeadBone": [0.0, 0.06, 0.0], "type": "bone",
            "rangeMapHorizontalInner": range_map, "rangeMapHorizontalOuter": range_map,
            "rangeMapVerticalDown": range_map, "rangeMapVerticalUp": range_map
        },
        "expressions": build_expressions(&root)
    });

    let (mut sb_colliders, mut col_map) = (Vec::new(), HashMap::new());
    for col in &physics.colliders {
        if let Some(node_idx) = resolve_node(&col.bone_name, &exact, &norm) {
            let shape = match col.shape {
                ColliderShapeKind::Sphere => json!({ "sphere": { "offset": col.offset, "radius": col.radius } }),
                ColliderShapeKind::Capsule => json!({ "capsule": { "offset": col.offset, "radius": col.radius, "tail": col.tail } }),
            };
            col_map.insert(col.name.clone(), sb_colliders.len());
            sb_colliders.push(json!({ "node": node_idx, "shape": shape }));
        }
    }
    let (mut sb_groups, mut group_map) = (Vec::new(), HashMap::new());
    for (gname, members) in &physics.collider_groups {
        let idxs: Vec<usize> = members.iter().filter_map(|m| col_map.get(m).copied()).collect();
        if !idxs.is_empty() { group_map.insert(gname.clone(), sb_groups.len()); sb_groups.push(json!({ "name": gname, "colliders": idxs })); }
    }
    let mut sb_springs = Vec::new();
    for chain in &physics.springs {
        let joints: Vec<Value> = chain.joints.iter().filter_map(|j| {
            let node_idx = resolve_node(&j.bone_name, &exact, &norm)?;
            Some(json!({ "node": node_idx, "hitRadius": j.hit_radius, "stiffness": j.stiffness, "gravityPower": j.gravity_power, "gravityDir": j.gravity_dir, "dragForce": j.drag }))
        }).collect();
        if !joints.is_empty() {
            let cgroups: Vec<usize> = chain.collider_groups.iter().filter_map(|g| group_map.get(g).copied()).collect();
            sb_springs.push(json!({ "name": chain.name, "joints": joints, "colliderGroups": cgroups }));
        }
    }

    let mtoon_applied = apply_mtoon_profiles(&mut root, mtoon_profiles);
    let t2a_physics = build_t2a_physics_value(physics);
    let root_obj = root.as_object_mut().ok_or_else(|| T2aError::Export("glTF root is not a JSON object".into()))?;
    let mut ext_used: BTreeSet<String> = root_obj.get("extensionsUsed").and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default();
    let has_spring_bone = !sb_springs.is_empty() || !sb_colliders.is_empty();
    ext_used.insert("VRMC_vrm".into());
    ext_used.insert("T2A_physics".into());
    if mtoon_applied > 0 { ext_used.insert("VRMC_materials_mtoon".into()); }
    if has_spring_bone { ext_used.insert("VRMC_springBone".into()); }
    root_obj.insert("extensionsUsed".into(), json!(ext_used.into_iter().collect::<Vec<_>>()));

    let ext_map = root_obj.entry("extensions").or_insert_with(|| Value::Object(Map::new())).as_object_mut()
        .ok_or_else(|| T2aError::Export("root extensions must be an object".into()))?;
    ext_map.insert("VRMC_vrm".into(), vrmc_vrm);
    if has_spring_bone {
        ext_map.insert("VRMC_springBone".into(), json!({ "specVersion": "1.0", "colliders": sb_colliders, "colliderGroups": sb_groups, "springs": sb_springs }));
    }
    ext_map.insert("T2A_physics".into(), t2a_physics);

    let bin_opt = if chunks.bin.is_none() && bin.is_empty() { None } else { Some(bin.as_slice()) };
    let bytes = assemble_glb(&serde_json::to_vec(&root)?, bin_opt);
    let report = validate_vrm1_glb(&bytes).map_err(T2aError::Validation)?;
    Ok(VrmExportOutput { bytes, report })
}

fn validate_morph_bounds(doc: &gltf::Gltf) -> Result<(), String> {
    for prim in doc.meshes().flat_map(|m| m.primitives()) {
        let reader = prim.reader(|_| doc.blob.as_deref());
        for (target, (delta, _, _)) in prim.morph_targets().zip(reader.read_morph_targets()) {
            let Some(acc) = target.positions() else { continue };
            let delta = delta.ok_or("unreadable morph POSITION")?;
            if delta.len() != prim.get(&gltf::Semantic::Positions).ok_or("missing POSITION")?.count() {
                return Err("morph vertex count mismatch".into());
            }
            let (mut lo, mut hi) = (glam::Vec3::INFINITY, glam::Vec3::NEG_INFINITY);
            for v in delta.map(glam::Vec3::from_array) {
                if !v.is_finite() { return Err("non-finite morph POSITION".into()); }
                lo = lo.min(v); hi = hi.max(v);
            }
            for (bound, expected) in [(acc.min(), lo), (acc.max(), hi)] {
                let value = bound.and_then(|v| serde_json::from_value::<[f32; 3]>(v).ok());
                if value != Some(expected.to_array()) { return Err(format!("morph POSITION {} has incorrect bounds", acc.index())); }
            }
        }
    }
    Ok(())
}

pub fn validate_vrm1_glb(bytes: &[u8]) -> Result<VrmValidationReport, String> {
    let chunks = parse_glb_chunks(bytes)?;
    let doc = gltf::Gltf::from_slice(bytes).map_err(|e| format!("gltf::Gltf::from_slice failed: {e}"))?;
    let root: Value = serde_json::from_slice(chunks.json).map_err(|e| format!("invalid JSON chunk: {e}"))?;
    let mut issues = Vec::new();
    let has_meshopt = contains_meshopt(&root);
    if has_meshopt { issues.push("forbidden EXT_meshopt_compression detected in VRM asset".into()); }
    let ext_used: Vec<&str> = root.get("extensionsUsed").and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    if !ext_used.contains(&"VRMC_vrm") { issues.push("extensionsUsed missing VRMC_vrm".into()); }

    let node_count = root.get("nodes").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
    let exts = root.get("extensions");
    let vrm = exts.and_then(|e| e.get("VRMC_vrm"));
    let spec_version = vrm.and_then(|v| v.get("specVersion")).and_then(Value::as_str).unwrap_or("").to_string();
    if spec_version != "1.0" { issues.push(format!("VRMC_vrm specVersion expected '1.0', got '{spec_version}'")); }

    let (mut humanoid_bone_count, mut mapped_bones) = (0usize, BTreeSet::new());
    if let Some(hb) = vrm.and_then(|v| v.get("humanoid")).and_then(|h| h.get("humanBones")).and_then(Value::as_object) {
        humanoid_bone_count = hb.len();
        for (bname, entry) in hb {
            mapped_bones.insert(bname.as_str());
            if entry.get("node").and_then(Value::as_u64).is_none_or(|idx| idx as usize >= node_count) {
                issues.push(format!("humanBone '{bname}' has out-of-bounds node (nodes={node_count})"));
            }
        }
    } else {
        issues.push("VRMC_vrm missing humanoid.humanBones".into());
    }

    let (mut spring_chain_count, mut spring_joint_count, mut collider_count) = (0, 0, 0);
    if let Some(sb) = exts.and_then(|e| e.get("VRMC_springBone")) {
        if sb.get("specVersion").and_then(Value::as_str) != Some("1.0") { issues.push("VRMC_springBone specVersion != 1.0".into()); }
        let cols = sb.get("colliders").and_then(Value::as_array).cloned().unwrap_or_default();
        collider_count = cols.len();
        for (ci, c) in cols.iter().enumerate() {
            if c.get("node").and_then(Value::as_u64).is_none_or(|n| n as usize >= node_count) { issues.push(format!("springBone collider[{ci}] node out of bounds")); }
        }
        let groups = sb.get("colliderGroups").and_then(Value::as_array).cloned().unwrap_or_default();
        for (gi, g) in groups.iter().enumerate() {
            for cid in g.get("colliders").and_then(Value::as_array).into_iter().flatten() {
                if cid.as_u64().is_none_or(|c| c as usize >= collider_count) { issues.push(format!("colliderGroup[{gi}] invalid collider index")); }
            }
        }
        let springs = sb.get("springs").and_then(Value::as_array).cloned().unwrap_or_default();
        spring_chain_count = springs.len();
        for (si, s) in springs.iter().enumerate() {
            for j in s.get("joints").and_then(Value::as_array).into_iter().flatten() {
                spring_joint_count += 1;
                if j.get("node").and_then(Value::as_u64).is_none_or(|n| n as usize >= node_count) { issues.push(format!("spring[{si}] joint node out of bounds")); }
            }
            for gid in s.get("colliderGroups").and_then(Value::as_array).into_iter().flatten() {
                if gid.as_u64().is_none_or(|g| g as usize >= groups.len()) { issues.push(format!("spring[{si}] colliderGroup out of bounds")); }
            }
        }
    }
    let mtoon_material_count = root.get("materials").and_then(Value::as_array).map(|mats| {
        mats.iter().filter(|m| m.get("extensions").and_then(|e| e.get("VRMC_materials_mtoon")).and_then(|mt| mt.get("specVersion")).and_then(Value::as_str) == Some("1.0")).count()
    }).unwrap_or(0);
    validate_vrm_expressions_and_mtoon(&root, node_count, &mut issues);
    validate_morph_bounds(&doc)?;
    let has_t2a_physics = exts.and_then(|e| e.get("T2A_physics")).is_some();

    if !issues.is_empty() { return Err(issues.join("; ")); }
    let missing: Vec<_> = VRM1_REQUIRED_BONES.iter().copied().filter(|b| !mapped_bones.contains(b)).collect();
    if !missing.is_empty() {
        issues.push(format!("missing required humanoid bones: {}", missing.join(", ")));
    }
    Ok(VrmValidationReport {
        valid: issues.is_empty(), spec_version, humanoid_bone_count, required_bones_present: missing.is_empty(),
        spring_chain_count, spring_joint_count, collider_count, mtoon_material_count,
        has_t2a_physics, has_meshopt_compression: has_meshopt, node_count, issues,
    })
}
