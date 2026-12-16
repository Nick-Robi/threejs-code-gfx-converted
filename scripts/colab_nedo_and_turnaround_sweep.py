#!/usr/bin/env python3
import argparse
import base64
import json
import math
import struct
import time
import zlib
from pathlib import Path


def build_skirt_grid(rings: int, cols: int, waist_r: float, hem_r: float, length: float):
    verts = []
    pins = []
    for r in range(rings):
        t = r / max(1, rings - 1)
        rad = waist_r + (hem_r - waist_r) * (t ** 1.15)
        y = 0.96 - t * length
        for c in range(cols):
            ang = 2.0 * math.pi * c / cols
            pleat = 0.012 * t * math.sin(ang * 12.0)
            verts.append([(rad + pleat) * math.cos(ang), y, (rad + pleat) * math.sin(ang)])
            if r == 0:
                pins.append(r * cols + c)
    tris = []
    color_batches = [[] for _ in range(6)]
    for r in range(rings):
        for c in range(cols):
            i = r * cols + c
            j = r * cols + ((c + 1) % cols)
            color_batches[c % 2].append((i, j))
            if r + 1 < rings:
                k = (r + 1) * cols + c
                m = (r + 1) * cols + ((c + 1) % cols)
                color_batches[2 + (r % 2)].append((i, k))
                color_batches[4 + (r % 2)].append((i, m))
                tris.append((i, k, j))
                tris.append((j, k, m))
    edges = [e for batch in color_batches for e in batch]
    batches = [b for b in color_batches if b]
    return verts, pins, edges, batches, len(tris)


def color_edges_greedy(edges):
    batches = []
    used_sets = []
    for u, v in edges:
        placed = False
        for batch, used in zip(batches, used_sets):
            if u not in used and v not in used:
                batch.append((u, v))
                used.add(u)
                used.add(v)
                placed = True
                break
        if not placed:
            batches.append([(u, v)])
            used_sets.append({u, v})
    return batches


def extract_garment_from_glb(glb_path: Path, mesh_filter: str):
    data = glb_path.read_bytes()
    magic, version, _ = struct.unpack_from("<4sII", data, 0)
    if magic != b"glTF" or version != 2:
        raise ValueError(f"Not a valid GLB v2 file: {glb_path}")
    json_len, json_type = struct.unpack_from("<II", data, 12)
    if json_type != 0x4E4F534A:
        raise ValueError("Missing GLB JSON chunk")
    doc = json.loads(data[20 : 20 + json_len].decode("utf-8"))
    bin_off = 20 + json_len
    bin_len, bin_type = struct.unpack_from("<II", data, bin_off)
    if bin_type != 0x004E4942:
        raise ValueError("Missing GLB BIN chunk")
    blob = data[bin_off + 8 : bin_off + 8 + bin_len]

    def read_accessor(idx: int):
        acc = doc["accessors"][idx]
        bv = doc["bufferViews"][acc["bufferView"]]
        offset = bv.get("byteOffset", 0) + acc.get("byteOffset", 0)
        count = acc["count"]
        comp = acc["componentType"]
        kind = acc["type"]
        n = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[kind]
        fmt = {5126: "f", 5123: "H", 5125: "I"}[comp]
        stride = bv.get("byteStride") or struct.calcsize("<" + fmt * n)
        out = []
        for i in range(count):
            vals = struct.unpack_from("<" + fmt * n, blob, offset + i * stride)
            out.append(vals[0] if n == 1 else list(vals))
        return out

    tokens = [t.strip().lower() for t in mesh_filter.split(",") if t.strip()]
    chosen = None
    for mesh in doc.get("meshes", []):
        name = str(mesh.get("name", "")).lower()
        if any(tok in name for tok in tokens):
            chosen = mesh
            break
    if chosen is None:
        raise ValueError(f"No mesh matching '{mesh_filter}' in {glb_path}")

    prim = chosen["primitives"][0]
    raw_verts = read_accessor(prim["attributes"]["POSITION"])
    raw_idx = read_accessor(prim["indices"])
    weld_map = {}
    verts = []
    remap = []
    for p in raw_verts:
        key = (round(p[0] * 1e4), round(p[1] * 1e4), round(p[2] * 1e4))
        if key not in weld_map:
            weld_map[key] = len(verts)
            verts.append(p)
        remap.append(weld_map[key])

    edge_set = set()
    tri_count = len(raw_idx) // 3
    for t in range(0, len(raw_idx) - 2, 3):
        a, b, c = remap[raw_idx[t]], remap[raw_idx[t + 1]], remap[raw_idx[t + 2]]
        for u, v in ((a, b), (b, c), (c, a)):
            if u != v:
                edge_set.add((min(u, v), max(u, v)))
    ys = [p[1] for p in verts]
    y_max, y_min = max(ys), min(ys)
    pin_band = y_max - max(0.02, 0.14 * (y_max - y_min))
    pins = [i for i, p in enumerate(verts) if p[1] >= pin_band]
    edges = sorted(edge_set)
    batches = color_edges_greedy(edges)
    return verts, pins, edges, batches, tri_count, chosen.get("name", "garment")


def pack_glb_garment_b64(glb_path: Path, mesh_filter: str) -> str:
    verts, pins, edges, _, tri_count, name = extract_garment_from_glb(glb_path, mesh_filter)
    payload = {
        "n": name,
        "t": tri_count,
        "v": [[round(c * 10000) for c in p] for p in verts],
        "p": pins,
        "e": edges,
    }
    raw = zlib.compress(json.dumps(payload, separators=(",", ":")).encode("utf-8"), level=9)
    return base64.b64encode(raw).decode("ascii")


def unpack_garment_b64(encoded: str):
    doc = json.loads(zlib.decompress(base64.b64decode(encoded)).decode("utf-8"))
    verts = [[c / 10000.0 for c in p] for p in doc["v"]]
    edges = [(int(u), int(w)) for u, w in doc["e"]]
    return verts, [int(i) for i in doc["p"]], edges, color_edges_greedy(edges), int(doc["t"]), str(doc["n"])


def run_torch_nedo(
    rings: int,
    cols: int,
    steps: int,
    substeps: int,
    input_glb: str = "",
    garment_b64: str = "",
    mesh_filter: str = "skirt,bottom,slacks,cape",
):
    import torch

    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    gpu_name = torch.cuda.get_device_name(0) if device.type == "cuda" else "cpu"
    vram_gb = (
        round(torch.cuda.get_device_properties(0).total_memory / (1024 ** 3), 2)
        if device.type == "cuda"
        else 0.0
    )

    source_mode = "parametric_skirt"
    garment_name = "procedural_pleated_skirt"
    if garment_b64:
        verts, pins, edges, batches, tri_count, garment_name = unpack_garment_b64(garment_b64)
        source_mode = "glb_garment"
    elif input_glb:
        verts, pins, edges, batches, tri_count, garment_name = extract_garment_from_glb(
            Path(input_glb), mesh_filter
        )
        source_mode = "glb_garment"
    else:
        verts, pins, edges, batches, tri_count = build_skirt_grid(rings, cols, 0.14, 0.28, 0.42)

    x0 = torch.tensor(verts, dtype=torch.float32, device=device)
    x = x0.clone()
    v = torch.zeros_like(x)
    pin_mask = torch.zeros(x.shape[0], dtype=torch.bool, device=device)
    pin_mask[pins] = True
    inv_mass = (~pin_mask).float().unsqueeze(1)

    e_idx = torch.tensor(edges, dtype=torch.long, device=device)
    e_rest = torch.linalg.norm(x0[e_idx[:, 0]] - x0[e_idx[:, 1]], dim=1).clamp_min(1e-5)

    gpu_batches = []
    for batch in batches:
        ba = torch.tensor([u for u, _ in batch], dtype=torch.long, device=device)
        bb = torch.tensor([w for _, w in batch], dtype=torch.long, device=device)
        br = torch.linalg.norm(x0[ba] - x0[bb], dim=1, keepdim=True).clamp_min(1e-5)
        wa = inv_mass[ba]
        wb = inv_mass[bb]
        wsum = (wa + wb).clamp_min(1e-6)
        gpu_batches.append((ba, bb, br, wa / wsum, wb / wsum))

    y_hi = float(x0[:, 1].max().item())
    y_lo = float(x0[:, 1].min().item())
    span = max(0.25, y_hi - y_lo)
    pelvis_r = 0.088 if source_mode == "glb_garment" else 0.126
    thigh_r = 0.058 if source_mode == "glb_garment" else 0.078
    capsules = [
        (torch.tensor([0.0, y_hi - 0.08 * span, 0.0], device=device), torch.tensor([0.0, y_hi - 0.38 * span, 0.0], device=device), pelvis_r),
        (torch.tensor([-0.084, y_hi - 0.34 * span, 0.0], device=device), torch.tensor([-0.088, y_lo - 0.06, 0.01], device=device), thigh_r),
        (torch.tensor([0.084, y_hi - 0.34 * span, 0.0], device=device), torch.tensor([0.088, y_lo - 0.06, 0.01], device=device), thigh_r),
    ]

    dt = 1.0 / 60.0
    sub_dt = dt / max(1, substeps)
    gravity = torch.tensor([0.0, -9.81, 0.0], device=device)
    wind = torch.tensor([1.2, 0.0, 0.6], device=device)
    max_penetrations_all_frames = 0
    max_penetration_m_all_frames = 0.0
    max_stretch_ratio_all_frames = 0.0
    t0 = time.perf_counter()

    with torch.no_grad():
        sway_vec = torch.zeros(3, device=device)
        for step in range(steps):
            sway_vec = torch.tensor([0.015 * math.sin(step * 0.25), 0.0, 0.0], device=device)
            wind_step = wind * (0.6 + 0.4 * math.sin(step * 0.18))
            for _ in range(substeps):
                x_prev = x
                x_cur = x + sub_dt * v + (sub_dt * sub_dt) * (gravity + wind_step) * inv_mass
                x_cur[pin_mask] = x0[pin_mask] + sway_vec

                for _ in range(10):
                    for ba, bb, br, fa, fb in gpu_batches:
                        diff = x_cur[ba] - x_cur[bb]
                        dist = torch.linalg.norm(diff, dim=1, keepdim=True).clamp_min(1e-6)
                        corr = (dist - br) * (diff / dist)
                        x_cur[ba] = x_cur[ba] - fa * corr
                        x_cur[bb] = x_cur[bb] + fb * corr

                    for a0, b0, rad in capsules:
                        a, b = a0 + sway_vec, b0 + sway_vec
                        ab = b - a
                        ab_len2 = torch.dot(ab, ab).clamp_min(1e-6)
                        proj = torch.clamp(((x_cur - a) * ab).sum(dim=1, keepdim=True) / ab_len2, 0.0, 1.0)
                        closest = a + proj * ab
                        delta_c = x_cur - closest
                        d = torch.linalg.norm(delta_c, dim=1, keepdim=True).clamp_min(1e-6)
                        hit = d < rad
                        push = torch.where(hit, closest + (delta_c / d) * (rad + 0.002), x_cur)
                        x_cur = torch.where(pin_mask.unsqueeze(1), x_cur, push)

                v = 0.99 * (x_cur - x_prev) / sub_dt
                x = x_cur

            frame_pens = 0
            frame_max_pen = 0.0
            for a0, b0, rad in capsules:
                a, b = a0 + sway_vec, b0 + sway_vec
                ab = b - a
                ab_len2 = torch.dot(ab, ab).clamp_min(1e-6)
                proj = torch.clamp(((x - a) * ab).sum(dim=1, keepdim=True) / ab_len2, 0.0, 1.0)
                d = torch.linalg.norm(x - (a + proj * ab), dim=1)
                pen = (rad - d).clamp_min(0.0)
                frame_pens += int((pen > 1e-4).sum().item())
                frame_max_pen = max(frame_max_pen, float(pen.max().item()))
            max_penetrations_all_frames = max(max_penetrations_all_frames, frame_pens)
            max_penetration_m_all_frames = max(max_penetration_m_all_frames, frame_max_pen)

            frame_ratio = (
                (torch.linalg.norm(x[e_idx[:, 0]] - x[e_idx[:, 1]], dim=1) - e_rest).abs() / e_rest
            ).mean().item()
            max_stretch_ratio_all_frames = max(max_stretch_ratio_all_frames, float(frame_ratio))

        mean_rest_edge = float(e_rest.mean().item())
        final_stretch_err = float(
            (torch.linalg.norm(x[e_idx[:, 0]] - x[e_idx[:, 1]], dim=1) - e_rest).abs().mean().item()
        )
        final_stretch_ratio = float(
            ((torch.linalg.norm(x[e_idx[:, 0]] - x[e_idx[:, 1]], dim=1) - e_rest).abs() / e_rest)
            .mean()
            .item()
        )
        finite_ok = bool(torch.isfinite(x).all().item())

    elapsed_ms = (time.perf_counter() - t0) * 1000.0
    return {
        "ok": finite_ok and max_penetrations_all_frames == 0 and max_stretch_ratio_all_frames <= 0.02,
        "source_mode": source_mode,
        "garment_name": garment_name,
        "device": str(device),
        "gpu_name": gpu_name,
        "vram_gb": vram_gb,
        "particles": int(x.shape[0]),
        "triangles": int(tri_count),
        "color_batches": len(gpu_batches),
        "steps": steps,
        "substeps": substeps,
        "elapsed_ms": round(elapsed_ms, 2),
        "ms_per_frame": round(elapsed_ms / max(1, steps), 3),
        "penetrations": max_penetrations_all_frames,
        "max_penetration_m": round(max_penetration_m_all_frames, 6),
        "mean_rest_edge_m": round(mean_rest_edge, 6),
        "mean_stretch_err_m": round(final_stretch_err, 6),
        "mean_stretch_err_ratio": round(final_stretch_ratio, 6),
        "max_stretch_err_ratio_all_frames": round(max_stretch_ratio_all_frames, 6),
        "finite": finite_ok,
    }


def main():
    parser = argparse.ArgumentParser(prog="colab_nedo_and_turnaround_sweep.py")
    parser.add_argument("--rings", type=int, default=48)
    parser.add_argument("--cols", type=int, default=128)
    parser.add_argument("--steps", type=int, default=60)
    parser.add_argument("--substeps", type=int, default=8)
    parser.add_argument("--input-glb", type=str, default="")
    parser.add_argument("--garment-b64", type=str, default="")
    parser.add_argument("--pack-glb", type=str, default="")
    parser.add_argument("--emit-colab-runner", type=str, default="")
    parser.add_argument("--mesh-filter", type=str, default="skirt,bottom,slacks,cape")
    args = parser.parse_args()
    if args.emit_colab_runner and args.input_glb:
        b64 = pack_glb_garment_b64(Path(args.input_glb), args.mesh_filter)
        src = Path(__file__).read_text(encoding="utf-8")
        runner = src.replace(
            'parser.add_argument("--garment-b64", type=str, default="")',
            f'parser.add_argument("--garment-b64", type=str, default="{b64}")',
        )
        Path(args.emit_colab_runner).write_text(runner, encoding="utf-8")
        print(json.dumps({"runner": args.emit_colab_runner, "garment_b64_bytes": len(b64)}))
        return
    if args.pack_glb:
        print(pack_glb_garment_b64(Path(args.pack_glb), args.mesh_filter))
        return
    report = run_torch_nedo(
        args.rings,
        args.cols,
        args.steps,
        args.substeps,
        input_glb=args.input_glb,
        garment_b64=args.garment_b64,
        mesh_filter=args.mesh_filter,
    )
    print(json.dumps(report, indent=2))
    if not report["ok"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
