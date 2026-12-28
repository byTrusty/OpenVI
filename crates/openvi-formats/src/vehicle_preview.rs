//! Assemble imported vehicles through the same configuration fitter as the vehicle catalog.
//! A disposable bundle contains only the referenced model streams. Original archives and
//! installed mods are read-only; the selected imported body replaces its original entry.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sixng_core::{drawable, export::Workspace, meta7a, resource::Resource, scan::Entry, vehexport, vehicles};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

fn record(game: &Path, work: &Path, model: &str) -> Result<Value> {
    let table = work.join("catalog/vehicles/vehicles.json");
    if crate::model::stale(&table, &[game.join("packs.rpf"), game.join("data.rpf")]) {
        crate::catalog::vehicle_catalog(game, work, |_, _, _, _| {})?;
    }
    let all: Value = serde_json::from_slice(&std::fs::read(table)?)?;
    let hash = format!("{:08x}", meta7a::joaat(model));
    let mut vehicle = all["vehicles"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| {
            v["model"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(model))
                || v["model_hash"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(&hash))
        })
        .cloned()
        .context("Vehicle has no configuration record")?;
    vehicle["model"] = model.into();
    crate::model::resolve_vehicle_wheel_names(&mut vehicle, &vehicles::model_names(&Workspace::new(game, work)));
    Ok(vehicle)
}

/// Every configuration is assembled on each LOD of the selected imported resource.
pub fn choices(game: &Path, work: &Path, source: &Path) -> Result<Vec<crate::mod_preview::Choice>> {
    let resource = crate::mod_preview::resource(source)?;
    let info = sixng_core::drawable::describe(&resource);
    let Some(name) = info.name.as_deref().filter(|_| info.tag.as_deref() == Some("ft")) else {
        return Ok(Vec::new());
    };
    let model = stem(name);
    let Ok(vehicle) = record(game, work, model) else {
        return Ok(Vec::new());
    };
    Ok(vehicle["configurations"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .flat_map(|(config, _)| {
            crate::mod_preview::choices(&resource)
                .unwrap_or_default()
                .into_iter()
                .map(move |lod| crate::mod_preview::Choice {
                    key: format!("vehicle:{model}:{config}:{}", lod.lod),
                    name: format!("{name} · LOD {} · Config {} (assembled)", lod.lod, config + 1),
                    member: None,
                    lod: lod.lod,
                    archive: None,
                    offset: 0,
                })
        })
        .collect())
}

fn stem(name: &str) -> &str {
    name.strip_suffix("_mid")
        .or_else(|| name.strip_suffix("_hi"))
        .unwrap_or(name)
}

/// One entry per model stem, preferring the requested resource level. The existing
/// fitter accepts HI/base names, so aliases are used only inside this disposable index.
fn level_entries(entries: Vec<Entry>, mid: bool) -> Vec<Entry> {
    let rank = |name: &str| {
        if mid {
            if name.ends_with("_mid") {
                3
            } else if name.ends_with("_hi") {
                2
            } else {
                1
            }
        } else if name.ends_with("_hi") {
            3
        } else if !name.ends_with("_mid") {
            2
        } else {
            0
        }
    };
    let mut selected: HashMap<String, Entry> = HashMap::new();
    for entry in entries {
        let Some(name) = entry.name.as_deref() else { continue };
        if rank(name) == 0 {
            continue;
        }
        let key = stem(name).to_owned();
        let score = (rank(name), entry.usize, std::cmp::Reverse(entry.off));
        if selected.get(&key).is_none_or(|old| {
            score
                > (
                    rank(old.name.as_deref().unwrap_or("")),
                    old.usize,
                    std::cmp::Reverse(old.off),
                )
        }) {
            selected.insert(key, entry);
        }
    }
    let mut selected: Vec<_> = selected.into_values().collect();
    selected.sort_by_key(|e| e.off);
    selected
}

/// Expose only the requested main drawable LOD to the existing configuration fitter.
/// This edits a disposable resource, never the imported file or the game archive.
fn select_lod(resource: &mut Resource, requested: usize, strict: bool) -> Result<usize> {
    ensure!(requested < 4, "Invalid drawable LOD");
    let info = drawable::describe(resource);
    let levels: Vec<_> = info.models.iter().filter(|m| !m.part).map(|m| m.lod).collect();
    let lod = if levels.contains(&requested) {
        requested
    } else {
        ensure!(!strict, "Imported body has no LOD {requested}");
        *levels
            .iter()
            .min_by_key(|&&level| level.abs_diff(requested))
            .context("Fitted part has no main drawable LOD")?
    };
    let root = if info.tag.as_deref() == Some("ft") {
        resource
            .sys_off(resource.u64(0x18))
            .context("Fragment has no main drawable")?
    } else {
        0
    };
    let table = root + 0x50;
    ensure!(table + 32 <= resource.sys.len(), "Truncated drawable LOD table");
    let pointer = resource.u64(table + 8 * lod);
    ensure!(resource.sys_off(pointer).is_some(), "Invalid drawable LOD pointer");
    resource.sys[table..table + 32].fill(0);
    resource.sys[table..table + 8].copy_from_slice(&pointer.to_le_bytes());
    Ok(lod)
}

fn references(value: &Value, hashes: &mut HashSet<u64>, names: &mut HashSet<String>) {
    match value {
        Value::String(s) => {
            if matches!(s.len(), 8 | 16)
                && let Ok(hash) = u64::from_str_radix(s, 16)
            {
                hashes.insert(hash);
            }
            names.insert(s.to_ascii_lowercase());
        }
        Value::Array(a) => {
            for v in a {
                references(v, hashes, names);
            }
        }
        Value::Object(o) => {
            for (k, v) in o {
                references(&Value::String(k.clone()), hashes, names);
                references(v, hashes, names);
            }
        }
        _ => {}
    }
}

fn relevant(entry: &Entry, model: &str, hashes: &HashSet<u64>, names: &HashSet<String>) -> bool {
    if !matches!(entry.rtype.as_deref(), Some("ft" | "dr")) {
        return false;
    }
    let Some(name) = entry.name.as_deref() else {
        return false;
    };
    let stem = stem(name);
    stem == model
        || names.contains(stem)
        || hashes.contains(&u64::from(meta7a::joaat(stem)))
        || hashes.contains(&meta7a::asset_id(stem))
}

#[cfg(test)]
fn replacement_streams(file: &mut File, entry: &mut Entry, source: &Path) -> Result<()> {
    let resource = crate::mod_preview::resource(source)?;
    write_streams(file, entry, &resource)
}

fn write_streams(file: &mut File, entry: &mut Entry, resource: &Resource) -> Result<()> {
    entry.streams.clear();
    entry.csize = 0;
    entry.usize = 0;
    for page in [&resource.sys, &resource.gfx].into_iter().filter(|p| !p.is_empty()) {
        let offset = file.stream_position()?;
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(page)?;
        let compressed = encoder.finish()?;
        file.write_all(&compressed)?;
        entry.streams.push([offset, compressed.len() as u64, page.len() as u64]);
        entry.csize += compressed.len() as u64;
        entry.usize += page.len() as u64;
    }
    Ok(())
}

pub fn model(
    game: &Path,
    work: &Path,
    source: &Path,
    choice: &crate::mod_preview::Choice,
    out: &Path,
) -> Result<PathBuf> {
    let fields: Vec<_> = choice.key.split(':').collect();
    ensure!(
        matches!(fields.len(), 3 | 4) && fields[0] == "vehicle",
        "Invalid vehicle configuration selection"
    );
    let (model, config) = (fields[1], fields[2].parse::<usize>()?);
    let lod = fields.get(3).map(|s| s.parse::<usize>()).transpose()?.unwrap_or(0);
    ensure!(lod == choice.lod, "Configuration LOD does not match selection");
    let vehicle = record(game, work, model)?;
    ensure!(
        config < vehicle["configurations"].as_array().map_or(0, Vec::len),
        "Vehicle configuration no longer exists"
    );
    let ws = Workspace::new(game, work);
    let original = ws.resolve(crate::model::VEHICLE_MODELS)?;
    let mut index = crate::index_cache::load(&ws.index_dir(), crate::model::VEHICLE_MODELS)?
        .as_ref()
        .clone();
    let mut hashes = HashSet::new();
    let mut names = HashSet::new();
    references(&vehicle, &mut hashes, &mut names);
    index.entries.retain(|e| relevant(e, model, &hashes, &names));
    let mut imported_resource = crate::mod_preview::resource(source)?;
    let imported = drawable::describe(&imported_resource)
        .name
        .context("Imported fragment has no model name")?;
    ensure!(
        stem(&imported) == model,
        "Imported body does not match the selected vehicle"
    );
    let mid = imported.ends_with("_mid");
    index.entries = level_entries(index.entries, mid);
    let body = index
        .entries
        .iter()
        .filter(|e| e.name.as_deref().is_some_and(|n| stem(n) == model))
        .max_by_key(|e| (e.name.as_deref().is_some_and(|n| n.ends_with("_hi")), e.usize))
        .context("Original vehicle body is not indexed")?
        .off;
    select_lod(&mut imported_resource, lod, true)?;
    let positions = body_positions(&imported_resource)?;
    std::fs::create_dir_all(out)?;
    let bundle = out.join("configuration-streams.bin");
    let mut output = File::create(&bundle)?;
    let mut input = File::open(&original.path)?;
    let mut sources = HashMap::new();
    for entry in &mut index.entries {
        let name = entry.name.clone().context("Fitted model has no name")?;
        let alias = format!("{}_hi", stem(&name));
        if entry.off == body {
            write_streams(&mut output, entry, &imported_resource)?;
            sources.insert(alias.clone(), json!({"name":imported,"lod":lod,"imported":true}));
        } else if mid || lod != 0 {
            let mut resource = Resource::load(&original.path, entry)?;
            let actual_lod = select_lod(&mut resource, lod, false)?;
            write_streams(&mut output, entry, &resource)?;
            sources.insert(alias.clone(), json!({"name":name,"lod":actual_lod,"imported":false}));
        } else {
            for stream in &mut entry.streams {
                ensure!(stream[1] <= 256 << 20, "Vehicle part stream exceeds preview limit");
                input.seek(SeekFrom::Start(stream[0]))?;
                let mut bytes = vec![0; stream[1] as usize];
                input.read_exact(&mut bytes)?;
                stream[0] = output.stream_position()?;
                output.write_all(&bytes)?;
            }
            sources.insert(alias.clone(), json!({"name":name,"lod":0,"imported":false}));
        }
        entry.name = Some(alias);
    }
    output.flush()?;
    let mut archive = original;
    // Keep the archive path relative to the real game root so the existing
    // material resolver finds the original texture stores and colour tables.
    // The resource streams themselves remain in the disposable session folder.
    let relative = crate::model_group::relative(game, &bundle);
    archive.id = relative.to_string_lossy().replace(char::from(92), "/");
    archive.path = game.join(relative);
    ensure!(
        sixng_core::export::game_root(&archive) == game,
        "Configured preview needs the game and preview cache on the same drive; native LOD inspection remains available"
    );
    archive.size = output.metadata()?.len();
    drop(output);
    let file = out.join("model.glb");
    let mut report = vehexport::export_vehicle(
        &archive,
        &index,
        &vehicle,
        config,
        &[],
        &[],
        true,
        &file,
        &crate::model::options(out, false)?,
    )?;
    finish_model(&file, &imported, lod, &positions, &sources)?;
    for piece in report["pieces"].as_array_mut().into_iter().flatten() {
        if let Some(alias) = piece["name"].as_str().map(str::to_owned) {
            let base = alias.split('@').next().unwrap_or(&alias);
            if let Some(source) = sources.get(base) {
                piece["sourceModel"] = source["name"].clone();
                piece["sourceLod"] = source["lod"].clone();
                piece["imported"] = source["imported"].clone();
            }
        }
    }
    report["importedModel"] = json!(imported);
    report["lod"] = json!(lod);
    std::fs::write(out.join("configuration.json"), serde_json::to_vec_pretty(&report)?)?;
    ensure!(file.is_file(), "Configured vehicle preview produced no model");
    Ok(file)
}

/// Preserve the import's exact positions, rather than the original preview decoder's
/// inferred packed-lane interpretation. The fitter only changes the body's indices.
fn body_positions(resource: &Resource) -> Result<HashMap<String, Vec<[f32; 3]>>> {
    let info = drawable::describe(resource);
    let mut positions = HashMap::new();
    for model in info.models.iter().filter(|m| !m.part && m.lod == 0) {
        for &gi in &model.geometries {
            let buffer = &info.buffers[info.geometries[gi].vertex_buffer];
            let header = buffer.mesh_blob.as_ref().context("Unreadable imported vertex layout")?;
            let blob = resource
                .gfx
                .get(buffer.gfx_off as usize..(buffer.gfx_off + buffer.bytes) as usize)
                .context("Imported vertices outside resource")?;
            let count = header.vertex_count_guess.context("Unknown imported vertex count")? as usize;
            positions.insert(
                format!("geom{gi:02}_{:x}", buffer.gfx_off),
                crate::model_import::positions(blob, count)?,
            );
        }
    }
    Ok(positions)
}

fn finish_model(
    file: &Path,
    imported: &str,
    lod: usize,
    positions: &HashMap<String, Vec<[f32; 3]>>,
    sources: &HashMap<String, Value>,
) -> Result<()> {
    let (mut doc, mut binary) = crate::model_group::read(file)?;
    let prefix = format!("{}_hi/", stem(imported));
    let mut accessors = Vec::new();
    for mesh in doc["meshes"].as_array().into_iter().flatten() {
        if let Some(geometry) = mesh["name"].as_str().and_then(|n| n.strip_prefix(&prefix)) {
            let exact = positions
                .get(geometry)
                .context("Configured body geometry does not match the imported LOD")?;
            for p in mesh["primitives"].as_array().into_iter().flatten() {
                accessors.push((
                    p["attributes"]["POSITION"].as_u64().context("Body has no positions")? as usize,
                    exact,
                ));
            }
        }
    }
    ensure!(!accessors.is_empty(), "Configured preview lost the imported body");
    for (index, exact) in accessors {
        let a = &doc["accessors"][index];
        ensure!(
            a["componentType"] == 5126 && a["type"] == "VEC3" && a["count"].as_u64() == Some(exact.len() as u64),
            "Configured body vertex layout changed"
        );
        let view = &doc["bufferViews"][a["bufferView"].as_u64().context("Positions have no buffer view")? as usize];
        let offset = view["byteOffset"].as_u64().unwrap_or(0) as usize + a["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = view["byteStride"].as_u64().unwrap_or(12) as usize;
        let mut bounds = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
        for (i, p) in exact.iter().enumerate() {
            let p = [p[0], p[2], -p[1]];
            for k in 0..3 {
                let at = offset + i * stride + 4 * k;
                binary
                    .get_mut(at..at + 4)
                    .context("Positions outside preview buffer")?
                    .copy_from_slice(&p[k].to_le_bytes());
                bounds[0][k] = bounds[0][k].min(p[k]);
                bounds[1][k] = bounds[1][k].max(p[k]);
            }
        }
        doc["accessors"][index]["min"] = json!(bounds[0]);
        doc["accessors"][index]["max"] = json!(bounds[1]);
    }
    for array in ["meshes", "nodes", "materials"] {
        for item in doc[array].as_array_mut().into_iter().flatten() {
            if let Some(name) = item["name"].as_str().map(str::to_owned) {
                let alias = name.split(['/', '@']).next().unwrap_or(&name);
                if let Some(source) = sources.get(alias) {
                    item["name"] = json!(format!(
                        "{}{}",
                        source["name"].as_str().unwrap_or(alias),
                        &name[alias.len()..]
                    ));
                    item["extras"]["sourceModel"] = source["name"].clone();
                    item["extras"]["sourceLod"] = source["lod"].clone();
                }
            }
        }
    }
    doc["extras"]["importedModel"] = json!(imported);
    doc["extras"]["lod"] = json!(lod);
    crate::model_group::write(file, &doc, &binary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(name: &str, off: u64) -> Entry {
        Entry {
            id: name.into(),
            off,
            csize: 0,
            usize: 100,
            streams: vec![],
            kind: sixng_core::classify::Kind::Resource,
            sub: "".into(),
            ext: "zft".into(),
            name: Some(name.into()),
            rtype: Some("ft".into()),
            members: vec![],
        }
    }

    #[test]
    fn mid_assembly_prefers_mid_parts_and_reports_explicit_hi_fallbacks() {
        let entries = vec![
            entry("body_hi", 1),
            entry("body_mid", 2),
            entry("bumper_hi", 3),
            entry("bumper_mid", 4),
            entry("rim_hi", 5),
        ];
        let mid = level_entries(entries.clone(), true);
        assert_eq!(
            mid.iter().filter_map(|e| e.name.as_deref()).collect::<Vec<_>>(),
            ["body_mid", "bumper_mid", "rim_hi"]
        );
        let hi = level_entries(entries, false);
        assert_eq!(
            hi.iter().filter_map(|e| e.name.as_deref()).collect::<Vec<_>>(),
            ["body_hi", "bumper_hi", "rim_hi"]
        );
        let mut hashes = HashSet::new();
        hashes.insert(u64::from(meta7a::joaat("bumper")));
        assert!(relevant(&entry("bumper_mid", 7), "body", &hashes, &HashSet::new()));
        assert!(!relevant(&entry("unrelated_mid", 8), "body", &hashes, &HashSet::new()));
    }

    #[test]
    fn configured_body_retains_exact_import_positions_indices_and_skin() {
        let root = std::env::temp_dir().join(format!("openvi-configured-body-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("model.glb");
        let doc = json!({
            "asset":{"version":"2.0"},"buffers":[{"byteLength":28}],
            "bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":24},{"buffer":0,"byteOffset":24,"byteLength":4}],
            "accessors":[{"bufferView":0,"componentType":5126,"type":"VEC3","count":2}],
            "meshes":[{"name":"body_hi/geom00_80","primitives":[{"attributes":{"POSITION":0,"JOINTS_0":1},"indices":2}]}],
            "nodes":[{"name":"body_hi","mesh":0,"skin":0}],"skins":[{"joints":[2,3]}],"extras":{"configuration":1}
        });
        let mut binary = vec![0; 28];
        binary[24..].copy_from_slice(&[9, 8, 7, 6]);
        crate::model_group::write(&file, &doc, &binary).unwrap();
        let positions = HashMap::from([("geom00_80".into(), vec![[1., 2., 3.], [-4., 5., 6.]])]);
        let sources = HashMap::from([("body_hi".into(), json!({"name":"body_mid","lod":1,"imported":true}))]);
        finish_model(&file, "body_mid", 1, &positions, &sources).unwrap();
        let (after, bytes) = crate::model_group::read(&file).unwrap();
        let values: Vec<_> = bytes[..24]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        assert_eq!(values, [1., 3., -2., -4., 6., -5.]);
        assert_eq!(&bytes[24..], &[9, 8, 7, 6]);
        assert_eq!(after["skins"], doc["skins"]);
        assert_eq!(after["meshes"][0]["primitives"], doc["meshes"][0]["primitives"]);
        assert_eq!(after["meshes"][0]["name"], "body_mid/geom00_80");
        assert_eq!(after["extras"]["lod"], 1);
        assert_eq!(after["accessors"][0]["min"], json!([-4., 3., -5.]));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn temporary_streams_round_trip_both_pages_without_changing_the_import() {
        let root = std::env::temp_dir().join(format!("openvi-configured-streams-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let source = root.join("body.zft");
        let mut bytes = vec![b'R', b'S', b'C', b'8', 0x62, 0x1f, 0, 0];
        bytes.extend(22u32.to_le_bytes());
        bytes.extend(18u32.to_le_bytes());
        bytes.extend([37u8; 16]);
        bytes.extend([91u8; 16]);
        std::fs::write(&source, &bytes).unwrap();
        let mut entry = Entry {
            id: "original".into(),
            off: 123,
            csize: 0,
            usize: 0,
            streams: vec![],
            kind: sixng_core::classify::Kind::Resource,
            sub: "".into(),
            ext: "zft".into(),
            name: Some("example_hi".into()),
            rtype: Some("ft".into()),
            members: vec![],
        };
        let bundle = root.join("streams.bin");
        let mut output = File::create(&bundle).unwrap();
        replacement_streams(&mut output, &mut entry, &source).unwrap();
        drop(output);
        let loaded = sixng_core::resource::Resource::load(&bundle, &entry).unwrap();
        assert_eq!(loaded.sys, [37u8; 16]);
        assert_eq!(loaded.gfx, [91u8; 16]);
        assert_eq!(entry.off, 123);
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        let game = root.join("game");
        let relative = crate::model_group::relative(&game, &bundle);
        let archive = sixng_core::game::ArchiveInfo {
            id: relative.to_string_lossy().replace(char::from(92), "/"),
            path: game.join(relative),
            size: 0,
            container: "rpf9".into(),
        };
        assert_eq!(sixng_core::export::game_root(&archive), game);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn configuration_dependencies_include_named_wheels_and_nested_model_ids() {
        let mut hashes = HashSet::new();
        let mut names = HashSet::new();
        references(
            &json!({"configurations":[{"parts":["rim_sport_01", "tyre_sport_01"]}],"mods":[{"elements":[{"model":"1234abcd","asset":"0123456789abcdef"}]}]}),
            &mut hashes,
            &mut names,
        );
        assert!(names.contains("rim_sport_01"));
        assert!(names.contains("tyre_sport_01"));
        assert!(hashes.contains(&0x1234abcd));
        assert!(hashes.contains(&0x0123456789abcdef));
        assert!(!hashes.contains(&0xdeadbeef));
    }
}
