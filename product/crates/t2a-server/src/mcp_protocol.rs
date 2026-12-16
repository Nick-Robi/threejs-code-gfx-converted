use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const JSONRPC_VERSION: &str = "2.0";
pub const MCP_PROTOCOL_VERSION: &str = "2025-03-26";
pub const MCP_SERVER_NAME: &str = "three2asset";
pub const GUIDE_RESOURCE_URI: &str = "three2asset://guide";
pub const AUTHORING_PROMPT_NAME: &str = "three2asset_authoring_guide";

pub const ERR_PARSE: i64 = -32700;
pub const ERR_INVALID_REQUEST: i64 = -32600;
pub const ERR_METHOD_NOT_FOUND: i64 = -32601;
pub const ERR_INVALID_PARAMS: i64 = -32602;
pub const ERR_INTERNAL: i64 = -32603;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    #[serde(default)]
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

impl JsonRpcResponse {
    pub fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Value, code: i64, message: impl Into<String>, data: Option<Value>) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id,
            result: None,
            error: Some(JsonRpcError {
                code,
                message: message.into(),
                data,
            }),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpContentBlock {
    #[serde(rename = "type")]
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolCallResult {
    pub content: Vec<McpContentBlock>,
    pub is_error: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structured_content: Option<Value>,
}

impl McpToolCallResult {
    pub fn ok_json(payload: Value) -> Self {
        let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string());
        Self {
            content: vec![McpContentBlock {
                kind: "text".to_string(),
                text,
            }],
            is_error: false,
            structured_content: Some(payload),
        }
    }

    pub fn error(message: impl Into<String>) -> Self {
        let msg = message.into();
        Self {
            content: vec![McpContentBlock {
                kind: "text".to_string(),
                text: msg.clone(),
            }],
            is_error: true,
            structured_content: Some(json!({ "error": msg })),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpResourceDefinition {
    pub uri: String,
    pub name: String,
    pub description: String,
    pub mime_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpPromptArgument {
    pub name: String,
    pub description: String,
    pub required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpPromptDefinition {
    pub name: String,
    pub description: String,
    pub arguments: Vec<McpPromptArgument>,
}

pub fn mcp_tool_definitions() -> Vec<McpToolDefinition> {
    vec![
        McpToolDefinition {
            name: "t2a_design_from_prompt".to_string(),
            description: "Draft a deterministic editable Three.js concept + detailed model pair from a text prompt.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "prompt": { "type": "string", "minLength": 1, "maxLength": 2048 },
                    "useCodex": { "type": "boolean", "default": false },
                    "detailed": { "type": "boolean", "default": true }
                },
                "required": ["prompt"]
            }),
        },
        McpToolDefinition {
            name: "t2a_customize_character".to_string(),
            description: "Customize a Three2Asset character SPEC (height, build, palette, style, accessory, seed) and regenerate concept + model.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "sourceCode": { "type": "string" },
                    "prompt": { "type": "string" },
                    "heightM": { "type": "number", "minimum": 1.3, "maximum": 2.3 },
                    "build": { "type": "string", "enum": ["regular", "slim", "broad"] },
                    "primaryColor": { "type": "string" },
                    "accentColor": { "type": "string" },
                    "style": { "type": "string", "enum": ["explorer", "pilot", "character"] },
                    "accessory": { "type": "string", "enum": ["none", "backpack", "hat"] },
                    "seed": { "type": "integer", "minimum": 0 }
                }
            }),
        },
        McpToolDefinition {
            name: "t2a_generate_material_3d".to_string(),
            description: "Generate a deterministic 3D-layered procedural Three.js material surface module with orientation, POM depth, and hex-tiling controls.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "preset": { "type": "string", "enum": ["mossy_stone", "cutaway_brick", "brushed_plates", "forest_floor"], "default": "mossy_stone" },
                    "orientation": { "type": "string", "enum": ["wall", "floor", "ceiling"], "default": "floor" },
                    "tileSizeM": { "type": "number", "minimum": 0.25, "maximum": 8.0, "default": 1.0 },
                    "roughnessContrast": { "type": "number", "minimum": 0.0, "maximum": 1.0, "default": 0.65 },
                    "pomDepth": { "type": "number", "minimum": 0.0, "maximum": 0.25, "default": 0.04 },
                    "hexTiling": { "type": "boolean", "default": true },
                    "seed": { "type": "integer", "minimum": 0, "default": 42 }
                }
            }),
        },
        McpToolDefinition {
            name: "t2a_render_turnaround".to_string(),
            description: "Compute an 8-view orthographic calibration turnaround specification (head mm ticks, anatomical cm landmarks) and optionally capture live lit views.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "sourceCode": { "type": "string" },
                    "jobId": { "type": "string" },
                    "title": { "type": "string" },
                    "heightCm": { "type": "number", "default": 168.0 },
                    "headRatio": { "type": "number", "default": 6.55 },
                    "renderLive": { "type": "boolean", "default": false },
                    "outputDir": { "type": "string" }
                }
            }),
        },
        McpToolDefinition {
            name: "t2a_translate_export".to_string(),
            description: "Validate and enqueue a Three.js/R3F/TSL source module for multi-engine 1:1 asset translation and export.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "sourceCode": { "type": "string", "minLength": 1 },
                    "entryFile": { "type": "string", "default": "scene.js" },
                    "targets": { "type": "array", "items": { "type": "string" } },
                    "textureResolution": { "type": "integer", "enum": [512, 1024, 2048, 4096] },
                    "bakeAo": { "type": "boolean", "default": true },
                    "runParityQa": { "type": "boolean", "default": true },
                    "dryRun": { "type": "boolean", "default": false }
                },
                "required": ["sourceCode"]
            }),
        },
        McpToolDefinition {
            name: "t2a_inspect_asset".to_string(),
            description: "Analyze Three.js/R3F/TSL source code capabilities or inspect an existing conversion job record and artifacts.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "sourceCode": { "type": "string" },
                    "entryFile": { "type": "string", "default": "scene.js" },
                    "jobId": { "type": "string" }
                }
            }),
        },
        McpToolDefinition {
            name: "t2a_verify_quality".to_string(),
            description: "Inspect stored parity QA metrics for a job or run 14-view FLIP/IoU/DeltaE00/Normal verification on an exported GLB.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "jobId": { "type": "string" },
                    "inputGlb": { "type": "string" },
                    "refDir": { "type": "string" },
                    "outDir": { "type": "string" },
                    "target": { "type": "string", "default": "canonical-glb" },
                    "captureRes": { "type": "integer", "minimum": 256, "maximum": 2048 }
                }
            }),
        },
        McpToolDefinition {
            name: "t2a_studio_pair".to_string(),
            description: "Manage one-time UUIDv4 HMAC-SHA256 pairing, Inspect/Control permissions, and busy state for the local Studio bridge.".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["start", "pair", "status", "set_permission", "set_busy", "disconnect"] },
                    "role": { "type": "string", "enum": ["bridge", "studio"], "default": "bridge" },
                    "nonce": { "type": "string" },
                    "proofHex": { "type": "string" },
                    "permission": { "type": "string", "enum": ["inspect", "control"] },
                    "busy": { "type": "boolean" }
                },
                "required": ["action"]
            }),
        },
        McpToolDefinition {
            name: "t2a_studio_control".to_string(),
            description: "Execute a serialized, permission-checked, undoable Studio bridge command (inspect, edit state, journal, or undo).".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string" },
                    "action": { "type": "string" },
                    "payload": { "type": "object" },
                    "readonly": { "type": "boolean" }
                },
                "required": ["action"]
            }),
        },
    ]
}

pub fn mcp_resource_definitions() -> Vec<McpResourceDefinition> {
    vec![McpResourceDefinition {
        uri: GUIDE_RESOURCE_URI.to_string(),
        name: "Three2Asset Authoring & MCP Guide".to_string(),
        description: "Canonical module contract, anatomical turnaround metrics, engine export gates, and HMAC pairing protocol.".to_string(),
        mime_type: "text/markdown".to_string(),
    }]
}

pub fn read_mcp_resource(uri: &str) -> Option<Value> {
    if uri != GUIDE_RESOURCE_URI {
        return None;
    }
    let guide = [
        "# Three2Asset Authoring & Local MCP Guide",
        "",
        "## Module Contract",
        "- Import only `three` (`import * as THREE from \"three\";`) and export `createScene()` returning a `THREE.Scene`.",
        "- Keep editable parameters on one line `const SPEC = {...};` and switch fidelity via `const DETAILED = false|true;`.",
        "- Place geometry inside `T2A_Assembly`, name swappable/moving groups `T2A_Part_*` with origins on pivots, metres, Y-up.",
        "",
        "## Engine Hard Gates",
        "- Never run `gltfpack` on `.vrm` files.",
        "- Unity `glTFast 6.2`: forbid `-cz`, `-ce khr`, `-tw`.",
        "- Godot 4 and Unreal 5 Interchange: pass `-noq`.",
        "- Roblox: `<= 20,000` triangles per MeshPart with unpacked `SurfaceAppearance` maps.",
        "",
        "## Local Studio Pairing Protocol",
        "- Start a 5-minute one-time UUIDv4 pairing challenge (`t2a_studio_pair` action `start`).",
        "- Compute role-bound `HMAC-SHA256(code, \"three2asset/mcp/v1/\" + role + \"/\" + nonce)`.",
        "- Complete pairing via `pair`; the code is discarded immediately after pairing.",
        "- `inspect` permits read-only queries; `control` permits serialized, undoable edits when Studio is not busy.",
    ]
    .join("\n");
    Some(json!({
        "contents": [{
            "uri": GUIDE_RESOURCE_URI,
            "mimeType": "text/markdown",
            "text": guide
        }]
    }))
}

pub fn mcp_prompt_definitions() -> Vec<McpPromptDefinition> {
    vec![McpPromptDefinition {
        name: AUTHORING_PROMPT_NAME.to_string(),
        description: "Structured authoring prompt for generating a Three2Asset-compliant Three.js/TSL module.".to_string(),
        arguments: vec![
            McpPromptArgument {
                name: "subject".to_string(),
                description: "Visual subject description (character, vehicle, prop, or 3D material).".to_string(),
                required: true,
            },
            McpPromptArgument {
                name: "targetEngine".to_string(),
                description: "Optional engine target (unity, unreal, godot, roblox, canonical-glb).".to_string(),
                required: false,
            },
        ],
    }]
}

pub fn get_mcp_prompt(name: &str, args: Option<&Value>) -> Option<Value> {
    if name != AUTHORING_PROMPT_NAME {
        return None;
    }
    let subject = args
        .and_then(|v| v.get("subject"))
        .and_then(Value::as_str)
        .unwrap_or("stylized explorer character");
    let target = args
        .and_then(|v| v.get("targetEngine"))
        .and_then(Value::as_str)
        .unwrap_or("canonical-glb");
    let text = format!(
        "Author a self-contained Three.js ES module for \"{subject}\" targeting {target}. \
         Use `import * as THREE from \"three\";`, a single-line `const SPEC = {{...}};`, `const DETAILED = true;`, \
         `export function createScene()`, root group `T2A_Assembly`, pivoted `T2A_Part_*` groups, metres, Y-up, \
         clean UVs, and deterministic procedural geometry with zero external network calls."
    );
    Some(json!({
        "description": "Three2Asset deterministic module authoring prompt",
        "messages": [{
            "role": "user",
            "content": { "type": "text", "text": text }
        }]
    }))
}
