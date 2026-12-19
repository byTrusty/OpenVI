# Development changelog

Based on OpenVI 0.31.0 by Théo BIET and contributors. Original release history remains in [CHANGELOG.md](CHANGELOG.md).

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
