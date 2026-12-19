<div align="center">
  <img src="apps/desktop/app-icon.svg" width="96" alt="OpenVI" />
  <h1>OpenVI — Trusty’s Fork 0.31.1</h1>
  <p><strong>An unofficial, open-source explorer and data-mining toolkit for the files of RAGE-engine games, in the spirit of OpenIV.</strong></p>
  <p>Browse the folders and RPF9 archives of your own install, look inside them, and catalog what the game holds.</p>
  <p>A development fork of OpenVI 0.31.0 by Théo BIET and contributors.</p>
  <p><a href="https://github.com/TheoBIET/OpenVI">Original project</a> · <a href="DEVELOPMENT_CHANGELOG.md">Fork updates</a> · <a href="CHANGELOG.md">Upstream changelog</a> · <a href="https://github.com/byTrusty/OpenVI/issues">Issues</a></p>

[![License: GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-ff4f9a)](LICENSE)
[![Status: development fork](https://img.shields.io/badge/status-development%20fork-ff8a4c)](#what-this-fork-changes)
[![Built with Tauri 2](https://img.shields.io/badge/Tauri-2-2fd5c8)](https://v2.tauri.app)

</div>

<p align="center"><img src="docs/media/live-world.webp" width="860" alt="Flying over the city in OpenVI's 3D world: towers, canals, islands, mountains on the horizon" /></p>

> [!NOTE]
> This fork is under active development. The current work focuses on reliable texture exports, vehicle previews
> and temporary map inspection. Native texture importing, dictionary rebuilding and in-game mod streaming are
> still unfinished. Installed copies support signed updates from this fork; portable builds use manual downloads.

## What it is

OpenVI is a desktop file explorer for the files of games built on Rockstar's RAGE engine, in the tradition of OpenIV:
a folder tree on the left, a detailed list grouped by type on the right, and a path bar and filter on top. On top of
the explorer it builds a searchable index of the archives' contents, so you can find vehicles, weapons, missions and
assets the game never shows.

Upstream supports Windows, macOS and Linux. The changes in this fork have been built and tested on Windows.

| Game   | Support                                                |
| ------ | ------------------------------------------------------ |
| GTA VI | Archives (RPF9), as far as their data is not encrypted |
| GTA V  | Refer to OpenIV                                        |
| GTA IV | Refer to OpenIV                                        |
| RDR 2  | Refer to OpenIV                                        |

## What this fork changes

- **Texture exports:** full model exports include native material textures as DDS, including shader-layer images
  that the GLB does not use. Available formats, dimensions and validated mip data are preserved; unavailable data
  is reported in the export manifest.
- **Materials panel:** export textures without exporting the whole model. Choose PNG or DDS and all materials
  or one numbered material. Repeated hashes share one texture file and one manifest.
- **Vehicles:** catalog selections resolve the original high-detail models in `levels.rpf` by name or hash.
- **Map inspection:** press **T** for move, rotate, scale, hide and reset controls. These changes are temporary;
  reopening the map restores the original placements.
- **Storage:** world model intermediates are removed after each batch. Cell placements use IPC and texture uploads
  wait in memory. Other previews are removed when OpenVI closes, with recovery cleanup after a crash. Search
  indexes and catalogs remain available; exports stay in the folder you choose.
- **Standalone build:** the compiled frontend is included in the executable. No development server or console
  window is needed to use it.

Pending map texture uploads are capped at 128 MiB per view. A 512 MiB temporary-preview threshold stops subsequent
jobs; a single running job can temporarily exceed it. Close and reopen OpenVI to clear the preview session.

The latest checks passed **143 Rust tests and 42 frontend tests**, formatting, lint, types and the standalone build.
Live-game visual testing of the latest map and storage changes is still pending.

See [the development changelog](DEVELOPMENT_CHANGELOG.md) for fixes and known limitations.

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

| Work                                                                                   | Status                                        |
| -------------------------------------------------------------------------------------- | --------------------------------------------- |
| Upstream explorer, previews, catalogs, search and world viewer                         | Retained from OpenVI 0.31.0                   |
| Texture export fixes, complete material reference collection and portable GLB packages | Implemented, with unsupported data reported   |
| Vehicles catalog model lookup                                                          | Fixed                                         |
| Temporary world inspection controls and disposable previews                            | Implemented; latest live visual check pending |
| Import edited PNG/DDS and match original texture properties                            | Planned                                       |
| Texture dictionary replacement, addition, deletion and renaming                        | Planned                                       |
| Validated native dictionary rebuilding and saving                                      | Planned                                       |
| Separate mods workspace and a compatible in-game loading path                          | Under investigation                           |
| Story/DLC map versions, deeper model importing and LOD editing                         | Later                                         |

> [!NOTE]
> OpenVI skips the encrypted RPF9 table of contents. Resources are grouped by type, with names recovered where
> available from unencrypted data. Original archives are unchanged. An exported DDS or a DLL/ASI mods folder does
> not by itself establish a working native asset replacement path.

## How it works

```mermaid
flowchart LR
  install["Your game install<br/>(folders, archives)"] --> backend["Rust backend<br/>(Tauri commands)"]
  backend --> decoders["openvi-formats<br/>SixNG + OpenVI engine"]
  decoders --> index[("Metadata index<br/>SQLite + full-text search")]
  backend --> ui["React UI<br/>explorer, viewers, search"]
  index --> ui
  ui -->|export| out["glTF · PNG · DDS · JSON · CSV<br/>on your machine only"]
```

## Credits

**Théo BIET** created the original OpenVI project, developed with Claude Code. Its source, design and existing
features are the foundation of this fork. **byTrusty** maintains this continuation, with development assistance
from Codex. The original authors and third-party credits remain in place.

[Original OpenVI](https://github.com/TheoBIET/OpenVI) · [This fork](https://github.com/byTrusty/OpenVI) ·
[Third-party notices](THIRD_PARTY_NOTICES.md)

## Build from source

**Prerequisites**

- [Node.js](https://nodejs.org) 26.13 (see [`.nvmrc`](.nvmrc)) and [pnpm](https://pnpm.io) 12
- [Rust](https://rustup.rs) 1.90 or newer
- The [Tauri 2 system prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS

```sh
git clone https://github.com/byTrusty/OpenVI.git
cd OpenVI
pnpm install --frozen-lockfile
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
docs/media/            screenshots and clips from the original project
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
