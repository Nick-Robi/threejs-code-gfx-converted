use std::collections::{BTreeSet, HashMap};

use glam::{Mat4, Vec3};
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
        let excluded = feature(&combined).is_some() || ["hair", "hat", "beret", "headwear", "cap", "ribbon", "ear", "auricle", "concha", "tragus", "iris", "sclera", "lash", "brow", "lip", "cupid", "skirt", "coat", "shoe", "boot", "pouch", "leg", "arm", "hand", "foot", "digit", "palm"]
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

#[derive(Clone, Copy, PartialEq)]
enum Part { Face, White, Eye, Lash, Crease, Lid, Brow, Mouth }

fn feature(name: &str) -> Option<Part> {
    let has = |keys: &[&str]| keys.iter().any(|k| name.contains(k));
    if has(&["eyelet", "hair", "headwear", "eyewear", "eyeglass"]) { return None; }
    Some(if has(&["brow"]) { Part::Brow } else if has(&["lash"]) { Part::Lash }
        else if has(&["lidcrease"]) { Part::Crease } else if has(&["eyelid","upperlid","lowerlid"]) { Part::Lid }
        else if has(&["sclera"]) { Part::White } else if has(&["iris","pupil","cornea","eye","highlight"]) { Part::Eye }
        else if has(&["lip","cupid","mouth"]) && !has(&["clip"]) { Part::Mouth } else { return None })
}

struct Face { lo: Vec3, hi: Vec3, eyes: [glam::Vec4; 2] }

impl Face {
    fn delta(&self, preset: &str, part: Part, p: Vec3) -> Vec3 {
        if preset == "neutral" { return Vec3::ZERO; }
        let mid = (self.lo + self.hi) * 0.5;
        let size = (self.hi - self.lo).max(Vec3::splat(1e-4));
        let x = (p.x - mid.x) * 2.0 / size.x;
        let y = (p.y - self.lo.y) / size.y;
        let amp = size.y.clamp(0.02, 0.30);
        let front = if size.z <= 1e-4 { 1.0 } else { ((p.z - mid.z) * 4.0 / size.z).clamp(0.0, 1.0) };
        let eye = self.eyes[usize::from(x < 0.0)];
        let u = ((p.x - mid.x).abs() - eye.x) / eye.z;
        let v = (p.y - eye.y) / eye.w;
        let g = |a: f32, b: f32| (-a*a - b*b).exp();
        let socket = front * g(0.8*u, 0.55*v);
        if preset.starts_with("blink") {
            if (preset == "blinkLeft" && x < 0.0) || (preset == "blinkRight" && x >= 0.0) { return Vec3::ZERO; }
            let arc = (1.0 - u*u).max(0.0);
            let seam = eye.y + eye.w * (0.20*u - 0.24*arc);
            let dy = seam - p.y;
            let lid = front * (1.0 - (u.abs()-0.70).max(0.0)*1.45).max(0.0) * (1.0 - (v.abs()-1.0).max(0.0)*0.80).max(0.0);
            let (rise, lift) = match part {
                Part::Eye | Part::White => (dy * 0.65, (self.hi.z - 0.22*amp - p.z).min(-0.075*amp)),
                Part::Lash => (dy * 0.97, 0.020*amp*arc + 0.001),
                Part::Lid => (dy * 0.98, 0.015*amp*arc),
                Part::Crease => (dy * 0.65, 0.012*amp*arc),
                Part::Brow => (-eye.w * 0.08, 0.001),
                Part::Face => (dy * 0.94 * lid, amp * 0.012 * lid),
                Part::Mouth => (0.0, 0.0),
            };
            return Vec3::new(0.0, rise, lift);
        }
        let mo = front * g(x/0.30, (y-0.16)/0.11);
        let mc = front * g((x.abs()-0.24)/0.16, (y-0.17)/0.10);
        let cheek = front * g((x.abs()-0.48)/0.24, (y-0.30)/0.14);
        let jaw = front * ((0.24-y)/0.24).clamp(0.0,1.0) * g(x/0.52, (y-0.12)/0.16);
        let (width, opening, forward, smile, raise) = match preset {
            "happy" => (0.014, 0.0, 0.0, 0.024, 0.009),
            "aa" => (0.0, 0.042, -0.010, 0.0, 0.003),
            "ih" => (0.022, 0.014, 0.004, 0.0, 0.002),
            "ou" => (-0.022, 0.024, 0.024, 0.0, -0.002),
            "ee" => (0.026, 0.018, 0.0, 0.008, 0.004),
            "oh" => (-0.014, 0.036, 0.018, 0.0, 0.005),
            _ => return Vec3::ZERO,
        };
        let spread = if width < 0.0 { x*mo } else { (x*10.0).clamp(-1.0,1.0)*mc };
        Vec3::new(width*spread, smile*(mc + 0.65*cheek) + raise*socket - opening*(mo + 0.60*jaw), forward*mo + smile*0.5*cheek) * amp
    }
}

fn bounds(pts: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    pts.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo,hi),p| (lo.min(p),hi.max(p)))
}

pub(crate) fn synthesize_vrm_face_morphs(root: &mut Value, bin: &mut Vec<u8>, doc: &gltf::Document) -> Result<(), String> {
    let Some(head) = find_face_mesh_index(root) else { return Ok(()) };
    fn visit(node: gltf::Node<'_>, parent: Mat4, worlds: &mut [Mat4]) {
        let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        worlds[node.index()] = world;
        for child in node.children() { visit(child, world, worlds); }
    }
    let mut worlds = vec![Mat4::IDENTITY; doc.nodes().len()];
    for scene in doc.scenes() { for node in scene.nodes() { visit(node, Mat4::IDENTITY, &mut worlds); } }
    let mut parts = std::collections::BTreeMap::new();
    for node in doc.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        let name = format!("{} {}", node.name().unwrap_or(""), mesh.name().unwrap_or("")).to_ascii_lowercase();
        let Some(part) = (if mesh.index() == head { Some(Part::Face) } else { feature(&name) }) else { continue };
        let world = worlds[node.index()];
        let mut prims = Vec::new();
        for prim in mesh.primitives() {
            let acc = prim.get(&gltf::Semantic::Positions).ok_or("missing face POSITION")?;
            if acc.data_type() != gltf::accessor::DataType::F32 || acc.dimensions() != gltf::accessor::Dimensions::Vec3 {
                return Err("face POSITION must be F32 VEC3".into());
            }
            let pos = prim.reader(|_| Some(bin.as_slice())).read_positions().ok_or("unreadable face POSITION")?;
            let pts: Vec<_> = pos.map(|p| world.transform_point3(Vec3::from_array(p))).collect();
            if pts.is_empty() || pts.iter().any(|p| !p.is_finite()) { return Err("invalid face POSITION".into()); }
            prims.push(pts);
        }
        parts.insert(mesh.index(), (part, world.inverse(), prims));
    }
    let (lo,hi) = bounds(parts.get(&head).ok_or("missing face mesh")?.2.iter().flatten().copied());
    let cx = (lo.x + hi.x) * 0.5;
    let eyes = [false,true].map(|right| {
        for kind in [Part::White, Part::Eye] {
            let (a,b) = bounds(parts.values().filter(|v| v.0 == kind).flat_map(|v| v.2.iter().flatten()).copied().filter(|p| (p.x < cx) == right));
            if b.x > a.x && b.y > a.y { return glam::Vec4::new(((a.x+b.x)*0.5-cx).abs(), (a.y+b.y)*0.5, (b.x-a.x)*0.5, (b.y-a.y)*0.5); }
        }
        let size = (hi-lo).max(Vec3::splat(0.001));
        glam::Vec4::new(0.20*size.x,lo.y+0.42*size.y,0.15*size.x,0.07*size.y)
    });
    let face = Face { lo,hi,eyes };
    for (mi,(part,inverse,prims)) in parts {
        if root["meshes"][mi]["primitives"][0]["targets"].as_array().is_some_and(|t| !t.is_empty()) { continue; }
        let (min,max) = bounds(prims.iter().flatten().copied());
        let names: Vec<_> = CORE_MORPH_PRESETS.iter().copied().filter(|&key| match key {
            "neutral" => part == Part::Face,
            "blink" | "blinkLeft" | "blinkRight" => part != Part::Mouth && (key != "blinkLeft" || max.x >= cx) && (key != "blinkRight" || min.x < cx),
            _ => true,
        }).collect();
        for (pi,pts) in prims.iter().enumerate() {
            let mut targets = Vec::new();
            for preset in &names {
                let offset = bin.len();
                let (mut min,mut max) = (Vec3::INFINITY,Vec3::NEG_INFINITY);
                for &p in pts {
                    let d = inverse.transform_vector3(face.delta(preset,part,p));
                    if !d.is_finite() { return Err("non-finite morph delta".into()); }
                    min = min.min(d); max = max.max(d);
                    for f in d.to_array() { bin.extend_from_slice(&f.to_le_bytes()); }
                }
                let views = root["bufferViews"].as_array_mut().ok_or("missing bufferViews")?;
                let view = views.len();
                views.push(json!({"buffer":0, "byteOffset":offset, "byteLength":pts.len()*12, "target":34962}));
                let accs = root["accessors"].as_array_mut().ok_or("missing accessors")?;
                targets.push(json!({"POSITION":accs.len()}));
                accs.push(json!({"bufferView":view, "componentType":5126, "count":pts.len(), "type":"VEC3", "min":min, "max":max}));
            }
            root["meshes"][mi]["primitives"][pi]["targets"] = json!(targets);
        }
        root["meshes"][mi]["weights"] = json!(vec![0.0; names.len()]);
        root["meshes"][mi]["extras"]["targetNames"] = json!(names);
    }
    root["buffers"][0]["byteLength"] = json!(bin.len());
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
