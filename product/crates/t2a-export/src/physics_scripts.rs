use std::{fs, path::{Path, PathBuf}};
use serde_json::json;
use t2a_types::{CharacterPhysicsIr, ColliderShapeKind, T2aResult, TinyNedoWebGpuPayload, WardrobeZoneManifest};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhysicsScriptBundle {
    pub unity_physics_setup_cs: String, pub unity_wardrobe_controller_cs: String, pub godot_physics_setup_gd: String,
    pub ue5_physics_manifest_json: String, pub ue5_physics_import_py: String, pub web_tiny_nedo_runtime_mjs: String,
}
fn csharp_verbatim_escape(raw: &str) -> String { raw.replace('"', "\"\"") }
pub fn render_unity_physics_setup(asset_name: &str, physics: &CharacterPhysicsIr) -> T2aResult<String> {
    let (escaped, w, mut rows) = (csharp_verbatim_escape(&serde_json::to_string(physics)?), physics.wind, String::new());
    for c in &physics.colliders {
        rows.push_str(&format!("            RegisterCollider(\"{}\", {}, new Vector3({}f, {}f, {}f), new Vector3({}f, {}f, {}f), {}f);\n",
            c.bone_name, matches!(c.shape, ColliderShapeKind::Capsule), c.offset[0], c.offset[1], c.offset[2], c.tail[0], c.tail[1], c.tail[2], c.radius));
    }
    for ch in &physics.springs { for j in &ch.joints {
        rows.push_str(&format!("            RegisterSpring(\"{}\", {}f, {}f, {}f, {}f, {}f);\n",
            j.bone_name, j.stiffness, j.drag, j.gravity_power, j.hit_radius, ch.wind_scale));
    } }
    for z in &physics.jiggle_zones { rows.push_str(&format!("            RegisterJiggle(\"{}\", {}f, {}f, {}f, {}f);\n",
            z.bone_name, z.stiffness, z.damping, z.squash_limit, z.gravity_scale)); }
    Ok(format!(r#"using System; using System.Collections.Generic; using UnityEngine;
namespace Three2Asset.Physics {{
    public sealed class T2A_PhysicsSetup : MonoBehaviour {{
        public const string AssetName = "{asset_name}"; public const string EmbeddedPhysicsJson = @"{escaped}";
        public Vector3 wind = new Vector3({wx}f, {wy}f, {wz}f);
        private sealed class SpringNode {{ public Transform Bone; public Quaternion RestLocalRotation, RestWorldRotation; public Vector3 Prev, Curr, RestLocalDir, RestWorldDir; public float Len, Stiff, Drag, Grav, Rad, Wind; }}
        private sealed class ColliderNode {{ public Transform Bone; public bool Capsule; public Vector3 Offset, Tail; public float Rad; }}
        private sealed class JiggleNode {{ public Transform Bone; public Vector3 Rest, Offset, Vel; public float Stiff, Damp, Limit, Grav; }}
        private readonly List<SpringNode> _springs = new(); private readonly List<ColliderNode> _colliders = new(); private readonly List<JiggleNode> _jiggles = new();
        private void Start() {{
{rows}        }}
        private Transform FindBone(string n) {{ foreach (var t in GetComponentsInChildren<Transform>(true)) if (string.Equals(t.name, n, StringComparison.OrdinalIgnoreCase)) return t; return null; }}
        private void RegisterCollider(string bone, bool cap, Vector3 off, Vector3 tail, float rad) {{ var b = FindBone(bone); if (b != null) _colliders.Add(new ColliderNode {{ Bone = b, Capsule = cap, Offset = off, Tail = tail, Rad = rad }}); }}
        private void RegisterJiggle(string bone, float st, float dm, float lim, float gr) {{ var b = FindBone(bone); if (b != null) _jiggles.Add(new JiggleNode {{ Bone = b, Rest = b.localPosition, Stiff = st, Damp = dm, Limit = lim, Grav = gr }}); }}
        private void RegisterSpring(string bone, float st, float dr, float gr, float rad, float ws) {{
            var b = FindBone(bone); if (b == null) return; var worldDir = b.childCount > 0 ? (b.GetChild(0).position - b.position).normalized : (b.rotation * Vector3.down).normalized;
            var len = b.childCount > 0 ? Mathf.Max(0.04f, Vector3.Distance(b.position, b.GetChild(0).position)) : 0.12f; var tail = b.position + worldDir * len; var localDir = b.parent != null ? b.parent.InverseTransformDirection(worldDir).normalized : worldDir;
            _springs.Add(new SpringNode {{ Bone = b, RestLocalRotation = b.localRotation, RestWorldRotation = b.rotation, Prev = tail, Curr = tail, RestLocalDir = localDir, RestWorldDir = worldDir, Len = len, Stiff = st, Drag = dr, Grav = gr, Rad = rad, Wind = ws }});
        }}
        private Vector3 ProjectOut(Vector3 p, float hitRad) {{
            foreach (var c in _colliders) {{ var a = c.Bone.TransformPoint(c.Offset); var closest = a; if (c.Capsule) {{ var ab = c.Bone.TransformPoint(c.Tail) - a; closest = a + ab * (ab.sqrMagnitude > 1e-8f ? Mathf.Clamp01(Vector3.Dot(p - a, ab) / ab.sqrMagnitude) : 0f); }} var d = p - closest; var dist = d.magnitude; var minR = c.Rad + hitRad; if (dist < minR) p = closest + (dist > 1e-6f ? d / dist : Vector3.up) * minR; }}
            return p;
        }}
        private void LateUpdate() {{
            float dt = Mathf.Min(Time.deltaTime, 0.033f); if (dt <= 1e-5f) return;
            foreach (var s in _springs) {{
                var restWorldRot = s.Bone.parent != null ? s.Bone.parent.rotation * s.RestLocalRotation : s.RestWorldRotation; var restDir = (s.Bone.parent != null ? s.Bone.parent.TransformDirection(s.RestLocalDir) : s.RestWorldDir).normalized;
                var next = s.Curr + (s.Curr - s.Prev) * (1f - Mathf.Clamp01(s.Drag)) + (restDir * s.Stiff + Vector3.down * s.Grav + wind * s.Wind) * dt;
                next = s.Bone.position + (ProjectOut(s.Bone.position + (next - s.Bone.position).normalized * s.Len, s.Rad) - s.Bone.position).normalized * s.Len;
                s.Prev = s.Curr; s.Curr = next; s.Bone.rotation = Quaternion.FromToRotation(restDir, (next - s.Bone.position).normalized) * restWorldRot;
            }}
            foreach (var j in _jiggles) {{ j.Vel += (-j.Stiff * 40f * j.Offset - j.Damp * 12f * j.Vel + Vector3.down * (9.81f * j.Grav * 0.02f) + wind * 0.15f) * dt; j.Offset = Vector3.ClampMagnitude(j.Offset + j.Vel * dt, j.Limit); j.Bone.localPosition = j.Rest + j.Offset; }}
        }}
    }}
}}"#, wx = w[0], wy = w[1], wz = w[2]))
}
pub fn render_unity_wardrobe_controller(asset_name: &str, wardrobe: &WardrobeZoneManifest) -> T2aResult<String> {
    let (escaped, mut rows) = (csharp_verbatim_escape(&serde_json::to_string(wardrobe)?), String::new());
    for z in &wardrobe.zones {
        rows.push_str(&format!("            new ZoneSlot {{ Slot = \"{}\", MeshName = \"{}\", LayerOrder = {}, Removable = {} }},\n", z.slot, z.mesh_name, z.layer_order, z.removable));
    }
    Ok(format!(r#"using System; using System.Collections.Generic; using UnityEngine;
namespace Three2Asset.Wardrobe {{
    public sealed class T2A_WardrobeController : MonoBehaviour {{
        public const string AssetName = "{asset_name}"; public const string WardrobeManifestJson = @"{escaped}";
        [Serializable] public struct ZoneSlot {{ public string Slot; public string MeshName; public int LayerOrder; public bool Removable; }}
        public ZoneSlot[] slots = new ZoneSlot[] {{
{rows}        }};
        private static string NormalizePartName(string raw) {{ if (string.IsNullOrWhiteSpace(raw)) return string.Empty; if (raw.StartsWith("T2A_Part_", StringComparison.OrdinalIgnoreCase)) return raw; var k = raw.Trim().ToLowerInvariant(); return k == "hair_style" || k == "hair" ? "T2A_Part_Hair" : "T2A_Part_" + char.ToUpperInvariant(k[0]) + k.Substring(1); }}
        private List<Renderer> ResolveZoneRenderers(string zoneOrSlot, string slotKey, string meshName) {{
            var matched = new List<Renderer>(); var seen = new HashSet<Renderer>(); string[] cands = {{ NormalizePartName(zoneOrSlot), NormalizePartName(slotKey), NormalizePartName(meshName), meshName }};
            foreach (var t in GetComponentsInChildren<Transform>(true)) {{ bool hit = false; foreach (var c in cands) if (!string.IsNullOrEmpty(c) && string.Equals(t.name, c, StringComparison.OrdinalIgnoreCase)) {{ hit = true; break; }} if (hit) foreach (var r in t.GetComponentsInChildren<Renderer>(true)) if (seen.Add(r)) matched.Add(r); }}
            if (matched.Count == 0) foreach (var r in GetComponentsInChildren<Renderer>(true)) if ((!string.IsNullOrEmpty(meshName) && r.gameObject.name.StartsWith(meshName, StringComparison.OrdinalIgnoreCase)) || (!string.IsNullOrEmpty(zoneOrSlot) && r.gameObject.name.StartsWith(zoneOrSlot, StringComparison.OrdinalIgnoreCase))) if (seen.Add(r)) matched.Add(r);
            return matched;
        }}
        public bool SetSlotVisible(string slot, bool visible) {{
            string slotKey = slot, meshName = slot;
            var key = NormalizePartName(slot);
            foreach (var z in slots) {{
                if (!string.Equals(NormalizePartName(z.Slot), key, StringComparison.OrdinalIgnoreCase) &&
                    !string.Equals(NormalizePartName(z.MeshName), key, StringComparison.OrdinalIgnoreCase)) continue;
                if (!visible && !z.Removable) return false;
                slotKey = z.Slot; meshName = z.MeshName;
            }}
            var renderers = ResolveZoneRenderers(slot, slotKey, meshName); if (renderers.Count == 0) return false;
            foreach (var r in renderers) r.enabled = visible; return true;
        }}
        public bool SetWardrobeZoneVisible(string zone, bool visible) => SetSlotVisible(zone, visible);
        public bool ToggleSlot(string slot) {{ var rs = ResolveZoneRenderers(slot, slot, slot); return rs.Count > 0 && SetSlotVisible(slot, !rs[0].enabled); }}
    }}
}}"#))
}
pub fn render_godot_physics_setup(asset_name: &str, physics: &CharacterPhysicsIr, wardrobe: &WardrobeZoneManifest) -> T2aResult<String> {
    let (phys_lit, ward_lit) = (serde_json::to_string(&serde_json::to_string(physics)?)?, serde_json::to_string(&serde_json::to_string(wardrobe)?)?);
    Ok(format!(r#"@tool
extends Node3D
const ASSET_NAME := "{asset_name}"
const PHYSICS_JSON := {phys_lit}
const WARDROBE_JSON := {ward_lit}
@export var skeleton_path: NodePath
@export var wind := Vector3({wx}, {wy}, {wz})
var _skeleton: Skeleton3D
var _config: Dictionary = {{}}
var _wardrobe: Dictionary = {{}}
var _state: Dictionary = {{}}
func _ready() -> void:
	_config = JSON.parse_string(PHYSICS_JSON); _wardrobe = JSON.parse_string(WARDROBE_JSON)
	_skeleton = get_node_or_null(skeleton_path) as Skeleton3D if skeleton_path != NodePath() else find_child("Skeleton3D", true, false) as Skeleton3D
	if _skeleton == null: return
	for chain in _config.get("springs", []):
		for j in chain.get("joints", []):
			var idx := _skeleton.find_bone(str(j.get("boneName", "")))
			if idx < 0 or _state.has(idx): continue
			var gpose := _skeleton.get_bone_global_pose(idx); var kids := _skeleton.get_bone_children(idx); var dir := Vector3(0.0, -1.0, 0.0); var blen := 0.12
			if kids.size() > 0:
				var diff := _skeleton.get_bone_global_pose(kids[0]).origin - gpose.origin
				blen = maxf(0.04, diff.length()); dir = diff.normalized() if diff.length() > 1e-5 else dir
			var tail := gpose.origin + dir * blen
			_state[idx] = {{ "rest": _skeleton.get_bone_rest(idx).basis.get_rotation_quaternion().normalized(), "ldir": (gpose.basis.inverse() * dir).normalized(), "len": blen, "curr": tail, "prev": tail }}
func _project_colliders(p: Vector3, hit_rad: float) -> Vector3:
	for col in _config.get("colliders", []):
		var c_idx := _skeleton.find_bone(str(col.get("boneName", "")))
		if c_idx < 0: continue
		var gpose := _skeleton.get_bone_global_pose(c_idx); var off: Array = col.get("offset", [0.0, 0.0, 0.0]); var a := gpose * Vector3(float(off[0]), float(off[1]), float(off[2])); var closest := a
		if str(col.get("shape", "sphere")) == "capsule":
			var tl: Array = col.get("tail", [0.0, 0.0, 0.0]); var ab := (gpose * Vector3(float(tl[0]), float(tl[1]), float(tl[2]))) - a; var ab2 := ab.length_squared()
			closest = a + ab * (clampf((p - a).dot(ab) / ab2, 0.0, 1.0) if ab2 > 1e-8 else 0.0)
		var d := p - closest; var dist := d.length(); var min_r := float(col.get("radius", 0.05)) + hit_rad
		if dist < min_r: p = closest + (d / dist if dist > 1e-6 else Vector3.UP) * min_r
	return p
func _physics_process(delta: float) -> void:
	if _skeleton == null or delta <= 0.0: return
	var dt := minf(delta, 0.033)
	for chain in _config.get("springs", []):
		var wscale := float(chain.get("windScale", 1.0))
		for j in chain.get("joints", []):
			var bone_idx := _skeleton.find_bone(str(j.get("boneName", "")))
			if bone_idx < 0 or not _state.has(bone_idx): continue
			var st: Dictionary = _state[bone_idx]; var p_idx := _skeleton.get_bone_parent(bone_idx)
			var rest_global := (_skeleton.get_bone_global_pose(p_idx) if p_idx >= 0 else Transform3D.IDENTITY) * _skeleton.get_bone_rest(bone_idx)
			var head := rest_global.origin; var rest_dir := (rest_global.basis * (st["ldir"] as Vector3)).normalized(); var blen := float(st["len"]); var curr: Vector3 = st["curr"]; var prev: Vector3 = st["prev"]
			var next := curr + (curr - prev) * (1.0 - clampf(float(j.get("drag", 0.25)), 0.0, 0.98)) + (rest_dir * float(j.get("stiffness", 0.5)) + Vector3(0.0, -1.0, 0.0) * float(j.get("gravityPower", 0.3)) + wind * wscale) * dt
			next = head + (_project_colliders(head + (next - head).normalized() * blen, float(j.get("hitRadius", 0.02))) - head).normalized() * blen
			st["prev"] = curr; st["curr"] = next; var inv_b := rest_global.basis.inverse()
			var delta_quat := Quaternion((inv_b * rest_dir).normalized(), (inv_b * (next - head).normalized()).normalized())
			_skeleton.set_bone_pose_rotation(bone_idx, ((st["rest"] as Quaternion) * delta_quat).normalized())
func _toggle_descendant_meshes(node: Node, visible_state: bool) -> int:
	var count := 1 if node is MeshInstance3D else 0
	if node is MeshInstance3D: (node as MeshInstance3D).visible = visible_state
	for child in node.get_children(): count += _toggle_descendant_meshes(child, visible_state)
	return count
func _part_name(raw: String) -> String: return raw if raw.to_lower().begins_with("t2a_part_") else ("T2A_Part_Hair" if raw.to_lower() == "hair_style" else "T2A_Part_" + raw.capitalize())
func set_wardrobe_zone_visible(zone_name: String, visible_state: bool) -> bool:
	var slot_key := zone_name; var target_name := zone_name
	var key := _part_name(zone_name).to_lower()
	for z in _wardrobe.get("zones", []):
		if _part_name(str(z.get("slot", ""))).to_lower() == key or _part_name(str(z.get("meshName", ""))).to_lower() == key:
			if not visible_state and not bool(z.get("removable", true)): return false
			slot_key = str(z.get("slot", zone_name)); target_name = str(z.get("meshName", zone_name))
	for cand in [_part_name(zone_name), _part_name(slot_key), target_name, zone_name]:
		var node := find_child(cand, true, false) as Node3D
		if node != null:
			node.visible = visible_state
			if _toggle_descendant_meshes(node, visible_state) > 0: return true
	return false
func set_wardrobe_slot(slot_name: String, visible_state: bool) -> bool: return set_wardrobe_zone_visible(slot_name, visible_state)
"#, wx = physics.wind[0], wy = physics.wind[1], wz = physics.wind[2]))
}
pub fn render_ue5_physics_manifest(asset_name: &str, physics: &CharacterPhysicsIr, wardrobe: &WardrobeZoneManifest) -> T2aResult<String> {
    let cloth_chaos: Vec<_> = physics.cloth_specs.iter().map(|c| {
        let [w, b, s, d] = c.fabric.params();
        json!({ "meshName": c.mesh_name, "fabric": c.fabric, "layerOrder": c.layer_order, "clearanceCm": c.clearance_m * 100.0, "iterations": c.iterations,
            "chaosConfig": { "density": w, "bendingStiffness": b, "edgeStiffness": s, "dampingCoefficient": d } })
    }).collect();
    Ok(serde_json::to_string_pretty(&json!({
        "schemaVersion": physics.schema_version, "assetName": asset_name, "coordinateScaleCm": 100.0, "wind": physics.wind,
        "springs": physics.springs, "colliders": physics.colliders, "colliderGroups": physics.collider_groups,
        "clothSpecs": cloth_chaos, "jiggleZones": physics.jiggle_zones, "wardrobe": wardrobe
    }))?)
}
pub fn render_ue5_physics_import_script(asset_name: &str) -> String {
    format!(r#"import json, math, os
ASSET_NAME = "{asset_name}"
def build_collision_elem(collider, scale_cm, ue):
    off = [float(v) * scale_cm for v in collider.get("offset", [0.0, 0.0, 0.0])]; rad = float(collider.get("radius", 0.05)) * scale_cm
    if collider.get("shape") == "capsule":
        tail = [float(v) * scale_cm for v in collider.get("tail", [0.0, 0.0, 0.0])]
        elem = (getattr(ue, "KSphylElem", None) or getattr(ue, "SphylElem"))()
        elem.center = ue.Vector((off[0] + tail[0]) * 0.5, (off[1] + tail[1]) * 0.5, (off[2] + tail[2]) * 0.5); elem.radius = rad; elem.length = math.dist(off, tail); elem.name = collider["name"]
        dx, dy, dz = (b - a for a, b in zip(off, tail))
        pitch = -math.degrees(math.atan2(math.hypot(dx, dy), dz))
        yaw = math.degrees(math.atan2(dy, dx))
        elem.rotation = ue.Rotator(roll=0.0, pitch=pitch, yaw=yaw) if hasattr(ue, "Rotator") else (0.0, pitch, yaw)
        return ("sphyl", elem)
    elem = (getattr(ue, "KSphereElem", None) or getattr(ue, "SphereElem"))(); elem.center = ue.Vector(off[0], off[1], off[2]); elem.radius = rad; elem.name = collider["name"]
    return ("sphere", elem)
def apply_physics_to_assets(data, skeletal_mesh, physics_asset, ue):
    if skeletal_mesh is None: raise RuntimeError(f"[Three2Asset] SkeletalMesh not found for {{ASSET_NAME}}")
    scale = float(data.get("coordinateScaleCm", 100.0))
    if physics_asset is None and hasattr(skeletal_mesh, "get_editor_property"): physics_asset = skeletal_mesh.get_editor_property("physics_asset")
    expected_cols = data.get("colliders", []); applied_colliders = 0
    if expected_cols:
        if physics_asset is None: raise RuntimeError(f"[Three2Asset] PhysicsAsset missing on {{ASSET_NAME}}")
        setups = list(physics_asset.get_editor_property("skeletal_body_setups") or []); by_bone = {{str(s.get_editor_property("bone_name")).lower(): s for s in setups}}
        for col in expected_cols:
            bkey = col["boneName"].lower(); body = by_bone.get(bkey)
            if body is None and hasattr(ue, "SkeletalBodySetup"):
                body = ue.SkeletalBodySetup(); body.set_editor_property("bone_name", col["boneName"]); setups.append(body); by_bone[bkey] = body
            if body is None: continue
            agg = body.get_editor_property("agg_geom"); kind, elem = build_collision_elem(col, scale, ue)
            field = "sphyl_elems" if kind == "sphyl" else "sphere_elems"
            shapes = [s for s in getattr(agg, field) if str(s.name) != str(elem.name)]
            setattr(agg, field, shapes + [elem])
            body.set_editor_property("agg_geom", agg); applied_colliders += 1
        physics_asset.set_editor_property("skeletal_body_setups", setups)
    applied_tags = 0
    if hasattr(ue.EditorAssetLibrary, "set_metadata_tag"):
        for key, field in [("T2A.Springs", "springs"), ("T2A.ClothSpecs", "clothSpecs"), ("T2A.Wardrobe", "wardrobe"), ("T2A.Wind", "wind")]:
            if data.get(field): ue.EditorAssetLibrary.set_metadata_tag(skeletal_mesh, key, json.dumps(data[field])); applied_tags += 1
    if (expected_cols and applied_colliders == 0) or (applied_colliders == 0 and applied_tags == 0): raise RuntimeError(f"[Three2Asset] Zero UE5 physics colliders/tags applied to {{ASSET_NAME}}")
    if hasattr(ue.EditorAssetLibrary, "save_loaded_asset"):
        ue.EditorAssetLibrary.save_loaded_asset(skeletal_mesh)
        if physics_asset is not None: ue.EditorAssetLibrary.save_loaded_asset(physics_asset)
    summary = {{"asset": ASSET_NAME, "appliedColliders": applied_colliders, "appliedTags": applied_tags, "springChains": len(data.get("springs", [])), "clothSpecs": len(data.get("clothSpecs", [])), "wardrobeSlots": len(data.get("wardrobe", {{}}).get("zones", []))}}
    ue.log(f"[Three2Asset] UE5 physics applied: {{json.dumps(summary)}}"); return summary
def run_physics_setup(dest_root="/Game/Three2Asset", ue=None, manifest_path=None):
    if ue is None: import unreal as ue
    mpath = manifest_path or os.path.join(os.path.dirname(os.path.abspath(__file__)), "t2a_ue5_physics_manifest.json")
    with open(mpath, "r", encoding="utf-8") as fh: data = json.load(fh)
    return apply_physics_to_assets(data, ue.EditorAssetLibrary.load_asset(f"{{dest_root}}/{{ASSET_NAME}}"), ue.EditorAssetLibrary.load_asset(f"{{dest_root}}/{{ASSET_NAME}}_PhysicsAsset"), ue)
if __name__ == "__main__": run_physics_setup()
"#)
}
pub fn render_web_tiny_nedo_runtime(asset_name: &str, physics: &CharacterPhysicsIr, wardrobe: &WardrobeZoneManifest, nedo_payload: Option<&TinyNedoWebGpuPayload>) -> T2aResult<String> {
    let (phys_json, ward_json) = (serde_json::to_string(physics)?, serde_json::to_string(wardrobe)?);
    let (payload_json, name) = (serde_json::to_string(&nedo_payload)?, serde_json::to_string(asset_name)?);
    Ok(format!("export const ASSET_NAME = {name}, T2A_PHYSICS_IR = {phys_json}, T2A_WARDROBE_MANIFEST = {ward_json}, T2A_TINY_NEDO_PAYLOAD = {payload_json};\n{WEB_RUNTIME}"))
}
const WEB_RUNTIME: &str = r#"export const TINY_NEDO_WGSL = `
struct Params { dt: f32, clearance: f32, alpha: f32, keep: f32, particleCount: u32, colliderCount: u32, accel: vec4<f32> }
struct Collider { pointA: vec4<f32>, pointB: vec4<f32> } struct Edge { rest: f32, lambda: f32 }
@group(0) @binding(0) var<storage, read> pos_read: array<vec4<f32>>; @group(0) @binding(1) var<storage, read_write> pos_write: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> prevPos: array<vec4<f32>>; @group(0) @binding(3) var<storage, read_write> vel: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> edge_offsets: array<u32>; @group(0) @binding(5) var<storage, read> edge_neighbors: array<u32>;
@group(0) @binding(6) var<storage, read_write> edge_rest_lens: array<Edge>; @group(0) @binding(7) var<uniform> colliders: array<Collider, 512>;
@group(0) @binding(8) var<uniform> params: Params; @group(0) @binding(9) var<storage, read> anchor_pos: array<vec4<f32>>;
@compute @workgroup_size(64) fn integrate(@builtin(global_invocation_id) gid: vec3<u32>) {
  let i = gid.x; if (i >= params.particleCount) { return; } let p = pos_read[i]; prevPos[i] = p;
  for (var k = edge_offsets[i]; k < edge_offsets[i+1u]; k++) { edge_rest_lens[k].lambda = 0.0; }
  pos_write[i] = vec4<f32>(p.xyz + (vel[i].xyz + params.accel.xyz * params.dt) * params.dt * p.w, p.w);
}
@compute @workgroup_size(64) fn relax_constraints(@builtin(global_invocation_id) gid: vec3<u32>) {
  let i = gid.x; if (i >= params.particleCount) { return; } let src = pos_read[i]; if (src.w == 0.0) { pos_write[i] = src; return; } var p = src.xyz; let end = edge_offsets[i+1u];
  for (var k = edge_offsets[i]; k < end; k++) {
    let j = edge_neighbors[k]; let other = pos_read[j]; let d = other.xyz - src.xyz; let dist = max(length(d), 1e-8);
    let omega = 1.6 / f32(max(end - edge_offsets[i], edge_offsets[j+1u] - edge_offsets[j]));
    let edge = edge_rest_lens[k]; let dl = -omega * (dist - edge.rest + params.alpha * edge.lambda) / (src.w + other.w + params.alpha); edge_rest_lens[k].lambda += dl; p -= d * (src.w * dl / dist);
  }
  for (var c = 0u; c < params.colliderCount; c++) { let col = colliders[c]; let a = col.pointA.xyz; let ab = col.pointB.xyz - a;
    let center = a + ab * clamp(dot(p-a, ab) / max(dot(ab, ab), 1e-12), 0.0, col.pointB.w); let d = p-center; let r = col.pointA.w + params.clearance; let dist = length(d);
    if (dist < r) { p = center + select(vec3<f32>(0,1,0), d / max(dist,1e-8), dist > 1e-8) * r; }
  }
  pos_write[i] = vec4<f32>(p, src.w);
}
@compute @workgroup_size(64) fn finalize_vel(@builtin(global_invocation_id) gid: vec3<u32>) {
  let i = gid.x; if (i >= params.particleCount) { return; } let a = anchor_pos[i]; let d = pos_read[i].xyz - a.xyz;
  let r = min(0.002, params.clearance * 0.5); let p = a.xyz + d * (r * inverseSqrt(max(r*r + dot(d,d), 1e-16)));
  pos_write[i] = vec4<f32>(p, a.w); vel[i] = vec4<f32>((p - prevPos[i].xyz) * (params.keep / params.dt), 0.0);
}`;
function parameters(payload,dt,wind) {
  const [weight,,stretch,damp] = payload.fabricParams, h = dt/2, accel = wind.map(v => v*(1.1-0.5*weight)); accel[1] -= 9.81*(0.65+0.55*weight);
  return {h, accel, alpha:(1-stretch)*1e-5/(h*h), keep:Math.sqrt(1-damp), clearance:payload.clearanceM ?? 0.004};
}
export function createTinyNedoWebGpuDispatcher(device, payload = T2A_TINY_NEDO_PAYLOAD) {
  if (!device || !payload?.particles?.length) throw new Error("WebGPU device and TinyNedo payload required");
  const { particles, stretchEdges, restEdgeLengths, colliders } = payload, n = particles.length, pins = new Set(payload.pins);
  const positions = new Float32Array(particles.flatMap((p,i) => [...p, pins.has(i) ? 0 : 1])), offsets = new Uint32Array(n+1);
  for (const [a,b] of stretchEdges) { offsets[a+1]++; offsets[b+1]++; } for (let i=1; i<=n; i++) offsets[i] += offsets[i-1];
  const cursor = offsets.slice(), neighbors = new Uint32Array(offsets[n]), lengths = new Float32Array(offsets[n]*2);
  stretchEdges.forEach(([a,b],i) => { const u = cursor[a]++, v = cursor[b]++; neighbors[u] = b; neighbors[v] = a; lengths[2*u] = lengths[2*v] = restEdgeLengths[i]; });
  const cols = new Float32Array(512*8); cols.set(colliders.flatMap(c => [...c.pointA, c.radius, ...c.pointB, Number(c.shape === "capsule")]));
  const buffer = (data, usage=0x8c) => { const b = device.createBuffer({ size: Math.max(32,data.byteLength), usage }); if(data.byteLength) device.queue.writeBuffer(b,0,data); return b; };
  const bufA = buffer(positions), bufB = buffer(positions), velBuffer = buffer(new Float32Array(n*4)), params = buffer(new Float32Array(12),0x48);
  const shared = [buffer(positions),velBuffer,buffer(offsets),buffer(neighbors),buffer(lengths),buffer(cols,0x48),params,buffer(positions)];
  const module = device.createShaderModule({code:TINY_NEDO_WGSL}), read = "read-only-storage", types = [read,"storage","storage","storage",read,read,"storage","uniform","uniform",read];
  const bgl = device.createBindGroupLayout({entries:types.map((type,binding) => ({binding,visibility:4,buffer:{type}}))}), layout = device.createPipelineLayout({bindGroupLayouts:[bgl]});
  const [integrate,relax,finish] = ["integrate","relax_constraints","finalize_vel"].map(entryPoint => device.createComputePipeline({layout,compute:{module,entryPoint}}));
  const bind = (a,b) => device.createBindGroup({layout:bgl,entries:[a,b,...shared].map((buffer,binding) => ({binding,resource:{buffer}}))});
  const bgAtoB = bind(bufA,bufB), bgBtoA = bind(bufB,bufA), iterations = 2*Math.ceil(Math.max(48,payload.iterations || 0)/2);
  return { posBuffer:bufA, velBuffer, dispatch(dt=1/60, wind=T2A_PHYSICS_IR.wind) {
    if (!(dt > 0)) return; const {h,clearance,alpha,keep,accel} = parameters(payload,dt,wind), data = new Float32Array(12);
    data.set([h,clearance,alpha,keep]); new Uint32Array(data.buffer).set([n,colliders.length],4); data.set(accel,8); device.queue.writeBuffer(params,0,data);
    const enc = device.createCommandEncoder(), run = (pipe,bg) => { const pass = enc.beginComputePass(); pass.setPipeline(pipe); pass.setBindGroup(0,bg); pass.dispatchWorkgroups(Math.ceil(n/64)); pass.end(); };
    for (let s=0;s<2;s++) { run(integrate,bgAtoB); for (let it=0; it<iterations; it++) run(relax,it%2 ? bgAtoB : bgBtoA); run(finish,bgBtoA); }
    device.queue.submit([enc.finish()]);
  }, destroy() { [bufA,bufB,...shared].forEach(b => b.destroy()); } };
}
function walkNodes(root, fn) { if (!root) return; if (typeof root.traverse === "function") { root.traverse(fn); return; } fn(root); if (Array.isArray(root.children)) for (const c of root.children) walkNodes(c, fn); }
function nearestRest(points) {
  const grid = new Map(), cell = p => p.map(x => Math.floor(x/0.02));
  points.forEach((p,i) => { const key = cell(p).join(); if (!grid.has(key)) grid.set(key,[]); grid.get(key).push(i); });
  return p => { const [x,y,z] = cell(p); let best = -1, dist = Infinity;
    const check = i => { const q = points[i], d = (p[0]-q[0])**2 + (p[1]-q[1])**2 + (p[2]-q[2])**2; if (d < dist || (d === dist && i < best)) { best = i; dist = d; } };
    for (let a=x-1;a<=x+1;a++) for (let b=y-1;b<=y+1;b++) for (let c=z-1;c<=z+1;c++) grid.get([a,b,c].join())?.forEach(check);
    if (dist >= 0.02**2) for (let i=0;i<points.length;i++) check(i); return best;
  };
}
const cleanName = name => (name ?? "").trim().toLowerCase().replace(/_mesh$/, "");
export class TinyNedoClothRuntime {
  constructor(payload = T2A_TINY_NEDO_PAYLOAD, target = null) {
    this.payload = payload; this.pos = payload?.particles.map(p => [...p]) ?? []; this.vel = this.pos.map(() => [0,0,0]); this.pins = new Set(payload?.pins);
    this.anchorPos = this.pos.map(p => p.slice()); this.prev = this.pos.map(p => p.slice()); this.lambda = new Float64Array(payload?.stretchEdges?.length ?? 0); this.free = this.pos.map((_,i) => +!this.pins.has(i)); this.bindMesh(target);
  }
  bindMesh(root) {
    this.root = root; this.boundMesh = this.vertexMap = null; this.boundMeshes = []; this.bindings = [];
    const payload = this.payload; if (!root || !this.pos.length) return null; root.updateMatrixWorld?.(true);
    const restPts = payload.restParticles?.length === payload.particleCount ? payload.restParticles : payload.particles;
    const nearest = nearestRest(restPts), names = payload.garmentMeshes?.length ? payload.garmentMeshes : [payload.meshName];
    walkNodes(root, mesh => { if (!mesh.isMesh || !mesh.geometry?.attributes.position) return;
      const node = /^mesh_\d+(?:_instance_\d+)?$|^$/.test(mesh.name) ? mesh.parent : mesh;
      const name = names.find(n => cleanName(n) && cleanName(n) === cleanName(node?.userData?.name ?? node?.name)); if (!name) return;
      if (mesh.geometry.clone) mesh.geometry = mesh.geometry.clone();
      const geo = mesh.geometry, src = geo.attributes.position, vec = mesh.position?.clone(), map = new Uint32Array(src.count);
      const decoded = src.isInterleavedBufferAttribute || !(src.array instanceof Float32Array) || src.normalized ? new Float32Array(src.count*3) : null;
      for (let i=0;i<src.count;i++) {
        const local = src.getX ? [src.getX(i),src.getY(i),src.getZ(i)] : src.array.slice(i*3,i*3+3);
        decoded?.set(local,i*3); map[i] = nearest(vec ? vec.fromArray(local).applyMatrix4(mesh.matrixWorld).toArray() : local);
      }
      if (decoded) { const attr = src.clone(); attr.array = decoded; attr.normalized = false; geo.setAttribute("position",attr); }
      this.bindings.push({mesh,map,vec}); this.boundMeshes.push({name,vertexCount:src.count,uniqueParticles:new Set(map).size});
    });
    this.vertexMap = this.bindings[0] ?? null; this.boundMesh = this.vertexMap?.mesh ?? null; return this.boundMesh;
  }
  applyToMesh(target = this.root) {
    if (target !== this.root && target !== this.boundMesh) this.bindMesh(target); let count = 0;
    for (const {mesh,map,vec} of this.bindings) {
      const pos = mesh.geometry.attributes.position, inv = mesh.matrixWorld?.clone().invert();
      map.forEach((id,i) => { const p = this.pos[id]; if (vec) { vec.fromArray(p).applyMatrix4(inv); pos.setXYZ(i,vec.x,vec.y,vec.z); } else pos.array.set(p,i*3); });
      pos.needsUpdate = true; mesh.geometry.computeVertexNormals?.(); count += map.length;
    } return count;
  }
  step(dt = 1 / 60, wind = T2A_PHYSICS_IR.wind, target = this.root) {
    if (!this.payload || !(dt > 0)) return this.pos;
    const {h,accel,alpha,keep,clearance} = parameters(this.payload,dt,wind), radius = Math.min(0.002,clearance*0.5);
    const {pos,prev,vel,anchorPos,lambda,free} = this, {stretchEdges,restEdgeLengths,colliders,iterations} = this.payload;
    for (let s=0;s<2;s++) { lambda.fill(0);
      for (let i=0;i<pos.length;i++) if (free[i]) for (let k=0;k<3;k++) { prev[i][k] = pos[i][k]; pos[i][k] += (vel[i][k]+accel[k]*h)*h; }
      for (let it=0;it<Math.max(20,iterations || 0);it++) {
        for (let e=0;e<stretchEdges.length;e++) {
          const [a,b] = stretchEdges[e], u = pos[a], v = pos[b], w = free[a]+free[b];
          const dx = v[0]-u[0], dy = v[1]-u[1], dz = v[2]-u[2], d = Math.sqrt(dx*dx+dy*dy+dz*dz); if (!w || d < 1e-8) continue;
          const dl = -(d-restEdgeLengths[e]+alpha*lambda[e])/(w+alpha); lambda[e] += dl;
          for (let k=0;k<3;k++) { const c = (v[k]-u[k])*dl/d; u[k] -= free[a]*c; v[k] += free[b]*c; } }
        for (let i=0;i<pos.length;i++) if (free[i]) for (const c of colliders) {
          const p = pos[i], a = c.pointA, x = c.pointB[0]-a[0], y = c.pointB[1]-a[1], z = c.pointB[2]-a[2];
          const t = c.shape === "capsule" ? Math.min(1,Math.max(0,((p[0]-a[0])*x+(p[1]-a[1])*y+(p[2]-a[2])*z)/Math.max(x*x+y*y+z*z,1e-12))) : 0;
          const dx = p[0]-a[0]-x*t, dy = p[1]-a[1]-y*t, dz = p[2]-a[2]-z*t, d = Math.sqrt(dx*dx+dy*dy+dz*dz), r = c.radius+clearance;
          if (d < r) { const f = d > 1e-8 ? r/d-1 : 0; p[0] += dx*f; p[1] += d > 1e-8 ? dy*f : r; p[2] += dz*f; }
        } }
      for (let i=0;i<pos.length;i++) if (free[i]) { const p = pos[i], a = anchorPos[i], scale = radius/Math.hypot(radius,p[0]-a[0],p[1]-a[1],p[2]-a[2]) || 0;
        for (let k=0;k<3;k++) { p[k] = a[k]+(p[k]-a[k])*scale; vel[i][k] = (p[k]-prev[i][k])*keep/h; } }
    }
    if (target) this.applyToMesh(target); return this.pos;
  }
}
export function setWardrobeZoneVisible(rootObject3D, zone, visible) {
  if (!rootObject3D || !zone) return 0;
  const toPart = (s) => { const k = String(s).toLowerCase(); return k.startsWith("t2a_part_") ? k : (k === "hair_style" ? "t2a_part_hair" : `t2a_part_${k}`); };
  const zLow = String(zone).toLowerCase(), key = toPart(zLow);
  const matches = T2A_WARDROBE_MANIFEST.zones.filter(z => toPart(z.slot) === key || toPart(z.meshName) === key);
  if (!visible && matches.some(z => !z.removable)) return 0;
  const entry = matches[0];
  const targets = new Set([toPart(zLow), zLow]); if (entry?.slot) targets.add(toPart(entry.slot)); if (entry?.meshName) targets.add(entry.meshName.toLowerCase());
  const toggled = new Set(); walkNodes(rootObject3D, (n) => { if (targets.has((n.name || "").toLowerCase())) { n.visible = Boolean(visible); walkNodes(n, (d) => { if (d.isMesh) { d.visible = Boolean(visible); toggled.add(d); } }); } });
  if (toggled.size === 0 && entry?.meshName) { const pfx = entry.meshName.toLowerCase(); walkNodes(rootObject3D, (n) => { if (n.isMesh && (n.name || "").toLowerCase().startsWith(pfx)) { n.visible = Boolean(visible); toggled.add(n); } }); }
  return toggled.size;
}
export function applyWardrobeSlot(rootObject3D, slotName, visible) { return setWardrobeZoneVisible(rootObject3D, slotName, visible) > 0; }
"#;
pub fn render_physics_script_bundle(asset_name: &str, physics: &CharacterPhysicsIr, wardrobe: &WardrobeZoneManifest, nedo_payload: Option<&TinyNedoWebGpuPayload>) -> T2aResult<PhysicsScriptBundle> {
    Ok(PhysicsScriptBundle {
        unity_physics_setup_cs: render_unity_physics_setup(asset_name, physics)?,
        unity_wardrobe_controller_cs: render_unity_wardrobe_controller(asset_name, wardrobe)?, godot_physics_setup_gd: render_godot_physics_setup(asset_name, physics, wardrobe)?,
        ue5_physics_manifest_json: render_ue5_physics_manifest(asset_name, physics, wardrobe)?, ue5_physics_import_py: render_ue5_physics_import_script(asset_name),
        web_tiny_nedo_runtime_mjs: render_web_tiny_nedo_runtime(asset_name, physics, wardrobe, nedo_payload)?,
    })
}
pub fn write_physics_script_bundle(out_dir: &Path, bundle: &PhysicsScriptBundle) -> T2aResult<Vec<PathBuf>> {
    fs::create_dir_all(out_dir)?;
    let files = [
        ("T2A_PhysicsSetup.cs", &bundle.unity_physics_setup_cs), ("T2A_WardrobeController.cs", &bundle.unity_wardrobe_controller_cs),
        ("t2a_physics_setup.gd", &bundle.godot_physics_setup_gd), ("t2a_ue5_physics_manifest.json", &bundle.ue5_physics_manifest_json),
        ("t2a_ue5_physics_import.py", &bundle.ue5_physics_import_py), ("t2a_tiny_nedo_runtime.mjs", &bundle.web_tiny_nedo_runtime_mjs),
    ];
    files.into_iter().map(|(name, content)| { let path = out_dir.join(name); fs::write(&path, content)?; Ok(path) }).collect()
}
