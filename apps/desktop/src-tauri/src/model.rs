//! 3D previews: a model or a whole vehicle exported to GLB in the work folder, loaded by the frontend through the
//! asset protocol (scoped to the app cache) so the GLB's texture files resolve beside it.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use openvi_formats::model::{MaterialReport, VEHICLE_MODELS, material_report, vehicle_glb};
use tauri::AppHandle;

use crate::fs::{Located, is_archive, locate};
use crate::progress::Reporter;
use crate::{index, scans};

/// The GLB of the model at `resource` (`<archive>#<offset in hex>`), which must be inside `root`.
fn model(root: &Path, work: &Path, resource: &str, member: Option<&str>) -> Result<PathBuf> {
    let (archive, offset) = resource
        .rsplit_once('#')
        .with_context(|| format!("{resource} is not a resource path"))?;
    let offset = u64::from_str_radix(offset, 16).with_context(|| format!("bad offset in {resource}"))?;
    let Located { path, relative, .. } = locate(root, Path::new(archive))?;
    ensure!(
        path.is_file() && is_archive(&path),
        "{} is not an archive",
        path.display()
    );
    let root = dunce::canonicalize(root)?;
    openvi_formats::model::model_member_glb(&root, work, &relative, offset, member)
}

/// The GLB of vehicle `name` in configuration `config`; scans the vehicle models first when needed.
fn vehicle(root: &Path, work: &Path, name: &str, config: usize, reporter: &Reporter) -> Result<PathBuf> {
    let models = root.join(VEHICLE_MODELS);
    if models.is_file() {
        // One scan per archive at a time; vehicle_glb then reads it from the cache.
        scans::scan_reported(&models, VEHICLE_MODELS, &work.join("index"), reporter)?;
    }
    reporter.step(format!("Exporting {name} with its wheels…"));
    vehicle_glb(root, work, name, config, |_, _, _| {})
}

/// The original high-detail vehicle resource, using the same model exporter as Explorer.
#[tauri::command]
pub async fn vehicle_model_preview(app: AppHandle, root: PathBuf, name: String) -> Result<PathBuf, String> {
    let root = index::canonical_root(&root)?;
    let work = index::work_dir(&app)?;
    let reporter = Reporter::new(app);
    tauri::async_runtime::spawn_blocking(move || {
        let models = root.join(VEHICLE_MODELS);
        scans::scan_reported(&models, VEHICLE_MODELS, &work.join("index"), &reporter)?;
        reporter.step(format!("Opening {name} from {VEHICLE_MODELS}…"));
        openvi_formats::model::vehicle_model_glb(&root, &work, &name)
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| format!("{error:#}"))
}

/// The materials of the exported GLB `glb`, which must be an export inside `work`.
fn materials(work: &Path, glb: &Path) -> Result<Vec<MaterialReport>> {
    let work = dunce::canonicalize(work)?;
    let glb = dunce::canonicalize(glb)?;
    ensure!(
        ["models", "vehicles", "characters", "weapons", "mod-previews"]
            .iter()
            .any(|folder| glb.starts_with(work.join(folder))),
        "{} is not a model export",
        glb.display()
    );
    material_report(&glb)
}

/// The materials of an exported model or vehicle, each texture with its status (why one is missing).
#[tauri::command]
pub async fn model_materials(app: AppHandle, glb: PathBuf) -> Result<Vec<MaterialReport>, String> {
    let work = index::work_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || materials(&work, &glb))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("{error:#}"))
}

/// The GLB file of the model resource at `path`, exported into the work folder on first use.
#[tauri::command]
pub async fn model_preview(
    app: AppHandle,
    root: PathBuf,
    path: String,
    member: Option<String>,
) -> Result<PathBuf, String> {
    let work = index::work_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || model(&root, &work, &path, member.as_deref()))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("{error:#}"))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundModel {
    entry: crate::fs::Entry,
    member: Option<String>,
    container: Option<String>,
}

fn found_model(root: &Path, archive_id: &str, found: openvi_formats::model::ModelLocation) -> FoundModel {
    let archive = root.join(archive_id);
    FoundModel {
        entry: crate::fs::Entry {
            name: found.name,
            path: PathBuf::from(format!("{}#{:x}", archive.display(), found.offset)),
            kind: crate::fs::EntryKind::Resource,
            size: found.size,
            items: None,
            offset: Some(found.offset),
            type_name: Some("Drawable".into()),
            location: Some(archive_id.into()),
        },
        member: found.member,
        container: found.container,
    }
}

/// Map model lookup includes named members absent from the resource-name search index.
#[tauri::command]
pub async fn model_lookup(app: AppHandle, root: PathBuf, name: String) -> Result<Option<FoundModel>, String> {
    let root = index::canonical_root(&root)?;
    let work = index::work_dir(&app)?;
    let reporter = Reporter::new(app);
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<FoundModel>> {
        let archive = root.join(VEHICLE_MODELS);
        if !archive.is_file() {
            return Ok(None);
        }
        scans::scan_reported(&archive, VEHICLE_MODELS, &work.join("index"), &reporter)?;
        Ok(openvi_formats::model::find_model(&work.join("index"), &name)?
            .map(|found| found_model(&root, VEHICLE_MODELS, found)))
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| format!("{error:#}"))
}

#[derive(serde::Serialize)]
pub struct LodList {
    models: Vec<FoundModel>,
    total: usize,
    unavailable: Vec<String>,
}

fn catalog_models(root: &Path, work: &Path, database: &Path, filter: &str, lod_only: bool) -> Result<LodList> {
    let mut models = Vec::new();
    let mut unavailable = Vec::new();
    for archive in openvi_index::Index::open(database)?.statistics()? {
        if !archive
            .types
            .iter()
            .any(|kind| matches!(kind.type_name.as_str(), "Drawable" | "Fragment" | "Drawable Dictionary"))
        {
            continue;
        }
        crate::fs::locate(root, &root.join(&archive.archive))?;
        match openvi_formats::model::member_models(&work.join("index"), &archive.archive, filter, lod_only) {
            Ok(found) => models.extend(
                found
                    .into_iter()
                    .map(|model| found_model(root, &archive.archive, model)),
            ),
            Err(_) => unavailable.push(archive.archive),
        }
    }
    models.sort_by(|a, b| a.entry.name.cmp(&b.entry.name).then(a.entry.path.cmp(&b.entry.path)));
    let total = models.len();
    models.truncate(500);
    Ok(LodList {
        models,
        total,
        unavailable,
    })
}

#[tauri::command]
pub async fn model_lods(app: AppHandle, root: PathBuf, filter: String) -> Result<LodList, String> {
    let root = index::canonical_root(&root)?;
    let work = index::work_dir(&app)?;
    let database = index::database(&app, &root)?;
    tauri::async_runtime::spawn_blocking(move || catalog_models(&root, &work, &database, &filter, true))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
pub async fn model_members(app: AppHandle, root: PathBuf, filter: String) -> Result<LodList, String> {
    let root = index::canonical_root(&root)?;
    let work = index::work_dir(&app)?;
    let database = index::database(&app, &root)?;
    tauri::async_runtime::spawn_blocking(move || catalog_models(&root, &work, &database, &filter, false))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("{error:#}"))
}

/// The GLB file of vehicle `name` (its model name) in configuration `config`, with its wheels.
#[tauri::command]
pub async fn vehicle_preview(app: AppHandle, root: PathBuf, name: String, config: usize) -> Result<PathBuf, String> {
    let root = index::canonical_root(&root)?;
    let work = index::work_dir(&app)?;
    let reporter = Reporter::new(app);
    tauri::async_runtime::spawn_blocking(move || vehicle(&root, &work, &name, config, &reporter))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("{error:#}"))
}

#[cfg(test)]
mod tests {
    use openvi_formats::{fixtures, scan_archive};

    use super::*;

    #[test]
    fn refuses_bad_paths_and_resources_that_are_not_models() {
        let root = std::env::temp_dir().join(format!("openvi-model-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("pack")).unwrap();
        let root = dunce::canonicalize(root).unwrap();
        let (bytes, offsets) = fixtures::archive();
        std::fs::write(root.join("common.rpf"), bytes).unwrap();
        let work = root.join(".work");
        scan_archive(
            &root.join("common.rpf"),
            "common.rpf",
            &work.join("index"),
            |_, _, _| {},
        )
        .unwrap();
        let archive = root.join("common.rpf").display().to_string();

        let texture = model(&root, &work, &format!("{archive}#{:x}", offsets[4]), None);
        let outside = model(&root.join("pack"), &work, &format!("{archive}#{:x}", offsets[3]), None);
        let no_offset = model(&root, &work, &archive, None);
        let no_vehicles = vehicle(&root, &work, "phoenix", 0, &Reporter::silent());
        std::fs::remove_dir_all(&root).unwrap();

        assert!(texture.unwrap_err().to_string().contains("not a model"));
        let foreign = materials(&root.join(".work"), &root.join("common.rpf"));
        assert!(foreign.is_err());
        assert!(outside.is_err() && no_offset.is_err() && no_vehicles.is_err());
    }
}

/// Named members of this resource only; no meshes/textures are exported for this list.
#[tauri::command]
pub async fn model_group_members(app: AppHandle, root: PathBuf, path: String) -> Result<Vec<String>, String> {
    let work = index::work_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || -> Result<Vec<String>> {
        let (archive, offset) = path.rsplit_once('#').context("Select an indexed model resource")?;
        let offset = u64::from_str_radix(offset, 16)?;
        let Located { path, relative, .. } = locate(&root, Path::new(archive))?;
        ensure!(path.is_file() && is_archive(&path), "Model container is not an archive");
        openvi_formats::model::group_members(&work.join("index"), &relative, offset)
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| format!("{error:#}"))
}
