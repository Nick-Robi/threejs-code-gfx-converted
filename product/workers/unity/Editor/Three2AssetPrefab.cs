#if UNITY_EDITOR
namespace Three2Asset.EditorTools
{
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;
using Object = UnityEngine.Object;

public static class Three2AssetPrefab
{
    public const string PrefabMenu = "Assets/Three2Asset/Create Prefab from Selected FBX";
    const string Wheel = "T2A_Part_Wheel_";

    static bool SelectedModel(Object asset)
    {
        if (!(asset is GameObject) || !AssetDatabase.IsMainAsset(asset)) return false;
        string path = AssetDatabase.GetAssetPath(asset);
        return path.StartsWith("Assets/", StringComparison.Ordinal) &&
            path.EndsWith(".fbx", StringComparison.OrdinalIgnoreCase) && AssetImporter.GetAtPath(path) is ModelImporter;
    }

    [MenuItem(PrefabMenu, true)]
    static bool CanCreate() => !EditorApplication.isPlayingOrWillChangePlaymode && Selection.objects.Any(SelectedModel);

    [MenuItem(PrefabMenu)]
    public static void CreateSelected()
    {
        if (!CanCreate()) return;
        foreach (var model in Selection.objects.Where(SelectedModel).Cast<GameObject>().ToArray())
        {
            var path = Create(model);
            Debug.Log("Created " + path, AssetDatabase.LoadAssetAtPath<GameObject>(path));
        }
    }

    static string NewPath(string path)
    {
        var unique = AssetDatabase.GenerateUniqueAssetPath(path);
        Require(!string.IsNullOrEmpty(unique) && !File.Exists(unique) && !File.Exists(unique + ".meta") &&
            !Directory.Exists(unique), "Refusing to overwrite " + unique);
        return unique;
    }

    static string Create(GameObject model)
    {
        var scene = EditorSceneManager.NewPreviewScene();
        try
        {
            var root = (GameObject)Object.Instantiate(model, scene);
            root.name = model.name;
            var path = NewPath(Path.ChangeExtension(AssetDatabase.GetAssetPath(model), ".prefab"));
            var parts = root.GetComponentsInChildren<Transform>(true);
            var wheels = parts.Where(t => t.name.StartsWith(Wheel, StringComparison.Ordinal)).ToArray();
            if (root.GetComponentInChildren<SkinnedMeshRenderer>(true))
                AttachAvatar(root, NewPath(Path.ChangeExtension(path, ".asset")));
            else if (parts.Any(t => t.name == "T2A_Part_Floor"))
                AddFloor(Part(root, "T2A_Part_Floor"));
            else
                AddBody(root, wheels);
            PrefabUtility.SaveAsPrefabAsset(root, path, out bool saved);
            Require(saved, "Cannot save " + path);
            return path;
        }
        finally { EditorSceneManager.ClosePreviewScene(scene); }
    }

    static void AddBody(GameObject root, Transform[] wheels)
    {
        if (wheels.Length > 0)
        {
            foreach (var id in new[] { "FL", "FR", "RL", "RR" })
            {
                var wheel = Part(root, Wheel + id);
                Require(wheel.parent == wheels[0].parent && wheel.GetComponentInChildren<MeshFilter>(),
                    "Empty or nested wheel " + wheel.name);
            }
            Require(wheels.Length == 4 && wheels.Select(t => t.position).Distinct().Count() == 4, "Invalid wheel pivots");
        }
        var bounds = new Bounds();
        bool first = true;
        foreach (var filter in root.GetComponentsInChildren<MeshFilter>())
        {
            if (wheels.Any(w => filter.transform.IsChildOf(w))) continue;
            var local = root.transform.worldToLocalMatrix * filter.transform.localToWorldMatrix;
            foreach (var point in filter.sharedMesh.vertices)
            {
                var p = local.MultiplyPoint3x4(point);
                if (first) bounds = new Bounds(p, Vector3.zero);
                else bounds.Encapsulate(p);
                first = false;
            }
        }
        Require(!first && float.IsFinite(bounds.size.sqrMagnitude) && bounds.size.sqrMagnitude > 0, "Missing body geometry");
        var box = root.AddComponent<BoxCollider>();
        box.center = bounds.center;
        box.size = Vector3.Max(bounds.size, Vector3.one * 0.001f);
    }

    static void AddFloor(Transform floor)
    {
        var filters = floor.GetComponentsInChildren<MeshFilter>();
        Require(filters.Length > 0, "Missing floor geometry");
        foreach (var filter in filters)
            filter.gameObject.AddComponent<MeshCollider>().sharedMesh = filter.sharedMesh;
    }

    static void Require(bool valid, string message)
    {
        if (!valid) throw new InvalidDataException(message);
    }

    public static Transform Part(GameObject root, string name)
    {
        var matches = root.GetComponentsInChildren<Transform>(true).Where(t => t.name == name).ToArray();
        Require(matches.Length == 1, $"expected one {name}, found {matches.Length}");
        return matches[0];
    }

    public static List<HumanBone> Mapping(GameObject root)
    {
        var human = new List<HumanBone>();
        for (int i = 0; i < HumanTrait.BoneCount; i++)
        {
            var id = (HumanBodyBones)i;
            if (!HumanTrait.RequiredBone(i) && id != HumanBodyBones.Chest && id != HumanBodyBones.Neck) continue;
            var bone = Part(root, id.ToString());
            int parent = HumanTrait.GetParentBone(i);
            while (parent >= 0 && !HumanTrait.RequiredBone(parent) && parent != (int)HumanBodyBones.Chest &&
                parent != (int)HumanBodyBones.Neck) parent = HumanTrait.GetParentBone(parent);
            if (parent >= 0)
                Require(bone.IsChildOf(Part(root, ((HumanBodyBones)parent).ToString())), "disconnected " + bone.name);
            human.Add(new HumanBone { boneName = bone.name, humanName = HumanTrait.BoneName[i],
                limit = new HumanLimit { useDefaultValues = true } });
        }
        return human;
    }

    static void AttachAvatar(GameObject root, string path)
    {
        var hips = Part(root, "Hips");
        var human = Mapping(root);
        var hierarchy = root.GetComponentsInChildren<Transform>(true);
        var desc = new HumanDescription {
            human = human.ToArray(),
            skeleton = hierarchy.Where(t => hips.IsChildOf(t) || t.IsChildOf(hips)).Select(t => new SkeletonBone {
                name = t.name, position = t.localPosition, rotation = t.localRotation, scale = t.localScale
            }).ToArray(),
            upperArmTwist = 0.5f, lowerArmTwist = 0.5f, upperLegTwist = 0.5f, lowerLegTwist = 0.5f,
            armStretch = 0.05f, legStretch = 0.05f
        };
        var avatar = AvatarBuilder.BuildHumanAvatar(root, desc);
        Require(avatar && avatar.isValid && avatar.isHuman, "Unity rejected the imported human skeleton");
        var animator = root.GetComponent<Animator>();
        if (!animator) animator = root.AddComponent<Animator>();
        avatar.name = root.name + " Humanoid";
        AssetDatabase.CreateAsset(avatar, path);
        animator.avatar = AssetDatabase.LoadAssetAtPath<Avatar>(path);
        Require(animator.avatar && animator.avatar.isValid && animator.avatar.isHuman, "Cannot persist " + path);
    }
}
}
#endif
