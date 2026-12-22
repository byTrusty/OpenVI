//! Streaming identities from declared, unencrypted archetype metadata.
//! Embedded drawable names identify dictionary members, not the containing stream file.
use anyhow::{Context, Result, ensure};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sixng_core::{
    drawable,
    meta7a::{self, Meta},
    resource::Resource,
    scan::ArchiveIndex,
};
use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Target {
    pub name: String,
    pub extension: String,
    pub key: u64,
}
#[derive(Serialize, Deserialize)]
struct References {
    version: u32,
    size: u64,
    mtime: u64,
    entries: Vec<(u64, u64)>,
}

fn reference(value: &Value) -> Option<(u64, u64)> {
    if value["069004b2"]["tag"].as_u64()? != 3 {
        return None;
    }
    let hex = |key: &str| value[key].as_str().and_then(|v| u64::from_str_radix(v, 16).ok());
    let asset = hex("8bfb6095")?;
    let dict = hex("4101ba4d")?;
    // Accept only the measured dictionary-reference form; unknown forms stay unsupported.
    (dict != 0 && hex("3594390a") == Some(dict)).then_some((asset, dict))
}

fn references(archive: &Path, index_dir: &Path, index: &ArchiveIndex) -> Result<HashMap<u64, BTreeSet<u64>>> {
    let file = sixng_core::scan::index_path(index_dir, &index.archive).with_extension("stream-groups-v1.json");
    let cached = std::fs::metadata(&file)
        .ok()
        .filter(|m| m.len() <= 32 << 20)
        .and_then(|_| std::fs::read(&file).ok())
        .and_then(|b| serde_json::from_slice::<References>(&b).ok())
        .filter(|r| r.version == 1 && r.size == index.size && r.mtime == index.mtime);
    let refs = if let Some(cached) = cached {
        cached
    } else {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
        let entries: Vec<_> = pool.install(|| {
            index
                .entries
                .par_iter()
                .filter(|e| e.sub == "7a" && e.usize <= 32 << 20 && e.streams.first().is_some_and(|s| s[2] <= 65536))
                .flat_map_iter(|entry| {
                    let read = || -> Option<Vec<(u64, u64)>> {
                        let mut head = entry.clone();
                        head.streams.truncate(1);
                        head.usize = head.streams[0][2];
                        head.csize = head.streams[0][1];
                        let prefix = Resource::load_sys(archive, &head).ok()?;
                        let schema = Meta::parse(&prefix)?;
                        if !schema.structs.contains_key(&0x82d6fc83) {
                            return None;
                        }
                        let resource = Resource::load_meta(archive, entry).ok()?;
                        let mut meta = Meta::parse(&resource)?;
                        // Decode only the four declared identity fields, never extension arrays or geometry.
                        meta.structs
                            .get_mut(&0x82d6fc83)?
                            .members
                            .retain(|m| [0x069004b2, 0x3594390a, 0x4101ba4d, 0x8bfb6095].contains(&m.hash));
                        Some(
                            meta.objects(0x82d6fc83)
                                .into_iter()
                                .filter_map(|at| reference(&meta.object(0x82d6fc83, at, 15)?))
                                .collect(),
                        )
                    };
                    read().unwrap_or_default()
                })
                .collect()
        });
        let mut entries = entries;
        entries.sort_unstable();
        entries.dedup();
        let refs = References {
            version: 1,
            size: index.size,
            mtime: index.mtime,
            entries,
        };
        ensure!(
            std::fs::metadata(archive)?.len() == index.size,
            "Archive changed while reading stream identities"
        );
        let bytes = serde_json::to_vec(&refs)?;
        ensure!(bytes.len() <= 32 << 20, "Stream identity index exceeds 32 MiB");
        let temp = file.with_extension(format!("json.{}.new", std::process::id()));
        std::fs::write(&temp, bytes)?;
        std::fs::rename(&temp, &file)?;
        refs
    };
    let mut result: HashMap<u64, BTreeSet<u64>> = HashMap::new();
    for (asset, dict) in refs.entries {
        result.entry(asset).or_default().insert(dict);
    }
    Ok(result)
}

fn named_dictionary(names: &[String], key: u64) -> Result<String> {
    let mut found = BTreeSet::new();
    for name in names {
        for (at, _) in name
            .char_indices()
            .filter(|(_, c)| *c == '_')
            .chain(std::iter::once((name.len(), '_')))
        {
            let prefix = &name[..at];
            if !prefix.is_empty() && meta7a::asset_id(prefix) == key {
                found.insert(prefix.to_owned());
            }
        }
    }
    ensure!(
        found.len() == 1,
        "The dictionary reference is known ({key:016x}), but its original stream name has not been verified; no standalone/add-on file was installed"
    );
    Ok(found.into_iter().next().unwrap())
}

pub fn dictionary_target(
    archive: &Path,
    index_dir: &Path,
    index: &ArchiveIndex,
    resource: &Resource,
    member: &str,
) -> Result<Target> {
    let info = drawable::describe(resource);
    let refs = references(archive, index_dir, index)?;
    checked_target(&info.members, member, &refs, Some(index))
}

fn indexed_dictionary<'a>(names: impl Iterator<Item = &'a str>, key: u64) -> Result<String> {
    let mut found = BTreeSet::new();
    for name in names {
        // Native parent archetypes conventionally own a separate children dictionary.
        // Accept either form only when its public asset identifier matches the declared reference.
        for candidate in [name.to_owned(), format!("{name}_children")] {
            if meta7a::asset_id(&candidate) == key {
                found.insert(candidate);
            }
        }
    }
    ensure!(
        found.len() == 1,
        "No unique indexed parent name matches dictionary {key:016x}"
    );
    Ok(found.into_iter().next().unwrap())
}

fn checked_target(
    members: &[String],
    member: &str,
    refs: &HashMap<u64, BTreeSet<u64>>,
    index: Option<&ArchiveIndex>,
) -> Result<Target> {
    ensure!(members.iter().any(|name| name == member), "Member not in dictionary");
    let key = refs
        .get(&meta7a::asset_id(member))
        .filter(|keys| keys.len() == 1)
        .and_then(|keys| keys.first())
        .copied()
        .context("No unambiguous original dictionary stream reference for this member; no add-on file was installed")?;
    ensure!(
        members.iter().all(|name| refs
            .get(&meta7a::asset_id(name))
            .is_some_and(|keys| keys.len() == 1 && keys.contains(&key))),
        "Grouped members disagree on their original dictionary stream"
    );
    Ok(Target {
        name: named_dictionary(members, key).or_else(|error| {
            let Some(index) = index else {
                return Err(error);
            };
            indexed_dictionary(
                index
                    .entries
                    .iter()
                    .flat_map(|entry| entry.name.iter().chain(entry.members.iter()))
                    .map(String::as_str),
                key,
            )
        })?,
        extension: "zdd".into(),
        key,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn container_name_is_verified_against_metadata_not_first_member() {
        let names = vec![
            "synthetic_group_children_roof_lod".into(),
            "synthetic_building_lod".into(),
        ];
        assert_eq!(
            named_dictionary(&names, meta7a::asset_id("synthetic_group_children")).unwrap(),
            "synthetic_group_children"
        );
        assert!(named_dictionary(&names, 123).is_err());
    }
    #[test]
    fn grouped_replacements_use_dictionary_type_and_reject_conflicting_members() {
        let names = vec![
            "synthetic_group_children_roof_lod".into(),
            "synthetic_building_lod".into(),
        ];
        let key = meta7a::asset_id("synthetic_group_children");
        let mut refs: HashMap<_, _> = names
            .iter()
            .map(|name: &String| (meta7a::asset_id(name), BTreeSet::from([key])))
            .collect();
        let target = checked_target(&names, &names[1], &refs, None).unwrap();
        assert_eq!(
            (target.name.as_str(), target.extension.as_str()),
            ("synthetic_group_children", "zdd")
        );
        refs.get_mut(&meta7a::asset_id(&names[0])).unwrap().insert(12);
        assert!(checked_target(&names, &names[1], &refs, None).is_err());
        assert!(checked_target(&names, "unrelated", &refs, None).is_err());
        refs.remove(&meta7a::asset_id(&names[1]));
        assert!(checked_target(&names, &names[1], &refs, None).is_err());
    }

    #[test]
    fn indexed_parent_children_dictionary_requires_an_exact_identity_match() {
        let parent = "synthetic_region_slod2";
        let key = meta7a::asset_id("synthetic_region_slod2_children");
        assert_eq!(
            indexed_dictionary([parent, parent, "unrelated"].into_iter(), key).unwrap(),
            "synthetic_region_slod2_children"
        );
        assert!(indexed_dictionary([parent].into_iter(), key + 1).is_err());
        assert_eq!(
            indexed_dictionary(["synthetic_group"].into_iter(), meta7a::asset_id("synthetic_group")).unwrap(),
            "synthetic_group"
        );
    }

    #[test]
    fn only_the_measured_dictionary_reference_form_is_accepted() {
        let mut value = serde_json::json!({"069004b2":{"tag":3},"8bfb6095":"0000000000000012","3594390a":"0000000000000034","4101ba4d":"0000000000000034"});
        assert_eq!(reference(&value), Some((18, 52)));
        value["4101ba4d"] = "0000000000000056".into();
        assert!(reference(&value).is_none());
        value["4101ba4d"] = "0000000000000034".into();
        value["069004b2"]["tag"] = 2.into();
        assert!(reference(&value).is_none());
    }
}
