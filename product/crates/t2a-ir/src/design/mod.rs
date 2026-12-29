mod brief;

use std::borrow::Cow;

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    BindingPattern, Declaration, FunctionBody, ImportDeclaration, ImportDeclarationSpecifier,
    ReturnStatement, Statement, VariableDeclaration,
};
use oxc_ast_visit::{walk, Visit};
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::{SourceType, Span};
use serde::{Deserialize, Serialize};

use brief::{interpret, Kind, Spec};

const HEAD: &str = "import * as THREE from \"three\";\nconst SPEC = ";
const CONCEPT: &str = "const DETAILED = false;";
const MODEL: &str = "const DETAILED = true;";
const FACTORY: &str =
    "\n\nexport function createScene() {\n  return buildAsset(THREE, SPEC, DETAILED);\n}\n";
const REVISION: &str =
    "Only edit the SPEC JSON in a local concept. For custom code, import design JSON with summary and source.";
const MAX_SOURCE: usize = 128 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    pub concept: String,
    pub model: String,
    pub summary: String,
}

pub fn draft(prompt: &str) -> Result<Design, String> {
    generate(interpret(prompt)?)
}

pub fn revise(concept: &str) -> Result<Design, String> {
    check_size(concept)?;
    let source = crate::normalize_source_newlines(concept);
    generate(local_spec(&source)?.ok_or(REVISION)?)
}

fn builder(kind: Kind) -> Cow<'static, str> {
    let code = match kind {
        Kind::Character | Kind::Prop => {
            concat!(
                include_str!("character.js"),
                "\n",
                include_str!("wardrobe.js")
            )
        }
        Kind::Vehicle => include_str!("vehicle.js"),
        Kind::Environment => include_str!("environment.js"),
    };
    if code.contains('\r') {
        Cow::Owned(crate::normalize_source_newlines(code))
    } else {
        Cow::Borrowed(code)
    }
}

fn generate(spec: Spec) -> Result<Design, String> {
    let json = serde_json::to_string(&spec).map_err(|_| "Could not encode the design SPEC.")?;
    let code = builder(spec.kind);
    let body = code.trim_end();
    let concept = format!("{HEAD}{json};\n{CONCEPT}\n\n{body}{FACTORY}");
    from_source(concept, spec.summary())
}

fn local_spec(source: &str) -> Result<Option<Spec>, String> {
    let Some((header, body)) = source
        .strip_suffix(FACTORY)
        .and_then(|s| s.split_once("\n\n"))
    else {
        return Ok(None);
    };
    if ![Kind::Character, Kind::Vehicle, Kind::Environment]
        .iter()
        .any(|&kind| builder(kind).trim_end() == body)
    {
        return Ok(None);
    }
    let json = header
        .strip_prefix(HEAD)
        .and_then(|s| s.strip_suffix(CONCEPT))
        .and_then(|s| s.strip_suffix(";\n"))
        .ok_or(REVISION)?;
    let spec = Spec::read(json)?;
    if builder(spec.kind).trim_end() != body {
        return Err("Keep the original builder or draft a new subject.".into());
    }
    Ok(Some(spec))
}

fn derive_model(concept: &str, summary: &str) -> Result<String, String> {
    check_size(concept)?;
    if summary.len() > 1024 || summary.trim().is_empty() || invalid_text(summary) {
        return Err("Provide a nonempty text summary of at most 1024 bytes.".into());
    }
    let switch = check_module(concept)?;
    local_spec(&crate::normalize_source_newlines(concept))?;
    let mut model = concept.to_owned();
    model.replace_range(switch.start as usize..switch.end as usize, MODEL);
    Ok(model)
}

pub fn from_source(concept: String, summary: String) -> Result<Design, String> {
    let model = derive_model(&concept, &summary)?;
    Ok(Design {
        concept,
        model,
        summary,
    })
}

pub fn validate(design: &Design) -> Result<(), String> {
    check_size(&design.model)?;
    if design.model != derive_model(&design.concept, &design.summary)? {
        return Err(
            "The model must match the concept exactly except for const DETAILED = true;".into(),
        );
    }
    Ok(())
}

fn invalid_text(text: &str) -> bool {
    text.chars()
        .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
}

fn check_size(source: &str) -> Result<(), String> {
    if source.is_empty() || source.len() > MAX_SOURCE || invalid_text(source) {
        return Err("Keep each module within 128 KiB and remove control characters.".into());
    }
    Ok(())
}

fn check_parse_budget(source: &str) -> Result<(), String> {
    let mut nesting = 0_usize;
    let mut operators = 0;
    let mut chars = source.chars().peekable();
    let mut quote = None;
    let mut interpolations = Vec::new();
    while let Some(ch) = chars.next() {
        if let Some(delimiter) = quote {
            if ch == '\\' {
                chars.next();
            } else if ch == delimiter {
                quote = None;
            } else if delimiter == '`' && ch == '$' && chars.next_if_eq(&'{').is_some() {
                quote = None;
                interpolations.push(nesting);
                nesting += 1;
            }
        } else {
            match ch {
                '/' if chars.next_if_eq(&'/').is_some() => {
                    chars.find(|c| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'));
                }
                '/' if chars.next_if_eq(&'*').is_some() => {
                    while let Some(c) = chars.next() {
                        if c == '*' && chars.next_if_eq(&'/').is_some() {
                            break;
                        }
                    }
                }
                '\'' | '"' | '`' => quote = Some(ch),
                '(' | '[' | '{' => nesting += 1,
                ')' | ']' | '}' => {
                    nesting = nesting.saturating_sub(1);
                    if ch == '}' && interpolations.last() == Some(&nesting) {
                        interpolations.pop();
                        quote = Some('`');
                    }
                }
                ';' | ',' => operators = 0,
                '!' | '~' | '+' | '-' | '*' | '/' | '%' | '=' | '?' | '.' | '<' | '>'
                | '&' | '|' | '^' => operators += 1,
                _ => {}
            }
        }
        if nesting > 64 || operators > 256 {
            return Err(
                "Reduce nesting or split lengthy JavaScript expressions before import.".into(),
            );
        }
    }
    Ok(())
}

fn isolated_line(source: &str, span: Span) -> bool {
    let start = span.start as usize;
    let line = source[..start].rfind('\n').map_or(0, |i| i + 1);
    source[line..]
        .lines()
        .next()
        .is_some_and(|s| s.trim() == span.source_text(source))
}

fn check_spec_line(source: &str, declaration: &VariableDeclaration<'_>) -> Result<(), String> {
    if !declaration.declarations.iter().any(
        |d| matches!(&d.id, BindingPattern::BindingIdentifier(id) if id.name.as_str() == "SPEC"),
    ) {
        return Ok(());
    }
    let span = declaration.span;
    let object = span
        .source_text(source)
        .strip_prefix("const SPEC = ")
        .and_then(|s| s.strip_suffix(';'))
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok());
    if !isolated_line(source, span) || !object.is_some_and(|value| value.is_object()) {
        return Err("Declare SPEC as a single line containing a JSON object.".into());
    }
    Ok(())
}

fn check_module(source: &str) -> Result<Span, String> {
    check_parse_budget(source)?;
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, SourceType::mjs()).parse();
    if !parsed.diagnostics.is_empty() {
        return Err("Invalid JavaScript module. Check the concept syntax.".into());
    }
    if !parsed.module_record.dynamic_imports.is_empty()
        || !parsed.module_record.import_metas.is_empty()
    {
        return Err(
            "Keep the scene self-contained. Remove dynamic imports and import.meta.".into(),
        );
    }
    let checked = SemanticBuilder::new_compiler().build(&parsed.program);
    if !checked.diagnostics.is_empty() {
        return Err("Invalid JavaScript module. Check declarations and exported names.".into());
    }
    let mut has_three = false;
    let mut has_factory = false;
    let mut switch = None;
    for statement in &parsed.program.body {
        match statement {
            Statement::ImportDeclaration(import) if !has_three && three_import(import) => {
                has_three = true;
            }
            Statement::ExportDeclaration(export) if !has_factory && scene_factory(&export.declaration) => {
                has_factory = true;
            }
            Statement::VariableDeclaration(decl) => {
                check_spec_line(source, decl)?;
                if decl.span.source_text(source) == CONCEPT {
                    switch = Some(decl.span);
                }
            }
            Statement::FunctionDeclaration(_) | Statement::ClassDeclaration(_) | Statement::EmptyStatement(_) => {}
            _ => return Err("Use one import from three, helper declarations and only export function createScene() returning the scene.".into()),
        }
    }
    if !has_three || !has_factory {
        return Err("Import three and export function createScene() returning the scene.".into());
    }
    let switch = switch.ok_or("Declare const DETAILED = false; in the concept.")?;
    if !isolated_line(source, switch) {
        return Err("Keep the DETAILED switch alone on one line.".into());
    }
    let scopes = checked.semantic.scoping();
    if !scopes
        .get_root_binding("DETAILED".into())
        .is_some_and(|id| {
            !scopes.symbol_is_unused(id)
                && scopes.get_resolved_references(id).all(|r| !r.is_write())
        })
    {
        return Err("Use the top-level DETAILED switch to select the level of detail.".into());
    }
    if scopes.root_unresolved_references().iter().any(|(name, refs)| {
        if name.as_str() != "arguments" {
            return !builtin(name.as_str());
        }
        refs.iter().any(|&id| {
            let scope = scopes.get_reference(id).scope_id();
            !scopes.scope_ancestors(scope).any(|ancestor| {
                let flags = scopes.scope_flags(ancestor);
                flags.is_function() && !flags.is_arrow()
            })
        })
    }) {
        return Err("Keep the module self-contained. Use local definitions, JavaScript data types and three only.".into());
    }
    Ok(switch)
}

fn three_import(import: &ImportDeclaration<'_>) -> bool {
    import.source.value.as_str() == Some("three")
        && import.phase.is_none()
        && import.with_clause.is_none()
        && import.specifiers.as_ref().is_some_and(|items| {
            !items.is_empty()
                && items.iter().all(|item| {
                    !matches!(item, ImportDeclarationSpecifier::ImportDefaultSpecifier(_))
                })
        })
}

struct ReturnsValue(bool);

impl<'a> Visit<'a> for ReturnsValue {
    fn visit_function_body(&mut self, _: &FunctionBody<'a>) {}

    fn visit_return_statement(&mut self, statement: &ReturnStatement<'a>) {
        self.0 |= statement.argument.is_some();
    }
}

fn scene_factory(declaration: &Declaration<'_>) -> bool {
    let Declaration::FunctionDeclaration(function) = declaration else {
        return false;
    };
    let Some(body) = &function.body else {
        return false;
    };
    if function.generator
        || function.r#async
        || function.params.has_parameter()
        || !function
            .id
            .as_ref()
            .is_some_and(|id| id.name.as_str() == "createScene")
    {
        return false;
    }
    let mut result = ReturnsValue(false);
    walk::walk_function_body(&mut result, body);
    result.0
}

fn builtin(name: &str) -> bool {
    matches!(
        name,
        "Math"
            | "Number"
            | "String"
            | "Boolean"
            | "BigInt"
            | "Object"
            | "Symbol"
            | "Array"
            | "Map"
            | "Set"
            | "WeakMap"
            | "WeakSet"
            | "RegExp"
            | "JSON"
            | "Error"
            | "TypeError"
            | "RangeError"
            | "Infinity"
            | "NaN"
            | "undefined"
            | "parseInt"
            | "parseFloat"
            | "isFinite"
            | "isNaN"
            | "ArrayBuffer"
            | "DataView"
            | "Float16Array"
            | "Float32Array"
            | "Float64Array"
            | "Int8Array"
            | "Int16Array"
            | "Int32Array"
            | "Uint8Array"
            | "Uint8ClampedArray"
            | "Uint16Array"
            | "Uint32Array"
            | "BigInt64Array"
            | "BigUint64Array"
            | "OffscreenCanvas"
            | "ImageData"
            | "TextEncoder"
            | "TextDecoder"
            | "atob"
            | "btoa"
    )
}
