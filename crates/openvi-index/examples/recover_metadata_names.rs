//! Developer maintenance: recover verified metadata self-names and refresh the existing search index.
use anyhow::{Result, ensure};
use openvi_index::Index;
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 5,
        "usage: recover_metadata_names <game> <index-dir> <archive-relative-path> <existing-search.sqlite>"
    );
    let relative = Path::new(&args[3]);
    ensure!(
        relative
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_))),
        "Archive must be inside the game folder"
    );
    let archive = Path::new(&args[1]).join(relative);
    let file = std::fs::metadata(&archive)?;
    let mtime = file.modified()?.duration_since(std::time::UNIX_EPOCH)?.as_secs();
    let database = Path::new(&args[4]);
    ensure!(database.is_file(), "Choose an existing search index");
    let mut index = Index::open(database)?;
    ensure!(
        index.is_current(&args[3], file.len(), mtime)?,
        "This search index does not match this archive state"
    );
    let before = index.status()?;
    let last = AtomicU64::new(0);
    let scan = openvi_formats::scan_archive(&archive, &args[3], Path::new(&args[2]), move |phase, done, total| {
        if matches!(phase, openvi_formats::ScanPhase::Naming)
            && (done == total || done.saturating_sub(last.load(Ordering::Relaxed)) >= 10000)
        {
            last.store(done, Ordering::Relaxed);
            eprintln!("Metadata naming {done}/{total}");
        }
    })?;
    index.store(&args[3], file.len(), mtime, &scan)?;
    let after = index.status()?;
    println!(
        "Archive: {}\nNamed before: {}\nNamed after: {}\nNew names: {}\nResources: {}",
        args[3],
        before.named,
        after.named,
        after.named - before.named,
        after.resources
    );
    Ok(())
}
