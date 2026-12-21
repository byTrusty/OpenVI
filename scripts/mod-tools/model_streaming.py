"""Maintain version-3 drawable texture-streaming bounds for static replacements.

Layout and axis-aligned element form follow OpenRage per_geometry.rs at
5f5c0d5dd4e38c6938434a289377b9694ededafc (MIT, notice in vendor/model_geometry).
Only measured bounds fields are changed. Texture density values are retained:
the reference's density scaling rule does not validate against this warehouse.
"""
import struct
import numpy as np


def update_boxes(system, roots, info, changed, original_points, sp):
    word = lambda at: struct.unpack_from("<Q", system, at)[0]
    short = lambda at: struct.unpack_from("<H", system, at)[0]
    models = {m["struct_off"] - 8: m for m in info["models"]}
    by_record = {g["record_off"] - 8: i for i, g in enumerate(info["geometries"])}
    written = 0
    for root in roots:
        if root + 184 > len(system) or not word(root + 176):
            continue
        order, model_count = [], 0
        for lod in range(4):
            if not word(root + 80 + 8 * lod):
                continue
            level = sp(system, root + 80 + 8 * lod, 16)
            count = short(level + 8)
            array = sp(system, level, 8 * count)
            for j in range(count):
                model_at = sp(system, array + 8 * j, 40)
                if model_at not in models:
                    raise ValueError("Streaming table owns an unknown model")
                model = models[model_at]
                n = short(model_at + 16)
                if n != len(model["geometries"]):
                    raise ValueError("Streaming model geometry count disagrees")
                geometries = sp(system, model_at + 8, 8 * n)
                ids = [by_record.get(sp(system, geometries + 8 * k)) for k in range(n)]
                if ids != model["geometries"]:
                    raise ValueError("Streaming geometry ownership disagrees")
                order.extend(ids)
                model_count += 1
        if not any(gi in changed for gi in order):
            continue
        table = sp(system, root + 176, 80)
        if system[root + 184] != 3:
            raise ValueError("Unsupported texture-streaming table version")
        rows = []
        for row, width in enumerate((4, 4, 4, 4, 80)):
            field = table + 16 * row
            count, capacity, reserved = struct.unpack_from("<HHI", system, field + 8)
            if count != capacity or reserved:
                raise ValueError("Unsupported texture-streaming array layout")
            rows.append((sp(system, field, count * width) if count else 0, count))
        if rows[0][1] != 4 * len(order) or rows[2][1] != model_count or rows[3][1] != len(order):
            raise ValueError("Texture-streaming table counts disagree with native ownership")
        row3, row4 = rows[3][0], rows[4][0]
        elements, pairs, end, updates = bytearray(), [], 0, 0
        for place, gi in enumerate(order):
            first, last = struct.unpack_from("<HH", system, row3 + 4 * place)
            if first != end or last < first or last > rows[4][1]:
                raise ValueError("Noncontiguous texture-streaming bounds")
            end = last
            raw = bytes(system[row4 + 80 * first:row4 + 80 * last])
            points = changed.get(gi)
            previous = original_points.get(gi)
            if points is not None and previous is not None:
                # Vertex splitting/reordering does not change the original envelope.
                # Do not "repair" original boxes whose authoring margin is unknown.
                if {tuple(p) for p in points} == {tuple(p) for p in previous}:
                    points = None
            if points is not None and first < last:
                held = np.zeros(len(points), dtype=bool)
                for offset in range(0, len(raw), 80):
                    values = np.array(struct.unpack_from("<20f", raw, offset)).reshape(5, 4)
                    if not np.isfinite(values).all():
                        raise ValueError("Invalid texture-streaming bounds")
                    projected = points @ values[2:, :3].T
                    held |= np.all((projected >= values[0, :3] - 2e-5) &
                                   (projected <= values[1, :3] + 2e-5), axis=1)
                if not held.all():
                    if struct.unpack_from("<I", raw, 12)[0] == 0xff:
                        raise ValueError("Edited geometry explicitly excludes texture streaming")
                    lo, hi = points.min(axis=0), points.max(axis=0)
                    raw = struct.pack("<20f", *lo, 0, *hi, 0,
                                      1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0)
                    updates += 1
            start = len(elements) // 80
            elements.extend(raw)
            pairs.append((start, len(elements) // 80))
        if end != rows[4][1]:
            raise ValueError("Texture-streaming bounds have unowned elements")
        if updates:
            system[row4:row4 + 80 * rows[4][1]] = elements + bytes(80 * rows[4][1] - len(elements))
            for i, pair in enumerate(pairs):
                struct.pack_into("<HH", system, row3 + 4 * i, *pair)
            count = len(elements) // 80
            struct.pack_into("<HH", system, table + 72, count, count)
            written += updates
    return written
