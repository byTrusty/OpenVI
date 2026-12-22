"""Recognize unchanged exported surfaces despite Blender vertex splits and ordering.

Compare all exported native attributes and oriented triangle multiplicities; never
infer sameness from mesh names, vertex counts or position proximity alone.
"""
from collections import Counter
from itertools import product
import numpy as np


def raw_colors(attrs, index):
    raw = f"_COLOR{index}"
    if raw in attrs:
        return attrs[raw]
    if "_COLOR0" not in attrs and "COLOR_1" in attrs:
        return attrs.get(f"COLOR_{index + 1}")
    return None


def unchanged(baseline, primitive, *, preserve_shading=False):
    if baseline is None:
        return False
    old = {"POSITION": np.asarray(baseline["positions"])}
    attrs = primitive["attributes"]
    if baseline.get("normals") is not None and not preserve_shading:
        normals = np.asarray(baseline["normals"])
        lengths = np.linalg.norm(normals, axis=1)
        if np.any(lengths < 1e-10):
            return False
        old["NORMAL"] = normals / lengths[:, None]
    for channel, (_, uv) in enumerate(baseline.get("uvs", [])):
        old[f"TEXCOORD_{channel}"] = np.asarray(uv)
    given = {key: attrs[key] for key in old if key in attrs}
    if given.keys() != old.keys():
        return False
    for source, name in [('joints', '_OPENVI_JOINTS'), ('weights', '_OPENVI_WEIGHTS')]:
        if baseline.get(source) is not None:
            if name not in attrs:return False
            original = np.asarray(baseline[source]);value = attrs[name]
            if source == 'weights':value = np.rint(value * 255)
            old[name] = original;given[name] = value
    if not preserve_shading:
        for channel, name in enumerate(("colors", "colors1")):
            if baseline.get(name) is not None:
                value = raw_colors(attrs, channel)
                if value is None or value.shape[1] != 4 or np.any(value < 0) or np.any(value > 1):
                    return False
                key = f"RAW_COLOR{channel}"
                old[key] = np.asarray(baseline[name])
                given[key] = np.rint(value * 255)
    # New UV sets cannot silently disappear in an unchanged native surface.
    if any(k.startswith("TEXCOORD_") and k not in old for k in attrs):
        return False
    points = old["POSITION"]
    cell, tolerance = 0.0001, 0.00002
    buckets = {}
    for index, point in enumerate(points):
        buckets.setdefault(tuple(np.floor(point / cell).astype(int)), []).append(index)
    # Equal native vertices share an identity, including all UV seams/masks/normals.
    identities, ids = {}, []
    for i in range(len(points)):
        key = tuple(tuple(values[i]) for values in old.values())
        if key not in identities:
            identities[key] = len(identities)
        ids.append(identities[key])
    mapped = []
    neighbors = tuple(product((-1, 0, 1), repeat=3))
    for j, point in enumerate(attrs["POSITION"]):
        key = tuple(np.floor(point / cell).astype(int))
        candidates = [i for delta in neighbors
                      for i in buckets.get(tuple(key[k] + delta[k] for k in range(3)), [])]
        if not candidates:
            return False
        candidates = np.asarray(candidates)
        valid = np.ones(len(candidates), dtype=bool)
        for name in old:
            limit = 0 if name.startswith("RAW_COLOR") else (0.0006 if name == "NORMAL" else tolerance)
            valid &= np.max(np.abs(old[name][candidates] - given[name][j]), axis=1) <= limit
        candidates = candidates[valid]
        if not len(candidates):
            return False
        # An exact exported position is stronger evidence than a nearby vertex.
        # Retain the strict ambiguous-match rejection when no exact row exists.
        exact_mask = np.ones(len(candidates), dtype=bool)
        for name in old:
            if name != "NORMAL":
                exact_mask &= np.max(np.abs(old[name][candidates] - given[name][j]), axis=1) == 0
        if exact_mask.any():
            candidates = candidates[exact_mask]
        choices = {ids[i] for i in candidates}
        if len(choices) != 1:
            return False
        mapped.append(choices.pop())
    def triangles(indices, mapping):
        return Counter(min((mapping[a], mapping[b], mapping[c]),
                           (mapping[b], mapping[c], mapping[a]),
                           (mapping[c], mapping[a], mapping[b]))
                       for a, b, c in np.asarray(indices).reshape(-1, 3))
    return triangles(baseline["indices"], ids) == triangles(primitive["indices"], mapped)


def restore_positions(baseline, attrs, native):
    """Reverse the preview position conversion only for vertices left at exported positions.

    SixNG's preview mixes packed low bytes; putting its output straight back moves
    original walls slightly. A match must resolve to one original native position.
    New/moved vertices retain the user's coordinates; unknown matches stay untouched.
    """
    if baseline is None:
        return attrs
    cell, tolerance = 0.0001, 0.00002
    old = np.asarray(baseline["positions"])
    buckets = {}
    for i, point in enumerate(old):
        buckets.setdefault(tuple(np.floor(point / cell).astype(int)), []).append(i)
    corrected = attrs["POSITION"].copy()
    neighbors = tuple(product((-1, 0, 1), repeat=3))
    for j, point in enumerate(corrected):
        key = tuple(np.floor(point / cell).astype(int))
        candidates = [i for d in neighbors
                      for i in buckets.get(tuple(key[k] + d[k] for k in range(3)), [])]
        if not candidates:
            continue
        candidates = np.asarray(candidates)
        candidates = candidates[np.max(np.abs(old[candidates] - point), axis=1) <= tolerance]
        if len(candidates) and np.max(np.ptp(native[candidates], axis=0)) <= 1e-7:
            corrected[j] = native[candidates[0]]
    return {**attrs, "POSITION": corrected}


def blender_byte_color_roundtrip(colors):
    """Measured BYTE_COLOR sRGB8 storage -> linear UNORM16 glTF values.

    RGB alone passes through sRGB; alpha remains linear. Used to recognize
    exported originals, never as a general inverse of the lossy colour transform.
    """
    linear = np.asarray(colors, dtype=float) / 255
    srgb = np.where(linear[:, :3] <= .0031308, linear[:, :3] * 12.92,
                    1.055 * linear[:, :3] ** (1 / 2.4) - .055)
    srgb = np.floor(srgb * 255 + .5) / 255
    rgb = np.where(srgb <= .04045, srgb / 12.92, ((srgb + .055) / 1.055) ** 2.4)
    return np.rint(np.column_stack((rgb, linear[:, 3])) * 65535).astype(int)


def restore_mask_colors(baseline, attrs):
    """Recover original mask bytes only from unambiguous measured Blender matches.

    Shader masks are data, not display colours. BYTE_COLOR storage can change a
    palette byte (e.g. 117 -> 116 or 243 -> 244) in a naive linear re-import.
    Custom _COLOR attributes and deliberately changed values are left as supplied.
    """
    if baseline is None or "_COLOR0" in attrs or "COLOR_1" not in attrs:
        return attrs
    old_points = np.asarray(baseline["positions"])
    cell, buckets = .0001, {}
    for i, p in enumerate(old_points):
        buckets.setdefault(tuple(np.floor(p / cell).astype(int)), []).append(i)
    neighbors = tuple(product((-1, 0, 1), repeat=3))
    result = dict(attrs)
    for channel, name in enumerate(("colors", "colors1")):
        given = raw_colors(attrs, channel)
        if baseline.get(name) is None or given is None:
            continue
        original = np.asarray(baseline[name])
        encoded = blender_byte_color_roundtrip(original)
        lookup = {}
        for i, value in enumerate(encoded):
            lookup.setdefault(tuple(value), set()).add(i)
        restored = given.copy()
        for j, value in enumerate(given):
            key = tuple(np.rint(value * 65535).astype(int))
            matches = lookup.get(key)
            if not matches or np.max(np.abs(value - np.array(key) / 65535)) > 1e-7:
                continue
            p = attrs["POSITION"][j]
            location = tuple(np.floor(p / cell).astype(int))
            local = [i for d in neighbors for i in buckets.get(tuple(location[k] + d[k] for k in range(3)), [])
                     if i in matches and np.max(np.abs(old_points[i] - p)) <= .00002]
            for uv_channel, (_, uv) in enumerate(baseline.get("uvs", [])):
                uv_key = f"TEXCOORD_{uv_channel}"
                if uv_key in attrs:
                    local = [i for i in local if np.max(np.abs(np.array(uv[i]) - attrs[uv_key][j])) <= .00002]
            candidates = local if local else matches
            choices = {tuple(original[i]) for i in candidates}
            if len(choices) == 1:
                restored[j] = np.array(choices.pop()) / 255
        result[f"_COLOR{channel}"] = restored
    return result
