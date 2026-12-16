import argparse
import ast
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import zlib

WORKER = Path(__file__).resolve().parent
OUTPUT = WORKER.parents[2] / "out"
VERSION = "6000.3.29f1"
UNITY = Path(os.environ.get("ProgramFiles", "C:/Program Files")) / "Unity/Hub/Editor" / VERSION / "Editor/Unity.exe"
FBX = "asset_unity.fbx"
SCRIPT = "Three2AssetImportPostprocessor"
PREFAB = WORKER / "Editor/Three2AssetPrefab.cs"
SLOTS = {
    "base_map": "BaseMap",
    "normal_gl": "Normal_GL",
    "urp_metallic_smoothness": "MetallicSmoothness",
    "urp_ao": "AO",
    "hdrp_mask_map": "MaskMap",
    "emissive": "Emissive",
}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def reviewed_source():
    source = (WORKER.parent / "blender/channel_packer.py").read_text(encoding="utf-8")
    for statement in ast.parse(source).body:
        if isinstance(statement, ast.Assign) and any(
            isinstance(name, ast.Name) and name.id == "UNITY_POSTPROCESSOR" for name in statement.targets
        ):
            script = ast.literal_eval(statement.value)
            require(f"class {SCRIPT} : AssetPostprocessor" in script, "invalid shipped postprocessor")
            return script
    raise ValueError("missing shipped postprocessor")


def local_file(path):
    require(path.is_file() and not path.is_symlink(), f"missing or linked file {path}")
    return path


def png_bytes(path):
    data = local_file(path).read_bytes()
    require(data[:16] == b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR", f"invalid PNG {path.name}")
    offset, pixels = 8, False
    while offset + 12 <= len(data):
        size = int.from_bytes(data[offset:offset + 4], "big")
        end = offset + 12 + size
        tag = data[offset + 4:offset + 8]
        crc = int.from_bytes(data[end - 4:end], "big")
        require(end <= len(data) and zlib.crc32(data[offset + 4:end - 4]) == crc, f"corrupt PNG {path.name}")
        if tag == b"IEND":
            require(end == len(data) and size == 0 and pixels, f"malformed PNG {path.name}")
            return data
        pixels |= tag == b"IDAT" and size > 0
        offset = end
    raise ValueError(f"incomplete PNG {path.name}")


def validate_export(fbx):
    require(fbx.name == FBX and fbx.parent.name == "unity", f"expected unity/{FBX}")
    with local_file(fbx).open("rb") as stream:
        require(stream.read(23) == b"Kaydara FBX Binary  \0\x1a\0", "not a Blender binary FBX")
    report = local_file(fbx.parent.parent / "export_report.json")
    data = json.loads(report.read_text(encoding="utf-8"))
    require(data["ok"] is True, "Blender export failed")
    target = data["targets"]["unity"]
    entries = data["roundtrip"]["unity"]
    require(isinstance(entries, list) and len(entries) == 1, "missing or ambiguous Unity FBX roundtrip")
    item = entries[0]
    require(item["format"] == "fbx" and item["ok"] is True, "Blender FBX reimport failed")
    # WHY(platform): On Windows, Blender records the staging path before the exporter moves the bundle.
    require(target["fbx"] == item["file"] and target["fbx"].replace("\\", "/").split("/")[-2:] == ["unity", FBX],
            "export report identifies a different FBX")
    require(item["file_bytes"] == fbx.stat().st_size > 27, "FBX byte count differs from Blender report")
    for metric in ("mesh_count", "tris"):
        count = item[metric]
        original = data["source"][metric]
        require(type(count) is int and type(original) is int and count > 0 and count == original,
                f"roundtrip {metric} mismatch")
    require(0 <= item["max_dim_rel_error_pct"] <= 1, "Blender roundtrip dimensions failed")
    maps = target["textures"]
    require(isinstance(maps, dict) and maps and len({s.lower() for s in maps}) == len(maps),
            "empty or ambiguous Unity texture manifest")
    names = data["source"]["materials"]
    require(isinstance(names, list) and all(isinstance(name, str) for name in names)
            and sorted(names) == sorted(maps), "incomplete material manifest")
    return item, maps


def copy_textures(folder, destination, maps):
    textures = folder / "textures"
    require(textures.resolve() == folder.resolve() / "textures", "linked texture directory")
    destination.mkdir(parents=True)
    for stem, slots in maps.items():
        require(re.fullmatch("[A-Za-z0-9_]+", stem), f"invalid material stem {stem}")
        require(isinstance(slots, dict) and slots.keys() in (SLOTS.keys(), SLOTS.keys() - {"emissive"}),
                f"unexpected or missing texture slots for {stem}")
        for key, relative in slots.items():
            name = f"T_{stem}_{SLOTS[key]}.png"
            require(relative.replace("\\", "/") == f"textures/{name}", f"unexpected path for {name}")
            (destination / name).write_bytes(png_bytes(textures / name))


def stage(project, fbx, maps, script, *, standalone=True):
    bundle = project / "Assets/Bundle"
    copy_textures(fbx.parent, bundle / "textures", maps)
    (project / ".t2a-scratch").touch(exist_ok=False)
    shutil.copyfile(fbx, bundle / FBX)
    shutil.copyfile(bundle / FBX, bundle / "Control.fbx")
    normal = bundle / "textures" / f"T_{next(iter(maps))}_Normal_GL.png"
    shutil.copyfile(normal, bundle / "textures/Control_Normal_GL.png")
    editor = project / "Assets/Editor"
    editor.mkdir()
    (editor / f"{SCRIPT}.cs").write_bytes(script.encode())
    checker = (WORKER / "Editor/Three2AssetCheck.cs").read_text(encoding="utf-8")
    prefab = PREFAB.read_text(encoding="utf-8")
    if standalone:
        (editor / PREFAB.name).write_bytes(prefab.encode())
    else:
        # WHY(compat): The import-only API retains the two-script allowlist in `test_verify_import.py`.
        checker += "\n" + prefab
    (editor / "Three2AssetCheck.cs").write_bytes(checker.encode())
    (project / "ProjectSettings").mkdir()
    (project / "ProjectSettings/ProjectVersion.txt").write_text(f"m_EditorVersion: {VERSION}\n", encoding="utf-8")
    (project / "Packages").mkdir()
    modules = {f"com.unity.modules.{m}": "1.0.0" for m in ("animation", "imageconversion", "physics")}
    (project / "Packages/manifest.json").write_text(json.dumps({"dependencies": modules}), encoding="utf-8")
    return hashlib.sha256(prefab.encode()).hexdigest()


def fresh_output(path):
    output = path.resolve()
    require(OUTPUT in output.parents, f"choose a new directory under {OUTPUT}")
    for parent in output.parents:
        if parent == OUTPUT:
            break
        require(not (parent / "ProjectSettings").exists(), "refusing to write inside a Unity project")
    output.mkdir(parents=True, exist_ok=False)
    return output


def verify_results(kind, result, item, maps):
    require(result["status"] == "PASS", result.get("error") or "Unity verification failed")
    require(result["kind"] == kind and result["version"] == VERSION, "wrong Unity invocation")
    require(result["isolated"] is True, "unrelated importer settings changed")
    for metric in ("meshes", "triangles", "vertices", "bindings"):
        require(type(result[metric]) is int and result[metric] > 0, f"invalid Unity {metric}")
    require(result["meshes"] == item["mesh_count"] and result["triangles"] == item["tris"],
            "imported geometry counts differ from Blender")
    require(isinstance(result["materials"], list) and sorted(result["materials"]) == sorted(maps),
            "imported materials differ from Blender")
    require(result["bindings"] == sum(4 + ("emissive" in slots) for slots in maps.values()),
            "incomplete Standard shader texture bindings")
    if kind == "character":
        require(result["humanoid"] is True and 0 < result["bentVertices"] <= result["weightedVertices"] <= result["vertices"]
                and result["restored"] is True and 0 <= result["maxRestErrorMetres"] <= 1e-4
                and math.isfinite(result["maxBendMetres"]) and result["maxBendMetres"] > 1e-4,
                "incomplete humanoid deformation proof")
    if kind == "vehicle":
        require(result["wheelsMoved"] == 4, "independent wheel movement missing")
    if kind == "environment":
        require(result["floorHits"] >= 3 and result["doors"] > 0, "walkable floor or door missing")


def verify_prefab(project, kind, result):
    require(result.get("prefabReloaded") is True and result.get("originalPreserved") is True,
            "missing saved prefab reload or preservation proof")
    prefab = result.get("prefabPath", "")
    require(re.fullmatch(r"Assets/Bundle/asset_unity [1-9][0-9]*\.prefab", prefab), "unexpected prefab path")
    for path in ("Assets/Bundle/asset_unity.prefab", prefab):
        require(local_file(project / path).stat().st_size > 0, "empty prefab")
    if kind == "character":
        avatar = Path(prefab).with_suffix(".asset")
        require(result.get("avatarPath") == avatar.as_posix() and local_file(project / avatar).stat().st_size > 0,
                "missing persistent Avatar")
    if kind in ("vehicle", "prop"):
        require(result.get("bodyHit") is True, "missing body collision proof")


def verify(fbx, kind, path, *, require_prefab=False):
    report = {"status": "FAIL", "kind": kind, "input": str(fbx), "unityExit": None}
    output = None
    try:
        output = fresh_output(path)
        report["exportReport"] = str(fbx.parent.parent / "export_report.json")
        item, maps = validate_export(fbx)
        script = reviewed_source()
        project = output / "project"
        report["prefabScriptSha256"] = stage(project, fbx, maps, script, standalone=require_prefab)
        report["postprocessorSha256"] = hashlib.sha256(script.encode()).hexdigest()
        with (project / "Assets/Bundle" / FBX).open("rb") as stream:
            report["fbxSha256"] = hashlib.file_digest(stream, "sha256").hexdigest()
        report["unityLog"] = str(output / "unity.log")
        report["unityReport"] = str(project / "unity-report.json")
        command = [str(UNITY), "-batchmode", "-nographics", "-quit", "-projectPath", str(project),
                   "-logFile", report["unityLog"], "-executeMethod", "Three2AssetCheck.Run", "-t2aKind", kind]
        report["command"] = command
        report["unityExit"] = subprocess.run(command, timeout=300, check=False).returncode
        result = Path(report["unityReport"])
        require(result.is_file(), "Unity produced no report, inspect unity.log")
        report["checks"] = json.loads(result.read_text(encoding="utf-8-sig"))
        verify_results(kind, report["checks"], item, maps)
        if require_prefab or "prefabReloaded" in report["checks"]:
            verify_prefab(project, kind, report["checks"])
        require(report["unityExit"] == 0, "Unity exited with an error, inspect unity.log")
        report["status"] = "PASS"
    except (OSError, ValueError, KeyError, TypeError, AttributeError, subprocess.SubprocessError) as error:
        report["error"] = f"{type(error).__name__} {error}"
    if output:
        (output / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return report


def main():
    parser = argparse.ArgumentParser(description="Verify a Blender Unity bundle in a fresh Unity 6 project.")
    parser.add_argument("--input", type=Path, required=True, help="presets/unity/asset_unity.fbx beside textures/")
    parser.add_argument("--kind", choices=("character", "prop", "vehicle", "environment"), required=True)
    parser.add_argument("--out", type=Path, required=True, help="new directory under repository out/ for report.json and scratch project")
    args = parser.parse_args()
    report = verify(args.input, args.kind, args.out, require_prefab=True)
    print(json.dumps(report, indent=2))
    return 0 if report["status"] == "PASS" else 1


if __name__ == "__main__":
    sys.exit(main())
