//! Read the installed metadata bytes. Never change a mod or invent source filenames.
use crate::mod_preview::Choice;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sixng_core::{
    export::Workspace,
    meta7a::{self, Meta},
    resource::Resource,
};
use std::{collections::BTreeSet, path::Path};

const LINK: u32 = 0xda592d57;
const GROUP: u32 = 0x865400aa;
const PATTERN: u32 = 0x0f93517e;
const COMPILED: u32 = 0x35113883;
const NAME: u32 = 0xe6e17f14;
const GROUPS: u32 = 0xdd466dfe;
const PATTERNS: u32 = 0x1ff6a884;

pub struct Preview {
    pub text: String,
    pub choices: Vec<Choice>,
    pub selected: String,
}

pub fn stored(bytes: &[u8]) -> Result<Resource> {
    ensure!(
        bytes.len() >= 16 && &bytes[..4] == b"RSC8" && bytes[4..8] == [3, 31, 0, 0],
        "Expected a stored RSC8 metadata replacement"
    );
    let word = |i| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
    let (s, g) = (word(8), word(12));
    ensure!((s & 15) == 0 && (g & 15) == 3, "Unsupported metadata section flags");
    let (s, g) = ((s & !15) as usize, (g & !15) as usize);
    ensure!(
        s > 0 && s <= 256 << 20 && g == 0 && bytes.len() == 16 + s,
        "Metadata section lengths do not match"
    );
    let r = Resource {
        sys: bytes[16..].to_vec(),
        gfx: Vec::new(),
        gfx_base: 0,
    };
    ensure!(
        crate::resource_guide::bounded_schema(&r),
        "Metadata schema bounds are invalid"
    );
    let m = Meta::parse(&r).context("Stored metadata could not be decoded")?;
    ensure!(
        crate::resource_guide::safe_meta(&m),
        "Metadata block bounds are invalid"
    );
    Ok(r)
}
fn field(m: &Meta<'_>, h: u32, key: u32) -> Result<usize> {
    Ok(m.structs
        .get(&h)
        .context("Record type is absent")?
        .members
        .iter()
        .find(|f| f.hash == key)
        .context("Record field is absent")?
        .off as usize)
}
fn named(m: &Meta<'_>, h: u32, key: u32) -> Option<usize> {
    let off = field(m, h, NAME).ok()?;
    let a: Vec<_> = m.objects(h).into_iter().filter(|at| m.r.u32(at + off) == key).collect();
    (a.len() == 1).then(|| a[0])
}
fn hash_array(m: &Meta<'_>, h: u32, at: usize, key: u32) -> Result<Vec<u32>> {
    let f = m
        .structs
        .get(&h)
        .context("Record type absent")?
        .members
        .iter()
        .find(|f| f.hash == key)
        .context("Array field absent")?;
    let p = at + f.off as usize;
    let (n, ref_) = match f.ty {
        0x5c => (m.r.u32(p) as usize, m.r.u64(p + 8)),
        0x52 => (m.r.u16(p + 8) as usize, m.r.u64(p)),
        _ => anyhow::bail!("Unsupported hash array"),
    };
    ensure!(n <= 4096, "Hash array is too large");
    if n == 0 {
        return Ok(Vec::new());
    }
    let (_, base) = m.ptr(ref_).context("Invalid array reference")?;
    ensure!(
        base.checked_add(n * 4).is_some_and(|end| end <= m.r.sys.len()),
        "Array is truncated"
    );
    Ok((0..n).map(|i| m.r.u32(base + i * 4)).collect())
}
fn bone_name(h: u32) -> Value {
    let bones = [
        "boot",
        "boot_mesh",
        "boot_latch",
        "boot_breakin",
        "taillight_l",
        "taillight_r",
        "taillight_l_glass",
        "taillight_r_glass",
        "brakelight_l",
        "brakelight_r",
        "brakelight_m",
        "brakelight_m_glass",
        "reversinglight_l",
        "reversinglight_r",
        "indicator_lr",
        "indicator_rr",
        "headlight_l",
        "headlight_r",
        "drlight_lf",
        "drlight_rf",
        "indicator_lf",
        "indicator_rf",
    ];
    json!({"identifier":format!("0x{h:08x}"),"name":bones.iter().find(|s|meta7a::joaat(s)==h)})
}
fn compiled(m: &Meta<'_>, vehicle: &str) -> Result<Value> {
    let candidates: Vec<_> = m
        .objects(COMPILED)
        .into_iter()
        .filter(|at| m.r.u64(at + 8) == meta7a::asset_id(vehicle))
        .collect();
    if candidates.is_empty() {
        return Ok(json!({"presentInThisResource":false}));
    }
    ensure!(candidates.len() == 1, "Multiple compiled bulb maps for this vehicle");
    let at = candidates[0];
    let n = m.r.u32(at + 0x70) as usize;
    ensure!(n <= 16384, "Bulb point array is too large");
    let (_, p) = m.ptr(m.r.u64(at + 0x78)).context("Bulb point reference is invalid")?;
    ensure!(
        p.checked_add(n * 16).is_some_and(|end| end <= m.r.sys.len()),
        "Bulb point array is truncated"
    );
    let points: Vec<_> = (0..n)
        .map(|i| {
            [
                m.r.f32(p + i * 16),
                m.r.f32(p + i * 16 + 4),
                m.r.f32(p + i * 16 + 8),
                m.r.f32(p + i * 16 + 12),
            ]
        })
        .collect();
    let buckets = m.r.u32(at + 0xa0) as usize;
    ensure!(buckets <= 128, "Bulb map is too large");
    let (_, base) = m.ptr(m.r.u64(at + 0xa8)).context("Bulb map reference is invalid")?;
    ensure!(
        base.checked_add(buckets * 0x110)
            .is_some_and(|end| end <= m.r.sys.len()),
        "Bulb map is truncated"
    );
    let mut entries = Vec::new();
    for b in 0..buckets {
        for k in 0..16 {
            let q = base + b * 0x110;
            if m.r.sys[q + k] & 128 != 0 {
                continue;
            }
            let key = m.r.u32(q + 16 + 16 * k);
            let value = m.r.u64(q + 24 + 16 * k);
            let first = (value & 65535) as usize;
            let count = ((value >> 16) & 65535) as usize;
            ensure!(first + count <= points.len(), "Bulb map range exceeds point array");
            entries.push(json!({"bone":bone_name(key),"packedValue":format!("0x{value:016x}"),"firstPoint":first,"pointCount":count,"index":(value>>32)&65535,"flag49":value&(1<<49)!=0,"flag50":value&(1<<50)!=0}));
        }
    }
    Ok(
        json!({"presentInThisResource":true,"schema":"0x35113883","recordOffset":format!("0x{at:x}"),"pointCount":n,"bones":entries,"pointsXYZPhase":points}),
    )
}
fn vehicle(m: &Meta<'_>, name: &str, keys: &[u32], library: Option<&Meta<'_>>) -> Result<Value> {
    let positions: Vec<_> = keys.iter().filter_map(|key| named(m, LINK, *key)).collect();
    let mut groups = Vec::new();
    let mut patterns = Vec::new();
    let mut links = Vec::new();
    let mut used = BTreeSet::new();
    for at in positions {
        links.push(crate::resource_guide::imported_record_value(m, LINK, at)?);
        for (h, key, rows) in [(GROUP, GROUPS, &mut groups), (PATTERN, PATTERNS, &mut patterns)] {
            for id in hash_array(m, LINK, at, key)? {
                if !used.insert((h, id)) {
                    continue;
                }
                let found = named(m, h, id)
                    .map(|at| (m, at))
                    .or_else(|| library.and_then(|l| named(l, h, id).map(|at| (l, at))));
                rows.push(match found{
    Some((source,pos))=>json!({"identifier":format!("0x{id:08x}"),"recordOffset":format!("0x{pos:x}"),"values":crate::resource_guide::imported_record_value(source,h,pos)?}),
    None=>json!({"identifier":format!("0x{id:08x}"),"recordInThisResource":false,"note":"Reference to another native metadata resource"})
   });
            }
        }
    }
    Ok(
        json!({"vehicle":name,"lightLinks":links,"lampGroups":groups,"operatingPatterns":patterns,"compiledBulbMap":compiled(m,name)?}),
    )
}
fn differences(path: &str, before: &Value, after: &Value, out: &mut Vec<Value>) {
    if before == after {
        return;
    }
    if let (Some(a), Some(b)) = (before.as_object(), after.as_object()) {
        let keys: BTreeSet<_> = a.keys().chain(b.keys()).collect();
        for key in keys {
            if key == "recordOffset" {
                continue;
            }
            differences(
                &format!("{path}/{key}"),
                &a.get(key).cloned().unwrap_or(Value::Null),
                &b.get(key).cloned().unwrap_or(Value::Null),
                out,
            )
        }
    } else if let (Some(a), Some(b)) = (before.as_array(), after.as_array()) {
        if a.len() == b.len() && a.len() < 256 {
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                differences(&format!("{path}/{i}"), x, y, out)
            }
        } else {
            out.push(json!({"field":path,"originalCount":a.len(),"replacementCount":b.len(),"note":"Open the vehicle records to inspect the full arrays"}))
        }
    } else {
        out.push(json!({"field":path,"original":before,"replacement":after}))
    }
}
fn originals(game: &Path, work: &Path) -> Result<Vec<(String, Resource)>> {
    let workspace = Workspace::new(game, work);
    let archive = workspace.resolve("packs.rpf")?;
    let guide = crate::resource_guide::archive_guide(&archive.path, "packs.rpf", work)?;
    let index = crate::index_cache::load(&work.join("index"), "packs.rpf")?;
    let mut result = Vec::new();
    for label in guide.labels.iter().filter(|l| {
        ["vehicles.data", "common-vehicle.data"].contains(&l.name.as_str())
            || (l.name == "vehicle-info.data"
                && l.folders
                    .iter()
                    .any(|s| ["buffalo6", "gauntlet4"].contains(&s.as_str())))
    }) {
        let entry = index
            .entries
            .iter()
            .find(|e| e.off == label.offset)
            .context("Original resource is not indexed")?;
        let r = Resource::load_sys(&archive.path, entry)?;
        let owner = label
            .folders
            .iter()
            .find(|s| ["buffalo6", "gauntlet4"].contains(&s.as_str()))
            .map(|s| format!("{s}: "))
            .unwrap_or_default();
        result.push((format!("{owner}packs.rpf@{:x}", entry.off), r));
    }
    Ok(result)
}
pub fn preview(game: &Path, work: &Path, path: &Path, selection: Option<&str>) -> Result<Preview> {
    let bytes = crate::mod_preview::read(path)?;
    let r = stored(&bytes)?;
    let m = Meta::parse(&r).context("Metadata could not be decoded")?;
    let has_links = m.structs.contains_key(&LINK);
    let names = ["buffalo6", "gauntlet4"];
    let mut choices = Vec::new();
    for (key, name) in [
        ("metadata:changes", "Changes · Buffalo6 & Gauntlet4"),
        ("metadata:buffalo6", "Buffalo6 · current records"),
        ("metadata:gauntlet4", "Gauntlet4 · current records"),
        ("metadata:schema", "Schema · record types"),
    ] {
        if has_links || key == "metadata:schema" {
            choices.push(Choice {
                key: key.into(),
                name: name.into(),
                member: None,
                lod: 0,
                archive: None,
                offset: 0,
            })
        }
    }
    let selected = selection
        .filter(|s| choices.iter().any(|c| c.key == *s))
        .unwrap_or(&choices[0].key)
        .to_owned();
    let mut value = json!({"streamFilename":path.file_name().and_then(|s|s.to_str()),"format":"Stored RSC8 / PRD0 metadata","view":"Decoded from the selected replacement file; read only","naming":".zmt is the streaming replacement extension. Original archive filenames are not established by this wrapper.","fieldLabels":"Known names are shown with identifiers. Unknown fields keep their identifiers; ~ marks suggested names."});
    if path.file_stem().and_then(|s| s.to_str()) == Some("lights_and_vehicleinfo") {
        value["nativeResource"] = json!({"streamIdentity":"lights_and_vehicleinfo","identifier":"0x5a9affd1"});
    }
    let original = originals(game, work);
    let resources = original.as_ref().ok();
    let parsed: Vec<_> = resources
        .into_iter()
        .flatten()
        .filter_map(|(source, r)| Meta::parse(r).map(|m| (source, m)))
        .collect();
    let keys_for = |name: &str| -> Vec<u32> {
        parsed
            .iter()
            .filter(|(source, _)| source.starts_with(&format!("{name}: ")))
            .flat_map(|(_, own)| own.objects(LINK).into_iter().map(|at| own.r.u32(at + 8)))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    };
    if selected == "metadata:schema" {
        value["schema"] = m.schema()
    } else if selected == "metadata:changes" {
        let base = parsed
            .iter()
            .filter(|(source, _)| !source.contains(':'))
            .max_by_key(|(_, m)| m.objects(0xe59aa857).len());
        let common = parsed.iter().max_by_key(|(_, m)| m.objects(GROUP).len());
        let mut cars = Vec::new();
        for name in names {
            let keys = keys_for(name);
            let current = vehicle(&m, name, &keys, common.map(|(_, m)| m))?;
            let mut changes = Vec::new();
            let baseline = base
                .map(|(_, b)| vehicle(b, name, &keys, common.map(|(_, m)| m)))
                .transpose()?;
            if let Some(old) = &baseline {
                differences("", old, &current, &mut changes)
            }
            let mut map_summary = current["compiledBulbMap"].clone();
            if let Some(o) = map_summary.as_object_mut() {
                o.remove("pointsXYZPhase");
            }
            cars.push(json!({"vehicle":name,"originalSource":base.map(|(s,_)|s.as_str()),"changedFields":changes,"currentLightLinks":current["lightLinks"],"compiledBulbMap":map_summary,"baselineAvailable":baseline.is_some()}));
        }
        value["vehicles"] = json!(cars);
        if let Err(e) = original {
            value["comparisonNote"] = json!(format!(
                "Original comparison unavailable: {e:#}. Current records are still read from the replacement."
            ))
        }
    } else {
        let name = selected.trim_start_matches("metadata:");
        let keys = keys_for(name);
        let common = parsed.iter().max_by_key(|(_, m)| m.objects(GROUP).len());
        value["currentRecords"] = vehicle(&m, name, &keys, common.map(|(_, m)| m))?;
        value["linkOwnershipSources"] = json!(
            parsed
                .iter()
                .filter(|(s, _)| s.starts_with(&format!("{name}: ")))
                .map(|(s, _)| s.as_str())
                .collect::<Vec<_>>()
        );
    }
    Ok(Preview {
        text: serde_json::to_string_pretty(&value)?,
        choices,
        selected,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_and_model_resources_are_not_metadata() {
        assert!(stored(b"RSC8").is_err());
        let mut b = vec![0; 32];
        b[..8].copy_from_slice(b"RSC8\x03\x1f\0\0");
        assert!(stored(&b).is_err());
        b[4] = 0xb1;
        assert!(stored(&b).is_err());
    }
    #[test]
    fn differences_keep_values_and_report_array_changes() {
        let mut out = Vec::new();
        differences(
            "",
            &json!({"gain":1.0,"enabled":false,"same":7}),
            &json!({"gain":2.0,"enabled":true,"same":7}),
            &mut out,
        );
        assert_eq!(out.len(), 2);
        assert_eq!(out.iter().find(|v| v["field"] == "/gain").unwrap()["replacement"], 2.0);
    }
}
