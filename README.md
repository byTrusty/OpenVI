<div align="center">
  <img src="apps/desktop/app-icon.svg" width="88" alt="OpenVI" />
  <h1>OpenVI — Trusty’s Fork</h1>
  <p><strong>Explore GTA VI. Understand its assets. Make it your own.</strong></p>
  <p>An open-source GTA VI asset browser and editing workspace, built on OpenVI by Théo BIET and contributors.</p>
  <p><a href="https://github.com/byTrusty/OpenVI/releases">Download</a> · <a href="#inside-openvi">Explore the tools</a> · <a href="#new-in-03234">New in 0.32.34</a> · <a href="#your-first-edit">Make your first edit</a> · <a href="DEVELOPMENT_CHANGELOG.md">Changelog</a></p>

[![License: GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-ff4f9a)](LICENSE)
[![Release target: 0.32.34](https://img.shields.io/badge/release%20target-0.32.34-2fd5c8)](#new-in-03234)
[![Windows](https://img.shields.io/badge/Windows-desktop-9c7bff)](#get-started)

</div>

<p align="center"><img src="docs/media/live-world.webp" width="800" alt="Exploring the world in OpenVI’s 3D map viewer" /><br /><sub><b>One app. Never ending Opportunities.</b> Recorded in OpenVI 0.32.34.</sub></p>

OpenVI brings archives, models, textures, vehicle data and so much more into one desktop app. Find an asset,
inspect how it is built, export it for your editor, then preview a replacement in a separate mods workspace.
The familiar file-browser layout keeps the original asset and your edit within reach.

> [!NOTE]
> This README presents the **0.32.34 release target**. For available installers, use the
> [Releases page](https://github.com/byTrusty/OpenVI/releases); source and published builds may differ.
> Supply your own compatible game installation. OpenVI includes no game files or example mods.
> Import and in-game loading support are experimental and depend on the game/runtime build.

## Inside OpenVI

### Find the asset, then look closer

Browse archives as folders, search the indexed installation, or start with a catalog. Open a model in 3D,
orbit around it, choose a level of detail and inspect its material textures. Export a model for Blender or
take just the texture you need for a sign, garment or livery.

<table>
  <tr>
    <td width="50%"><img src="docs/media/explorer.webp" alt="OpenVI Explorer with archive resources and a 3D asset preview" /><br /><sub><b>Explorer & search</b> · Browse resources, find names and inspect assets without leaving the app.</sub></td>
    <td width="50%"><img src="docs/media/vehicle.gif" alt="A vehicle rotating inside OpenVI’s 3D viewer" /><br /><sub><b>Vehicles</b> · Open the catalog, explore configurations and inspect a vehicle in 3D.</sub></td>
  </tr>
  <tr>
    <td><img src="docs/media/live-outfits.webp" alt="OpenVI character outfit editor with clothing slots and tint controls" /><br /><sub><b>Characters & outfits</b> · Assemble an outfit, swap pieces and explore palettes before exporting.</sub></td>
    <td><img src="docs/media/animation.gif" alt="An animation playing on a character inside OpenVI" /><br /><sub><b>Animations</b> · Play clips on a character or skeleton and inspect their movement.</sub></td>
  </tr>
  <tr>
    <td><img src="docs/media/weapon.webp" alt="A weapon assembled from individual parts in OpenVI" /><br /><sub><b>Weapons</b> · Inspect assemblies and their barrels, stocks, magazines and other parts.</sub></td>
    <td><img src="docs/media/clothes.webp" alt="A garment previewed on OpenVI’s mannequin" /><br /><sub><b>Clothes</b> · Browse garments by slot and cut, then preview them on a mannequin.</sub></td>
  </tr>
  <tr>
    <td><img src="docs/media/vehicles.webp" alt="OpenVI’s searchable catalog of named vehicles" /><br /><sub><b>Vehicle catalog</b> · Find cars by name, compare their data and open a fitted configuration.</sub></td>
    <td><img src="docs/media/text.webp" alt="Searching Vice City strings in OpenVI’s game text browser" /><br /><sub><b>Game text</b> · Search dialogue and labels, inspect their source and copy a string.</sub></td>
  </tr>
</table>

### Maps - a Codewalker Tribute

Fly through the world, inspect a neighborhood or open an interior. Change time and weather, inspect
LODs, and enable layers for roads, lights, collision and navigation. The map stays loaded when you switch
tabs, so you can inspect an asset and return to where you left off.

<table>
  <tr>
    <td width="50%"><img src="docs/media/live-street.webp" alt="Inspecting a palm-lined street in OpenVI’s world viewer" /><br /><sub><b>World viewer</b> · Move from a broad view to individual streets and placed models.</sub></td>
    <td width="50%"><img src="docs/media/live-day.webp" alt="OpenVI’s world changing through different hours of the day" /><br /><sub><b>Time & weather</b> · Explore the scene under the game’s lighting conditions.</sub></td>
  </tr>
  <tr>
    <td><img src="docs/media/live-beach.webp" alt="A beach and coastline loading at different levels of detail in OpenVI" /><br /><sub><b>Levels of detail</b> · Inspect distant models and named members of grouped resources.</sub></td>
    <td><img src="docs/media/live-layers.webp" alt="Road and navigation overlays displayed on OpenVI’s map" /><br /><sub><b>Inspection layers</b> · See the data that shapes the world beneath its visible geometry.</sub></td>
  </tr>
</table>

There is more to explore: searchable game text, audio-bank playback and export, cutscene previews,
shader inspection, metadata documents and archive mining. Save pictures or record a 3D view directly
from the viewer toolbar.

<sub>The familiar OpenVI showcase, recorded again in 0.32.34: real app captures, with the same
feature demos and world locations. See [media notes](docs/media/README.md) for capture details.</sub>

The Map can preview enabled, tracked model and texture replacements at existing placements in Edit Mode.
Toggle Edit Mode to compare the original marina with your replacement in the same view. Check model and
texture changes directly in OpenVI, without starting the game for each visual check.

<p align="center"><img src="docs/media/marina-edit-mode.webp" width="1100" alt="The same marina map view switching from the original Brian’s warehouse with Edit Mode off to the imported Trusty’s warehouse with Edit Mode on" /><br /><sub><b>Toggle Edit Mode. See your changes in place.</b> Original assets and enabled replacements, compared directly in OpenVI.</sub></p>

Leaving Edit Mode returns the Map preview to the original assets. It does not disable installed imports
or add map placements. Final in-game behavior still needs its own test.

## New in 0.32.34

This release brings the recent editing and browsing work together in one workflow.

### A workspace for your mods

**Edit Mode** highlights the toolbar and opens access to the **Mod Viewer**. Click an import to see its
replacement while the list stays on the left. Group related files, give them useful display titles, arrange
their order and find the edit you want without searching through a wall of hashes.

- **Preview replacements:** open imported models and textures; where a texture’s model is known, inspect it on that model.
- **Preview a fitted vehicle:** select a configuration for a supported HI/base vehicle replacement, with its wheels and parts assembled around the imported body. Native model/LOD choices remain available for inspection.
- **Keep projects together:** organize a building’s model, LODs and sign textures in a named group.
- **Share a group:** click the package icon at the right of a group heading to export its native `.ovimod` pack. Use **Import pack** to review files and conflicts before installing one.
- **Stay in Explorer:** a virtual **Mods** folder exposes your groups alongside the game folders.
- **Revert an edit:** disable, enable or remove a tracked import. Original game archives remain unchanged.

<p align="center"><img src="docs/media/mod-viewer.webp" width="1100" alt="OpenVI’s organized Mod Viewer with named project groups and the edited Buffalo6 assembled with wheels and a low factory spoiler" /><br /><sub>Groups, fitted previews and native pack export in the same workspace.</sub></p>

Packs contain the group’s native replacement files, display titles, order and enabled states. They do not
bundle the game or loader. Recipients need their own compatible installation and runtime.

### Vehicle data you can navigate

Content-derived folders give metadata a place in Explorer: **Vehicles → Data → handling.data**, or a
vehicle’s own configuration, appearance and light data. Clickable breadcrumbs and search retain access
to the original resource identifiers.

<p align="center"><img src="docs/media/metadata-browser.webp" width="1100" alt="OpenVI browsing vehicle metadata by named records, with readable fields and explicit unknown-field counts" /><br /><sub>Find a record by name, read recognized fields and switch to the complete source when you need it.</sub></p>

The record browser resolves known vehicle and component names, marks community suggestions with **~**,
and shows how much remains unknown. **Named fields only** reduces clutter without deleting source data.
Raw JSON, schema and hex views remain available. These folders and filenames are browsing aliases;
they do not claim to reconstruct the original archive hierarchy. Metadata inspection is read-only.

### A fuller editing loop

Export a model and its available textures, edit externally, then import supported GLB/glTF changes
against the original model. Static models, selected grouped LOD members and supported original-rig
vehicle round trips retain existing native data where possible. Texture edits are imported separately. Configured vehicle previews currently require the game and preview cache on the same drive.

| Work with         | What OpenVI provides                                                                                                        |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------- |
| Textures          | Material-level PNG/DDS export; compatible PNG imports regenerate mips, and matching DDS imports retain compressed mip data. |
| Models            | 3D and material inspection, GLB/glTF export and supported replacement workflows against the original asset.                 |
| Grouped resources | Select an individual named member for preview, materials, export and supported replacement.                                 |
| Vehicle metadata  | Search records, resolve known identifiers and inspect the complete source or schema.                                        |
| Installed edits   | Imported previews, named groups, native packs and tracked enable/disable/remove controls.                                   |

## From OpenVI to the game

<p align="center"><img src="docs/media/workflow-proof.webp" width="1100" alt="OpenVI 0.32.34 previews the blue Trusty’s Marina warehouse and the edited Buffalo6, followed by an actual game capture showing both replacements" /><br /><sub><b>Preview it. Replace it. See it in game.</b> Blue Trusty’s Marina and the fitted Buffalo6 in OpenVI, then both edits in an actual game capture.</sub></p>

The final shot is an actual capture from a separate game installation. The marina replacements have been tested
in game; the Buffalo6 is a model-edit example with lighting still under validation.
The examples demonstrate the workflow and are not included with OpenVI. The vehicle preview does not
simulate the game’s lamp switching or damage, and some native shader appearances differ.

## Get started

1. Download the Windows installer from [Releases](https://github.com/byTrusty/OpenVI/releases).
2. Install OpenVI and open your game folder.
3. Run **Index** for installation-wide search. Browse while it builds, or start with a catalog.
4. Open an asset, orbit its 3D preview and use **Materials** to inspect its textures.

The installed Windows app includes its interface and converter. **You do not need Node.js, Rust, Python
or a development server to use it.** This fork’s recent builds and import integration are tested on Windows;
the original project also supports macOS and Linux.

## Your first edit

### Replace a texture

1. Find the model and open **Materials**. Export the texture as PNG or DDS.
2. Edit it in your image editor, preserving dimensions. For DDS, also preserve its format and mip count.
3. Close the game. Enable **Edit Mode** and connect the compatible runtime your launcher actually uses.
4. Choose **Import replacement** beside the original texture, then select your edited file.
5. Open it in **Mod Viewer**, then restart the game through your usual launcher to test it.

OpenVI checks the replacement against the original texture. A shared texture can affect several models;
inspect its other uses too. Use **Disable** to keep an edit available for later, or **Remove** to delete only
the managed mod copy. Restart the game after changing installed overrides.

### Replace a model

Export the original asset or selected grouped member, edit it in Blender or another glTF editor, then use
**Import** against that original. Keep native geometry/material names and, for supported vehicle round
trips, the original joint names and all required LODs together. Keep preservation of unchanged native
data enabled unless you intentionally need to change it. Import edited textures separately.

**Replacement support does not imply add-on support.** New map placement, GLB add-on registration,
automatic collision rebuilding, new vehicle joints and whole-group GLB replacement remain unfinished
or unsupported. Grouped edits retain sibling members and are tracked as one native resource; merging
multiple independent member edits is not yet supported. A successful preview still needs its own game test.

<details>
<summary><b>Runtime, file locations and current limits</b></summary>

The Windows integration uses [VISE by letilav0](https://github.com/letilav0/VISE) (MIT), with pinned
components and a compatible streaming adapter. Loading is build-specific; consult setup status and
the VISE log for your installation. Script loading is currently unavailable while its plugin is under review.

The manager shows the actual selected runtime and mod paths. By default, managed textures live in
`mods/textures/openvi` and native assets in `mods/stream/openvi`, relative to that runtime. Existing
compatible runtime folder settings may change those locations. OpenVI retains unrelated mods.

PNG import does not cover every native encoding, including signed/HDR formats and BC1 cutout alpha.
Unsupported or ambiguous layouts are reported. Native asset header checks do not guarantee complete
internal or in-game correctness. Model previews approximate native shaders and may differ from the game.

Preview files are temporary and cleaned up when OpenVI closes. Your chosen exports, search indexes
and installed mods are retained. OpenVI does not install a mod menu or change launcher settings.

</details>

## Build from source

These requirements are for developers compiling OpenVI, not users of the installer.

- Node.js 26.13 (see [`.nvmrc`](.nvmrc)) and pnpm 12
- Rust 1.90 or newer and the [Tauri 2 system prerequisites](https://v2.tauri.app/start/prerequisites/)
- Python for preparing the bundled Windows conversion tools

```sh
git clone https://github.com/byTrusty/OpenVI.git
cd OpenVI
pnpm install --frozen-lockfile
# Windows: prepare redistributable conversion tools
python -m pip install Pillow==12.1.1 numpy==2.4.2 pyinstaller==6.19.0 pyinstaller-hooks-contrib==2026.11
powershell -File scripts/prepare-mod-tools.ps1
pnpm --filter @openvi/desktop exec tauri build --debug --no-bundle
```

The executable is `target/debug/openvi.exe`. Use `pnpm dev` for hot reload. Portable builds use manual
downloads; installer updates require this fork’s signing configuration.

| Command                                                 | Purpose         |
| ------------------------------------------------------- | --------------- |
| `pnpm format:check`                                     | Formatting      |
| `pnpm lint` · `pnpm check-types` · `pnpm test`          | Frontend checks |
| `cargo fmt --all --check`                               | Rust formatting |
| `cargo clippy --workspace --all-targets -- -D warnings` | Rust lint       |
| `cargo test --workspace`                                | Native tests    |

See [DEVELOPMENT_CHANGELOG.md](DEVELOPMENT_CHANGELOG.md) for implementation details and validation history.

## Contributing and credits

**Théo BIET and contributors** created the original [OpenVI](https://github.com/TheoBIET/OpenVI), developed
with Claude Code. Its browser, viewers, catalogs, design and world tools are the foundation of this fork.
**byTrusty** maintains this continuation, with development assistance from Codex.

OpenVI builds on [SixNG](https://github.com/holdmysocks/SixNG),
[bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs),
[GTA6-Asset-Info](https://github.com/TrinitronClient/GTA6-Asset-Info),
[VISE](https://github.com/letilav0/VISE) and community format research. Metadata naming includes the
credited MIT [gta6-name-recovery table](https://github.com/asm512/gta6-name-recovery).
See [third-party notices](THIRD_PARTY_NOTICES.md) for licenses and attribution.
The familiar browser layout pays tribute to [OpenIV](https://openiv.com).

Keep contributions focused, preserve existing functionality and record changes in the development
changelog. Read unencrypted data only; leave encrypted blocks untouched. Do not contribute decryption
code, keys, access-control bypasses, console SDK material, game files, extracted assets, caches or build
outputs. Fixtures must be synthetic, and edits must leave original archives unchanged.

## License

OpenVI is free software under [GPL-3.0-only](LICENSE). Preserve credits and notices, and provide matching
source when distributing builds. It is an unofficial fan project, unaffiliated with Rockstar Games,
Take-Two Interactive or the OpenIV team. Grand Theft Auto and related names belong to their respective
owners. OpenVI ships no game files and decrypts nothing.
