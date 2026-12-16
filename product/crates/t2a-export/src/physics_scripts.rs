use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;
use t2a_types::{CharacterPhysicsIr, ColliderShapeKind, T2aResult, TinyNedoWebGpuPayload, WardrobeZoneManifest};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhysicsScriptBundle {
    pub unity_physics_setup_cs: String,
    pub unity_wardrobe_controller_cs: String,
    pub godot_physics_setup_gd: String,
    pub ue5_physics_manifest_json: String,
    pub ue5_physics_import_py: String,
    pub web_tiny_nedo_runtime_mjs: String,
}

fn csharp_verbatim_escape(raw: &str) -> String { raw.replace('"', "\"\"") }

pub fn render_unity_physics_setup(asset_name: &str, physics: &CharacterPhysicsIr) -> T2aResult<String> {
    let escaped = csharp_verbatim_escape(&serde_json::to_string(physics)?);
    let w = physics.wind;
    let mut init_rows = String::new();
    for c in &physics.colliders {
        init_rows.push_str(&format!(
            "            RegisterCollider(\"{}\", {}, new Vector3({}f, {}f, {}f), new Vector3({}f, {}f, {}f), {}f);\n",
            c.bone_name, matches!(c.shape, ColliderShapeKind::Capsule),
            c.offset[0], c.offset[1], c.offset[2], c.tail[0], c.tail[1], c.tail[2], c.radius
        ));
    }
    for ch in &physics.springs {
        for j in &ch.joints {
            init_rows.push_str(&format!(
                "            RegisterSpring(\"{}\", {}f, {}f, {}f, {}f, {}f);\n",
                j.bone_name, j.stiffness, j.drag, j.gravity_power, j.hit_radius, ch.wind_scale
            ));
        }
    }
    for z in &physics.jiggle_zones {
        init_rows.push_str(&format!(
            "            RegisterJiggle(\"{}\", {}f, {}f, {}f, {}f);\n",
            z.bone_name, z.stiffness, z.damping, z.squash_limit, z.gravity_scale
        ));
    }
    Ok(format!(
r#"using System;
using System.Collections.Generic;
using UnityEngine;

namespace Three2Asset.Physics {{
    public sealed class T2A_PhysicsSetup : MonoBehaviour {{
        public const string AssetName = "{asset_name}";
        public const string EmbeddedPhysicsJson = @"{escaped}";
        public Vector3 wind = new Vector3({wx}f, {wy}f, {wz}f);
        private sealed class SpringNode {{ public Transform Bone; public Vector3 Prev, Curr, RestDir; public float Len, Stiff, Drag, Grav, Rad, Wind; }}
        private sealed class ColliderNode {{ public Transform Bone; public bool Capsule; public Vector3 Offset, Tail; public float Rad; }}
        private sealed class JiggleNode {{ public Transform Bone; public Vector3 Rest, Offset, Vel; public float Stiff, Damp, Limit, Grav; }}
        private readonly List<SpringNode> _springs = new();
        private readonly List<ColliderNode> _colliders = new();
        private readonly List<JiggleNode> _jiggles = new();

        private void Awake() {{
{init_rows}        }}
        private Transform FindBone(string n) {{ foreach (var t in GetComponentsInChildren<Transform>(true)) if (string.Equals(t.name, n, StringComparison.OrdinalIgnoreCase)) return t; return null; }}
        private void RegisterCollider(string bone, bool cap, Vector3 off, Vector3 tail, float rad) {{ var b = FindBone(bone); if (b != null) _colliders.Add(new ColliderNode {{ Bone = b, Capsule = cap, Offset = off, Tail = tail, Rad = rad }}); }}
        private void RegisterSpring(string bone, float st, float dr, float gr, float rad, float ws) {{
            var b = FindBone(bone); if (b == null) return;
            var dir = b.childCount > 0 ? (b.GetChild(0).position - b.position).normalized : Vector3.down;
            var len = b.childCount > 0 ? Mathf.Max(0.04f, Vector3.Distance(b.position, b.GetChild(0).position)) : 0.12f;
            var tail = b.position + dir * len;
            _springs.Add(new SpringNode {{ Bone = b, Prev = tail, Curr = tail, RestDir = b.InverseTransformDirection(dir), Len = len, Stiff = st, Drag = dr, Grav = gr, Rad = rad, Wind = ws }});
        }}
        private void RegisterJiggle(string bone, float st, float dm, float lim, float gr) {{ var b = FindBone(bone); if (b != null) _jiggles.Add(new JiggleNode {{ Bone = b, Rest = b.localPosition, Stiff = st, Damp = dm, Limit = lim, Grav = gr }}); }}
        private Vector3 ProjectOut(Vector3 p, float hitRad) {{
            foreach (var c in _colliders) {{
                var a = c.Bone.TransformPoint(c.Offset);
                var closest = a;
                if (c.Capsule) {{ var ab = c.Bone.TransformPoint(c.Tail) - a; var t = ab.sqrMagnitude > 1e-8f ? Mathf.Clamp01(Vector3.Dot(p - a, ab) / ab.sqrMagnitude) : 0f; closest = a + ab * t; }}
                var d = p - closest; var dist = d.magnitude; var minR = c.Rad + hitRad;
                if (dist < minR) p = closest + (dist > 1e-6f ? d / dist : Vector3.up) * minR;
            }}
            return p;
        }}
        private void LateUpdate() {{
            float dt = Mathf.Min(Time.deltaTime, 0.033f); if (dt <= 1e-5f) return;
            foreach (var s in _springs) {{
                var restW = s.Bone.parent != null ? s.Bone.parent.TransformDirection(s.RestDir) : s.RestDir;
                var next = s.Curr + (s.Curr - s.Prev) * (1f - Mathf.Clamp01(s.Drag)) + (restW * s.Stiff + Vector3.down * s.Grav + wind * s.Wind) * dt;
                next = s.Bone.position + (next - s.Bone.position).normalized * s.Len;
                next = ProjectOut(next, s.Rad);
                next = s.Bone.position + (next - s.Bone.position).normalized * s.Len;
                s.Prev = s.Curr; s.Curr = next;
                s.Bone.rotation = Quaternion.FromToRotation(restW, (next - s.Bone.position).normalized) * s.Bone.rotation;
            }}
            foreach (var j in _jiggles) {{
                var acc = -j.Stiff * 40f * j.Offset - j.Damp * 12f * j.Vel + Vector3.down * (9.81f * j.Grav * 0.02f) + wind * 0.15f;
                j.Vel += acc * dt; j.Offset = Vector3.ClampMagnitude(j.Offset + j.Vel * dt, j.Limit);
                j.Bone.localPosition = j.Rest + j.Offset;
            }}
        }}
    }}
}}
"#, wx = w[0], wy = w[1], wz = w[2]))
}

pub fn render_unity_wardrobe_controller(asset_name: &str, wardrobe: &WardrobeZoneManifest) -> T2aResult<String> {
    let escaped = csharp_verbatim_escape(&serde_json::to_string(wardrobe)?);
    let mut zone_rows = String::new();
    for z in &wardrobe.zones {
        zone_rows.push_str(&format!(
            "            new ZoneSlot {{ Slot = \"{}\", MeshName = \"{}\", LayerOrder = {}, Removable = {} }},\n",
            z.slot, z.mesh_name, z.layer_order, z.removable
        ));
    }
    Ok(format!(
r#"using System;
using System.Collections.Generic;
using UnityEngine;

namespace Three2Asset.Wardrobe {{
    public sealed class T2A_WardrobeController : MonoBehaviour {{
        public const string AssetName = "{asset_name}";
        public const string WardrobeManifestJson = @"{escaped}";
        [Serializable] public struct ZoneSlot {{ public string Slot; public string MeshName; public int LayerOrder; public bool Removable; }}
        public ZoneSlot[] slots = new ZoneSlot[] {{
{zone_rows}        }};
        private readonly Dictionary<string, Renderer> _renderers = new(StringComparer.OrdinalIgnoreCase);
        private void Awake() {{ foreach (var r in GetComponentsInChildren<Renderer>(true)) _renderers[r.gameObject.name] = r; }}
        public bool SetSlotVisible(string slot, bool visible) {{
            foreach (var z in slots) {{
                if (!string.Equals(z.Slot, slot, StringComparison.OrdinalIgnoreCase)) continue;
                if (!visible && !z.Removable) return false;
                if (_renderers.TryGetValue(z.MeshName, out var r)) {{ r.enabled = visible; return true; }}
            }}
            return false;
        }}
        public bool ToggleSlot(string slot) {{
            foreach (var z in slots)
                if (string.Equals(z.Slot, slot, StringComparison.OrdinalIgnoreCase) && _renderers.TryGetValue(z.MeshName, out var r)) return SetSlotVisible(slot, !r.enabled);
            return false;
        }}
    }}
}}
"#))
}

pub fn render_godot_physics_setup(asset_name: &str, physics: &CharacterPhysicsIr, wardrobe: &WardrobeZoneManifest) -> T2aResult<String> {
    let phys_lit = serde_json::to_string(&serde_json::to_string(physics)?)?;
    let ward_lit = serde_json::to_string(&serde_json::to_string(wardrobe)?)?;
    Ok(format!(
r#"@tool
extends Node3D

const ASSET_NAME := "{asset_name}"
const PHYSICS_JSON := {phys_lit}
const WARDROBE_JSON := {ward_lit}

@export var skeleton_path: NodePath
@export var wind := Vector3({wx}, {wy}, {wz})
var _skeleton: Skeleton3D
var _config: Dictionary = {{}}
var _wardrobe: Dictionary = {{}}
var _tails: Dictionary = {{}}
var _prev_tails: Dictionary = {{}}

func _ready() -> void:
	_config = JSON.parse_string(PHYSICS_JSON)
	_wardrobe = JSON.parse_string(WARDROBE_JSON)
	_skeleton = get_node_or_null(skeleton_path) as Skeleton3D if skeleton_path != NodePath() else find_child("Skeleton3D", true, false) as Skeleton3D

func _physics_process(delta: float) -> void:
	if _skeleton == null or delta <= 0.0: return
	var dt := minf(delta, 0.033)
	for chain in _config.get("springs", []):
		var wscale := float(chain.get("windScale", 1.0))
		for j in chain.get("joints", []):
			var bname := str(j.get("boneName", ""))
			var idx := _skeleton.find_bone(bname)
			if idx < 0: continue
			var pose := _skeleton.get_bone_global_pose(idx)
			var head := pose.origin
			var rest_dir := -pose.basis.y.normalized()
			var curr: Vector3 = _tails.get(bname, head + rest_dir * 0.12)
			var prev: Vector3 = _prev_tails.get(bname, curr)
			var next := curr + (curr - prev) * (1.0 - clampf(float(j.get("drag", 0.25)), 0.0, 0.98)) + (rest_dir * float(j.get("stiffness", 0.5)) + Vector3(0.0, -1.0, 0.0) * float(j.get("gravityPower", 0.3)) + wind * wscale) * dt
			_prev_tails[bname] = curr
			_tails[bname] = head + (next - head).normalized() * 0.12

func set_wardrobe_slot(slot_name: String, visible_state: bool) -> bool:
	for z in _wardrobe.get("zones", []):
		if str(z.get("slot", "")) == slot_name:
			if not visible_state and not bool(z.get("removable", true)): return false
			var mesh := find_child(str(z.get("meshName", "")), true, false) as Node3D
			if mesh != null: mesh.visible = visible_state; return true
	return false
"#, wx = physics.wind[0], wy = physics.wind[1], wz = physics.wind[2]))
}

pub fn render_ue5_physics_manifest(asset_name: &str, physics: &CharacterPhysicsIr, wardrobe: &WardrobeZoneManifest) -> T2aResult<String> {
    let cloth_chaos: Vec<_> = physics.cloth_specs.iter().map(|c| {
        let [weight, bend, stretch, damp] = c.fabric.params();
        json!({
            "meshName": c.mesh_name, "fabric": c.fabric, "layerOrder": c.layer_order,
            "clearanceCm": c.clearance_m * 100.0, "iterations": c.iterations,
            "chaosConfig": { "density": weight, "bendingStiffness": bend, "edgeStiffness": stretch, "dampingCoefficient": damp }
        })
    }).collect();
    let manifest = json!({
        "schemaVersion": physics.schema_version, "assetName": asset_name, "coordinateScaleCm": 100.0,
        "wind": physics.wind, "springs": physics.springs, "colliders": physics.colliders,
        "colliderGroups": physics.collider_groups, "clothSpecs": cloth_chaos,
        "jiggleZones": physics.jiggle_zones, "wardrobe": wardrobe
    });
    Ok(serde_json::to_string_pretty(&manifest)?)
}

pub fn render_ue5_physics_import_script(asset_name: &str) -> String {
    format!(
r#"import json, os, unreal

ASSET_NAME = "{asset_name}"

def run_physics_setup(dest_root="/Game/Three2Asset"):
    manifest_path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "t2a_ue5_physics_manifest.json")
    with open(manifest_path, "r", encoding="utf-8") as fh:
        data = json.load(fh)
    scale = float(data.get("coordinateScaleCm", 100.0))
    skeletal_mesh = unreal.EditorAssetLibrary.load_asset(f"{{dest_root}}/{{ASSET_NAME}}")
    summary = {{
        "asset": ASSET_NAME, "loadedSkeletalMesh": skeletal_mesh is not None,
        "springChains": len(data.get("springs", [])),
        "collidersCm": [{{"name": c["name"], "bone": c["boneName"], "radiusCm": c["radius"] * scale}} for c in data.get("colliders", [])],
        "clothSpecs": len(data.get("clothSpecs", [])),
        "wardrobeSlots": len(data.get("wardrobe", {{}}).get("zones", [])),
    }}
    unreal.log(f"[Three2Asset] UE5 physics manifest applied: {{json.dumps(summary)}}")
    return summary

if __name__ == "__main__":
    run_physics_setup()
"#)
}

pub fn render_web_tiny_nedo_runtime(
    asset_name: &str,
    physics: &CharacterPhysicsIr,
    wardrobe: &WardrobeZoneManifest,
    nedo_payload: Option<&TinyNedoWebGpuPayload>,
) -> T2aResult<String> {
    let phys_json = serde_json::to_string(physics)?;
    let ward_json = serde_json::to_string(wardrobe)?;
    let payload_json = match nedo_payload { Some(p) => serde_json::to_string(p)?, None => "null".into() };
    Ok(format!(
r#"export const ASSET_NAME = "{asset_name}";
export const T2A_PHYSICS_IR = {phys_json};
export const T2A_WARDROBE_MANIFEST = {ward_json};
export const T2A_TINY_NEDO_PAYLOAD = {payload_json};

export const TINY_NEDO_WGSL = `
struct Params {{ dt: f32, clearance: f32, stretchK: f32, damping: f32, gravity: vec4<f32>, wind: vec4<f32> }};
@group(0) @binding(0) var<storage, read_write> pos: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> vel: array<vec4<f32>>;
@group(0) @binding(2) var<uniform> params: Params;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{
  let i = gid.x;
  if (i >= arrayLength(&pos) || pos[i].w > 0.5) {{ return; }}
  let v = (vel[i].xyz + (params.gravity.xyz + params.wind.xyz) * params.dt) * (1.0 - params.damping);
  vel[i] = vec4<f32>(v, 0.0);
  pos[i] = vec4<f32>(pos[i].xyz + v * params.dt, 0.0);
}}`;

export class TinyNedoClothRuntime {{
  constructor(payload = T2A_TINY_NEDO_PAYLOAD) {{
    this.payload = payload;
    this.pos = payload ? payload.particles.map((p) => [p[0], p[1], p[2]]) : [];
    this.vel = this.pos.map(() => [0, 0, 0]);
    this.pins = new Set(payload ? payload.pins : []);
  }}
  step(dt = 1 / 60, wind = T2A_PHYSICS_IR.wind) {{
    if (!this.payload) return this.pos;
    const [weight, , stretch, damp] = this.payload.fabricParams;
    const prev = this.pos.map((p) => [p[0], p[1], p[2]]);
    for (let i = 0; i < this.pos.length; i++) {{
      if (this.pins.has(i)) continue;
      this.pos[i][0] += this.vel[i][0] * dt + wind[0] * (1.1 - 0.5 * weight) * dt * dt;
      this.pos[i][1] += this.vel[i][1] * dt - 9.81 * (0.65 + 0.55 * weight) * dt * dt;
      this.pos[i][2] += this.vel[i][2] * dt + wind[2] * (1.1 - 0.5 * weight) * dt * dt;
    }}
    for (let it = 0; it < Math.max(2, this.payload.iterations || 6); it++) {{
      for (let e = 0; e < this.payload.stretchEdges.length; e++) {{
        const [a, b] = this.payload.stretchEdges[e], rest = this.payload.restEdgeLengths[e];
        const dx = this.pos[b][0] - this.pos[a][0], dy = this.pos[b][1] - this.pos[a][1], dz = this.pos[b][2] - this.pos[a][2];
        const d = Math.hypot(dx, dy, dz) || 1e-6, corr = 0.35 * stretch * (d - rest) / d;
        if (!this.pins.has(a)) {{ this.pos[a][0] += dx * corr; this.pos[a][1] += dy * corr; this.pos[a][2] += dz * corr; }}
        if (!this.pins.has(b)) {{ this.pos[b][0] -= dx * corr; this.pos[b][1] -= dy * corr; this.pos[b][2] -= dz * corr; }}
      }}
      for (let i = 0; i < this.pos.length; i++) {{
        if (this.pins.has(i)) continue;
        for (const c of this.payload.colliders) {{
          const [ax, ay, az] = c.pointA, abx = c.pointB[0] - ax, aby = c.pointB[1] - ay, abz = c.pointB[2] - az;
          const ab2 = abx * abx + aby * aby + abz * abz;
          const t = c.shape === "capsule" && ab2 > 1e-12 ? Math.max(0, Math.min(1, ((this.pos[i][0] - ax) * abx + (this.pos[i][1] - ay) * aby + (this.pos[i][2] - az) * abz) / ab2)) : 0;
          const cx = ax + abx * t, cy = ay + aby * t, cz = az + abz * t;
          const dx = this.pos[i][0] - cx, dy = this.pos[i][1] - cy, dz = this.pos[i][2] - cz;
          const dist = Math.hypot(dx, dy, dz) || 1e-6, minR = c.radius + this.payload.clearanceM;
          if (dist < minR) {{ this.pos[i][0] = cx + (dx / dist) * minR; this.pos[i][1] = cy + (dy / dist) * minR; this.pos[i][2] = cz + (dz / dist) * minR; }}
        }}
      }}
    }}
    const keep = Math.max(0.65, 1.0 - damp);
    for (let i = 0; i < this.pos.length; i++) if (!this.pins.has(i))
      this.vel[i] = [(this.pos[i][0] - prev[i][0]) / dt * keep, (this.pos[i][1] - prev[i][1]) / dt * keep, (this.pos[i][2] - prev[i][2]) / dt * keep];
    return this.pos;
  }}
}}

export function applyWardrobeSlot(rootObject3D, slotName, visible) {{
  const entry = T2A_WARDROBE_MANIFEST.zones.find((z) => z.slot === slotName);
  if (!entry || (!visible && !entry.removable)) return false;
  const target = rootObject3D?.getObjectByName?.(entry.meshName);
  if (!target) return false;
  target.visible = Boolean(visible);
  return true;
}}
"#))
}

pub fn render_physics_script_bundle(
    asset_name: &str,
    physics: &CharacterPhysicsIr,
    wardrobe: &WardrobeZoneManifest,
    nedo_payload: Option<&TinyNedoWebGpuPayload>,
) -> T2aResult<PhysicsScriptBundle> {
    Ok(PhysicsScriptBundle {
        unity_physics_setup_cs: render_unity_physics_setup(asset_name, physics)?,
        unity_wardrobe_controller_cs: render_unity_wardrobe_controller(asset_name, wardrobe)?,
        godot_physics_setup_gd: render_godot_physics_setup(asset_name, physics, wardrobe)?,
        ue5_physics_manifest_json: render_ue5_physics_manifest(asset_name, physics, wardrobe)?,
        ue5_physics_import_py: render_ue5_physics_import_script(asset_name),
        web_tiny_nedo_runtime_mjs: render_web_tiny_nedo_runtime(asset_name, physics, wardrobe, nedo_payload)?,
    })
}

pub fn write_physics_script_bundle(out_dir: &Path, bundle: &PhysicsScriptBundle) -> T2aResult<Vec<PathBuf>> {
    fs::create_dir_all(out_dir)?;
    let files = [
        ("T2A_PhysicsSetup.cs", &bundle.unity_physics_setup_cs),
        ("T2A_WardrobeController.cs", &bundle.unity_wardrobe_controller_cs),
        ("t2a_physics_setup.gd", &bundle.godot_physics_setup_gd),
        ("t2a_ue5_physics_manifest.json", &bundle.ue5_physics_manifest_json),
        ("t2a_ue5_physics_import.py", &bundle.ue5_physics_import_py),
        ("t2a_tiny_nedo_runtime.mjs", &bundle.web_tiny_nedo_runtime_mjs),
    ];
    let mut written = Vec::with_capacity(files.len());
    for (name, content) in files { let path = out_dir.join(name); fs::write(&path, content)?; written.push(path); }
    Ok(written)
}
