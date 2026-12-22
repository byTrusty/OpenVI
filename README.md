<div align="center">
  <img src="apps/desktop/app-icon.svg" width="96" alt="OpenVI" />
  <h1>OpenVI — Trusty’s Fork</h1>
  <p><strong>Explore GTA VI assets, export their textures, and test texture edits in-game.</strong></p>
  <p>Built on OpenVI 0.31.0 by Théo BIET and contributors, with an OpenIV-inspired editing workflow.</p>
  <p><a href="https://github.com/byTrusty/OpenVI/releases">Releases</a> · <a href="#whats-new-in-0312">What’s new</a> · <a href="#edit-a-texture-and-test-it-in-game">Texture editing</a> · <a href="DEVELOPMENT_CHANGELOG.md">Development changelog</a> · <a href="https://github.com/TheoBIET/OpenVI">Original project</a></p>

[![License: GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-ff4f9a)](LICENSE)
[![Status: development fork](https://img.shields.io/badge/status-development%20fork-ff8a4c)](#roadmap)
[![Built with Tauri 2](https://img.shields.io/badge/Tauri-2-2fd5c8)](https://v2.tauri.app)

</div>

> [!NOTE]
> The latest published installer is **0.31.2**. The `main` source is **0.32.19 development**;
> no new release is being published yet. See the [development changelog](DEVELOPMENT_CHANGELOG.md)
> for source changes. **You must supply your own game installation. Game files and example mods are not
> included.** Texture replacement and a static GLB/glTF model replacement have been tested in-game;
> the warehouse HD/LOD/SLOD composition is now user-verified with blue walls and Trusty's artwork at all
> distances on the tested VODKA setup. Other imported assets still need their own in-game checks;
> add-on registration remains unfinished.

## In the development source: 0.32.19

- **Preserve working HD composition:** model imports keep original shading, colours and native buffers on
  unchanged geometry by default. Clear that option for intentional normal or vertex-colour edits. The warehouse
  conversion reproduces the game-tested file exactly: 37 original surfaces retained, four roof meshes rebuilt.
- **Compatible streaming dependencies:** bundle a reproducibly built VISE streaming adapter that retains stock
  resource dependencies. Model imports automatically migrate known older adapter versions with a backup;
  unknown plugins are left untouched and the already-tested compatible adapter is retained.
- **Less map conversion work:** supported static map models bind colour textures directly from the existing
  texture store, avoiding the full material PNG export. Unsupported materials use the existing converter.
  Individual model delivery and shared loading time for visible LOD fallbacks and nearby detail reduce queue delays.
  The map's **Draw distance** multiplier controls how much of the world loads; it does not increase texture resolution.
- **Native normal-map preview correction:** compensate for the game's DirectX normal-map convention when viewing
  SixNG-generated models. This corrects shading direction, without changing original texture bytes or game mods.
- **Verified metadata names:** recover embedded map names that agree with their own identifiers, with bounded
  reads and automatic refresh of existing indexes. Missing original names stay unidentified.
- **Grouped model selector:** choose an individual member of an SLOD/dictionary resource for its own preview,
  materials, exports and GLB/glTF replacement. Grouped imports use a dictionary stream name verified against unencrypted archetype metadata and the `.zdd` type; indexed native parent names are also checked for regional groups. Unknown identities are rejected. The combined preview retains each member’s own materials and texture report.
- **LODs beside Map and Interiors:** find named LOD members inside grouped resources and open their own materials.
- **Static model replacements:** import an edited GLB or glTF/BIN against its original static model or selected grouped LOD,
  retaining existing textures and collision. Compatible original materials can be reused within the same shader family. Imports remain in the reversible mods workspace.
- **Safer Blender round trips:** preserve unchanged native surfaces/positions and original material-mask bytes
  where they can be matched, and maintain validated texture-streaming bounds for edited geometry.
- **Session map scene:** switching tabs retains the loaded map, models, textures, camera and viewing settings.
  Rendering, movement input and new streaming work pause while the map is hidden. Closing OpenVI clears the
  session and its temporary preview files; no permanent model/texture cache is introduced.
- **Streaming-only setup:** scripting is suspended while the prebuilt Lua plugin is under security review.
  Missing components leave tracked Disable/Remove controls available.

Rigged-model rebuilding, GLB add-on registration, automatic collision rebuilding and whole-group GLB imports
are not yet supported. Grouped replacements retain the other members and are tracked/reverted as one native resource.
An existing override for that resource must be removed before a new import; merging multiple member edits is unfinished. Edited letter UVs still need to be mapped correctly in Blender. Existing imports must
be re-imported to use the updated converter; they are not modified automatically.

## Download and run

Download **OpenVI_0.31.2_x64-setup.exe** from [Releases](https://github.com/byTrusty/OpenVI/releases/tag/v0.31.2),
install it and open your own game folder. **Running the installed app does not require Node.js, Python, Rust or a
development server.** The interface and texture converter are bundled.

The tools listed under [Build from source](#build-from-source-developers-only) are for developers compiling OpenVI.

## What’s new in 0.31.2

| Feature                                 | What you can do                                                                                                                                                                         |
| --------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Edit Mode**                           | Click the shield button, mimmicking IV's style, read the warning and choose **Continue**. The toolbar stays highlighted as **Edit Mode** and adds a **Mod Viewer** tab. Click a mod card to open its imported preview, with the list kept on the left.                                 |
| **PNG / DDS importing**                 | Replace a texture from Materials using its original hash. Supported PNG imports match the original compression and regenerate mipmaps; DDS imports retain matching compressed mip data. |
| **A separate mods workspace**           | Detect an existing compatible runtime, connect it to your game folder and keep imported files separate from the originals.                                                              |
| **Tracked imports and revert controls** | See what OpenVI installed, then disable, enable or remove an import with 1 simple click. Restart the game to test the result.                                                           |
| **Import beside Export**                | Open the replacement dialog directly from a model viewer. Model replacement currently accepts already game-ready native files; Blender GLB/glTF conversion is unfinished.               |
| **Loader diagnostics**                  | Open the mods folder or VISE log from the manager, and refresh setup status with **Check**.                                                                                             |

Edit Mode starts **off** each session. While enabled, changes save automatically to the separate mods workspace.
**Exit Edit Mode** locks further editing; installed imports remain active until you disable or remove them.

## Inside the file explorer

<p align="center"><img src="docs/media/explorer.webp" width="1100" alt="OpenVI file explorer showing archive search results and an asset preview inside the application" /></p>

Browse archives, search for an asset and inspect its model and textures inside OpenVI. This file-explorer
screenshot is from the original OpenVI project, retained with credit. The new editing features are described above.
Assets shown in screenshots come from a separate game installation; they are not supplied with OpenVI.

## Edit a texture and test it in-game

1. **Find the asset.** Open your game folder, browse or search for the model, and open **Materials**.
2. **Export its textures.** Use **Export textures** for PNG or DDS. Choose all materials or one numbered material.
   Full model exports also include the available material textures as DDS.
3. **Edit the image.** Keep the original dimensions. For DDS, keep the original format and mip count too.
4. **Enable editing.** Close the game, click **Edit Mode**, then **Continue**. Open **Mods** and use
   **Set up / connect VISE** if setup needs attention. Select the actual runtime used by your launcher when needed.
5. **Import the replacement.** In Materials, choose **Import replacement** beside the texture hash and select
   the edited PNG or DDS. OpenVI checks it against the original texture properties before installing its mod copy.
6. **Test in-game.** Launch through your usual launcher and visit the asset. Use **Open VISE log** to check loader
   messages. A shared texture hash can affect several models, so check other uses of that texture too.

To revert, close the game, open **Mods**, and **Disable** or **Remove** the tracked import. Restart the game to
check the original appearance. Disable keeps the imported file available to re-enable later; Remove deletes
the OpenVI-managed copy. Source images and original game files are retained.

### What the Mods manager supports

- **Texture replacement:** PNG and DDS overrides through [VISE](https://github.com/letilav0/VISE). Missing or
  ambiguous source textures, mismatched dimensions and unsupported layouts or encodings are reported instead
  of guessing. PNG support does not cover signed/HDR formats or BC1 cutout alpha.
- **New texture entries:** use an original texture as a template and supply a new name. The resulting name/key
  is shown in the import list. A native model must reference the new key before it can appear in-game.
- **Native asset imports:** experimental loose, uncompressed RSC8 `.zdr`, `.zft`, `.ztd`, `.zdd`, `.zbn`,
  `.zmap`, `.ztyp` and `.zmt` files. OpenVI checks headers and section lengths, but complete internal validation,
  dependency packaging and add-on placement are unfinished. These imports have not yet been verified in-game.
- **Scripts:** trusted VISE `.luau` files and an optional script-loading test. VISE supplies this scripting
  environment. OpenVI does not install Kerosene, a mod menu or a native game-script editor.

The integration bundles **VISE v0.9.1 by letilav0 (MIT)**, pinned and checksum-checked, with a small texture-plugin
adaptation for the selected game path. Its supported game target is **1.0.2.1**. The converter and its dependencies
are included in the installer; end users do not need Python.

### Where your files go

Mods live beside the selected runtime, using existing compatible VISE folder settings where supported. If your
launcher installs its runtime under AppData, its mods workspace will be there too. The manager shows the actual paths.

| Import        | Default location relative to the runtime |
| ------------- | ---------------------------------------- |
| Textures      | `mods/textures/openvi`                   |
| Native assets | `mods/stream/openvi`                     |
| VISE scripts  | `scripts`                                |

Setup connects the selected game folder without copying archives or texture stores. It preserves unrelated mods
and configurations, reports conflicting loaders, and upgrades only the exact bundled original texture plugin,
keeping a non-loadable backup. One catalog tracks OpenVI imports; there is no JSON sidecar for every texture.

## More improvements in this fork

- **Complete material texture exports:** full model packages include available shader-layer textures even when
  the GLB does not use them. DDS preserves source formats, dimensions and validated mip data; PNG exports decoded
  pixels. Missing textures and unsupported data are recorded in the export manifest.
- **Texture-only exports:** change a sign or billboard without exporting its entire building. Repeated texture
  hashes share one file, with one manifest for the export.
- **Vehicle previews:** catalog selections resolve high-detail models in `levels.rpf` by name or hash, with a
  base-model fallback.
- **Temporary map inspection:** press **T** for move, rotate, scale, hide and reset controls. Reopening the map
  restores original placements; camera bookmarks do not save inspection edits. This will be cleaned up to work
  exactly like CodeWalker.
- **Disposable previews:** previews are cleaned up when OpenVI closes, with recovery cleanup after a crash.
  Search indexes and catalogs remain available, and exports stay in the folder you choose.
- **Standalone Windows app:** the frontend is included in the executable. Normal use needs no development server
  or console window. Installed copies support signed updates from this fork; portable builds use manual downloads.

<details>
<summary>Preview storage and development checks</summary>

World model intermediates are removed after each batch, cell placements use IPC, and texture uploads wait in
memory. Pending map uploads are capped at 128 MiB per view. Temporary previews have no fixed 512 MiB cutoff and are cleaned up when OpenVI closes.

The current checks passed **155 Rust tests, 42 frontend tests, six converter tests and three native texture test
programs**, plus strict lint, type checks, formatting, the Windows installer build and updater-signature verification.
Generated texture mips are independently checked against the native layout before import acceptance. See the
[development changelog](DEVELOPMENT_CHANGELOG.md) for the test history and known limitations.

</details>

OpenVI’s explorer, searchable archive index, catalogs, viewers and exports remain the foundation of the app.
The original project supports Windows, macOS and Linux; this fork’s import integration and recent builds have
been tested on Windows. OpenVI reads unencrypted game data and leaves encrypted blocks untouched.

## A look inside

Screenshots and clips from the original OpenVI project, retained with credit to its maintainer.

<table>
  <tr>
    <td width="50%"><img src="docs/media/explorer.webp" alt="The explorer inside levels.rpf: drawables by type, one previewed in 3D" /><br /><sub><b>Explorer</b>: the archives opened like folders, resources by type, a click previews.</sub></td>
    <td width="50%"><img src="docs/media/vehicle.gif" alt="A vehicle turning in the 3D view" /><br /><sub><b>Vehicles</b>: every car of the catalog in 3D, in any of its configurations.</sub></td>
  </tr>
  <tr>
    <td><img src="docs/media/vehicles.webp" alt="The vehicle catalog: name, make, handling, mass, configurations, colour" /><br /><sub><b>Vehicle catalog</b>: make, handling, mass, configurations; CSV and JSON export.</sub></td>
    <td><img src="docs/media/live-outfits.webp" alt="The outfit editor: slots, a character in 3D, palettes and the pieces that fit" /><br /><sub><b>Outfit editor</b>: 2,900 characters and ped models; swap pieces, tints, hair and body, export to Blender.</sub></td>
  </tr>
  <tr>
    <td><img src="docs/media/animation.gif" alt="A walk cycle played on a character" /><br /><sub><b>Animations</b>: 61,500 clip dictionaries, played on a character or its skeleton.</sub></td>
    <td><img src="docs/media/weapon.webp" alt="A rifle built from its parts" /><br /><sub><b>Weapons</b>: built from their parts (barrel, stock, magazine, sights…).</sub></td>
  </tr>
  <tr>
    <td><img src="docs/media/live-street.webp" alt="Moving down a street lined with palm trees in the 3D world" /><br /><sub><b>World</b>: the whole map in 3D, flown through freely, down to the street.</sub></td>
    <td><img src="docs/media/live-day.webp" alt="The city from dawn to night, its lights coming on" /><br /><sub><b>Weathers and hours</b>: the game's own 24 weathers, through the day; every light outdoors.</sub></td>
  </tr>
  <tr>
    <td><img src="docs/media/live-beach.webp" alt="Flying along the beach and the sea in the 3D world" /><br /><sub><b>Levels of detail</b>: the game's own, from the whole map down to a parasol.</sub></td>
    <td><img src="docs/media/live-layers.webp" alt="Roads and navigation mesh drawn over a crossroads" /><br /><sub><b>Layers</b>: roads, lights, collision and navigation mesh over the world.</sub></td>
  </tr>
  <tr>
    <td><img src="docs/media/clothes.webp" alt="The garment list with one jacket tried on a mannequin" /><br /><sub><b>Clothes</b>: 1,349 garments by slot and cut, tried on a mannequin.</sub></td>
    <td><img src="docs/media/text.webp" alt="A search through the game's text" /><br /><sub><b>Text</b>: 300,000 English strings searched as you type.</sub></td>
  </tr>
</table>

Also: cutscenes (1,240 scenes, played by their cast), the audio banks (played and saved), interiors, textures,
documents in a code editor, and glTF, PNG, CSV and JSON exports.

## Roadmap

| Work                                                                                   | Status                                                 |
| -------------------------------------------------------------------------------------- | ------------------------------------------------------ |
| Upstream explorer, previews, catalogs, search and world viewer                         | Retained from OpenVI 0.31.0                            |
| Texture export fixes, complete material reference collection and portable GLB packages | Implemented, with unsupported data reported            |
| Vehicles catalog model lookup                                                          | Fixed                                                  |
| Temporary world inspection controls and disposable previews                            | Implemented; latest live visual check pending          |
| Import edited PNG/DDS and match original texture properties                            | Warehouse sign verified in-game; other cases pending   |
| Native texture dictionary replacement, addition, deletion and renaming                 | Planned                                                |
| Validated native dictionary rebuilding and saving                                      | Planned                                                |
| Separate mods workspace and a compatible in-game loading path                          | Warehouse texture verified; native asset tests pending |
| Story/DLC map versions, deeper model importing and LOD editing                         | Later                                                  |

> [!NOTE]
> OpenVI skips the encrypted RPF9 table of contents. Resources are grouped by type, with names recovered where
> available from unencrypted data. Original archives are unchanged. An exported DDS or a DLL/ASI mods folder does
> not by itself establish a working native asset replacement path; this fork uses the separate VISE plugins for that purpose.

## How it works

```mermaid
flowchart LR
  install["Your game install<br/>(folders, archives)"] --> backend["Rust backend<br/>(Tauri commands)"]
  backend --> decoders["openvi-formats<br/>SixNG + OpenVI engine"]
  decoders --> index[("Metadata index<br/>SQLite + full-text search")]
  backend --> ui["React UI<br/>explorer, viewers, search"]
  index --> ui
  ui -->|export| out["glTF · PNG · DDS · JSON · CSV<br/>on your machine only"]
  ui -->|Edit Mode: import| mods["Separate mods workspace<br/>tracked imports + revert controls"]
  mods --> loader["VISE texture overrides<br/>warehouse sign verified in-game"]
```

## Credits

**Théo BIET** created the original OpenVI project, developed with Claude Code. Its source, design and existing
features are the foundation of this fork. **byTrusty** maintains this continuation, with development assistance
from Codex. The original authors and third-party credits remain in place.

[Original OpenVI](https://github.com/TheoBIET/OpenVI) · [This fork](https://github.com/byTrusty/OpenVI) ·
[Third-party notices](THIRD_PARTY_NOTICES.md)

## Build from source (developers only)

These requirements apply only when compiling OpenVI from source. They are not needed to run the Windows installer.

**Developer build requirements**

- [Node.js](https://nodejs.org) 26.13 (see [`.nvmrc`](.nvmrc)) and [pnpm](https://pnpm.io) 12
- [Rust](https://rustup.rs) 1.90 or newer
- The [Tauri 2 system prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS

```sh
git clone https://github.com/byTrusty/OpenVI.git
cd OpenVI
pnpm install --frozen-lockfile
# Windows: prepare the redistributable mod tools (Python is a build dependency only)
python -m pip install Pillow==12.1.1 numpy==2.4.2 pyinstaller==6.19.0 pyinstaller-hooks-contrib==2026.11
powershell -File scripts/prepare-mod-tools.ps1
pnpm --filter @openvi/desktop exec tauri build --debug --no-bundle
```

The standalone Windows executable is `target/debug/openvi.exe`. Portable builds leave automatic updates off.
The Windows release workflow enables updates for installers and requires the fork’s own signing-key secret.
For development with hot reload, use `pnpm dev`.

| Command                                                 | What it does                |
| ------------------------------------------------------- | --------------------------- |
| `pnpm format:check`                                     | Check formatting            |
| `pnpm lint` · `pnpm check-types` · `pnpm test`          | Check and test the frontend |
| `cargo fmt --all --check`                               | Check Rust formatting       |
| `cargo clippy --workspace --all-targets -- -D warnings` | Check Rust code             |
| `cargo test --workspace`                                | Run Rust tests              |

## Project layout

```text
apps/desktop/          the app
  src/                 React UI (explorer components, lib/)
  src-tauri/           Rust backend: Tauri commands, file system access
apps/site/             the GitHub Pages presentation page
packages/theme/        shared visual identity (fonts, colour tokens)
packages/typescript/   shared TypeScript configuration
docs/media/            original project gallery and fork test screenshots
```

## Contributing

Keep fixes focused, preserve existing functionality, and record changes in [the development changelog](DEVELOPMENT_CHANGELOG.md).
Game-format decoding goes through `crates/openvi-formats`, the only caller of `sixng-core`.
Use the existing theme tokens in `packages/theme/theme.css` and run the checks above before submitting code.

### Clean-room rules

Read unencrypted data only and skip encrypted blocks untouched. Do not add decryption code, keys, access-control
or anti-tamper bypasses, console SDK material, game files or extracted assets. Test fixtures must be synthetic.
Do not upload game content or commit exports, caches, dependencies or build outputs. Validate native layouts
before changing them. Future editing must use a separate, reversible mods workspace and leave original game
archives unchanged.

## Acknowledgements

OpenVI stands on the research of the GTA VI reverse-engineering community, in particular
[SixNG](https://github.com/holdmysocks/SixNG) (format decoders, OpenVI's core),
[bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs),
[GTA6-Asset-Info](https://github.com/TrinitronClient/GTA6-Asset-Info) and the list at
[awesome-gta6-reverse-engineering](https://github.com/Ahmet-Dedeler/awesome-gta6-reverse-engineering).
The explorer layout pays tribute to [OpenIV](https://openiv.com); OpenVI is not affiliated with it.

## License

OpenVI is free software under the [GNU General Public License v3.0 only](LICENSE). Retain the original credits
and [third-party notices](THIRD_PARTY_NOTICES.md), and provide the matching source when distributing builds.

OpenVI is an unofficial fan project, not affiliated with, endorsed by or sponsored by Rockstar Games, Take-Two
Interactive or the OpenIV team. Grand Theft Auto and related names are trademarks of their respective owners.
OpenVI ships no game files and decrypts nothing: it reads the unencrypted data of files you own, for interoperability
and research.
