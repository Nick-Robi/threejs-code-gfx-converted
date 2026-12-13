use std::collections::BTreeSet;

use oxc_ast::ast::{
    BindingPattern, CallExpression, Declaration, ExportAllDeclaration, ExportDeclaration,
    ExportDefaultDeclaration, ExportFromDeclaration, ExportNamedDeclaration, Expression,
    IdentifierReference, ImportDeclaration, ImportDeclarationSpecifier, ImportExpression,
    JSXAttributeItem, JSXAttributeName, JSXElementName, JSXOpeningElement, ObjectProperty,
    PropertyKey, StaticMemberExpression, StringLiteral, TemplateLiteral,
};
use oxc_ast_visit::{walk, Visit};
use t2a_types::{PrimitiveSpineKind, ShaderCapabilityDiagnostic, UnbakeableTermKind};

use crate::analyzer::DetectedCodeFeatures;
use crate::glsl_scan::{build_unbakeable_diagnostic, line_number_at, scan_glsl_snippet};

const FACTORY_NAMES: &[&str] = &[
    "createScene", "buildScene", "createAsset", "buildAsset", "createModel", "makeScene",
    "initScene", "scene",
];

const R3F_JSX_TAGS: &[&str] = &[
    "group", "mesh", "skinnedMesh", "instancedMesh", "batchedMesh", "object3D", "points", "line",
    "lineSegments", "lineLoop", "sprite", "primitive", "meshStandardMaterial",
    "meshPhysicalMaterial", "meshBasicMaterial", "meshLambertMaterial", "meshPhongMaterial",
    "meshToonMaterial", "meshStandardNodeMaterial", "meshPhysicalNodeMaterial",
    "meshBasicNodeMaterial", "shaderMaterial", "rawShaderMaterial", "Instances", "Instance",
    "Merged", "RoundedBox", "Environment", "Stage", "ContactShadows", "Float", "Center", "Bounds",
    "OrbitControls", "Html", "Text", "Sky", "Stars", "Sparkles", "Backdrop", "Grid",
];

fn looks_like_texture_receiver(expr: &Expression<'_>) -> bool {
    let name = match expr {
        Expression::Identifier(id) => id.name.as_str(),
        Expression::StaticMemberExpression(mem) => mem.property.name.as_str(),
        _ => return false,
    };
    let lower = name.to_ascii_lowercase();
    lower.ends_with("map") || lower.contains("tex")
}

pub(crate) struct AstCollector<'src> {
    pub source: &'src str,
    pub imports: Vec<String>,
    import_set: BTreeSet<String>,
    tsl_time_locals: BTreeSet<String>,
    pub features: DetectedCodeFeatures,
    pub has_jsx_r3f_tag: bool,
    pub spines: BTreeSet<PrimitiveSpineKind>,
    pub unbakeable: BTreeSet<UnbakeableTermKind>,
    pub diagnostics: Vec<ShaderCapabilityDiagnostic>,
    pub first_custom_shader_hit: Option<(String, u32)>,
}

impl<'src> AstCollector<'src> {
    pub fn new(source: &'src str) -> Self {
        Self {
            source,
            imports: Vec::new(),
            import_set: BTreeSet::new(),
            tsl_time_locals: BTreeSet::new(),
            features: DetectedCodeFeatures::default(),
            has_jsx_r3f_tag: false,
            spines: BTreeSet::new(),
            unbakeable: BTreeSet::new(),
            diagnostics: Vec::new(),
            first_custom_shader_hit: None,
        }
    }

    pub fn push_unbakeable(&mut self, diag: ShaderCapabilityDiagnostic) {
        if self.unbakeable.insert(diag.kind) {
            self.diagnostics.push(diag);
        }
    }

    fn record_import(&mut self, spec: &str) {
        if self.import_set.insert(spec.to_string()) {
            self.imports.push(spec.to_string());
        }
        if spec == "three/webgpu" || spec == "three/tsl" || spec.starts_with("three/tsl/") {
            self.features.has_web_gpu_tsl = true;
        }
        if spec == "@react-three/fiber" || spec == "@react-three/drei" || spec.starts_with("@react-three/") {
            self.features.has_r3f = true;
        }
        if spec == "three-custom-shader-material" || spec.starts_with("three-custom-shader-material/") {
            self.features.has_custom_shader_material = true;
        }
    }

    fn record_custom_shader_hit(&mut self, symbol: &str, offset: u32) {
        if self.first_custom_shader_hit.is_none() {
            let line = line_number_at(self.source, offset as usize);
            self.first_custom_shader_hit = Some((symbol.to_string(), line));
        }
    }

    fn record_unbakeable_symbol(&mut self, kind: UnbakeableTermKind, name: &str, offset: u32) {
        let line = line_number_at(self.source, offset as usize);
        self.push_unbakeable(build_unbakeable_diagnostic(kind, Some(name.to_string()), Some(line)));
    }

    fn record_symbol(&mut self, name: &str, offset: u32) {
        if self.tsl_time_locals.contains(name) {
            self.record_unbakeable_symbol(UnbakeableTermKind::TimeVarying, name, offset);
        }
        match name {
            "MeshPhysicalNodeMaterial" | "meshPhysicalNodeMaterial" => {
                self.features.has_web_gpu_tsl = true;
                self.features.has_physical_material = true;
            }
            "WebGPURenderer"
            | "MeshStandardNodeMaterial"
            | "meshStandardNodeMaterial"
            | "MeshBasicNodeMaterial"
            | "meshBasicNodeMaterial"
            | "NodeMaterial"
            | "mrtNode" => self.features.has_web_gpu_tsl = true,
            "ShaderMaterial" | "shaderMaterial" => {
                self.features.has_shader_material = true;
                self.record_custom_shader_hit(name, offset);
            }
            "RawShaderMaterial" | "rawShaderMaterial" => {
                self.features.has_raw_shader_material = true;
                self.record_custom_shader_hit(name, offset);
            }
            "CustomShaderMaterial" => self.features.has_custom_shader_material = true,
            "MeshPhysicalMaterial" | "meshPhysicalMaterial" => self.features.has_physical_material = true,
            "MeshToonMaterial" | "meshToonMaterial" => {
                self.features.has_toon_material = true;
                self.record_custom_shader_hit(name, offset);
            }
            "InstancedMesh" | "instancedMesh" | "Instances" => self.features.has_instanced_mesh = true,
            "BatchedMesh" | "batchedMesh" => self.features.has_batched_mesh = true,
            "SkinnedMesh" | "skinnedMesh" => self.features.has_skinned_mesh = true,
            "CanvasTexture" => self.features.has_canvas_texture = true,
            "TubeGeometry" | "tubeGeometry" => { self.spines.insert(PrimitiveSpineKind::Tube); }
            "LatheGeometry" | "latheGeometry" => { self.spines.insert(PrimitiveSpineKind::Lathe); }
            "CylinderGeometry" | "cylinderGeometry" => { self.spines.insert(PrimitiveSpineKind::Cylinder); }
            "CapsuleGeometry" | "capsuleGeometry" => { self.spines.insert(PrimitiveSpineKind::Capsule); }
            "ConeGeometry" | "coneGeometry" => { self.spines.insert(PrimitiveSpineKind::Cone); }
            "ExtrudeGeometry" | "extrudeGeometry" => { self.spines.insert(PrimitiveSpineKind::Extrude); }
            "positionViewDirection" | "normalView" | "viewDirection" => {
                self.record_unbakeable_symbol(UnbakeableTermKind::ViewDependent, name, offset);
            }
            "screenUV" | "viewportUV" | "viewportCoordinate" | "viewportResolution" => {
                self.record_unbakeable_symbol(UnbakeableTermKind::ScreenSpace, name, offset);
            }
            "timerLocal" | "timerGlobal" | "uTime" | "u_time" | "iTime" | "elapsedTime" => {
                self.record_unbakeable_symbol(UnbakeableTermKind::TimeVarying, name, offset);
            }
            _ => {}
        }
    }

    fn record_property_name(&mut self, prop: &str, offset: u32) {
        match prop {
            "onBeforeCompile" => self.features.has_on_before_compile = true,
            "positionNode" | "displacementMap" => self.features.has_vertex_displacement = true,
            "instanceColor" | "setColorAt" => self.features.has_instance_color = true,
            "alphaTest" => self.features.has_alpha_test = true,
            "transmission" => self.features.has_transmission = true,
            "clearcoat" => self.features.has_clearcoat = true,
            "getElapsedTime" | "elapsedTime" => {
                self.record_unbakeable_symbol(UnbakeableTermKind::TimeVarying, prop, offset);
            }
            _ => self.record_symbol(prop, offset),
        }
    }

    fn scan_embedded_glsl(&mut self, raw: &str, offset: u32) {
        let base_line = line_number_at(self.source, offset as usize);
        let outcome = scan_glsl_snippet(raw, base_line);
        if outcome.has_vertex_displacement {
            self.features.has_vertex_displacement = true;
        }
        if outcome.has_custom_shader_macros {
            self.features.has_custom_shader_material = true;
        }
        for diag in outcome.diagnostics {
            self.push_unbakeable(diag);
        }
    }
}

impl<'a> Visit<'a> for AstCollector<'_> {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        if let Some(spec) = it.source.value.as_str() {
            self.record_import(spec);
            if spec == "three/tsl" || spec.starts_with("three/tsl/") {
                if let Some(specifiers) = &it.specifiers {
                    for item in specifiers {
                        if let ImportDeclarationSpecifier::ImportSpecifier(s) = item {
                            if s.imported.name().as_str() == "time" {
                                self.tsl_time_locals.insert(s.local.name.to_string());
                            }
                        }
                    }
                }
            }
        }
        walk::walk_import_declaration(self, it);
    }

    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        if let Some(spec) = it.source.value.as_str() {
            self.record_import(spec);
        }
        walk::walk_export_all_declaration(self, it);
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        if let Some(spec) = it.source.value.as_str() {
            self.record_import(spec);
        }
        for s in &it.specifiers {
            if FACTORY_NAMES.contains(&s.exported.name().as_str()) {
                self.features.has_factory_export = true;
            }
        }
        walk::walk_export_from_declaration(self, it);
    }

    fn visit_export_declaration(&mut self, it: &ExportDeclaration<'a>) {
        match &it.declaration {
            Declaration::FunctionDeclaration(f) => {
                if f.id.as_ref().is_some_and(|id| FACTORY_NAMES.contains(&id.name.as_str())) {
                    self.features.has_factory_export = true;
                }
            }
            Declaration::VariableDeclaration(v) => {
                for d in &v.declarations {
                    if let BindingPattern::BindingIdentifier(id) = &d.id {
                        if FACTORY_NAMES.contains(&id.name.as_str()) {
                            self.features.has_factory_export = true;
                        }
                    }
                }
            }
            _ => {}
        }
        walk::walk_export_declaration(self, it);
    }

    fn visit_export_named_declaration(&mut self, it: &ExportNamedDeclaration<'a>) {
        for s in &it.specifiers {
            if FACTORY_NAMES.contains(&s.exported.name().as_str()) {
                self.features.has_factory_export = true;
            }
        }
        walk::walk_export_named_declaration(self, it);
    }

    fn visit_export_default_declaration(&mut self, it: &ExportDefaultDeclaration<'a>) {
        self.features.has_default_export = true;
        walk::walk_export_default_declaration(self, it);
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        if let Expression::StringLiteral(s) = &it.source {
            if let Some(spec) = s.value.as_str() {
                self.record_import(spec);
            }
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_jsx_opening_element(&mut self, it: &JSXOpeningElement<'a>) {
        let tag_opt = match &it.name {
            JSXElementName::Identifier(ident) => Some(ident.name.as_str()),
            JSXElementName::IdentifierReference(ident) => Some(ident.name.as_str()),
            JSXElementName::MemberExpression(member) => Some(member.property.name.as_str()),
            JSXElementName::NamespacedName(_) | JSXElementName::ThisExpression(_) => None,
        };
        if let Some(tag) = tag_opt {
            if tag == "Canvas" {
                self.features.has_canvas_tag = true;
                self.has_jsx_r3f_tag = true;
                self.features.has_r3f = true;
            } else if R3F_JSX_TAGS.contains(&tag)
                || tag.bytes().next().is_some_and(|b| b.is_ascii_uppercase())
            {
                self.has_jsx_r3f_tag = true;
                self.features.has_r3f = true;
            }
            self.record_symbol(tag, it.span.start);
        }
        for attr in &it.attributes {
            if let JSXAttributeItem::Attribute(a) = attr {
                if let JSXAttributeName::Identifier(ident) = &a.name {
                    self.record_property_name(ident.name.as_str(), a.span.start);
                }
            }
        }
        walk::walk_jsx_opening_element(self, it);
    }

    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
        self.record_symbol(it.name.as_str(), it.span.start);
    }

    fn visit_static_member_expression(&mut self, it: &StaticMemberExpression<'a>) {
        let prop = it.property.name.as_str();
        if prop == "mul" {
            if let Expression::Identifier(obj) = &it.object {
                if obj.name.as_str() == "time" {
                    self.record_unbakeable_symbol(UnbakeableTermKind::TimeVarying, "time.mul", it.span.start);
                }
            }
        }
        if matches!(prop, "set" | "x" | "y" | "copy") {
            if let Expression::StaticMemberExpression(inner) = &it.object {
                let ip = inner.property.name.as_str();
                if matches!(ip, "repeat" | "offset" | "center") && looks_like_texture_receiver(&inner.object) {
                    self.features.has_texture_transform = true;
                }
            }
        } else if prop == "rotation" && looks_like_texture_receiver(&it.object) {
            self.features.has_texture_transform = true;
        }
        self.record_property_name(prop, it.property.span.start);
        walk::walk_static_member_expression(self, it);
    }

    fn visit_object_property(&mut self, it: &ObjectProperty<'a>) {
        if let PropertyKey::StaticIdentifier(id) = &it.key {
            self.record_property_name(id.name.as_str(), id.span.start);
        }
        walk::walk_object_property(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        if let Expression::Identifier(id) = &it.callee {
            if id.name.as_str() == "useFrame" {
                self.record_unbakeable_symbol(UnbakeableTermKind::TimeVarying, "useFrame", it.span.start);
            }
        }
        walk::walk_call_expression(self, it);
    }

    fn visit_string_literal(&mut self, it: &StringLiteral<'a>) {
        if let Some(s) = it.value.as_str() {
            if s.len() >= 6 {
                self.scan_embedded_glsl(s, it.span.start);
            }
        }
    }

    fn visit_template_literal(&mut self, it: &TemplateLiteral<'a>) {
        for quasi in &it.quasis {
            self.scan_embedded_glsl(quasi.value.raw.as_str(), quasi.span.start);
        }
        walk::walk_template_literal(self, it);
    }
}
