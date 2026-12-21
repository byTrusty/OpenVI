//! Read-only import plans and independent checks against the pinned native decoder.
use anyhow::{Context, Result, ensure};
use sixng_core::ttpf::{Ttpf, TtpfTex};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

pub struct Original {
    pub pool: PathBuf,
    pub mips: u32,
    relative: PathBuf,
    texture: TtpfTex,
}

/// Only pool directories are read. No pixel payloads are extracted or cached.
pub fn original(game: &Path, key: u64) -> Result<Original> {
    let game = game.canonicalize()?;
    let mut pending = vec![game.join("data/ttdb")];
    if let Ok(packs) = std::fs::read_dir(game.join("pack")) {
        for pack in packs {
            pending.push(pack?.path().join("data/ttdb"));
        }
    }
    let mut visited = HashSet::new();
    let mut found = Vec::new();
    while let Some(dir) = pending.pop() {
        let Ok(dir) = dir.canonicalize() else { continue };
        ensure!(dir.starts_with(&game), "Texture store directory leaves the game folder");
        if !visited.insert(dir.clone()) {
            continue;
        }
        for item in std::fs::read_dir(dir)? {
            let path = item?.path();
            let kind = std::fs::symlink_metadata(&path)?;
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ttpf")) {
                let path = path.canonicalize()?;
                ensure!(path.starts_with(&game), "Texture store leaves the game folder");
                if let Ok(pool) = Ttpf::open(&path)
                    && let Some(texture) = pool.get(key)
                {
                    found.push(Original {
                        relative: path.strip_prefix(&game)?.to_owned(),
                        pool: path,
                        mips: texture.mips(),
                        texture: texture.clone(),
                    });
                }
            }
        }
    }
    ensure!(
        found.len() == 1,
        "Texture key found in {} readable stores; an unambiguous original is required",
        found.len()
    );
    let original = found.pop().unwrap();
    ensure!(
        original.texture.kind() == 2 && original.texture.slices() == 1,
        "Only single-surface 2D textures can be imported"
    );
    ensure!(
        original.texture.layout().is_some(),
        "Original texture layout is unsupported"
    );
    Ok(original)
}

impl Original {
    /// Check every BC block at every mip against SixNG's native address mapping.
    pub fn validate(&self, encoded: &[u8], linear: &[u8]) -> Result<()> {
        ensure!(
            encoded.len() >= 512 && &encoded[..4] == b"DGTX",
            "Converter did not produce a DGTX texture"
        );
        let word = |at| u32::from_le_bytes(encoded[at..at + 4].try_into().unwrap());
        ensure!(
            word(4) == 2 && matches!(word(8), 1 | 2),
            "Unsupported DGTX version/action"
        );
        ensure!(
            word(24) == self.texture.d0 && word(28) == self.texture.d1,
            "Converter changed the original descriptor"
        );
        let action = word(8);
        let key = u64::from_le_bytes(encoded[16..24].try_into().unwrap());
        ensure!(
            if action == 1 {
                key == self.texture.hash
            } else {
                key != self.texture.hash
            },
            "Converter changed the target texture key"
        );
        let pool_bytes = usize::from(u16::from_le_bytes(encoded[176..178].try_into().unwrap()));
        ensure!(pool_bytes > 0 && pool_bytes <= 300, "Invalid DGTX pool path");
        let pool = std::str::from_utf8(&encoded[178..178 + pool_bytes])?
            .replace('\\', "/")
            .to_ascii_lowercase();
        let expected = self.relative.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
        ensure!(pool == expected, "Converter changed the original pool path");
        let layout = self.texture.layout().context("Original layout is unsupported")?;
        ensure!(
            u64::from(word(12)) == layout.block_bytes,
            "Converter changed the native tile alignment"
        );
        let tiled = &encoded[512..];
        ensure!(
            tiled.len() as u64 == layout.total && u64::from(word(40)) == layout.total,
            "Converter layout size differs from the native decoder"
        );
        let mut at = 0;
        for (mip, level) in layout.mips.iter().enumerate() {
            let count = u64::from(level.w) * u64::from(level.h) * u64::from(layout.bpe);
            let count = usize::try_from(count)?;
            let end = at + count;
            ensure!(end <= linear.len(), "Converter mip payload is truncated");
            let last = layout.addr(mip, 0, level.w - 1, level.h - 1) + u64::from(layout.bpe);
            ensure!(last <= layout.total, "Native mip extent is invalid");
            ensure!(
                layout.untile(tiled, mip) == linear[at..end],
                "Converter tiling disagrees with native mip {mip}; import rejected"
            );
            at = end;
        }
        ensure!(at == linear.len(), "Converter has unexpected mip data");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verifies_all_native_mip_blocks_and_rejects_a_changed_block() {
        let texture = TtpfTex {
            hash: 1,
            width: 1024,
            height: 512,
            dxgi_format: 72,
            virt: 4096,
            size: 0,
            d0: 1023 | (511 << 14) | (5 << 28),
            d1: (72 << 3) | (2 << 20) | (2 << 24),
            loc: 0,
            cube_base: None,
            mips_fixed: None,
        };
        let original = Original {
            pool: PathBuf::new(),
            relative: PathBuf::from("data/ttdb/synthetic.ttpf"),
            mips: 6,
            texture,
        };
        let layout = original.texture.layout().unwrap();
        let mut linear = Vec::new();
        let mut tiled = vec![0; layout.total as usize];
        for (mip, level) in layout.mips.iter().enumerate() {
            for y in 0..level.h {
                for x in 0..level.w {
                    let block: Vec<_> = (0..layout.bpe)
                        .map(|n| (x + y * 7 + n + mip as u32 * 13) as u8)
                        .collect();
                    let at = layout.addr(mip, 0, x, y) as usize;
                    tiled[at..at + block.len()].copy_from_slice(&block);
                    linear.extend(block);
                }
            }
        }
        let mut encoded = vec![0; 512];
        encoded[..4].copy_from_slice(b"DGTX");
        for (at, value) in [
            (4, 2),
            (8, 1),
            (12, layout.block_bytes as u32),
            (16, 1),
            (24, original.texture.d0),
            (28, original.texture.d1),
            (40, tiled.len() as u32),
        ] {
            encoded[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        let rel = b"data/ttdb/synthetic.ttpf";
        encoded[176..178].copy_from_slice(&(rel.len() as u16).to_le_bytes());
        encoded[178..178 + rel.len()].copy_from_slice(rel);
        encoded.extend(tiled);
        original.validate(&encoded, &linear).unwrap();
        let at = 512 + layout.addr(2, 0, 0, 0) as usize;
        encoded[at] ^= 1;
        assert!(original.validate(&encoded, &linear).is_err());
        assert!(original.validate(&encoded[..encoded.len() - 1], &linear).is_err());
    }
}
