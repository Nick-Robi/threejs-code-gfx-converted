using System;
using System.Collections.Generic;
using System.IO;
using UnityEngine;
using UnityEngine.Rendering;

namespace Three2Asset
{
    [RequireComponent(typeof(Camera))]
    public sealed class T2ANativePlayer : MonoBehaviour
    {
        [Serializable] sealed class Package { public string resources; public Order[] orders; }
        [Serializable] sealed class Order { public int[] indices; }
        [Serializable] sealed class Capture
        {
            public int version;
            public bool looped;
            public float[] times;
            public Image[] textures;
            public Draw[] draws;
        }
        [Serializable] sealed class Image
        {
            public int id, width, height, anisotropy;
            public bool srgb;
            public string wrapS, wrapT, mag, min, mipmap, data, format;
        }
        [Serializable] sealed class Draw
        {
            public int vertexCount;
            public string name, component, indices;
            public Channel[] attributes;
            public Binding[] bindings;
        }
        [Serializable] sealed class Channel
        {
            public int width, location;
            public string name;
            public string[] data;
        }
        [Serializable] sealed class Binding
        {
            public int group, binding, texture;
            public string kind;
            public string[] data;
            public Field[] fields;
            public string Slot => $"{group}x{binding}Data";
        }
        [Serializable] sealed class Field
        {
            public int offset, size;
            public string name;
        }

        public string bundle = "Three2Asset";
        public bool autoplay = true;
        public bool useUnityCamera;
        public float seconds;

        readonly Dictionary<int, Texture2D> textures = new();
        readonly List<Mesh> meshes = new();
        readonly List<Material> materials = new();
        readonly List<ComputeBuffer> buffers = new();
        readonly List<Action<int, float>> tracks = new();
        readonly HashSet<string> hidden = new();
        readonly Dictionary<string, float[]> cache = new();
        Capture capture;
        Order[] orders;
        int activeOrder;
        Camera target;
        CommandBuffer commands;
        string root;

        public IReadOnlyList<Mesh> Meshes => meshes;
        public IReadOnlyList<Material> Materials => materials;

        void Start() { if (capture == null) Load(Path.Combine(Application.streamingAssetsPath, bundle)); }
        void OnDisable() { Unload(); }
        void OnEnable() { if (didStart) Start(); }
        void LateUpdate()
        {
            if (capture != null) Sample(autoplay ? seconds + Time.deltaTime : seconds);
        }

        public void Load(string directory)
        {
            Unload();
            try
            {
                if (SystemInfo.graphicsDeviceType != GraphicsDeviceType.Direct3D11 &&
                    SystemInfo.graphicsDeviceType != GraphicsDeviceType.Direct3D12)
                    throw new NotSupportedException("Three2Asset shaders require Direct3D 11 or 12");
                if (QualitySettings.activeColorSpace != ColorSpace.Linear)
                    throw new NotSupportedException("Set the project color space to Linear for Three2Asset");
                target = GetComponent<Camera>();
                root = Path.GetFullPath(directory).TrimEnd(Path.DirectorySeparatorChar) + Path.DirectorySeparatorChar;
                capture = JsonUtility.FromJson<Capture>(File.ReadAllText(Path.Combine(root, "material.json")));
                if (capture.version != 1 || capture.times.Length == 0 || capture.draws.Length == 0)
                    throw new InvalidDataException("Invalid Three2Asset capture");
                var package = JsonUtility.FromJson<Package>(File.ReadAllText(Path.Combine(root, "unity.json")));
                orders = package.orders;
                activeOrder = 0;
                foreach (var image in capture.textures) LoadTexture(image);
                for (int i = 0; i < capture.draws.Length; i++) LoadDraw(capture.draws[i], package.resources + "/D" + i);
                cache.Clear();
                Sample(seconds);
                commands = new CommandBuffer { name = "Three2Asset" };
                Record();
                // WHY(invariant): `CameraEvent.AfterEverything` can read stale depth after Unity's final HDR blit.
                target.AddCommandBuffer(CameraEvent.BeforeImageEffects, commands);
            }
            catch
            {
                Unload();
                throw;
            }
        }

        public void Sample(float time)
        {
            var times = capture.times;
            float duration = times[times.Length - 1];
            seconds = capture.looped && duration > 0 ? Mathf.Repeat(time, duration) : Mathf.Clamp(time, 0, duration);
            int i = Array.BinarySearch(times, seconds);
            if (i < 0) i = Mathf.Max(0, ~i - 1);
            float t = i + 1 < times.Length ? Mathf.InverseLerp(times[i], times[i + 1], seconds) : 0;
            foreach (var track in tracks) track(i, t);
            int nearest = t >= 0.5f ? i + 1 : i;
            if (orders?.Length > 0 && nearest != activeOrder)
            {
                activeOrder = nearest;
                if (commands != null) Record();
            }
        }

        void Record()
        {
            commands.Clear();
            for (int j = 0; j < meshes.Count; j++)
            {
                int i = orders?.Length > 0 ? orders[activeOrder].indices[j] : j;
                if (!hidden.Contains(capture.draws[i].component))
                    commands.DrawMesh(meshes[i], Matrix4x4.identity, materials[i], 0, 0);
            }
        }

        public void SetComponentVisible(string component, bool visible)
        {
            if (visible) hidden.Remove(component); else hidden.Add(component);
            if (commands != null) Record();
        }

        static void Release(UnityEngine.Object item)
        {
            if (Application.isPlaying) Destroy(item); else DestroyImmediate(item);
        }

        public void Unload()
        {
            if (commands != null)
            {
                if (target) target.RemoveCommandBuffer(CameraEvent.BeforeImageEffects, commands);
                commands.Release();
                commands = null;
            }
            foreach (var buffer in buffers) buffer.Release();
            foreach (var mat in materials) Release(mat);
            foreach (var mesh in meshes) Release(mesh);
            foreach (var tex in textures.Values) Release(tex);
            textures.Clear();
            meshes.Clear();
            materials.Clear();
            buffers.Clear();
            tracks.Clear();
            cache.Clear();
            hidden.Clear();
            capture = null;
            orders = null;
        }

        byte[] Read(string path)
        {
            string file = Path.GetFullPath(Path.Combine(root, path));
            if (!file.StartsWith(root, StringComparison.Ordinal) || !file.EndsWith(".bin", StringComparison.Ordinal))
                throw new InvalidDataException("Invalid Three2Asset data path");
            return File.ReadAllBytes(file);
        }

        static TextureWrapMode Wrap(string value) =>
            value == "repeat" ? TextureWrapMode.Repeat :
            value == "mirror-repeat" ? TextureWrapMode.Mirror : TextureWrapMode.Clamp;

        void LoadTexture(Image image)
        {
            bool mips = image.mipmap != "none";
            var format = image.format switch
            {
                null or "" => TextureFormat.RGBA32,
                "rg16float" => TextureFormat.RGHalf,
                "rgba16float" => TextureFormat.RGBAHalf,
                _ => throw new InvalidDataException("Unsupported texture format " + image.format)
            };
            var tex = new Texture2D(image.width, image.height, format, mips, !image.srgb);
            textures.Add(image.id, tex);
            tex.wrapModeU = Wrap(image.wrapS);
            tex.wrapModeV = Wrap(image.wrapT);
            tex.filterMode = image.mag == "nearest" ? FilterMode.Point :
                image.mipmap == "linear" ? FilterMode.Trilinear : FilterMode.Bilinear;
            tex.anisoLevel = image.anisotropy;
            var bytes = Read(image.data);
            int bpp = format == TextureFormat.RGBAHalf ? 8 : 4;
            if (bytes.Length != checked(image.width * image.height * bpp)) throw new InvalidDataException(image.data);
            tex.SetPixelData(bytes, 0);
            tex.Apply(mips, true);
        }

        float[][] Frames(string[] paths)
        {
            if (paths.Length != 1 && paths.Length != capture.times.Length) throw new InvalidDataException("Missing frames");
            var frames = new float[paths.Length][];
            for (int i = 0; i < paths.Length; i++)
            {
                string path = paths[i];
                if (!cache.TryGetValue(path, out float[] values))
                {
                    var bytes = Read(path);
                    if (bytes.Length == 0 || bytes.Length % 4 != 0) throw new InvalidDataException(path);
                    values = new float[bytes.Length / 4];
                    Buffer.BlockCopy(bytes, 0, values, 0, bytes.Length);
                    cache.Add(path, values);
                }
                frames[i] = values;
                if (values.Length != frames[0].Length) throw new InvalidDataException(path);
            }
            return frames;
        }

        void Track(float[][] frames, bool cubic, bool always, Action<float[]> upload)
        {
            if (frames.Length == 1 && !always) { upload(frames[0]); return; }
            var values = new float[frames[0].Length];
            int end = frames.Length - 1;
            tracks.Add((i, t) =>
            {
                i = Math.Min(i, end);
                var a = frames[i];
                if (i == end || t == 0) Array.Copy(a, values, values.Length);
                else
                {
                    var b = frames[i + 1];
                    if (cubic)
                    {
                        var p = frames[i > 0 ? i - 1 : capture.looped ? end - 1 : 0];
                        var q = frames[i + 2 <= end ? i + 2 : capture.looped ? 1 : end];
                        for (int k = 0; k < values.Length; k++)
                        {
                            float d = b[k] - a[k], u = (b[k] - p[k]) * 0.5f, v = (q[k] - a[k]) * 0.5f;
                            values[k] = a[k] + t * (u + t * (3 * d - 2 * u - v + t * (u + v - 2 * d)));
                        }
                    }
                    else for (int k = 0; k < values.Length; k++) values[k] = a[k] + t * (b[k] - a[k]);
                }
                upload(values);
            });
        }

        void LoadDraw(Draw draw, string shaderPath)
        {
            var shader = Resources.Load<Shader>(shaderPath);
            if (!shader || !shader.isSupported) throw new InvalidDataException("Missing or unsupported shader " + shaderPath);
            var material = new Material(shader) { name = draw.name };
            materials.Add(material);
            var mesh = new Mesh { name = draw.component + "/" + draw.name, indexFormat = IndexFormat.UInt32 };
            meshes.Add(mesh);
            mesh.MarkDynamic();
            mesh.vertices = new Vector3[draw.vertexCount];
            foreach (var attr in draw.attributes) LoadChannel(mesh, attr);
            var bytes = Read(draw.indices);
            if (bytes.Length % 12 != 0) throw new InvalidDataException(draw.indices);
            var indices = new int[bytes.Length / 4];
            Buffer.BlockCopy(bytes, 0, indices, 0, bytes.Length);
            mesh.triangles = indices;
            foreach (var binding in draw.bindings)
            {
                if (binding.kind == "texture") material.SetTexture("T2ATex" + binding.Slot, textures[binding.texture]);
                if (binding.kind == "uniform") LoadUniform(material, binding);
            }
        }

        void LoadChannel(Mesh mesh, Channel channel)
        {
            int width = channel.width;
            var frames = Frames(channel.data);
            if (frames[0].Length != mesh.vertexCount * width) throw new InvalidDataException(channel.name);
            if (channel.name == "position")
            {
                var p = new Vector3[mesh.vertexCount];
                Track(frames, true, false, raw =>
                {
                    for (int i = 0, k = 0; i < p.Length; i++, k += 3) p[i] = new Vector3(raw[k], raw[k + 1], raw[k + 2]);
                    mesh.SetVertices(p);
                });
            }
            else
            {
                var uv = new Vector4[mesh.vertexCount];
                Track(frames, false, false, raw =>
                {
                    for (int i = 0, k = 0; i < uv.Length; i++, k += width)
                        uv[i] = new Vector4(raw[k], width > 1 ? raw[k + 1] : 0, width > 2 ? raw[k + 2] : 0, width > 3 ? raw[k + 3] : 0);
                    mesh.SetUVs(channel.location, uv);
                });
            }
        }

        void LoadUniform(Material material, Binding binding)
        {
            var frames = Frames(binding.data);
            int count = (frames[0].Length + 3) / 4;
            var buffer = new ComputeBuffer(count, 16, ComputeBufferType.Constant);
            buffers.Add(buffer);
            material.SetConstantBuffer("T2ABlock" + binding.Slot, buffer, 0, count * 16);
            var packed = new Vector4[count];
            bool camera = Array.Exists(binding.fields, f => f.name == "cameraProjectionMatrix" || f.name == "cameraViewMatrix");
            Track(frames, false, camera, raw =>
            {
                if (camera && useUnityCamera)
                {
                    foreach (var field in binding.fields)
                    {
                        Matrix4x4 m;
                        if (field.name == "cameraViewMatrix") m = target.worldToCameraMatrix;
                        else if (field.name == "cameraProjectionMatrix")
                        {
                            m = target.projectionMatrix;
                            m.SetRow(2, 0.5f * (m.GetRow(2) + m.GetRow(3)));
                        }
                        else continue;
                        if (field.size != 64) throw new InvalidDataException(field.name);
                        for (int k = 0; k < 16; k++) raw[field.offset / 4 + k] = m[k];
                    }
                }
                for (int k = 0; k < raw.Length; k++) packed[k / 4][k % 4] = raw[k];
                buffer.SetData(packed);
            });
        }
    }
}
