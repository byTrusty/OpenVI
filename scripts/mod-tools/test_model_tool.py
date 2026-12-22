import json
import math
import os
import pathlib
import struct
import subprocess
import sys
import tempfile
import unittest

import numpy as np

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from model_source import Scene, local_file
from model_tool import replace, sp, SYS, GFX
from model_frames import encode_frame, decode_frame
from model_preserve import unchanged, restore_positions, restore_mask_colors, blender_byte_color_roundtrip
from model_streaming import update_boxes
from unittest.mock import patch
from vendor.model_geometry.position_buffer import encode_positions, decode_positions
from vendor.model_geometry.meshlet_buffer import encode_meshlets


def fixture(folder):
    folder = pathlib.Path(folder)
    system = bytearray(176)
    graphics = bytearray()

    def allocate(size):
        system.extend(bytes(-len(system) % 16))
        at = len(system)
        system.extend(bytes(size))
        return at

    def ptr(field, target):
        struct.pack_into("<Q", system, field, SYS + target)

    geo = allocate(80)
    struct.pack_into("<Q", system, geo + 48, 0x123456789abcde00)
    vb, ib = allocate(80), allocate(80)
    decl = allocate(320)
    # The holder immediately follows the single box: overwriting an extra
    # aggregate box here reproduced the real embedded-part regression.
    bounds = allocate(32)
    holder = allocate(16)
    model = allocate(64)
    geometry_array = allocate(8)
    materials = allocate(16)
    model_array = allocate(8)
    level = allocate(16)
    name = allocate(32)
    system[name:name + 14] = b"synthetic.#dr\0"
    ptr(168, name)
    ptr(80, level)
    ptr(level, model_array)
    struct.pack_into("<HH", system, level + 8, 1, 1)
    ptr(model_array, model)
    ptr(model + 8, geometry_array)
    struct.pack_into("<HH", system, model + 16, 1, 1)
    ptr(model + 24, bounds)
    ptr(model + 32, materials)
    ptr(geometry_array, geo)
    ptr(geo + 8, vb)
    ptr(geo + 64, holder)
    ptr(holder, ib)
    ptr(vb + 64, decl)
    points = [(0., 0., 0.), (1., 0., 0.), (0., 1., 0.)]
    quant, packed = encode_positions(points)
    blob = bytearray(128)
    blob[96:128] = quant
    original_normals = [encode_frame((0, 0, 1), (1, 0, 0, 1))] * 3
    streams = [(0, 0, 8, 16, 0x42, packed),
               (2, 4, 4, 41, 0x21, struct.pack("<3I", *original_normals)),
               (1, 24, 4, 28, 0x26, bytes([100, 50, 20, 180]) * 3),
               (3, 28, 8, 16, 0x42, struct.pack("<6f", 0, 0, 1, 0, 0, 1))]
    for slot, semantic, width, encoding, fmt, data in streams:
        at = len(blob)
        struct.pack_into("<I", blob, slot * 4, (at // 2) << 8 | fmt)
        struct.pack_into("<I", system, decl + semantic * 4, at)
        system[decl + 208 + semantic] = width
        system[decl + 260 + semantic] = encoding
        blob.extend(data)
    struct.pack_into("<I", system, decl + 312, (3 << 10) | (24 << 4))
    index = encode_meshlets(points, [0, 1, 2])
    for desc, kind, payload in [(vb, 9, blob), (ib, 8, index)]:
        at = len(graphics)
        struct.pack_into("<IHHI", system, desc + 8, len(payload) // 4, 4, kind, 0x1601 if kind == 9 else 0x1380)
        struct.pack_into("<Q", system, desc + 24, GFX + at)
        graphics.extend(payload)
    system.extend(bytes(-len(system) % 16))
    graphics.extend(bytes(-len(graphics) % 16))
    template = folder / "template.rsc8"
    template.write_bytes(struct.pack("<4I", 0x38435352, 0x1fb1, len(system) | 11, len(graphics) | 1) + system + graphics)
    metadata = {"name": "synthetic", "geometries": [{"vertex_buffer": 0, "index_buffer": 1, "record_off": geo + 8}],
                "buffers": [{"gfx_off": 0, "struct_off": vb}, {"struct_off": ib}],
                "models": [{"struct_off": model + 8, "geometries": [0], "shader_indices": [0]}],
                "shaders": [{"name_hash": "12345678"}]}
    meta = folder / "template.json"
    meta.write_text(json.dumps(metadata))
    return template, meta, {"holder": holder, "ib": ib, "vb": vb, "model": model, "bounds": bounds, "geo": geo}


def source(folder, *, gltf=False, cycle=False):
    folder = pathlib.Path(folder)
    data = bytearray()
    views, accessors = [], []

    def stream(values, width, kind=5126, normalized=False):
        data.extend(bytes(-len(data) % 4))
        raw = np.asarray(values, dtype={5126: "<f4", 5125: "<u4", 5121: "u1"}[kind]).tobytes()
        views.append({"buffer": 0, "byteOffset": len(data), "byteLength": len(raw)})
        accessors.append({"bufferView": len(views) - 1, "componentType": kind,
                          "count": len(values), "type": {1: "SCALAR", 2: "VEC2", 3: "VEC3", 4: "VEC4"}[width],
                          **({"normalized": True} if normalized else {})})
        data.extend(raw)
        return len(accessors) - 1

    # Four new vertices and two triangles, proving topology replacement, not a byte copy.
    positions = stream([(0, 0, 0), (2, 0, 0), (2, 0, -2), (0, 0, -2)], 3)
    normals = stream([(0, 1, 0)] * 4, 3)
    uv = stream([(0, 0), (1, 0), (1, 1), (0, 1)], 2)
    color = stream([(11, 22, 33, 44)] * 4, 4, 5121, True)
    indices = stream([0, 1, 2, 0, 2, 3], 1, 5125)
    doc = {"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
           "nodes": [{"name": "geom00_0", "mesh": 0, **({"children": [0]} if cycle else {})}],
           "meshes": [{"primitives": [{"attributes": {"POSITION": positions, "NORMAL": normals,
                                                       "TEXCOORD_0": uv, "_COLOR0": color}, "indices": indices, "material": 0}]}],
           "materials": [{"name": "shader00_12345678.001"}], "accessors": accessors,
           "bufferViews": views, "buffers": [{"byteLength": len(data)}]}
    if gltf:
        doc["buffers"][0]["uri"] = "geometry.bin"
        (folder / "geometry.bin").write_bytes(data)
        path = folder / "edit.gltf"
        path.write_text(json.dumps(doc))
    else:
        body = json.dumps(doc).encode()
        body += b" " * (-len(body) % 4)
        data.extend(bytes(-len(data) % 4))
        size = 28 + len(body) + len(data)
        path = folder / "edit.glb"
        path.write_bytes(struct.pack("<4sII", b"glTF", 2, size) + struct.pack("<I4s", len(body), b"JSON") +
                         body + struct.pack("<I4s", len(data), b"BIN\0") + data)
    return path


class ModelTests(unittest.TestCase):
    def test_drawable_version_matches_pinned_vise_reference_flags(self):
        system_flags, graphics_flags = 0x00005DAB, 0x00011D71
        self.assertEqual(((system_flags & 15) << 4) | (graphics_flags & 15), 0xB1)

    def test_frame_roundtrip_all_hemispheres_and_handedness(self):
        for normal in [(0, 0, 1), (0, 0, -1), (1, 0, 0), (0, 1, 0), (.6, 0, .8)]:
            first = np.cross(normal, (0, 1, 0) if abs(normal[1]) < .9 else (1, 0, 0)).astype(float)
            first /= np.linalg.norm(first)
            for handedness in [-1, 1]:
                n, tangent = decode_frame(encode_frame(normal, (*first, handedness)))
                self.assertGreater(np.dot(n, normal), .999)
                self.assertGreater(np.dot(tangent[:3], first), .999)
                self.assertEqual(tangent[3], handedness)

    def test_glb_and_external_gltf_produce_same_replacement_and_preserve_single_box_neighbor(self):
        outputs = []
        for external in (False, True):
            with tempfile.TemporaryDirectory() as folder:
                template, meta, fields = fixture(folder)
                model = source(folder, gltf=external)
                original = model.read_bytes()
                out = pathlib.Path(folder) / "result.zdr"
                report = replace(model, template, meta, out)
                self.assertEqual((report["meshes"], report["vertices"], report["triangles"]), (1, 4, 2))
                self.assertEqual(model.read_bytes(), original)
                data = out.read_bytes()
                outputs.append(data)
                size = struct.unpack_from("<I", data, 8)[0] & ~15
                system, graphics = data[16:16 + size], data[16 + size:]
                self.assertEqual(sp(system, fields["holder"]), fields["ib"])
                self.assertEqual(struct.unpack_from("<3f", system, fields["bounds"] + 16), (2, 2, 0))
                vb = fields["vb"]
                at = struct.unpack_from("<Q", system, vb + 24)[0] - GFX
                length = struct.unpack_from("<I", system, vb + 8)[0] * 4
                blob = graphics[at:at + length]
                points = decode_positions(blob, 0, len(blob), 4)
                self.assertTrue(np.allclose(points, [(0, 0, 0), (2, 0, 0), (2, 2, 0), (0, 2, 0)], atol=1e-4))
                color = (struct.unpack_from("<I", blob, 4)[0] >> 8) * 2
                self.assertEqual(blob[color:color + 16], bytes((11, 22, 33, 44)) * 4)
                with self.assertRaisesRegex(ValueError, "exists"):
                    replace(model, template, meta, out)
        self.assertEqual(*outputs)

    def test_unchanged_split_vertices_preserved_but_uv_mask_normal_and_winding_edits_detected(self):
        attrs = {"POSITION": np.array([(0., 0., 0.), (1., 0., 0.), (0., 1., 0.)]),
                 "NORMAL": np.array([(0., 0., 1.)] * 3),
                 "TEXCOORD_0": np.array([(0., 0.), (1., 0.), (0., 1.)]),
                 "_COLOR0": np.array([(1., 0., 0., 1.)] * 3)}
        baseline = {"positions": attrs["POSITION"].tolist(), "normals": attrs["NORMAL"].tolist(),
                    "uvs": [(3, attrs["TEXCOORD_0"].tolist())], "colors": [[255, 0, 0, 255]] * 3,
                    "indices": [0, 1, 2]}
        split = [2, 0, 1, 0]
        p = {"attributes": {k: v[split].copy() for k, v in attrs.items()}, "indices": np.array([3, 2, 0])}
        self.assertTrue(unchanged(baseline, p))
        for key in ("POSITION", "NORMAL", "TEXCOORD_0", "_COLOR0"):
            changed = {"attributes": {k: v.copy() for k, v in p["attributes"].items()}, "indices": p["indices"]}
            changed["attributes"][key][0, 0] += .1
            self.assertFalse(unchanged(baseline, changed), key)
        self.assertFalse(unchanged(baseline, {**p, "indices": np.array([0, 2, 3])}))
        # Preview round-trip restores only unchanged coordinates, not a moved vertex.
        actual = attrs["POSITION"] + .001
        given = {"POSITION": np.vstack([attrs["POSITION"], [2., 2., 2.]])}
        restored = restore_positions(baseline, given, actual)["POSITION"]
        np.testing.assert_array_equal(restored[:3], actual)
        np.testing.assert_array_equal(restored[3], [2, 2, 2])

    def test_preserve_shading_requires_original_topology_uvs_and_positions(self):
        attrs = {"POSITION": np.array([(0., 0., 0.), (1., 0., 0.), (0., 1., 0.)]),
                 "NORMAL": np.array([(0., 0., 1.)] * 3),
                 "TEXCOORD_0": np.array([(0., 0.), (1., 0.), (0., 1.)]),
                 "_COLOR0": np.array([(1., 0., 0., 1.)] * 3)}
        baseline = {"positions": attrs["POSITION"].tolist(), "normals": attrs["NORMAL"].tolist(),
                    "uvs": [(3, attrs["TEXCOORD_0"].tolist())], "colors": [[255, 0, 0, 255]] * 3,
                    "indices": [0, 1, 2]}
        changed = {k:v.copy() for k,v in attrs.items()}
        changed["NORMAL"][:] = (0., 1., 0.)
        changed["_COLOR0"][:] = (.3, .2, .8, 1.)
        primitive = {"attributes":changed,"indices":np.array([0, 1, 2])}
        self.assertTrue(unchanged(baseline, primitive, preserve_shading=True))
        self.assertFalse(unchanged(baseline, primitive))
        for key in ("POSITION", "TEXCOORD_0"):
            edited = {k:v.copy() for k,v in changed.items()}; edited[key][0,0] += .1
            self.assertFalse(unchanged(baseline, {**primitive,"attributes":edited}, preserve_shading=True))
        self.assertFalse(unchanged(baseline, {**primitive,"indices":np.array([0, 2, 1])}, preserve_shading=True))

    def test_exact_vertex_identity_wins_over_a_different_nearby_vertex(self):
        points = np.array([(0., 0., 0.), (.00001, 0., 0.), (0., 1., 0.)])
        baseline = {"positions": points.tolist(), "uvs": [], "indices": [0, 1, 2]}
        original = {"attributes": {"POSITION": points.copy()}, "indices": np.array([0, 1, 2])}
        self.assertTrue(unchanged(baseline, original))
        uncertain = points.copy(); uncertain[:2,0] = .000005
        self.assertFalse(unchanged(baseline, {**original,"attributes":{"POSITION":uncertain}}))

    def test_blender_color_storage_does_not_change_native_palette_bytes(self):
        colors = [[255, 9, 117, 100], [255, 51, 243, 255]]
        encoded = blender_byte_color_roundtrip(colors)
        self.assertEqual(encoded.tolist(), [[65535, 2333, 29911, 25700], [65535, 13209, 62650, 65535]])
        baseline = {"positions": [[0, 0, 0], [1, 0, 0]], "colors": colors, "uvs": []}
        attrs = {"POSITION": np.array([[1., 0, 0], [0, 0, 0], [2, 0, 0]]),
                 "COLOR_1": encoded[[1, 0, 1]] / 65535}
        result = restore_mask_colors(baseline, attrs)
        np.testing.assert_array_equal(np.rint(result["_COLOR0"] * 255), np.array(colors)[[1, 0, 1]])
        # Custom raw data is authoritative, including a deliberate change.
        custom = {**attrs, "_COLOR0": np.ones((3, 4))}
        self.assertIs(restore_mask_colors(baseline, custom), custom)
        edited = {**attrs, "COLOR_1": attrs["COLOR_1"].copy()}
        edited["COLOR_1"][0] = [.1, .2, .3, .4]
        np.testing.assert_array_equal(restore_mask_colors(baseline, edited)["_COLOR0"][0], edited["COLOR_1"][0])

    def test_preserved_native_buffers_and_unknown_word_are_byte_exact(self):
        with tempfile.TemporaryDirectory() as folder:
            template, meta, fields = fixture(folder)
            metadata = json.loads(meta.read_text())
            baseline = {"positions": [(0., 0., 0.), (1., 0., 0.), (0., 1., 0.)],
                        "normals": [(0., 0., 1.)] * 3, "uvs": [(3, [(0., 0.), (1., 0.), (0., 1.)])],
                        "colors": [[100, 50, 20, 180]] * 3, "indices": [0, 1, 2]}
            metadata["export_baseline"] = [baseline]
            meta.write_text(json.dumps(metadata))
            prim = {"name": "geom00_0", "material": "shader00_12345678",
                    "attributes": {"POSITION": np.array(baseline["positions"]), "NORMAL": np.array(baseline["normals"]),
                                   "TEXCOORD_0": np.array(baseline["uvs"][0][1]),
                                   "_COLOR0": np.array(baseline["colors"]) / 255}, "indices": np.array([0, 1, 2])}
            with patch("model_tool.Scene") as scene:
                scene.return_value.primitives.return_value = [prim]
                out = pathlib.Path(folder) / "preserved.zdr"
                report = replace("synthetic", template, meta, out)
            self.assertEqual(report["preservedMeshes"], 1)
            before, after = template.read_bytes(), out.read_bytes()
            bs, ns = (struct.unpack_from("<I", data, 8)[0] & ~15 for data in (before, after))
            self.assertEqual(before[16 + bs:], after[16 + ns:16 + ns + len(before) - 16 - bs])
            for field, size in ((fields["vb"], 80), (fields["ib"], 80), (fields["geo"], 80)):
                self.assertEqual(before[16 + field:16 + field + size], after[16 + field:16 + field + size])

    def test_streaming_bounds_rebuilt_without_guessing_density_or_touching_unchanged_envelopes(self):
        with tempfile.TemporaryDirectory() as folder:
            template, meta, fields = fixture(folder)
            data = template.read_bytes(); size = struct.unpack_from("<I", data, 8)[0] & ~15
            system = bytearray(data[16:16 + size]); info = json.loads(meta.read_text())
            def alloc(raw):
                at = len(system); system.extend(raw); return at
            table = alloc(bytes(80)); struct.pack_into("<Q", system, 176, SYS + table); system[184] = 3
            density = struct.pack("<4f", 7.25, 3.5, 0, 0)
            element = struct.pack("<20f", 0, 0, 0, 0, 1, 1, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0)
            rows = [(density, 4), (struct.pack("<HH", 0, 1), 1), (struct.pack("<HH", 0, 1), 1),
                    (struct.pack("<HH", 0, 2), 1), (element * 2, 2)]
            offsets = []
            for row, (raw, count) in enumerate(rows):
                at = alloc(raw); offsets.append(at)
                struct.pack_into("<QHHI", system, table + row * 16, SYS + at, count, count, 0)
            pts = np.array([(0., 0., 0.), (2., 2., 0.)])
            # An identical envelope must retain the original authoring boxes verbatim.
            original = bytes(system)
            self.assertEqual(update_boxes(system, {0}, info, {0: pts}, {0: pts}, sp), 0)
            self.assertEqual(bytes(system), original)
            self.assertEqual(update_boxes(system, {0}, info, {0: pts}, {}, sp), 1)
            self.assertEqual(bytes(system[offsets[0]:offsets[0] + 16]), density)
            self.assertEqual(struct.unpack_from("<HH", system, offsets[3]), (0, 1))
            self.assertEqual(struct.unpack_from("<HH", system, table + 72), (1, 1))
            self.assertEqual(struct.unpack_from("<3f", system, offsets[4] + 16), (2., 2., 0.))
            system[184] = 2
            with self.assertRaisesRegex(ValueError, "version"):
                update_boxes(system, {0}, info, {0: pts}, {}, sp)

    def test_source_rejects_path_escape_cycles_and_malformed_accessors(self):
        with tempfile.TemporaryDirectory() as folder:
            for path in ("../outside.bin", "https://example.com/a.bin", "%2e%2e/out.bin", "C:/a.bin"):
                with self.assertRaises(ValueError):
                    local_file(folder, path)
            with self.assertRaisesRegex(ValueError, "Cyclic"):
                Scene(source(folder, cycle=True)).primitives()
            scene = Scene(source(folder))
            scene.doc["accessors"][0]["count"] = 1000000
            with self.assertRaisesRegex(ValueError, "exceeds"):
                scene.primitives()

    def test_reuses_existing_material_only_within_original_shader_family(self):
        with tempfile.TemporaryDirectory() as folder:
            template,meta,fields=fixture(folder)
            info=json.loads(meta.read_text());info["shaders"].append({"name_hash":"12345678"});meta.write_text(json.dumps(info))
            model=source(folder,gltf=True);doc=json.loads(model.read_text());doc["materials"][0]["name"]="shader01_12345678";model.write_text(json.dumps(doc))
            out=pathlib.Path(folder)/"rebound.zdr";replace(model,template,meta,out)
            data=out.read_bytes();size=struct.unpack_from("<I",data,8)[0]&~15;system=data[16:16+size]
            table=sp(system,fields["model"]+32)
            self.assertEqual(struct.unpack_from("<H",system,table)[0],1)
            self.assertEqual(json.loads((pathlib.Path(folder)/"geometry-check.json").read_text())["geometries"][0]["shader"],1)
            info["shaders"][1]["name_hash"]="87654321";meta.write_text(json.dumps(info));doc["materials"][0]["name"]="shader01_87654321";model.write_text(json.dumps(doc))
            with self.assertRaisesRegex(ValueError,"compatible"):
                replace(model,template,meta,pathlib.Path(folder)/"refused.zdr")

    def test_bad_material_or_missing_geometry_leaves_no_output(self):
        with tempfile.TemporaryDirectory() as folder:
            template, meta, _ = fixture(folder)
            model = source(folder, gltf=True)
            doc = json.loads(model.read_text())
            doc["materials"][0]["name"] = "shader00_87654321"
            model.write_text(json.dumps(doc))
            out = pathlib.Path(folder) / "result.zdr"
            with self.assertRaisesRegex(ValueError, "binding"):
                replace(model, template, meta, out)
            self.assertFalse(out.exists())

    def test_selected_member_uses_native_shader_indices_and_ignores_other_roots(self):
        with tempfile.TemporaryDirectory() as folder:
            template, meta, parts = fixture(folder)
            info = json.loads(meta.read_text())
            info["selected_member"] = "synthetic_member"
            info["drawable_roots"] = [0]
            info["native_shader_indices"] = [5]
            meta.write_text(json.dumps(info))
            # Add a sibling root that the old name scanner would try to rebuild.
            raw = template.read_bytes()
            sys_len = struct.unpack_from("<I", raw, 8)[0] & ~15
            system = bytearray(raw[16:16+sys_len])
            sibling = len(system)
            system.extend(bytes(256))
            label = len(system)
            system.extend(b"sibling.#dr\0" + bytes(20))
            struct.pack_into("<Q", system, sibling+168, SYS+label)
            system.extend(bytes(-len(system)%16))
            raw = raw[:8]+struct.pack("<II",len(system)|11,(len(raw)-16-sys_len)|1)+system+raw[16+sys_len:]
            template.write_bytes(raw)
            model = source(folder)
            output = pathlib.Path(folder)/"result.zdr"
            replace(model,template,meta,output)
            converted = output.read_bytes()
            new_len = struct.unpack_from("<I",converted,8)[0]&~15
            new_system = converted[16:16+new_len]
            binding = sp(new_system,parts["model"]+32)
            self.assertEqual(struct.unpack_from("<H",new_system,binding)[0],5)
            self.assertEqual(new_system[sibling:sibling+256],system[sibling:sibling+256])
            checks = json.loads((pathlib.Path(folder)/"geometry-check.json").read_text())
            self.assertEqual(checks["geometries"][0]["shader"],5)

    @unittest.skipUnless(os.environ.get("OPENVI_TEXTURE_TOOL"), "packaged converter check")
    def test_packaged_model_converter(self):
        with tempfile.TemporaryDirectory() as folder:
            template, meta, _ = fixture(folder)
            model = source(folder)
            out = pathlib.Path(folder) / "result.zdr"
            run = subprocess.run([os.environ["OPENVI_TEXTURE_TOOL"], "--model", "--input", str(model),
                                  "--template", str(template), "--metadata", str(meta), "--output", str(out)],
                                 capture_output=True, text=True, timeout=60)
            self.assertEqual(run.returncode, 0, run.stderr)
            self.assertEqual(json.loads(run.stdout)["vertices"], 4)
            self.assertEqual(out.read_bytes()[:8], b"RSC8\xb1\x1f\0\0")


if __name__ == "__main__":
    unittest.main()
