use std::path::Path;

use naga::back::hlsl;
use naga::{AddressSpace, ShaderStage, TypeInner};
use serde_json::{json, Value};
use t2a_types::{T2aError, T2aResult};

fn failure(error: impl std::fmt::Display) -> T2aError {
    T2aError::Export(format!("Unity shader generation: {error}"))
}

fn list<'a>(draw: &'a Value, key: &str) -> T2aResult<&'a [Value]> {
    draw[key]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| failure(format!("expected {key} array")))
}

fn slot(b: &Value) -> T2aResult<String> {
    let group = b["group"].as_u64().ok_or_else(|| failure("bad group"))?;
    let binding = b["binding"]
        .as_u64()
        .ok_or_else(|| failure("bad binding"))?;
    Ok(format!("{group}x{binding}Data"))
}

fn name_resources(module: &mut naga::Module, bindings: &[Value]) -> T2aResult<()> {
    for (_, global) in module.global_variables.iter_mut() {
        let Some(binding) = global.binding else {
            continue;
        };
        let b = bindings
            .iter()
            .find(|b| b["group"] == binding.group && b["binding"] == binding.binding)
            .ok_or_else(|| failure(format!("missing binding {binding:?}")))?;
        let name = match (
            global.space,
            &module.types[global.ty].inner,
            b["kind"].as_str(),
        ) {
            (AddressSpace::Uniform, _, Some("uniform")) => format!("T2AU{}", slot(b)?),
            (
                _,
                TypeInner::Image {
                    dim: naga::ImageDimension::D2,
                    arrayed: false,
                    class:
                        naga::ImageClass::Sampled {
                            kind: naga::ScalarKind::Float,
                            multi: false,
                        },
                },
                Some("texture"),
            ) => format!("T2ATex{}", slot(b)?),
            (_, TypeInner::Sampler { comparison: false }, Some("sampler")) => {
                let texture = bindings
                    .iter()
                    .find(|tex| tex["kind"] == "texture" && tex["texture"] == b["texture"])
                    .ok_or_else(|| failure(format!("missing texture for sampler {binding:?}")))?;
                format!("samplerT2ATex{}", slot(texture)?)
            }
            _ => {
                return Err(failure(format!(
                    "unsupported resource or binding mismatch {binding:?}"
                )))
            }
        };
        global.name = Some(name);
    }
    Ok(())
}

fn translate(source: &str, draw: &Value, stage: ShaderStage) -> T2aResult<String> {
    let mut module =
        naga::front::wgsl::parse_str(source).map_err(|e| failure(e.emit_to_string(source)))?;
    let [entry] = module.entry_points.as_mut_slice() else {
        return Err(failure("expected one entry point per shader"));
    };
    if entry.stage != stage {
        return Err(failure(format!("expected {stage:?} shader")));
    }
    let name = if stage == ShaderStage::Vertex {
        "T2AVert"
    } else {
        "T2AFrag"
    };
    entry.name = name.to_string();
    name_resources(&mut module, list(draw, "bindings")?)?;
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::default(),
    )
    .validate(&module)
    .map_err(|e| failure(e.emit_to_string(source)))?;
    let mut options = hlsl::Options {
        shader_model: hlsl::ShaderModel::V5_0,
        ..Default::default()
    };
    for (i, (_, global)) in module.global_variables.iter().enumerate() {
        if let Some(binding) = global.binding {
            options.binding_map.insert(
                binding,
                hlsl::BindTarget {
                    register: i as u32,
                    ..Default::default()
                },
            );
        }
    }
    let mut result = String::new();
    let pipeline = hlsl::PipelineOptions::default();
    let reflection = hlsl::Writer::new(&mut result, &options, &pipeline)
        .write(&module, &info, None)
        .map_err(failure)?;
    for entry in reflection.entry_point_names {
        if entry.map_err(failure)? != name {
            return Err(failure("ambiguous entry point name"));
        }
    }
    shaderlab_hlsl(&result, draw, stage)
}

fn uniform_block(raw: &str, slot: &str, body: &str) -> T2aResult<String> {
    let ty = body
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| failure("missing uniform type"))?;
    let Some((_, fields)) = raw.split_once(&format!("struct {ty} {{\n")) else {
        return Ok(format!("cbuffer T2ABlock{slot} {body}"));
    };
    let (fields, _) = fields
        .split_once("\n};")
        .ok_or_else(|| failure("bad uniform layout"))?;
    let mut block = format!("cbuffer T2ABlock{slot} {{\n");
    let mut init = Vec::new();
    // WHY(compat): Unity reflection for `cbuffer` only accepts scalar, vector and matrix members in these buffers.
    for field in fields.lines() {
        let (ty, field) = field
            .trim_end_matches(';')
            .rsplit_once(' ')
            .ok_or_else(|| failure("bad uniform member"))?;
        block.push_str(&format!("{ty} T2AU{slot}_{field};\n"));
        init.push(format!(
            "T2AU{slot}_{}",
            field.split('[').next().unwrap_or_default()
        ));
    }
    block.push_str(&format!(
        "}}\nstatic const {ty} T2AU{slot} = {{ {} }};",
        init.join(", ")
    ));
    Ok(block)
}

fn shaderlab_hlsl(raw: &str, draw: &Value, stage: ShaderStage) -> T2aResult<String> {
    let attributes = list(draw, "attributes")?;
    let position = attributes
        .iter()
        .find(|a| a["name"] == "position" && a["width"] == 3)
        .ok_or_else(|| failure("expected a vec3 position channel"))?;
    let loc = position["location"]
        .as_u64()
        .ok_or_else(|| failure("bad position location"))?;
    if attributes
        .iter()
        .any(|a| a != position && a["location"].as_u64().is_none_or(|x| x >= 8))
    {
        return Err(failure("Unity supports eight UV channels"));
    }
    let mut out = String::new();
    let mut output = None;
    let mut found = false;
    for line in raw.lines() {
        // WHY(compat): Naga 30 emits descriptor heaps for SM5, but Unity matches `SamplerState` to texture names.
        if line.starts_with("SamplerState nagaSamplerHeap")
            || line.starts_with("SamplerComparisonState nagaComparisonSamplerHeap")
            || line.starts_with("StructuredBuffer<uint> nagaGroup")
        {
            continue;
        }
        let converted = if let Some(s) = line
            .strip_prefix("static const SamplerState ")
            .and_then(|s| s.split_once(" = nagaSamplerHeap["))
        {
            format!("SamplerState {};", s.0)
        } else if let Some((decl, register)) = line.split_once(" : register(") {
            if let Some(name) = decl.strip_prefix("cbuffer T2AU") {
                let body = register
                    .split_once(") ")
                    .ok_or_else(|| failure("unknown constant buffer declaration"))?
                    .1;
                uniform_block(raw, name, body)?
            } else if decl.starts_with("Texture2D<float4> T2ATex") {
                format!("{decl};")
            } else {
                return Err(failure(format!("unsupported register declaration {decl}")));
            }
        } else if let Some((ty, _)) = line.split_once(" T2AVert(") {
            output = Some(ty);
            line.replace(&format!(": LOC{loc},"), ": POSITION,")
                .replace(&format!(": LOC{loc})"), ": POSITION)")
        } else if let (Some(ty), Some(expr)) = (output, line.trim().strip_prefix("return ")) {
            let path = if ty == "float4" {
                String::new()
            } else {
                let field = raw
                    .lines()
                    .find_map(|l| l.trim().strip_suffix(" : SV_Position;"))
                    .and_then(|l| l.split_whitespace().last())
                    .ok_or_else(|| failure("vertex stage missing position"))?;
                format!(".{field}")
            };
            found = true;
            format!("    {{ {ty} t2aOut = {expr} t2aOut{path}.y *= _ProjectionParams.x; t2aOut{path}.z = t2aOut{path}.w - t2aOut{path}.z; return t2aOut; }}")
        } else {
            line.to_owned()
        };
        out.push_str(&converted.replace(": LOC", ": TEXCOORD"));
        out.push('\n');
    }
    if stage == ShaderStage::Vertex && (!found || !out.contains(": POSITION")) {
        return Err(failure("unsupported vertex entry layout"));
    }
    if out.contains("nagaSamplerHeap") || out.contains("register(") {
        return Err(failure("unsupported HLSL resource declaration"));
    }
    Ok(out)
}

fn shader(dir: &Path, draw: &Value, name: &str) -> T2aResult<String> {
    let code = |key: &str, stage| {
        let path = draw[key]
            .as_str()
            .ok_or_else(|| failure("expected shader path"))?;
        if path
            .split('/')
            .any(|c| matches!(c, "" | "." | "..") || c.contains(['\\', ':']))
            || !path.ends_with(".wgsl")
        {
            return Err(failure("invalid shader path"));
        }
        let file = dir.join(path).canonicalize()?;
        if !file.starts_with(dir) {
            return Err(failure("shader outside bundle"));
        }
        translate(&std::fs::read_to_string(file)?, draw, stage)
    };
    let vs = code("vs", ShaderStage::Vertex)?;
    let fs = code("fs", ShaderStage::Fragment)?;
    let mut properties = String::new();
    for b in list(draw, "bindings")?
        .iter()
        .filter(|b| b["kind"] == "texture")
    {
        let key = slot(b)?;
        properties.push_str(&format!(
            "        [NoScaleOffset] T2ATex{key} (\"Texture {key}\", 2D) = \"white\" {{}}\n"
        ));
    }
    let cull = match (draw["cull"].as_str(), draw["frontFace"].as_str()) {
        (Some("front"), Some("cw")) | (Some("back"), Some("ccw")) => "Front",
        (Some("back"), Some("cw")) | (Some("front"), Some("ccw")) => "Back",
        (Some("none"), _) => "Off",
        _ => return Err(failure("invalid face settings")),
    };
    let write = if draw["depthWrite"] == true {
        "On"
    } else {
        "Off"
    };
    let test = if draw["depthTest"] == true {
        "LEqual"
    } else {
        "Always"
    };
    let blend = if draw["transparent"] == true {
        "SrcAlpha OneMinusSrcAlpha, One OneMinusSrcAlpha"
    } else {
        "Off"
    };
    Ok(format!(
        r#"Shader "{name}"
{{
    Properties {{
{properties}    }}
    SubShader {{
        Pass {{
            Cull {cull}
            ZWrite {write}
            ZTest {test}
            Blend {blend}
            HLSLPROGRAM
            #pragma target 5.0
            #pragma only_renderers d3d11
            #pragma vertex T2AVert
            #pragma fragment T2AFrag
            #ifdef SHADER_STAGE_VERTEX
            float4 _ProjectionParams;
{vs}
            #else
{fs}
            #endif
            ENDHLSL
        }}
    }}
    Fallback Off
}}
"#
    ))
}

fn draw_orders(manifest: &Value, count: usize) -> T2aResult<Vec<Value>> {
    if manifest["orders"].is_null() {
        return Ok(Vec::new());
    }
    let orders = list(manifest, "orders")?;
    if orders.len() != list(manifest, "times")?.len() {
        return Err(failure("wrong draw order count"));
    }
    orders
        .iter()
        .map(|row| {
            let indices = row
                .as_array()
                .ok_or_else(|| failure("expected draw indices"))?;
            let mut seen = vec![false; count];
            for i in indices {
                let index = i
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|&n| n < count)
                    .ok_or_else(|| failure("bad draw index"))?;
                if seen[index] {
                    return Err(failure("duplicate draw index"));
                }
                seen[index] = true;
            }
            if indices.len() != count {
                return Err(failure("incomplete draw order"));
            }
            Ok(json!({"indices":indices}))
        })
        .collect()
}

pub fn generate(dir: &Path, manifest: &Value) -> T2aResult<()> {
    let dir = dir.canonicalize()?;
    let draws = list(manifest, "draws")?;
    if draws.is_empty() {
        return Err(failure("empty draw list"));
    }
    let orders = draw_orders(manifest, draws.len())?;
    let id = t2a_ir::sha256_hex(&serde_json::to_vec(manifest).map_err(failure)?);
    let resources = format!("Three2Asset/{}", &id[..16]);
    let root = dir.join("Unity");
    let shaders = root.join("Resources").join(&resources);
    std::fs::create_dir_all(&shaders)?;
    for (i, draw) in draws.iter().enumerate() {
        let code = shader(&dir, draw, &format!("{resources}/D{i}"))
            .map_err(|e| failure(format!("draw {i}: {e}")))?;
        std::fs::write(shaders.join(format!("D{i}.shader")), code)?;
    }
    std::fs::write(
        root.join("T2ANativePlayer.cs"),
        include_str!("../../../workers/unity/Native/T2ANativePlayer.cs"),
    )?;
    std::fs::write(
        dir.join("unity.json"),
        json!({"resources":resources, "orders":orders}).to_string(),
    )?;
    Ok(())
}
