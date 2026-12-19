//! Disposable preview sessions. Only scan/catalog/name metadata survives an application session.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, ensure};

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_symlink()
    }
}

const METADATA: [&str; 3] = ["index", "catalog", "names"];
const PREVIEW_BUDGET: u64 = 512 * 1024 * 1024;

pub(crate) struct Session {
    directory: PathBuf,
    persistent: PathBuf,
    lock_path: PathBuf,
    lock: Mutex<Option<File>>,
}

impl Session {
    pub(crate) fn open(cache: &Path, persistent: PathBuf) -> Result<Self> {
        let sessions = cache.join("preview-sessions");
        fs::create_dir_all(&sessions)?;
        // A crash may leave files behind. A held lock protects another running instance.
        for entry in fs::read_dir(&sessions)?.flatten() {
            if !entry.file_type()?.is_dir()
                || is_link(&fs::symlink_metadata(entry.path())?)
                || !entry.file_name().to_string_lossy().starts_with("session-")
            {
                continue;
            }
            let directory = entry.path();
            let lock_path = directory.with_extension("lock");
            if let Ok(lock) = File::options()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(&lock_path)
                && lock.try_lock().is_ok()
            {
                sync_metadata(&directory.join("work"), &persistent)?;
                drop(lock);
                fs::remove_dir_all(directory)?;
                let _ = fs::remove_file(lock_path);
            }
        }
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let directory = sessions.join(format!("session-{}-{nonce}", std::process::id()));
        let lock_path = directory.with_extension("lock");
        let lock = File::options()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&lock_path)?;
        lock.try_lock()?;
        fs::create_dir(&directory)?;
        let work = directory.join("work");
        fs::create_dir(&work)?;
        for kind in METADATA {
            seed(&persistent.join(kind), &work.join(kind))?;
        }
        Ok(Self {
            directory,
            persistent,
            lock_path,
            lock: Mutex::new(Some(lock)),
        })
    }

    pub(crate) fn work(&self) -> PathBuf {
        self.directory.join("work")
    }

    pub(crate) fn close(&self) -> Result<()> {
        let mut lock = self.lock.lock().unwrap_or_else(|poison| poison.into_inner());
        if lock.is_none() {
            return Ok(());
        }
        // Do not remove the session on a metadata-save failure: startup can recover it.
        sync_metadata(&self.work(), &self.persistent)?;
        fs::remove_dir_all(&self.directory)?;
        drop(lock.take());
        let _ = fs::remove_file(&self.lock_path);
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

// Metadata hard links avoid copying the scan indexes. Skip links/junctions instead of following them.
fn seed(from: &Path, to: &Path) -> Result<()> {
    let Ok(metadata) = fs::symlink_metadata(from) else {
        return Ok(());
    };
    if is_link(&metadata) {
        return Ok(());
    }
    if metadata.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            seed(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if metadata.is_file() {
        fs::hard_link(from, to).or_else(|_| fs::copy(from, to).map(|_| ()))?;
    }
    Ok(())
}

fn sync_metadata(from: &Path, to: &Path) -> Result<()> {
    for kind in METADATA {
        sync_tree(&from.join(kind), &to.join(kind))?;
    }
    Ok(())
}

fn sync_tree(from: &Path, to: &Path) -> Result<()> {
    let Ok(metadata) = fs::symlink_metadata(from) else {
        return Ok(());
    };
    if is_link(&metadata) {
        return Ok(());
    }
    if metadata.is_dir() {
        if let Ok(existing) = fs::symlink_metadata(to) {
            ensure!(!is_link(&existing), "metadata destination is a link");
        }
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            sync_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if metadata.is_file() {
        if let Ok(existing) = fs::symlink_metadata(to) {
            ensure!(!is_link(&existing), "metadata destination is a link");
            // Includes shared hard links. Never truncate a source by copying it onto the same file.
            if existing.len() == metadata.len() && existing.modified()? >= metadata.modified()? {
                return Ok(());
            }
        }
        fs::copy(from, to).with_context(|| format!("saving {}", to.display()))?;
    }
    Ok(())
}

/// Stop between jobs instead of allowing another browsing session to fill the disk.
/// One model/export job can temporarily exceed this threshold; world jobs use batches of eight.
pub(crate) fn check_budget(work: &Path) -> Result<()> {
    fn size(path: &Path, total: &mut u64) -> Result<()> {
        let Ok(metadata) = fs::symlink_metadata(path) else {
            return Ok(());
        };
        if is_link(&metadata) {
            return Ok(());
        }
        if metadata.is_file() {
            *total = total.saturating_add(metadata.len());
        } else if metadata.is_dir() {
            for entry in fs::read_dir(path)? {
                size(&entry?.path(), total)?;
                if *total >= PREVIEW_BUDGET {
                    break;
                }
            }
        }
        Ok(())
    }
    let mut total = 0;
    for entry in fs::read_dir(work)? {
        let entry = entry?;
        if !METADATA.iter().any(|kind| entry.file_name() == *kind) {
            size(&entry.path(), &mut total)?;
        }
        ensure!(
            total < PREVIEW_BUDGET,
            "Temporary previews have reached 512 MiB. Export what you need, then close and reopen OpenVI to clear them."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_keep_metadata_but_not_previews_and_preserve_live_sessions() {
        let root = std::env::temp_dir().join(format!("openvi-session-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let persistent = root.join("work");
        fs::create_dir_all(persistent.join("index")).unwrap();
        fs::write(persistent.join("index/scan.json"), b"scan").unwrap();
        let first = Session::open(&root, persistent.clone()).unwrap();
        fs::create_dir(first.work().join("models")).unwrap();
        fs::write(first.work().join("models/preview.png"), b"preview").unwrap();
        fs::write(first.work().join("index/new.json"), b"new").unwrap();
        let second = Session::open(&root, persistent.clone()).unwrap();
        assert!(first.work().join("models/preview.png").is_file());
        assert!(second.work().join("index/scan.json").is_file());
        second.close().unwrap();
        first.close().unwrap();
        assert!(!first.directory.exists());
        assert_eq!(fs::read(persistent.join("index/new.json")).unwrap(), b"new");
        assert!(!persistent.join("models").exists());
        // Simulate a crash: release the lock while leaving its files.
        let crashed = Session::open(&root, persistent.clone()).unwrap();
        drop(crashed.lock.lock().unwrap().take());
        let next = Session::open(&root, persistent).unwrap();
        assert!(!crashed.directory.exists());
        // Even a late background write after cleanup is collectable at the next startup.
        fs::create_dir_all(first.work().join("models")).unwrap();
        fs::write(first.work().join("models/late.png"), b"late").unwrap();
        let third = Session::open(&root, next.persistent.clone()).unwrap();
        assert!(!first.directory.exists());
        third.close().unwrap();
        next.close().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn preview_limit_excludes_indexes_and_stops_further_generation() {
        let root = std::env::temp_dir().join(format!("openvi-budget-test-{}", std::process::id()));
        fs::create_dir_all(root.join("index")).unwrap();
        File::create(root.join("index/metadata"))
            .unwrap()
            .set_len(PREVIEW_BUDGET)
            .unwrap();
        check_budget(&root).unwrap();
        File::create(root.join("preview"))
            .unwrap()
            .set_len(PREVIEW_BUDGET)
            .unwrap();
        assert!(check_budget(&root).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
