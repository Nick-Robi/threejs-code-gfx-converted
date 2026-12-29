import re
from collections import Counter, defaultdict

BLENDER_DUP_SUFFIX = re.compile(r"\.\d{3}$")


def base_material_name(name):
    return BLENDER_DUP_SUFFIX.sub("", name or "")


def _entry(doc, table, index):
    rows = doc.get(table)
    if isinstance(rows, list) and type(index) is int and 0 <= index < len(rows) and isinstance(rows[index], dict):
        return rows[index]
    return None


def match_materials(source_doc, candidate_doc):
    src, cand = source_doc.get("materials") or [], candidate_doc.get("materials") or []
    pairs, taken = {}, set()
    for normalize in (str, base_material_name):
        left, right = defaultdict(list), defaultdict(list)
        for idx, mat in enumerate(src):
            if idx not in pairs:
                left[normalize(mat.get("name", ""))].append(idx)
        for idx, mat in enumerate(cand):
            if idx not in taken:
                right[normalize(mat.get("name", ""))].append(idx)
        for name, indices in left.items():
            if len(indices) == len(right[name]) == 1:
                pairs[indices[0]] = right[name][0]
                taken.add(right[name][0])
    return [(i, pairs.get(i)) for i in range(len(src))]


def _assignments(doc):
    meshes = doc.get("meshes") or []
    names = [base_material_name(mesh.get("name")) for mesh in meshes]
    counts = Counter(names)
    result = {}
    for i, mesh in enumerate(meshes):
        key = names[i] if names[i] and counts[names[i]] == 1 else i
        rows = []
        for prim in mesh.get("primitives") or ():
            pos = (prim.get("attributes") or {}).get("POSITION")
            accessor = _entry(doc, "accessors", pos) or {}
            bounds = (tuple(accessor.get("min", [])), tuple(accessor.get("max", [])))
            identity = (prim.get("mode", 4), bounds if all(bounds) else (pos, prim.get("indices")))
            rows.append((identity, prim.get("material")))
        result[key] = rows
    return result


def _assignment_losses(source_doc, candidate_doc, pairs):
    src, cand = _assignments(source_doc), _assignments(candidate_doc)
    losses = []
    if src.keys() != cand.keys():
        missing, extra = src.keys() - cand.keys(), cand.keys() - src.keys()
        if len(missing) == len(extra) == 1:
            cand[missing.pop()] = cand.pop(extra.pop())
        elif extra:
            losses.append({"material": "meshes", "property": "#assignment", "source": list(src), "candidate": list(cand)})
    for key, rows in src.items():
        other = cand.get(key, [])
        expected = [pairs.get(idx) if idx is not None else None for _, idx in rows]
        actual = [idx for _, idx in other]
        invalid = any(idx is not None and _entry(doc, "materials", idx) is None
                      for doc, items in ((source_doc, rows), (candidate_doc, other)) for _, idx in items)
        ids = [identity for identity, _ in rows]
        by_id = dict(other)
        if len(by_id) == len(other) == len(set(ids)) == len(ids) and set(ids) == by_id.keys():
            actual = [by_id[identity] for identity in ids]
        elif len(set(expected)) > 1 and ids != [identity for identity, _ in other]:
            invalid = True
        if invalid or expected != actual:
            losses.append({"material": str(key), "property": "#assignment", "source": expected, "candidate": actual})
    return losses
