//! Short-lived model exports used while preparing a world-view response.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new(work: &Path) -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = work.join("scratch");
        std::fs::create_dir_all(&parent)?;
        loop {
            let path = parent.join(format!(
                "world-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batches_have_separate_directories_and_remove_their_intermediates() {
        let root = std::env::temp_dir().join(format!("openvi-scratch-test-{}", std::process::id()));
        let first = Scratch::new(&root).unwrap();
        let second = Scratch::new(&root).unwrap();
        let path = first.path().to_path_buf();
        std::fs::write(path.join("model.json"), b"synthetic").unwrap();
        drop(first);
        assert!(!path.exists());
        assert!(second.path().is_dir());
        drop(second);
        std::fs::remove_dir_all(root).unwrap();
    }
}
