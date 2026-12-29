import argparse
import base64
import json
import math
import struct
import time
import zlib
from pathlib import Path

import numpy as np


def build_skirt_grid(rings: int, cols: int, waist_r: float, hem_r: float, length: float):
    verts, pins = [], list(range(cols)) if rings > 0 else []
    color_batches = [[] for _ in range(6)]
    for r in range(rings):
        t = r / max(1, rings - 1)
        rad = waist_r + (hem_r - waist_r) * (t ** 1.15)
        y = 0.96 - t * length
        for c in range(cols):
            ang = 2.0 * math.pi * c / cols
            pleat = 0.012 * t * math.sin(ang * 12.0)
            verts.append([(rad + pleat) * math.cos(ang), y, (rad + pleat) * math.sin(ang)])
            i, j = r * cols + c, r * cols + (c + 1) % cols
            color_batches[c % 2].append((i, j))
            if r + 1 < rings:
                color_batches[2 + (r % 2)].append((i, i + cols))
                color_batches[4 + (r % 2)].append((i, j + cols))
    edges = [e for batch in color_batches for e in batch]
    batches = color_edges_greedy(edges) if cols % 2 else [b for b in color_batches if b]
    return verts, pins, edges, batches, 2 * max(0, rings - 1) * max(0, cols)


def color_edges_greedy(edges):
    batches, occupied = [], []
    for u, v in edges:
        for batch, used in zip(batches, occupied):
            if u not in used and v not in used:
                batch.append((u, v))
                used.update((u, v))
                break
        else:
            batches.append([(u, v)])
            occupied.append({u, v})
    return batches


def node_matrix(node):
    if "matrix" in node:
        return np.array(node["matrix"], dtype=float).reshape(4, 4).T
    x, y, z, w = node.get("rotation", (0, 0, 0, 1))
    matrix = np.eye(4)
    matrix[:3, :3] = [
        [1 - 2*(y*y + z*z), 2*(x*y - z*w), 2*(x*z + y*w)],
        [2*(x*y + z*w), 1 - 2*(x*x + z*z), 2*(y*z - x*w)],
        [2*(x*z - y*w), 2*(y*z + x*w), 1 - 2*(x*x + y*y)],
    ]
    matrix[:3, :3] *= node.get("scale", (1, 1, 1))
    matrix[:3, 3] = node.get("translation", (0, 0, 0))
    return matrix


def garment_nodes(doc, mesh_filter):
    tokens = [t.strip().lower() for t in mesh_filter.split(",") if t.strip()]
    nodes, matches = doc["nodes"], []
    def visit(index, parent, part):
        node = nodes[index]
        world = parent @ node_matrix(node)
        label = node.get("name", "").lower()
        if label.startswith("t2a_part_"):
            part = label[9:]
        if "mesh" in node:
            mesh = doc["meshes"][node["mesh"]]
            name = mesh.get("name") or node.get("name") or f"mesh_{node['mesh']}"
            key = name.lower() + " " + label
            lower = any(s in key for s in ("skirt", "slacks", "trousers", "pants", "shorts"))
            outer = any(s in key for s in ("cape", "outerwear", "jacket", "trench_coat", "vest"))
            rank = (0 if part == "bottom" else 1) if lower else 2 if outer else 3
            if any(t in key or (t.removeprefix("t2a_part_") == part and (part != "bottom" or lower)) for t in tokens):
                rank = 0
            elif tokens:
                rank = 3
            if rank < 3:
                matches.append((rank, name, mesh, world))
        for child in node.get("children", ()):
            visit(child, world, part)

    roots = (doc["scenes"][doc.get("scene", 0)]["nodes"] if doc.get("scenes") else
             sorted(set(range(len(nodes))) - {c for n in nodes for c in n.get("children", ())}))
    for root in roots:
        visit(root, np.eye(4), "")
    if not matches:
        raise ValueError(f"No garment matching {mesh_filter or 'bottom or outerwear'}")
    best = min(m[0] for m in matches)
    return [m[1:] for m in matches if m[0] == best]


def extract_garment_from_glb(glb_path: Path, mesh_filter: str = ""):
    data = glb_path.read_bytes()
    magic, version, size, json_len, kind = struct.unpack_from("<4sIIII", data)
    end = 20 + json_len
    if (magic, version, size, kind) != (b"glTF", 2, len(data), 0x4E4F534A):
        raise ValueError(f"Not a GLB v2 file: {glb_path}")
    doc = json.loads(data[20:end])
    length, kind = struct.unpack_from("<II", data, end)
    if kind != 0x004E4942 or end + 8 + length > len(data):
        raise ValueError("Missing GLB BIN chunk")
    blob = memoryview(data)[end + 8:end + 8 + length]

    def read(idx, kind):
        if type(idx) is not int or not 0 <= idx < len(doc["accessors"]):
            raise ValueError("Invalid garment accessor index")
        acc = doc["accessors"][idx]
        view_idx = acc.get("bufferView")
        if "sparse" in acc or acc.get("normalized") or acc.get("type") != kind:
            raise ValueError(f"Unsupported sparse, normalized or mistyped garment {kind} accessor")
        if type(view_idx) is not int or not 0 <= view_idx < len(doc["bufferViews"]):
            raise ValueError("Invalid garment buffer view")
        view = doc["bufferViews"][view_idx]
        types = {5121: "u1", 5123: "<u2", 5125: "<u4"} if kind == "SCALAR" else {5120: "i1", 5121: "u1", 5122: "<i2", 5123: "<u2", 5126: "<f4"}
        if acc.get("componentType") not in types or view.get("buffer") != 0:
            raise ValueError(f"Unsupported garment {kind} buffer or component type")
        dtype, width = np.dtype(types[acc["componentType"]]), 1 if kind == "SCALAR" else 3
        size = width * dtype.itemsize
        count, stride = acc.get("count"), view.get("byteStride", size)
        start, offset, length = view.get("byteOffset", 0), acc.get("byteOffset", 0), view.get("byteLength")
        if (any(type(x) is not int or x < 0 for x in (count, stride, start, offset, length))
                or not count or stride < size or start + length > len(blob)
                or offset + (count - 1) * stride + size > length):
            raise ValueError("Garment accessor exceeds its buffer view")
        return np.ndarray((count, width), dtype, blob, start + offset, (stride, dtype.itemsize))

    verts, pins, names, edges, count = [], [], [], set(), 0
    for name, mesh, world in garment_nodes(doc, mesh_filter):
        weld, start = {}, len(verts)
        for prim in mesh["primitives"]:
            if prim.get("mode", 4) != 4:
                raise ValueError(f"Expected garment triangles in {name}")
            points = read(prim["attributes"]["POSITION"], "VEC3")
            indices = read(prim["indices"], "SCALAR").ravel() if "indices" in prim else np.arange(len(points))
            if len(indices) % 3 or indices.max() >= len(points):
                raise ValueError(f"Invalid garment triangle indices in {name}")
            referenced, inverse = np.unique(indices, return_inverse=True)
            transformed = points[referenced] @ world[:3, :3].T + world[:3, 3]
            if not np.isfinite(transformed).all():
                raise ValueError(f"Nonfinite garment position in {name}")
            remap = []
            for p in transformed:
                key = tuple(np.rint(p * 1e4))
                if key not in weld:
                    weld[key] = len(verts)
                    verts.append(p.tolist())
                remap.append(weld[key])
            faces = np.asarray(remap)[inverse].reshape(-1, 3)
            count += len(faces)
            for a, b, c in faces.tolist():
                edges.update((min(u, v), max(u, v)) for u, v in ((a, b), (b, c), (c, a)) if u != v)
        heights = [p[1] for p in verts[start:]]
        top = max(heights)
        band = top - max(.02, .14 * (top - min(heights)))
        pins.extend(i for i, h in enumerate(heights, start) if h >= band)
        names.append(name)
    edges = sorted(edges)
    return verts, pins, edges, color_edges_greedy(edges), count, names


def pack_glb_garment_b64(glb_path: Path, mesh_filter: str = "") -> str:
    verts, pins, edges, _, count, names = extract_garment_from_glb(glb_path, mesh_filter)
    payload = {"n": names, "t": count, "v": np.rint(np.array(verts) * 1e4).astype(int).tolist(), "p": pins, "e": edges}
    return base64.b64encode(zlib.compress(json.dumps(payload, separators=(",", ":")).encode(), 9)).decode()


def unpack_garment_b64(encoded: str):
    doc = json.loads(zlib.decompress(base64.b64decode(encoded)))
    verts = (np.array(doc["v"]) / 1e4).tolist()
    edges = [tuple(edge) for edge in doc["e"]]
    names = doc["n"] if isinstance(doc["n"], list) else [doc["n"]]
    return verts, doc["p"], edges, color_edges_greedy(edges), doc["t"], names


def lengths(delta):
    return ((delta * delta).sum(axis=1) ** .5).clip(1e-8, None)


def solve_color(pos, batch, lambdas, alpha_tilde):
    mask, i, j, wi, wj, rest = batch
    delta = pos[i] - pos[j]
    dist = lengths(delta)
    grad = delta / dist[:, None]
    c_val = dist - rest
    d_lam = -(c_val + alpha_tilde * lambdas[mask]) / (wi + wj + alpha_tilde).clip(1e-12, None)
    lambdas[mask] += d_lam
    pos[i] += (wi * d_lam)[:, None] * grad
    pos[j] -= (wj * d_lam)[:, None] * grad


def body_capsules(verts, names):
    p = np.asarray(verts)
    top, bottom = p[:, 1].max(), p[:, 1].min()
    span = max(.25, top - bottom)
    cx, _, cz = p[p[:, 1] == top].mean(axis=0)
    pants = any(any(t in n.lower() for t in ("slacks", "trousers", "pants")) for n in names)
    if pants:
        for side in (-1, 1):
            hip, knee = [cx + side*.09, top, cz], [cx + side*.083, top - .41*span, cz + .014]
            ankle = [cx + side*.081, bottom, cz - .008]
            yield hip, knee, .046
            yield knee, ankle, .031
        return
    yield [cx, top - .08*span, cz], [cx, top - .38*span, cz], .088 if names else .126
    for side in (-1, 1):
        yield [cx + side*.084, top - .34*span, cz], [cx + side*.088, bottom - .06, cz + .01], .058 if names else .078


def capsule_offset(pos, a, ab):
    proj = (((pos - a) * ab).sum(axis=1) / (ab * ab).sum()).clip(0, 1)
    return pos - (a + proj[:, None] * ab)


def run_torch_nedo(rings, cols, steps, substeps, input_glb="", garment_b64="", mesh_filter="", compliance=1e-6):
    if min(steps, substeps) < 1 or not math.isfinite(compliance) or compliance < 0:
        raise ValueError("Expected positive step counts and finite nonnegative compliance")
    try:
        import torch as xp
    except ImportError:
        xp = np
    cuda = xp is not np and xp.cuda.is_available()
    device = "cuda" if cuda else "cpu"
    def tensor(data, dtype=xp.float32):
        return np.asarray(data, dtype) if xp is np else xp.as_tensor(data, device=device, dtype=dtype)

    if garment_b64:
        verts, pins, edges, batches, count, names = unpack_garment_b64(garment_b64)
    elif input_glb:
        verts, pins, edges, batches, count, names = extract_garment_from_glb(Path(input_glb), mesh_filter)
    else:
        verts, pins, edges, batches, count = build_skirt_grid(rings, cols, .14, .28, .42)
        names = []
    rest = tensor(verts)
    pos, velocity = rest, xp.zeros_like(rest)
    weights = xp.ones_like(rest[:, 0])
    weights[pins] = 0
    i, j = tensor([edge for batch in batches for edge in batch], xp.int64).T
    rest_lengths = lengths(rest[i] - rest[j])
    lambdas = xp.zeros_like(rest_lengths)
    colors, start = [], 0
    for batch in batches:
        mask = slice(start, start + len(batch))
        a, b = i[mask], j[mask]
        colors.append((mask, a, b, weights[a], weights[b], rest_lengths[mask]))
        start += len(batch)
    capsules = [(tensor(a), tensor(b) - tensor(a), r) for a, b, r in body_capsules(verts, names)]
    dt_sub = 1 / (60 * substeps)
    alpha_tilde = compliance / (dt_sub * dt_sub)
    peak = tensor(0.)
    max_count, max_depth, stretch = 0, 0., 0.
    start_time = time.perf_counter()
    for frame in range(steps):
        sway = tensor([.015 * math.sin(frame * .25), 0, 0])
        wind = .6 + .4 * math.sin(frame * .18)
        force = tensor([1.2 * wind, -9.81, .6 * wind])
        for _ in range(substeps):
            prev = pos
            pos = prev + velocity * dt_sub + force * (dt_sub ** 2) * weights[:, None]
            pos[pins] = rest[pins] + sway
            lambdas[:] = 0
            for _ in range(10):
                for color in colors:
                    solve_color(pos, color, lambdas, alpha_tilde)
                peak = xp.maximum(peak, abs(lambdas).max())
                for a, ab, radius in capsules:
                    delta = capsule_offset(pos, a + sway, ab)
                    dist = lengths(delta)
                    correction = xp.where(dist < radius, (radius + .002) / dist - 1, 0.)
                    pos += (correction * weights)[:, None] * delta
            velocity = .99 * (pos - prev) / dt_sub
        penetrations = 0
        for a, ab, radius in capsules:
            depth = radius - lengths(capsule_offset(pos, a + sway, ab))
            penetrations += int((depth > .0001).sum().item())
            max_depth = max(max_depth, depth.max().item())
        max_count = max(max_count, penetrations)
        error = abs(lengths(pos[i] - pos[j]) - rest_lengths)
        ratio = (error / rest_lengths).mean().item()
        stretch = max(stretch, ratio)
    elapsed = (time.perf_counter() - start_time) * 1000
    finite = bool(xp.isfinite(pos).all().item()) and math.isfinite(peak.item())
    return {
        "ok": finite and max_count == 0 and stretch <= .02, "finite": finite,
        "source_mode": "glb_garment" if names else "parametric_skirt",
        "garment_name": ",".join(names) or "procedural_pleated_skirt", "extracted_meshes": names,
        "device": device, "gpu_name": xp.cuda.get_device_name(0) if cuda else "cpu",
        "vram_gb": round(xp.cuda.get_device_properties(0).total_memory / 1024**3, 2) if cuda else 0.,
        "particles": len(verts), "particle_count": len(verts), "triangles": count, "color_batches": len(colors),
        "steps": steps, "substeps": substeps, "elapsed_ms": round(elapsed, 2), "ms_per_frame": round(elapsed / steps, 3),
        "penetrations": max_count, "max_penetration_m": max_depth, "xpbd_compliance": compliance,
        "max_abs_lambda": peak.item(), "max_frame_mean_stretch_pct": 100 * stretch,
        "mean_rest_edge_m": rest_lengths.mean().item(), "mean_stretch_err_m": error.mean().item(),
        "mean_stretch_err_ratio": ratio, "max_stretch_err_ratio_all_frames": stretch,
    }


def synthetic_two_mesh_glb(path: Path):
    v = struct.pack("<24f", -.1, .9, 0, -.05, .9, 0, -.1, .5, 0, -.05, .5, 0, .05, .9, 0, .1, .9, 0, .05, .5, 0, .1, .5, 0)
    b = v + struct.pack("<12H", 0, 2, 1, 1, 2, 3, 0, 2, 1, 1, 2, 3)
    b += b"\x00" * ((-len(b)) % 4)
    doc = {"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
           "nodes": [{"name": "T2A_Part_Bottom", "children": [1, 2]}, {"name": "slacksL", "mesh": 0}, {"name": "slacksR", "mesh": 1}],
           "meshes": [{"name": n, "primitives": [{"attributes": {"POSITION": i}, "indices": i + 2}]} for i, n in enumerate(("slacksL", "slacksR"))],
           "buffers": [{"byteLength": len(b)}],
           "bufferViews": [{"buffer": 0, "byteOffset": o, "byteLength": l} for o, l in ((0, 48), (48, 48), (96, 12), (108, 12))],
           "accessors": [{"bufferView": i, "componentType": 5126 if i < 2 else 5123, "count": 4 if i < 2 else 6,
                          "type": "VEC3" if i < 2 else "SCALAR"} for i in range(4)]}
    js = json.dumps(doc).encode()
    js += b" " * ((-len(js)) % 4)
    hdr = struct.pack("<III", 0x46546C67, 2, 28 + len(js) + len(b))
    path.write_bytes(hdr + struct.pack("<II", len(js), 0x4E4F534A) + js + struct.pack("<II", len(b), 0x004E4942) + b)


def self_test():
    import tempfile
    repo = Path(__file__).resolve().parents[1]
    root = next((p for p in (repo / "out/hillclimb/pass5", repo / "out/hillclimb/pass4") if (p / "anime_vanguard/canonical/asset.glb").exists()), None)
    results = {}
    with tempfile.TemporaryDirectory() as td:
        syn = Path(td) / "syn_slacks.glb"
        synthetic_two_mesh_glb(syn)
        sv, sp, se, sb, sc, sn = extract_garment_from_glb(syn)
        if len(sv) != 8 or sorted(sn) != ["slacksL", "slacksR"] or sc != 4:
            raise AssertionError(("synthetic", len(sv), sn, sc))
        results["synthetic_slacks"] = {"particle_count": len(sv), "extracted_meshes": sn}
    for key in (("anime_vanguard", "anime_swapped", "realistic_atelier") if root else ()):
        path = root / key / "canonical/asset.glb"
        verts, pins, edges, batches, count, names = extract_garment_from_glb(path)
        skirt = key == "anime_vanguard"
        if len(verts) != (1408 if skirt else 1680) or (not skirt and sorted(names) != ["slacksL", "slacksR"]):
            raise AssertionError((key, len(verts), names))
        if skirt and (len(names) != 1 or "skirt" not in names[0].lower()):
            raise AssertionError(names)
        if any(len({v for edge in batch for v in edge}) != 2 * len(batch) for batch in batches):
            raise AssertionError("Conflicting color batch")
        packed = unpack_garment_b64(pack_glb_garment_b64(path))
        if packed[1:] != (pins, edges, batches, count, names):
            raise AssertionError("Packed garment topology changed")
        results[key] = {"particle_count": len(verts), "extracted_meshes": names}
    trials = []
    for compliance in (1e-7, 1e-6, 1e-2):
        pos = np.array([[0., 0., 0.], [1.1, 0., 0.]])
        batch = (slice(None), [0], [1], np.zeros(1), np.ones(1), np.ones(1))
        lambdas = np.zeros(1)
        alpha = compliance / (1 / 480)**2
        for _ in range(10):
            solve_color(pos, batch, lambdas, alpha)
        stretch = float(pos[1, 0] - 1)
        if not math.isclose(stretch, .1 * alpha / (1 + alpha)) or not abs(lambdas[0]) > 0:
            raise AssertionError((stretch, lambdas))
        trials.append({"xpbd_compliance": compliance, "stretch": stretch, "max_abs_lambda": float(abs(lambdas[0]))})
    if not trials[0]["stretch"] < trials[1]["stretch"] < trials[2]["stretch"]:
        raise AssertionError(trials)
    print(json.dumps({"ok": True, "garments": results, "constraints": trials}, indent=2))


def main():
    embedded = ""
    parser = argparse.ArgumentParser(prog="colab_nedo_and_turnaround_sweep.py")
    parser.add_argument("--rings", type=int, default=48)
    parser.add_argument("--cols", type=int, default=128)
    parser.add_argument("--steps", type=int, default=60)
    parser.add_argument("--substeps", type=int, default=8)
    parser.add_argument("--input-glb", type=str, default="")
    parser.add_argument("--garment-b64", type=str)
    parser.add_argument("--pack-glb", type=str, default="")
    parser.add_argument("--emit-colab-runner", type=str, default="")
    parser.add_argument("--mesh-filter", "--garment-part", default="")
    parser.add_argument("--compliance", type=float, default=1e-6)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if args.emit_colab_runner and args.input_glb:
        b64 = pack_glb_garment_b64(Path(args.input_glb), args.mesh_filter)
        src = Path(__file__).read_text(encoding="utf-8")
        runner = src.replace(f'embedded = "{embedded}"', f'embedded = "{b64}"', 1)
        Path(args.emit_colab_runner).write_text(runner, encoding="utf-8")
        print(json.dumps({"runner": args.emit_colab_runner, "garment_b64_bytes": len(b64)}))
        return
    if args.pack_glb:
        print(pack_glb_garment_b64(Path(args.pack_glb), args.mesh_filter))
        return
    if args.garment_b64 is None:
        args.garment_b64 = "" if args.input_glb else embedded
    report = run_torch_nedo(args.rings, args.cols, args.steps, args.substeps, args.input_glb,
                            args.garment_b64, args.mesh_filter, args.compliance)
    print(json.dumps(report, indent=2))
    if not report["ok"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
