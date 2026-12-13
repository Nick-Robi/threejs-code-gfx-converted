use std::path::Path;

use oxc_allocator::Allocator;
use oxc_codegen::Codegen;
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_transformer::{JsxRuntime, TransformOptions, Transformer};
use t2a_types::{EntryCodeShape, T2aError, T2aResult};

use crate::analyzer::{analyze_code_capabilities, resolve_source_type, StaticCodeAnalysisResult};
use crate::profiles::is_pinned_vendor_specifier;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranspileOptions {
    pub entry_file: String,
    pub allow_unpinned_imports: bool,
}

impl Default for TranspileOptions {
    fn default() -> Self {
        Self {
            entry_file: "entry.tsx".to_string(),
            allow_unpinned_imports: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranspileResult {
    pub code: String,
    pub entry_shape: EntryCodeShape,
    pub analysis: StaticCodeAnalysisResult,
    pub resolved_imports: Vec<String>,
}

fn is_remote_import(specifier: &str) -> bool {
    let lower = specifier.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("//")
}

fn validate_imports(imports: &[String], allow_unpinned: bool) -> T2aResult<Vec<String>> {
    let mut resolved = Vec::new();
    for spec in imports {
        if is_remote_import(spec) {
            return Err(T2aError::Transpile(format!(
                "remote URL import blocked by sandbox policy: {spec}"
            )));
        }
        if is_pinned_vendor_specifier(spec) {
            resolved.push(spec.clone());
            continue;
        }
        if !allow_unpinned && !spec.starts_with('.') && !spec.starts_with('/') {
            return Err(T2aError::Transpile(format!(
                "unsupported bare module specifier in sandbox: {spec}"
            )));
        }
        resolved.push(spec.clone());
    }
    resolved.sort();
    resolved.dedup();
    Ok(resolved)
}

pub fn transpile_to_browser_esm(
    source_code: &str,
    options: &TranspileOptions,
) -> T2aResult<TranspileResult> {
    if source_code.trim().is_empty() {
        return Err(T2aError::Validation(
            "source_code must not be empty".to_string(),
        ));
    }

    let analysis = analyze_code_capabilities(source_code, &options.entry_file)?;
    let resolved_imports = validate_imports(&analysis.imports, options.allow_unpinned_imports)?;

    let allocator = Allocator::default();
    let source_type = resolve_source_type(&options.entry_file, source_code);
    let parsed = Parser::new(&allocator, source_code, source_type).parse();
    if !parsed.diagnostics.is_empty() {
        let msg = parsed
            .diagnostics
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(T2aError::Transpile(format!(
            "syntax error in {}: {msg}",
            options.entry_file
        )));
    }

    let mut program = parsed.program;
    let semantic = SemanticBuilder::new()
        .with_excess_capacity(2.0)
        .build(&program);
    let scoping = semantic.semantic.into_scoping();

    let mut transform_opts = TransformOptions::default();
    transform_opts.jsx.jsx_plugin = true;
    transform_opts.jsx.runtime = JsxRuntime::Automatic;
    transform_opts.jsx.import_source = Some("react".to_string());
    transform_opts.jsx.development = false;

    let transformed = Transformer::new(&allocator, Path::new(&options.entry_file), &transform_opts)
        .build_with_scoping(scoping, &mut program);
    if !transformed.diagnostics.is_empty() {
        let msg = transformed
            .diagnostics
            .iter()
            .map(|d| d.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        return Err(T2aError::Transpile(format!(
            "transform error in {}: {msg}",
            options.entry_file
        )));
    }

    let code = Codegen::new().build(&program).code;
    let entry_shape = analysis.entry_shape;
    Ok(TranspileResult {
        code,
        entry_shape,
        analysis,
        resolved_imports,
    })
}
