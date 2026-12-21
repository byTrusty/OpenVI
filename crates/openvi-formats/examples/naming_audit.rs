//! Bounded, read-only audit of self-names in unencrypted metadata. No game payloads are exported.
use anyhow::{Result, ensure};
use sixng_core::{
    meta7a::{self, Meta},
    resource::Resource,
    scan,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(args.len() == 4, "usage: naming_audit <game> <work> <sample-count>");
    let limit: usize = args[3].parse()?;
    ensure!((1..=4096).contains(&limit), "Choose 1..4096 sampled resources");
    let work = Path::new(&args[2]);
    let index = scan::load_index(&scan::index_path(&work.join("index"), "levels.rpf"))?;
    let mut names: BTreeMap<u32, BTreeSet<String>> = BTreeMap::new();
    for entry in &index.entries {
        for name in entry.name.iter().chain(entry.members.iter()) {
            names
                .entry(meta7a::joaat(name))
                .or_default()
                .insert(name.to_ascii_lowercase());
        }
    }
    if let Ok(bytes) = std::fs::read(sixng_core::names::dict_path(work)) {
        let dictionary: sixng_core::names::Dict = serde_json::from_slice(&bytes)?;
        for values in dictionary.names.values() {
            for (name, _) in values {
                names
                    .entry(meta7a::joaat(name))
                    .or_default()
                    .insert(name.to_ascii_lowercase());
            }
        }
    }
    let entries: Vec<_> = index
        .entries
        .iter()
        .filter(|e| e.sub == "7a" && e.usize <= 4 << 20)
        .collect();
    let mut classes = BTreeMap::<String, usize>::new();
    let mut samples = Vec::new();
    let mut errors = 0;
    let mut embedded_matches = 0;
    let mut verified = 0;
    for sample in 0..limit.min(entries.len()) {
        let entry = entries[sample * entries.len() / limit.min(entries.len())];
        let mut head = (*entry).clone();
        head.streams.truncate(1);
        if head.streams[0][2] > 65536 {
            errors += 1;
            continue;
        }
        head.usize = head.streams[0][2];
        head.csize = head.streams[0][1];
        let resource = match Resource::load_sys(&Path::new(&args[1]).join("levels.rpf"), &head) {
            Ok(resource) => resource,
            Err(_) => {
                errors += 1;
                continue;
            }
        };
        let Some(meta) = Meta::parse(&resource) else {
            errors += 1;
            continue;
        };
        let Some((root, at)) = meta.root_block() else {
            errors += 1;
            continue;
        };
        let label = meta7a::struct_name(root)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{root:08x}"));
        *classes.entry(label.clone()).or_default() += 1;
        let own_name = meta.structs[&root]
            .members
            .iter()
            .find(|m| m.hash == meta7a::joaat("name") && matches!(m.ty, 0x15 | 0x4a));
        let field = own_name.map(|m| (m.off, resource.u32(at + m.off as usize)));
        let candidates = field.and_then(|(_, h)| names.get(&h));
        let strings: Vec<_> = resource
            .sys
            .split(|b| *b == 0)
            .filter_map(|b| {
                // Only complete, bounded ASCII strings. Do not concatenate/synthesize names.
                (b.len() >= 3 && b.len() <= 255 && b.iter().all(|c| c.is_ascii_alphanumeric() || b"_-/.:".contains(c)))
                    .then(|| std::str::from_utf8(b).ok())
                    .flatten()
            })
            .collect();
        let embedded: BTreeSet<_> = strings
            .iter()
            .filter(|s| field.is_some_and(|(_, h)| meta7a::joaat(s) == h))
            .copied()
            .collect();
        if !embedded.is_empty() {
            embedded_matches += 1;
        }
        let verified_name = openvi_formats::metadata_names::embedded_map_name(&resource);
        if verified_name.is_some() {
            verified += 1;
        }
        if samples.len() < 16 || candidates.is_some() || !embedded.is_empty() {
            samples.push(serde_json::json!({"offset": format!("{:x}", entry.off), "root": label,
                "root_hash": format!("{root:08x}"), "root_offset": at, "size": meta.structs[&root].size,
                "name_field": field.map(|(offset, hash)| serde_json::json!({"offset": offset, "hash": format!("{hash:08x}")})),
                "candidates": candidates, "verified": verified_name, "embedded_matches": embedded,
                "strings": strings.iter().filter(|s| s.contains('_')).take(12).collect::<Vec<_>>(),
                "descriptor": meta.structs[&root].members.iter().find(|m| m.hash==meta7a::joaat("block") && m.ty==5)
                    .and_then(|m| meta.object(m.extra, at + m.off as usize, 15)),
                "already_named": entry.name,
                "root_members": meta.structs[&root].members.iter().filter(|m| m.hash != 0x100)
                    .map(|m| serde_json::json!({"field":meta7a::field_name(m.hash),"offset":m.off,"type":m.ty})).collect::<Vec<_>>() }));
        }
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({"sampled":limit.min(entries.len()),"errors":errors,
        "classes":classes,"verified":verified,"embedded_matches":embedded_matches,"candidate_names":names.len(),"samples":samples}))?
    );
    Ok(())
}
