"""OpenVI's constrained adapter for VISE's MIT-licensed texture writer.

Reads pool directories only. Never opens a game file for writing. DDS imports retain
their compressed mip bytes; PNG imports match the original descriptor exactly.
"""
import argparse
import os
import json
import pathlib
import struct
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE / "vendor" / "stream-texture"))
import dgtex
import ttpf


def resolved_path(path, strict=True):
    """Compare resolved Windows paths consistently, including Rust's verbatim form."""
    resolved = pathlib.Path(path).resolve(strict=strict)
    if os.name == "nt":
        value = str(resolved)
        if value.startswith("\\\\?\\UNC\\"):
            value = "\\\\" + value[8:]
        elif value.startswith("\\\\?\\"):
            value = value[4:]
        resolved = pathlib.Path(value)
    return resolved


def dds_levels(data, info):
    if len(data) < 128 or data[:4] != b"DDS " or struct.unpack_from("<I", data, 4)[0] != 124:
        raise ValueError("Not a complete DDS header")
    h, w = struct.unpack_from("<II", data, 12)
    depth, mips = struct.unpack_from("<II", data, 24)
    caps2 = struct.unpack_from("<I", data, 112)[0]
    if depth > 1 or caps2:
        raise ValueError("Only single-surface 2D DDS textures are supported")
    fourcc = data[84:88]
    at = 128
    if fourcc == b"DX10":
        if len(data) < 148:
            raise ValueError("Truncated DDS DX10 header")
        fmt, dimension, misc, array, alpha = struct.unpack_from("<5I", data, 128)
        if dimension != 3 or misc & 4 or array != 1 or alpha & 7 == 2:
            raise ValueError("DDS arrays, cubemaps and premultiplied alpha are unsupported")
        at = 148
    else:
        fmt = {b"DXT1": 71, b"DXT5": 77, b"ATI1": 80, b"BC4U": 80,
               b"ATI2": 83, b"BC5U": 83, b"BC4S": 81, b"BC5S": 84}.get(fourcc)
        # Legacy DDS cannot express sRGB; retain the target's transfer function.
        if (fmt, info["format"]) in ((71, 72), (77, 78)):
            fmt = info["format"]
    if (w, h, max(1, mips), fmt) != (info["width"], info["height"], info["mips"], info["format"]):
        raise ValueError(f"DDS is {w}x{h}, format {fmt}, {max(1, mips)} mips; original requires {info['width']}x{info['height']}, format {info['format']}, {info['mips']} mips")
    levels = []
    for _ in range(max(1, mips)):
        count = max(1, (w + 3) // 4) * max(1, (h + 3) // 4) * ttpf.element_bytes(fmt)
        if at + count > len(data):
            raise ValueError("DDS mip chain is truncated")
        levels.append(data[at:at + count])
        at += count
        w, h = max(1, w // 2), max(1, h // 2)
    if at != len(data):
        raise ValueError("DDS has unexpected trailing data")
    return levels


def find_pool(game, key):
    root = resolved_path(game)
    directory = root / "data" / "ttdb"
    if not directory.is_dir():
        raise ValueError("Game folder has no data/ttdb texture stores")
    found = []
    for path in sorted(directory.rglob("*.ttpf")):
        if path.is_symlink() or not resolved_path(path).is_relative_to(root):
            continue
        try:
            pool = ttpf.read_pool_directory(path)
        except (OSError, ValueError):
            continue
        if key in pool["index_of"]:
            found.append(pool)
    if len(found) != 1:
        raise ValueError(f"Texture key found in {len(found)} readable stores; an unambiguous original is required")
    return found[0]


def convert(game, image, key_text, out, name=None, normal=False, pool_path=None, native_mips=None):
    key = int(key_text.removeprefix("0x"), 16)
    if not 0 <= key < (1 << 64):
        raise ValueError("Invalid 64-bit texture key")
    if pool_path:
        root = resolved_path(game)
        path = resolved_path(pool_path)
        if not path.is_relative_to(root):
            raise ValueError("Texture pool is outside the game folder")
        pool = ttpf.read_pool_directory(path)
    else:
        pool = find_pool(pathlib.Path(game), key)
    record = pool["records"][pool["index_of"][key]]
    info = ttpf.descriptor_fields(record)
    # Match OpenVI's pinned SixNG descriptor reader, not the upstream tool's
    # additive interpretation of unrelated low flag bits as mip count.
    a, b = struct.unpack_from("<II", record)
    kind, tile_mode = (b >> 20) & 15, (b >> 24) & 15
    if kind != 2 or ((b >> 10) & 1023) != 0 or tile_mode not in (0, 1, 2, 3):
        raise ValueError("Only supported plain 2D texture layouts can be imported")
    info["mips"] = native_mips if native_mips is not None else (1 if tile_mode == 1 and a >> 28 == 1 else (a >> 28) + 1)
    if info["depth"] != 1 or info["dimension"] != 1:
        raise ValueError("Only validated single-surface 2D texture stores are supported")
    if info["format"] not in ttpf.ELEMENT_BYTES or not 1 <= info["mips"] <= 15:
        raise ValueError("Unsupported original texture format or mip count")
    if max(info["width"], info["height"]) > 8192:
        raise ValueError("Texture exceeds the 8192 pixel import limit")
    tile = ttpf.tile_for_mode(info["mode"])
    layout = ttpf.Layout(info["width"], info["height"], info["mips"], info["format"], tile)
    source = pathlib.Path(image)
    if source.stat().st_size > 256 << 20:
        raise ValueError("Texture exceeds the 256 MiB import limit")
    if source.suffix.lower() == ".dds":
        levels = dds_levels(source.read_bytes(), info)
        raw = layout.tiled(levels)
    elif source.suffix.lower() == ".png":
        from PIL import Image
        with Image.open(source, formats=["PNG"]) as img:
            if img.size != (info["width"], info["height"]):
                raise ValueError(f"PNG must match the original {info['width']}x{info['height']} dimensions")
            if info["format"] in (71, 72) and img.convert("RGBA").getchannel("A").getextrema()[0] < 255:
                raise ValueError("BC1 PNG alpha encoding is not validated; import an edited BC1 DDS to retain cutout alpha")
        if info["format"] in (81, 84, 95, 96):
            raise ValueError("PNG encoding for signed/HDR formats is not validated; import matching DDS instead")
        # Retain the encoder's linear BC levels for independent native-decoder validation.
        levels = []
        original_tiled = ttpf.Layout.tiled
        def capture_levels(self, data):
            levels.extend(data)
            return original_tiled(self, data)
        ttpf.Layout.tiled = capture_levels
        try:
            *_, raw, layout = ttpf.encode_png(source, info["format"], info["mips"], tile, normal_map=normal)
        finally:
            ttpf.Layout.tiled = original_tiled
    else:
        raise ValueError("Choose PNG or DDS")
    relative = resolved_path(pool["path"], strict=False).relative_to(resolved_path(game))
    pool_rel = dgtex.pool_rel_from_path(pathlib.Path(pool["path"]), str(relative))
    actual_name = None
    action = dgtex.REPLACE
    if name:
        actual_name, key, _ = dgtex.allocate_add_name(name, pool, pool_rel)
        action = dgtex.ADD
    pieces = ttpf.template_pieces(pool, record, len(raw)) or ttpf.level_pieces(layout)
    if len(pieces) > 32:
        raise ValueError("Texture needs more than 32 data pieces")
    out = pathlib.Path(out)
    if out.exists():
        raise ValueError("Output already exists")
    dgtex.write_dgtex(out, action=action, key=key, record=record, align=tile,
                     pool_rel=pool_rel, data=raw, pieces=pieces)
    out.with_suffix(out.suffix + ".linear").write_bytes(b"".join(levels))
    return {**info, "key": f"{key:016x}", "name": actual_name, "pool": pool_rel,
            "formatName": ttpf.format_name(info["format"]), "action": "add" if name else "replace"}


def main():
    if "--model" in sys.argv:
        from model_tool import main as model_main
        return model_main()
    p = argparse.ArgumentParser()
    p.add_argument("--game", required=True)
    p.add_argument("--input", required=True)
    p.add_argument("--key", required=True)
    p.add_argument("--output", required=True)
    p.add_argument("--name")
    p.add_argument("--normal", action="store_true")
    p.add_argument("--pool")
    p.add_argument("--mips", type=int)
    a = p.parse_args()
    try:
        print(json.dumps(convert(a.game, a.input, a.key, a.output, a.name, a.normal, a.pool, a.mips)))
    except (ValueError, OSError, struct.error) as exc:
        print(str(exc), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
