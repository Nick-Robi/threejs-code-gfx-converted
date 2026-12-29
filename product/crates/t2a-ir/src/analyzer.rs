use oxc_allocator::Allocator;
use oxc_ast_visit::Visit;
use oxc_parser::Parser;
use oxc_span::SourceType;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use t2a_types::{
    EntryCodeShape, PrimitiveSpineKind, RendererMode, ShaderCapabilityDiagnostic, SourceInputKind,
    T2aError, T2aResult, UnbakeableTermKind,
};

use crate::ast_visitor::AstCollector;
use crate::glsl_scan::build_unbakeable_diagnostic;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DetectedCodeFeatures {
    pub has_web_gpu_tsl: bool,
    pub has_r3f: bool,
    pub has_canvas_tag: bool,
    pub has_default_export: bool,
    pub has_factory_export: bool,
    pub has_shader_material: bool,
    pub has_raw_shader_material: bool,
    pub has_on_before_compile: bool,
    pub has_custom_shader_material: bool,
    pub has_physical_material: bool,
    pub has_toon_material: bool,
    pub has_instanced_mesh: bool,
    pub has_batched_mesh: bool,
    pub has_skinned_mesh: bool,
    pub has_instance_color: bool,
    pub has_vertex_displacement: bool,
    pub has_alpha_test: bool,
    pub has_transmission: bool,
    pub has_clearcoat: bool,
    pub has_canvas_texture: bool,
    pub has_texture_transform: bool,
    pub primitive_spines: Vec<PrimitiveSpineKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StaticCodeAnalysisResult {
    pub renderer_mode: RendererMode,
    pub source_kind: SourceInputKind,
    pub entry_shape: EntryCodeShape,
    pub needs_canvas_wrap: bool,
    pub imports: Vec<String>,
    pub features: DetectedCodeFeatures,
    pub unbakeable_terms: Vec<UnbakeableTermKind>,
    pub diagnostics: Vec<ShaderCapabilityDiagnostic>,
}

fn looks_like_jsx(source: &str) -> bool {
    const JSX_TAGS: &[&str] = &[
        "<Canvas",
        "<group",
        "<mesh",
        "<skinnedMesh",
        "<instancedMesh",
        "<batchedMesh",
        "<object3D",
        "<points",
        "<line",
        "<lineSegments",
        "<lineLoop",
        "<sprite",
        "<primitive",
        "<ambientLight",
        "<directionalLight",
        "<pointLight",
        "<spotLight",
        "<hemisphereLight",
        "<meshStandardMaterial",
        "<meshPhysicalMaterial",
        "<meshBasicMaterial",
        "<meshLambertMaterial",
        "<meshPhongMaterial",
        "<meshToonMaterial",
        "<meshStandardNodeMaterial",
        "<meshPhysicalNodeMaterial",
        "<meshBasicNodeMaterial",
        "<shaderMaterial",
        "<rawShaderMaterial",
        "<Instances",
        "<Instance",
        "<Merged",
        "<RoundedBox",
        "<Environment",
        "<Stage",
        "<ContactShadows",
        "<Float",
        "<Center",
        "<Bounds",
        "<OrbitControls",
        "<Html",
        "<Text",
        "<Sky",
        "<Stars",
        "<Sparkles",
        "<Backdrop",
        "<Grid",
        "<Suspense",
        "<>",
    ];
    if JSX_TAGS.iter().any(|tag| source.contains(tag)) {
        return true;
    }
    has_custom_jsx_element(source)
}

fn has_custom_jsx_element(source: &str) -> bool {
    let bytes = source.as_bytes();
    let mut i = 0;
    while i + 2 < bytes.len() {
        if bytes[i] == b'<' && bytes[i + 1] == b'/' && bytes[i + 2].is_ascii_alphabetic() {
            let mut j = i + 3;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'_' | b'.'))
            {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'>' {
                return true;
            }
        }
        if bytes[i] == b'<'
            && bytes[i + 1].is_ascii_uppercase()
            && (i == 0 || matches!(bytes[i - 1], b'(' | b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'{' | b':'))
        {
            let mut j = i + 2;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'_' | b'.'))
            {
                j += 1;
            }
            if j + 1 < bytes.len() && bytes[j] == b'/' && bytes[j + 1] == b'>' {
                return true;
            }
            if j < bytes.len() && matches!(bytes[j], b' ' | b'\n' | b'\r' | b'\t') {
                let tail = &bytes[j..bytes.len().min(j + 240)];
                if tail.windows(2).any(|pair| pair == b"/>") {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

pub fn resolve_source_type(entry_file: &str, source_code: &str) -> SourceType {
    let lower = entry_file.to_ascii_lowercase();
    let jsx_hint = looks_like_jsx(source_code);
    if lower.ends_with(".tsx") {
        SourceType::tsx()
    } else if lower.ends_with(".jsx") {
        SourceType::jsx()
    } else if lower.ends_with(".ts") || lower.ends_with(".mts") || lower.ends_with(".cts") {
        if jsx_hint {
            SourceType::tsx()
        } else {
            SourceType::ts()
        }
    } else if jsx_hint {
        SourceType::jsx()
    } else {
        SourceType::mjs()
    }
}

fn detect_source_kind(
    entry_file: &str,
    mode: RendererMode,
    has_r3f: bool,
    has_jsx: bool,
) -> SourceInputKind {
    let ext = entry_file
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_ts = matches!(ext.as_str(), "ts" | "tsx" | "mts");
    if has_r3f || mode == RendererMode::R3f || ext == "tsx" || ext == "jsx" || has_jsx {
        if is_ts || ext == "tsx" {
            SourceInputKind::R3fTsx
        } else {
            SourceInputKind::R3fJsx
        }
    } else if mode == RendererMode::WebgpuTsl {
        if is_ts {
            SourceInputKind::WebgpuTslTs
        } else {
            SourceInputKind::WebgpuTslJs
        }
    } else if is_ts {
        SourceInputKind::ThreeTs
    } else {
        SourceInputKind::ThreeJs
    }
}

pub fn analyze_code_capabilities(
    source_code: &str,
    entry_file: &str,
) -> T2aResult<StaticCodeAnalysisResult> {
    let allocator = Allocator::default();
    let source_type = resolve_source_type(entry_file, source_code);
    let parsed = Parser::new(&allocator, source_code, source_type).parse();
    if !parsed.diagnostics.is_empty() {
        let msg = parsed
            .diagnostics
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(T2aError::Transpile(format!(
            "failed to parse {entry_file}: {msg}"
        )));
    }

    let mut collector = AstCollector::new(source_code);
    collector.visit_program(&parsed.program);

    if collector.features.has_shader_material
        || collector.features.has_raw_shader_material
        || collector.features.has_toon_material
    {
        let (sym, line) = collector
            .first_custom_shader_hit
            .clone()
            .map(|(s, l)| (Some(s), Some(l)))
            .unwrap_or((None, None));
        collector.push_unbakeable(build_unbakeable_diagnostic(
            UnbakeableTermKind::CustomShaderUnlit,
            sym,
            line,
        ));
    }

    let renderer_mode = if collector.features.has_web_gpu_tsl {
        RendererMode::WebgpuTsl
    } else if collector.features.has_r3f {
        RendererMode::R3f
    } else {
        RendererMode::Webgl2
    };
    let source_kind = detect_source_kind(
        entry_file,
        renderer_mode,
        collector.features.has_r3f,
        collector.has_jsx_r3f_tag,
    );
    let entry_shape = if collector.features.has_r3f {
        if collector.features.has_canvas_tag {
            EntryCodeShape::R3fCanvas
        } else {
            EntryCodeShape::R3fBare
        }
    } else if collector.features.has_factory_export || collector.features.has_default_export {
        EntryCodeShape::Factory
    } else {
        EntryCodeShape::VanillaSideEffect
    };

    collector.features.primitive_spines = collector.spines.into_iter().collect();
    let needs_canvas_wrap = collector.features.has_r3f && !collector.features.has_canvas_tag;

    Ok(StaticCodeAnalysisResult {
        renderer_mode,
        source_kind,
        entry_shape,
        needs_canvas_wrap,
        imports: collector.imports,
        features: collector.features,
        unbakeable_terms: collector.unbakeable.into_iter().collect(),
        diagnostics: collector.diagnostics,
    })
}
