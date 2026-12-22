//! One area of the map in 3D: the entities placed within a radius of a point, each model exported once and placed
//! with its own transform, written as an assembly manifest the 3D view loads (as for weapons).
//!
//! Only what is drawn up close is kept: high-detail entities (`lodLevel` HD or orphan HD), not their low-detail
//! stand-ins (LOD, SLOD…) and not proxies (`Entity::render` false). Models are exported in one batch into the models
//! folder; which GLB each resource became is remembered in `<models folder>/glbs.json`, since SixNG reports an export
//! it skips (already done) without its files.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sixng_core::export::{Workspace, export_many};
use sixng_core::resource::Resource;

use crate::map::{MAP_ARCHIVE, map_index};
use crate::model::{options, stores_version, version};
use crate::shelf::Shelf;

/// An area put together in 3D.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    /// The manifest the 3D view loads.
    pub manifest: PathBuf,
    /// Entities placed, and the distinct models they use.
    pub entities: usize,
    pub models: usize,
    /// Entities left out: no model found, or a model that did not export.
    pub missing: usize,
}

#[derive(Serialize)]
struct Manifest {
    kind: &'static str,
    name: String,
    models: Vec<Placed>,
}

#[derive(Serialize)]
struct Placed {
    name: String,
    glb: PathBuf,
    matrix: [f32; 16],
}

/// A model of a cell of the world: placed, and when it is drawn.
#[derive(Serialize)]
struct PlacedInCell {
    /// Its key ([`Shelf`]).
    model: u64,
    matrix: [f32; 16],
    /// Drawn between these, metres.
    near: f32,
    far: f32,
    /// The node of the tree that stands for it ([`crate::world`]): it is drawn once that one has given way.
    parent: Option<u32>,
}

/// What is kept of a model for a cell.
struct InCell {
    offset: u64,
    matrix: [f32; 16],
    near: f32,
    far: f32,
    parent: Option<u32>,
}

/// Column-major matrix of a translation, a rotation (quaternion x, y, z, w) and a scale.
pub(crate) fn compose(translation: [f32; 3], rotation: [f32; 4], scale: [f32; 3]) -> [f32; 16] {
    let [x, y, z, w] = rotation;
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (xx, xy, xz) = (x * x2, x * y2, x * z2);
    let (yy, yz, zz) = (y * y2, y * z2, z * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);
    let [sx, sy, sz] = scale;
    [
        (1.0 - (yy + zz)) * sx,
        (xy + wz) * sx,
        (xz - wy) * sx,
        0.0,
        (xy - wz) * sy,
        (1.0 - (xx + zz)) * sy,
        (yz + wx) * sy,
        0.0,
        (xz + wy) * sz,
        (yz - wx) * sz,
        (1.0 - (xx + yy)) * sz,
        0.0,
        translation[0],
        translation[1],
        translation[2],
        1.0,
    ]
}

type Names = std::collections::HashMap<u32, (String, String)>;

/// The names read for one state of the archive.
type NamesFor = (String, Arc<Names>);

/// The model names of the indexed archives (archetype hash to name and entry), read once per state of `levels.rpf`:
/// reading them takes seconds.
fn model_names(workspace: &Workspace, state: &str) -> Arc<Names> {
    static MEMORY: std::sync::OnceLock<std::sync::Mutex<Option<NamesFor>>> = std::sync::OnceLock::new();
    let memory = MEMORY.get_or_init(Default::default);
    let mut held = memory.lock().unwrap_or_else(|poison| poison.into_inner());
    if let Some((known, names)) = held.as_ref()
        && known == state
    {
        return Arc::clone(names);
    }
    let names = Arc::new(sixng_core::export::model_names(workspace));
    *held = Some((state.to_string(), Arc::clone(&names)));
    names
}

/// The detail of what a cell holds: the game draws each place at one of several, by distance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Detail {
    /// Up close.
    High,
    /// The stand-ins seen from a few hundred metres.
    Low,
    /// The stand-ins seen from kilometres.
    Far,
}

/// A square of the world: its place in a grid of squares `size` metres a side, and the detail wanted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellAt {
    pub column: i32,
    pub row: i32,
    pub size: f32,
    pub detail: Detail,
}

impl Detail {
    fn folder(self) -> &'static str {
        match self {
            Self::High => "",
            Self::Low => "low_",
            Self::Far => "far_",
        }
    }

    /// Whether an entity is drawn at this detail, and is not a proxy.
    fn shows(self, entity: &sixng_core::meta7a::Entity) -> bool {
        let level = entity.lod["level"].as_str().unwrap_or("unknown");
        entity.render != Some(false)
            && match self {
                Self::High => matches!(level, "HD" | "ORPHAN_HD" | "unknown"),
                Self::Low => matches!(level, "LOD"),
                Self::Far => matches!(level, "SLOD2" | "SLOD3"),
            }
    }
}

/// The GLB of each model of these keys ([`Shelf`]), exporting the ones not exported yet in one batch
/// (`progress` counts them).
fn model_glbs(
    workspace: &Workspace,
    game_root: &Path,
    work_dir: &Path,
    offsets: &[u64],
    progress: impl Fn(u64, u64) + Send + Sync + 'static,
) -> Result<HashMap<u64, PathBuf>> {
    model_glbs_to(workspace, game_root, work_dir, offsets, progress, None)
}

type KnownGlbs = (PathBuf, BTreeMap<u64, PathBuf>);

fn persistent_glbs() -> &'static Mutex<Option<KnownGlbs>> {
    static MEMORY: std::sync::OnceLock<Mutex<Option<KnownGlbs>>> = std::sync::OnceLock::new();
    MEMORY.get_or_init(Default::default)
}

fn model_glbs_to(
    workspace: &Workspace,
    game_root: &Path,
    work_dir: &Path,
    offsets: &[u64],
    progress: impl Fn(u64, u64) + Send + Sync + 'static,
    temporary: Option<&Path>,
) -> Result<HashMap<u64, PathBuf>> {
    crate::model::prune_stale_exports(game_root, work_dir);
    let archive = workspace.resolve(MAP_ARCHIVE)?;
    let shelf = Shelf::load(&workspace.index_dir())?;
    let out = temporary.map(Path::to_path_buf).unwrap_or_else(|| {
        work_dir
            .join("models")
            .join(format!("{}_{}", version(&archive.path), stores_version(game_root)))
    });
    let known_path = out.join("glbs.json");
    // Each streaming batch owns its scratch directory. It must not wait behind the shared
    // persistent-export index while another batch decodes unrelated models and textures.
    let mut held = temporary
        .is_none()
        .then(|| persistent_glbs().lock().unwrap_or_else(|poison| poison.into_inner()));
    let mut transient: Option<KnownGlbs> = None;
    let state = match held.as_mut() {
        Some(held) => &mut **held,
        None => &mut transient,
    };
    if state.as_ref().is_none_or(|(path, _)| *path != known_path) {
        let read = std::fs::read(&known_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        *state = Some((known_path.clone(), read));
    }
    let Some((_, known)) = state.as_mut() else {
        anyhow::bail!("the exported models are not known");
    };
    let mut wanted_offsets: HashSet<u64> = HashSet::new();
    for offset in offsets {
        if !known.get(offset).is_some_and(|glb| glb.is_file()) {
            known.remove(offset);
            wanted_offsets.insert(*offset);
        }
    }
    let wanted: Vec<(u64, sixng_core::scan::Entry)> = wanted_offsets
        .into_iter()
        .filter_map(|key| Some((key, shelf.entry(key)?)))
        .collect();
    let changed = !wanted.is_empty();
    let progress = Arc::new(progress);
    let mut left: Vec<&(u64, sixng_core::scan::Entry)> = wanted.iter().collect();
    // Without force first (textures decoded for other models are kept); force only what that left without a GLB.
    for force in [false, true] {
        if left.is_empty() {
            break;
        }
        let total = left.len() as u64;
        let report = Arc::clone(&progress);
        let mut export_options = options(&out, force)?;
        // World baking resolves only its colour maps directly; explorer/area exports stay complete.
        export_options.png = temporary.is_none();
        let items = export_many(
            &archive,
            &left.iter().map(|(_, entry)| entry).collect::<Vec<_>>(),
            &export_options,
            Arc::new(move |_, done, _| report(done, total)),
        )?;
        let by_id: HashMap<&str, &sixng_core::export::ExportedItem> =
            items.iter().map(|item| (item.id.as_str(), item)).collect();
        let mut again = Vec::new();
        for wanted in left {
            let (key, entry) = wanted;
            let glb = by_id
                .get(entry.id.as_str())
                .and_then(|item| item.files.iter().find(|file| file.ends_with("model.glb")));
            match glb {
                Some(file) => {
                    known.insert(*key, out.join(file.split('/').collect::<PathBuf>()));
                }
                None => again.push(wanted),
            }
        }
        left = again;
    }
    if changed && temporary.is_none() {
        std::fs::create_dir_all(&out)?;
        std::fs::write(&known_path, serde_json::to_vec(known)?)?;
    }
    Ok(offsets
        .iter()
        .filter_map(|offset| known.get(offset).map(|glb| (*offset, glb.clone())))
        .collect())
}

/// One entity kept for an area or a cell: its sort key (a distance), model offset, name and glTF transform.
type Kept = (f32, u64, String, sixng_core::meta7a::GltfTransform);

/// The key of the model of an entity ([`Shelf`]), when it is in `levels.rpf`.
pub(crate) fn model_of(entity: &sixng_core::meta7a::Entity, shelf: &Shelf) -> Option<u64> {
    shelf.key(entity.model_id.as_deref()?)
}

/// The entities of the map files whose extent meets `bounds` (`[min x, min y, max x, max y]`, RAGE world
/// space) that `keep` accepts (it returns their sort key), sorted by that key; and how many had no
/// model.
fn gather(
    game_root: &Path,
    work_dir: &Path,
    bounds: [f32; 4],
    detail: Detail,
    keep: impl Fn(&sixng_core::meta7a::Entity) -> Option<f32>,
) -> Result<(Vec<Kept>, usize)> {
    let index = map_index(game_root, work_dir, |_, _, _| {}, |_, _| {})?;
    let workspace = Workspace::new(game_root, work_dir);
    let archive = workspace.resolve(MAP_ARCHIVE)?;
    let scan = crate::index_cache::load(&workspace.index_dir(), MAP_ARCHIVE)?;
    let names = model_names(&workspace, &format!("{}_{}", scan.size, scan.mtime));
    let meets = |region: &[f32; 4]| {
        region[0] <= bounds[2] && bounds[0] <= region[2] && region[1] <= bounds[3] && bounds[1] <= region[3]
    };
    let shelf = Shelf::load(&workspace.index_dir())?;
    let mut found: Vec<Kept> = Vec::new();
    let mut missing = 0;
    for region in index.regions.iter().filter(|region| meets(&region.bounds)) {
        let Some(entry) = scan.entries.iter().find(|entry| entry.off == region.offset) else {
            continue;
        };
        let Ok(resource) = Resource::load_sys(&archive.path, entry) else {
            continue;
        };
        let Some(file) = sixng_core::meta7a::map_file(&resource, &names) else {
            continue;
        };
        for entity in file.entities {
            // Entities left at the origin are not placed in the world (unplaced templates).
            let unplaced = entity.position[0].abs() < 1.0 && entity.position[1].abs() < 1.0;
            if unplaced || !detail.shows(&entity) {
                continue;
            }
            let Some(key) = keep(&entity) else {
                continue;
            };
            match model_of(&entity, &shelf) {
                Some(offset) => found.push((
                    key,
                    offset,
                    entity.name.clone().unwrap_or_default(),
                    entity.gltf.clone(),
                )),
                None => missing += 1,
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok((found, missing))
}

/// The distinct models of `found`, first ones first, at most `max_models`.
fn first_models(found: &[Kept], max_models: usize) -> Vec<u64> {
    let mut kept: Vec<u64> = Vec::new();
    let mut seen = HashSet::new();
    for (_, offset, ..) in found {
        if seen.insert(*offset) && kept.len() < max_models {
            kept.push(*offset);
        }
    }
    kept
}

/// One square cell of the world, for the free-flying view: its manifest (placements in world space, glTF Y-up, so
/// cells fit together) and what it holds.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cell {
    pub manifest: PathBuf,
    pub entities: usize,
    pub models: usize,
}

/// What prop batches place inside `bounds` at `detail`.
fn batched(
    workspace: &Workspace,
    scan: &sixng_core::scan::ArchiveIndex,
    work_dir: &Path,
    bounds: [f32; 4],
    detail: Detail,
    tree: &crate::world::Tree,
) -> Result<Vec<InCell>> {
    /// Most of them a cell: up close they are leaves, by the thousand.
    const MOST: [usize; 3] = [2500, 5000, 8000];
    let shelf = Shelf::load(&workspace.index_dir())?;
    let files = crate::batches::known(work_dir).context("the prop batches were not found yet")?;
    let archive = workspace.resolve(MAP_ARCHIVE)?;
    let names = model_names(workspace, &format!("{}_{}", scan.size, scan.mtime));
    let entries: HashMap<u64, &sixng_core::scan::Entry> = scan
        .entries
        .iter()
        .filter(|entry| entry.sub == "7a")
        .map(|entry| (entry.off, entry))
        .collect();
    let placed = crate::batches::inside(
        &archive.path,
        &entries,
        &files,
        crate::batches::Wanted {
            bounds,
            detail,
            most: MOST[detail as usize],
        },
        |hash| names.get(&hash).map(|(name, _)| name.clone()),
        |name| {
            crate::batches::stands_for(name).map_or(0.0, |base| {
                // Its own distance is where the stand-in takes over.
                tree.distance(crate::names::hash(&base)).unwrap_or(match detail {
                    Detail::Far => 400.0,
                    _ => 120.0,
                })
            })
        },
    );
    Ok(placed
        .into_iter()
        .filter_map(|model| {
            let (_, id) = names.get(&model.archetype)?;
            Some(InCell {
                offset: shelf.key(id)?,
                matrix: model.matrix,
                near: model.near,
                far: model.drawn_from,
                parent: None,
            })
        })
        .collect())
}

/// The entities drawn up close inside `bounds`, those of the tree left out.
fn close_up(
    game_root: &Path,
    work_dir: &Path,
    scan: &sixng_core::scan::ArchiveIndex,
    bounds: [f32; 4],
    tree: &crate::world::Tree,
) -> Result<Vec<InCell>> {
    let index = map_index(game_root, work_dir, |_, _, _| {}, |_, _| {})?;
    let workspace = Workspace::new(game_root, work_dir);
    let archive = workspace.resolve(MAP_ARCHIVE)?;
    let names = model_names(&workspace, &format!("{}_{}", scan.size, scan.mtime));
    let meets = |region: &[f32; 4]| {
        region[0] <= bounds[2] && bounds[0] <= region[2] && region[1] <= bounds[3] && bounds[1] <= region[3]
    };
    let offsets: HashSet<u64> = index
        .regions
        .iter()
        .filter(|region| meets(&region.bounds))
        .map(|region| region.offset)
        .collect();
    let shelf = Shelf::load(&workspace.index_dir())?;
    let mut found: Vec<InCell> = Vec::new();
    let source = crate::source::open(&archive.path)?;
    let wanted: Vec<&sixng_core::scan::Entry> = scan
        .entries
        .iter()
        .filter(|entry| offsets.contains(&entry.off))
        .collect();
    found.par_extend(wanted.par_iter().flat_map_iter(|entry| {
        let read = || {
            let resource = crate::source::system(&source, entry).ok()?;
            openvi_engine::map::read(&resource)
        };
        let entities = read().map(|file| file.entities).unwrap_or_default();
        let (names, shelf) = (&names, &shelf);
        entities.into_iter().enumerate().filter_map(move |(place, entity)| {
            let [x, y, _] = entity.position;
            let inside = bounds[0] <= x && x < bounds[2] && bounds[1] <= y && y < bounds[3];
            if !inside || entity.level.coarseness() > 0 || tree.holds(&entity) {
                return None;
            }
            let (translation, rotation, scale) = entity.transform();
            Some(InCell {
                offset: crate::world::model_of(&entity, names, shelf)?,
                matrix: compose(translation, rotation, scale),
                near: 0.0,
                far: tree.drawn_from(&entity),
                parent: tree.stand_in(entry.off, place),
            })
        })
    }));
    Ok(found)
}

/// Cell `(column, row)` of `size` metres (`[column × size, (column + 1) × size)` in x, the same with rows in y): up
/// close, its entities and what prop batches place; farther, the batched stand-ins (the others are in the tree of
/// [`crate::world`], which must have been built). Its models are not exported here: the view asks for those it sees.
/// The legacy preview API writes a session manifest; the world view uses cell_data directly through IPC.
pub fn map_cell(game_root: &Path, work_dir: &Path, at: CellAt) -> Result<Cell> {
    let folder = work_dir.join("cells");
    std::fs::create_dir_all(&folder)?;
    let manifest = folder.join(format!(
        "{}_{:.0}_{}_{}.cell.json",
        at.detail.folder(),
        at.size,
        at.column,
        at.row
    ));
    let body = cell_data(game_root, work_dir, at)?;
    std::fs::write(&manifest, serde_json::to_vec(&body)?)?;
    Ok(Cell {
        manifest,
        entities: body["models"].as_array().map_or(0, Vec::len),
        models: body["distinct"].as_u64().unwrap_or(0) as usize,
    })
}

/// World placements returned through IPC without writing cell JSON files.
pub fn cell_data(game_root: &Path, work_dir: &Path, at: CellAt) -> Result<serde_json::Value> {
    let CellAt {
        column,
        row,
        size,
        detail,
    } = at;
    let workspace = Workspace::new(game_root, work_dir);
    let scan = crate::index_cache::load(&workspace.index_dir(), MAP_ARCHIVE)?;
    let (x0, y0) = (column as f32 * size, row as f32 * size);
    let bounds = [x0, y0, x0 + size, y0 + size];
    let tree = crate::world::tree(game_root, work_dir, |_, _| {})?;
    let mut found = batched(&workspace, &scan, work_dir, bounds, detail, &tree)?;
    if detail == Detail::High {
        found.extend(close_up(game_root, work_dir, &scan, bounds, &tree)?);
    }
    // What is drawn from the farthest comes first: walls before what lies on a table.
    found.sort_by(|a, b| b.far.total_cmp(&a.far));
    let distinct: HashSet<u64> = found.iter().map(|model| model.offset).collect();
    let models: Vec<PlacedInCell> = found
        .into_iter()
        .map(|model| PlacedInCell {
            model: model.offset,
            matrix: model.matrix,
            near: model.near,
            far: model.far,
            parent: model.parent,
        })
        .collect();
    Ok(serde_json::json!({ "kind": "openvi.cell", "distinct": distinct.len(), "models": models }))
}

/// The models of `levels.rpf` of these keys (see [`Shelf`]), exported and baked when they were not: each its key (f64),
/// the bytes of its name and of its mesh (u32), the name and the mesh ([`crate::bake::model`]; empty when there is
/// nothing to draw), each filled up to four bytes. `far` bakes smaller textures.
pub fn world_models(
    game_root: &Path,
    work_dir: &Path,
    texture_scope: &Path,
    keys: &[u64],
    far: &[bool],
) -> Result<Vec<u8>> {
    let mut response = Vec::new();
    for (batch, keys) in keys.chunks(8).enumerate() {
        let from = (batch * 8).min(far.len());
        let to = (from + keys.len()).min(far.len());
        response.extend(world_models_batch(
            game_root,
            work_dir,
            texture_scope,
            keys,
            &far[from..to],
        )?);
    }
    Ok(response)
}

fn world_models_batch(
    game_root: &Path,
    work_dir: &Path,
    texture_scope: &Path,
    keys: &[u64],
    far: &[bool],
) -> Result<Vec<u8>> {
    let scratch = crate::scratch::Scratch::new(work_dir)?;
    let workspace = Workspace::new(game_root, work_dir);
    let shelf = Shelf::load(&workspace.index_dir())?;
    let snapshot = crate::world_mods::current(texture_scope);
    for key in keys {
        let name = shelf.entry(*key).and_then(|entry| entry.name).unwrap_or_default();
        crate::world_mods::register(texture_scope, *key, name, None);
    }
    let glbs = model_glbs_to(&workspace, game_root, work_dir, keys, |_, _| {}, Some(scratch.path()))?;
    let meshes: Vec<Vec<u8>> = keys
        .par_iter()
        .enumerate()
        .map(|(at, key)| {
            let far = far.get(at).copied().unwrap_or(false);
            match glbs.get(key) {
                Some(glb) => {
                    let entry = shelf.entry(*key).context("missing map resource")?;
                    let hashes = crate::world_mods::references(glb)?;
                    let name = entry.name.clone().unwrap_or_default();
                    crate::world_mods::register(texture_scope, *key, name.clone(), Some(hashes.clone()));
                    if snapshot.affects(&name, &hashes) {
                        return snapshot.bake(
                            game_root,
                            work_dir,
                            texture_scope,
                            &entry,
                            &scratch.path().join(format!("mod-{key}")),
                            far,
                            &hashes,
                        );
                    }
                    if let Some(mesh) =
                        crate::bake::direct_model_with_palettes(game_root, texture_scope, glb, far, || {
                            let entry = shelf.entry(*key).context("missing map resource")?;
                            crate::bake::native_palettes(&workspace.resolve(MAP_ARCHIVE)?.path, &entry)
                        })?
                    {
                        return Ok(mesh);
                    }
                    // Preset-driven/unsupported materials retain the existing complete converter.
                    let legacy = crate::scratch::Scratch::new(work_dir)?;
                    let entry = shelf.entry(*key).context("missing map resource")?;
                    let item = sixng_core::export::export_entry(
                        &workspace.resolve(MAP_ARCHIVE)?,
                        &entry,
                        &options(legacy.path(), false)?,
                    )?;
                    let mesh = item.files.iter().find(|file| file.ends_with("model.glb"));
                    match mesh {
                        Some(file) => Ok(
                            crate::bake::model(game_root, texture_scope, &legacy.path().join(file), far)?
                                .unwrap_or_default(),
                        ),
                        None => Ok(Vec::new()),
                    }
                }
                None => Ok(Vec::new()),
            }
        })
        .collect::<Result<_>>()?;
    let mut bytes = Vec::with_capacity(meshes.iter().map(Vec::len).sum::<usize>() + keys.len() * 64);
    let fill = |bytes: &mut Vec<u8>| bytes.resize(bytes.len().next_multiple_of(4), 0);
    for (key, mesh) in keys.iter().zip(meshes) {
        let name = shelf.entry(*key).and_then(|entry| entry.name).unwrap_or_default();
        bytes.extend_from_slice(&(*key as f64).to_le_bytes());
        bytes.extend_from_slice(&(name.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&(mesh.len() as u32).to_le_bytes());
        bytes.extend_from_slice(name.as_bytes());
        fill(&mut bytes);
        bytes.extend_from_slice(&mesh);
        fill(&mut bytes);
    }
    Ok(bytes)
}

/// Baked textures by key (16 hex digits): each its size in bytes (u32, 0 when there is none), then its bytes
/// ([`crate::bake::texture`]), filled up to four.
pub fn world_textures(work_dir: &Path, keys: &[String]) -> Vec<u8> {
    let mut unique = HashMap::new();
    let read: Vec<Vec<u8>> = keys
        .iter()
        .map(|key| {
            unique
                .entry(key)
                .or_insert_with(|| {
                    u64::from_str_radix(key, 16)
                        .ok()
                        .and_then(|key| crate::bake::texture(work_dir, key).ok())
                        .unwrap_or_default()
                })
                .clone()
        })
        .collect();
    let mut bytes = Vec::with_capacity(read.iter().map(|one| one.len() + 8).sum());
    for one in read {
        bytes.extend_from_slice(&(one.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&one);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
    }
    bytes
}

/// The area within `radius` metres of `(x, y)` (RAGE world space), at most `max_models` distinct models (the nearest
/// first), as an assembly manifest centred on the point. Needs the map index (built first if needed).
pub fn map_area(
    game_root: &Path,
    work_dir: &Path,
    x: f32,
    y: f32,
    radius: f32,
    max_models: usize,
    progress: impl Fn(u64, u64) + Send + Sync + 'static,
) -> Result<Area> {
    let bounds = [x - radius, y - radius, x + radius, y + radius];
    let (found, mut missing) = gather(game_root, work_dir, bounds, Detail::High, |entity| {
        let distance = (entity.position[0] - x).hypot(entity.position[1] - y);
        (distance <= radius).then_some(distance)
    })?;
    let kept = first_models(&found, max_models);
    let kept_set: HashSet<u64> = kept.iter().copied().collect();
    let workspace = Workspace::new(game_root, work_dir);
    let glbs = model_glbs(&workspace, game_root, work_dir, &kept, progress)?;

    // glTF is Y-up: the point (x, y) is at (x, -y) on the ground plane; heights stay as they are.
    let ground = found
        .iter()
        .map(|(.., transform)| transform.translation[1])
        .fold(f32::MAX, f32::min);
    let ground = if ground.is_finite() { ground } else { 0.0 };
    let mut models = Vec::new();
    for (_, offset, name, transform) in &found {
        let Some(glb) = glbs.get(offset).filter(|_| kept_set.contains(offset)) else {
            missing += 1;
            continue;
        };
        let translation = [
            transform.translation[0] - x,
            transform.translation[1] - ground,
            transform.translation[2] + y,
        ];
        models.push(Placed {
            name: name.clone(),
            glb: glb.clone(),
            matrix: compose(translation, transform.rotation, transform.scale),
        });
    }
    let entities = models.len();
    let manifest = work_dir.join("areas").join(format!(
        "area_{}_{}_{}.weapon.json",
        x.round(),
        y.round(),
        radius.round()
    ));
    std::fs::create_dir_all(manifest.parent().context("area path has no folder")?)?;
    std::fs::write(
        &manifest,
        serde_json::to_vec(&Manifest {
            kind: "openvi.assembly",
            name: format!("{x:.0}, {y:.0}"),
            models,
        })?,
    )?;
    Ok(Area {
        manifest,
        entities,
        models: kept.len(),
        missing,
    })
}

/// A part of an interior: a room or an entity set, and how many entities it holds.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// Its name, or its hash when no name is known.
    pub name: String,
    pub entities: usize,
}

/// An interior put together in 3D, in its own space.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InteriorScene {
    pub manifest: PathBuf,
    pub entities: usize,
    pub models: usize,
    /// Entities left out: no model found, or a model that did not export.
    pub missing: usize,
    pub rooms: Vec<Part>,
    /// Its optional states, in order: the ones asked for are in the scene.
    pub sets: Vec<Part>,
}

/// What a hash names, or the hash.
fn named(game_root: &Path, work_dir: &Path, hash: u32) -> String {
    crate::names::lookup(game_root, work_dir, hash)
        .into_iter()
        .next()
        .map_or_else(|| format!("{hash:08x}"), |found| found.name)
}

/// The interior `archetype` defined in the map file at `definition`, with the entity sets `sets` (indices), as an
/// assembly manifest. At most `max_models` distinct models.
pub fn interior_scene(
    game_root: &Path,
    work_dir: &Path,
    definition: u64,
    archetype: u32,
    sets: &[usize],
    max_models: usize,
    progress: impl Fn(u64, u64) + Send + Sync + 'static,
) -> Result<InteriorScene> {
    let workspace = Workspace::new(game_root, work_dir);
    let archive = workspace.resolve(MAP_ARCHIVE)?;
    let scan = crate::index_cache::load(&workspace.index_dir(), MAP_ARCHIVE)?;
    let state = format!("{}_{}", scan.size, scan.mtime);
    let names = model_names(&workspace, &state);
    let entry = scan
        .entries
        .iter()
        .find(|entry| entry.off == definition)
        .with_context(|| format!("no map file at {definition:#x}"))?;
    let resource = Resource::load_sys(&archive.path, entry)?;
    let meta = sixng_core::meta7a::Meta::parse(&resource).context("this map file does not parse")?;
    let mlo = sixng_core::meta7a::mlos(&meta)
        .into_iter()
        .find(|mlo| mlo.name == archetype)
        .with_context(|| format!("no interior {archetype:08x} in the map file at {definition:#x}"))?;
    let file = sixng_core::meta7a::map_file(&resource, &names).context("this map file holds no entity")?;
    let chosen = sets
        .iter()
        .filter_map(|index| mlo.sets.get(*index))
        .flat_map(|(_, entities)| entities);
    let optional: HashSet<usize> = mlo.set_entities.iter().copied().collect();
    let shown = mlo
        .entities
        .iter()
        .filter(|index| !optional.contains(index))
        .chain(chosen);
    let shelf = Shelf::load(&workspace.index_dir())?;
    let mut found: Vec<Kept> = Vec::new();
    let mut missing = 0;
    let mut seen = HashSet::new();
    for index in shown {
        let Some(entity) = file.entities.get(*index).filter(|_| seen.insert(*index)) else {
            continue;
        };
        if !Detail::High.shows(entity) {
            continue;
        }
        match model_of(entity, &shelf) {
            Some(offset) => found.push((
                0.0,
                offset,
                entity.name.clone().unwrap_or_default(),
                entity.gltf.clone(),
            )),
            None => missing += 1,
        }
    }
    let kept = first_models(&found, max_models);
    let glbs = model_glbs(&workspace, game_root, work_dir, &kept, progress)?;
    let mut models = Vec::new();
    for (_, offset, name, transform) in &found {
        match glbs.get(offset) {
            Some(glb) => models.push(Placed {
                name: name.clone(),
                glb: glb.clone(),
                matrix: compose(transform.translation, transform.rotation, transform.scale),
            }),
            None => missing += 1,
        }
    }
    let entities = models.len();
    let mut chosen = sets.to_vec();
    chosen.sort_unstable();
    let suffix: String = chosen.iter().map(|index| format!("_{index}")).collect();
    let manifest = work_dir
        .join("areas")
        .join(&state)
        .join(format!("interior_{archetype:08x}{suffix}.weapon.json"));
    std::fs::create_dir_all(manifest.parent().context("interior path has no folder")?)?;
    std::fs::write(
        &manifest,
        serde_json::to_vec(&Manifest {
            kind: "openvi.assembly",
            name: format!("interior {archetype:08x}"),
            models,
        })?,
    )?;
    let part = |(hash, list): &(u32, Vec<usize>)| Part {
        name: named(game_root, work_dir, *hash),
        entities: list.len(),
    };
    Ok(InteriorScene {
        manifest,
        entities,
        models: kept.len(),
        missing,
        rooms: mlo.rooms.iter().map(part).collect(),
        sets: mlo.sets.iter().map(part).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_exports_do_not_wait_for_the_persistent_index_lock() {
        let root = std::env::temp_dir().join(format!("openvi-stream-export-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(MAP_ARCHIVE), crate::fixtures::archive().0).unwrap();
        let work = root.join("work");
        crate::scan_archive(&root.join(MAP_ARCHIVE), MAP_ARCHIVE, &work.join("index"), |_, _, _| {}).unwrap();
        let scratch = work.join("scratch-check");
        std::fs::create_dir_all(&scratch).unwrap();
        let held = persistent_glbs().lock().unwrap();
        let (send, receive) = std::sync::mpsc::channel();
        let thread_root = root.clone();
        let worker = std::thread::spawn(move || {
            let workspace = Workspace::new(&thread_root, &work);
            let result = model_glbs_to(&workspace, &thread_root, &work, &[], |_, _| {}, Some(&scratch));
            let _ = send.send(result.map(|models| models.is_empty()));
        });
        // Release even on regression so the worker can finish and the test cannot deadlock.
        let result = receive.recv_timeout(std::time::Duration::from_secs(3));
        drop(held);
        worker.join().unwrap();
        assert!(result.unwrap().unwrap());
        assert!(!root.join("work/scratch-check/glbs.json").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn composes_translation_rotation_and_scale() {
        let identity = compose([1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0], [2.0, 2.0, 2.0]);
        assert_eq!(identity[0], 2.0);
        assert_eq!(&identity[12..15], &[1.0, 2.0, 3.0]);
        // A quarter turn about Y sends +X to -Z.
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let turned = compose([0.0; 3], [0.0, half, 0.0, half], [1.0; 3]);
        assert!((turned[2] + 1.0).abs() < 1e-6);
    }
}
