# OpenVI 0.32.34 dependency review

This Windows rollback build retains its original dependency versions. Use trusted input only.
Registry checks identify published advisories. They do not certify binaries or prove that
an advisory is reachable in OpenVI.

## What the app uses

- Tauri provides the desktop shell. Dialog selects files, opener reveals files and the mods
  folder or log, updater checks the byTrusty release feed, and process restarts after an update.
  The original application identifier preserves existing settings. The fork has its own public update key.
- React renders the interface, Three.js renders previews, Monaco displays text and code,
  and the theme supplies fonts and styles. The site and its static icons build separately.
- The formats crate still calls the pinned SixNG decoder, which pulls in bcpack and
  texture2ddecoder. The index uses bundled SQLite. Tauri and HTTP dependencies use
  Tokio, which uses Mio. Removing the latter crates would break the dependency graph.
- The converter packages CPython, Pillow and NumPy. PyInstaller and its hooks build the
  converter. The VISE download is checked against a fixed SHA-256. The setup file list
  includes the proxy, core, two profiles, VFS and texture adapters, and licenses.
  The original texture plugin is retained outside the plugins directory for comparison.
  The quarantined scripting plugin and old smoke test are excluded. No menu or input
  plugin is supplied. See [third-party notices](../THIRD_PARTY_NOTICES.md).
- GitHub Actions handles checkout, pnpm, Node, Python, Rust, caching, Tauri and Pages.
  The release job has repository write access for drafts. Action tags can move.
  CI and Pages do not receive the updater key.

## Checks and outstanding findings

The review covered the two lockfiles, public Git dependencies, the four pinned Python
packages, embedded runtime resources, Tauri permissions and the workflow references.
Recheck with `pnpm audit`, OSV and `cargo tree --locked --target x86_64-pc-windows-msvc`.
The Windows tree differs from the full cross-platform lockfile.

- Seven npm advisories applied to Monaco's DOMPurify 3.4.15, including
  [GHSA-hrxw-jjj6-2g2j](https://github.com/advisories/GHSA-hrxw-jjj6-2g2j).
- OSV reported serde_json 1.0.154 (RUSTSEC-2026-0649, 0650, 0659) and Pillow 12.1.1.
  Restricting the first image open to PNG narrows input exposure. Upgrade both libraries.
- Paste is an unmaintained compile-time dependency of texture2ddecoder via SixNG.
  Other lockfile findings involve glib, zbus, chrono, proc-macro-error and the zvariant
  family outside the Windows desktop tree. Review those before publishing other targets.
- Source and manifest review cannot establish the safety of third-party native components.
  Keep foreign runtime files in place and leave unknown loaders under manual control.
