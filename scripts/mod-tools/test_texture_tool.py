import pathlib
import struct
import subprocess
import os
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import texture_tool as tool
from PIL import Image


def dds(width=8, height=8, mips=4, fmt=72):
    head = bytearray(148)
    head[:4] = b"DDS "
    struct.pack_into("<I", head, 4, 124)
    struct.pack_into("<II", head, 12, height, width)
    struct.pack_into("<I", head, 28, mips)
    head[84:88] = b"DX10"
    struct.pack_into("<5I", head, 128, fmt, 3, 0, 1, 0)
    levels = []
    for i in range(mips):
        levels.append(bytes([i + 1]) * (max(1, (width + 3) // 4) * max(1, (height + 3) // 4) * tool.ttpf.element_bytes(fmt)))
        width, height = max(1, width // 2), max(1, height // 2)
    return bytes(head) + b"".join(levels), levels


class TextureTests(unittest.TestCase):
    def setUp(self):
        self.info = {"width": 8, "height": 8, "mips": 4, "format": 72}

    def test_dds_mips_are_preserved_byte_for_byte(self):
        data, levels = dds()
        self.assertEqual(tool.dds_levels(data, self.info), levels)

    def test_dds_rejects_truncation_arrays_and_mismatched_properties(self):
        data, _ = dds()
        for changed in (data[:-1], data + b"extra", dds(fmt=71)[0], dds(mips=1)[0]):
            with self.assertRaises(ValueError):
                tool.dds_levels(changed, self.info)
        array = bytearray(data)
        struct.pack_into("<I", array, 140, 2)
        with self.assertRaises(ValueError):
            tool.dds_levels(bytes(array), self.info)

    def test_png_does_not_silently_resize_or_discard_cutout_alpha(self):
        with tempfile.TemporaryDirectory() as folder:
            image = pathlib.Path(folder) / "edit.png"
            Image.new("RGBA", (8, 8), (255, 100, 20, 0)).save(image)
            record = struct.pack("<IIII", 7 | (7 << 14) | (3 << 28), (72 << 3) | (1 << 21), 1, 0)
            pool = {"path": str(pathlib.Path(folder) / "data/ttdb/test.ttpf"), "index_of": {1: 0}, "records": [record]}
            with mock.patch.object(tool, "find_pool", return_value=pool):
                with self.assertRaisesRegex(ValueError, "alpha"):
                    tool.convert(folder, image, "1", pathlib.Path(folder) / "edit.dgtex")
                Image.new("RGB", (4, 4)).save(image)
                with self.assertRaisesRegex(ValueError, "dimensions"):
                    tool.convert(folder, image, "1", pathlib.Path(folder) / "edit.dgtex")
                Image.new("RGB", (8, 8)).save(image, format="BMP")
                with self.assertRaises(OSError):
                    tool.convert(folder, image, "1", pathlib.Path(folder) / "edit.dgtex")

    def test_opaque_png_uses_original_descriptor_and_outputs_dgtx(self):
        with tempfile.TemporaryDirectory() as folder:
            image = pathlib.Path(folder) / "edit.png"
            Image.new("RGBA", (8, 8), (255, 100, 20, 255)).save(image)
            record = struct.pack("<IIII", 7 | (7 << 14) | (3 << 28), (72 << 3) | (1 << 21), 1, 0)
            pool = {"path": str(pathlib.Path(folder) / "data/ttdb/test.ttpf"), "index_of": {1: 0}, "records": [record], "chunks": []}
            out = pathlib.Path(folder) / "edit.dgtex"
            with mock.patch.object(tool, "find_pool", return_value=pool):
                report = tool.convert(folder, image, "1", out)
            self.assertEqual((report["width"], report["height"], report["format"], report["mips"]), (8, 8, 72, 4))
            data = out.read_bytes()
            self.assertEqual(data[:4], b"DGTX")
            self.assertEqual(struct.unpack_from("<II", data, 4), (2, 1))
            self.assertEqual(data[24:32], record[:8])

    @unittest.skipUnless(os.environ.get("OPENVI_TEXTURE_TOOL"), "Set OPENVI_TEXTURE_TOOL to test the packaged converter")
    def test_standalone_converter_reads_synthetic_pool_and_retains_dds_payload(self):
        with tempfile.TemporaryDirectory() as folder:
            game = pathlib.Path(folder) / "game"
            directory = game / "data/ttdb"
            directory.mkdir(parents=True)
            record = struct.pack("<IIII", 7 | (7 << 14) | (3 << 28), (72 << 3) | (1 << 21), 1, 0)
            pool = bytearray(1024)
            pool[:4] = b"RDS5"
            struct.pack_into("<IQ", pool, 4, 4, 0x10000)
            for i, (file_at, virtual_at) in enumerate(((0, 0), (0x1000, 0x1000), (0x2000, 0x2000), (0x8000, 0x10000))):
                struct.pack_into("<Q", pool, 16 + i * 8, file_at // 256 | ((virtual_at // 4096) << 30))
            pool[256:260] = b"ETPF"
            struct.pack_into("<III", pool, 260, 634, 1, 0x100)
            pool[272:288] = record
            struct.pack_into("<Q", pool, 288, 1)
            (directory / "test.ttpf").write_bytes(pool)
            source = pathlib.Path(folder) / "edit.dds"
            data, levels = dds()
            source.write_bytes(data)
            out = pathlib.Path(folder) / "edit.dgtex"
            variants = [(str(game), None), (str(game), str(directory / "test.ttpf"))]
            if os.name == "nt":
                prefix = "\\\\?\\"
                variants += [(str(game), prefix + str(directory / "test.ttpf")),
                             (prefix + str(game), str(directory / "test.ttpf")),
                             (str(game), str(directory / "test.ttpf").swapcase())]
            for index, (game_path, pool_path) in enumerate(variants):
                with self.subTest(game=game_path, pool=pool_path):
                    target = out.with_name(f"edit_{index}.dgtex")
                    args = [os.environ["OPENVI_TEXTURE_TOOL"], "--game", game_path, "--input", str(source), "--key", "0000000000000001", "--mips", "4", "--output", str(target)]
                    if pool_path:
                        args += ["--pool", pool_path]
                    result = subprocess.run(args, capture_output=True, text=True)
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertEqual((directory / "test.ttpf").read_bytes(), bytes(pool))
                    expected = tool.ttpf.Layout(8, 8, 4, 72, 65536).tiled(levels)
                    self.assertEqual(target.read_bytes()[512:], expected)
            outside = pathlib.Path(folder) / "other.ttpf"
            outside.write_bytes(pool)
            result = subprocess.run([os.environ["OPENVI_TEXTURE_TOOL"], "--game", str(game), "--pool", str(outside), "--input", str(source), "--key", "0000000000000001", "--output", str(out)], capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("outside the game folder", result.stderr)
            self.assertFalse(out.exists())





class WindowsPoolPathTests(unittest.TestCase):
    @unittest.skipUnless(os.name == "nt", "Windows path namespaces")
    def test_verbatim_paths_keep_containment_and_reject_sibling_folder(self):
        with tempfile.TemporaryDirectory() as folder:
            game = pathlib.Path(folder) / "game"
            pool = game / "data/ttdb/test.ttpf"
            pool.parent.mkdir(parents=True)
            pool.write_bytes(b"synthetic")
            neighbor = pathlib.Path(folder) / "game-other/test.ttpf"
            neighbor.parent.mkdir()
            neighbor.write_bytes(b"outside")
            prefix = "\\\\?\\"
            self.assertEqual(tool.resolved_path(prefix + str(pool)), tool.resolved_path(pool))
            self.assertTrue(tool.resolved_path(prefix + str(pool)).is_relative_to(tool.resolved_path(game)))
            self.assertTrue(tool.resolved_path(pool).is_relative_to(tool.resolved_path(prefix + str(game))))
            self.assertFalse(tool.resolved_path(prefix + str(neighbor)).is_relative_to(tool.resolved_path(game)))


if __name__ == "__main__":
    unittest.main()
