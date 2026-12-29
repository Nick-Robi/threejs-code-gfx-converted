use t2a_types::{ShaderCapabilityDiagnostic, ShaderDiagnosticSeverity, UnbakeableTermKind};

pub struct GlslScanOutcome {
    pub diagnostics: Vec<ShaderCapabilityDiagnostic>,
    pub has_vertex_displacement: bool,
    pub has_custom_shader_macros: bool,
}

const VIEW_DEPENDENT_TOKENS: &[&str] = &[
    "cameraPosition",
    "viewDir",
    "vViewPosition",
    "cameraViewMatrix",
    "positionViewDirection",
    "normalView",
    "viewDirection",
];

const SCREEN_SPACE_TOKENS: &[&str] = &[
    "gl_FragCoord",
    "screenUV",
    "viewportUV",
    "viewportCoordinate",
    "viewportResolution",
];

const RAYMARCH_TOKENS: &[&str] = &[
    "raymarch",
    "sdSphere",
    "sdBox",
    "sdTorus",
    "sdCapsule",
    "sdOctahedron",
    "marchSteps",
];

const TIME_TOKENS: &[&str] = &[
    "uTime",
    "u_time",
    "iTime",
    "elapsedTime",
    "getElapsedTime",
    "timerLocal",
    "timerGlobal",
];

const CSM_TOKENS: &[&str] = &[
    "csm_Position",
    "csm_DiffuseColor",
    "csm_FragColor",
    "csm_Roughness",
    "csm_Metalness",
];

pub fn build_unbakeable_diagnostic(
    kind: UnbakeableTermKind,
    symbol: Option<String>,
    line: Option<u32>,
) -> ShaderCapabilityDiagnostic {
    let (code, severity, message, remediation) = match kind {
        UnbakeableTermKind::ViewDependent => (
            "T2A_UNBAKEABLE_VIEW_DEPENDENT",
            ShaderDiagnosticSeverity::Warning,
            "View-dependent shading term detected; baked textures capture a single frozen view angle and lose live Fresnel/camera parallax.",
            "Replace view-dependent Fresnel with physical IOR/clearcoat/sheen PBR parameters or accept unlit/static approximation.",
        ),
        UnbakeableTermKind::ScreenSpace => (
            "T2A_UNBAKEABLE_SCREEN_SPACE",
            ShaderDiagnosticSeverity::Warning,
            "Screen-space coordinate term detected; UV-space baking has no camera viewport pixel coordinate.",
            "Express procedural patterns in object-space (positionLocal), world-space (positionWorld), or explicit UV space.",
        ),
        UnbakeableTermKind::RaymarchSdf => (
            "T2A_UNBAKEABLE_RAYMARCH_SDF",
            ShaderDiagnosticSeverity::Error,
            "Raymarched SDF shader detected; volumetric raymarching cannot be represented as a single surface texture map.",
            "Polygonize the SDF field to explicit mesh geometry (e.g. marching cubes / manifold) before texture baking.",
        ),
        UnbakeableTermKind::TimeVarying => (
            "T2A_UNBAKEABLE_TIME_VARYING",
            ShaderDiagnosticSeverity::Warning,
            "Time-varying shading is baked at freezeTimeSec. Geometry animation is sampled separately for supported scenes.",
            "Set ConversionOptions.freezeTimeSec to the desired hero frame or export animated shaders as engine-native materials.",
        ),
        UnbakeableTermKind::CustomShaderUnlit => (
            "T2A_CUSTOM_SHADER_UNLIT_BAKE",
            ShaderDiagnosticSeverity::Warning,
            "Custom ShaderMaterial/ToonMaterial bypasses standard PBR lights and will bake fragment output to KHR_materials_unlit.",
            "Use MeshStandardMaterial/MeshPhysicalMaterial with onBeforeCompile or TSL NodeMaterial for full PBR channel baking.",
        ),
        UnbakeableTermKind::Postprocessing => (
            "T2A_UNBAKEABLE_POSTPROCESSING",
            ShaderDiagnosticSeverity::Warning,
            "Post-processing pass detected; screen-space post effects are excluded from surface texture baking.",
            "Move material look effects into physical PBR or emissive channels on the asset material.",
        ),
        UnbakeableTermKind::DynamicEnv => (
            "T2A_UNBAKEABLE_DYNAMIC_ENV",
            ShaderDiagnosticSeverity::Warning,
            "Dynamic environment probe detected; baked PBR textures rely on the target engine environment map.",
            "Export metallic/roughness PBR maps so target engines evaluate reflections dynamically.",
        ),
    };
    ShaderCapabilityDiagnostic {
        code: code.to_string(),
        severity,
        kind,
        message: message.to_string(),
        symbol,
        line,
        remediation: remediation.to_string(),
    }
}

pub fn line_number_at(source: &str, byte_offset: usize) -> u32 {
    let clamped = byte_offset.min(source.len());
    source.as_bytes()[..clamped]
        .iter()
        .filter(|&&b| b == b'\n')
        .count() as u32
        + 1
}

pub fn strip_glsl_comments(input: &str) -> String {
    let bytes = input.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;
    while i < n {
        if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < n && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < n && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            out.push(' ');
            i += 2;
            while i < n && !(bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/')) {
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(n);
            continue;
        }
        let ch = input[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub fn find_ident_token<'a>(
    text: &str,
    tokens: &'a [&'a str],
    case_insensitive: bool,
) -> Option<(usize, &'a str)> {
    let haystack_owned;
    let hay = if case_insensitive {
        haystack_owned = text.to_ascii_lowercase();
        haystack_owned.as_str()
    } else {
        text
    };
    let h_bytes = hay.as_bytes();
    let mut best: Option<(usize, &'a str)> = None;
    for &tok in tokens {
        let needle_owned;
        let needle = if case_insensitive {
            needle_owned = tok.to_ascii_lowercase();
            needle_owned.as_str()
        } else {
            tok
        };
        let mut start = 0;
        while let Some(pos) = hay[start..].find(needle) {
            let abs = start + pos;
            let end = abs + needle.len();
            let left_ok = abs == 0 || !is_ident_byte(h_bytes[abs - 1]);
            let right_ok = end >= h_bytes.len() || !is_ident_byte(h_bytes[end]);
            if left_ok && right_ok {
                if best.is_none_or(|(b_pos, _)| abs < b_pos) {
                    best = Some((abs, tok));
                }
                break;
            }
            start = abs + hay[abs..].chars().next().map_or(1, char::len_utf8);
        }
    }
    best
}

fn has_assignment_to(text: &str, ident: &str, allow_plain_eq: bool) -> bool {
    let bytes = text.as_bytes();
    let mut start = 0;
    while let Some(pos) = text[start..].find(ident) {
        let abs = start + pos;
        let mut cur = abs + ident.len();
        let left_ok = abs == 0 || !is_ident_byte(bytes[abs - 1]);
        if left_ok && (cur >= bytes.len() || !is_ident_byte(bytes[cur])) {
            while cur < bytes.len() && bytes[cur].is_ascii_whitespace() {
                cur += 1;
            }
            if cur + 1 < bytes.len()
                && matches!(bytes[cur], b'+' | b'-' | b'*')
                && bytes[cur + 1] == b'='
            {
                return true;
            }
            if allow_plain_eq
                && cur < bytes.len()
                && bytes[cur] == b'='
                && (cur + 1 >= bytes.len() || bytes[cur + 1] != b'=')
            {
                return true;
            }
        }
        start = abs + text[abs..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

fn has_raymarch_march_expr(text: &str) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    for (origin, dir) in [("ro", "rd"), ("rayorigin", "raydir")] {
        let mut start = 0;
        while let Some((offset, _)) = find_ident_token(&lower[start..], &[origin], false) {
            let pos = start + offset;
            start = pos + origin.len();
            let tail = lower[start..].trim_start();
            if let Some(after_plus) = tail.strip_prefix('+') {
                if let Some(after_dir) = after_plus.trim_start().strip_prefix(dir) {
                    if after_dir.trim_start().starts_with('*') {
                        return Some(pos);
                    }
                }
            }
        }
    }
    None
}

pub fn scan_glsl_snippet(raw_snippet: &str, base_line: u32) -> GlslScanOutcome {
    let cleaned = strip_glsl_comments(raw_snippet);
    let mut diagnostics = Vec::new();
    let line_of = |offset: usize| base_line + line_number_at(&cleaned, offset) - 1;

    if let Some((off, sym)) = find_ident_token(&cleaned, VIEW_DEPENDENT_TOKENS, false) {
        diagnostics.push(build_unbakeable_diagnostic(
            UnbakeableTermKind::ViewDependent,
            Some(sym.to_string()),
            Some(line_of(off)),
        ));
    }
    if let Some((off, sym)) = find_ident_token(&cleaned, SCREEN_SPACE_TOKENS, false) {
        diagnostics.push(build_unbakeable_diagnostic(
            UnbakeableTermKind::ScreenSpace,
            Some(sym.to_string()),
            Some(line_of(off)),
        ));
    }
    if let Some((off, sym)) = find_ident_token(&cleaned, RAYMARCH_TOKENS, true) {
        diagnostics.push(build_unbakeable_diagnostic(
            UnbakeableTermKind::RaymarchSdf,
            Some(sym.to_string()),
            Some(line_of(off)),
        ));
    } else if let Some(off) = has_raymarch_march_expr(&cleaned) {
        diagnostics.push(build_unbakeable_diagnostic(
            UnbakeableTermKind::RaymarchSdf,
            Some("raymarch".to_string()),
            Some(line_of(off)),
        ));
    }
    if let Some((off, sym)) = find_ident_token(&cleaned, TIME_TOKENS, false) {
        diagnostics.push(build_unbakeable_diagnostic(
            UnbakeableTermKind::TimeVarying,
            Some(sym.to_string()),
            Some(line_of(off)),
        ));
    }

    let has_csm_pos = find_ident_token(&cleaned, &["csm_Position"], false).is_some();
    let has_custom_shader_macros = find_ident_token(&cleaned, CSM_TOKENS, false).is_some();
    let has_vertex_displacement = has_csm_pos
        || has_assignment_to(&cleaned, "transformed", true)
        || has_assignment_to(&cleaned, "gl_Position", false);

    GlslScanOutcome {
        diagnostics,
        has_vertex_displacement,
        has_custom_shader_macros,
    }
}
