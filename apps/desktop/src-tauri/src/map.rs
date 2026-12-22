//! The Map section: every entity the map files place, for a top-down view.

use std::path::PathBuf;

use anyhow::Result;
use openvi_formats::area::{self, Area, Cell, CellAt, Detail, InteriorScene, interior_scene, map_area, map_cell};
use openvi_formats::ground::{self, Grid, Ground};
use openvi_formats::map::{Interior, MAP_ARCHIVE, MapSummary, map_index};
use openvi_formats::names;
use openvi_formats::shapes::{self, ShapeKind};
use openvi_formats::weather::{self, WEATHER_ARCHIVE, Weather};
use openvi_formats::world;
use serde::Serialize;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager};

use crate::catalog::scan_all;
use crate::index;
use crate::job;
use crate::progress::Reporter;

/// The map index's summary, its model names (an entity's model is an index into them) and the interiors it places.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapInfo {
    summary: MapSummary,
    models: Vec<String>,
    interiors: Vec<Interior>,
}

async fn blocking<T: Send + 'static>(job: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("{error:#}"))
}

/// The map of the game folder `root`; the first call scans `levels.rpf` if needed and reads every map file (each
/// step as `catalog-progress`).
#[tauri::command]
pub async fn map_info(app: AppHandle, root: PathBuf) -> Result<MapInfo, String> {
    let root = index::canonical_root(&root)?;
    let work = index::work_dir(&app)?;
    let database = index::database(&app, &root)?;
    let reporter = Reporter::new(app);
    blocking(move || {
        scan_all(&root, &work, &database, &[MAP_ARCHIVE], &reporter)?;
        let counting = reporter.clone();
        let index = map_index(
            &root,
            &work,
            |_, _, _| {},
            move |done, total| {
                counting.count("Reading the map files", done, total);
            },
        )?;
        Ok(MapInfo {
            summary: index.summary(),
            models: index.models.clone(),
            interiors: index
                .interiors
                .iter()
                .cloned()
                .map(|mut interior| {
                    // No model carries an interior's name: the dictionary may know its hash.
                    if interior.name == format!("{:08x}", interior.archetype)
                        && let Some(found) = names::lookup(&root, &work, interior.archetype).into_iter().next()
                    {
                        interior.name = found.name;
                    }
                    interior
                })
                .collect(),
        })
    })
    .await
}

/// The map's entities as bytes, 16 each: x, y, z (f32, metres, RAGE world space) and the model index (u32).
#[tauri::command]
pub async fn map_points(app: AppHandle, root: PathBuf) -> Result<Response, String> {
    let root = index::canonical_root(&root)?;
    let work = index::work_dir(&app)?;
    blocking(move || {
        Ok(Response::new(
            map_index(&root, &work, |_, _, _| {}, |_, _| {})?.points(),
        ))
    })
    .await
}

/// The map's roads as bytes, 28 a segment: both ends (x, y, z as f32, metres) and the kind (u32: class, lanes, boats).
#[tauri::command]
pub async fn map_roads(app: AppHandle, root: PathBuf) -> Result<Response, String> {
    job::run(app, root, |job| {
        Ok(map_index(&job.root, &job.work, |_, _, _| {}, |_, _| {})?.road_bytes())
    })
    .await
    .map(Response::new)
}

/// The map's lights as bytes, 16 each: x, y, z (f32, metres) and the colour (u32: `0xRRGGBB`, bit 24 night only).
#[tauri::command]
pub async fn map_lights(app: AppHandle, root: PathBuf) -> Result<Response, String> {
    job::run(app, root, |job| {
        Ok(map_index(&job.root, &job.work, |_, _, _| {}, |_, _| {})?.light_bytes())
    })
    .await
    .map(Response::new)
}

/// Where the world's height map lies.
#[tauri::command]
pub async fn map_ground(app: AppHandle, root: PathBuf) -> Result<Ground, String> {
    job::run(app, root, |job| {
        job.scan(&[ground::HEIGHT_ARCHIVE])?;
        ground::ground(&job.root, &job.work)
    })
    .await
}

/// The height map lit from the side, as a PNG, north up.
#[tauri::command]
pub async fn map_ground_image(app: AppHandle, root: PathBuf) -> Result<Response, String> {
    job::run(app, root, |job| {
        job.scan(&[ground::HEIGHT_ARCHIVE])?;
        ground::ground_png(&job.root, &job.work)
    })
    .await
    .map(Response::new)
}

/// The grids the game streams the world by.
#[tauri::command]
pub async fn map_grids(app: AppHandle, root: PathBuf) -> Result<Vec<Grid>, String> {
    job::run(app, root, |job| ground::grids(&job.root, &job.work)).await
}

/// Where each piece of the world's collision or navigation mesh lies, as bytes, 32 each: the offset of its resource
/// (f64), then the box it covers (f32: min x, y, z, max x, y, z; RAGE space, metres). The first call reads the head of
/// each (counted as `catalog-progress`).
#[tauri::command]
pub async fn map_shapes(app: AppHandle, root: PathBuf, kind: ShapeKind) -> Result<Response, String> {
    job::run(app, root, move |job| {
        job.scan(&[kind.archive()])?;
        let counting = job.reporter.clone();
        let found = shapes::shapes(&job.root, &job.work, kind, move |done, total| {
            counting.count("Finding where each piece lies", done, total);
        })?;
        Ok(shape_bytes(&found))
    })
    .await
    .map(Response::new)
}

fn shape_bytes(found: &[shapes::Shape]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(found.len() * 32);
    for shape in found {
        // An offset fits the 53 bits of a double: no archive is that large.
        bytes.extend_from_slice(&(shape.offset as f64).to_le_bytes());
        for value in shape.bounds {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

/// The tree of the world (64 bytes a node, see `world::Tree::bytes`), with what prop batches place found on the way.
/// The first call reads every map file (counted as `catalog-progress`).
#[tauri::command]
pub async fn world_tree(app: AppHandle, root: PathBuf, view: String) -> Result<Response, String> {
    job::run(app, root, move |job| {
        job.scan(&[MAP_ARCHIVE])?;
        let counting = job.reporter.clone();
        openvi_formats::bake::reset(&texture_scope(&job.work, &view)?);
        let tree = world::tree(&job.root, &job.work, move |done, total| {
            counting.count("Linking the world's levels of detail", done, total);
        })?;
        Ok(tree.bytes())
    })
    .await
    .map(Response::new)
}

/// Models of the world baked for the GPU, by key (see `area::world_models`); `far` ones with smaller textures.
#[tauri::command]
pub async fn world_models(
    app: AppHandle,
    root: PathBuf,
    view: String,
    keys: Vec<u64>,
    far: Vec<bool>,
) -> Result<Response, String> {
    job::run(app, root, move |job| {
        area::world_models(
            &job.root,
            &job.work,
            &texture_scope(&job.work, &view)?,
            &keys[..keys.len().min(256)],
            &far,
        )
    })
    .await
    .map(Response::new)
}

/// Baked textures by key (see `area::world_textures`).
#[tauri::command]
pub async fn world_textures(
    app: AppHandle,
    root: PathBuf,
    view: String,
    keys: Vec<String>,
) -> Result<Response, String> {
    job::run(app, root, move |job| {
        Ok(area::world_textures(
            &texture_scope(&job.work, &view)?,
            &keys[..keys.len().min(512)],
        ))
    })
    .await
    .map(Response::new)
}

/// The game's weathers, through the day.
#[tauri::command]
pub async fn map_weathers(app: AppHandle, root: PathBuf) -> Result<Vec<Weather>, String> {
    job::run(app, root, |job| {
        job.scan(&[WEATHER_ARCHIVE])?;
        weather::weathers(&job.root, &job.work)
    })
    .await
}

/// An interior in 3D, with the entity sets asked for: its models exported (the first time; counted as
/// `catalog-progress`) and placed in its own space.
#[tauri::command]
pub async fn interior_preview(
    app: AppHandle,
    root: PathBuf,
    definition: u64,
    archetype: u32,
    sets: Vec<usize>,
) -> Result<InteriorScene, String> {
    job::run(app, root, move |job| {
        let _one = CELLS.lock().unwrap_or_else(|poison| poison.into_inner());
        job.reporter.step("Reading the interior…");
        let counting = job.reporter.clone();
        interior_scene(
            &job.root,
            &job.work,
            definition,
            archetype,
            &sets,
            600,
            move |done, total| {
                counting.count("Exporting the models of the interior", done, total);
            },
        )
    })
    .await
}

/// The area within `radius` metres of `(x, y)` in 3D: its models exported (the first time; counted as
/// `catalog-progress`) and placed, as an assembly manifest.
#[tauri::command]
pub async fn map_area_preview(
    app: AppHandle,
    root: PathBuf,
    x: f32,
    y: f32,
    radius: f32,
    runner: Option<PathBuf>,
) -> Result<Area, String> {
    let root = index::canonical_root(&root)?;
    let work = index::work_dir(&app)?;
    let enabled = *app
        .state::<crate::mods::Mods>()
        .0
        .lock()
        .map_err(|_| "Mods operation was interrupted".to_string())?;
    let reporter = Reporter::new(app);
    blocking(move || {
        reporter.step("Finding what stands here…");
        let counting = reporter.clone();
        let area = map_area(
            &root,
            &work,
            x,
            y,
            radius.clamp(20.0, 250.0),
            300,
            move |done, total| {
                counting.count("Exporting the models of the area", done, total);
            },
        )?;
        if enabled {
            crate::mods::map_snapshot(&root, runner)?.area(&root, &work, area)
        } else {
            Ok(area)
        }
    })
    .await
}

/// One cell of the world at a time: two exports at once would write the same table of exported models.
static CELLS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Cell `(column, row)` of `size` metres for the free-flying view: read from its manifest when built before, else its
/// models exported (counted as `catalog-progress`).
#[tauri::command]
pub async fn map_cell_preview(
    app: AppHandle,
    root: PathBuf,
    column: i32,
    row: i32,
    size: f32,
    detail: Detail,
) -> Result<Cell, String> {
    let root = index::canonical_root(&root)?;
    let work = index::work_dir(&app)?;
    blocking(move || {
        map_cell(
            &root,
            &work,
            CellAt {
                column,
                row,
                size: size.clamp(32.0, 4096.0),
                detail,
            },
        )
    })
    .await
}

// This path is only a memory-queue identity. No world-uploads directory is created.
pub(crate) fn texture_scope(work: &std::path::Path, view: &str) -> Result<PathBuf> {
    anyhow::ensure!(
        !view.is_empty() && view.len() <= 64 && view.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'),
        "invalid world view id"
    );
    Ok(work.join("world-uploads").join(view))
}

#[tauri::command]
pub fn release_world(app: AppHandle, view: String) -> Result<(), String> {
    let work = index::work_dir(&app)?;
    let scope = texture_scope(&work, &view).map_err(|error| error.to_string())?;
    openvi_formats::bake::release(&scope);
    openvi_formats::world_mods::release(&scope);
    Ok(())
}

#[tauri::command]
pub async fn world_cell(
    app: AppHandle,
    root: PathBuf,
    column: i32,
    row: i32,
    size: f32,
    detail: Detail,
) -> Result<serde_json::Value, String> {
    job::run(app, root, move |job| {
        anyhow::ensure!(size.is_finite(), "invalid cell size");
        area::cell_data(
            &job.root,
            &job.work,
            CellAt {
                column,
                row,
                size: size.clamp(32.0, 4096.0),
                detail,
            },
        )
    })
    .await
}
