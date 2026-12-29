use std::io::Write;
use std::process::{Command, Stdio};

use t2a_export::physics_scripts::{render_physics_script_bundle, render_ue5_physics_import_script};
use t2a_types::CharacterPhysicsIr;

fn run_script(interpreter: &str, args: &[&str], source: &str) {
    let mut child = Command::new(interpreter)
        .args(args)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

fn run_ue(test: &str) {
    let module = render_ue5_physics_import_script("Hero");
    let stub = r#"
from types import SimpleNamespace as Obj
class Props:
    def get_editor_property(self,k): return getattr(self,k)
    def set_editor_property(self,k,v): setattr(self,k,v)
ue=Obj(Vector=lambda *v:v, Rotator=Obj, KSphylElem=Obj, KSphereElem=Obj, EditorAssetLibrary=Obj(), log=lambda s:None)
col=dict(name="Col_Arm",boneName="arm",shape="capsule",offset=[0,0,0],radius=0.1)
"#;
    run_script(
        "python",
        &["-IB", "-"],
        &format!("__name__='fixture'\n{module}\n{stub}\n{test}"),
    );
}

#[test]
fn unreal_capsule_axis_tracks_both_endpoints() {
    run_ue(
        r#"
for tail in [[1,0,0],[0,1,0],[0,0,-1],[-1,3,2],[0,0,0]]:
    kind,elem=build_collision_elem(dict(col,tail=tail),100,ue)
    assert kind=="sphyl" and elem.center==tuple(x*50 for x in tail)
    assert elem.radius==10 and math.isclose(elem.length,100*math.hypot(*tail))
    if not elem.length: continue
    p,y=map(math.radians,[elem.rotation.pitch,elem.rotation.yaw])
    axis=[-math.sin(p)*math.cos(y),-math.sin(p)*math.sin(y),math.cos(p)]
    for v,t in zip(axis,tail): assert math.isclose(v*elem.length,t*100,abs_tol=1e-9),(axis,tail)
"#,
    );
}

#[test]
fn unreal_reimport_updates_named_shapes_without_duplicates() {
    run_ue(
        r#"
artist=Obj(name="Artist")
agg=Obj(sphyl_elems=[artist],sphere_elems=[])
body=Props(); body.bone_name="Arm"; body.agg_geom=agg
asset=Props(); asset.skeletal_body_setups=[body]
data=dict(colliders=[dict(col,tail=[1,0,0]),dict(col,shape="sphere",name="Col_Hand")])
for radius in [0.1,0.25]:
    data["colliders"][0]["radius"]=radius
    report=apply_physics_to_assets(data,Obj(),asset,ue)
    assert report["appliedColliders"]==2
    assert len(agg.sphyl_elems)==2 and agg.sphyl_elems[0] is artist
    assert len(agg.sphere_elems)==1
    assert agg.sphyl_elems[1].radius==radius*100
"#,
    );
}

#[test]
fn part_aliases_respect_wardrobe_removability() {
    let mut physics = CharacterPhysicsIr::default_anime_humanoid();
    let zone = &mut physics.wardrobe.zones[0];
    zone.slot = "top".into();
    zone.mesh_name = "shirt".into();
    zone.removable = false;
    physics.wardrobe.zones.truncate(1);
    let scripts = render_physics_script_bundle("Hero", &physics, &physics.wardrobe, None).unwrap();
    let test = r#"
import assert from 'node:assert/strict';
const child={name:"shirt",isMesh:true,visible:true};
const part={name:"T2A_Part_Top",visible:true,children:[child]};
for (const alias of ["shirt","top","T2A_Part_Top","t2a_part_top","T2A_Part_Shirt"]) {
    assert.equal(setWardrobeZoneVisible(part,alias,false),0,alias);
    assert.ok(child.visible && part.visible);
}
T2A_WARDROBE_MANIFEST.zones[0].removable=true;
assert.equal(setWardrobeZoneVisible(part,"T2A_Part_Top",false),1);
assert.ok(!child.visible && !part.visible);
assert.ok(applyWardrobeSlot(part,"top",true));
assert.ok(child.visible && part.visible);
"#;
    run_script(
        "node",
        &["--input-type=module", "-"],
        &format!("{}\n{test}", scripts.web_tiny_nedo_runtime_mjs),
    );
    assert!(scripts
        .unity_wardrobe_controller_cs
        .contains("NormalizePartName(z.Slot)"));
    assert!(scripts
        .godot_physics_setup_gd
        .contains("_part_name(str(z.get(\"slot\""));
}
