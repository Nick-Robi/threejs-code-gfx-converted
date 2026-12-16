use std::collections::{BTreeSet, HashMap};

use serde_json::{json, Map, Value};
use t2a_types::VrmMtoonProfile;

pub(crate) const CORE_MORPH_PRESETS: &[&str] = &[
    "blink", "blinkLeft", "blinkRight", "happy", "aa", "ih", "ou", "ee", "oh", "neutral",
];

pub(crate) const VRM1_EXPRESSION_PRESETS: &[&str] = &[
    "happy", "angry", "sad", "relaxed", "surprised", "aa", "ih", "ou", "ee", "oh",
    "blink", "blinkLeft", "blinkRight", "lookUp", "lookDown", "lookLeft", "lookRight", "neutral",
];

pub(crate) fn canonical_mat_key(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_us = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_us = false;
        } else if !prev_us && !out.is_empty() {
            out.push('_');
            prev_us = true;
        }
    }
    while out.ends_with('_') { out.pop(); }
    out
}

fn strip_dup_suffix(canon: &str) -> &str {
    match canon.rsplit_once('_') {
        Some((h, t)) if !h.is_empty() && (1..=3).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => canon,
    }
}

pub(crate) fn classify_mat_role(canon: &str) -> &'static str {
    let s = strip_dup_suffix(canon);
    if s.starts_with("skin") || s.contains("_skin") { "skin" }
    else if s.starts_with("hair") || s.contains("_hair") { "hair" }
    else if s.starts_with("iris") || s.contains("_iris") || s.contains("eye") || s.contains("sclera") { "iris" }
    else if s.starts_with("denim") { "denim" }
    else if s.starts_with("leather") { "leather" }
    else if s.starts_with("felt") { "felt" }
    else if s.starts_with("paint") { "paint" }
    else if s.starts_with("metal") || s.contains("buckle") { "metal" }
    else if s.starts_with("fabric") || s.starts_with("cloth") || s.starts_with("outfit") || s.contains("skirt") || s.contains("coat") { "fabric" }
    else if s.starts_with("matte") || s.contains("lip") { "matte" }
    else { "other" }
}

fn parse_trailing_hex_rgb(canon: &str) -> Option<[f32; 3]> {
    let (_, tail) = strip_dup_suffix(canon).rsplit_once('_')?;
    if tail.len() != 6 || !tail.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    Some([
        (u8::from_str_radix(&tail[0..2], 16).ok()? as f32 / 255.0).powf(2.2),
        (u8::from_str_radix(&tail[2..4], 16).ok()? as f32 / 255.0).powf(2.2),
        (u8::from_str_radix(&tail[4..6], 16).ok()? as f32 / 255.0).powf(2.2),
    ])
}

fn extract_material_rgb(mat: &Value, canon: &str) -> Option<[f32; 3]> {
    if let Some(arr) = mat.get("pbrMetallicRoughness").and_then(|p| p.get("baseColorFactor")).and_then(Value::as_array) {
        if arr.len() >= 3 {
            let rgb = [arr[0].as_f64().unwrap_or(1.0) as f32, arr[1].as_f64().unwrap_or(1.0) as f32, arr[2].as_f64().unwrap_or(1.0) as f32];
            if rgb.iter().all(|v| v.is_finite()) && rgb.iter().any(|&v| (v - 1.0).abs() > 0.02) { return Some(rgb); }
        }
    }
    parse_trailing_hex_rgb(canon)
}

fn derive_mtoon_profile(role: &str, rgb: Option<[f32; 3]>, role_prof: Option<&VrmMtoonProfile>, wildcard: Option<&VrmMtoonProfile>) -> VrmMtoonProfile {
    let tpl = role_prof.or(wildcard);
    let (base_toony, base_ow, base_oc, base_rp) = (
        tpl.map_or(0.88, |p| p.shading_toony), tpl.map_or(0.0011, |p| p.outline_width),
        tpl.map_or([0.16, 0.09, 0.14], |p| p.outline_color), tpl.map_or(4.2, |p| p.rim_power),
    );
    let c = rgb.unwrap_or(match role {
        "skin" => [0.98, 0.85, 0.80], "hair" => [0.68, 0.24, 0.26], "iris" => [0.92, 0.94, 0.98],
        "metal" => [0.80, 0.76, 0.66], "paint" => [0.80, 0.24, 0.28], "leather" => [0.28, 0.24, 0.26],
        "denim" => [0.26, 0.34, 0.54], "felt" => [0.36, 0.40, 0.56], _ => [0.35, 0.42, 0.58],
    });
    if (role == "hair" && c.iter().all(|&v| v > 0.96)) || (role == "skin" && rgb.is_none()) {
        if let Some(rp) = role_prof { return rp.clone(); }
    }
    let mix_oc = |t: [f32; 3]| [0, 1, 2].map(|k| (t[k] * 0.5 + base_oc[k] * 0.5).clamp(0.0, 1.0));
    let rim_k = |k: f32| [0, 1, 2].map(|i| (c[i] + (1.0 - c[i]) * k).clamp(0.0, 1.0));
    let (shade, toony, shift, ow, oc, rim, rp) = match role {
        "skin" => ([c[0] * 0.84, c[1] * 0.67, c[2] * 0.66], base_toony, -0.05, base_ow, mix_oc([c[0] * 0.32, c[1] * 0.16, c[2] * 0.20]), [1.0, 0.90, 0.86], base_rp),
        "hair" => ([c[0] * 0.58, c[1] * 0.48, c[2] * 0.56], (base_toony + 0.02).min(0.95), -0.08, base_ow, mix_oc([c[0] * 0.22, c[1] * 0.14, c[2] * 0.20]), rim_k(0.45), (base_rp - 0.4).max(2.5)),
        "iris" => ([c[0] * 0.86, c[1] * 0.88, c[2] * 0.92], 0.72, -0.02, 0.0, [0.12, 0.10, 0.14], [0.96, 0.98, 1.0], 6.0),
        "metal" => ([c[0] * 0.45, c[1] * 0.48, c[2] * 0.55], 0.92, -0.14, base_ow * 0.9, mix_oc([c[0] * 0.24, c[1] * 0.24, c[2] * 0.28]), [0.95, 0.96, 1.0], 2.8),
        "paint" | "leather" => ([c[0] * 0.52, c[1] * 0.50, c[2] * 0.58], 0.88, -0.11, base_ow, mix_oc([c[0] * 0.20, c[1] * 0.16, c[2] * 0.22]), rim_k(0.42), 3.4),
        "denim" => ([c[0] * 0.52, c[1] * 0.56, c[2] * 0.66], 0.82, -0.10, base_ow, mix_oc([c[0] * 0.20, c[1] * 0.22, c[2] * 0.28]), rim_k(0.50), base_rp),
        "felt" => ([c[0] * 0.62, c[1] * 0.60, c[2] * 0.65], 0.78, -0.07, base_ow, mix_oc([c[0] * 0.22, c[1] * 0.20, c[2] * 0.24]), rim_k(0.50), base_rp),
        _ => ([c[0] * 0.58, c[1] * 0.60, c[2] * 0.68], base_toony, -0.09, base_ow, mix_oc([c[0] * 0.22, c[1] * 0.20, c[2] * 0.26]), rim_k(0.55), base_rp),
    };
    VrmMtoonProfile { material_name: role.into(), shade_color: shade, shading_toony: toony, shading_shift: shift, outline_width: ow, outline_color: oc, rim_color: rim, rim_power: rp }
}

pub(crate) fn apply_mtoon_profiles(root: &mut Value, mtoon_profiles: &[VrmMtoonProfile]) -> usize {
    if mtoon_profiles.is_empty() { return 0; }
    let (mut exact_map, mut role_map, mut wildcard) = (HashMap::new(), HashMap::new(), None);
    for p in mtoon_profiles {
        if p.material_name.trim() == "*" { wildcard = Some(p); continue; }
        let ck = canonical_mat_key(&p.material_name);
        role_map.entry(classify_mat_role(&ck)).or_insert(p);
        exact_map.entry(ck).or_insert(p);
    }
    let mut applied = 0usize;
    let Some(mats) = root.get_mut("materials").and_then(Value::as_array_mut) else { return 0; };
    for mat in mats.iter_mut() {
        let canon = canonical_mat_key(mat.get("name").and_then(Value::as_str).unwrap_or(""));
        let base_canon = strip_dup_suffix(&canon);
        let role = classify_mat_role(base_canon);
        let prof = exact_map.get(&canon).or_else(|| exact_map.get(base_canon)).copied().cloned().unwrap_or_else(|| {
            let rgb = extract_material_rgb(mat, &canon);
            if rgb.is_none() && role == "other" { if let Some(w) = wildcard { return w.clone(); } }
            derive_mtoon_profile(role, rgb, role_map.get(role).copied(), wildcard)
        });
        let mtoon_ext = json!({
            "specVersion": "1.0", "transparentWithZWrite": false, "renderQueueOffsetNumber": 0,
            "shadeColorFactor": prof.shade_color, "shadingToonyFactor": prof.shading_toony,
            "shadingShiftFactor": prof.shading_shift, "giEqualizationFactor": 0.9, "matcapFactor": [0.0, 0.0, 0.0],
            "parametricRimColorFactor": prof.rim_color, "parametricRimFresnelPowerFactor": prof.rim_power, "parametricRimLiftFactor": 0.0,
            "outlineWidthMode": if prof.outline_width > 0.0 { "worldCoordinates" } else { "none" },
            "outlineWidthFactor": prof.outline_width.max(0.0), "outlineColorFactor": prof.outline_color, "outlineLightingMixFactor": 1.0
        });
        if let Some(ext_obj) = mat.as_object_mut().and_then(|o| o.entry("extensions").or_insert_with(|| Value::Object(Map::new())).as_object_mut()) {
            ext_obj.insert("VRMC_materials_mtoon".into(), mtoon_ext);
            applied += 1;
        }
    }
    applied
}

fn has_existing_morph_targets(root: &Value) -> bool {
    root.get("meshes").and_then(Value::as_array).is_some_and(|ms| ms.iter().any(|m| {
        m.get("primitives").and_then(Value::as_array).is_some_and(|ps| ps.iter().any(|p| p.get("targets").and_then(Value::as_array).is_some_and(|t| !t.is_empty())))
    }))
}

fn find_face_mesh_index(root: &Value) -> Option<usize> {
    let (nodes, meshes) = (root.get("nodes").and_then(Value::as_array)?, root.get("meshes").and_then(Value::as_array)?);
    let (mats, skins) = (root.get("materials").and_then(Value::as_array), root.get("skins").and_then(Value::as_array));
    let head_jaw: BTreeSet<usize> = nodes.iter().enumerate().filter_map(|(i, n)| {
        matches!(n.get("name").and_then(Value::as_str)?.to_ascii_lowercase().as_str(), "head" | "jaw").then_some(i)
    }).collect();
    let mut best: Option<(u32, usize)> = None;
    for node in nodes {
        let Some(mi) = node.get("mesh").and_then(Value::as_u64).map(|v| v as usize) else { continue; };
        let Some(prims) = meshes.get(mi).and_then(|m| m.get("primitives")).and_then(Value::as_array) else { continue; };
        if prims.is_empty() || !prims.iter().all(|p| p.get("attributes").and_then(|a| a.get("POSITION")).and_then(Value::as_u64).is_some()) { continue; }
        let combined = format!("{} {}", node.get("name").and_then(Value::as_str).unwrap_or(""), meshes[mi].get("name").and_then(Value::as_str).unwrap_or("")).to_ascii_lowercase();
        let excluded = ["hair", "hat", "beret", "headwear", "cap", "ribbon", "ear", "auricle", "concha", "tragus", "iris", "sclera", "lash", "brow", "lip", "cupid", "skirt", "coat", "shoe", "boot", "pouch", "leg", "arm", "hand", "foot", "digit", "palm"]
            .iter().any(|k| combined.contains(k));
        let uses_skin = prims.iter().any(|p| {
            p.get("material").and_then(Value::as_u64).and_then(|i| mats.and_then(|ms| ms.get(i as usize)))
                .and_then(|m| m.get("name")).and_then(Value::as_str)
                .is_some_and(|s| classify_mat_role(&canonical_mat_key(s)) == "skin")
        });
        let head_skin = node.get("skin").and_then(Value::as_u64).and_then(|si| skins.and_then(|sk| sk.get(si as usize)))
            .and_then(|s| s.get("joints")).and_then(Value::as_array)
            .is_some_and(|js| js.iter().filter_map(Value::as_u64).any(|j| head_jaw.contains(&(j as usize))));
        let score = if combined.contains("facesculpt") { 100 } else if !excluded && combined.contains("face") { 90 }
            else if !excluded && combined.contains("head") { 80 } else if !excluded && uses_skin && head_skin { 70 }
            else if !excluded && uses_skin { 50 } else { 0 };
        if score > 0 && best.is_none_or(|(bs, _)| score > bs) { best = Some((score, mi)); }
    }
    best.map(|(_, mi)| mi)
}

fn read_vec3_positions(root: &Value, bin: &[u8], acc_idx: usize) -> Result<Vec<[f32; 3]>, String> {
    let acc = root.get("accessors").and_then(Value::as_array).and_then(|a| a.get(acc_idx)).ok_or("missing POSITION accessor")?;
    if acc.get("componentType").and_then(Value::as_u64) != Some(5126) || acc.get("type").and_then(Value::as_str) != Some("VEC3") {
        return Err("POSITION accessor must be F32 VEC3".into());
    }
    let count = acc.get("count").and_then(Value::as_u64).ok_or("missing accessor count")? as usize;
    let bv_idx = acc.get("bufferView").and_then(Value::as_u64).ok_or("missing accessor bufferView")? as usize;
    let bv = root.get("bufferViews").and_then(Value::as_array).and_then(|v| v.get(bv_idx)).ok_or("missing bufferView")?;
    let base = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize + acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let stride = bv.get("byteStride").and_then(Value::as_u64).unwrap_or(12) as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = base + i * stride;
        if off + 12 > bin.len() { return Err("POSITION accessor out of BIN bounds".into()); }
        let p = [0, 4, 8].map(|d| f32::from_le_bytes(bin[off + d..off + d + 4].try_into().unwrap()));
        if !p.iter().all(|v| v.is_finite()) { return Err("non-finite vertex in face POSITION".into()); }
        out.push(p);
    }
    Ok(out)
}

fn morph_delta(preset: &str, p: [f32; 3], lo: [f32; 3], hi: [f32; 3]) -> [f32; 3] {
    if preset == "neutral" { return [0.0, 0.0, 0.0]; }
    let (cx, rx) = (0.5 * (lo[0] + hi[0]), (0.5 * (hi[0] - lo[0])).max(1e-3));
    let (hy, cz, rz) = ((hi[1] - lo[1]).max(1e-3), 0.5 * (lo[2] + hi[2]), (0.5 * (hi[2] - lo[2])).max(1e-3));
    let (nx, ny) = (((p[0] - cx) / rx).clamp(-1.5, 1.5), ((p[1] - lo[1]) / hy).clamp(0.0, 1.0));
    let front = if hi[2] - lo[2] < 1e-4 { 1.0 } else { (((p[2] - cz) / rz + 0.15) / 0.85).clamp(0.0, 1.0) };
    let amp = hy.clamp(0.02, 0.30);
    let g = |u: f32, v: f32| (-u * u - v * v).exp();
    let (le, re) = (front * g((nx - 0.40) / 0.28, (ny - 0.42) / 0.14), front * g((nx + 0.40) / 0.28, (ny - 0.42) / 0.14));
    let mo = front * g(nx / 0.30, (ny - 0.16) / 0.11);
    let mc = front * (g((nx - 0.26) / 0.16, (ny - 0.17) / 0.10) + g((nx + 0.26) / 0.16, (ny - 0.17) / 0.10));
    let ck = front * (g((nx - 0.48) / 0.24, (ny - 0.30) / 0.14) + g((nx + 0.48) / 0.24, (ny - 0.30) / 0.14));
    let jaw = front * ((0.24 - ny) / 0.24).clamp(0.0, 1.0) * g(nx / 0.52, (ny - 0.12) / 0.16);
    let sgn = if nx >= 0.0 { 1.0 } else { -1.0 };
    match preset {
        "blink" => [0.0, -(le + re) * 0.032 * amp, (le + re) * 0.008 * amp],
        "blinkLeft" => [0.0, -le * 0.032 * amp, le * 0.008 * amp],
        "blinkRight" => [0.0, -re * 0.032 * amp, re * 0.008 * amp],
        "happy" => [sgn * mc * 0.014 * amp, (mc * 0.024 + ck * 0.016) * amp, ck * 0.012 * amp],
        "aa" => [0.0, -(mo * 0.042 + jaw * 0.028) * amp, -mo * 0.010 * amp],
        "ih" => [sgn * mc * 0.022 * amp, -mo * 0.014 * amp, mo * 0.004 * amp],
        "ou" => [-nx * mo * 0.022 * amp, -mo * 0.024 * amp, mo * 0.024 * amp],
        "ee" => [sgn * mc * 0.026 * amp, (mc * 0.008 - mo * 0.018) * amp, 0.0],
        "oh" => [-nx * mo * 0.014 * amp, -(mo * 0.036 + jaw * 0.020) * amp, mo * 0.018 * amp],
        _ => [0.0, 0.0, 0.0],
    }
}

pub(crate) fn synthesize_vrm_face_morphs(root: &mut Value, bin: &mut Vec<u8>) -> Result<(), String> {
    if has_existing_morph_targets(root) { return Ok(()); }
    let Some(mesh_idx) = find_face_mesh_index(root) else { return Ok(()); };
    let pos_accs: Vec<usize> = root["meshes"][mesh_idx]["primitives"].as_array().ok_or("missing face primitives")?
        .iter().map(|p| p["attributes"]["POSITION"].as_u64().ok_or("missing face POSITION").map(|v| v as usize)).collect::<Result<_, _>>()?;
    let prim_positions: Vec<Vec<[f32; 3]>> = pos_accs.iter().map(|&ai| read_vec3_positions(root, bin, ai)).collect::<Result<_, _>>()?;
    let mut prim_targets: Vec<Vec<Value>> = vec![Vec::with_capacity(CORE_MORPH_PRESETS.len()); prim_positions.len()];
    for (pi, verts) in prim_positions.iter().enumerate() {
        if verts.is_empty() { continue; }
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for &v in verts { for k in 0..3 { lo[k] = lo[k].min(v[k]); hi[k] = hi[k].max(v[k]); } }
        for &preset in CORE_MORPH_PRESETS {
            bin.resize(bin.len() + ((4 - (bin.len() % 4)) % 4), 0);
            let (byte_offset, mut dlo, mut dhi) = (bin.len(), [f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
            for &v in verts {
                let d = morph_delta(preset, v, lo, hi);
                for k in 0..3 {
                    let c = if d[k].is_finite() { d[k] } else { 0.0 };
                    dlo[k] = dlo[k].min(c); dhi[k] = dhi[k].max(c);
                    bin.extend_from_slice(&c.to_le_bytes());
                }
            }
            let bvs = root.as_object_mut().unwrap().entry("bufferViews").or_insert_with(|| json!([])).as_array_mut().unwrap();
            let bv_idx = bvs.len();
            bvs.push(json!({ "buffer": 0, "byteOffset": byte_offset, "byteLength": verts.len() * 12, "target": 34962, "name": format!("BV_VRM_Morph_{preset}_{pi}") }));
            let accs = root.as_object_mut().unwrap().entry("accessors").or_insert_with(|| json!([])).as_array_mut().unwrap();
            let acc_idx = accs.len();
            accs.push(json!({ "bufferView": bv_idx, "byteOffset": 0, "componentType": 5126, "count": verts.len(), "type": "VEC3", "min": dlo, "max": dhi, "name": format!("VRM_Morph_{preset}_{pi}") }));
            prim_targets[pi].push(json!({ "POSITION": acc_idx }));
        }
    }
    bin.resize(bin.len() + ((4 - (bin.len() % 4)) % 4), 0);
    if let Some(buf0) = root.get_mut("buffers").and_then(Value::as_array_mut).and_then(|b| b.first_mut()).and_then(Value::as_object_mut) {
        buf0.insert("byteLength".into(), json!(bin.len()));
    }
    if let Some(mesh_obj) = root.get_mut("meshes").and_then(Value::as_array_mut).and_then(|ms| ms.get_mut(mesh_idx)).and_then(Value::as_object_mut) {
        if let Some(prims) = mesh_obj.get_mut("primitives").and_then(Value::as_array_mut) {
            for (p, targets) in prims.iter_mut().zip(prim_targets) {
                if let Some(po) = p.as_object_mut() { po.insert("targets".into(), json!(targets)); }
            }
        }
        mesh_obj.insert("weights".into(), json!(vec![0.0f32; CORE_MORPH_PRESETS.len()]));
        if let Some(eo) = mesh_obj.entry("extras").or_insert_with(|| Value::Object(Map::new())).as_object_mut() {
            eo.insert("targetNames".into(), json!(CORE_MORPH_PRESETS));
        }
    }
    Ok(())
}

pub(crate) fn build_expressions(root: &Value) -> Value {
    let mut morph_map: HashMap<String, Vec<Value>> = HashMap::new();
    if let (Some(nodes), Some(meshes)) = (root.get("nodes").and_then(Value::as_array), root.get("meshes").and_then(Value::as_array)) {
        for (n_idx, node) in nodes.iter().enumerate() {
            let Some(mesh) = node.get("mesh").and_then(Value::as_u64).and_then(|mi| meshes.get(mi as usize)) else { continue; };
            let min_targets = mesh.get("primitives").and_then(Value::as_array)
                .map(|ps| ps.iter().map(|p| p.get("targets").and_then(Value::as_array).map_or(0, Vec::len)).min().unwrap_or(0)).unwrap_or(0);
            if min_targets == 0 { continue; }
            if let Some(names) = mesh.get("extras").and_then(|e| e.get("targetNames")).and_then(Value::as_array) {
                for (t_idx, t_name) in names.iter().enumerate().take(min_targets) {
                    if let Some(s) = t_name.as_str() {
                        morph_map.entry(s.to_ascii_lowercase()).or_default().push(json!({ "node": n_idx, "index": t_idx, "weight": 1.0 }));
                    }
                }
            }
        }
    }
    let mut presets = Map::new();
    for &p in VRM1_EXPRESSION_PRESETS {
        if let Some(binds) = morph_map.get(&p.to_ascii_lowercase()).filter(|b| !b.is_empty()) {
            presets.insert(p.into(), json!({ "isBinary": false, "overrideBlink": "none", "overrideLookAt": "none", "overrideMouth": "none", "morphTargetBinds": binds }));
        }
    }
    json!({ "preset": presets })
}

pub(crate) fn validate_vrm_expressions_and_mtoon(root: &Value, node_count: usize, issues: &mut Vec<String>) {
    let (nodes, meshes) = (root.get("nodes").and_then(Value::as_array), root.get("meshes").and_then(Value::as_array));
    if let Some(exprs) = root.get("extensions").and_then(|e| e.get("VRMC_vrm")).and_then(|v| v.get("expressions")) {
        for group_key in ["preset", "custom"] {
            for (ename, expr) in exprs.get(group_key).and_then(Value::as_object).into_iter().flatten() {
                let Some(binds_val) = expr.get("morphTargetBinds") else { continue; };
                let Some(binds) = binds_val.as_array() else { issues.push(format!("expression '{ename}' morphTargetBinds is not an array")); continue; };
                if binds.is_empty() { issues.push(format!("expression '{ename}' has empty morphTargetBinds (VRMC_vrm requires minItems >= 1)")); continue; }
                for (bi, b) in binds.iter().enumerate() {
                    let Some(ni) = b.get("node").and_then(Value::as_u64).map(|v| v as usize) else { issues.push(format!("expression '{ename}' bind[{bi}] missing node")); continue; };
                    if ni >= node_count { issues.push(format!("expression '{ename}' bind[{bi}] node {ni} out of bounds")); continue; }
                    let Some(mesh) = nodes.and_then(|ns| ns.get(ni)).and_then(|n| n.get("mesh")).and_then(Value::as_u64).and_then(|mi| meshes.and_then(|ms| ms.get(mi as usize))) else {
                        issues.push(format!("expression '{ename}' bind[{bi}] node {ni} has no mesh")); continue;
                    };
                    let min_t = mesh.get("primitives").and_then(Value::as_array).map(|ps| ps.iter().map(|p| p.get("targets").and_then(Value::as_array).map_or(0, Vec::len)).min().unwrap_or(0)).unwrap_or(0);
                    let ti = b.get("index").and_then(Value::as_u64).map(|v| v as usize);
                    if ti.is_none_or(|t| t >= min_t) { issues.push(format!("expression '{ename}' bind[{bi}] target index {ti:?} out of bounds (targets={min_t})")); }
                    if b.get("weight").and_then(Value::as_f64).is_some_and(|w| !w.is_finite()) { issues.push(format!("expression '{ename}' bind[{bi}] non-finite weight")); }
                }
            }
        }
    }
    if let Some(mats) = root.get("materials").and_then(Value::as_array) {
        let (mut roles, mut sigs, mut mtoon_count) = (BTreeSet::new(), BTreeSet::new(), 0usize);
        for mat in mats {
            let Some(mt) = mat.get("extensions").and_then(|e| e.get("VRMC_materials_mtoon")) else { continue; };
            mtoon_count += 1;
            roles.insert(classify_mat_role(&canonical_mat_key(mat.get("name").and_then(Value::as_str).unwrap_or(""))));
            let mut sig = Vec::with_capacity(11);
            for k in ["shadeColorFactor", "outlineColorFactor", "parametricRimColorFactor"] {
                for v in mt.get(k).and_then(Value::as_array).into_iter().flatten().take(3) { sig.push((v.as_f64().unwrap_or(0.0) * 10000.0).round() as i32); }
            }
            for k in ["shadingToonyFactor", "shadingShiftFactor"] { sig.push((mt.get(k).and_then(Value::as_f64).unwrap_or(0.0) * 10000.0).round() as i32); }
            sigs.insert(sig);
        }
        if mtoon_count >= 2 && roles.len() >= 2 && sigs.len() <= 1 {
            issues.push(format!("all {mtoon_count} VRMC_materials_mtoon materials collapsed to identical fallback across distinct roles"));
        }
    }
}
