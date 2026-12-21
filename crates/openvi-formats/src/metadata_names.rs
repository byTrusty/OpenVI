//! Names explicitly stored in a map's own block descriptor, verified against its self-name ID.
//! No neighbour/placement-derived names, dictionary guesses, or resource-format writes.
use sixng_core::{
    meta7a::{self, Meta},
    resource::Resource,
};

const BLOCK_DESC: u32 = 0xb720_6e4a;

/// A CMapData authoring name, where both the embedded string and self-name identifier agree.
/// Only the two measured 16-byte string forms are accepted; absent/unknown forms stay unnamed.
pub fn embedded_map_name(resource: &Resource) -> Option<String> {
    if !bounded_schema(resource) {
        return None;
    }
    from_meta(&Meta::parse(resource)?)
}

fn bounded_schema(resource: &Resource) -> bool {
    let length = resource.sys.len();
    if !(0x50..=65536).contains(&length) || !meta7a::is_meta(resource) {
        return false;
    }
    let count = resource.u16(0x48) as usize;
    let blocks = resource.u16(0x4c) as usize;
    let Some(table) = resource.sys_off(resource.u64(0x28)) else {
        return false;
    };
    let Some(instances) = resource.sys_off(resource.u64(0x38)) else {
        return false;
    };
    if count == 0 || count > 256 || table + 32 * count > length || instances + 16 * blocks > length {
        return false;
    }
    let mut total = 0;
    for i in 0..count {
        let at = table + 32 * i;
        let members = resource.u16(at + 30) as usize;
        total += members;
        let Some(pointer) = resource.sys_off(resource.u64(at + 16)) else {
            return false;
        };
        if total > 4096 || pointer + 16 * members > length {
            return false;
        }
    }
    true
}

fn from_meta(meta: &Meta<'_>) -> Option<String> {
    let (root, at) = meta.root_block()?;
    if root != meta7a::MAPDATA || meta.pso {
        return None;
    }
    let schema = meta.structs.get(&root)?;
    // Count blocks arithmetically; never enumerate an untrusted instance count.
    if schema.size == 0 {
        return None;
    }
    let roots: Vec<_> = meta.blocks.iter().filter(|(hash, _, _)| *hash == root).collect();
    if roots.len() != 1 || roots[0].1 != schema.size || roots[0].2 != at {
        return None;
    }
    let own = schema
        .members
        .iter()
        .find(|m| m.hash == meta7a::joaat("name") && m.ty == 0x4a)?;
    let block = schema
        .members
        .iter()
        .find(|m| m.hash == meta7a::joaat("block") && m.ty == 5 && m.extra == BLOCK_DESC)?;
    let descriptor = meta.structs.get(&BLOCK_DESC)?;
    let name = descriptor
        .members
        .iter()
        .find(|m| m.hash == meta7a::joaat("name") && m.ty == 0x44)?;
    if own.off.checked_add(4)? > schema.size
        || block.off.checked_add(descriptor.size)? > schema.size
        || name.off.checked_add(16)? > descriptor.size
    {
        return None;
    }
    meta.r.sys.get(at..at.checked_add(schema.size as usize)?)?;
    let hash = meta.r.u32(at + own.off as usize);
    if hash == 0 {
        return None;
    }
    let offset = at.checked_add(block.off as usize)?.checked_add(name.off as usize)?;
    let view = meta.r.sys.get(offset..offset.checked_add(16)?)?;
    let bytes = if view[15] & 0x80 != 0 {
        let length = (view[15] & 0x7f) as usize;
        // Verified inline form: payload, terminator, high-bit/length tag.
        if !(2..=14).contains(&length) || view[length] != 0 {
            return None;
        }
        &view[..length]
    } else {
        let length = u16::from_le_bytes(view[8..10].try_into().ok()?) as usize;
        let capacity = u16::from_le_bytes(view[10..12].try_into().ok()?) as usize;
        let flags = u32::from_le_bytes(view[12..16].try_into().ok()?);
        if !(2..=255).contains(&length) || capacity != length + 1 || flags != 1 {
            return None;
        }
        let (_, start) = meta.ptr(u64::from_le_bytes(view[..8].try_into().ok()?))?;
        let stored = meta.r.sys.get(start..start.checked_add(length + 1)?)?;
        if stored[length] != 0 {
            return None;
        }
        &stored[..length]
    };
    if !bytes[0].is_ascii_alphabetic() || !bytes.iter().all(|c| c.is_ascii_alphanumeric() || b"_-".contains(c)) {
        return None;
    }
    let value = std::str::from_utf8(bytes).ok()?;
    (meta7a::joaat(value) == hash).then(|| value.to_owned())
}

/// Whether the additional name pass has completed for this exact archive state.
pub fn index_names_current(directory: &std::path::Path, archive: &str, size: u64, mtime: u64) -> bool {
    let path = marker(directory, archive);
    std::fs::metadata(&path).is_ok_and(|m| m.len() < 4096)
        && std::fs::read_to_string(path).is_ok_and(|text| text.lines().next() == Some(&format!("1:{size}:{mtime}")))
}

fn marker(directory: &std::path::Path, archive: &str) -> std::path::PathBuf {
    sixng_core::scan::index_path(directory, archive).with_extension("metadata-names-v1")
}

pub(crate) fn archive_matches(path: &std::path::Path, index: &sixng_core::scan::ArchiveIndex) -> bool {
    std::fs::metadata(path).is_ok_and(|m| {
        m.len() == index.size
            && m.modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|t| t.as_secs())
                == Some(index.mtime)
    })
}

#[derive(Debug, Default, serde::Serialize)]
pub struct Recovery {
    pub examined: usize,
    pub recovered: usize,
    pub unreadable: usize,
}

/// A one-time metadata-only pass. Retains existing names, identities, types and all original game bytes.
/// Existing archives receive the pass on their next opening/indexing. Each read is at most 64 KiB;
/// names needing additional pages remain unknown. No preview/model/texture payloads are cached.
pub(crate) fn recover(
    archive: &std::path::Path,
    directory: &std::path::Path,
    index: &mut sixng_core::scan::ArchiveIndex,
    progress: impl Fn(u64, u64),
) -> anyhow::Result<Recovery> {
    use anyhow::ensure;
    ensure!(
        archive_matches(archive, index),
        "Archive changed before metadata naming; try again after its update finishes"
    );
    let candidates: Vec<_> = index
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            e.name.is_none()
                && e.kind == sixng_core::classify::Kind::Resource
                && e.sub == "7a"
                && e.streams.first().is_some_and(|s| s[2] <= 65536)
        })
        .map(|(i, _)| i)
        .collect();
    let mut report = Recovery::default();
    progress(0, candidates.len() as u64);
    let mut last = std::time::Instant::now();
    for i in candidates.iter().copied() {
        // Names need the schema/root descriptor, not instance/graphics payloads.
        // Only one bounded system stream is read. Names outside it stay unknown.
        let mut head = index.entries[i].clone();
        head.streams.truncate(1);
        head.usize = head.streams[0][2];
        head.csize = head.streams[0][1];
        match Resource::load_sys(archive, &head) {
            Ok(resource) => {
                if let Some(name) = embedded_map_name(&resource) {
                    index.entries[i].name = Some(name);
                    report.recovered += 1;
                }
            }
            Err(_) => report.unreadable += 1,
        }
        report.examined += 1;
        if last.elapsed() >= std::time::Duration::from_millis(500) {
            progress(report.examined as u64, candidates.len() as u64);
            last = std::time::Instant::now();
        }
    }
    ensure!(
        archive_matches(archive, index),
        "Archive changed during metadata naming; recovered names were not saved"
    );
    sixng_core::scan::save_index(directory, index)?;
    let path = marker(directory, &index.archive);
    let temporary = path.with_extension("metadata-names-v1.tmp");
    std::fs::write(
        &temporary,
        format!(
            "1:{}:{}\n{}\n",
            index.size,
            index.mtime,
            serde_json::to_string(&report)?
        ),
    )?;
    std::fs::rename(&temporary, &path)?;
    progress(candidates.len() as u64, candidates.len() as u64);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sixng_core::meta7a::{Member, StructDef};
    use std::collections::HashMap;

    fn fixture(name: &str, heap: bool) -> Resource {
        let mut sys = vec![0; 0x600];
        sys[0x108..0x10c].copy_from_slice(&meta7a::joaat(name).to_le_bytes());
        if heap {
            sys[0x120..0x128].copy_from_slice(&2_u64.to_le_bytes());
            sys[0x128..0x12a].copy_from_slice(&(name.len() as u16).to_le_bytes());
            sys[0x12a..0x12c].copy_from_slice(&((name.len() + 1) as u16).to_le_bytes());
            sys[0x12c..0x130].copy_from_slice(&1_u32.to_le_bytes());
            sys[0x400..0x400 + name.len()].copy_from_slice(name.as_bytes());
        } else {
            assert!(name.len() <= 14);
            sys[0x120..0x120 + name.len()].copy_from_slice(name.as_bytes());
            sys[0x12f] = 0x80 | name.len() as u8;
        }
        Resource {
            sys,
            gfx: vec![],
            gfx_base: 0,
        }
    }
    fn schema(resource: &Resource) -> Meta<'_> {
        let member = |field: &str, off, ty, extra| Member {
            hash: meta7a::joaat(field),
            off,
            ty,
            sub: 0,
            reference: 0,
            extra,
        };
        Meta {
            r: resource,
            pso: false,
            blocks: vec![(meta7a::MAPDATA, 64, 0x100), (0x10, 256, 0x400)],
            structs: HashMap::from([
                (
                    meta7a::MAPDATA,
                    StructDef {
                        hash: meta7a::MAPDATA,
                        size: 64,
                        members: vec![member("name", 8, 0x4a, 0), member("block", 32, 5, BLOCK_DESC)],
                    },
                ),
                (
                    BLOCK_DESC,
                    StructDef {
                        hash: BLOCK_DESC,
                        size: 32,
                        members: vec![member("name", 0, 0x44, 0)],
                    },
                ),
            ]),
        }
    }
    #[test]
    fn metadata_name_upgrade_preserves_archive_and_reuses_existing_carve() {
        use std::{
            io::Write,
            sync::{
                Arc,
                atomic::{AtomicBool, Ordering},
            },
        };
        let mut sys = fixture("synthetic_map", false).sys;
        sys[8..16].copy_from_slice(&0x50000080_u64.to_le_bytes());
        sys[0x10..0x15].copy_from_slice(b"0DRPz");
        sys[0x28..0x30].copy_from_slice(&0x50000200_u64.to_le_bytes());
        sys[0x38..0x40].copy_from_slice(&0x50000300_u64.to_le_bytes());
        sys[0x48..0x4a].copy_from_slice(&2_u16.to_le_bytes());
        sys[0x4c..0x4e].copy_from_slice(&2_u16.to_le_bytes());
        for (at, hash, size, members, count) in [
            (0x200, meta7a::MAPDATA, 64_u32, 0x250_u64, 2_u16),
            (0x220, BLOCK_DESC, 32, 0x280, 1),
        ] {
            sys[at..at + 4].copy_from_slice(&hash.to_le_bytes());
            sys[at + 16..at + 24].copy_from_slice(&(0x50000000 + members).to_le_bytes());
            sys[at + 24..at + 28].copy_from_slice(&size.to_le_bytes());
            sys[at + 30..at + 32].copy_from_slice(&count.to_le_bytes());
        }
        for (at, field, offset, ty, extra) in [
            (0x250, "name", 8_u32, 0x4a, 0_u32),
            (0x260, "block", 32, 5, BLOCK_DESC),
            (0x280, "name", 0, 0x44, 0),
        ] {
            sys[at..at + 4].copy_from_slice(&meta7a::joaat(field).to_le_bytes());
            sys[at + 4..at + 8].copy_from_slice(&offset.to_le_bytes());
            sys[at + 8] = ty;
            sys[at + 12..at + 16].copy_from_slice(&extra.to_le_bytes());
        }
        for (at, hash, size, ptr) in [
            (0x300, meta7a::MAPDATA, 64_u32, 0x50000100_u64),
            (0x310, 0x10, 256, 0x50000400),
        ] {
            sys[at..at + 4].copy_from_slice(&hash.to_le_bytes());
            sys[at + 4..at + 8].copy_from_slice(&size.to_le_bytes());
            sys[at + 8..at + 16].copy_from_slice(&ptr.to_le_bytes());
        }
        assert_eq!(
            embedded_map_name(&Resource {
                sys: sys.clone(),
                gfx: vec![],
                gfx_base: 0
            })
            .as_deref(),
            Some("synthetic_map")
        );
        let (mut bytes, _) = crate::fixtures::archive();
        let offset = bytes.len() as u64;
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(&sys).unwrap();
        bytes.extend(encoder.finish().unwrap());
        bytes.resize(bytes.len().next_multiple_of(16) + 16, 0);
        let folder = std::env::temp_dir().join(format!("openvi-metadata-recovery-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let archive = folder.join("common.rpf");
        let cache = folder.join("index");
        std::fs::write(&archive, &bytes).unwrap();
        let first = crate::scan_archive(&archive, "common.rpf", &cache, |_, _, _| {}).unwrap();
        assert_eq!(
            first
                .entries
                .iter()
                .find(|e| e.offset == offset)
                .unwrap()
                .name
                .as_deref(),
            Some("synthetic_map")
        );
        let mut old = sixng_core::scan::load_index(&sixng_core::scan::index_path(&cache, "common.rpf")).unwrap();
        old.entries.iter_mut().find(|e| e.off == offset).unwrap().name = None;
        sixng_core::scan::save_index(&cache, &old).unwrap();
        std::fs::remove_file(marker(&cache, "common.rpf")).unwrap();
        let carved = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&carved);
        let upgraded = crate::scan_archive(&archive, "common.rpf", &cache, move |phase, _, _| {
            if matches!(phase, crate::ScanPhase::Carving) {
                seen.store(true, Ordering::SeqCst)
            }
        })
        .unwrap();
        assert!(!carved.load(Ordering::SeqCst));
        assert_eq!(
            upgraded
                .entries
                .iter()
                .find(|e| e.offset == offset)
                .unwrap()
                .name
                .as_deref(),
            Some("synthetic_map")
        );
        assert!(index_names_current(&cache, "common.rpf", old.size, old.mtime));
        assert!(!index_names_current(&cache, "common.rpf", old.size + 1, old.mtime));
        assert_eq!(std::fs::read(&archive).unwrap(), bytes);
        old.entries.iter_mut().find(|e| e.off == offset).unwrap().name = Some("existing_label".into());
        sixng_core::scan::save_index(&cache, &old).unwrap();
        std::fs::remove_file(marker(&cache, "common.rpf")).unwrap();
        let retained = crate::scan_archive(&archive, "common.rpf", &cache, |_, _, _| {}).unwrap();
        assert_eq!(
            retained
                .entries
                .iter()
                .find(|e| e.offset == offset)
                .unwrap()
                .name
                .as_deref(),
            Some("existing_label")
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn accepts_only_the_own_name_in_valid_inline_or_pool_string_form() {
        for (name, heap) in [("synthetic_map", false), ("synthetic_map_dictionary_long", true)] {
            let mut resource = fixture(name, heap);
            assert_eq!(from_meta(&schema(&resource)).as_deref(), Some(name));
            resource.sys[0x108..0x10c].copy_from_slice(&meta7a::joaat("another_map").to_le_bytes());
            assert!(from_meta(&schema(&resource)).is_none());
        }
    }
    #[test]
    fn refuses_missing_unknown_and_malformed_descriptors_without_using_other_strings() {
        let mut resource = fixture("synthetic_map", false);
        resource.sys[0x500..0x50d].copy_from_slice(b"synthetic_map");
        resource.sys[0x120] = b'X';
        assert!(from_meta(&schema(&resource)).is_none());
        let resource = fixture("synthetic_map", false);
        let mut meta = schema(&resource);
        meta.structs.get_mut(&BLOCK_DESC).unwrap().members[0].ty = 0x15;
        assert!(from_meta(&meta).is_none());
        let mut meta = schema(&resource);
        meta.blocks.push((meta7a::MAPDATA, 64, 0x100));
        assert!(from_meta(&meta).is_none());
        for (at, value) in [
            (0x12c, 2),
            (0x128, 0),
            (0x12a, 0),
            (0x400 + b"synthetic_map_dictionary_long".len(), 1),
        ] {
            let mut resource = fixture("synthetic_map_dictionary_long", true);
            resource.sys[at] = value;
            assert!(from_meta(&schema(&resource)).is_none());
        }
        let mut resource = fixture("synthetic_map", false);
        resource.sys.truncate(0x12f);
        assert!(from_meta(&schema(&resource)).is_none());
    }
}
