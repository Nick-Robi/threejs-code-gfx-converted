use std::collections::BTreeSet;

use serde_json::Value;
use t2a_types::T2aResult;

use super::invalid;

pub(super) fn number(v: &Value) -> T2aResult<u32> {
    v.as_u64()
        .and_then(|n| n.try_into().ok())
        .ok_or_else(|| invalid("expected unsigned native layout field"))
}
pub(super) fn items<'a>(v: &'a mut Value, key: &str) -> T2aResult<&'a mut Vec<Value>> {
    v.get_mut(key)
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid(format!("missing {key} array")))
}
fn list<'a>(v: &'a Value, key: &str) -> T2aResult<&'a [Value]> {
    v[key]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| invalid(format!("missing {key} array")))
}
fn one_of(v: &Value, key: &str, values: &[&str]) -> T2aResult<()> {
    if v[key].as_str().is_some_and(|s| values.contains(&s)) {
        Ok(())
    } else {
        Err(invalid(format!("unsupported native {key}")))
    }
}

pub(super) fn textures(v: &Value) -> T2aResult<BTreeSet<u32>> {
    let mut ids = BTreeSet::new();
    for t in v
        .as_array()
        .ok_or_else(|| invalid("missing texture table"))?
    {
        if !ids.insert(number(&t["id"])?)
            || !t["srgb"].is_boolean()
            || !(1..=16).contains(&number(&t["anisotropy"])?)
        {
            return Err(invalid("invalid texture declaration"));
        }
        for key in ["wrapS", "wrapT"] {
            one_of(t, key, &["repeat", "mirror-repeat", "clamp-to-edge"])?;
        }
        for key in ["min", "mag"] {
            one_of(t, key, &["linear", "nearest"])?;
        }
        one_of(t, "mipmap", &["linear", "nearest", "none"])?;
    }
    Ok(ids)
}

pub(super) fn validate_draw(d: &Value, ids: &BTreeSet<u32>) -> T2aResult<()> {
    for k in ["id", "component"] {
        let name = d[k].as_str().ok_or_else(|| invalid("missing native ID"))?;
        if name.is_empty()
            || name.len() > 80
            || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            return Err(invalid("invalid native ID"));
        }
    }
    one_of(d, "cull", &["none", "front", "back"])?;
    one_of(d, "frontFace", &["ccw", "cw"])?;
    if !d["name"].is_string()
        || ["transparent", "depthWrite", "depthTest"]
            .iter()
            .any(|k| !d[*k].is_boolean())
    {
        return Err(invalid("invalid native render state"));
    }
    let world = list(d, "world")?;
    if world.len() != 16
        || !world
            .iter()
            .all(|n| n.as_f64().is_some_and(|x| (x as f32).is_finite()))
    {
        return Err(invalid("invalid native world transform"));
    }
    if !(1..=32_000_000).contains(&number(&d["vertexCount"])?) {
        return Err(invalid("invalid native vertex count"));
    }
    let mut locations = BTreeSet::new();
    for attr in list(d, "attributes")? {
        let loc = number(&attr["location"])?;
        if !locations.insert(loc)
            || loc >= 16
            || !(1..=4).contains(&number(&attr["width"])?)
            || !attr["name"].is_string()
        {
            return Err(invalid("invalid native vertex attribute"));
        }
    }
    let mut slots = BTreeSet::new();
    for b in list(d, "bindings")? {
        let group = number(&b["group"])?;
        let index = number(&b["binding"])?;
        if group >= 4
            || index >= 1000
            || !slots.insert((group, index))
            || !(1..=3).contains(&number(&b["visibility"])?)
            || !b["name"].is_string()
        {
            return Err(invalid("invalid native binding"));
        }
        match b["kind"].as_str() {
            Some("uniform") => {
                let bytes = number(&b["data"]["bytes"])?;
                if !(4..=65536).contains(&bytes) {
                    return Err(invalid("invalid uniform block length"));
                }
                for f in list(b, "fields")? {
                    let offset = number(&f["offset"])?;
                    let size = number(&f["size"])?;
                    if !f["name"].is_string()
                        || size == 0
                        || offset % 4 != 0
                        || size % 4 != 0
                        || offset.saturating_add(size) > bytes
                    {
                        return Err(invalid("uniform field exceeds native buffer"));
                    }
                }
            }
            Some("sampler" | "texture") if ids.contains(&number(&b["texture"])?) => {}
            _ => return Err(invalid("unknown native shader resource")),
        }
    }
    Ok(())
}

fn pair<'a>(
    a: &'a mut Value,
    b: &'a mut Value,
) -> T2aResult<impl Iterator<Item = (&'a mut Value, &'a mut Value)>> {
    let left = a
        .as_array_mut()
        .ok_or_else(|| invalid("missing frame layout"))?;
    let right = b
        .as_array_mut()
        .ok_or_else(|| invalid("missing frame layout"))?;
    if left.len() != right.len() {
        return Err(invalid("changed native draw layout"));
    }
    Ok(left.iter_mut().zip(right))
}
fn append(a: &mut Value, b: &mut Value, key: &str) -> T2aResult<()> {
    let new = b[key]
        .as_array()
        .and_then(|t| t.first())
        .cloned()
        .ok_or_else(|| invalid("incomplete native frame"))?;
    let dst = items(a, key)?;
    dst.push(new);
    b[key] = a[key].clone();
    Ok(())
}
pub(super) fn merge(dst: &mut Value, mut next: Value) -> T2aResult<()> {
    for (a, b) in pair(dst, &mut next)? {
        append(a, b, "world")?;
        for key in ["attributes", "bindings"] {
            for (x, y) in pair(&mut a[key], &mut b[key])? {
                if key == "attributes" || x["kind"] == "uniform" {
                    append(x, y, "data")?;
                }
            }
        }
        if a != b {
            return Err(invalid(
                "native shaders, topology, or resource layout changed between samples",
            ));
        }
    }
    Ok(())
}

pub(super) fn collapse(draws: &mut Value) -> T2aResult<()> {
    for d in draws
        .as_array_mut()
        .ok_or_else(|| invalid("missing draw list"))?
    {
        for key in ["attributes", "bindings"] {
            for field in items(d, key)? {
                if key == "attributes" || field["kind"] == "uniform" {
                    let data = items(field, "data")?;
                    if data.windows(2).all(|s| s[0] == s[1]) {
                        data.truncate(1);
                    }
                }
            }
        }
    }
    Ok(())
}

pub(super) fn order(frame: &Value) -> T2aResult<Vec<u32>> {
    let n = list(frame, "draws")?.len();
    let order = list(frame, "order")?
        .iter()
        .map(number)
        .collect::<T2aResult<Vec<_>>>()?;
    if order.len() != n
        || order.iter().any(|&i| i as usize >= n)
        || order.iter().collect::<BTreeSet<_>>().len() != n
    {
        return Err(invalid("invalid native pass permutation"));
    }
    Ok(order)
}
