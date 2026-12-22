"""Static drawable replacement using the original native resource as a template.

Preserves native identities, shader bindings, collision and model ownership.
The caller stages the result and independently verifies it before installation.
"""
import json
import math
import pathlib
import re
import struct

import numpy as np

from model_source import Scene, read_file
from model_frames import encode_frame
from model_preserve import unchanged, restore_positions, restore_mask_colors
from model_streaming import update_boxes
from vendor.model_geometry.meshlet_buffer import encode_meshlets
from vendor.model_geometry.position_buffer import decode_positions, encode_positions
from vendor.model_geometry.vertex_attributes import normal_word, tangent_word, encode_uv
from vendor.model_geometry.surface_frame import tangents, normals as face_normals

SYS = 0x50000000
GFX = 0x60000000


def u32(data, at):
    return struct.unpack_from("<I", data, at)[0]


def u64(data, at):
    return struct.unpack_from("<Q", data, at)[0]


def append(data, payload, alignment=16):
    data.extend(bytes(-len(data) % alignment))
    at = len(data)
    if at + len(payload) >= 1 << 28:
        raise ValueError("Native resource section exceeds its pointer range")
    data.extend(payload)
    return at


def sp(system, field, size=1):
    pointer = u64(system, field)
    offset = pointer - SYS
    if not 0 <= offset <= len(system) - size:
        raise ValueError(f"Invalid native system pointer at {field:#x}")
    return offset


def native_positions(blob, count):
    return decode_positions(blob, 0, len(blob), count)


def correspondence(old, new, attributes, header, blob):
    """Only transfer unexported attributes when a vertex has a measured local match."""
    from itertools import product
    cell = 0.01
    buckets = {}
    for i, p in enumerate(old):
        buckets.setdefault(tuple(np.floor(p / cell).astype(int)), []).append(i)
    mapping = []
    distances = []
    for p in new:
        key = tuple(np.floor(p / cell).astype(int))
        candidates = [i for d in product((-1, 0, 1), repeat=3)
                      for i in buckets.get(tuple(key[k] + d[k] for k in range(3)), [])]
        if not candidates:
            mapping.append(-1)
            distances.append(float("inf"))
            continue
        delta = old[candidates] - p
        distance = np.sum(delta * delta, axis=1)
        best = np.flatnonzero(distance <= distance.min() + 1e-10)
        if len(best) > 1 and "TEXCOORD_0" in attributes and header[3]:
            offset, fmt = (header[3] >> 8) * 2, header[3] & 255
            if fmt in (0x28, 0x42):
                dt = "<i2" if fmt == 0x28 else "<f4"
                uv = np.frombuffer(blob, dtype=dt, count=len(old) * 2, offset=offset).reshape(-1, 2)
                if fmt == 0x28:
                    uv = uv / 8192
                target = attributes["TEXCOORD_0"][len(mapping)]
                scores = np.sum((uv[np.array(candidates)[best]] - target) ** 2, axis=1)
                pick = best[scores.argmin()]
            else:
                pick = best[0]
        else:
            pick = best[0]
        mapping.append(candidates[pick])
        distances.append(math.sqrt(float(distance[pick])))
    return np.asarray(mapping), np.asarray(distances)


def transferred(raw, old_count, width, mapping, distances, label):
    rows = np.frombuffer(raw, dtype=np.uint8).reshape(old_count, width)
    if np.all(rows == rows[0]):
        return bytes(rows[0]) * len(mapping)
    if np.any(mapping < 0) or np.any(distances > 0.005):
        raise ValueError(f"{label}: an unexported varying attribute cannot be transferred to changed vertices")
    return rows[mapping].tobytes()


def compile_vertex(system, graphics, vb, primitive):
    decl = sp(system, vb + 64, 320)
    start = u64(system, vb + 24) - GFX
    length = u32(system, vb + 8) * 4
    if not 0 <= start <= len(graphics) - length:
        raise ValueError("Original vertex buffer is out of bounds")
    blob = bytes(graphics[start:start + length])
    header = struct.unpack_from("<23I", blob)
    if header[0] != 0x4042:
        raise ValueError("Only the validated quantized static vertex layout is supported")
    old_count = u32(system, decl + 0x138) >> 10
    old_points = native_positions(blob, old_count)
    attrs, indices = primitive["attributes"], primitive["indices"]
    points = attrs["POSITION"]
    count = len(points)
    mapping, distances = correspondence(old_points, points, attrs, header, blob)
    ns = attrs.get("NORMAL")
    if ns is None:
        ns = np.asarray(face_normals(points.tolist(), indices.tolist()))
    frame_cache = {}
    def frames(channel):
        if channel not in frame_cache:
            uv = attrs.get(f"TEXCOORD_{channel}")
            frame_cache[channel] = list(tangents(points.tolist(), ns.tolist(),
                uv.tolist() if uv is not None else None, indices.tolist()))
        return frame_cache[channel]
    quant, packed = encode_positions(points.tolist())
    if np.all(mapping >= 0) and np.all(distances < 1e-7):
        # Preserve the original quantizer and packed coordinates when Blender only
        # splits/reorders vertices. This also preserves streaming-box membership.
        quant = blob[96:128]
        packed = np.frombuffer(blob, dtype="<u8", count=old_count, offset=128)[mapping].tobytes()
    payloads = {0: packed}
    if header[2]:
        payloads[2] = b"".join(struct.pack("<I", encode_frame(n, t))
                               for n, t in zip(ns, frames(0), strict=True))
    for channel, slot in ((1, 11), (2, 18), (3, 19)):
        if header[slot] and f"TEXCOORD_{channel}" in attrs:
            payloads[slot] = b"".join(struct.pack("<I", tangent_word(t)) for t in frames(channel))
    for channel, slot in enumerate((3, 4, 14, 15)):
        key = f"TEXCOORD_{channel}"
        if header[slot] and key in attrs:
            if attrs[key].shape[1] != 2:
                raise ValueError("Invalid UV attribute shape")
            payloads[slot] = encode_uv(attrs[key].tolist(), header[slot] & 255)
        elif not header[slot] and key in attrs:
            raise ValueError(f"{primitive['name']}: original shader has no UV channel {channel}")
    # Blender exports SixNG's raw _COLOR0/_COLOR1 as COLOR_1/COLOR_2.
    # COLOR_0 is its preview tint, not the original shader's raw data.
    blender_colors = "_COLOR0" not in attrs and "COLOR_1" in attrs
    for slot, raw_name, blender_name in ((1, "_COLOR0", "COLOR_1"), (12, "_COLOR1", "COLOR_2")):
        values = attrs.get(raw_name, attrs.get(blender_name) if blender_colors else None)
        if not header[slot] and values is not None:
            raise ValueError(f"{primitive['name']}: original shader has no raw colour stream {slot}")
        if header[slot] and values is not None:
            if values.shape[1] != 4 or np.any(values < 0) or np.any(values > 1):
                raise ValueError("Raw material-mask colors must be normalized RGBA")
            payloads[slot] = np.rint(values * 255).astype(np.uint8).tobytes()
    # Discover the declaration's semantic channels from the native header offsets.
    channels = []
    for semantic in range(52):
        width = system[decl + 208 + semantic]
        if not width:
            continue
        offset = u32(system, decl + 4 * semantic)
        matches = [slot for slot, word in enumerate(header) if word and (word >> 8) * 2 == offset]
        if len(matches) != 1 or offset + width * old_count > len(blob):
            raise ValueError("Original vertex declaration disagrees with its stream header")
        channels.append((matches[0], semantic, width, offset))
    if not channels or {slot for slot, _, _, _ in channels} != {i for i, word in enumerate(header) if word}:
        raise ValueError("Original vertex declaration is incomplete")
    from model_skin import encode_influences, source_indices
    payloads.update(encode_influences(attrs, header, channels))
    explicit = source_indices(attrs, old_count) if '_OPENVI_JOINTS' in attrs else None
    new_decl = bytearray(system[decl:decl + 320])
    result = bytearray(blob[:128])
    result[96:128] = quant
    for slot, semantic, width, offset in sorted(channels, key=lambda x: x[3]):
        raw = payloads.get(slot)
        if raw is None:
            original = blob[offset:offset + old_count * width]
            raw = (np.frombuffer(original, dtype=np.uint8).reshape(old_count, width)[explicit].tobytes()
                   if explicit is not None else transferred(original, old_count, width,
                       mapping, distances, f"{primitive['name']} stream {slot}"))
        if len(raw) != width * count:
            raise ValueError("Encoded vertex stream has the wrong size")
        at = append(result, raw, 4)
        if at >= 1 << 25:
            raise ValueError("Vertex stream offset exceeds header capacity")
        struct.pack_into("<I", result, slot * 4, (at // 2) << 8 | (header[slot] & 255))
        struct.pack_into("<I", new_decl, semantic * 4, at)
    append(result, b"", 4)
    struct.pack_into("<I", new_decl, 0x138, count << 10 | (u32(new_decl, 0x138) & 1023))
    return bytes(result), bytes(new_decl), old_points, distances


def write_box(system, at, low, high):
    if at + 32 > len(system):
        raise ValueError("Native model bounds exceed the system section")
    struct.pack_into("<8f", system, at, *low, float(low[0]), *high, float(high[0]))


def replace(source, template, metadata, output, *, preserve_shading=True):
    output = pathlib.Path(output)
    if output.exists():
        raise ValueError("Output already exists")
    data = read_file(template)
    info = json.loads(read_file(metadata))
    vehicle = info.get('tag') == 'ft' and bool(info.get('skeleton'))
    version = 0x62 if vehicle else 0xb1
    if data[:8] != b"RSC8" + bytes((version, 0x1f, 0, 0)):
        raise ValueError("Template resource version does not match its native model type")
    s, g = struct.unpack_from("<II", data, 8)
    sizes = s & ~15, g & ~15
    if ((s & 15) << 4 | (g & 15)) != version or len(data) != 16 + sum(sizes):
        raise ValueError("Invalid template section lengths")
    system = bytearray(data[16:16 + sizes[0]])
    original_graphics = bytes(data[16 + sizes[0]:])
    graphics = bytearray(original_graphics)
    if (info.get("skeleton") and not vehicle) or info.get("members"):
        raise ValueError("Only standalone static drawables are currently supported")
    scene = Scene(source, native_skeleton=info['skeleton'] if vehicle else None)
    primitives = scene.primitives()
    from model_skin import patch_skeleton
    bone_changes = patch_skeleton(system, info, scene.bone_transforms) if vehicle else []
    geometries = info["geometries"]
    buffers = info["buffers"]
    by_offset = {buffers[geo["vertex_buffer"]]["gfx_off"]: (i, geo) for i, geo in enumerate(geometries)}
    selected = {}
    checks = []
    changed = {}
    original_points = {}
    baseline = info.get("export_baseline", [None] * len(geometries))
    largest_shift = 0
    for primitive in primitives:
        match = re.fullmatch(r"geom\d+_([0-9a-fA-F]+)(?:\.\d+)*", primitive["name"])
        if not match or int(match[1], 16) not in by_offset:
            raise ValueError(f"{primitive['name']}: retain original exported geometry names for replacement")
        gi, geo = by_offset[int(match[1], 16)]
        if gi in selected:
            raise ValueError("Multiple primitives target the same native geometry; join them before export")
        material = re.fullmatch(r"shader(\d+)_([0-9a-fA-F]{8})(?:\.\d+)*", primitive["material"])
        bindings = [m["shader_indices"][m["geometries"].index(gi)] for m in info["models"] if gi in m["geometries"]]
        shader = int(material[1]) if material else -1
        if (not material or not bindings or len(set(bindings)) != 1
                or not 0 <= shader < len(info["shaders"])
                or material[2].lower() != info["shaders"][shader]["name_hash"]
                or info["shaders"][shader]["name_hash"] != info["shaders"][bindings[0]]["name_hash"]):
            raise ValueError(f"{primitive['name']}: original native material binding does not match a compatible existing shader")
        # A binding may reuse another original material of the same shader family.
        # The native shader and texture records themselves remain byte-for-byte original.
        for model in info["models"]:
            if gi not in model["geometries"]:
                continue
            slot = model["geometries"].index(gi)
            table = sp(system, model["struct_off"] - 8 + 32, 2 * len(model["geometries"]))
            struct.pack_into("<H", system, table + 2 * slot, info.get("native_shader_indices", list(range(len(info["shaders"]))))[shader])
        native_shader = info.get("native_shader_indices", list(range(len(info["shaders"]))))[shader]
        vb = buffers[geo["vertex_buffer"]]["struct_off"]
        ib = buffers[geo["index_buffer"]]["struct_off"]
        record = geo["record_off"] - 8
        holder = sp(system, record + 64, 16)
        if sp(system, record + 8) != vb or sp(system, holder) != ib:
            raise ValueError("Geometry ownership does not match its original buffers")
        keep_original_surface = (preserve_shading and unchanged(baseline[gi], primitive, preserve_shading=True))
        primitive = {**primitive, "attributes": restore_mask_colors(baseline[gi], primitive["attributes"])}
        selected[gi] = primitive
        if keep_original_surface or unchanged(baseline[gi], primitive):
            checks.append({"record": geo["record_off"], "shader": native_shader, "preserved": True})
            continue
        decl = sp(system, vb + 64, 320)
        start = u64(system, vb + 24) - GFX
        length = u32(system, vb + 8) * 4
        old_count = u32(system, decl + 0x138) >> 10
        old_native = native_positions(original_graphics[start:start + length], old_count)
        primitive = {**primitive, "attributes": restore_positions(baseline[gi], primitive["attributes"], old_native)}
        vertex, declaration, old_points, distances = compile_vertex(system, original_graphics, vb, primitive)
        pts = primitive["attributes"]["POSITION"]
        index_data = encode_meshlets(pts.tolist(), primitive["indices"].tolist())
        vertex_at = append(graphics, vertex, 256)
        index_at = append(graphics, index_data, 256)
        declaration_at = append(system, declaration)
        for desc, at, payload in ((vb, vertex_at, vertex), (ib, index_at, index_data)):
            struct.pack_into("<I", system, desc + 8, len(payload) // 4)
            struct.pack_into("<Q", system, desc + 24, GFX + at)
        struct.pack_into("<Q", system, vb + 64, SYS + declaration_at)
        groups, faces, entries = struct.unpack_from("<III", index_data)
        if faces > 65535:
            raise ValueError("Native triangle descriptor capacity exceeded")
        struct.pack_into("<HHI", system, holder + 8, groups & 65535, faces, entries << 8 | system[holder + 12])
        # Unknown content word at +0x30: retain it, as OpenRage's reviewed writer does.
        changed[gi] = native_positions(vertex, len(pts))
        original_points[gi] = old_points
        checks.append({"record": geo["record_off"], "shader": native_shader, "positions": pts.tolist(), "indices": primitive["indices"].tolist(),
                       "uvs": [primitive["attributes"][key].tolist() for key in sorted(primitive["attributes"])
                               if key.startswith("TEXCOORD_")],
                       "colors": [np.rint(primitive["attributes"][key] * 255).astype(int).tolist()
                                  if key in primitive["attributes"] else None for key in ("_COLOR0", "_COLOR1")],
                       "joints": primitive['attributes']['_OPENVI_JOINTS'].astype(int).tolist()
                                  if '_OPENVI_JOINTS' in primitive['attributes'] else None,
                       "weights": skin_weights(primitive['attributes']),
                       "source_indices": primitive['attributes']['_OPENVI_SOURCE_INDEX'][:, 0].astype(int).tolist()
                                  if vehicle and '_OPENVI_SOURCE_INDEX' in primitive['attributes'] else None})
        finite = distances[np.isfinite(distances)]
        largest_shift = max(largest_shift, float(finite.max()) if len(finite) else 0)
    if len(selected) != len(geometries):
        raise ValueError("Export must include every original geometry, including embedded parts, for this replacement path")
    # Keep existing model lists and their ownership; update each list's own AABBs.
    model_boxes = {}
    for model in info["models"]:
        model_at = model["struct_off"] - 8
        owned = []
        count = len(model["geometries"])
        at = sp(system, model_at + 24, 32 * (count + int(count > 1)))
        for j, gi in enumerate(model["geometries"]):
            box_at = at + 32 * (j + int(count > 1))
            values = struct.unpack_from("<8f", system, box_at)
            lo, hi = np.array(values[:3]), np.array(values[4:7])
            if gi in changed:
                pts = changed[gi]
                new_lo, new_hi = pts.min(axis=0), pts.max(axis=0)
                if np.any(new_lo < lo) or np.any(new_hi > hi):
                    lo, hi = np.minimum(lo, new_lo), np.maximum(hi, new_hi)
                    write_box(system, box_at, lo, hi)
            owned.append((lo, hi))
        low = np.min([b[0] for b in owned], axis=0)
        high = np.max([b[1] for b in owned], axis=0)
        if count > 1 and any(gi in changed for gi in model["geometries"]):
            values = struct.unpack_from("<8f", system, at)
            if np.any(low < np.array(values[:3])) or np.any(high > np.array(values[4:7])):
                write_box(system, at, low, high)
        model_boxes[model_at] = (low, high)
    # Update only drawable roots whose validated LOD tables reference these models.
    roots = info.get("drawable_roots")
    if roots is None:
        roots = [0]
        for field in range(0xa8, len(system) - 7, 8):
            ptr = u64(system, field) - SYS
            if not 0 <= ptr < len(system):
                continue
            end = system.find(0, ptr, min(ptr + 256, len(system)))
            if end >= 0 and system[ptr:end].endswith(b".#dr"):
                roots.append(field - 0xa8)
    if not roots or any(not isinstance(root, int) or root < 0 or root + 176 > len(system) for root in roots):
        raise ValueError("Invalid selected drawable roots")
    for root in set(roots):
        owned = []
        for lod in range(4):
            field = root + 0x50 + 8 * lod
            if field + 8 > len(system) or not u64(system, field):
                continue
            level = sp(system, field, 16)
            count = struct.unpack_from("<H", system, level + 8)[0]
            if not 0 < count < 64:
                raise ValueError("Unsupported drawable LOD table")
            array = sp(system, level, count * 8)
            for i in range(count):
                model = sp(system, array + i * 8)
                if model not in model_boxes:
                    raise ValueError("Drawable root references an unvalidated model")
                owned.append(model_boxes[model])
        if owned:
            low = np.min([b[0] for b in owned], axis=0)
            high = np.max([b[1] for b in owned], axis=0)
            old_low = np.array(struct.unpack_from("<3f", system, root + 48))
            old_high = np.array(struct.unpack_from("<3f", system, root + 64))
            if np.all(low >= old_low) and np.all(high <= old_high):
                continue
            low, high = np.minimum(low, old_low), np.maximum(high, old_high)
            centre = (low + high) / 2
            radius = float(np.linalg.norm(high - centre))
            struct.pack_into("<4f", system, root + 32, *centre, radius)
            struct.pack_into("<3f", system, root + 48, *low)
            struct.pack_into("<3f", system, root + 64, *high)
    streaming = update_boxes(system, set(roots), info, changed, original_points, sp)
    # Flat stored sections: one full-page run per section, as in Forge's reference writer.
    append(graphics, b"", 65536)
    page_map = append(system, bytes(48))
    struct.pack_into("<Q", system, 8, SYS + page_map)
    append(system, b"", 65536)
    system[page_map + 8] = 1
    system[page_map + 9] = 1
    result = struct.pack("<4I", 0x38435352, 0x1f00 | version,
                         len(system) | (version >> 4), len(graphics) | (version & 15)) + system + graphics
    if len(result) > 256 << 20:
        raise ValueError("Converted model exceeds 256 MiB")
    check_path = output.parent / "geometry-check.json"
    if check_path.exists():
        raise ValueError("Geometry check already exists")
    with check_path.open("x", encoding="utf-8") as f:
        json.dump({"geometries": checks, "skeleton": bone_changes}, f, separators=(",", ":"), allow_nan=False)
    with output.open("xb") as f:
        f.write(result)
    return {"meshes": len(selected), "vertices": sum(len(p["attributes"]["POSITION"]) for p in primitives),
            "triangles": sum(len(p["indices"]) // 3 for p in primitives),
            "bytes": len(result), "rebuiltMeshes": len(changed), "preservedMeshes": len(selected) - len(changed),
            "streamingBoxes": streaming, "materials": "original native materials retained; compatible bindings verified",
            "collision": "original retained", "largestMatchedDisplacement": largest_shift}


def skin_weights(attrs):
    if '_OPENVI_WEIGHTS' not in attrs:return None
    weights = attrs['_OPENVI_WEIGHTS'];rounded = np.rint(weights * 255).astype(int)
    rounded[np.arange(len(rounded)), weights.argmax(axis=1)] += 255 - rounded.sum(axis=1)
    return rounded.tolist()


def main():
    import argparse
    import sys
    parser = argparse.ArgumentParser()
    parser.add_argument("--model", action="store_true", required=True)
    parser.add_argument("--input", required=True, type=pathlib.Path)
    parser.add_argument("--template", required=True, type=pathlib.Path)
    parser.add_argument("--metadata", required=True, type=pathlib.Path)
    parser.add_argument("--output", required=True, type=pathlib.Path)
    parser.add_argument("--import-normal-edits", action="store_true", help="Rebuild deliberate normal-only shading edits on otherwise unchanged geometry")
    args = parser.parse_args()
    try:
        print(json.dumps(replace(args.input, args.template, args.metadata, args.output, preserve_shading=not args.import_normal_edits)))
    except (OSError, ValueError, KeyError, IndexError, TypeError, struct.error, OverflowError) as error:
        print(str(error), file=sys.stderr)
        raise SystemExit(1)
