use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{json, Value};
use t2a_ir::{sanitize_entry_rel_path, sha256_hex};
use t2a_sandbox::{SandboxLaunchOptions, SandboxSession};
use t2a_types::{RendererMode, T2aError, T2aResult};

use crate::pipeline::PipelineRunRequest;
use crate::pipeline_types::ensure_not_cancelled;

#[path = "native_schema.rs"]
mod schema;

fn invalid(reason: impl Into<String>) -> T2aError {
    T2aError::Export(reason.into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Data {
    Index(usize),
    Floats(usize),
    Texture(usize),
    Uniform,
}

impl Data {
    fn len(self, bytes: usize) -> bool {
        match self {
            Data::Index(_) => bytes.is_multiple_of(12),
            Data::Texture(n) | Data::Floats(n) => bytes == n,
            Data::Uniform => bytes.is_multiple_of(4),
        }
    }
    fn validate(self, bytes: &[u8]) -> T2aResult<()> {
        if !self.len(bytes.len()) || bytes.is_empty() {
            return Err(invalid("native buffer layout mismatch"));
        }
        match self {
            Data::Index(n)
                if bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|x| u32::from_le_bytes(*x) as usize >= n) =>
            {
                Err(invalid("native triangle index out of range"))
            }
            Data::Floats(_)
                if bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|x| !f32::from_le_bytes(*x).is_finite()) =>
            {
                Err(invalid("nonfinite native vertex"))
            }
            _ => Ok(()),
        }
    }
}

struct Capture<'a> {
    session: &'a SandboxSession,
    dir: &'a Path,
    blobs: BTreeMap<u32, (String, usize, Data)>,
    written: BTreeSet<String>,
    size: usize,
}

impl Capture<'_> {
    fn put(&mut self, bytes: &[u8], ext: &str) -> T2aResult<String> {
        let path = format!("data/{}.{}", sha256_hex(bytes), ext);
        if self.written.insert(path.clone()) {
            self.size += bytes.len();
            if self.size > 2_000_000_000 {
                return Err(invalid("native capture exceeds two gigabytes"));
            }
            std::fs::write(self.dir.join(&path), bytes)?;
        }
        Ok(path)
    }

    async fn read(&mut self, blob: &Value, kind: Data) -> T2aResult<String> {
        let id = schema::number(&blob["id"])?;
        let n = schema::number(&blob["bytes"])? as usize;
        if !kind.len(n) {
            return Err(invalid("invalid native buffer layout"));
        }
        if let Some((path, count, prev)) = self.blobs.get(&id) {
            if n != *count || *prev != kind {
                return Err(invalid("inconsistent native buffer reuse"));
            }
            return Ok(path.clone());
        }
        let bytes = self.session.native_blob(id, n).await?;
        kind.validate(&bytes)?;
        let path = self.put(&bytes, "bin")?;
        self.blobs.insert(id, (path.clone(), n, kind));
        Ok(path)
    }

    async fn draw(&mut self, d: &mut Value) -> T2aResult<()> {
        let count = schema::number(&d["vertexCount"])? as usize;
        for stage in ["vs", "fs"] {
            let text = d[stage]
                .as_str()
                .ok_or_else(|| invalid("missing native shader"))?;
            if text.is_empty() || text.len() > 4 * 1024 * 1024 {
                return Err(invalid("invalid native shader length"));
            }
            d[stage] = Value::String(self.put(text.as_bytes(), "wgsl")?);
        }
        d["indices"] = Value::String(self.read(&d["indices"], Data::Index(count)).await?);
        for a in schema::items(d, "attributes")? {
            let width = schema::number(&a["width"])? as usize;
            let path = self
                .read(&a["data"], Data::Floats(count * width * 4))
                .await?;
            a["data"] = json!([path]);
        }
        for b in schema::items(d, "bindings")? {
            if b["kind"] == "uniform" {
                let path = self.read(&b["data"], Data::Uniform).await?;
                b["data"] = json!([path]);
            }
        }
        d["world"] = json!([d["world"]]);
        Ok(())
    }

    async fn frame(&mut self, index: usize, textures: &mut Value) -> T2aResult<Value> {
        self.blobs.clear();
        let mut f = self.session.native_frame(index).await?;
        if index == 0 {
            *textures = f["textures"].take();
            for tex in textures
                .as_array_mut()
                .ok_or_else(|| invalid("missing native texture list"))?
            {
                let w = schema::number(&tex["width"])? as usize;
                let h = schema::number(&tex["height"])? as usize;
                if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) {
                    return Err(invalid("invalid texture dimensions"));
                }
                let stride = match tex.get("format").map(Value::as_str) {
                    None | Some(Some("rg16float")) => 4,
                    Some(Some("rgba16float")) => 8,
                    _ => return Err(invalid("unsupported native texture format")),
                };
                tex["data"] = Value::String(
                    self.read(&tex["data"], Data::Texture(w * h * stride))
                        .await?,
                );
            }
        } else if f["textures"].as_array().is_some_and(|v| !v.is_empty()) {
            return Err(invalid("animated textures are not supported"));
        }
        let ids = schema::textures(textures)?;
        let mut seen = BTreeSet::new();
        for d in schema::items(&mut f, "draws")? {
            schema::validate_draw(d, &ids)?;
            if !seen.insert(d["id"].clone().to_string()) {
                return Err(invalid("duplicate native draw"));
            }
            self.draw(d).await?;
        }
        if seen.is_empty() {
            return Err(invalid("native capture contains no triangle draws"));
        }
        Ok(f)
    }
}

async fn record(
    session: &SandboxSession,
    request: &PipelineRunRequest,
    dir: &Path,
) -> T2aResult<Value> {
    let (times, looped) = session
        .motion_info()
        .await?
        .map(|m| (m.times, m.looped))
        .unwrap_or_else(|| (vec![0.], false));
    if times.is_empty()
        || times.len() > 121
        || times[0] != 0.
        || times.windows(2).any(|w| !w[1].is_finite() || w[1] <= w[0])
        || (looped && times.len() < 3)
    {
        return Err(invalid("invalid native key times"));
    }
    std::fs::create_dir_all(dir.join("data"))?;
    let mut cap = Capture {
        session,
        dir,
        blobs: BTreeMap::new(),
        written: BTreeSet::new(),
        size: 0,
    };
    let mut textures = Value::Null;
    let mut draws = Value::Null;
    let mut first = Value::Null;
    let mut orders: Vec<Vec<u32>> = Vec::new();
    for (i, time) in times.iter().enumerate() {
        ensure_not_cancelled(request.cancel_token.as_ref(), "material sampling")?;
        let frame = if looped && i + 1 == times.len() {
            orders.push(orders[0].clone());
            first.clone()
        } else {
            let mut f = cap.frame(i, &mut textures).await?;
            if f["time"].as_f64().map(|v| v as f32) != Some(*time) {
                return Err(invalid("native timestamp mismatch"));
            }
            orders.push(schema::order(&f)?);
            f["draws"].take()
        };
        if i == 0 {
            first = frame.clone();
            draws = frame
        } else {
            schema::merge(&mut draws, frame)?
        }
    }
    schema::collapse(&mut draws)?;
    Ok(
        json!({"version":1,"times":times,"looped":looped,"textures":textures,"draws":draws,"orders":orders,"bytes":cap.size}),
    )
}

pub async fn capture(request: &PipelineRunRequest, dir: &Path) -> T2aResult<Value> {
    let launch = SandboxLaunchOptions {
        width: request.capture_width,
        height: request.capture_height,
        renderer_mode: Some(RendererMode::WebgpuTsl),
        seed: request.options.seed,
        freeze_time_sec: request.options.freeze_time_sec,
        freeze_frame_index: request.options.freeze_frame_index,
        extra_files: request.extra_files.clone(),
        local_assets: request.local_assets.clone(),
        timeout_ms: 120_000,
        ..Default::default()
    };
    let entry = sanitize_entry_rel_path(Some(&request.entry_file));
    let session = SandboxSession::launch(&request.source_code, &entry, &launch).await?;
    let result = record(&session, request, dir).await;
    let closed = session.native_close().await;
    let _ = session.close().await;
    let manifest = result?;
    closed?;
    std::fs::write(
        dir.join("material.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_corrupt_native_buffers() {
        assert!(Data::Index(3)
            .validate(&[0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0])
            .is_ok());
        assert!(Data::Index(2)
            .validate(&[0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0])
            .is_err());
        assert!(Data::Index(2).validate(&[0; 8]).is_err());
        assert!(Data::Floats(4).validate(&f32::NAN.to_le_bytes()).is_err());
        assert!(Data::Floats(8).validate(&0f32.to_le_bytes()).is_err());
        assert!(Data::Texture(8).validate(&[0; 4]).is_err());
        assert!(Data::Uniform.validate(&[0; 3]).is_err());
    }

    #[test]
    fn only_animated_values_may_change_layout() {
        let rest = json!([{"indices":"a","world":[[1]],"vs":"v","fs":"f","attributes":[{"data":["p"]}],"bindings":[{"kind":"uniform","data":["u"]}]}]);
        for key in ["indices", "vs", "fs"] {
            let mut bad = rest.clone();
            bad[0][key] = json!("changed");
            assert!(schema::merge(&mut rest.clone(), bad).is_err());
        }
        let mut moved = rest.clone();
        moved[0]["attributes"][0]["data"][0] = json!("q");
        moved[0]["world"][0] = json!([2]);
        let mut dst = rest.clone();
        schema::merge(&mut dst, moved).unwrap();
        schema::merge(&mut dst, rest).unwrap();
        schema::collapse(&mut dst).unwrap();
        assert_eq!(dst[0]["attributes"][0]["data"], json!(["p", "q", "p"]));
        assert_eq!(dst[0]["bindings"][0]["data"], json!(["u"]));
        assert_eq!(dst[0]["world"], json!([[1], [2], [1]]));
        let frame = |order: Value| json!({"draws":[{},{}],"order":order});
        assert_eq!(schema::order(&frame(json!([1, 0]))).unwrap(), vec![1, 0]);
        for bad in [json!([1, 1]), json!([1, 2]), json!([0])] {
            assert!(schema::order(&frame(bad)).is_err());
        }
    }
}
