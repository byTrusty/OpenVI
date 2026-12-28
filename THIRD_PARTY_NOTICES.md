# Third-party notices

OpenVI is licensed under the GNU General Public License v3.0 only (see `LICENSE`). It links the libraries below.

## SixNG (`sixng-core`)

Format decoders for GTA VI files, linked by `crates/openvi-formats` (the only caller). <https://github.com/holdmysocks/SixNG>,
pinned to commit `e46a7f81053ced73e253cb693bde383efe86aa3f`, built without its `opus-decode` feature. Licensed
under the GNU General Public License v3.0 only. Its own notices (AMD addrlib, MIT) are in its
`THIRD_PARTY_NOTICES.md`.

`crates/openvi-engine`, OpenVI's own reader, follows what SixNG established of the formats (layouts, field hashes,
how the levels of detail are linked); it is under the same licence, and its authors are credited for that knowledge.

## bcpack-rs

Texture block decompression, a dependency of `sixng-core`. <https://github.com/Ahmet-Dedeler/bcpack-rs>, commit
`02a8c4e802800d55b55797a32dbfe8b16d7fc23f`. Licensed under `MIT OR Apache-2.0`; its notices (Microsoft
silicon-rans, MIT) are in its `THIRD_PARTY_NOTICES.md`.

## Other crates

The remaining Rust and npm dependencies are listed in `Cargo.lock` and `pnpm-lock.yaml`, each with its own licence.

## VISE import integration (0.31.2)

VISE v0.9.1 by letilav0, MIT License, copyright (c) 2026 letilav0.
Source: https://github.com/letilav0/VISE/tree/9fea479fcf67e9f4b1d04b67640e50acb59873b8
Three unmodified converter modules are retained under scripts/mod-tools/vendor with their LICENSE and provenance.
The optional Windows setup includes VISE's core, proxy, VFS and texture plugins and its build/native profiles.
It retains the Luau license but excludes the scripting plugin. The rebuilt VFS adapter's sources,
revisions and changes are recorded in `scripts/mod-tools/native-vfs/PROVENANCE.txt`.
The texture plugin is rebuilt from the same pinned MIT source under scripts/mod-tools/native-textures, with
OpenVI modifications limited to explicit runner/game path configuration, startup diagnostics and its version label.
Original SDK headers, native texture/pool layouts and streaming logic are retained; source, license, provenance and
synthetic tests are included. Setup can retain the byte-matched original plugin as a non-loadable backup.
The public runner bundle is SHA-256 pinned in scripts/prepare-mod-tools.ps1. No game binaries or assets are included.

The frozen texture converter includes CPython 3.13 (PSF license), Pillow 12.1.1 (HPND and included component notices),
and NumPy 2.4.2 (BSD-3-Clause and included bundled-library notices). Their license texts are collected into the
distributed mod-tools/licenses directory. PyInstaller 6.19.0's GPL exception permits distributing the bootloader
with the converter; see https://pyinstaller.org/en/stable/license.html. VISE/Luau license texts accompany the setup files.

## Native static model conversion (0.32.0 development)

Four unmodified geometry encoder modules by zexrox from Vehicle Forge, GPL-3.0-only, are kept in
scripts/mod-tools/vendor/model_geometry with exact provenance:
https://github.com/zexrox/vehicle-forge/tree/b015025e9e1057bbddd3b37552f83a1c23412faa/compiler

The meshlet encoder and OpenVI's packed normal/tangent frame implementation follow OpenRage's MIT-licensed code.
Copyright (c) 2026 OpenRage contributors. The full notice is retained beside the modules and in the bundled licenses.
Frame and native bounds layouts were cross-checked against OpenRage revision
5f5c0d5dd4e38c6938434a289377b9694ededafc, geometry_encode.rs, streams.rs, write/geometry/mod.rs and write/geometry/per_geometry/mod.rs.

VISE's MIT-licensed stream-prop drawable writer at 5f08670876891d680828b344b8e0f765ee5199f9
was reviewed as a reference for template-based loose RSC8 replacements. Its code is not copied.
No archive cryptography, executable processing, proprietary SDK material, native catalogs or game assets are bundled.

0.32.0 security review: the prebuilt VISE Lua plugin is excluded after Microsoft Defender quarantined the
bundled v0.9.1 file as Trojan:Script/Wacatac.B!ml. This project does not establish that the detection is a
false positive. Script import is suspended; streaming uses the separately bundled VFS and texture components.
The quarantined file is not restored or allowlisted. Existing credits and license notices remain.

Blender glTF import/export colour handling was reviewed as an interoperability reference:
https://github.com/KhronosGroup/glTF-Blender-IO/blob/main/addons/io_scene_gltf2/blender/imp/mesh.py
https://github.com/KhronosGroup/glTF-Blender-IO/blob/main/addons/io_scene_gltf2/blender/exp/primitive_attributes.py
No Blender code is copied. Original mask recovery recognizes measured, unambiguous
BYTE_COLOR sRGB8 / linear UNORM16 round trips against the selected native template.
