use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::{json, Map, Value};
use t2a_types::{T2aError, T2aResult};

use crate::glb_lod_prune::triangle_is_non_degenerate;
use crate::lod_glb_io::{AttrData, LodDoc};

const SIMPLIFIER_NODE_PREFIX: &str = "t2a_lod_p";

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PrimGeom {
    pub(crate) attrs: Vec<AttrData>,
    pub(crate) indices: Vec<u32>,
}

pub(crate) struct PrimSlot {
    pub(crate) mesh: usize,
    pub(crate) prim: usize,
    pub(crate) source: PrimGeom,
}

impl PrimGeom {
    pub(crate) fn vertex_count(&self) -> usize {
        self.attrs.first().map_or(0, AttrData::count)
    }

    pub(crate) fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    fn attr(&self, name: &str) -> Option<&AttrData> {
        self.attrs.iter().find(|a| a.name == name)
    }

    pub(crate) fn positions(&self) -> Option<Vec<[f32; 3]>> {
        self.attr("POSITION")?.f32_rows::<3>()
    }

    pub(crate) fn uv0(&self) -> Option<Vec<[f32; 2]>> {
        self.attr("TEXCOORD_0")?.f32_rows::<2>()
    }

    fn is_consistent(&self) -> bool {
        let count = self.vertex_count();
        count > 0
            && !self.indices.is_empty()
            && self.indices.len().is_multiple_of(3)
            && self.attrs.iter().all(|a| a.count() == count)
            && self.indices.iter().all(|&i| (i as usize) < count)
            && self.positions().is_some()
    }
}

fn collect_texcoord_sets(val: &Value, out: &mut BTreeSet<u64>) {
    match val {
        Value::Object(map) => {
            for (key, child) in map {
                match child.as_u64().filter(|_| key == "texCoord") {
                    Some(set) => {
                        out.insert(set);
                    }
                    None => collect_texcoord_sets(child, out),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect_texcoord_sets(item, out)),
        _ => {}
    }
}

fn attribute_is_kept(name: &str, used_texcoords: &BTreeSet<u64>) -> bool {
    match name.strip_prefix("TEXCOORD_").and_then(|n| n.parse::<u64>().ok()) {
        Some(set) => used_texcoords.contains(&set),
        None => true,
    }
}

fn read_prim_geom(doc: &LodDoc, prim: &Value, used_texcoords: &BTreeSet<u64>) -> Option<PrimGeom> {
    if prim.get("mode").and_then(Value::as_u64).unwrap_or(4) != 4 || prim.get("targets").is_some() {
        return None;
    }
    let mut attrs = Vec::new();
    for (name, acc) in prim.get("attributes")?.as_object()? {
        if attribute_is_kept(name, used_texcoords) {
            attrs.push(doc.read_accessor(name, acc.as_u64()? as usize)?);
        }
    }
    let indices = match prim.get("indices").and_then(Value::as_u64) {
        Some(acc) => doc.read_indices(acc as usize)?,
        None => (0..attrs.first()?.count() as u32).collect(),
    };
    let geom = PrimGeom { attrs, indices };
    geom.is_consistent().then_some(geom)
}

pub(crate) fn collect_prim_slots(doc: &LodDoc) -> Vec<PrimSlot> {
    let materials = doc.array("materials");
    let mut slots = Vec::new();
    for (mesh_idx, mesh) in doc.array("meshes").iter().enumerate() {
        let prims = mesh.get("primitives").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        for (prim_idx, prim) in prims.iter().enumerate() {
            let mut used_texcoords = BTreeSet::from([0u64]);
            let material = prim.get("material").and_then(Value::as_u64).and_then(|m| materials.get(m as usize));
            if let Some(material) = material {
                collect_texcoord_sets(material, &mut used_texcoords);
            }
            if let Some(source) = read_prim_geom(doc, prim, &used_texcoords) {
                slots.push(PrimSlot { mesh: mesh_idx, prim: prim_idx, source });
            }
        }
    }
    slots
}

fn position_bounds(attr: &AttrData) -> Option<(Value, Value)> {
    if attr.name != "POSITION" {
        return None;
    }
    let rows = attr.f32_rows::<3>()?;
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for row in &rows {
        for axis in 0..3 {
            min[axis] = min[axis].min(row[axis]);
            max[axis] = max[axis].max(row[axis]);
        }
    }
    (!rows.is_empty()).then(|| (json!(min), json!(max)))
}

fn index_attr(indices: &[u32], vertex_count: usize) -> AttrData {
    let wide = vertex_count > usize::from(u16::MAX);
    let data = if wide {
        indices.iter().flat_map(|i| i.to_le_bytes()).collect()
    } else {
        indices.iter().flat_map(|&i| (i as u16).to_le_bytes()).collect()
    };
    AttrData {
        name: "indices".to_string(),
        comp_type: if wide { 5125 } else { 5123 },
        kind: "SCALAR".to_string(),
        normalized: false,
        elem_size: if wide { 4 } else { 2 },
        data,
    }
}

fn push_prim_accessors(doc: &mut LodDoc, geom: &PrimGeom) -> (Map<String, Value>, usize) {
    let mut attributes = Map::new();
    for attr in &geom.attrs {
        let acc = doc.push_accessor(attr, 34962, position_bounds(attr));
        attributes.insert(attr.name.clone(), json!(acc));
    }
    let indices = doc.push_accessor(&index_attr(&geom.indices, geom.vertex_count()), 34963, None);
    (attributes, indices)
}

pub(crate) fn apply_prim_geometry(doc: &mut LodDoc, mesh: usize, prim: usize, geom: &PrimGeom) {
    let (attributes, indices) = push_prim_accessors(doc, geom);
    if let Some(target) = doc
        .root
        .get_mut("meshes")
        .and_then(|m| m.get_mut(mesh))
        .and_then(|m| m.get_mut("primitives"))
        .and_then(|p| p.get_mut(prim))
    {
        target["attributes"] = Value::Object(attributes);
        target["indices"] = json!(indices);
    }
}

fn push_json(list: &mut Value, item: Value) {
    if let Some(arr) = list.as_array_mut() {
        arr.push(item);
    }
}

pub(crate) fn build_simplifier_input(slots: &[PrimSlot], protected: &[Vec<bool>]) -> T2aResult<Option<Vec<u8>>> {
    let mut doc = LodDoc {
        root: json!({
            "asset": { "version": "2.0" },
            "scene": 0,
            "scenes": [{ "nodes": [] }],
            "nodes": [],
            "meshes": [],
            "materials": [],
            "buffers": [{ "byteLength": 0 }],
        }),
        bin: Vec::new(),
    };
    for (slot_idx, slot) in slots.iter().enumerate() {
        let free: Vec<u32> = slot
            .source
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .zip(&protected[slot_idx])
            .filter(|(_, &locked)| !locked)
            .flat_map(|(tri, _)| tri.iter().copied())
            .collect();
        if free.is_empty() {
            continue;
        }
        let free_geom = PrimGeom { attrs: slot.source.attrs.clone(), indices: free };
        let (attributes, indices) = push_prim_accessors(&mut doc, &free_geom);
        let entry = doc.array("nodes").len();
        for (key, item) in [
            ("materials", json!({ "name": format!("t2a_lod_m{slot_idx}") })),
            ("meshes", json!({ "primitives": [{ "attributes": attributes, "indices": indices, "material": entry, "mode": 4 }] })),
            ("nodes", json!({ "name": format!("{SIMPLIFIER_NODE_PREFIX}{slot_idx}"), "mesh": entry })),
        ] {
            push_json(&mut doc.root[key], item);
        }
        push_json(&mut doc.root["scenes"][0]["nodes"], json!(entry));
    }
    if doc.array("nodes").is_empty() {
        return Ok(None);
    }
    doc.encode().map(Some)
}

pub(crate) fn read_simplifier_output(bytes: &[u8]) -> T2aResult<BTreeMap<usize, PrimGeom>> {
    let doc = LodDoc::parse(bytes)?;
    let every_texcoord: BTreeSet<u64> = (0..8).collect();
    let mut out = BTreeMap::new();
    for node in doc.array("nodes") {
        let slot_idx = node
            .get("name")
            .and_then(Value::as_str)
            .and_then(|name| name.strip_prefix(SIMPLIFIER_NODE_PREFIX))
            .and_then(|tail| tail.parse::<usize>().ok());
        let prims = node
            .get("mesh")
            .and_then(Value::as_u64)
            .and_then(|m| doc.array("meshes").get(m as usize))
            .and_then(|m| m.get("primitives"))
            .and_then(Value::as_array);
        let (Some(slot_idx), Some([prim])) = (slot_idx, prims.map(Vec::as_slice)) else {
            continue;
        };
        if let Some(geom) = read_prim_geom(&doc, prim, &every_texcoord) {
            out.insert(slot_idx, geom);
        }
    }
    if out.is_empty() {
        return Err(T2aError::Export("gltfpack LOD output holds no recognisable simplified mesh".to_string()));
    }
    Ok(out)
}

struct VertexWelder<'a> {
    layout: &'a [AttrData],
    out: Vec<AttrData>,
    seen: HashMap<Vec<u8>, u32>,
    indices: Vec<u32>,
}

impl<'a> VertexWelder<'a> {
    fn new(layout: &'a [AttrData]) -> Self {
        let out = layout.iter().map(|a| AttrData { data: Vec::new(), ..a.clone() }).collect();
        Self { layout, out, seen: HashMap::new(), indices: Vec::new() }
    }

    fn push_vertex(&mut self, attrs: &[&AttrData], vertex: usize) {
        let mut key = Vec::new();
        for attr in attrs {
            key.extend_from_slice(&attr.data[vertex * attr.elem_size..(vertex + 1) * attr.elem_size]);
        }
        let next = self.seen.len() as u32;
        let idx = *self.seen.entry(key).or_insert_with_key(|bytes| {
            let mut cursor = 0usize;
            for dst in &mut self.out {
                dst.data.extend_from_slice(&bytes[cursor..cursor + dst.elem_size]);
                cursor += dst.elem_size;
            }
            next
        });
        self.indices.push(idx);
    }

    fn push_triangles(&mut self, geom: &PrimGeom, keep: impl Fn(usize) -> bool) -> bool {
        let Some(attrs) = self
            .layout
            .iter()
            .map(|want| geom.attrs.iter().find(|have| have.same_layout(want)))
            .collect::<Option<Vec<&AttrData>>>()
        else {
            return false;
        };
        for (tri_idx, tri) in geom.indices.as_chunks::<3>().0.iter().enumerate() {
            if keep(tri_idx) {
                tri.iter().for_each(|&v| self.push_vertex(&attrs, v as usize));
            }
        }
        true
    }
}

pub(crate) fn merge_with_protected(source: &PrimGeom, protected: &[bool], simplified: Option<&PrimGeom>) -> Option<PrimGeom> {
    let mut welder = VertexWelder::new(&source.attrs);
    if let Some(simplified) = simplified {
        let pos: Vec<[f64; 3]> = simplified.positions()?.iter().map(|p| p.map(f64::from)).collect();
        let tris = &simplified.indices;
        let solid = |t: usize| {
            let (a, b, c) = (tris[t * 3] as usize, tris[t * 3 + 1] as usize, tris[t * 3 + 2] as usize);
            a != b && b != c && c != a && triangle_is_non_degenerate(pos[a], pos[b], pos[c])
        };
        if !welder.push_triangles(simplified, solid) {
            return None;
        }
    }
    welder.push_triangles(source, |t| protected[t]);
    let merged = PrimGeom { attrs: welder.out, indices: welder.indices };
    merged.is_consistent().then_some(merged)
}
