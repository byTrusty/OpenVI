# Development changelog

Based on OpenVI 0.31.0 by Théo BIET and contributors. Original release history remains in [CHANGELOG.md](CHANGELOG.md).

## 0.31.2 — Edit Mode and VISE-backed imports

- Added a shield-style Edit Mode button in the toolbar and Import replacement in Materials, prefilled with the original texture key.
- Detects known Vodka runtimes and existing mod folders, with manual runtime selection. Matches bundled VISE
  v0.9.1 files before setup; conflicting proxy/loaders and texswap are retained and reported rather than overwritten.
- Bundles the MIT-licensed VISE core, Luau, VFS and texture plugins with pinned release checksum verification.
  Kerosene, a mod menu and proprietary game assets are not bundled. Existing loader configuration is retained.
- Imports edited PNG/DDS into DGTX v2 overrides in mods/textures/openvi. Reads only source texture-store directories;
  no game pools or archives are copied, cached, rebuilt or written. Shared texture keys affect every referencing asset.
- PNG encoding uses the original dimensions, format, mip count and tiling, and rejects mismatched dimensions,
  signed/HDR encoding and BC1 cutout alpha that the reviewed encoder cannot preserve. DDS keeps its compressed mip
  bytes and requires matching properties. Unsupported arrays/cubes/volumes and ambiguous keys are rejected.
- Supports new texture allocation using an original descriptor as a template; final names/keys are shown for
  native models to reference. This does not rebuild an embedded dictionary or edit model shader slots.
- Imports loose uncompressed RSC8 native assets into the stream/openvi subfolder. Checks header/section lengths
  and refuses duplicate filenames in existing stream mods. Internal resource validation, GLB/OBJ conversion,
  automatic model dependency packaging and add-on placement generation remain unfinished.
- Imports VISE Luau scripts and provides a loading-test script that only logs a message. Disable/remove controls
  change only OpenVI-managed copies; one catalog covers all imports. Originals and unrelated mods remain intact.
- Uses path/link checks, exclusive writes, rollback on catalog errors, an OS lock between OpenVI instances and
  a running-game guard. Setup/imports do not modify a live Vodka/Larp session. Runtime integration is Windows-only.
- Converter source is pinned to VISE v0.9.1 / 9fea479fcf67e9f4b1d04b67640e50acb59873b8 with MIT notice.
  The packaged converter includes its Python/Pillow/NumPy dependencies; end users do not need Python installed.
- Validation: 150 Rust tests, 42 frontend tests and five converter tests passed, plus strict clippy, frontend lint,
  types and formatting. The Windows installer was built, its updater signature independently verified, and 0.31.2
  installed locally. GUI checks covered runtime detection, fresh VISE setup, script import and disable/enable.
- The original warehouse-sign DDS and a PNG decoded from it passed conversion and native verification across all
  six mip levels. Found and corrected an upstream converter mip interpretation mismatch by using the pinned
  SixNG reader for import plans; every generated mip is checked against its address mapping before acceptance.
- Initial VISE setup was tested in the separate Vodka runner folder with the game closed. The user subsequently
  imported the warehouse sign; its first live test exposed a missing game-folder connection, described below.

- Follow-up: fixed the Windows verbatim-path mismatch between the Rust reader and frozen PNG/DDS converter.
  Extended and ordinary paths are normalized after resolution; real outside-folder paths remain rejected.
  Packaged tests cover the app-style --pool call, both prefix directions, mixed case and outside-folder refusal.
- Added Import immediately beside Export in single-model viewers. The dialog carries the viewed asset name;
  validated native files are copied under that replacement name, while GLB/glTF conversion remains explicitly
  unfinished and unsupported input is not installed. Added a regression check for source preservation.
- Added the exact VISE log location and an Open VISE log button in Mods, with an explicit not-created state.
  Americas Launcher console output is separate and is not treated as confirmation that VISE initialized.

- Reviewed the supplied Sollumz 2.9.1 exporter and vertex-buffer builder as technical references. Its model
  exporter uses szio.gta5 and delegates optional binary export to PyMateria; no addon was installed, proprietary
  dependency added, or GTA V binary layout assumed compatible with GTA VI. GLB/glTF native rebuilding is unfinished.

- Added the Edit Mode confirmation: changes save automatically to the separate mods folder. A session-only backend
  gate blocks setup, import, enable/disable and remove while editing is off. Existing import history stays visible;
  leaving Edit Mode locks editing without reverting installed imports. Reopening OpenVI starts with editing off.
- The toolbar opens only the confirmation before editing is enabled, then changes to Mods. The manager has one Exit Edit Mode control; no duplicate Enable button or nested warning window.
- Fixed Open VISE log and Open mods folder through backend commands limited to the selected runtime's fixed log
  and validated mods folder. The UI no longer requires unrestricted opener filesystem permissions.
- Diagnosed the first live texture test from vise.log: the plugin loaded the imported DGTX but stayed in standby
  because it only searched beside the runtime for game files. Built a minimal MIT VISE texture-plugin adaptation
  accepting explicit runner/game paths in an OpenVI-owned UTF-16 configuration. Native texture layouts and existing
  streaming logic remain unchanged. No game junction, archive copy or texture-store cache is created.
- Setup upgrades only the exact pinned original texture plugin, keeps a non-loadable backup, and preserves foreign
  plugins/configurations. Synthetic tests cover path configuration, custom plugin folders, edit gating, scoped log
  paths, safe migration and rollback. Validation: 155 Rust tests, 42 frontend tests, six converter tests and the
  three native texture test programs; strict lint/types/format checks passed. In-game rendering still needs retesting.

- Installed-app verification: Cancel left editing off; Continue changed the toolbar to Mods without opening the manager. Mods then opened the manager with no duplicate enable control. Setup connected the actual game directory and retained the original plugin; the import catalog, edited texture, proxy and VISE core matched their previous hashes. Open VISE log opened vise.log in Notepad without the earlier permission error. A fresh in-game render test remains pending.

- Live texture milestone (2026-12-20): the user confirmed Trusty's warehouse sign in a fresh in-game screenshot.
  VISE logged reads of replacement key 6018F1BA85AD06F6 and the matching maps texture-pool index/table override.
  The edited artwork remains visible to approximately 25-30 metres according to the user; the original returns
  farther away. Distant LOD/streamed texture-variant lookup remains a separate unresolved task, including the
  previously missing warehouse LOD model. This verifies this texture replacement, not native model conversion,
  all formats, add-on streaming or a completed disable/restart visual test.

- Reworked the GitHub README around the 0.31.2 interface and texture workflow: warning-first Edit Mode, Mods manager, tracked revert controls, texture-only export and log access. Uses an OpenVI file-explorer screenshot for the feature showcase and explicitly states that users supply their own game files; personal in-game edit imagery is excluded. Original gallery, credits and clean-room rules remain.

- Fixed README-only commits failing in GitHub Desktop when pnpm is unavailable. The commit hook now runs frontend formatting/lint only for supported frontend/configuration files; source push checks remain in place.

## Texture exports

- Corrected DDS header pitch, source-buffer bounds checks and missing-mip reporting.
- DDS keeps the original DXGI format and validated readable mip payloads. PNG exports decoded RGBA pixels.
- Full model exports include shader texture references as DDS, including textures absent from GLB image bindings.
- Repeated texture hashes are exported once; one manifest records material/slot references and original properties.
- Added texture-only export in Materials, with PNG/DDS and all-materials/numbered-material selection.
- Portable GLB packages include referenced shared images and retain Blender material bindings.
- Prevented filename collisions and unsafe Windows filenames.
- Missing references and unsupported array/cube/volume layouts are reported. Packed lower embedded mips are not guessed.
- The warehouse validation exported 174 PNGs or 172 DDS files; seven unique references remained unresolved and
  two multi-surface DDS layouts were unsupported. The cloth validation included the requested sign among 11 DDS
  textures, with one unique unresolved reference. Validation outputs stayed outside the repository.

## Vehicles and map inspection

- Vehicles resolve original high-detail resources by name or hash, with base-model fallback.
- Recovered vehicle names from newer scan indexes without rebuilding the catalog tables.
- Added the World T toolbar: move, rotate, scale, hide, reset selected and reset all.
- Inspection edits are temporary. Camera bookmarks do not save placement changes.
- Story/DLC map-version selection remains deferred.

## Preview storage

- Removed persistent world mesh and texture files. World intermediates are deleted after batches of eight.
- Map cell placements use IPC instead of writing JSON files.
- Each map opening creates fresh render data and an independent in-memory texture upload queue.
- Pending texture uploads are limited to 128 MiB per view and released when the view closes.
- Other previews use disposable sessions, removed on exit or recovered and cleaned after a crash on the next launch.
  Locks protect other running instances. Scan/catalog/name metadata remains; chosen export folders are retained.
- A 512 MiB preview threshold stops subsequent jobs. One running job can temporarily exceed it; export what is
  needed, then close and reopen OpenVI to clear the session.

## Builds and verification

- Built a standalone Windows development executable with the frontend embedded and no accompanying console window.
- Disabled automatic updates until fork-specific signed releases are configured.
- Verification: 143 Rust tests and 42 frontend tests passed, along with formatting, lint, types, clippy and the
  standalone build. Live-game visual testing of the newest map/storage changes is still pending.

## Importing and mod loading

- Investigated the supplied Kerosene source archive and the installed Vodka runtime's documented plugin path.
- DLL/ASI plugin loading does not establish a native texture/model replacement path. No loader was installed or modified.
- Native texture importing, dictionary rebuilding and in-game asset streaming are not implemented.
  Edited PNG files still need validated compression/mipmap handling and a compatible native writer/loading path.
- Original game files remain unchanged. No game assets or extracted data are included in the fork.

## Documentation cleanup

- Consolidated credits, build instructions and clean-room rules into README.md.
- Removed planning, handoff, agent and audit Markdown files. Kept both changelogs, third-party notices and LICENSE.

## 0.31.1 Windows package

- Updated the desktop status-bar version and matching package, Tauri and Rust metadata to 0.31.1.
- Prepared a standalone Windows x64 development executable and ZIP, with license, credits and matching source.
- The frontend is embedded; no Node installation or development server is needed to run the packaged application.
  Microsoft Edge WebView2 Runtime is required. Automatic updates remain disabled.
- Disabled updater bundle signing for this fork’s Windows packages; no upstream signing key is used.
- Replaced the upstream signing-dependent release workflow with a manual Windows build that prepares a draft GitHub release.

## Fork automatic updates

- Added a new fork-specific signing key and changed the update feed to byTrusty/OpenVI. The original author’s key is not used.
- The private key is stored outside the repository under restricted permissions and protected with Windows DPAPI.
- Installer builds enable the existing signed-update check and install/restart controls. Portable builds keep manual updates.
- The Windows release workflow signs installers and produces latest.json using the TAURI_SIGNING_PRIVATE_KEY repository secret.
- Publishing the initial release and configuring that secret still require authenticated GitHub access.
- Built separate portable/manual and installer/update-enabled packages. Verified the installer signature against the new public key using the existing standard verification library.
