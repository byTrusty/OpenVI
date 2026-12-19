# Changelog

Each version is a git tag (`vX.Y.Z`); while OpenVI is 0.x, a feature bumps the minor version and a fix the patch.

## 0.31.1 (2026-12-19)

- Updated the application version to 0.31.1 and packaged a standalone Windows executable.
- Established a compiling Windows development build and audited texture preview, export and model dependencies.
- Fixed DDS headers, export integrity, texture naming and portable glTF images; repaired Vehicles catalog asset links.
- Added original texture metadata and clearer unresolved-reference reporting.
- See [DEVELOPMENT_CHANGELOG.md](DEVELOPMENT_CHANGELOG.md) for fixes and known limitations.

## 0.31.0 (2026-12-04)

- World: the sea has waves and mirrors the sky, the sun glints on it; clouds follow the weather's cover.
- The sun casts shadows near the camera (to be turned off in the Environment panel).
- Walk on foot: the game's collision holds one to the ground and stops at walls; Shift runs.
- While moving and slow, the resolution drops, and comes back when still.
- Map files, their batches and the links between levels of detail are read by OpenVI's own engine: the same results as
  before on a real install, and the world is linked in about 25 s instead of about ten minutes.
- Not yet: shadows farther out, water away from sea level, grass, rain.
- OpenVI is presented as an explorer for RAGE-engine games: GTA VI is the one it reads today; GTA IV, GTA V and RDR 2
  are not supported yet.
- The README and the website show the world and the outfit editor moving.

## 0.30.0 (2026-11-29)

- The map opens on the world in 3D: the whole map at once through the game's own levels of detail, sharper and sharper
  around the camera, with its vegetation and its skyline. The first time links the whole map (some ten minutes in a
  development build), once for each version of the game.
- Drawn in a few dozen calls, with textures in the game's own compressed blocks: around 100 images a second over the city
  where the view before had 20.
- The game's 24 weathers light the world, hour by hour.
- Layers over the world: roads and paths, lights, collision, navigation mesh.
- Find a model in the world: each place it stands, one after the other. The last view is kept.
- Fixed: models kept several to a file were missing from areas, interiors and the world; some collision was cut short.
- Not drawn yet: shadows, the water's surface, clouds, rain and grass.

## 0.29.0 (2026-11-29)

- Characters: an outfit editor. Every piece swaps for any other that fits the same body (with pictures and a search),
  in the game's variants or any row of its tint palettes; the body has the sliders of the game's own rig.
- Hair, beards, brows and lashes are grown strand by strand, in any style that fits and any colour of the game, or one's
  own. No table of the game says which strands are whose: each style shows how sure it is, guesses are shown on demand,
  and an outfit whose hair is under 50 % sure starts without it.
- Edits undo and redo, compare with the original, shuffle, are kept as presets, and export for Blender: a rigged GLB
  with its textures, the hair as GLBs of its own beside it.
- 3D view: front, three-quarter, side and back of a person; the view stays in place from one look to the next.
- Not drawn yet: the second and third tints of a piece, and the hiding of skin under clothes.

## 0.28.0 (2026-11-29)

- Audio: banks and streams get the names the archive's metadata gives them, once the install is indexed.
- Vehicles: Ctrl+click a second one to compare them.
- Interiors take their name from the dictionary; mining leaves out the finer copies (`_hi`, `_mid`) of placed models.
- Fixed: the map read again at every start (lights without coordinates broke its cache), large textures did not fit their
  view, reading the map stopped development builds.

## 0.27.0 (2026-11-29)

- Map: layers for roads and boat paths, lights, the game's height map and its streaming grid; interior contents no longer
  show around the origin.
- Interiors open in 3D, with their rooms and optional states (entity sets).
- World: the game's own stand-ins are drawn kilometres out, a click shows an entity, places can be kept, haze and fog,
  clay and wireframe.
- Pictures and videos of any 3D view.
- Mining section: what archives hold by type, models nothing on the map places, vehicles without a spawn configuration,
  and what changed between two indexes (an update keeps the index of the version before; the version is read from the
  package's manifest). Lists are exported as CSV.
- Search: `type:`, `in:`, `size:`, `offset:`, `is:unnamed` and `/patterns/`.

## 0.26.0 (2026-11-29)

- Texture dictionaries open in a viewer: every mip that reads, colour or one channel, fit or actual size; a texture is
  saved as PNG or DDS (with its mips), or all of them at once.
- Metadata (the game's self-describing files, PSO, binary XML) reads as JSON or XML, in the preview and on its own.
- Collisions and navigation meshes open in 3D.
- Export…: every resource listed, or one type of them, at once: as stored, textures as PNG or DDS, models as GLB, text
  and metadata. It can be stopped.

## 0.25.0 (2026-11-28)

- Hex view: any file, or any resource once inflated, opens as bytes (Open, or the Hex button of a document or a model):
  go to an offset, find text or bytes, see the value under the cursor as numbers, and the names known for a hash.
- `movies.rpf` lists its Bink videos (stored, so the scan did not see them): resolution, length, frame rate, sound; a
  video can be saved as it is. Loose `.bk2` files show the same.
- Shaders section: every effect of `shaders.rpf` with the textures and constants a material gives it, its techniques and
  passes, its programs and what they declare. The compiled code is not disassembled.
- Names of hashes, read from the plain text of the install itself when it is indexed; the Help window looks a hash up.
- The game folder of the last session is no longer forgotten when the window reloads while it opens.

## 0.24.0 (2026-11-28)

- One history for the whole app: Back and Forward go through folders, archives, search results, documents, sections and
  their items; the path bar, Up, Alt+arrows and the mouse's side buttons follow it.
- Sections stay as they were left: selection, scroll and filter (each section has its own filter).
- Tabs grouped by family, with what each section holds on hover; Ctrl+1 to Ctrl+0 open them.
- Keyboard: Ctrl+F or / for the filter, Esc, Ctrl+O, Home, End, Page Up, Page Down, letters to jump to a name, arrows in
  the folder tree and the tabs; lists, tree, tabs and messages are described to assistive technology.
- Help (F1): shortcuts, sections, the words used, and a name hash (joaat) calculator.
- The explorer's columns sort; "Search all" is a button beside the filter; empty lists say why.
- A section that cannot load says what it most likely needs, shows the message to copy, and can be tried again.
- Indexing can be stopped between two archives, and lists every archive that failed.
- One look for selected rows, flat panels over the world view, no text under 12 px.

## 0.23.0 (2026-11-28)

- Values in the preview pane (hash, offset, archive, handling…) can be selected, and copied with a button beside them.
- Exports say where they went, with buttons to copy the path and to show it in the file manager.
- Right click on an entry of the list or the tree (or the menu key): open, copy its name, name hash, offset or path,
  search its name everywhere, show it in the file manager.

## 0.22.0 (2026-11-25)

- World view, in the spirit of CodeWalker: "Fly here" on the map (or on an entity) flies through the city in 3D.
  Drag to look, WASD or ZQSD to fly, Space and C up and down, Shift faster, the wheel sets the speed. The world comes
  in 128 m cells around the camera, nearest first: a cell's models are exported the first time (about a minute),
  then it opens at once; the rest of the map stands as points in the distance. An Environment panel sets the hour
  (sky, sun, light, presets from dawn to night), the sea, the detail (384 m to 1.1 km) and the speed; the HUD shows
  the heading, position, frame rate and cells; Teleport goes to any x, y.
- A model placed many times in a cell is drawn once (instanced), and textures are reduced to 512 px there: a block
  holds thousands of placements.

## 0.21.1 (2026-11-25)

- Characters: outfits work. They need to know which textures each part uses: that index is built once, the first
  time the section opens (about half a minute), and the first outfits read the whole wardrobe (about two minutes);
  they failed with "texture-users index… not found" before, leaving characters with a head and a top.
- 3D view: models opened from the explorer and weapons show their textures (a path mixing back and forward slashes lost them).
- Animations play on the spot: the character no longer walks out of the view.

## 0.21.0 (2026-11-25)

- Map in 3D: "3D here" (or "3D around" on an entity) shows the area within 100 m in the 3D view: every high-detail
  model placed there (no low-detail stand-ins or proxies), each at its own place, turned and scaled as in the game.
  The first time exports the area's models (about a minute for a dense block); then it opens in seconds. A model
  placed many times is loaded once.
- Disk: exports of archive or texture-store states that are gone (a download, an update) are removed once per run;
  they piled up a gigabyte at a time.

## 0.20.0 (2026-11-25)

- Interiors section: every interior the map places (shops, homes, garages…), with its rooms, entities and entity sets
  (optional states), filtered by name; one is shown on the map on demand.
- Map: the interiors appear as white squares (a toggle hides them); points stay one pixel when the whole map is shown,
  so the map reads instead of turning into one blob; the map is fetched once per session.

## 0.19.0 (2026-11-25)

- Map section, in the spirit of CodeWalker: every entity the map files of `levels.rpf` place (buildings, props,
  trees…) seen from above, coloured by height; drag to pan, wheel to zoom at the pointer. Typing a model name in the
  filter box lights up where it is placed; a click shows an entity (model, position, how often it is placed) and finds
  its model in the explorer. The first opening reads every map file (a few minutes), then it is cached.
- Audio section: the sound banks of `audio.rpf` (music, speech, effects), their streams, played in the app and saved
  as Ogg Opus or WAV as stored (no re-encoding). The first opening scans `audio.rpf` (about two minutes).
- Cutscenes section: every scene of the story pack with its cast, props, cameras and set dressing; a cast member
  plays the whole scene in 3D (its sections joined). The first opening scans the pack (a few minutes).
- Text: identical strings under several labels show once, with how many other labels say the same.
- A folder listing no longer fails when a file disappears while it is read (a download renaming its temporary files).

## 0.18.0 (2026-11-25)

- Text section: search the game's English strings (subtitles, item names, UI, messages) by any part of them or by
  label hash; a string shows in full, markup included, with its table. The first opening reads the text tables of
  `data.rpf` (about half a minute), then it is cached.
- Faster: the vehicle catalog opens in seconds (its tables were decoded again at every opening, over a minute on a
  full install); they are decoded again only when `packs.rpf` or `data.rpf` changes.
- An archive still being written (a download in progress) is no longer scanned again at every change: its earlier
  scan is used until it has settled. A finished scan no longer leaves its checkpoints behind (a gigabyte for
  `levels.rpf` at each scan).
- Characters whose parts are not marked default (`a_head`) wear the first part of each slot instead of failing.

## 0.17.0 (2026-11-25)

- Clothes section: every generic garment of `packs.rpf` (worn by any ped of its cut, not named after one character),
  by slot (top, outerwear, bottom, one-piece, shoes) and cut (women, men), filtered by name. A garment is tried on a
  mannequin of its cut (the game's base body and a generic head) in 3D.

## 0.16.4 (2026-11-25)

- Releases stay drafts until every platform is built, then are published: an installed copy no longer finds a
  "latest" release without its update file. 0.16.1 to 0.16.3 were never published; their changes ship here.

## 0.16.3 (2026-11-25)

- Not published (its release job failed).

## 0.16.2 (2026-11-25)

- 3D view: the texture count is the textures of the model that loaded, and "missing" lists the files of those that
  did not (hover it): it said "0 textures, n missing" on models whose textures were on screen.

## 0.16.1 (2026-11-25)

- 3D view: the header keeps the title and the buttons (labels shown on wide windows); the model's size and texture
  counts move to the footer, so nothing overflows.
- Materials works for every model: characters, vehicles and weapons, which carry no material description, list the
  materials of the model on screen with their textures and thumbnails.
- Characters: the side panel separates **Outfits** (complete looks the game dresses the character in, the one worn
  highlighted) from **Parts** (one piece per slot, to mix outfits or take a piece off), and says why a character has
  no outfit.

## 0.16.0 (2026-11-25)

- Weapons section: every weapon model of `data.rpf` and `packs.rpf` (filter by name, class or make; class from the
  name: assault rifle, pistol, shotgun…) with its parts and slots. A weapon is built in 3D from its parts, each
  mounted on its attach point; the Parts panel fits one part per slot (barrel, stock, magazine, sight… or none).
  Which variant the game fits by default is not decoded: the lowest-numbered one is shown first.
- Update notes: an installed copy shows this changelog's entry beside "Update to x.y.z".

## 0.15.0 (2026-11-25)

- Updates: OpenVI checks GitHub for a newer version on start and every six hours. The status bar then offers
  "Update to x.y.z", which downloads it, checks its signature, installs it and restarts; clicking the version checks
  at once.
- Releases are published with their installers (Windows setup `.exe` and `.msi`, macOS `.dmg`, Linux `.AppImage`,
  `.deb` and `.rpm`) and their notes from this changelog.

## 0.14.0 (2026-11-25)

- Characters: every ped model of the game's outfit list, not only the characters with parts named after them (about
  2,700), with the name the game shows beside the model name ("Mandy" for `cs_mandy`) where the data gives one; the
  filter finds either. A model opens in its first outfit, and the Parts panel's Outfit list dresses it in any other.
  Names that may be chance hash matches are marked with a ?.
- Animations: named ped models can play clips too, listed with their game name.
- SixNG updated (29 commits): clips on animals, hair colours from the hair preset, drum brakes, tyres stay black,
  more names.

## 0.13.1 (2026-11-25)

- Website: a presentation page on GitHub Pages (`apps/site`, deployed by the `Pages` workflow): what OpenVI does,
  its status, downloads and building from source.
- The visual identity (fonts, colour tokens, accent utilities) moves to `packages/theme`, shared by the app and the
  website.

## 0.13.0 (2026-11-24)

- Animations: a new clip no longer reassembles the character. The character is assembled once; each clip is exported
  on its own (skeleton and animation only) and played on the model on screen. The last clip dictionary stays in
  memory, so clips of one dictionary follow each other quickly.
- Skeleton only shows the bones (a model without meshes was invisible).

## 0.12.0 (2026-11-24)

- Faster: scan indexes stay in memory (an archive's index was parsed again, up to hundreds of MB, for every resource
  opened, model previewed or character assembled); textures decoded for one look, clip or configuration are reused
  by the next; every dependency is optimised in `pnpm dev`; Monaco and three.js load in the background after start-up.
- The sections' progress bar follows every step (scans, waiting for a scan started elsewhere, indexing, decoding,
  listing, reading names, exporting), with a count when there is one and a sweeping bar otherwise.
- The app's tests start on Windows again (Windows manifest embedded in every executable).

## 0.11.0 (2026-11-24)

- The model on screen stays while the next one loads: changing parts, configuration, clip or selection keeps it,
  blurred under a spinner, until the new one fades in over it.
- Loading reserves its space: the 3D view's frame with a skeleton stage on first load, skeleton rows and sections in
  the preview pane, code-shaped skeletons for documents and the editor; nothing jumps when content arrives.
- Vehicles and Characters follow the arrow keys and open on Enter.

## 0.10.0 (2026-11-24)

- Preview pane on the right everywhere: a click selects and previews (folders and archives, loose text and image
  files, resources with their 3D model turning, text, image or textures, vehicles and characters with their data and
  model); the pane's Open button opens the item on its own, as a double-click does.

## 0.9.0 (2026-11-24)

- Animations section: the clip dictionaries of `anim.rpf` (filter by name), the clips of the one picked, and the clip
  played on a character (guessed from the dictionary name, or picked) or on its skeleton alone. The first listing
  reads every dictionary's name (about a minute) and is cached until `anim.rpf` changes.

## 0.8.0 (2026-11-24)

- Characters section: every character and animal SixNG can assemble from `packs.rpf` (filter by name, characters or
  animals). Double-click shows one assembled in 3D, its face applied to the head; the Parts panel wears one part per
  slot (head, hair, top, bottom, feet... or none) and applies the look on demand.

## 0.7.0 (2026-11-24)

- Section tabs under the toolbar: Explorer and Vehicles, with Characters, Weapons and Animations to come. Catalogs
  take the whole width; Vehicles leaves the toolbar for its tab.
- Animation player in the 3D view, for models that carry animations: clip (or rest pose), play and pause, time line,
  speed from ×0.25 to ×2.

## 0.6.2 (2026-11-24)

- Model textures come from the texture stores (`data/ttdb/*.ttpf`), not the archives: model exports are redone when a
  store changes, so a model exported while its store was missing or downloading gets its textures later.
- Materials panel in the 3D view: every material with its texture slots, role, size, status and thumbnail; a texture
  "not in any ttpf store" means its store is missing or incomplete (restart OpenVI once it is downloaded).

## 0.6.1 (2026-11-24)

- 3D models show their textures: they all failed to load before, and models looked white.
- The render mode is picked from a dropdown; the header counts the model's textures and lists missing ones.

## 0.6.0 (2026-11-24)

- 3D render modes: Lit (textures and lights), Unlit (textures only), Clay (grey shape), Normals (surface
  directions as colours) and Wire (triangle edges), kept from one model to the next.

## 0.5.1 (2026-11-24)

- Model and vehicle exports follow their archive: one that changes (a download finishing, a game update) gets fresh
  exports instead of reusing stale ones, and the vehicle tables are rebuilt when `packs.rpf` or `data.rpf` changes.

## 0.5.0 (2026-11-24)

- Exports: Save raw writes any resource inflated, Save PNG writes the shown texture at full size, and the 3D view's
  Export copies a model or vehicle (GLB and textures) to a folder.

## 0.4.0 (2026-11-24)

- 3D preview: drawables, fragments and drawable dictionaries open in an orbitable three.js view with their textures
  (wireframe, reframe, triangle count and size).
- Vehicles in 3D: double-clicking a vehicle of the catalog shows the whole car with its wheels, in any of its spawn
  configurations; Resources searches its model's resources.
- Models are exported by SixNG into the app cache and reused on the next opening.

## 0.3.0 (2026-11-24)

- Vehicles view: the toolbar's Vehicles button shows the vehicle catalog as a sortable table (name, model, make,
  handling, mass, top speed, gears, configurations, colour), narrowed by the filter box and exported as CSV or JSON.
  Double-clicking a vehicle searches its model's resources. The archives it needs are scanned once and indexed.
- The `vehicles` example writes the same catalog as CSV and JSON without the app.
- Both come from SixNG's decoding of the vehicle tables (`packs.rpf`) and the game text and handling records
  (`data.rpf`).
- Scans are cached in SixNG's work layout (`work/index`); the old cache folder moves there once.
- `pnpm bump <x.y.z>` sets the version everywhere and fails if a file is out of step.

## 0.2.1 (2026-11-24)

- Opening an archive while another is still being scanned no longer makes the scan panel jump between the two; the
  tree highlights the archive being opened at once.
- One scan per archive at a time: reopening or indexing an archive during its scan waits for it and reads its cache.

## 0.2.0 (2026-11-24)

- Archive view: double-clicking an `.rpf` opens it like a folder. Resources are found by scanning the unencrypted
  data area (the encrypted table of contents is skipped), grouped by type, named from their own data where they
  carry a name; the first scan shows its progress and is cached.
- Index and search: the Index button scans every archive into a local SQLite index; Enter in the filter box searches
  names across all archives, and a result opens its archive on the resource.
- Properties panel: details of the selected resource, and the textures of texture dictionaries and models with a
  decoded preview.
- Document view: loose files (text, images) and XML, text and PNG resources open in place of the list; text in a
  read-only Monaco editor with highlighting, XML and JSON formatting and word wrap.
- List groups fold and unfold; the current group's header stays pinned while scrolling.
- A folder holding the GTA VI archives is named "GTA VI" in the path bar.
- New visual identity: Barlow, Barlow Condensed and Geist Mono; neutral greys with a magenta, violet and cyan accent;
  new app icon.
- Formats adapter `crates/openvi-formats` over SixNG (pinned), index `crates/openvi-index`.
- Windows: verified build and setup.

## 0.1.0

- Explorer over the game folder: folder tree, details list grouped by type, path bar, filter, back, forward and up,
  keyboard navigation, status bar; the last folder reopens on launch.
