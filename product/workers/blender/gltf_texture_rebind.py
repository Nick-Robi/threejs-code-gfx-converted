import copy
import json
import struct

GLB_MAGIC = 0x46546C67
JPEG_SOF_MARKERS = frozenset(range(0xC0, 0xD0)) - {0xC4, 0xC8, 0xCC}


def read_glb(path):
    with open(path, "rb") as fh:
        raw = fh.read()
    if len(raw) < 20 or struct.unpack_from("<I", raw, 0)[0] != GLB_MAGIC or raw[16:20] != b"JSON":
        raise ValueError(f"Not a GLB container: {path}")
    jlen = struct.unpack_from("<I", raw, 12)[0]
    doc, pos, blob = json.loads(raw[20 : 20 + jlen].decode("utf-8")), 20 + jlen, b""
    if pos + 8 <= len(raw) and raw[pos + 4 : pos + 8] == b"BIN\x00":
        blob = raw[pos + 8 : pos + 8 + struct.unpack_from("<I", raw, pos)[0]]
    return doc, bytearray(blob)


def write_glb(path, doc, blob):
    blob = bytes(blob) + b"\x00" * ((4 - (len(blob) % 4)) % 4)
    if blob and doc.get("buffers"):
        doc["buffers"][0]["byteLength"] = len(blob)
    body = json.dumps(doc, separators=(",", ":")).encode("utf-8")
    body += b" " * ((4 - (len(body) % 4)) % 4)
    chunks = struct.pack("<I4s", len(body), b"JSON") + body
    if blob:
        chunks += struct.pack("<I4s", len(blob), b"BIN\x00") + blob
    with open(path, "wb") as fh:
        fh.write(struct.pack("<III", GLB_MAGIC, 2, 12 + len(chunks)) + chunks)


def image_size(data):
    if data[:8] == b"\x89PNG\r\n\x1a\n":
        return struct.unpack_from(">II", data, 16)
    if data[:2] == b"\xff\xd8":
        pos = 2
        while pos + 9 <= len(data) and data[pos] == 0xFF:
            if data[pos + 1] in JPEG_SOF_MARKERS:
                height, width = struct.unpack_from(">HH", data, pos + 5)
                return width, height
            pos += 2 + struct.unpack_from(">H", data, pos + 2)[0]
        return None
    if data[:4] == b"RIFF" and data[8:12] == b"WEBP" and len(data) >= 30:
        kind = data[12:16]
        if kind == b"VP8X":
            return int.from_bytes(data[24:27], "little") + 1, int.from_bytes(data[27:30], "little") + 1
        if kind == b"VP8 ":
            width, height = struct.unpack_from("<HH", data, 26)
            return width & 0x3FFF, height & 0x3FFF
        if kind == b"VP8L":
            bits = int.from_bytes(data[21:25], "little")
            return (bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1
    return None


def _texture_sources(tex):
    holders = [tex] + [ext for ext in (tex.get("extensions") or {}).values() if isinstance(ext, dict)]
    return [holder for holder in holders if isinstance(holder.get("source"), int)]


def image_payload(doc, blob, image_index):
    images, views = doc.get("images") or [], doc.get("bufferViews") or []
    image = images[image_index] if 0 <= image_index < len(images) else {}
    view_index = image.get("bufferView")
    if not isinstance(view_index, int) or view_index >= len(views) or views[view_index].get("buffer", 0) != 0:
        return None
    start = int(views[view_index].get("byteOffset", 0))
    return bytes(blob[start : start + int(views[view_index]["byteLength"])])


def texture_max_dim(doc, blob, texture_index):
    textures = doc.get("textures") or []
    if not 0 <= texture_index < len(textures):
        return None
    sizes = []
    for holder in _texture_sources(textures[texture_index]):
        payload = image_payload(doc, blob, holder["source"])
        size = image_size(payload) if payload else None
        if size is None:
            return None
        sizes.append(max(size))
    return max(sizes) if sizes else None


def _mark_extensions(source_doc, candidate_doc, names):
    for key in ("extensionsUsed", "extensionsRequired"):
        wanted = set(names) if key == "extensionsUsed" else set(names) & set(source_doc.get(key) or [])
        have = set(candidate_doc.get(key) or [])
        if wanted - have:
            candidate_doc[key] = sorted(have | wanted)


class TextureCopier:
    def __init__(self, source_doc, source_blob, candidate_doc, candidate_blob):
        self.src, self.src_blob, self.dst, self.dst_blob = source_doc, source_blob, candidate_doc, candidate_blob
        self.images, self.textures = {}, {}

    def _copy_image(self, index):
        if index not in self.images:
            payload = image_payload(self.src, self.src_blob, index)
            for existing in range(len(self.dst.get("images") or [])):
                if image_payload(self.dst, self.dst_blob, existing) == payload:
                    self.images[index] = existing
                    return existing
            self.dst_blob.extend(b"\x00" * ((4 - (len(self.dst_blob) % 4)) % 4))
            views = self.dst.setdefault("bufferViews", [])
            views.append({"buffer": 0, "byteOffset": len(self.dst_blob), "byteLength": len(payload)})
            self.dst_blob.extend(payload)
            image = {k: v for k, v in self.src["images"][index].items() if k not in ("bufferView", "uri")}
            image["bufferView"] = len(views) - 1
            self.dst.setdefault("images", []).append(image)
            self.images[index] = len(self.dst["images"]) - 1
        return self.images[index]

    def _copy_sampler(self, index):
        sampler = copy.deepcopy(self.src["samplers"][index])
        samplers = self.dst.setdefault("samplers", [])
        if sampler not in samplers:
            samplers.append(sampler)
        return samplers.index(sampler)

    def copy_texture(self, index):
        if index not in self.textures:
            tex = copy.deepcopy(self.src["textures"][index])
            for holder in _texture_sources(tex):
                holder["source"] = self._copy_image(holder["source"])
            if isinstance(tex.get("sampler"), int):
                tex["sampler"] = self._copy_sampler(tex["sampler"])
            _mark_extensions(self.src, self.dst, tex.get("extensions") or {})
            self.dst.setdefault("textures", []).append(tex)
            self.textures[index] = len(self.dst["textures"]) - 1
        return self.textures[index]

    def copy_texture_info(self, info):
        out = copy.deepcopy(info)
        out["index"] = self.copy_texture(info["index"])
        _mark_extensions(self.src, self.dst, out.get("extensions") or {})
        return out
