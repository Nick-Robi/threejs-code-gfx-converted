#!/usr/bin/env python3
import argparse
import json
import math
import time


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
    edges = []
    bend_pairs = []
    for r in range(rings):
        for c in range(cols):
            i = r * cols + c
            j = r * cols + ((c + 1) % cols)
            edges.append((i, j))
            if r + 1 < rings:
                k = (r + 1) * cols + c
                edges.append((i, k))
                edges.append((i, (r + 1) * cols + ((c + 1) % cols)))
            if r + 2 < rings:
                bend_pairs.append((i, (r + 2) * cols + c))
            bend_pairs.append((i, r * cols + ((c + 2) % cols)))
    return verts, pins, edges, bend_pairs


def run_torch_nedo(rings: int, cols: int, steps: int, substeps: int):
    import torch

    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    gpu_name = torch.cuda.get_device_name(0) if device.type == "cuda" else "cpu"
    vram_gb = (
        round(torch.cuda.get_device_properties(0).total_memory / (1024 ** 3), 2)
        if device.type == "cuda"
        else 0.0
    )

    verts, pins, edges, bend_pairs = build_skirt_grid(rings, cols, 0.14, 0.28, 0.42)
    x0 = torch.tensor(verts, dtype=torch.float32, device=device)
    x = x0.clone()
    v = torch.zeros_like(x)
    pin_mask = torch.zeros(x.shape[0], dtype=torch.bool, device=device)
    pin_mask[pins] = True

    e_idx = torch.tensor(edges, dtype=torch.long, device=device)
    e_rest = torch.linalg.norm(x0[e_idx[:, 0]] - x0[e_idx[:, 1]], dim=1).clamp_min(1e-5)
    b_idx = torch.tensor(bend_pairs, dtype=torch.long, device=device)
    b_rest = torch.linalg.norm(x0[b_idx[:, 0]] - x0[b_idx[:, 1]], dim=1).clamp_min(1e-5)

    # WHY(spec): Capsule colliders mirror T2A_Part_Body pelvis and thigh envelopes for zero-clipping cloth checks.
    capsules = [
        (torch.tensor([0.0, 0.94, 0.0], device=device), torch.tensor([0.0, 0.80, 0.0], device=device), 0.132),
        (torch.tensor([-0.088, 0.82, 0.0], device=device), torch.tensor([-0.095, 0.48, 0.01], device=device), 0.082),
        (torch.tensor([0.088, 0.82, 0.0], device=device), torch.tensor([0.095, 0.48, 0.01], device=device), 0.082),
    ]

    dt = 1.0 / 60.0
    gravity = torch.tensor([0.0, -9.81, 0.0], device=device)
    wind = torch.tensor([1.8, 0.0, 0.9], device=device)
    t0 = time.perf_counter()

    with torch.no_grad():
        for step in range(steps):
            sway = 0.015 * math.sin(step * 0.25)
            x_tilde = x + dt * v + (dt * dt) * (gravity + wind * (0.6 + 0.4 * math.sin(step * 0.18)))
            x_cur = x_tilde.clone()
            x_cur[pin_mask] = x0[pin_mask] + torch.tensor([sway, 0.0, 0.0], device=device)

            # WHY(perf): Iterative incremental-potential descent with interleaved penetration truncation matches NeDO.
            for _ in range(substeps):
                diff = x_cur[e_idx[:, 0]] - x_cur[e_idx[:, 1]]
                dist = torch.linalg.norm(diff, dim=1, keepdim=True).clamp_min(1e-6)
                corr = 0.35 * (dist - e_rest.unsqueeze(1)) * (diff / dist)
                grad = torch.zeros_like(x_cur)
                grad.index_add_(0, e_idx[:, 0], -corr)
                grad.index_add_(0, e_idx[:, 1], corr)

                bdiff = x_cur[b_idx[:, 0]] - x_cur[b_idx[:, 1]]
                bdist = torch.linalg.norm(bdiff, dim=1, keepdim=True).clamp_min(1e-6)
                bcorr = 0.08 * (bdist - b_rest.unsqueeze(1)) * (bdiff / bdist)
                grad.index_add_(0, b_idx[:, 0], -bcorr)
                grad.index_add_(0, b_idx[:, 1], bcorr)

                x_cur = x_cur + 0.25 * grad
                x_cur[pin_mask] = x0[pin_mask] + torch.tensor([sway, 0.0, 0.0], device=device)

                for a, b, rad in capsules:
                    ab = b - a
                    ab_len2 = torch.dot(ab, ab).clamp_min(1e-6)
                    proj = torch.clamp(((x_cur - a) * ab).sum(dim=1, keepdim=True) / ab_len2, 0.0, 1.0)
                    closest = a + proj * ab
                    delta = x_cur - closest
                    d = torch.linalg.norm(delta, dim=1, keepdim=True).clamp_min(1e-6)
                    hit = d < rad
                    push = torch.where(hit, closest + (delta / d) * (rad + 0.002), x_cur)
                    x_cur = torch.where(pin_mask.unsqueeze(1), x_cur, push)

            v = 0.96 * (x_cur - x) / dt
            x = x_cur

        penetrations = 0
        for a, b, rad in capsules:
            ab = b - a
            ab_len2 = torch.dot(ab, ab).clamp_min(1e-6)
            proj = torch.clamp(((x - a) * ab).sum(dim=1, keepdim=True) / ab_len2, 0.0, 1.0)
            d = torch.linalg.norm(x - (a + proj * ab), dim=1)
            penetrations += int((d < rad - 1e-4).sum().item())

        stretch_err = (torch.linalg.norm(x[e_idx[:, 0]] - x[e_idx[:, 1]], dim=1) - e_rest).abs().mean().item()
        finite_ok = bool(torch.isfinite(x).all().item())

    elapsed_ms = (time.perf_counter() - t0) * 1000.0
    return {
        "ok": finite_ok and penetrations == 0,
        "device": str(device),
        "gpu_name": gpu_name,
        "vram_gb": vram_gb,
        "particles": int(x.shape[0]),
        "triangles": int((rings - 1) * cols * 2),
        "steps": steps,
        "substeps": substeps,
        "elapsed_ms": round(elapsed_ms, 2),
        "ms_per_frame": round(elapsed_ms / max(1, steps), 3),
        "penetrations": penetrations,
        "mean_stretch_err_m": round(stretch_err, 6),
        "finite": finite_ok,
    }


def main():
    parser = argparse.ArgumentParser(prog="colab_nedo_and_turnaround_sweep.py")
    parser.add_argument("--rings", type=int, default=48)
    parser.add_argument("--cols", type=int, default=128)
    parser.add_argument("--steps", type=int, default=60)
    parser.add_argument("--substeps", type=int, default=8)
    args = parser.parse_args()
    report = run_torch_nedo(args.rings, args.cols, args.steps, args.substeps)
    print(json.dumps(report, indent=2))
    if not report["ok"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
