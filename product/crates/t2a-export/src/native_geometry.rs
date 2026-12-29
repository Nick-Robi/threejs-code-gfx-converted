use std::collections::{BTreeMap, BTreeSet};

use glam::{DMat4, Vec3};
use serde_json::{json, Value};
use t2a_types::T2aResult;

use super::{array, error};

fn id(v: &Value) -> T2aResult<&str> {
    v.as_str()
        .ok_or_else(|| error("invalid component or native resource name"))
}

fn check_transform(world: &Value) -> T2aResult<()> {
    let values: [f64; 16] = serde_json::from_value(world.clone())?;
    let m = DMat4::from_cols_array(&values);
    let [x, y, z] = [m.x_axis, m.y_axis, m.z_axis].map(|v| v.truncate().normalize_or_zero());
    if !m.is_finite()
        || m.row(3) != glam::DVec4::W
        || [x.dot(y), y.dot(z), z.dot(x)]
            .iter()
            .any(|v| v.abs() > 1e-6)
    {
        return Err(error(
            "raw component transform is not decomposable to TRS, use convert for a baked fallback",
        ));
    }
    Ok(())
}

fn acceptable(name: &str, bytes: &[u8]) -> bool {
    match name {
        "normal" => bytes.as_chunks::<12>().0.iter().all(|v| {
            let w = v.as_chunks::<4>().0;
            let [x, y, z] = [w[0], w[1], w[2]];
            let normal = Vec3::new(
                f32::from_le_bytes(x),
                f32::from_le_bytes(y),
                f32::from_le_bytes(z),
            );
            (normal.length() - 1.0).abs() <= 1e-4
        }),
        "color" => bytes
            .as_chunks::<4>()
            .0
            .iter()
            .all(|v| (0.0..=1.0).contains(&f32::from_le_bytes(*v))),
        _ => true,
    }
}

struct Geometry<'a> {
    bin: &'a [u8],
    files: &'a Value,
    views: &'a mut Vec<Value>,
    accessors: Vec<Value>,
    cache: BTreeMap<(String, u32), usize>,
}

impl Geometry<'_> {
    fn accessor(&mut self, path: &str, width: u32) -> T2aResult<usize> {
        let key = (path.to_owned(), width);
        if let Some(&index) = self.cache.get(&key) {
            return Ok(index);
        }
        let view = self.files[path]
            .as_u64()
            .ok_or_else(|| error("unresolved draw buffer"))? as usize;
        let v = &mut self.views[view];
        let offset = v["byteOffset"]
            .as_u64()
            .ok_or_else(|| error("bad offset"))? as usize;
        let len = v["byteLength"]
            .as_u64()
            .ok_or_else(|| error("bad length"))? as usize;
        let bytes = self
            .bin
            .get(offset..offset + len)
            .ok_or_else(|| error("out of range geometry"))?;
        let stride = 4 * width.max(1) as usize;
        if !len.is_multiple_of(stride) {
            return Err(error("misaligned vertex attribute"));
        }
        let kind = match width {
            0 | 1 => "SCALAR",
            2 => "VEC2",
            3 => "VEC3",
            4 => "VEC4",
            _ => return Err(error("invalid vertex attribute width")),
        };
        let target = if width == 0 { 34963 } else { 34962 };
        if !v["target"].is_null() && v["target"] != target {
            return Err(error("conflicting index and attribute storage"));
        }
        v["target"] = json!(target);
        let mut data = json!({"bufferView":view,"count":len/stride,"componentType":if width==0{5125}else{5126},"type":kind});
        if width == 3 {
            let mut lo = [f32::INFINITY; 3];
            let mut hi = [f32::NEG_INFINITY; 3];
            for (i, word) in bytes.as_chunks::<4>().0.iter().enumerate() {
                let x = f32::from_le_bytes(*word);
                lo[i % 3] = lo[i % 3].min(x);
                hi[i % 3] = hi[i % 3].max(x);
            }
            data["min"] = json!(lo);
            data["max"] = json!(hi);
        }
        let index = self.accessors.len();
        self.accessors.push(data);
        self.cache.insert(key, index);
        Ok(index)
    }

    fn primitive(&mut self, d: &Value) -> T2aResult<Value> {
        let indices = self.accessor(id(&d["indices"])?, 0)?;
        let mut attributes = json!({});
        let mut names = json!({});
        for attr in array(d, "attributes")? {
            let path = id(&attr["data"][0])?;
            let width = attr["width"]
                .as_u64()
                .ok_or_else(|| error("missing attribute width"))? as u32;
            let index = self.accessor(path, width)?;
            let view = &self.views[self.accessors[index]["bufferView"]
                .as_u64()
                .ok_or_else(|| error("missing view"))? as usize];
            let offset = view["byteOffset"]
                .as_u64()
                .ok_or_else(|| error("bad offset"))? as usize;
            let length = view["byteLength"]
                .as_u64()
                .ok_or_else(|| error("bad length"))? as usize;
            let name = id(&attr["name"])?;
            let valid = acceptable(name, &self.bin[offset..offset + length]);
            let semantic = match (name, width) {
                ("position", 3) => "POSITION".into(),
                ("normal", 3) if valid => "NORMAL".into(),
                ("uv", 2) => "TEXCOORD_0".into(),
                ("color", 3 | 4) if valid => "COLOR_0".into(),
                _ => format!(
                    "_T2A_{}",
                    attr["location"]
                        .as_u64()
                        .ok_or_else(|| error("missing attribute location"))?
                ),
            };
            if !attributes[&semantic].is_null() {
                return Err(error("duplicate attribute semantic"));
            }
            attributes[&semantic] = json!(index);
            names[&semantic] = attr["name"].clone();
        }
        if attributes["POSITION"].is_null() {
            return Err(error(
                "raw GLB needs a position attribute, use convert with a baked fallback",
            ));
        }
        Ok(json!({"attributes":attributes,"indices":indices,"extras":{"sourceAttributes":names}}))
    }
}

pub(super) fn populate(
    root: &mut Value,
    files: &Value,
    bin: &[u8],
    manifest: &Value,
) -> T2aResult<()> {
    let mut geometry = Geometry {
        bin,
        files,
        views: root["bufferViews"]
            .as_array_mut()
            .ok_or_else(|| error("missing buffer views"))?,
        accessors: Vec::new(),
        cache: BTreeMap::new(),
    };
    let mut nodes = Vec::new();
    let mut meshes: Vec<Value> = Vec::new();
    let mut components = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for d in array(manifest, "draws")? {
        check_transform(&d["world"][0])?;
        let component = id(&d["component"])?;
        let index = *components.entry(component).or_insert_with(|| {
            let n = nodes.len();
            nodes.push(json!({
                "name":d["name"],"matrix":d["world"][0],"mesh":n,"extras":{"component":component}
            }));
            meshes.push(json!({"name":d["name"],"primitives":[]}));
            n
        });
        let primitive = geometry.primitive(d)?;
        if seen.insert((index, primitive.to_string())) {
            meshes[index]["primitives"]
                .as_array_mut()
                .ok_or_else(|| error("invalid primitive list"))?
                .push(primitive);
        }
    }
    if nodes.is_empty() {
        return Err(error("missing native components"));
    }
    root["accessors"] = Value::Array(geometry.accessors);
    root["meshes"] = Value::Array(meshes);
    root["scene"] = json!(0);
    root["scenes"] = json!([{"nodes":(0..nodes.len()).collect::<Vec<_>>()}]);
    root["nodes"] = Value::Array(nodes);
    Ok(())
}
