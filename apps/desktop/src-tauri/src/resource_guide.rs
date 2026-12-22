//! Display labels, semantic folders and readable metadata records. Native identities are unchanged.
use crate::{fs::locate, job};
use openvi_formats::resource_guide::{self, Guide, Page, RecordPreview};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

#[tauri::command]
pub async fn archive_guide(app: AppHandle, root: PathBuf, path: String) -> Result<Guide, String> {
    job::run(app, root, move |job| {
        let source = locate(&job.root, Path::new(&path))?;
        resource_guide::archive_guide(&source.path, &source.relative, &job.work)
    })
    .await
}
#[tauri::command]
pub async fn metadata_records(
    app: AppHandle,
    root: PathBuf,
    path: String,
    kind: Option<String>,
    query: String,
    start: usize,
) -> Result<Page, String> {
    job::run(app, root, move |job| {
        let source = job::resource(&job.root, &path)?;
        let kind = kind.map(|s| u32::from_str_radix(&s, 16)).transpose()?;
        resource_guide::records(
            &source.archive,
            &source.id,
            &job.work,
            source.offset,
            kind,
            &query,
            start,
        )
    })
    .await
}
#[tauri::command]
pub async fn metadata_record(
    app: AppHandle,
    root: PathBuf,
    path: String,
    kind: String,
    index: usize,
    readable: bool,
    suggestions: Option<bool>,
) -> Result<RecordPreview, String> {
    job::run(app, root, move |job| {
        let source = job::resource(&job.root, &path)?;
        resource_guide::record_with_names(
            &source.archive,
            &source.id,
            &job.work,
            source.offset,
            u32::from_str_radix(&kind, 16)?,
            index,
            readable,
            suggestions.unwrap_or(true),
        )
    })
    .await
}
