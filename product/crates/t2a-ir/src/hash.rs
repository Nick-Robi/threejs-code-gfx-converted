use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};
use sha2::{Digest, Sha256};
use t2a_types::{ConversionOptions, RendererMode, SourceInputKind, T2aError, T2aResult};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeHashInput {
    pub source_hash: String,
    pub entry_file: String,
    pub source_kind: SourceInputKind,
    pub renderer_mode: RendererMode,
    pub freeze_time_sec: f64,
    pub freeze_frame_index: u32,
    pub seed: i64,
    pub options: ConversionOptions,
    pub three_version: String,
    pub compiler_version: String,
}

fn normalize_value(value: &Value) -> T2aResult<Value> {
    match value {
        Value::Null | Value::Bool(_) | Value::String(_) => Ok(value.clone()),
        Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                if !f.is_finite() {
                    return Err(T2aError::Validation(format!(
                        "non-finite number in canonical JSON: {n}"
                    )));
                }
                if f == 0.0 && n.is_f64() {
                    return Ok(Value::Number(Number::from(0)));
                }
            }
            Ok(Value::Number(n.clone()))
        }
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(normalize_value(item)?);
            }
            Ok(Value::Array(out))
        }
        Value::Object(map) => {
            let mut sorted: BTreeMap<&str, Value> = BTreeMap::new();
            for (k, v) in map {
                sorted.insert(k.as_str(), normalize_value(v)?);
            }
            let mut out = Map::with_capacity(sorted.len());
            for (k, v) in sorted {
                out.insert(k.to_string(), v);
            }
            Ok(Value::Object(out))
        }
    }
}

pub fn canonicalize_json(value: &Value) -> T2aResult<String> {
    let normalized = normalize_value(value)?;
    Ok(serde_json::to_string(&normalized)?)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn normalize_source_newlines(source_code: &str) -> String {
    source_code.replace("\r\n", "\n").replace('\r', "\n")
}

pub fn hash_source_code(source_code: &str, entry_file: &str) -> T2aResult<String> {
    let normalized_entry = entry_file.replace('\\', "/");
    let normalized_source = normalize_source_newlines(source_code);
    let payload = canonicalize_json(&serde_json::json!({
        "entryFile": normalized_entry,
        "source": normalized_source,
    }))?;
    Ok(sha256_hex(payload.as_bytes()))
}

pub fn hash_headless_recipe(input: &RecipeHashInput) -> T2aResult<String> {
    let normalized_entry = input.entry_file.replace('\\', "/");
    let payload = canonicalize_json(&serde_json::json!({
        "compilerVersion": input.compiler_version,
        "entryFile": normalized_entry,
        "freezeFrameIndex": input.freeze_frame_index,
        "freezeTimeSec": input.freeze_time_sec,
        "options": input.options,
        "rendererMode": input.renderer_mode,
        "seed": input.seed,
        "sourceHash": input.source_hash,
        "sourceKind": input.source_kind,
        "threeVersion": input.three_version,
    }))?;
    Ok(sha256_hex(payload.as_bytes()))
}

pub fn derive_asset_id(recipe_hash: &str, name: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in name.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            slug.push(lower);
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-');
    let capped: String = trimmed.chars().take(32).collect();
    let safe_slug = if capped.is_empty() { "asset" } else { &capped };
    let prefix: String = recipe_hash.chars().take(12).collect();
    format!("{safe_slug}-{prefix}")
}
