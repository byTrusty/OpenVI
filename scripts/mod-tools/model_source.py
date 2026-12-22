"""Read local glTF 2.0 triangle scenes for template-based native replacements.

No network URLs, scripts, animations, skins or arbitrary file references are loaded.
"""
import json
import math
import pathlib
import struct
from urllib.parse import unquote, urlsplit

import numpy as np

LIMIT = 256 << 20


def read_file(path):
    path = pathlib.Path(path)
    for parent in (path, *path.parents):
        if parent.is_symlink() or (parent.exists() and getattr(parent.stat(), "st_file_attributes", 0) & 0x400):
            raise ValueError("Linked model paths are not supported")
    with path.open("rb") as stream:
        import os
        size = os.fstat(stream.fileno()).st_size
        if size > LIMIT:
            raise ValueError("Model input exceeds 256 MiB")
        data = stream.read(size + 1)
    if len(data) != size:
        raise ValueError("Model changed while reading; save it and retry")
    return data


def local_file(root, uri):
    parsed = urlsplit(uri)
    decoded = unquote(parsed.path, errors="strict")
    parts = decoded.split("/")
    if (parsed.scheme or parsed.netloc or parsed.query or parsed.fragment
            or any(ord(c) < 32 for c in decoded) or "\\" in decoded or ":" in decoded
            or any(p in ("", ".", "..") for p in parts)):
        raise ValueError("External buffers must be local files inside the model folder")
    path = pathlib.Path(root).joinpath(*parts)
    if not path.resolve(strict=True).is_relative_to(pathlib.Path(root).resolve(strict=True)):
        raise ValueError("External buffer is outside the model folder")
    return path


def integer(value, label):
    if type(value) is not int or value < 0:
        raise ValueError(f"Invalid {label}")
    return value


class Scene:
    def __init__(self, path, native_skeleton=None):
        self.path = pathlib.Path(path)
        raw = read_file(path)
        embedded = None
        if self.path.suffix.lower() == ".glb":
            if len(raw) < 28 or struct.unpack_from("<4sII", raw) != (b"glTF", 2, len(raw)):
                raise ValueError("Invalid GLB 2.0 header")
            size, tag = struct.unpack_from("<I4s", raw, 12)
            end = 20 + size
            if tag != b"JSON" or size % 4 or end + 8 > len(raw):
                raise ValueError("Invalid GLB JSON chunk")
            self.doc = json.loads(raw[20:end])
            size, tag = struct.unpack_from("<I4s", raw, end)
            if tag != b"BIN\0" or size % 4 or end + 8 + size != len(raw):
                raise ValueError("Expected one complete GLB binary chunk")
            embedded = raw[end + 8:]
        elif self.path.suffix.lower() == ".gltf":
            self.doc = json.loads(raw)
        else:
            raise ValueError("Choose a .glb or .gltf model")
        doc = self.doc
        if doc.get("asset", {}).get("version") != "2.0":
            raise ValueError("Expected glTF 2.0")
        if doc.get("extensionsRequired") or doc.get("animations") or (doc.get("skins") and native_skeleton is None):
            raise ValueError("This replacement converter requires an uncompressed, unskinned static scene")
        self.buffers = []
        for i, spec in enumerate(doc.get("buffers", [])):
            size = integer(spec["byteLength"], "buffer length")
            if "uri" in spec:
                data = read_file(local_file(self.path.parent, spec["uri"]))
                if len(data) != size:
                    raise ValueError("External buffer length does not match glTF")
            else:
                if i != 0 or embedded is None or not 0 <= len(embedded) - size <= 3:
                    raise ValueError("Invalid embedded buffer length")
                data = embedded[:size]
            self.buffers.append(data)
        if sum(map(len, self.buffers)) > LIMIT:
            raise ValueError("Combined model buffers exceed 256 MiB")
        if len(doc.get("nodes", [])) > 10000:
            raise ValueError("Model has too many nodes")
        self.skin_maps, self.bone_transforms = [], {}
        if native_skeleton is not None:
            from model_skin import skins
            self.skin_maps, self.bone_transforms = skins(self, native_skeleton)

    def entry(self, group, index):
        index = integer(index, group + " index")
        records = self.doc.get(group, [])
        if index >= len(records):
            raise ValueError(f"Invalid {group} index")
        return records[index]

    def rows(self, index, shape=None, *, indices=False):
        a = self.entry("accessors", index)
        if "sparse" in a:
            raise ValueError("Sparse accessors are not supported; re-export the mesh")
        width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}.get(a["type"])
        if width is None or (shape is not None and a["type"] != shape):
            raise ValueError("Unexpected accessor shape")
        kind = a["componentType"]
        fmt = {5120: "i1", 5121: "u1", 5122: "<i2", 5123: "<u2", 5125: "<u4", 5126: "<f4"}.get(kind)
        if fmt is None or (indices and (kind not in (5121, 5123, 5125) or a.get("normalized"))):
            raise ValueError("Unsupported accessor component type")
        v = self.entry("bufferViews", a["bufferView"])
        if v.get("extensions"):
            raise ValueError("Compressed buffer views are not supported")
        dtype = np.dtype(fmt)
        count = integer(a["count"], "accessor count")
        start = integer(v.get("byteOffset", 0), "buffer offset")
        offset = integer(a.get("byteOffset", 0), "accessor offset")
        length = integer(v["byteLength"], "view length")
        stride = integer(v.get("byteStride", width * dtype.itemsize), "accessor stride")
        buffer_index = integer(v["buffer"], "buffer index")
        if buffer_index >= len(self.buffers):
            raise ValueError("Buffer index is out of range")
        data = self.buffers[buffer_index]
        if (not 0 < count <= 1000000 or stride < width * dtype.itemsize
                or stride % dtype.itemsize or (start + offset) % dtype.itemsize
                or start + length > len(data)
                or offset + (count - 1) * stride + width * dtype.itemsize > length):
            raise ValueError("Accessor exceeds its buffer view or is misaligned")
        out = np.ndarray((count, width), dtype=dtype, buffer=data, offset=start + offset,
                         strides=(stride, dtype.itemsize)).copy()
        if indices:
            return out[:, 0].astype(np.uint32)
        out = out.astype(np.float64)
        if a.get("normalized"):
            if kind == 5126:
                raise ValueError("Float accessor cannot be normalized")
            most = {5120: 127, 5121: 255, 5122: 32767, 5123: 65535, 5125: 4294967295}[kind]
            out = np.maximum(-1, out / most)
        if not np.isfinite(out).all():
            raise ValueError("Model contains non-finite numbers")
        return out

    def primitives(self):
        doc = self.doc
        active, visited = set(), set()
        output = []

        def visit(index, parent, depth=0):
            integer(index, "node index")
            if index in active or index in visited or depth > 128:
                raise ValueError("Cyclic or multiply-instanced replacement scene")
            node = self.entry("nodes", index)
            if "skin" in node and not self.skin_maps:
                raise ValueError("Skinned replacements require a rig-aware converter")
            active.add(index)
            visited.add(index)
            matrix = parent @ node_matrix(node)
            if "mesh" in node:
                mesh = self.entry("meshes", node["mesh"])
                for primitive in mesh.get("primitives", []):
                    if (primitive.get("mode", 4) != 4 or primitive.get("targets")
                            or primitive.get("extensions")):
                        raise ValueError("Replacement meshes must be triangles without morph targets")
                    attrs = {key: self.rows(value) for key, value in primitive["attributes"].items()}
                    if self.skin_maps and 'skin' in node:
                        from model_skin import influences
                        skin = integer(node.get('skin'), 'skin index')
                        if skin >= len(self.skin_maps):raise ValueError('Invalid vehicle skin reference')
                        attrs = influences(attrs, self.skin_maps[skin])
                    if "POSITION" not in attrs or attrs["POSITION"].shape[1] != 3:
                        raise ValueError("Mesh is missing three-component positions")
                    count = len(attrs["POSITION"])
                    if not 3 <= count <= 65535 or any(len(v) != count for v in attrs.values()):
                        raise ValueError("Geometry requires 3–65535 vertices and matching attribute counts")
                    points = attrs["POSITION"] @ matrix[:3, :3].T + matrix[:3, 3]
                    linear = matrix[:3, :3]
                    determinant = float(np.linalg.det(linear))
                    if abs(determinant) < 1e-12:
                        raise ValueError("Singular node transform")
                    # glTF Y-up -> native RAGE Z-up.
                    rotation = np.array([[1, 0, 0], [0, 0, -1], [0, 1, 0]])
                    attrs["POSITION"] = points @ rotation.T
                    if "NORMAL" in attrs:
                        if attrs["NORMAL"].shape[1] != 3:
                            raise ValueError("Invalid normal shape")
                        normals = attrs["NORMAL"] @ np.linalg.inv(linear) @ rotation.T
                        lengths = np.linalg.norm(normals, axis=1)
                        if np.any(lengths < 1e-10):
                            raise ValueError("Zero-length surface normal")
                        attrs["NORMAL"] = normals / lengths[:, None]
                    indices = (self.rows(primitive["indices"], "SCALAR", indices=True)
                               if "indices" in primitive else np.arange(count, dtype=np.uint32))
                    if len(indices) == 0 or len(indices) % 3 or len(indices) > 196605 or indices.max() >= count:
                        raise ValueError("Invalid or oversized triangle list")
                    if determinant < 0:
                        indices = indices.reshape(-1, 3)[:, [0, 2, 1]].ravel()
                    material = self.entry("materials", primitive["material"])
                    output.append({"name": node.get("name", mesh.get("name", "")),
                                   "material": material.get("name", ""),
                                   "attributes": attrs, "indices": indices})
            for child in node.get("children", []):
                visit(child, matrix, depth + 1)
            active.remove(index)

        scene = self.entry("scenes", doc.get("scene", 0))
        for root in scene.get("nodes", []):
            visit(root, np.eye(4))
        if not output:
            raise ValueError("Scene contains no triangle meshes")
        return output


def node_matrix(node):
    if "matrix" in node:
        if any(key in node for key in ("translation", "rotation", "scale")):
            raise ValueError("Node mixes matrix and TRS transforms")
        values = np.asarray(node["matrix"], dtype=float)
        if values.shape != (16,):
            raise ValueError("Invalid node matrix")
        out = values.reshape(4, 4).T
    else:
        translation = np.asarray(node.get("translation", [0, 0, 0]), dtype=float)
        scale = np.asarray(node.get("scale", [1, 1, 1]), dtype=float)
        q = np.asarray(node.get("rotation", [0, 0, 0, 1]), dtype=float)
        if translation.shape != (3,) or scale.shape != (3,) or q.shape != (4,) or not np.isfinite(q).all():
            raise ValueError("Invalid node transform")
        length = np.linalg.norm(q)
        if abs(length - 1) > 0.001:
            raise ValueError("Node rotation must be a unit quaternion")
        x, y, z, w = q / length
        out = np.eye(4)
        out[:3, :3] = np.array([
            [1 - 2*y*y - 2*z*z, 2*x*y - 2*z*w, 2*x*z + 2*y*w],
            [2*x*y + 2*z*w, 1 - 2*x*x - 2*z*z, 2*y*z - 2*x*w],
            [2*x*z - 2*y*w, 2*y*z + 2*x*w, 1 - 2*x*x - 2*y*y]]) * scale
        out[:3, 3] = translation
    if not np.isfinite(out).all() or not np.allclose(out[3], [0, 0, 0, 1], atol=1e-8):
        raise ValueError("Non-finite or non-affine node transform")
    return out
