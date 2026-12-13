use egui::text::{ByteIndex, LayoutJob, LayoutSection, TextFormat};
use egui::{Color32, FontId};

use crate::theme::{ICE, TEXT_PRIMARY};

pub const SYNTAX_KEYWORD: Color32 = Color32::from_rgb(226, 149, 100);
pub const SYNTAX_STRING: Color32 = Color32::from_rgb(124, 196, 154);
pub const SYNTAX_NUMBER: Color32 = Color32::from_rgb(240, 188, 104);
pub const SYNTAX_COMMENT: Color32 = Color32::from_rgb(108, 116, 132);
pub const SYNTAX_PUNCTUATION: Color32 = Color32::from_rgb(145, 153, 168);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntaxTokenKind {
    Keyword,
    ThreeOrTsl,
    StringLit,
    NumberLit,
    Comment,
    Punctuation,
    Identifier,
    Whitespace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxSpan {
    pub kind: SyntaxTokenKind,
    pub start: usize,
    pub end: usize,
}

fn is_keyword(word: &str) -> bool {
    matches!(
        word,
        "import"
            | "export"
            | "from"
            | "default"
            | "const"
            | "let"
            | "var"
            | "function"
            | "return"
            | "if"
            | "else"
            | "for"
            | "while"
            | "do"
            | "switch"
            | "case"
            | "break"
            | "continue"
            | "new"
            | "class"
            | "extends"
            | "this"
            | "super"
            | "async"
            | "await"
            | "try"
            | "catch"
            | "finally"
            | "throw"
            | "typeof"
            | "instanceof"
            | "in"
            | "of"
            | "true"
            | "false"
            | "null"
            | "undefined"
            | "interface"
            | "type"
            | "as"
            | "uniform"
            | "varying"
            | "attribute"
            | "precision"
            | "highp"
            | "mediump"
            | "lowp"
            | "void"
            | "float"
            | "int"
            | "bool"
            | "vec2"
            | "vec3"
            | "vec4"
            | "mat3"
            | "mat4"
            | "sampler2D"
            | "struct"
            | "layout"
    )
}

fn is_three_or_tsl(word: &str) -> bool {
    matches!(
        word,
        "THREE"
            | "Canvas"
            | "Scene"
            | "Group"
            | "Mesh"
            | "InstancedMesh"
            | "BatchedMesh"
            | "BufferGeometry"
            | "BoxGeometry"
            | "SphereGeometry"
            | "CylinderGeometry"
            | "CapsuleGeometry"
            | "ConeGeometry"
            | "LatheGeometry"
            | "TubeGeometry"
            | "ExtrudeGeometry"
            | "TorusGeometry"
            | "CatmullRomCurve3"
            | "MeshStandardMaterial"
            | "MeshPhysicalMaterial"
            | "MeshPhysicalNodeMaterial"
            | "MeshStandardNodeMaterial"
            | "ShaderMaterial"
            | "RawShaderMaterial"
            | "CanvasTexture"
            | "Vector2"
            | "Vector3"
            | "Color"
            | "Matrix4"
            | "Object3D"
            | "Fn"
            | "colorNode"
            | "roughnessNode"
            | "metalnessNode"
            | "emissiveNode"
            | "normalNode"
            | "positionNode"
            | "positionLocal"
            | "positionWorld"
            | "normalLocal"
            | "normalWorld"
            | "onBeforeCompile"
            | "smoothstep"
            | "mix"
            | "sin"
            | "cos"
            | "abs"
            | "pow"
            | "clamp"
            | "dot"
            | "normalize"
            | "uv"
            | "time"
    )
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$'
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

pub fn tokenize_code_spans(code: &str) -> Vec<SyntaxSpan> {
    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut spans = Vec::with_capacity(len / 6 + 8);

    while i < len {
        let start = i;
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            spans.push(SyntaxSpan { kind: SyntaxTokenKind::Whitespace, start, end: i });
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            spans.push(SyntaxSpan { kind: SyntaxTokenKind::Comment, start, end: i });
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            spans.push(SyntaxSpan { kind: SyntaxTokenKind::Comment, start, end: i });
            continue;
        }
        if matches!(b, b'"' | b'\'' | b'`') {
            let quote = b;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            spans.push(SyntaxSpan { kind: SyntaxTokenKind::StringLit, start, end: i });
            continue;
        }
        if b.is_ascii_digit()
            || (b == b'.' && i + 1 < len && bytes[i + 1].is_ascii_digit())
        {
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric()
                    || matches!(bytes[i], b'.' | b'_' | b'+' | b'-'))
            {
                if matches!(bytes[i], b'+' | b'-')
                    && !matches!(bytes[i.saturating_sub(1)], b'e' | b'E')
                {
                    break;
                }
                i += 1;
            }
            spans.push(SyntaxSpan { kind: SyntaxTokenKind::NumberLit, start, end: i });
            continue;
        }
        if is_ident_start(b) {
            i += 1;
            while i < len && is_ident_continue(bytes[i]) {
                i += 1;
            }
            let word = &code[start..i];
            let kind = if is_keyword(word) {
                SyntaxTokenKind::Keyword
            } else if is_three_or_tsl(word) {
                SyntaxTokenKind::ThreeOrTsl
            } else {
                SyntaxTokenKind::Identifier
            };
            spans.push(SyntaxSpan { kind, start, end: i });
            continue;
        }
        let ch_len = code[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
        spans.push(SyntaxSpan { kind: SyntaxTokenKind::Punctuation, start, end: i });
    }
    spans
}

pub fn color_for_token(kind: SyntaxTokenKind) -> Color32 {
    match kind {
        SyntaxTokenKind::Keyword => SYNTAX_KEYWORD,
        SyntaxTokenKind::ThreeOrTsl => ICE,
        SyntaxTokenKind::StringLit => SYNTAX_STRING,
        SyntaxTokenKind::NumberLit => SYNTAX_NUMBER,
        SyntaxTokenKind::Comment => SYNTAX_COMMENT,
        SyntaxTokenKind::Punctuation => SYNTAX_PUNCTUATION,
        SyntaxTokenKind::Identifier | SyntaxTokenKind::Whitespace => TEXT_PRIMARY,
    }
}

fn append_no_ligature(job: &mut LayoutJob, text: &str, fmt: TextFormat) {
    let bytes = text.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let is_op = bytes[i].is_ascii_punctuation();
        let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
        if is_op {
            if start < i {
                job.append(&text[start..i], 0.0, fmt.clone());
            }
            // WHY(compat): Individual `LayoutSection` punctuation runs stop GeistMono calt ligatures (=> / -- / /=) from eating spaces.
            let s = job.text.len();
            job.text.push_str(&text[i..i + ch_len]);
            job.sections.push(LayoutSection::new(ByteIndex(s)..ByteIndex(job.text.len()), fmt.clone()));
            i += ch_len;
            start = i;
        } else {
            i += ch_len;
        }
    }
    if start < bytes.len() {
        job.append(&text[start..], 0.0, fmt);
    }
}

pub fn mono_no_ligature_layout_job(text: &str, font_size: f32, color: Color32, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let fmt = TextFormat { font_id: FontId::monospace(font_size), color, ..Default::default() };
    append_no_ligature(&mut job, text, fmt);
    job
}

pub fn highlight_code_layout_job(code: &str, font_size: f32, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let font_id = FontId::monospace(font_size);

    for span in tokenize_code_spans(code) {
        let color = color_for_token(span.kind);
        let italics = span.kind == SyntaxTokenKind::Comment;
        let fmt = TextFormat {
            font_id: font_id.clone(),
            color,
            italics,
            ..Default::default()
        };
        let slice = &code[span.start..span.end];
        if matches!(span.kind, SyntaxTokenKind::Punctuation | SyntaxTokenKind::StringLit | SyntaxTokenKind::Comment) {
            append_no_ligature(&mut job, slice, fmt);
        } else {
            job.append(slice, 0.0, fmt);
        }
    }
    job
}
