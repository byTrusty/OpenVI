//! Names of the game's hashes: a dictionary built from the identifiers the install itself carries in plain text
//! (`common.rpf`, `shaders.rpf`, `audio.rpf` once scanned), kept in the work folder. No list of names ships with
//! OpenVI by this module; the metadata viewer additionally uses a credited community label table.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use anyhow::{Context, Result};
use serde::Serialize;
use sixng_core::export::Workspace;
use sixng_core::{names, scan};

/// Archives the dictionary reads: it is built again when the scan of one is newer.
const SOURCES: [&str; 2] = ["common.rpf", "audio.rpf"];

/// A name a hash may stand for, and where it was read (`common`, `shaders`, `audio`…).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HashName {
    pub name: String,
    pub source: String,
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|metadata| metadata.modified()).ok()
}

/// Whether the dictionary is there and newer than everything it is built from.
fn is_current(game_root: &Path, workspace: &Workspace) -> bool {
    let Some(built) = modified(&names::dict_path(&workspace.work)) else {
        return false;
    };
    let scans = SOURCES
        .iter()
        .filter_map(|id| modified(&scan::index_path(&workspace.index_dir(), id)));
    scans
        .chain(modified(&game_root.join("shaders.rpf")))
        .all(|source| source <= built)
}

/// Whether there is a dictionary, even an older one.
pub fn is_ready(work_dir: &Path) -> bool {
    names::dict_path(work_dir).is_file()
}

/// Builds the dictionary when it is missing or stale; `common.rpf` must have been scanned. Returns whether it was
/// built.
pub fn ensure(game_root: &Path, work_dir: &Path) -> Result<bool> {
    static BUILDING: Mutex<()> = Mutex::new(());
    let _guard = BUILDING.lock().unwrap_or_else(PoisonError::into_inner);
    let workspace = Workspace::new(game_root, work_dir);
    if is_current(game_root, &workspace) {
        return Ok(false);
    }
    names::build(game_root, &workspace.index_dir(), work_dir).context("cannot build the name dictionary")?;
    names::reload();
    Ok(true)
}

/// Every name known for `hash`, the likeliest first; empty when the dictionary has none (or is not built yet).
pub fn lookup(game_root: &Path, work_dir: &Path, hash: u32) -> Vec<HashName> {
    // Tells the lookups where the dictionary is.
    let _ = Workspace::new(game_root, work_dir);
    let best = names::lookup(hash, names::Ctx::Param);
    let mut found: Vec<HashName> = names::all(hash)
        .into_iter()
        .map(|(name, source)| HashName { name, source })
        .collect();
    found.sort_by_key(|item| best.as_ref() != Some(&item.name));
    found
}

/// The hash the game gives `name` (joaat of its lower-case form).
pub fn hash(name: &str) -> u32 {
    sixng_core::meta7a::joaat(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_as_the_game_does() {
        assert_eq!(hash("a"), 0xca2e_9442);
        assert_eq!(hash("Adder"), hash("adder"));
    }

    #[test]
    fn needs_a_scan_of_common_first() {
        let dir = std::env::temp_dir().join(format!("openvi-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let built = ensure(&dir, &dir.join("work"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(built.is_err());
    }
}
