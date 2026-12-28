# Development changelog

Based on OpenVI 0.31.0 by Théo BIET and contributors. Original release history remains in [CHANGELOG.md](CHANGELOG.md).

Development numbering continues through **0.32.99**, then advances to **0.33.0**. Substantial changes
advance the patch number and are pushed to main. Selected builds are tagged for release.

## 0.32.34 — Refreshed showcase and configured mod previews

- Final backup before the package importer overhaul. Exclude generated Python
  bytecode from converter resources and retire the superseded animation still.
- Compare canonical log paths in Windows tests so short and long user-directory
  names resolve consistently on hosted runners.
- Remove the retired Luau smoke test and its disabled command. Restrict PNG
  imports to the PNG decoder and keep the scripting plugin excluded.
- Match the release action's artifact search to the debug NSIS build.
  Preserve the original dependency versions for rollback. Review
  [the dependency audit](docs/dependency-audit.md) before using this version.

- Show a fixed-view marina comparison with Edit Mode off and on in the README,
  demonstrating original versus imported replacements directly in the Map.
  Preserve the user's README edits; conceal only readable edited personal numbers.
- Record the familiar README feature demos again in the actual 0.32.34 app:
  Explorer’s bench, the vehicle catalog and user-selected fitted Coquette, character outfits,
  the walking animation, weapon assembly, biker jacket and game text. Return to the
  original street, beach and inspection-layer camera locations. Use the user’s
  chosen coastal angle for the main fly-through; match original media cadence,
  trim idle holds and keep the pointer out of published captures.
- Add an animated workflow sequence showing the blue Trusty’s Marina replacement
  in OpenVI, the edited Buffalo6 with fitted wheels in Mod Viewer, then an actual
  game capture showing both. Keep private contact details obscured and exclude
  raw work captures from the repository and offline review package.
- Open supported HI/base vehicle imports as fitted configurations in Mod Viewer,
  retaining the original model/LOD inspection choice. Use the catalog’s existing
  configuration fitter with the imported body in a disposable resource bundle;
  preserve wheel names, configuration parts, texture/palette lookup and enabled
  texture overrides. Do not modify original archives or installed mod payloads.
  Configured previews currently require the game and session cache on the same
  drive. Lamp switching and damage are not simulated by the static preview.
- Resolve cached wheel identifiers against verified indexed model names before
  catalog assembly, so earlier catalogs no longer omit fitted wheels.
- Provide an offline HTML README review with the same animated media, light/dark
  and reading/wide controls. The app remains the focus; game footage is compact
  workflow proof. Document media provenance in `docs/media/README.md`.
- Validation: 125 formats tests, 19 mod-manager tests, strict formats Clippy,
  desktop build and visual
  checks of two Buffalo configurations (different fitted wheels/parts). Verify
  media decoding, local assets, links, privacy, formatting and patch whitespace.
  In-game light/damage validation and public release packaging remain separate.

## 0.32.33 — Mod packs, Explorer folders and named metadata (development)

- Repair metadata field and component naming with the credited MIT public metadata-name table, pinned
  by source commit. Check identifier spellings, keep field and struct namespaces separate and reject
  ambiguous matches. Community suggestions carry `~` and can be disabled. Show exact named/unknown
  field counts and an explicit Named fields only display filter; all source fields remain accessible.

- Add content-derived Explorer folders and display names for vehicle data: `Vehicles > Data >
  vehicles.data`, `handling.data`, and vehicle-specific configuration, appearance and lights. These are
  browsing aliases, not recovered archive paths. Breadcrumbs, archive tree expansion, Up and search
  preserve each original archive offset; unnamed resources remain accessible with their source IDs.
- Browse native metadata by record type and search car/part names. Resolve hash-typed references from
  verified names without treating physics values or flags as names; keep ambiguous and unresolved
  identifiers explicit. Source JSON/schema and hex views remain available. Game files and import
  targets are unchanged.

- Export an entire named Mod Viewer group as a versioned `.ovimod` ZIP containing its installed native
  assets and tiled texture overrides, display titles, order and enabled states. Files remain `.zdr`,
  `.zft`, `.zdd`, `.dgtex`, etc.; sharing requires no GLB conversion. Export includes the whole group
  when the list is filtered. Recipients need their own compatible game and configured runtime.
- Review every pack before import, including its native filenames, sizes and conflicts. Validate
  payload checksums, native resource headers, texture layouts and archive paths before installation.
  Retain existing mods on collision and roll back copied payloads if catalog commit fails. Never
  include loader binaries, scripts, source projects or original game archives in exported packs.
- Install packs as persistent catalog-backed groups with individually tracked enable/disable/remove
  controls. Preserve disabled states; optionally install the entire pack disabled. Game must be closed
  and Edit Mode enabled to install. Preview and export do not change installed game overrides.
- Show a virtual Mods folder alongside data and pack in Explorer, available outside Edit Mode. Group
  folders list actual native files; ungrouped imports have their own folders. Opening a file prompts
  for Edit Mode as needed, then selects its imported model or texture preview in Mod Viewer.
- Validation: 73 frontend tests, 200 native tests, type checks, lint and strict workspace Clippy pass.
  Native model and tiled texture round trips preserve payload bytes; transaction failure rolls back all
  copied files. Conflict tests retain existing imports and unrelated mods. The signed private installer
  is verified and installed; Explorer exposes Mods outside Edit Mode. Live pack installation into the
  personal runtime is deferred to avoid changing the user’s game test.
- Source update authorized for push. 0.32.20 was pushed separately; no release or tag. README and
  capture work is reserved for 0.32.34, with the public release planned as 0.32.35 after vehicle checks.

## 0.32.20 — Map mod previews and organized imports (development)

- In Edit Mode, the Map's world and bounded-area previews layer enabled, tracked model and texture
  replacements over existing placements. Turning Edit Mode off restores original previews. Refresh only
  affected model/texture users and in-flight requests; retain the camera, cells and unrelated loaded geometry.
- Keep preview overlays isolated from original archives, installed imports and shared model exports.
  Imported images use content identities so the map does not substitute their original stock textures.
  Asset files without map placements do not gain new placements; add-on registration remains unfinished.
- The world renderer composites native two-layer wall materials with their own UV sets and palette
  colours. Standard wall paint uses COLOR1.r and the next palette row indexed by COLOR1.a; retain the
  separate prop mask layout. Draw the second layer after its opaque base with depth bias, instead of
  flattening HD walls to the first grey layer. Keep shader-only texture bindings portable in mod previews.
- Increase the default window to 1480 x 860 and wrap the section tabs at narrower sizes so the Mod Viewer
  label remains accessible when Edit Mode is enabled.
- Organize the Mod Viewer with persistent named groups, bulk assignment, short display titles, group
  and item ordering, collapse controls and name/type sorting. Native filenames and load order are unchanged.
- Validation: 67 frontend and 190 native tests, type checks, lint and strict workspace Clippy pass.
  The isolated HD/LOD/SLOD plus texture-only billboard check restores original payloads exactly and
  reproduces imported payloads on repeated activation. UI checks confirm the warehouse edit in Map,
  original/Edit Mode switching, the visible Mod Viewer tab, and saved groups/titles across reinstall.
- Source update authorized for push. Buffalo lighting remains a live game validation task; mod-pack and
  Explorer work precede the README rewrite. No public release or tag.

## 0.32.19 — Preserve HD model composition on import (development)

- Keep original native buffers, shading and vertex colours on unchanged model geometry by default.
  Exact exported vertex/UV matches take priority over nearby seam candidates; ambiguous matches remain
  rejected. The import dialog provides an opt-out for intentional normal or vertex-colour edits.
- Reproduce the user-verified warehouse payload exactly: retain all 37 original non-roof surfaces and
  rebuild only the four edited roof meshes. The user confirmed the HD/LOD/SLOD combination stays blue
  with Trusty's artwork at every tested distance after updating VODKA. This verifies that combination,
  not every possible model or renderer configuration.
- Build the MIT-licensed VISE streaming adapter from pinned source with the bundled host ABI. Retain
  stock native resource dependency handles, normalize tagged streaming slots and reject foreign slots
  or invalid handles. Cover the dependency mapping and plugin ABI lifecycle with native checks.
- Before model imports, automatically upgrade only recognized older streaming adapters, retaining an
  original backup. Keep the already-tested compatible adapter and unrelated mods. Unknown versions or
  invalid bundle policies block setup instead of overwriting foreign plugins.
- Retain the Mod Viewer, texture-owner descriptions, material preview and experimental original-rig
  conversion work from 0.32.16–0.32.18. Vehicle lighting remains a separate live validation task.
- Source update only: no public release or tag. The 0.32.20 README showcase and captures are deferred.

## 0.32.18 — Imported material and texture preview repairs (development)

- Package every resolved native shader texture with its Materials panel path,
  including masks and palettes omitted by the GLB renderer. Preserve bindings and
  original resources; do not generate replacement palettes or material surfaces.
- Resolve texture owners against full selected geometry. Metadata-only drawable
  reads have no meshes; grouped drawables require their named member roots. Share
  a compressed reference index, verify actual bindings, invalidate obsolete misses
  and prioritize the model archive so mod cards do not repeatedly scan all archives.
- Display imported sign artwork bound to the secondary colour/dirt layer with UV1.
  Keep raw native masks, untouched materials and source exports intact. Existing
  embedded palette entries can supply valid new vertex keys without a new palette.
- Selecting a sidebar card no longer reloads the entire mod environment and
  restarts description discovery. All 0.32.15–0.32.17 UI changes are retained.
- Validation: 110 format tests, frontend type/lint checks and a local read-only
  audit of 17 installed mods, 11 texture overlays and both combined MID levels.
  In-game warehouse colour/streaming and vehicle lighting remain separate checks.

## 0.32.17 — Asset names in the mod list (development)

- Replace repeated texture hashes and technical payload summaries under mod filenames with the names
  of models that use the texture. Shared textures can list several verified users. Assets and scripts
  receive short descriptions; unresolved textures show their dimensions without repeating the hash.
- Resolve names from actual material bindings in imported native models and dictionary members,
  then batch unresolved textures through already-indexed model metadata. Unused sibling shaders are
  excluded. A small versioned metadata cache avoids repeated archive searches; no model payload cache
  is introduced. Lookup runs independently of mod management and previews.
- Apply the descriptions to both the manager and the Mod Viewer sidebar, and include asset names in
  filtering. Full compression, mip and key details remain available on hover. Catalog names, paths,
  enabled states, installed mods and original game archives are unchanged by this display feature.
- Includes all 0.32.16 vehicle-header and viewer fixes. No public release or tag.

### Live vehicle and warehouse regressions under investigation

- The first runtime vehicle test after the 0x62 header repair exposed door/body deformation and incorrect lamp appearance. Offline geometry tests did not establish native animation or lighting correctness. The general-purpose original-rig converter remains experimental.
- Personal diagnostic files restore missing meshlet transform-table data, include the trunk joint in optical section masks, and sample new rigid-part deformation records from the same original joint. Structural comparison retains the fitted positions, triangles, UVs, colours, shaders and skeleton. These repairs are staged/installed locally and still require a fresh game test; they are not yet integrated or game-verified exporter support.
- The personal warehouse HD override is temporarily an untouched native control with original roof lettering; edited distant dictionaries are retained to identify the HD transition. The dull/colourless warehouse rendering remains unresolved. Edited sources and rollback copies are retained. No public release.

## 0.32.16 — Imported mod viewer and original-rig vehicle conversion (development)

- Edit Mode stays highlighted and adds a Mod Viewer tab. Mod cards open imported native geometry with
  enabled texture replacements, keeping the filtered mod list on the left. Disable and Remove remain
  independent controls. Dictionary members and each model LOD can be selected in the viewer.
- Preview work uses a separate worker from mod management, cancels superseded requests and releases
  old WebGL contexts. Repeatedly selecting an entry retries it without blocking the manager.
- Original-rig vehicle GLB round trips retain native material references, collision, joints, weights,
  untouched buffers and opaque vertex channels. Verified translated light origins are supported;
  new bones and changed native bone orientations are rejected. MID resources retain both model levels.
- Fix the vehicle streaming header: FragmentStore requires RSC8 version 0x62, whereas static drawables
  use 0xB1. Earlier local Buffalo6 candidates incorrectly carried the static header and failed mount
  registration, leaving the low-detail vehicle visible up close. The converter now writes 0x62 and
  import validation rejects static-header .zft files. Native previews accept both verified types.
- Personal HI/MID files were repaired by changing only the three header bytes, with identical native
  payloads and rollback copies. A packaged HI conversion reproduces the repaired native file exactly.
  The full-detail warehouse candidate retains all 37 original non-roof geometry buffers and rebuilds
  only the four approved roof meshes. Distant dictionaries were not changed in this repair.
- Validation: 52 desktop and 108 format tests, strict workspace Clippy, and all 28 converter tests
  including the packaged converter passed. Personal native geometry passes independent validation.
  Corrected in-game appearance, light switching and warehouse distance transitions still need a fresh
  game session. No public release or tag. The existing animated README gallery is retained.

## 0.32.15 — Route grouped imports to their original dictionary stream (development)

- Corrects the 0.32.14 grouped importer: the first embedded drawable name is not the dictionary's streaming
  filename. It was written as a standalone `.zdr`; the live loader reported that file as an add-on instead
  of an intercepted dictionary replacement. The close-up LOD appearance is a live regression requiring retest.
- Resolves the original dictionary reference from declared unencrypted archetype metadata. Every named member
  must agree on one dictionary identity. Its name must match an embedded prefix or an indexed native parent
  (including its `_children` dictionary form) against that identity before installation.
  Writes the checked group as `<verified_dictionary>.zdd`, retaining all its members. Unknown or conflicting
  references are rejected instead of silently installing an unrelated standalone/add-on resource.
- Stores only the compact asset/dictionary reference index beside existing scan indexes, invalidated by archive
  size/time. Reads are bounded and identity fields are decoded without extension arrays; no model or texture payload
  cache is added. Original archives and their protected table of contents remain untouched.
- Real warehouse check: all 20 member references agree on `ky_41_str_slod_children`; the edited seven-mesh member
  passes independent geometry/material/sibling validation under that `.zdd` target. Rebuilding the user's edited
  source produces the exact same native payload as the previous file; the local tracked repair changes its name/type
  only, with rollback copies. The detailed models and existing texture overrides are retained. The subsequent
  live log confirms HD and dictionary mount interceptions, but the reported grey close-up building persists;
  the routing correction alone does not resolve that rendering regression.
- The farther SLOD also resolves its regional parent dictionary from indexed native names, verified against all
  member references. Its edited two-mesh roof passes independent validation while retaining the other 13 meshes
  and all 11 sibling dictionary members. Five personal HD/SLOD atlas overrides pass all 33 native mip levels;
  their original DDS headers and unrelated compressed blocks are retained. Personal artwork and game assets
  remain outside the repository and are tracked locally with rollback copies.
- Normal-detail billboard/cloth assets and the farther SLOD were exported separately for editing. Unsupported or
  unresolved texture references remain listed in their export manifests; no placeholder DDS payloads are invented.
- Reference: the pinned [VISE streaming documentation](https://github.com/letilav0/VISE/blob/9fea479fcf67e9f4b1d04b67640e50acb59873b8/plugins/vise-vfs/README.md)
  supports dictionary streaming with `.zdd`; the exporter previously chose the standalone drawable type.
- Regressions cover verified dictionary naming/type, missing references, ambiguous/conflicting members and
  unsupported reference forms and indexed parent dictionary identities. All 174 Rust and 62 frontend tests passed,
  with strict Clippy, lint, types and formatting. Built and independently verified the signed private installer;
  installed 0.32.15 locally and verified its executable against the build, leaving the app closed for the game test.
  The complete personal HD/SLOD set is enabled with catalog rollback copies. Live distance transitions, the
  persistent grey close-up building and reported door colouring remain unresolved pending further comparison.
  In-game README previews follow that verification.
  No public release or tag.

## 0.32.14 — Import a selected grouped LOD and retain its materials (development)

- Adds Import beside Export when one grouped member is selected. Carries its actual archive path, offset and
  member name through the Edit Mode confirmation and Mods dialog, avoiding ambiguous name-only lookup.
  The combined All models view continues to require an individual selection for replacement.
- Extends the existing static converter to edit a selected member inside its original native resource. Maps
  compact exported shader slots back to that member's native slots, keeps sibling geometry/materials/bounds,
  and updates only the selected drawable's validated bounds and texture-streaming structures.
- Independent validation requires original graphics bytes to remain intact, rejects changes to unrelated system
  bytes, verifies all member identities and checks sibling ownership, materials and bounds. Shared-geometry/buffer
  members and unsupported/rigged layouts are rejected. Original game files remain unchanged.
- Installs the checked containing resource under its original stream name in the separate mods workspace.
  Disable/Remove reverts the resource together. Existing overrides are retained and block another import;
  merging multiple edited members of the same resource remains unfinished. Raw native files cannot target one member.
- Corrects All models previews by combining individual member exports with separate material/texture tables,
  remapped glTF indices, member labels and a matching Materials report. Local origins remain combined; this
  does not infer world placements. Selected-member export names remain suitable for the existing Blender workflow.
- Read-only warehouse checks: seven meshes and 3,079 triangles round-trip unchanged. A 5 mm test geometry edit
  rebuilds one mesh, preserves six, updates one streaming-bounds entry and passes independent validation of all
  20 members. An unrelated-byte mutation is rejected. The combined view retains 43 member-owned material entries.
  All generated probe files are removed; no game assets or native layout guesses are committed.
- Synthetic checks cover separate member materials, texture/geometry index remapping, absent optional glTF fields,
  compact-to-native shader mappings and preserving sibling roots. All 170 Rust, 62 frontend and 18 packaged-converter
  tests passed, along with strict clippy, frontend lint, types and formatting. The packaged converter also passed the
  changed warehouse LOD probe. Built and independently verified the signed private 0.32.14 installer.
  Installed and reopened 0.32.14 locally; the application responds and its executable and converter match the build.
  Edited-user-LOD in-game testing remains pending. No public release or tag.

## 0.32.13 — Reduce map conversion work and unblock visible fallbacks (development)

- The 0.32.12 live marina test still showed long waits and missing ground/buildings. This update addresses
  full material PNG conversion and queue delays; complete scene loading still requires a live comparison.
- Supported static map models use geometry-only exports and bind their colour textures from the existing
  texture store. Native compressed blocks are reused where compatible; other colour images use the existing
  map compression path. Original transparency, vertex colours, fallback colours and texture identities are retained.
  Unsupported presets/materials use the full existing exporter. Explorer previews and exports keep their current path.
- Missing colour textures retain the normal exporter's model-average fallback, including repeated colour references
  and invisible decal fallbacks. No native resource layout or original game/mod file is changed.
- Delivers one model per response with four requests in flight. Visible LOD fallbacks and nearby detail take turns,
  ordered by distance within each group, so a large prop queue cannot starve coarse surfaces. Each completion starts
  the next request immediately; hidden/disposed scenes do not start new work. Repeated placements still share one model.
- Keeps rendering uncapped. No permanent extracted model/texture cache is introduced: intermediate files remain
  disposable, uploads retain their bounded memory queue and the map scene remains available during the session.
- Read-only real-asset probe: the warehouse export plus map bake took 0.93 seconds initially and 0.87 seconds warm,
  versus 3.11 seconds through full PNG export. Initial texture-store setup was measured separately. Ground-LOD and
  cloth probes also passed exact packed-geometry and texture-payload comparisons. These are individual assets,
  not complete scene timings; the generic probe removes its intermediate exports and commits no game data.
- Reference audit: [CodeWalker cache](https://github.com/dexyfex/CodeWalker/blob/master/CodeWalker.Core/Utils/Cache.cs)
  uses memory accounting and recency eviction; its [game-file cache](https://github.com/dexyfex/CodeWalker/blob/master/CodeWalker.Core/GameFiles/GameFileCache.cs)
  queues asset loads and selects active DLC map data. Reviewed as design references, without copying native GTA V
  layouts or assuming they describe GTA VI story states. DLC/story selection remains future work.
- Validation: 169 Rust tests and 62 frontend tests passed, together with strict clippy, frontend lint, types and
  formatting. Built and independently verified the signed private installer, installed 0.32.13 and reopened OpenVI.
  The installed executable and texture converter match the build. Full marina loading remains to be compared live.
  No public release or tag.

## 0.32.12 — Prioritize nearby map detail and reduce baking overhead (development)

- Prioritizes requested models by camera distance, removing the blanket distant-SLOD preference. Out-of-range
  children no longer enter the queue or hold up a visible LOD transition. A parent remains as fallback while
  required children load, and also when none of its children are in range. Draw-distance scaling is retained.
- Returns eight-model responses instead of waiting for forty models across five internal export batches;
  two requests may run concurrently. Independent scratch exports bypass the persistent-export index lock.
  Scratch files still disappear after each response; no permanent mesh or texture payload cache is added.
- Optimizes openvi-formats in development builds, including mesh packing, normal generation, resizing and BC
  compression. Existing decoder/dependency optimization remains in place. Normal file-explorer exports retain
  their existing path and behavior.
- Renames the map's Detail multiplier to Draw distance. Higher values load a larger area rather than sharpening
  textures. Updates sun shadows on streaming/placement, camera-position and lighting changes rather than every
  display frame; the existing shadow resolution remains unchanged.
- Read-only marina scheduling simulation: the first nearby LOD is reached after 8 requested models versus
  528 previously; total requested keys fall from 1,604 to 1,459. This models request order, not live load time.
- Synthetic 30,000-vertex/512-pixel texture fixture: mean bake time falls from about 274 ms to 13 ms on this
  machine (three runs each). This isolates baking and does not include archive reads or the complete map load.
- Regression tests cover distance priorities, scaled child ranges, fallback rendering, responsive small batches,
  disposed queues and scratch exports proceeding while the persistent index lock is held.
- Validation: 166 Rust tests and 59 frontend tests passed, along with strict clippy, lint, type checking and
  formatting. Built and independently verified the signed private 0.32.12 installer, installed it locally and
  reopened OpenVI. The installed application and converter match the build.
- Live marina timing and resource use still need comparison. Full material-texture PNG conversion remains a
  separate source of work; this change does not claim to eliminate it. No public release or tag.

## 0.32.11 — Retain the loaded map between tabs (development)

- Keeps the Map section's existing WebGL scene mounted when switching tabs or opening a model. The loaded
  world, geometry, textures, camera, selections and viewing settings stay in this application session.
  Other sections retain their existing React Activity behavior.
- Pauses the hidden map's animation loop and ignores movement keys; new world streaming rounds pause too.
  Existing in-flight requests may finish. Returning resumes the same scene, without releasing and rebuilding
  its backend world scope. Both the 3D world and the top-down map can pause their render loops.
- Changing game folders or closing OpenVI still disposes the scene. The existing session-storage cleanup
  removes generated previews on exit and recovers abandoned sessions after a crash. No permanent payload
  cache or full-game preload is added; normal distance-based streaming and memory eviction remain in place.
- Temporary inspection transforms keep their existing reset controls and remain unsaved to game/mod files.
- Future map work: preview tracked mod replacements at original placements, followed by placed add-ons.
  Story/DLC visibility selection and native DLC-package registration require separate format validation.
- Validation: all 54 frontend tests, lint, type checking and formatting passed. The pause/resume regressions
  cover retained scene data, duplicate loops, cancelled callbacks and final disposal. Built and independently
  verified the signed private installer, installed 0.32.11 and reopened the app. Manual map-tab timing remains
  to be checked in the new session. Existing backend tests cover exit cleanup and stale-session recovery.
- No public release or tag.

## 0.32.10 — Native normal-map preview convention (development)

- Corrects tangent-space normal handedness in the viewer for SixNG-generated models carrying native shader
  metadata. SixNG retains DirectX green in its PNGs; the glTF viewer expects the opposite convention. The
  correction composes with GLTFLoader's own missing-tangent adjustment and runs once per shared material.
- Regular GLBs, Blender re-exports, object-space normals and materials without native metadata retain their
  own convention. Original textures, exported texture bytes, native assets and installed mods are unchanged.
- Character audit: the inspected cs_lucia and player_story000_00 previews use different face meshes and
  colour/normal pairs. Both currently use generic skin/eye PBR materials with a fixed roughness of 0.8.
  The inspected poses have no animation; the view does not reproduce the game's full skin, eye, hair or
  cutscene facial rendering. The normal correction alone is not claimed to restore cutscene likeness.
- Synthetic regressions cover shared materials, repeated loading, both tangent cases, data texture preservation,
  unrelated GLBs, missing maps and object-space normals. Visual comparison remains necessary.
- Validation: all 51 frontend tests, lint, type checking and formatting passed. Built and independently
  verified the signed private installer, installed 0.32.10 locally and checked the installed application and
  converter against the build. No visual comparison is claimed; the character preview needs a fresh look.
- Source update only; no public release or tag.

## 0.32.9 — Verified metadata names and grouped model selection (development)

- Recovers a map metadata resource's own embedded block-descriptor name only when its self-name identifier
  agrees. Supports the observed inline and pool-string layouts, validates schema bounds and rejects ambiguous,
  malformed, unrelated or absent names. No guessed names, archive-table access or game-file writes.
- The one-time upgrade reuses existing scans, reads at most one 64 KiB system stream per candidate and records
  a small version/state marker. Large or incomplete records remain unnamed. Existing names, types, offsets and
  grouped member identities are preserved. Global search refreshes when names improve without archive changes.
- Local naming pass recovered 1,319 verified names from 177,967 bounded metadata candidates, increasing
  the indexed named-resource count from 281,159 to 282,478 without changing the original archive.
- Validation: 165 Rust tests, strict clippy, 47 frontend tests, lint, type checks and formatting passed.
  The packaged converter passed 17 tests; the separate dark-red native model passed independent read-back.
- Added a model-member selector to grouped previews. A selected member uses its own validated shader table,
  materials and exports. The warehouse SLOD example contains 20 named members. Combined local origins remain
  available with a warning about the legacy whole-group material-table limitation. Grouped native rebuilding
  is still unsupported, so grouped imports are disabled rather than promising a safe round trip.
- Allows a geometry to reuse another original native material only within the same shader family. Rewrites
  the known model shader-index field and independently checks the binding, while retaining shader and texture
  records. Synthetic tests cover compatible reuse and refusal across shader families.
- Prepared the user's separate dark-red warehouse Blender/GLB/native copies using the existing darker lettering
  material and palette. Only the two letter materials/colour attributes change in the known-working GLB;
  geometry and embedded texture image bytes are unchanged. Native positions, triangles, UVs, masks and bindings
  passed independent read-back. Personal model files are not included in the repository.
- Live 0.32.8 footage still shows close-range wall detail switching; it is not established whether the replacement,
  LOD/visibility data or the port's rendering causes it. The user also reports flashes on unmodified clothing.
  New-letter UV stretching is present in the Blender export. Neither issue is claimed fixed by this update.
- Built and independently verified the signed private 0.32.9 installer, installed it locally and checked the
  installed application and converter against the build. Enabled the dark-red warehouse replacement with the
  previous model saved beside the personal Blender exports; the banner override is unchanged and enabled.
  The new lettering colour still needs a live retest. Scripting remains excluded.
- No public release or tag. Source changes stay on main; user game/mod files remain separate.

## 0.32.8 — Native model round-trip fixes (source update, no public release)

- Moved LODs between Map and Interiors in the toolbar's map-related group.
- Includes the LOD browsing, session camera, native model importer and streaming-only manager work
  recorded below, plus the warehouse geometry/material-mask/streaming-bound corrections.
- Future substantial development updates advance the version and are pushed to main; new public
  releases remain paused at the user's request. This update uses the user's tracked version 0.32.8.
- Validation: 161 Rust tests, 16 packaged converter tests and strict clippy passed. The packaged
  GLB and external glTF paths produced byte-identical warehouse output, independently verified
  for 96,278 native vertices, 86,887 triangles, UVs, masks and unchanged native buffers.
- All 47 frontend tests, lint, type checks and formatting passed. Built and independently verified
  the signed 0.32.8 installer, installed it locally and updated the tracked warehouse mod. Both the
  corrected model and unchanged banner remain enabled; the scripting plugin remains excluded.
- The model has previously loaded in-game; the new close-range wall correction needs a live retest.
  The distant LOD and the user's letter-side UV mapping remain separate edits.

## 0.32.0 — LOD browsing and preview improvements (local development)

- Added LODs after Mining. Lists recovered LOD/SLOD model names, including members inside grouped resources;
  filters without extracting models, and opens a selected member with its own Materials and texture exports.
- Base-name Search all results also include named members recovered from every indexed model archive, with separate references to their real containing resources. Exact LOD-name searches route to LODs. Map Find its model resolves known grouped members rather than searching
  only parent resource names. Member previews use the existing validated selection path; native group rebuilding
  is still unfinished, so native replacement controls are not offered for grouped members.
- Explorer's sidebar now shows deduplicated material textures, including external references, separately from
  embedded textures. Open all materials opens the full model's Materials panel directly.
- Restores map camera position, altitude and view direction when returning during the current app session.
  Automatic camera state stays in memory; closing OpenVI clears it. Inspection object changes still reset.
- Removed the 512 MiB temporary-preview cutoff. Session cleanup and crash recovery remain in place.
- Local warehouse check: resolved ky_41_warehouse_lod from a grouped resource and exported its own seven-material
  preview. Its separate 512x1024 diffuse atlas uses key b1441cd9f74a904d and contains the original sign artwork.
  This atlas is absent from the high-detail warehouse's 41-material report; it needs a separate texture edit.

- Validation: 156 Rust tests and 47 frontend tests passed, with strict clippy, lint, types and formatting.
  Built and independently verified the signed Windows installer, then installed 0.32.0 locally. GUI checks
  confirmed the version, 18 base-name warehouse search results including seven recovered grouped members,
  the LOD's separate Materials panel, and map direction/coordinates retained after switching tabs.
- Next native model-import work covers both replacements and add-ons. Replacements use an original resource
  as a template and retain existing identities, definitions, handling and compatible rigs/collision;
  rebuild or replace collision/rig data only when edited geometry requires it. Add-ons additionally need
  their own registration and definitions. The static replacement implementation below is the first stage.

### Streaming and manager regression fixes (local development)

- Live test rejected the warehouse replacement at registration with an invalid streaming index and left the
  warehouse showing its distant model. Offline geometry checks had not validated the native resource version.
  Corrected the static drawable header from 0x41 to the 0xB1 contract in the pinned VISE 1.0.2.1 prop writer
  (default drawable flags 0x00005DAB / 0x00011D71). Old headers are rejected during conversion and activation.
- Microsoft Defender quarantined the bundled vise-luau.asi as Trojan:Script/Wacatac.B!ml. Its classification has
  not been independently resolved. It is excluded from this build; it is not restored or allowlisted.
  Streaming/texture setup no longer depends on Lua. Script imports are suspended pending review.
  The existing runtime Lua copy is parked with a non-loadable suffix while the game is closed.
- Missing or unreadable bundled components now lock new imports but leave tracked revert controls available.
  Disable/Enable requests carry an explicit target state, so a stale dialog cannot turn a failed disable retry
  into an enable. Synthetic regressions cover missing components, absent Lua and repeated Disable requests.
- The corrected warehouse was regenerated from the user's GLB and independently checked, installed and enabled
  at the user's request alongside the banner texture. Verified the repaired Mods dialog and runtime-readiness status show
  both entries enabled, with scripting unavailable. The flagged plugin remains quarantined; its runtime copy
  has a non-loadable suffix. Streaming-only packaging removes stale generated Lua copies as well.
- Validation: 161 Rust tests and 12 packaged converter tests passed, plus strict clippy, frontend lint/types
  and formatting. Independently verified the new installer signature before installation. The corrected
  model still requires a new live test; offline checks alone do not establish game compatibility.

### Warehouse round-trip corrections (local development)

- User's live test and runtime log confirmed that the corrected 0xB1 resource loads the Trusty's roof
  replacement alongside the banner override. Close-range wall colour/detail switching and new-letter
  side UV stretching were reported separately from the still-unmodified distant LOD.
- Recognizes unchanged exported surfaces despite Blender vertex splits/reordering, and retains their
  native buffers rather than re-encoding them. Retains the unknown geometry word at +0x30 instead of
  replacing it with an unvalidated FNV value. No shader/texture reference or dictionary changes.
- Reverses SixNG preview-position conversion only for unambiguously unchanged exported coordinates.
  Where only vertex order/splitting changed, retains the original quantizer and packed position values.
  Deliberately moved/new vertices retain the supplied positions.
- Recognizes measured Blender BYTE_COLOR sRGB8 / linear UNORM16 round trips against original material
  masks, restoring unambiguous original bytes. Naive rounding can otherwise change palette bytes
  (117 to 116, 243 to 244). Custom raw attributes and edited values remain authoritative.
- Repairs version-3 texture-streaming bounds only for changed geometry envelopes, using the validated
  enclosing-box layout. Preserves unaffected bounds and original texture-density values; the reference's
  density re-derivation rule does not validate for this resource, so no density formula is guessed.
- Independent native read-back now checks exported UVs and material-mask bytes as well as positions,
  triangles, material bindings and preserved buffers. Synthetic tests cover colour recovery, split/reordered
  vertices, changed UVs/masks/winding, original buffer retention and streaming-table compaction/refusals.
- Warehouse check: all 37 untouched sections retain exact original native position sets; only roof sections
  17, 18, 29 and 32 change streaming bounds. All four edited sections' UVs match the user's GLB exactly
  (maximum error zero), pointing to the Blender-side UV mapping for the new letters' stretched sides.
  Result: 96,278 native vertices, 86,887 triangles, 7,536,656 bytes; 15 complete native meshes preserved.
  Original archive files, the user's Blender sources and banner texture are unchanged.
- Live wall-flashing resolution still requires a new game test. The distant warehouse LOD is not modified.
  Included in source version 0.32.8; no new public release.

### Static model replacements (local development)

- Import now converts GLB or external glTF/BIN geometry into a stored native ZDR using the original standalone
  static drawable as a template. Retains original names, model grouping, shader bindings, texture references
  and collision. Geometry and shader names from the export are required; rigged/grouped rebuilding and new
  GLB add-on registration remain unfinished. Edited images use the existing Materials texture importer.
- Rebuilds quantized positions, triangle meshlets, normal/tangent frames, UVs, raw vertex masks, declarations
  and bounds. Preserves unexported varying attributes only where original vertices match locally;
  unsupported edits stop before installation. Covers the single-geometry bounds case with a regression test.
- Every converted vertex and triangle is independently decoded and compared before the reversible Mods installer
  accepts the result. Temporary templates and check files are removed after success or failure. Generated native
  assets use mods/stream/openvi and the existing disable, enable and remove controls.
- The warehouse GLB and external glTF produced byte-identical native output: 41 meshes, 96,355 vertices,
  86,887 triangles and 7,667,728 bytes. Shader bindings and embedded-part ownership passed independent checks.
- Validation: 158 Rust tests, 47 frontend tests and 11 packaged converter tests passed; strict clippy, frontend
  lint/types and formatting passed. Built, independently signature-checked and installed the private 0.32.0 update.
  Imported the user's GLB through the viewer, tested disable and enable, verified the installed bytes, and confirmed
  temporary staging cleanup. The existing texture override remains enabled. Live in-game geometry loading has
  not yet been confirmed. Nothing was pushed or published; public 0.31.2 remains unchanged.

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
