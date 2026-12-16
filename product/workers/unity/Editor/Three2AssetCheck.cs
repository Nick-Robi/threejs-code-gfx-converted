using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using UnityEditor;
using UnityEngine;
using static Three2Asset.EditorTools.Three2AssetPrefab;
using Object = UnityEngine.Object;

public static class Three2AssetCheck
{
    const string Bundle = "Assets/Bundle/";
    const string Model = Bundle + "asset_unity.fbx";
    const string Textures = Bundle + "textures/";

    [Serializable]
    sealed class Report
    {
        public string status = "FAIL", error, kind, version = Application.unityVersion;
        public int meshes, vertices, triangles, bindings, weightedVertices, bentVertices, wheelsMoved, floorHits, doors;
        public bool isolated, humanoid, restored, prefabReloaded, originalPreserved, bodyHit;
        public string prefabPath, avatarPath;
        public float maxBendMetres, maxRestErrorMetres;
        public List<string> materials = new List<string>();
        public List<string> bones = new List<string>();
        public List<string> unweightedAncestors = new List<string>();
    }

    static void Require(bool valid, string message)
    {
        if (!valid) throw new InvalidDataException(message);
    }

    public static void Run()
    {
        var report = new Report();
        try
        {
            var args = Environment.GetCommandLineArgs();
            int index = Array.IndexOf(args, "-t2aKind");
            Require(Application.isBatchMode && index >= 0 && File.Exists(".t2a-scratch"), "disposable project required");
            report.kind = args[index + 1];
            CheckIsolation();
            report.isolated = true;
            var importer = (ModelImporter)AssetImporter.GetAtPath(Model);
            Require(importer && importer.useFileScale && importer.globalScale == 1f &&
                importer.importNormals == ModelImporterNormals.Import && importer.importTangents == ModelImporterTangents.Import,
                "FBX import settings changed");
            var prefab = AssetDatabase.LoadAssetAtPath<GameObject>(Model);
            Require(prefab, "Unity failed to load " + Model);
            var root = Reload(prefab, report);
            try
            {
                foreach (var r in root.GetComponentsInChildren<Renderer>(true)) CheckMesh(r, report);
                Require(report.meshes > 0 && report.materials.Count > 0, "empty model");
                switch (report.kind)
                {
                    case "character": CheckCharacter(root, report); break;
                    case "vehicle": CheckBody(root, report); CheckWheels(root, report); break;
                    case "environment": CheckFloor(root, report); break;
                    case "prop": CheckBody(root, report); break;
                    default: throw new InvalidDataException("unknown kind");
                }
            }
            finally { Object.DestroyImmediate(root); }
            report.status = "PASS";
        }
        catch (Exception error)
        {
            report.error = error.Message;
            Debug.LogException(error);
        }
        File.WriteAllText("unity-report.json", JsonUtility.ToJson(report, true));
        EditorApplication.Exit(report.status == "PASS" ? 0 : 1);
    }

    static void CheckIsolation()
    {
        var model = (ModelImporter)AssetImporter.GetAtPath(Bundle + "Control.fbx");
        model.globalScale = 2;
        model.importTangents = ModelImporterTangents.None;
        model.SaveAndReimport();
        var normal = (TextureImporter)AssetImporter.GetAtPath(Textures + "Control_Normal_GL.png");
        normal.textureType = TextureImporterType.Default;
        normal.sRGBTexture = true;
        normal.SaveAndReimport();
        Require(model.globalScale == 2 && model.importTangents == ModelImporterTangents.None &&
            normal.textureType == TextureImporterType.Default && normal.sRGBTexture, "unrelated importer overwritten");
        var control = AssetDatabase.LoadAssetAtPath<GameObject>(Bundle + "Control.fbx");
        foreach (var material in control.GetComponentsInChildren<Renderer>(true).SelectMany(r => r.sharedMaterials))
            Require(!material || !material.mainTexture || !AssetDatabase.GetAssetPath(material.mainTexture).StartsWith(Textures),
                "unrelated model acquired a bundle material");
    }

    static void CheckMaterial(Material mat, Report report)
    {
        Require(mat && AssetDatabase.GetAssetPath(mat) == Model && mat.shader && mat.shader.name == "Standard",
            "missing persistent Standard material");
        if (report.materials.Contains(mat.name)) return;
        var prefix = Textures + "T_" + mat.name + "_";
        void Map(string slot, string suffix, bool srgb = false, string keyword = null)
        {
            var path = prefix + suffix + ".png";
            var tex = mat.GetTexture(slot) as Texture2D;
            var importer = AssetImporter.GetAtPath(path) as TextureImporter;
            Require(tex && tex.width > 0 && tex.height > 0 && AssetDatabase.GetAssetPath(tex) == path && importer &&
                importer.sRGBTexture == srgb && (suffix != "Normal_GL" || importer.textureType == TextureImporterType.NormalMap)
                && (keyword == null || mat.IsKeywordEnabled(keyword)), $"invalid {slot} binding or import flags for {path}");
            report.bindings++;
        }
        Map("_MainTex", "BaseMap", true);
        Map("_BumpMap", "Normal_GL", false, "_NORMALMAP");
        Map("_MetallicGlossMap", "MetallicSmoothness", false, "_METALLICGLOSSMAP");
        Map("_OcclusionMap", "AO");
        var mask = AssetImporter.GetAtPath(prefix + "MaskMap.png") as TextureImporter;
        Require(mask && !mask.sRGBTexture && AssetDatabase.LoadAssetAtPath<Texture2D>(mask.assetPath),
            "missing or nonlinear HDRP mask " + prefix);
        if (File.Exists(prefix + "Emissive.png")) Map("_EmissionMap", "Emissive", true, "_EMISSION");
        report.materials.Add(mat.name);
    }

    static void CheckMesh(Renderer renderer, Report report)
    {
        var mesh = renderer is SkinnedMeshRenderer skin ? skin.sharedMesh : renderer.GetComponent<MeshFilter>().sharedMesh;
        var materials = renderer.sharedMaterials;
        Require(mesh && mesh.vertexCount > 0 && mesh.subMeshCount > 0 && materials.Length == mesh.subMeshCount,
            "missing geometry or material slots on " + renderer.name);
        var points = mesh.vertices;
        var uv = mesh.uv;
        var normals = mesh.normals;
        var tangents = mesh.tangents;
        Require(uv.Length == points.Length && normals.Length == points.Length && tangents.Length == points.Length,
            "incomplete UV, normal or tangent stream on " + mesh.name);
        for (int i = 0; i < points.Length; i++)
        {
            points[i] = renderer.transform.TransformPoint(points[i]);
            Require(float.IsFinite(points[i].sqrMagnitude + uv[i].sqrMagnitude + normals[i].sqrMagnitude +
                tangents[i].sqrMagnitude) && normals[i].sqrMagnitude > 0 && Mathf.Abs(tangents[i].w) > 0,
                $"nonfinite or invalid vertex {mesh.name} {i}");
        }
        for (int slot = 0; slot < materials.Length; slot++)
        {
            CheckMaterial(materials[slot], report);
            var indices = mesh.GetTriangles(slot);
            Require(mesh.GetTopology(slot) == MeshTopology.Triangles && indices.Length > 0 && indices.Length % 3 == 0,
                "empty or invalid triangle stream " + mesh.name);
            for (int i = 0; i < indices.Length; i += 3)
            {
                int a = indices[i], b = indices[i + 1], c = indices[i + 2];
                float area = Vector3.Cross(points[b] - points[a], points[c] - points[a]).sqrMagnitude;
                var u = uv[b] - uv[a];
                var v = uv[c] - uv[a];
                float chart = u.x * v.y - u.y * v.x;
                Require(float.IsFinite(area) && area > 0 && float.IsFinite(chart) && chart != 0,
                    $"degenerate {mesh.name} slot {slot} triangle {i / 3} areaÂ² {area} UV determinant {chart}");
            }
            report.triangles += indices.Length / 3;
        }
        report.vertices += points.Length;
        report.meshes++;
    }

    static GameObject Reload(GameObject model, Report report)
    {
        const string first = Bundle + "asset_unity.prefab";
        Selection.objects = new Object[] { model, AssetDatabase.LoadAssetAtPath<Texture2D>(Textures + "Control_Normal_GL.png") };
        CreateSelected();
        Require(File.Exists(first), "menu failed to save selected FBX");
        var original = File.ReadAllBytes(first);
        Selection.activeObject = model;
        Require(EditorApplication.ExecuteMenuItem(PrefabMenu), "repeat creation failed");
        var paths = Directory.GetFiles(Bundle, "*.prefab", SearchOption.AllDirectories).Select(p => p.Replace('\\', '/')).ToArray();
        Require(paths.Length == 2 && paths.Contains(first) && original.SequenceEqual(File.ReadAllBytes(first)),
            "unselected model converted or original prefab overwritten");
        report.originalPreserved = true;
        report.prefabPath = paths.Single(p => p != first);
        Require(report.prefabPath.StartsWith(Bundle + "asset_unity "), "unexpected prefab location");
        AssetDatabase.ImportAsset(report.prefabPath, ImportAssetOptions.ForceSynchronousImport | ImportAssetOptions.ForceUpdate);
        var saved = AssetDatabase.LoadAssetAtPath<GameObject>(report.prefabPath);
        Require(saved && PrefabUtility.GetPrefabAssetType(saved) == PrefabAssetType.Regular, "missing saved prefab");
        report.prefabReloaded = true;
        return Object.Instantiate(saved);
    }

    static void CheckBody(GameObject root, Report report)
    {
        Physics.SyncTransforms();
        var box = root.GetComponent<BoxCollider>();
        Require(box && box.enabled && !box.isTrigger && box.bounds.size.x > 0 && box.bounds.size.z > 0 && box.bounds.size.y > 0 &&
            box.Raycast(new Ray(box.bounds.center + Vector3.up * (box.bounds.extents.y + 1), Vector3.down), out _, 2),
            "missing body collision");
        var body = root.GetComponentsInChildren<MeshFilter>().Where(m =>
            !m.GetComponentsInParent<Transform>().Any(t => t.name.StartsWith("T2A_Part_Wheel_"))).ToArray();
        var bounds = box.bounds;
        bounds.Expand(0.0001f);
        Require(body.Length > 0 && body.All(m => m.sharedMesh.vertices.All(p => bounds.Contains(m.transform.TransformPoint(p)))),
            "collider does not cover body geometry");
        report.bodyHit = true;
    }

    static void CheckWheels(GameObject root, Report report)
    {
        var wheels = new[] { "FL", "FR", "RL", "RR" }.Select(id => Part(root, "T2A_Part_Wheel_" + id)).ToArray();
        Require(wheels.Select(wheel => wheel.position).Distinct().Count() == wheels.Length, "coincident wheel pivots");
        foreach (var wheel in wheels)
        {
            Require(wheel.parent == wheels[0].parent && wheel.GetComponentInChildren<MeshFilter>(), "empty or nested " + wheel.name);
            CheckMotion(root, wheel);
            report.wheelsMoved++;
        }
    }

    static void CheckMotion(GameObject root, Transform part)
    {
        var meshes = root.GetComponentsInChildren<MeshFilter>(true);
        var before = meshes.Select(m => m.transform.TransformPoint(m.sharedMesh.vertices[0])).ToArray();
        var step = Vector3.up * 0.125f;
        var initial = part.localPosition;
        try
        {
            part.position += step;
            for (int i = 0; i < meshes.Length; i++)
            {
                var mesh = meshes[i];
                var delta = mesh.transform.TransformPoint(mesh.sharedMesh.vertices[0]) - before[i];
                var expected = mesh.transform.IsChildOf(part) ? step : Vector3.zero;
                Require((delta - expected).magnitude < 1e-5f, $"{part.name} motion mismatch on {mesh.name}");
            }
        }
        finally { part.localPosition = initial; }
    }

    static void CheckFloor(GameObject root, Report report)
    {
        var floor = Part(root, "T2A_Part_Floor");
        var doors = root.GetComponentsInChildren<Transform>(true).Where(t => t.name.StartsWith("T2A_Part_Door") &&
            !t.GetComponentsInParent<Transform>().Skip(1).Any(p => p.name.StartsWith("T2A_Part_Door")));
        foreach (var door in doors)
        {
            Require(!door.IsChildOf(floor) && !floor.IsChildOf(door) && door.GetComponentInChildren<MeshFilter>(),
                "door attached to floor or empty");
            CheckMotion(root, door);
            report.doors++;
        }
        Require(report.doors > 0, "missing independent door geometry");
        var colliders = floor.GetComponentsInChildren<MeshCollider>();
        Require(colliders.All(c => c.enabled && !c.isTrigger && c.sharedMesh && c.GetComponent<MeshFilter>().sharedMesh == c.sharedMesh),
            "incorrect floor collider");
        Require(colliders.Length > 0 && colliders.Length == floor.GetComponentsInChildren<MeshFilter>().Length,
            "missing floor geometry or collision");
        Physics.SyncTransforms();
        var bounds = colliders[0].bounds;
        foreach (var collider in colliders) bounds.Encapsulate(collider.bounds);
        Require(Mathf.Min(bounds.size.x, bounds.size.z) >= 1, "floor is narrower than one metre");
        foreach (float x in new[] { -0.25f, 0f, 0.25f })
        {
            var origin = new Vector3(bounds.center.x + x * bounds.size.x, bounds.max.y + 1, bounds.center.z);
            bool hit = colliders.Any(c => c.Raycast(new Ray(origin, Vector3.down), out var h, bounds.size.y + 2) && h.normal.y > 0.9f);
            Require(hit, "no walkable floor under " + origin);
            report.floorHits++;
        }
    }

    static void CheckCharacter(GameObject root, Report report)
    {
        var skins = root.GetComponentsInChildren<SkinnedMeshRenderer>(true);
        Require(skins.Length > 0, "no skinned meshes");
        var hips = Part(root, "Hips");
        var upper = Part(root, "LeftUpperArm");
        var elbow = Part(root, "LeftLowerArm");
        var animator = root.GetComponent<Animator>();
        Require(animator && animator.enabled && animator.avatar && animator.avatar.isValid && animator.avatar.isHuman,
            "missing saved Humanoid Animator or Avatar");
        report.avatarPath = AssetDatabase.GetAssetPath(animator.avatar);
        Require(report.avatarPath == Path.ChangeExtension(report.prefabPath, ".asset") && File.Exists(report.avatarPath),
            "missing persistent Avatar");
        foreach (var mapping in Mapping(root))
        {
            var id = (HumanBodyBones)Enum.Parse(typeof(HumanBodyBones), mapping.boneName);
            Require(animator.GetBoneTransform(id) == Part(root, mapping.boneName), "mapping mismatch " + id);
            report.bones.Add(mapping.boneName);
        }
        report.humanoid = true;
        bool blended = false;
        foreach (var skin in skins)
            blended |= CheckWeightsAndPose(skin, hips, upper, elbow, report);
        Require(blended && report.bentVertices > 0, "no blended elbow deformation");
        report.restored = true;
    }

    static bool CheckWeightsAndPose(SkinnedMeshRenderer skin, Transform hips, Transform upper, Transform elbow, Report report)
    {
        var mesh = skin.sharedMesh;
        var bones = skin.bones;
        var binds = mesh.bindposes;
        Require(bones.Length > 0 && bones.Length == binds.Length, "incomplete bind poses on " + skin.name);
        Require(skin.rootBone && hips.IsChildOf(skin.rootBone), "disconnected skin root on " + skin.name);
        var anatomical = new bool[bones.Length];
        for (int i = 0; i < bones.Length; i++)
        {
            var bone = bones[i];
            Require(bone && bone.IsChildOf(skin.rootBone) && float.IsFinite(binds[i].determinant) && binds[i].determinant != 0,
                $"invalid bone or bind pose {skin.name} {i}");
            for (int j = 0; j < 16; j++)
                Require(float.IsFinite(binds[i][j]), $"nonfinite bind pose {skin.name} {i}");
            anatomical[i] = bone.IsChildOf(hips);
            if (anatomical[i]) continue;
            // WHY(platform): Unity 6 on Windows imports unweighted Blender armature ancestors above Hips into the bind table.
            Require(hips.IsChildOf(bone), $"disconnected bone {skin.name} {bone.name}");
            if (!report.unweightedAncestors.Contains(bone.name)) report.unweightedAncestors.Add(bone.name);
        }
        var counts = mesh.GetBonesPerVertex();
        var weights = mesh.GetAllBoneWeights();
        Require(counts.Length == mesh.vertexCount, "incomplete weights on " + skin.name);
        var blends = new bool[mesh.vertexCount];
        int next = 0;
        for (int i = 0; i < counts.Length; i++)
        {
            float total = 0;
            bool forearm = false, shoulder = false;
            Require(counts[i] > 0 && counts[i] <= 4, $"invalid influence count {skin.name} {i}");
            for (int j = 0; j < counts[i]; j++)
            {
                var weight = weights[next++];
                Require(weight.weight > 0 && weight.weight <= 1 && weight.boneIndex >= 0 && weight.boneIndex < bones.Length,
                    $"invalid weight {skin.name} {i}");
                Require(anatomical[weight.boneIndex], $"weight outside Hips {skin.name} {i} {bones[weight.boneIndex].name}");
                total += weight.weight;
                forearm |= bones[weight.boneIndex] == elbow;
                shoulder |= bones[weight.boneIndex] == upper;
            }
            Require(Mathf.Abs(total - 1) < 1e-4f, $"unnormalized weight {skin.name} {i}");
            blends[i] = forearm && shoulder;
        }
        Require(next == weights.Length, "unused weights on " + skin.name);
        report.weightedVertices += mesh.vertexCount;
        var baked = new Mesh();
        Vector3[] Sample()
        {
            skin.BakeMesh(baked, false);
            Require(baked.vertexCount == mesh.vertexCount, "incomplete baked mesh " + skin.name);
            return baked.vertices;
        }
        float Distance(Vector3 a, Vector3 b) => skin.transform.TransformVector(a - b).magnitude;
        try
        {
            var vertices = mesh.vertices;
            var rest = Sample();
            var rotation = elbow.localRotation;
            Vector3[] bent;
            try
            {
                elbow.localRotation = rotation * Quaternion.AngleAxis(55, Vector3.forward);
                bent = Sample();
            }
            finally { elbow.localRotation = rotation; }
            var returned = Sample();
            bool movedBlend = false;
            for (int i = 0; i < rest.Length; i++)
            {
                float error = Mathf.Max(Distance(rest[i], vertices[i]), Distance(rest[i], returned[i]));
                float delta = Distance(rest[i], bent[i]);
                Require(float.IsFinite(delta) && error <= 1e-4f, $"invalid bend or rest error {error} m {skin.name} {i}");
                report.maxRestErrorMetres = Mathf.Max(report.maxRestErrorMetres, error);
                report.maxBendMetres = Mathf.Max(report.maxBendMetres, delta);
                if (delta > 1e-4f)
                {
                    report.bentVertices++;
                    movedBlend |= blends[i];
                }
            }
            return movedBlend;
        }
        finally { Object.DestroyImmediate(baked); }
    }
}
