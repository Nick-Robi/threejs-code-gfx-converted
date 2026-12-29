import numpy as np

CHANNEL_INDEX = {"Red": 0, "Green": 1, "Blue": 2, "R": 0, "G": 1, "B": 2}

def _socket_scalar(sock, fallback=1.0):
    val = getattr(sock, "default_value", fallback)
    return float(val[0]) if hasattr(val, "__len__") else float(val)

def _socket_rgba(sock, fallback=(1.0, 1.0, 1.0, 1.0)):
    val = getattr(sock, "default_value", fallback)
    return tuple(([float(x) for x in val] + [1.0, 1.0, 1.0, 1.0])[:4]) if hasattr(val, "__len__") else (float(val), float(val), float(val), 1.0)

def _multiply_factor(factor, scale):
    if factor is None:
        return scale
    if isinstance(factor, tuple) or isinstance(scale, tuple):
        return tuple(np.multiply(factor, scale).tolist())
    return factor * scale

def _trace_source(socket, depth=8):
    if socket is None or not socket.is_linked:
        return None, None, None
    if depth <= 0 or len(socket.links) != 1:
        raise ValueError("Ambiguous or excessively deep texture connection")
    link = socket.links[0]
    node, from_sock = link.from_node, link.from_socket
    if node.type == "TEX_IMAGE":
        if node.image is None or min(node.image.size) <= 0:
            raise ValueError("Texture input has no readable image")
        return node.image, 3 if from_sock.name == "Alpha" else None, None
    if node.type in ("SEPARATE_COLOR", "SEPARATE_RGB"):
        if from_sock.name not in CHANNEL_INDEX or getattr(node, "mode", "RGB") != "RGB":
            raise ValueError("Unsupported channel separator")
        img, ch, factor = _trace_source(node.inputs[0], depth - 1)
        selected = CHANNEL_INDEX[from_sock.name]
        if img is None:
            raise ValueError("Channel separator requires an image")
        if isinstance(factor, tuple):
            factor = factor[selected]
        return img, selected if ch is None else ch, factor
    if node.type in ("NORMAL_MAP", "REROUTE"):
        source = node.inputs.get("Color") if node.type == "NORMAL_MAP" else node.inputs[0]
        return _trace_source(source, depth - 1)
    if node.type == "MATH" and node.operation == "MULTIPLY":
        a, b = node.inputs[0], node.inputs[1]
        if a.is_linked == b.is_linked:
            raise ValueError("Scalar multiply needs one constant and one texture")
        source, constant = (a, b) if a.is_linked else (b, a)
        img, ch, factor = _trace_source(source, depth - 1)
        if img is None:
            raise ValueError("Scalar multiply requires a texture")
        if isinstance(factor, tuple):
            factor = factor[ch if ch is not None else 0]
        return img, ch, _multiply_factor(factor, _socket_scalar(constant))
    if node.type in ("MIX", "MIX_RGB") and node.blend_type == "MULTIPLY":
        if node.type == "MIX" and getattr(node, "data_type", "RGBA") == "RGBA" and len(node.inputs) >= 8:
            a, b, blend = node.inputs[6], node.inputs[7], node.inputs[0]
        else:
            a, b = node.inputs.get("A") or node.inputs.get("Color1"), node.inputs.get("B") or node.inputs.get("Color2")
            blend = node.inputs.get("Factor") or node.inputs.get("Fac")
        if a is None or b is None or a.is_linked == b.is_linked or (blend and blend.is_linked):
            raise ValueError("Color multiply needs a constant factor and one texture")
        weight = _socket_scalar(blend)
        if getattr(node, "clamp_factor", False):
            weight = min(1.0, max(0.0, weight))
        if b.is_linked and weight != 1.0:
            raise ValueError("Partial multiply with a linked second color requires baking")
        source, constant = (a, b) if a.is_linked else (b, a)
        img, ch, factor = _trace_source(source, depth - 1)
        if img is None:
            raise ValueError("Color multiply requires a texture")
        scale = tuple(1.0 + weight * (c - 1.0) for c in _socket_rgba(constant)[:3]) + (1.0,)
        return img, ch, _multiply_factor(factor, scale)
    raise ValueError(f"Unsupported texture operation: {node.type}")


def _ldr_emission(ch, intensities):
    image = ch["emissive"]() if callable(ch["emissive"]) else ch["emissive"]
    peak = float(image[:, :, :3].max())
    if not np.isfinite(peak):
        raise ValueError(f"Nonfinite emission for {ch['name']}")
    if peak > 1.0:
        intensities[ch["name"]] = peak
        image = image.copy()
        image[:, :, :3] /= peak
    return image
