use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use naga::back::spv;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::ShaderStage;
use serde_json::{json, Value};
use t2a_types::{T2aError, T2aResult};

use super::native_package::read_verified;

fn failure(e: impl std::fmt::Display) -> T2aError {
    T2aError::Export(format!("Vulkan shader compilation: {e}"))
}

fn compile(source: &str, stage: ShaderStage) -> T2aResult<(String, Vec<u8>)> {
    let module =
        naga::front::wgsl::parse_str(source).map_err(|e| failure(e.emit_to_string(source)))?;
    let [entry] = module.entry_points.as_slice() else {
        return Err(failure("expected one entry point"));
    };
    if entry.stage != stage {
        return Err(failure("shader stage mismatch"));
    }
    let info = Validator::new(ValidationFlags::all(), Capabilities::default())
        .validate(&module)
        .map_err(|e| failure(e.emit_to_string(source)))?;
    let mut options = spv::Options {
        fake_missing_bindings: false,
        ..Default::default()
    };
    for (_, var) in module.global_variables.iter() {
        if let Some(slot) = var.binding {
            options.binding_map.insert(
                slot,
                spv::BindingInfo {
                    descriptor_set: slot.group,
                    binding: slot.binding,
                    binding_array_size: None,
                },
            );
        }
    }
    let words = spv::write_vec(&module, &info, &options, None).map_err(failure)?;
    Ok((
        entry.name.clone(),
        words.into_iter().flat_map(u32::to_le_bytes).collect(),
    ))
}

pub fn generate(dir: &Path, manifest: &Value) -> T2aResult<()> {
    let dir = dir.canonicalize()?;
    fs::create_dir_all(dir.join("Vulkan"))?;
    let mut cache = BTreeMap::new();
    let mut stages = Vec::new();
    for draw in manifest["draws"]
        .as_array()
        .ok_or_else(|| failure("no draws"))?
    {
        let mut program = json!({"id":draw["id"]});
        for (key, stage) in [("vs", ShaderStage::Vertex), ("fs", ShaderStage::Fragment)] {
            let path = draw[key]
                .as_str()
                .ok_or_else(|| failure("missing shader"))?;
            let cache_key = (key, path);
            if let Some(value) = cache.get(&cache_key) {
                program[key] = Value::clone(value);
                continue;
            }
            let bytes = read_verified(&dir, path)?;
            let (entry, binary) = compile(std::str::from_utf8(&bytes).map_err(failure)?, stage)?;
            let file = format!("Vulkan/{}.{}.spv", t2a_ir::sha256_hex(&binary), key);
            fs::write(dir.join(&file), binary)?;
            program[key] = json!({"file":file,"entry":entry});
            cache.insert(cache_key, program[key].clone());
        }
        stages.push(program);
    }
    fs::write(
        dir.join("vulkan.json"),
        serde_json::to_vec_pretty(&json!({
            "version":1,"spirv":"1.0","layout":"material.json","draws":stages
        }))?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spirv_preserves_group_and_binding() {
        let wgsl="@group(2) @binding(5) var<uniform> color:vec4f; @fragment fn tint()->@location(0) vec4f{return color;}";
        let (entry, bytes) = compile(wgsl, ShaderStage::Fragment).unwrap();
        assert_eq!(entry, "tint");
        let words = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|x| u32::from_le_bytes(*x))
            .collect::<Vec<_>>();
        assert_eq!(words[0], 0x0723_0203);
        for pair in [[34, 2], [33, 5]] {
            assert!(words
                .windows(4)
                .any(|op| op[0] == 0x0004_0047 && op[2..] == pair));
        }
        assert!(compile(wgsl, ShaderStage::Vertex).is_err());
        assert!(compile("invalid", ShaderStage::Vertex).is_err());
    }
}
