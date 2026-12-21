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
The optional Windows setup includes VISE's core, proxy, Luau, VFS and texture plugins and its build/native profiles.
The texture plugin is rebuilt from the same pinned MIT source under scripts/mod-tools/native-textures, with
OpenVI modifications limited to explicit runner/game path configuration, startup diagnostics and its version label.
Original SDK headers, native texture/pool layouts and streaming logic are retained; source, license, provenance and
synthetic tests are included. Setup can retain the byte-matched original plugin as a non-loadable backup.
The public runner bundle is SHA-256 pinned in scripts/prepare-mod-tools.ps1. No game binaries or assets are included.

The frozen texture converter includes CPython 3.13 (PSF license), Pillow 12.1.1 (HPND and included component notices),
and NumPy 2.4.2 (BSD-3-Clause and included bundled-library notices). Their license texts are collected into the
distributed mod-tools/licenses directory. PyInstaller 6.19.0's GPL exception permits distributing the bootloader
with the converter; see https://pyinstaller.org/en/stable/license.html. VISE/Luau license texts accompany the setup files.
