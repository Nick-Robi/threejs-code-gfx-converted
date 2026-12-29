import argparse, json, math, os, sys
from collections import Counter, defaultdict
import bmesh, bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

PROFILES = {
    "game": dict(zf="e", fl="e", inv="e", inc="e", nm="w", bd=None, dg="e", dup="w", ng="w", sc="e", uv="e", mt="e"),
    "character": dict(zf="e", fl="e", inv="e", inc="e", nm="w", bd=None, dg="e", dup="w", ng="w", sc="e", uv="e", mt="e"),
    "prop": dict(zf="e", fl="e", inv="e", inc="e", nm="w", bd=None, dg="e", dup="w", ng="w", sc="e", uv="e", mt="e"),
    "roblox": dict(zf="e", fl="e", inv="e", inc="e", nm="e", bd="e", dg="e", dup="w", ng="e", sc="e", uv="e", mt="e"),
    "print": dict(zf="e", fl="e", inv="e", inc="e", nm="e", bd="e", dg="e", dup="e", ng=None, sc="w", uv=None, mt=None),
}
HARD_CAP_CEILINGS = {
    "improper_texture_mapping": 2.9, "uv_stretch_or_overlap": 2.9, "inverted_or_broken_normals": 2.9,
    "z_fighting": 2.9, "floating_or_detached_parts": 2.9, "unverified_evidence": 2.9,
    "placeholder_or_stub_artifact": 2.9, "critical_contract_violation": 2.9, "non_manifold_or_open_holes": 3.9,
}
DATA_INPUTS = {"Roughness", "Metallic", "Normal", "Alpha", "Specular IOR Level", "Coat Roughness", "IOR"}
DATA_NODES = {"NORMAL_MAP", "BUMP", "DISPLACEMENT"}
TRI_LIMIT = {"roblox": 20000}


def _parse_audit_args(argv):
    ap = argparse.ArgumentParser(prog="asset_audit.py")
    for flg, kw in (
        ("--input", dict(default="")), ("--out", dict(default="")), ("--profile", dict(default="game", choices=tuple(PROFILES))),
        ("--eps", dict(type=float, default=0.001)), ("--tol", dict(type=float, default=0.002)),
        ("--max-tris", dict(type=int, default=300000)), ("--max-uv-overlap", dict(type=float, default=10.0)), ("--strict", dict(action="store_true")),
    ):
        ap.add_argument(flg, **kw)
    return ap.parse_args(argv[argv.index("--") + 1 :] if "--" in argv else [])


def _gltf_uses_quantization(abs_p, ext):
    if ext not in (".glb", ".gltf"):
        return False
    try:
        if ext == ".glb":
            with open(abs_p, "rb") as fh:
                hdr = fh.read(20)
                if len(hdr) < 20 or hdr[:4] != b"glTF":
                    return False
                jlen = int.from_bytes(hdr[12:16], "little")
                doc = json.loads(fh.read(jlen).decode("utf-8"))
        else:
            with open(abs_p, "r", encoding="utf-8") as fh:
                doc = json.load(fh)
    except (OSError, ValueError, UnicodeDecodeError):
        return False
    exts = set(doc.get("extensionsUsed") or ()) | set(doc.get("extensionsRequired") or ())
    return "KHR_mesh_quantization" in exts


def _apply_quantized_node_scales():
    for ob in list(bpy.context.scene.objects):
        if ob.type != "MESH":
            continue
        s = [float(x) for x in ob.scale]
        if min(s) > 0.0 and (max(s) - min(s)) <= 1e-4 and any(abs(x - 1.0) > 1e-4 for x in s):
            if ob.data and ob.data.users > 1:
                ob.data = ob.data.copy()
            with bpy.context.temp_override(object=ob, active_object=ob, selected_objects=[ob]):
                bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)


def _load_scene(filepath):
    if not filepath: return
    abs_p = os.path.abspath(filepath)
    if not os.path.isfile(abs_p): raise FileNotFoundError(f"Asset file not found: {abs_p}")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    ext = os.path.splitext(abs_p)[1].lower()
    if ext in (".glb", ".gltf"):
        bpy.ops.import_scene.gltf(filepath=abs_p, import_pack_images=True)
        # WHY(spec): glTF `KHR_mesh_quantization` emits uniform dequantization node scales that must be baked before scale audit.
        if _gltf_uses_quantization(abs_p, ext):
            _apply_quantized_node_scales()
    elif ext == ".fbx": bpy.ops.import_scene.fbx(filepath=abs_p)
    elif ext in (".usd", ".usda", ".usdc", ".usdz"): bpy.ops.wm.usd_import(filepath=abs_p)
    elif ext == ".obj": bpy.ops.wm.obj_import(filepath=abs_p)
    elif ext == ".blend": bpy.ops.wm.open_mainfile(filepath=abs_p)
    else: raise ValueError(f"Unsupported asset format: {ext}")


def _feeds(sock, depth=4):
    reached = set()
    for lk in sock.links:
        n = lk.to_node
        reached.add((n.type, lk.to_socket.name))
        if depth > 0 and n.type not in DATA_NODES and n.type != "BSDF_PRINCIPLED":
            for o in n.outputs:
                reached |= _feeds(o, depth - 1)
    return reached


def _audit_materials(ob):
    me, slots, issues = ob.data, ob.material_slots, []
    if not me.polygons:
        return issues
    mat_idx = [0] * len(me.polygons); me.polygons.foreach_get("material_index", mat_idx)
    used = set(mat_idx)
    bad = sorted(i for i in used if i >= len(slots) or slots[i].material is None)
    if bad or not slots: issues.append((True, f"{ob.name}: faces reference empty material slot(s) {bad or [0]}"))
    unused = [s.name or str(i) for i, s in enumerate(slots) if i not in used]
    if unused: issues.append((False, f"{ob.name}: unused material slot(s) {unused}"))
    for i in sorted(used):
        mat = slots[i].material if i < len(slots) else None
        for n in (mat.node_tree.nodes if mat and mat.node_tree else ()):
            if n.type != "TEX_IMAGE" or n.image is None: continue
            img = n.image
            if img.source == "FILE" and not img.packed_file and not os.path.exists(bpy.path.abspath(img.filepath)):
                issues.append((True, f"{mat.name}: missing texture file {img.filepath!r}"))
            reach = _feeds(n.outputs["Color"])
            data_use = sorted({s for t, s in reach if t == "BSDF_PRINCIPLED" and s in DATA_INPUTS} | {t.lower() for t, _ in reach if t in DATA_NODES})
            if data_use and not img.colorspace_settings.is_data:
                issues.append((True, f"{mat.name}: {img.name} feeds {data_use} but is sRGB (must be Non-Color)"))
            if img.colorspace_settings.is_data and ("BSDF_PRINCIPLED", "Base Color") in reach:
                issues.append((False, f"{mat.name}: {img.name} is Non-Color but drives Base Color"))
    return issues


def _mesh_islands(bm):
    parent = list(range(len(bm.verts)))
    def find(i):
        while parent[i] != i: parent[i] = parent[parent[i]]; i = parent[i]
        return i
    for e in bm.edges:
        a, b = find(e.verts[0].index), find(e.verts[1].index)
        if a != b: parent[a] = b
    roots = [find(i) for i in range(len(bm.verts))]
    remap = {r: idx for idx, r in enumerate(dict.fromkeys(roots))}
    return [remap[r] for r in roots]


def _uv_audit(bm):
    if not bm.loops.layers.uv:
        return {"uv_maps": 0}
    uv, oob, far_oob, total, zero_uv, grid = bm.loops.layers.uv.active, 0, 0, 0, 0, 128
    owner, ov_mask = np.full((grid, grid), -1, dtype=np.int64), np.zeros((grid, grid), dtype=bool)
    stride = max(1, len(bm.faces) // 30000)
    nonfinite = 0
    for index, f in enumerate(bm.faces):
        pts = [lp[uv].uv.copy() for lp in f.loops]
        total += len(pts)
        if any(not math.isfinite(p.x) or not math.isfinite(p.y) for p in pts):
            nonfinite += 1
            continue
        oob += sum(p.x < -1e-4 or p.y < -1e-4 or p.x > 1.0001 or p.y > 1.0001 for p in pts)
        far_oob += sum(p.x < -0.05 or p.y < -0.05 or p.x > 1.05 or p.y > 1.05 for p in pts)
        a2 = sum(pts[i].x * pts[(i + 1) % len(pts)].y - pts[(i + 1) % len(pts)].x * pts[i].y for i in range(len(pts)))
        if abs(a2) < 1e-12:
            zero_uv += int(f.calc_area() > 1e-10); continue
        if index % stride:
            continue
        xs, ys = [p.x for p in pts], [p.y for p in pts]
        x0, x1, y0, y1 = max(0, int(min(xs) * grid)), min(grid, int(max(xs) * grid) + 1), max(0, int(min(ys) * grid)), min(grid, int(max(ys) * grid) + 1)
        if x0 >= x1 or y0 >= y1: continue
        cx, cy = np.meshgrid((np.arange(x0, x1) + 0.5) / grid, (np.arange(y0, y1) + 0.5) / grid, indexing="ij")
        inside = np.zeros(cx.shape, dtype=bool)
        for i in range(1, len(pts) - 1):
            t = (pts[0], pts[i], pts[i + 1])
            d = [(t[(k + 1) % 3].x - t[k].x) * (cy - t[k].y) - (t[(k + 1) % 3].y - t[k].y) * (cx - t[k].x) for k in range(3)]
            # WHY(invariant): Strict interior inequality on `inside` prevents shared quad edges on 1/128 grid lines from counting as overlap.
            inside |= ((d[0] > 1e-12) & (d[1] > 1e-12) & (d[2] > 1e-12)) | ((d[0] < -1e-12) & (d[1] < -1e-12) & (d[2] < -1e-12))
        win, ov = owner[x0:x1, y0:y1], ov_mask[x0:x1, y0:y1]
        ov |= inside & (win >= 0) & (win != f.index); win[inside & (win < 0)] = f.index
    used = int((owner >= 0).sum())
    return {
        "uv_maps": len(bm.loops.layers.uv), "uv_oob_pct": 100.0 * oob / max(total, 1),
        "uv_far_oob_pct": 100.0 * far_oob / max(total, 1), "uv_zero_area_faces": zero_uv,
        "uv_nonfinite_faces": nonfinite, "uv_overlap_estimated": True, "uv_overlap_stride": stride,
        "uv_overlap_pct": 100.0 * int(ov_mask.sum()) / max(used, 1), "uv_coverage_pct": round(100.0 * used / float(grid * grid), 1),
    }


def _bvh_checks(obs, verts, tris, tri_meta, island_info, eps, tol):
    bvh, tri_sets = BVHTree.FromPolygons(verts, tris, epsilon=0.0), [set(t) for t in tris]
    for ti, (_, g, _) in enumerate(tri_meta): island_info[g]["tris"].append(ti)
    zf_pairs, contact_pairs = set(), set()
    for ti, t in enumerate(tris):
        a, b, c = (verts[i] for i in t); n = tri_meta[ti][2]
        if n.length < 0.5: continue
        cen = (a + b + c) / 3.0
        for pt in (cen, cen.lerp(a, 0.6), cen.lerp(b, 0.6), cen.lerp(c, 0.6)):
            for _, _, tj, _ in bvh.find_nearest_range(pt, eps):
                if tj is None or tj == ti or (tri_sets[ti] & tri_sets[tj]): continue
                n2, dot = tri_meta[tj][2], n.dot(tri_meta[tj][2])
                if abs(dot) < 0.999: continue
                a2, b2, c2 = (verts[i] for i in tris[tj]); q = pt - n2 * n2.dot(pt - a2)
                if all((v - u).cross(q - u).dot(n2) >= -1e-9 for u, v in ((a2, b2), (b2, c2), (c2, a2))):
                    (zf_pairs if dot > 0 else contact_pairs).add((min(ti, tj), max(ti, tj)))
    summarize = lambda pairs: [{"where": k, "tri_pairs": v} for k, v in Counter(
        f"{obs[tri_meta[i][0]].name}<->{obs[tri_meta[j][0]].name}" if tri_meta[i][0] != tri_meta[j][0] else obs[tri_meta[i][0]].name for i, j in pairs
    ).most_common(20)]
    floating, enclosed = [], []
    if len(island_info) > 1:
        tri_island, biggest = [m_[1] for m_ in tri_meta], max(island_info, key=lambda g: island_info[g]["size"])
        contacts = defaultdict(set)
        for g, info in island_info.items():
            vs = info["verts"]
            nearby = {tri_island[tj] for vi in vs[::max(1, len(vs) // 400)]
                      for _, _, tj, _ in bvh.find_nearest_range(verts[vi], tol) if tj is not None}
            if g != biggest and info["tris"]:
                part = BVHTree.FromPolygons(verts, [tris[t] for t in info["tris"]], epsilon=0.0)
                nearby.update(tri_island[j] for _, j in part.overlap(bvh))
            for other in nearby - {g}:
                contacts[g].add(other)
                contacts[other].add(g)
        supported, pending = {biggest}, [biggest]
        while pending:
            neighbors = contacts[pending.pop()] - supported
            supported.update(neighbors)
            pending.extend(neighbors)
        for g, info in island_info.items():
            if g in supported:
                continue
            vs = info["verts"]
            p, d, hits = info["center"].copy(), Vector((0.137, 0.271, 0.953)).normalized(), Counter()
            for _ in range(64):
                loc, _, tj, _ = bvh.ray_cast(p, d)
                if loc is None: break
                if tri_island[tj] in supported:
                    hits[tri_island[tj]] += 1
                p = loc + d * 1e-5
            (enclosed if any(n % 2 for n in hits.values()) else floating).append({"object": info["ob"], "island_verts": len(vs), "center": [round(c, 3) for c in info["center"]]})
    return summarize(zf_pairs), summarize(contact_pairs), floating, enclosed


def _is_gltf_helper_object(obj):
    cols = [c.name for c in obj.users_collection]
    if cols and all(n == "glTF_not_exported" for n in cols):
        return True
    return any(pb.custom_shape == obj for a in bpy.context.scene.objects if a.type == "ARMATURE" and a.pose for pb in a.pose.bones)


def run(input_path="", profile="game", eps=0.001, tol=0.002, max_tris=300000, max_uv_overlap=10.0):
    _load_scene(input_path)
    # WHY(compat): Blender glTF import creates a bone display Icosphere filtered by `_is_gltf_helper_object` on skinned GLBs.
    sev, obs = PROFILES[profile], [o for o in bpy.context.scene.objects if o.type == "MESH" and not _is_gltf_helper_object(o)]
    if not obs: raise ValueError("No mesh objects found to audit")
    errors, warnings, per, hard_caps, skipped = [], [], {}, set(), []
    def flag(key, msg, *caps):
        if sev.get(key) == "e": errors.append(msg); hard_caps.update(caps)
        elif sev.get(key) == "w": warnings.append(msg)
    verts, tris, tri_meta, island_info, gid_base, min_z, dg = [], [], [], {}, 0, math.inf, bpy.context.evaluated_depsgraph_get()
    for oi, ob in enumerate(obs):
        world_det = ob.matrix_world.determinant()
        bm = bmesh.new(); bm.from_object(ob, dg); bm.transform(ob.matrix_world)
        if world_det < 0.0: bmesh.ops.reverse_faces(bm, faces=bm.faces[:])
        bm.verts.ensure_lookup_table(); bm.faces.ensure_lookup_table()
        raw_verts, uv_metrics = len(bm.verts), _uv_audit(bm)
        # WHY(spec): glTF splits vertex buffers at UV and sharp seams so shell volume and islands require welded topology.
        bmesh.ops.remove_doubles(bm, verts=bm.verts[:], dist=1e-5)
        bm.verts.ensure_lookup_table(); bm.faces.ensure_lookup_table()
        bm.verts.index_update()
        dup_verts = raw_verts - len(bm.verts)
        isl = _mesh_islands(bm)
        n_isl, base_v = (max(isl) + 1 if isl else 0), len(verts)
        verts.extend(v.co.copy() for v in bm.verts)
        min_z = min(min_z, min((v.co.z for v in bm.verts), default=math.inf))
        ecount = Counter(len(e.link_faces) for e in bm.edges)
        directed = Counter((lp.vert.index, lp.link_loop_next.vert.index) for f in bm.faces for lp in f.loops)
        vol, closed, ref, groups = defaultdict(float), defaultdict(lambda: True), {}, defaultdict(list)
        for e in bm.edges:
            if len(e.link_faces) != 2: closed[isl[e.verts[0].index]] = False
        for i, v in enumerate(bm.verts): ref.setdefault(isl[i], v.co.copy()); groups[isl[i]].append(i)
        bm_t = bm.copy(); bmesh.ops.triangulate(bm_t, faces=bm_t.faces[:]); bm_t.verts.ensure_lookup_table()
        for f in bm_t.faces:
            g = isl[f.verts[0].index]; a, b, c = (v.co - ref[g] for v in f.verts)
            vol[g] += a.dot(b.cross(c)) / 6.0; tris.append(tuple(base_v + v.index for v in f.verts)); tri_meta.append((oi, gid_base + g, f.normal.copy()))
        bm_t.free()
        for g, idxs in groups.items():
            pts = [bm.verts[i].co for i in idxs]
            lo, hi = Vector((min(p.x for p in pts), min(p.y for p in pts), min(p.z for p in pts))), Vector((max(p.x for p in pts), max(p.y for p in pts), max(p.z for p in pts)))
            island_info[gid_base + g] = {"ob": ob.name, "verts": [base_v + i for i in idxs], "center": (lo + hi) * 0.5, "size": (hi - lo).length, "tris": []}
        gid_base += n_isl
        m = {
            "verts": raw_verts, "faces": len(bm.faces), "tris": sum(len(f.verts) - 2 for f in bm.faces), "ngons": sum(len(f.verts) > 4 for f in bm.faces),
            "boundary_edges": ecount.get(1, 0), "nonmanifold_edges": sum(c for k, c in ecount.items() if k > 2), "wire_edges": ecount.get(0, 0),
            "loose_verts": sum(not v.link_edges for v in bm.verts), "degenerate_faces": sum(f.calc_area() < 1e-10 for f in bm.faces),
            "zero_length_edges": sum(e.calc_length() < 1e-7 for e in bm.edges), "inconsistent_normals_edges": sum(c > 1 for c in directed.values()),
            "duplicate_verts": dup_verts, "islands": n_isl, "inside_out_islands": sum(closed[g] and vol[g] < -1e-9 for g in range(n_isl)),
            "scale": [round(float(x), 4) for x in ob.scale], "world_determinant": round(float(world_det), 5), "materials": len(ob.material_slots), **uv_metrics,
        }
        bm.free()
        if any(abs(x - 1.0) > 1e-4 for x in ob.scale): flag("sc", f"{ob.name}: unapplied scale {m['scale']}")
        if world_det < 0.0: errors.append(f"{ob.name}: negative world transform determinant ({world_det:.4f}) flips normals"); hard_caps.add("inverted_or_broken_normals")
        for is_err, msg in _audit_materials(ob): flag("mt", msg, "improper_texture_mapping") if is_err else warnings.append(msg)
        if not m["faces"]: errors.append(f"{ob.name}: mesh has no faces"); hard_caps.add("placeholder_or_stub_artifact")
        for cond, key, msg, caps in (
            (m["inside_out_islands"], "inv", f"{ob.name}: {m['inside_out_islands']} inside-out islands", ("inverted_or_broken_normals",)),
            (m["inconsistent_normals_edges"], "inc", f"{ob.name}: {m['inconsistent_normals_edges']} inconsistent edges", ("inverted_or_broken_normals",)),
            (m["nonmanifold_edges"] or m["wire_edges"], "nm", f"{ob.name}: non-manifold={m['nonmanifold_edges']} wire={m['wire_edges']}", ("non_manifold_or_open_holes",)),
            (m["boundary_edges"], "bd", f"{ob.name}: {m['boundary_edges']} boundary edges", ("non_manifold_or_open_holes",)),
            (m["degenerate_faces"] or m["zero_length_edges"], "dg", f"{ob.name}: degenerate={m['degenerate_faces']} zero-len={m['zero_length_edges']}", ()),
            (m["duplicate_verts"], "dup", f"{ob.name}: {m['duplicate_verts']} duplicate vertices at weld tolerance", ()),
            (m["ngons"], "ng", f"{ob.name}: {m['ngons']} n-gons", ()),
        ):
            if cond: flag(key, msg, *caps)
        uv_caps = ("improper_texture_mapping", "uv_stretch_or_overlap")
        if m["uv_maps"] == 0: flag("uv", f"{ob.name}: no UV map", *uv_caps)
        else:
            if m["uv_nonfinite_faces"]: flag("uv", f"{ob.name}: nonfinite UVs", *uv_caps)
            if m["uv_zero_area_faces"]: flag("uv", f"{ob.name}: {m['uv_zero_area_faces']} zero-area UV faces", *uv_caps)
            if (profile == "roblox" and m["uv_oob_pct"] > 0.0) or (profile != "roblox" and m["uv_far_oob_pct"] > 1.0): flag("uv", f"{ob.name}: UVs outside [0,1]", *uv_caps)
            if m["uv_overlap_pct"] > max_uv_overlap: flag("uv", f"{ob.name}: UV overlap {m['uv_overlap_pct']}% > {max_uv_overlap}%", *uv_caps)
        if profile in TRI_LIMIT and m["tris"] > TRI_LIMIT[profile]: errors.append(f"{ob.name}: {m['tris']} tris > {TRI_LIMIT[profile]}"); hard_caps.add("critical_contract_violation")
        per[ob.name] = m
    zf, contact, floating, enclosed = [], [], [], []
    if len(tris) > max_tris:
        skipped.extend(["zfighting", "floating"]); hard_caps.add("unverified_evidence"); warnings.append(f"Skipped BVH: {len(tris)} > {max_tris}")
    else:
        zf, contact, floating, enclosed = _bvh_checks(obs, verts, tris, tri_meta, island_info, eps, tol)
        for z in zf: flag("zf", f"z-fighting: {z['where']} ({z['tri_pairs']} pairs)", "z_fighting")
        for f_rec in floating: flag("fl", f"floating island in {f_rec['object']} ({f_rec['island_verts']} verts)", "floating_or_detached_parts")
        warnings.extend(f"back-to-back: {c['where']} ({c['tri_pairs']} pairs)" for c in contact)
    flags, full_qa = sorted(hard_caps), len(skipped) == 0
    return {
        "ok": True, "pass": (not errors) and (not flags) and full_qa, "full_qa_verified": full_qa,
        "skipped_checks": skipped, "hard_cap_defects": flags,
        "max_market_score_cap": 10.0 if not flags else round(min(HARD_CAP_CEILINGS.get(f, 2.9) for f in flags), 1),
        "errors": errors, "warnings": warnings, "ground_z": None if min_z == math.inf else round(min_z, 4),
        "zfighting": zf, "floating": floating, "back_to_back": contact, "enclosed": enclosed,
        "summary": {"mesh_count": len(obs), "total_tris": sum(x["tris"] for x in per.values()), "total_faces": sum(x["faces"] for x in per.values()), "total_materials": len({s.material.name for o in obs for s in o.material_slots if s.material}), "profile": profile},
        "objects": per,
    }


def main():
    args = _parse_audit_args(sys.argv)
    report = run(args.input, args.profile, args.eps, args.tol, args.max_tris, args.max_uv_overlap)
    if args.out:
        out_abs = os.path.abspath(args.out); os.makedirs(os.path.dirname(out_abs), exist_ok=True)
        with open(out_abs, "w", encoding="utf-8") as fh: json.dump(report, fh, indent=2)
    print("@@JSON@@" + json.dumps(report))
    if args.strict and not report["pass"]: raise SystemExit(1)


if __name__ == "__main__":
    main()
