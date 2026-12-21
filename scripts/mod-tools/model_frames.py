"""Packed native normal/tangent frames, following OpenRage's MIT-licensed
geometry_encode::frame_word and streams::frame at 5f5c0d5dd4e38c6938434a289377b9694ededafc.
Copyright (c) 2026 OpenRage contributors. See vendor/model_geometry/OpenRage-LICENSE.txt.
"""
import math
from vendor.model_geometry.vertex_attributes import normal_word


def decode_frame(word):
    if not word >> 31:
        raise ValueError("Expected angle-form frame word")
    x = (word & 1023) / 1023 * 2 - 1
    y = ((word >> 10) & 1023) / 1023 * 2 - 1
    z = 1 - abs(x) - abs(y)
    fold = max(-z, 0)
    x += -fold if x >= 0 else fold
    y += -fold if y >= 0 else fold
    length = math.hypot(x, y, z)
    n = (x / length, y / length, z / length)
    x, y, z = n
    s = math.copysign(1, z)
    a = -1 / (s + z)
    b = x * y * a
    first = (1 + s*x*x*a, s*b, -s*x)
    second = (b, s + y*y*a, -y)
    theta = ((word >> 20) & 1023) * math.tau / 1024
    t = tuple(math.cos(theta)*u - math.sin(theta)*v for u, v in zip(first, second))
    return n, (*t, 1 if word & (1 << 30) else -1)


def encode_frame(normal, tangent):
    base = normal_word(normal, 0)
    _, first = decode_frame(base)
    _, second = decode_frame(base | (768 << 20))
    dot = lambda v: sum(x*y for x, y in zip(tangent[:3], v[:3]))
    theta = math.atan2(-dot(second), dot(first))
    # Match Rust's round (ties away from zero).
    scaled = theta * 1024 / math.tau
    angle = (math.floor(scaled + 0.5) if scaled >= 0 else math.ceil(scaled - 0.5)) % 1024
    return base | (angle << 20) | (int(tangent[3] > 0) << 30)
