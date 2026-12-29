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
        Self { jsonrpc: JSONRPC_VERSION.into(), id, result: Some(result), error: None }
    }

    pub fn err(id: Value, code: i64, message: impl Into<String>, data: Option<Value>) -> Self {
        Self { jsonrpc: JSONRPC_VERSION.into(), id, result: None, error: Some(JsonRpcError { code, message: message.into(), data }) }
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
        let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into());
        Self { content: vec![McpContentBlock { kind: "text".into(), text }], is_error: false, structured_content: Some(payload) }
    }

    pub fn error(message: impl Into<String>) -> Self {
        let msg = message.into();
        Self { content: vec![McpContentBlock { kind: "text".into(), text: msg.clone() }], is_error: true, structured_content: Some(json!({ "error": msg })) }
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

pub(crate) fn checked_seed(args: &Value) -> Result<Option<u32>, String> {
    args.get("seed").map(|value| {
        value.as_u64().and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| format!("seed must be an integer from 0 to {}", u32::MAX))
    }).transpose()
}


pub(crate) fn checked_targets(args: &Value) -> Result<Option<Vec<t2a_types::EngineTarget>>, String> {
    args.get("targets").map(|values| {
        serde_json::from_value::<Vec<t2a_types::EngineTarget>>(values.clone())
            .map_err(|e| format!("invalid export targets: {e}"))
    }).transpose().map(|v| v.filter(|items| !items.is_empty()))
}

fn tool_def(name: &str, description: &str, input_schema: Value) -> McpToolDefinition {
    McpToolDefinition { name: name.into(), description: description.into(), input_schema }
}

pub fn mcp_tool_definitions() -> Vec<McpToolDefinition> {
    vec![
        tool_def(
            "t2a_design_from_prompt",
            "Draft a deterministic Flagship v3 (or legacy) editable Three.js concept + detailed model pair from a text prompt.",
            json!({
                "type": "object",
                "properties": {
                    "prompt": { "type": "string", "minLength": 1, "maxLength": 2048 },
                    "engine": { "type": "string", "enum": ["flagship", "legacy"], "default": "flagship" },
                    "useCodex": { "type": "boolean", "default": false },
                    "detailed": { "type": "boolean", "default": true }
                },
                "required": ["prompt"]
            }),
        ),
        tool_def(
            "t2a_customize_character",
            "Customize a FlagshipSpec (wardrobe, palette, proportions, shading, cloth preset, lighting, or full spec patch) and regenerate concept + model.",
            json!({
                "type": "object",
                "properties": {
                    "sourceCode": { "type": "string" },
                    "prompt": { "type": "string" },
                    "engine": { "type": "string", "enum": ["flagship", "legacy"] },
                    "spec": { "type": "object" },
                    "preset": { "type": "string" },
                    "artStyle": { "type": "string", "enum": ["anime", "realistic", "stylized"] },
                    "heightM": { "type": "number", "description": "Flagship adjusts heights outside 1.45 to 2.10 m and reports the adjustment in summary.", "minimum": 1.3, "maximum": 2.3 },
                    "headRatio": { "type": "number", "minimum": 5.5, "maximum": 8.0 },
                    "build": { "type": "string", "enum": ["slim", "athletic", "regular", "broad"] },
                    "hairStyle": { "type": "string" },
                    "headwear": { "type": "string" },
                    "top": { "type": "string" },
                    "outerwear": { "type": "string" },
                    "bottom": { "type": "string" },
                    "footwear": { "type": "string" },
                    "accessory": { "type": "string" },
                    "lightingMood": { "type": "string", "enum": ["studio", "daylight", "sunset", "night", "neon_rim"] },
                    "clothPreset": { "type": "string", "enum": ["pleated", "silk", "cotton", "denim", "leather"] },
                    "primaryColor": { "type": "string" },
                    "secondaryColor": { "type": "string" },
                    "accentColor": { "type": "string" },
                    "hairColor": { "type": "string" },
                    "eyeColor": { "type": "string" },
                    "skinColor": { "type": "string" },
                    "outlineWidth": { "type": "number", "minimum": 0.0, "maximum": 0.008 },
                    "animeFaceNormals": { "type": "number", "minimum": 0.0, "maximum": 1.0 },
                    "style": { "type": "string" },
                    "seed": { "type": "integer", "minimum": 0, "maximum": u32::MAX }
                }
            }),
        ),
        tool_def(
            "t2a_generate_material_3d",
            "Generate a deterministic Flagship 3D-layered procedural Three.js material module (mossy_cobblestone, forest_floor, cutaway_brick, scifi_hull, anime_plaid).",
            json!({
                "type": "object",
                "properties": {
                    "preset": { "type": "string", "enum": ["mossy_cobblestone", "forest_floor", "cutaway_brick", "scifi_hull", "anime_plaid", "mossy_stone", "brushed_plates"], "default": "mossy_cobblestone" },
                    "orientation": { "type": "string", "enum": ["wall", "floor", "ceiling"], "default": "floor" },
                    "primaryColor": { "type": "string" },
                    "secondaryColor": { "type": "string" },
                    "accentColor": { "type": "string" },
                    "seed": { "type": "integer", "minimum": 0, "maximum": u32::MAX, "default": 42 }
                }
            }),
        ),
        tool_def(
            "t2a_render_turnaround",
            "Compute an 8-view orthographic calibration turnaround specification and optionally composite a calibrated turnaround PNG from rendered views.",
            json!({
                "type": "object",
                "properties": {
                    "sourceCode": { "type": "string" },
                    "jobId": { "type": "string" },
                    "title": { "type": "string" },
                    "heightCm": { "type": "number", "default": 168.0 },
                    "headRatio": { "type": "number", "default": 6.55 },
                    "viewsDir": { "type": "string" },
                    "outputPng": { "type": "string" },
                    "triangleCount": { "type": "integer", "minimum": 0 },
                    "boneCount": { "type": "integer", "minimum": 0 },
                    "renderLive": { "type": "boolean", "default": false },
                    "outputDir": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "t2a_translate_export",
            "Validate and enqueue Three.js/R3F/TSL source code or run the Zero-Blender Flagship export pipeline (GLB, physics GLB, VRM 1.0, NeDO, physics packs, turnaround).",
            json!({
                "type": "object",
                "properties": {
                    "sourceCode": { "type": "string", "minLength": 1 },
                    "entryFile": { "type": "string", "default": "scene.js" },
                    "prompt": { "type": "string" },
                    "spec": { "type": "object" },
                    "outDir": { "type": "string" },
                    "detailed": { "type": "boolean", "default": true },
                    "targets": { "type": "array", "items": { "type": "string", "enum": t2a_types::EngineTarget::ALL_TARGETS } },
                    "textureResolution": { "type": "integer", "enum": [512, 1024, 2048, 4096] },
                    "exportVrm": { "type": "boolean", "default": true, "description": "Flagship exports only. Omit or set false with sourceCode." },
                    "exportPhysicsPacks": { "type": "boolean", "default": true },
                    "exportRiggedGlb": { "type": "boolean", "default": true },
                    "runNedoDrape": { "type": "boolean", "default": true },
                    "renderTurnaround": { "type": "boolean", "default": true },
                    "captureRes": { "type": "integer", "minimum": 256, "maximum": 2048 },
                    "bakeAo": { "type": "boolean", "default": false },
                    "runParityQa": { "type": "boolean", "default": false },
                    "dryRun": { "type": "boolean", "default": false }
                }
            }),
        ),
        tool_def(
            "t2a_inspect_asset",
            "Analyze Three.js/R3F/TSL source code capabilities or inspect an existing conversion job record and artifacts.",
            json!({
                "type": "object",
                "properties": {
                    "sourceCode": { "type": "string" },
                    "entryFile": { "type": "string", "default": "scene.js" },
                    "jobId": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "t2a_verify_quality",
            "Inspect stored parity QA metrics for a job or run 14-view FLIP/IoU/DeltaE00/Normal verification on an exported GLB.",
            json!({
                "type": "object",
                "properties": {
                    "jobId": { "type": "string" },
                    "inputGlb": { "type": "string" },
                    "refDir": { "type": "string" },
                    "outDir": { "type": "string" },
                    "target": { "type": "string", "enum": t2a_types::EngineTarget::ALL_TARGETS, "default": "canonical-glb" },
                    "captureRes": { "type": "integer", "minimum": 256, "maximum": 2048 }
                }
            }),
        ),
        tool_def(
            "t2a_studio_pair",
            "Pair with Studio using nonce + proofHex and verify studioProofHex locally, query public status, or disconnect using the active sessionId.",
            json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["pair", "status", "disconnect"] },
                    "role": { "type": "string", "enum": ["bridge", "studio"], "default": "bridge" },
                    "sessionId": { "type": "string", "description": "Active sessionId required for action='disconnect'." },
                    "nonce": { "type": "string", "minLength": 8, "maxLength": 128, "description": "Fresh per-attempt nonce bound into HMAC-SHA256 proofHex and studioProofHex." },
                    "proofHex": { "type": "string", "description": "64-char hex HMAC-SHA256(secret, 'three2asset/mcp/v1/' + role + '/' + nonce); verify returned studioProofHex locally." }
                },
                "required": ["action"]
            }),
        ),
        tool_def(
            "t2a_studio_command",
            "Execute a serialized, Studio-gated, undoable Studio bridge command (inspect, edit state, journal, or undo) using the paired sessionId.",
            json!({
                "type": "object",
                "properties": {
                    "sessionId": { "type": "string", "description": "Active sessionId returned after verifying mutual HMAC-SHA256 studioProofHex." },
                    "action": { "type": "string" },
                    "payload": { "type": "object" }
                },
                "required": ["sessionId", "action"]
            }),
        ),
        tool_def(
            "t2a_run_nedo_cloth",
            "Simulate NeDO XPBD cloth on the detailed character garment and return measured intersections, stretch, timing, and the TinyNeDO WebGPU payload.",
            json!({
                "type": "object",
                "properties": {
                    "prompt": { "type": "string" },
                    "spec": { "type": "object" },
                    "clothPreset": { "type": "string", "enum": ["pleated", "silk", "cotton", "denim", "leather"] },
                    "steps": { "type": "integer", "minimum": 1, "maximum": 240, "default": 28 },
                    "wind": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 },
                    "outDir": { "type": "string" }
                }
            }),
        ),
    ]
}

pub fn mcp_resource_definitions() -> Vec<McpResourceDefinition> {
    vec![McpResourceDefinition {
        uri: GUIDE_RESOURCE_URI.into(),
        name: "Three2Asset Authoring & MCP Guide".into(),
        description: "Canonical module contract, anatomical turnaround metrics, engine export gates, and HMAC pairing protocol.".into(),
        mime_type: "text/markdown".into(),
    }]
}

pub fn read_mcp_resource(uri: &str) -> Option<Value> {
    if uri != GUIDE_RESOURCE_URI { return None; }
    let guide = [
        "# Three2Asset Authoring & Local MCP Guide", "",
        "## Module Contract",
        "- Import only `three` (`import * as THREE from \"three\";`) and export `createScene()` returning a `THREE.Scene`.",
        "- Keep editable parameters on one line `const SPEC = {...};` and switch fidelity via `const DETAILED = false|true;`.",
        "- Place geometry inside `T2A_Assembly`, name swappable/moving groups `T2A_Part_*` with origins on pivots, metres, Y-up.", "",
        "## Engine Hard Gates",
        "- Keep `.vrm` avatars uncompressed; never run meshopt packing on VRM exports.",
        "- Unity `glTFast 6.2`: forbid `-cz`, `-ce khr`, `-tw`.",
        "- Godot 4 and Unreal 5 Interchange: pass `-noq`.",
        "- Roblox: `<= 20,000` triangles per MeshPart with unpacked `SurfaceAppearance` maps.", "",
        "## Local Studio Pairing Protocol",
        "- Issue the 5-minute one-time pairing challenge and Inspect/Control grant locally inside Studio (never remotely over MCP or HTTP).",
        "- Compute `proofHex = HMAC-SHA256(secret, \"three2asset/mcp/v1/\" + role + \"/\" + nonce)` locally; never transmit the plaintext secret.",
        "- Send `t2a_studio_pair` with `{ action: \"pair\", nonce, proofHex }` and verify the returned `studioProofHex` locally.",
        "- `inspect` permits read-only queries; `control` permits serialized, undoable edits when Studio is not busy.",
    ].join("\n");
    Some(json!({ "contents": [{ "uri": GUIDE_RESOURCE_URI, "mimeType": "text/markdown", "text": guide }] }))
}

pub fn mcp_prompt_definitions() -> Vec<McpPromptDefinition> {
    vec![McpPromptDefinition {
        name: AUTHORING_PROMPT_NAME.into(),
        description: "Structured authoring prompt for generating a Three2Asset-compliant Three.js/TSL module.".into(),
        arguments: vec![
            McpPromptArgument { name: "subject".into(), description: "Visual subject description (character, vehicle, prop, or 3D material).".into(), required: true },
            McpPromptArgument { name: "targetEngine".into(), description: "Optional engine target (unity, unreal, godot, roblox, canonical-glb).".into(), required: false },
        ],
    }]
}

pub fn get_mcp_prompt(name: &str, args: Option<&Value>) -> Option<Value> {
    if name != AUTHORING_PROMPT_NAME { return None; }
    let subject = args.and_then(|v| v.get("subject")).and_then(Value::as_str).unwrap_or("stylized explorer character");
    let target = args.and_then(|v| v.get("targetEngine")).and_then(Value::as_str).unwrap_or("canonical-glb");
    let text = format!(
        "Author a self-contained Three.js ES module for \"{subject}\" targeting {target}. \
         Use `import * as THREE from \"three\";`, a single-line `const SPEC = {{...}};`, `const DETAILED = true;`, \
         `export function createScene()`, root group `T2A_Assembly`, pivoted `T2A_Part_*` groups, metres, Y-up, \
         clean UVs, and deterministic procedural geometry with zero external network calls."
    );
    Some(json!({ "description": "Three2Asset deterministic module authoring prompt", "messages": [{ "role": "user", "content": { "type": "text", "text": text } }] }))
}
