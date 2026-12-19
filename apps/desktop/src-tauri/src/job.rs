//! What most commands share: the game folder checked, the app's folders, progress, and work off the async runtime.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use tauri::AppHandle;

use crate::fs::{Located, is_archive, locate};
use crate::index;
use crate::progress::Reporter;

/// The folders a command works with.
pub(crate) struct Job {
    /// The opened game folder, canonical.
    pub(crate) root: PathBuf,
    /// SixNG's work folder.
    pub(crate) work: PathBuf,
    /// The index database of the folder.
    pub(crate) database: PathBuf,
    pub(crate) reporter: Reporter,
}

impl Job {
    /// Where scans are cached.
    pub(crate) fn cache(&self) -> PathBuf {
        self.work.join("index")
    }

    /// Scans the archives `ids` that are there and not scanned yet, reporting each step.
    pub(crate) fn scan(&self, ids: &[&'static str]) -> Result<()> {
        crate::catalog::scan_all(&self.root, &self.work, &self.database, ids, &self.reporter)
    }
}

/// Runs `work` off the async runtime; errors become the message the frontend shows.
pub(crate) async fn run<T: Send + 'static>(
    app: AppHandle,
    root: PathBuf,
    work: impl FnOnce(&Job) -> Result<T> + Send + 'static,
) -> Result<T, String> {
    let root = index::canonical_root(&root)?;
    let job = Job {
        work: index::work_dir(&app)?,
        database: index::database(&app, &root)?,
        reporter: Reporter::new(app),
        root,
    };
    tauri::async_runtime::spawn_blocking(move || {
        crate::storage::check_budget(&job.work)?;
        work(&job)
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| format!("{error:#}"))
}

/// A resource of an archive: where the archive is, its id (path from the game folder) and the resource's offset.
pub(crate) struct Target {
    pub(crate) archive: PathBuf,
    pub(crate) id: String,
    pub(crate) offset: u64,
}

/// The resource `<archive>#<offset in hex>` points at, inside `root`.
pub(crate) fn resource(root: &Path, path: &str) -> Result<Target> {
    let (archive, offset) = path
        .rsplit_once('#')
        .with_context(|| format!("{path} is not a resource path"))?;
    let offset = u64::from_str_radix(offset, 16).with_context(|| format!("bad offset in {path}"))?;
    let Located { path, relative, .. } = locate(root, Path::new(archive))?;
    ensure!(
        path.is_file() && is_archive(&path),
        "{} is not an archive",
        path.display()
    );
    Ok(Target {
        archive: path,
        id: relative,
        offset,
    })
}
