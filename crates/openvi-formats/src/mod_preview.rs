//! Disposable previews of imported files. Never mutate a mod, archive, or shared model cache.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sixng_core::{drawable, export::Workspace, gltf, resource::Resource, ttpf};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
};

const LIMIT: u64 = 256 << 20;
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub key: String,
    pub name: String,
    pub member: Option<String>,
    pub lod: usize,
    #[serde(skip)]
    pub archive: Option<String>,
    #[serde(skip)]
    pub offset: u64,
}
pub struct Texture {
    pub hash: u64,
    pub image: PathBuf,
    pub width: u32,
    pub height: u32,
}

pub fn read(path: &Path) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    ensure!(f.metadata()?.len() <= LIMIT, "Import exceeds preview size limit");
    let mut bytes = Vec::new();
    f.by_ref().take(LIMIT + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= LIMIT, "Import changed while reading");
    Ok(bytes)
}
pub fn resource(path: &Path) -> Result<Resource> {
    let bytes = read(path)?;
    crate::model_import::stored(&bytes)
}
fn selected(r: &Resource, member: Option<&str>) -> Result<drawable::DrawableInfo> {
    let mut info = drawable::describe(r);
    if let Some(member) = member {
        drawable::select_member(r, &mut info, member)?;
    }
    Ok(info)
}
pub fn choices(r: &Resource) -> Result<Vec<Choice>> {
    let full = drawable::describe(r);
    let members: Vec<_> = if full.members.is_empty() {
        vec![None]
    } else {
        full.members.iter().map(|s| Some(s.as_str())).collect()
    };
    let mut result = Vec::new();
    for member in members {
        let info = selected(r, member)?;
        let lods: BTreeSet<_> = info.models.iter().filter(|m| !m.part).map(|m| m.lod).collect();
        for lod in lods {
            let name = member.unwrap_or(info.name.as_deref().unwrap_or("Model"));
            result.push(Choice {
                key: format!("{}:{lod}", member.unwrap_or("")),
                name: format!("{name} · LOD {lod}"),
                member: member.map(str::to_owned),
                lod,
                archive: None,
                offset: 0,
            });
        }
    }
    ensure!(!result.is_empty(), "This native asset contains no drawable model");
    Ok(result)
}
pub fn texture(path: &Path, out: &Path) -> Result<Texture> {
    let b = read(path)?;
    ensure!(b.len() >= 512 && &b[..4] == b"DGTX", "Texture import is not DGTX");
    let w = |i| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    ensure!(w(4) == 2 && matches!(w(8), 1 | 2), "Unsupported DGTX version or action");
    let n = w(44) as usize;
    ensure!((1..=32).contains(&n), "Invalid texture piece count");
    let sizes: Vec<_> = (0..n).map(|i| w(48 + 4 * i) as usize).collect();
    ensure!(
        sizes.iter().all(|s| *s > 0 && s % 4096 == 0)
            && sizes.iter().sum::<usize>() == b.len() - 512
            && w(40) as usize == b.len() - 512,
        "Truncated texture payload"
    );
    let (d0, d1) = (w(24), w(28));
    let hash = u64::from_le_bytes(b[16..24].try_into()?);
    let tex = ttpf::TtpfTex {
        hash,
        width: (d0 & 0x3fff) + 1,
        height: ((d0 >> 14) & 0x3fff) + 1,
        dxgi_format: (d1 >> 3) & 127,
        virt: 0,
        size: (b.len() - 512) as u64,
        d0,
        d1,
        loc: 0,
        cube_base: None,
        mips_fixed: None,
    };
    ensure!(
        tex.kind() == 2 && tex.slices() == 1 && tex.width as u64 * tex.height as u64 <= 64 * 1024 * 1024,
        "Texture dimensions/type exceed preview limits"
    );
    let layout = tex.layout().context("Unsupported imported texture layout")?;
    ensure!(
        layout.total == b.len() as u64 - 512 && layout.block_bytes == u64::from(w(12)),
        "Texture layout does not match payload"
    );
    let (rgba, width, height) = ttpf::decode_rgba(&tex, &b[512..], 0)?;
    std::fs::create_dir_all(out)?;
    let image = out.join(format!("{hash:016x}.png"));
    sixng_core::texture::save_png(&image, &rgba, width, height)?;
    Ok(Texture {
        hash,
        image,
        width,
        height,
    })
}
pub fn lookup(game: &Path, work: &Path, name: &str) -> Result<Option<(String, crate::model::ModelLocation)>> {
    if let Ok(Some(found)) = crate::model::find_model(&work.join("index"), name) {
        return Ok(Some(("levels.rpf".into(), found)));
    }
    let ws = Workspace::new(game, work);
    for archive in ws.archives() {
        if archive.id == "levels.rpf" || !ws.is_indexed(&archive) {
            continue;
        }
        if let Ok(found) = crate::model::member_models(&work.join("index"), &archive.id, name, false)
            && let Some(found) = found.into_iter().find(|m| m.name.eq_ignore_ascii_case(name))
        {
            return Ok(Some((archive.id, found)));
        }
    }
    Ok(None)
}
fn has_hash(info: &drawable::DrawableInfo, hash: u64) -> bool {
    used_hashes(info).contains(&hash)
}
fn used_hashes(info: &drawable::DrawableInfo) -> BTreeSet<u64> {
    let used: BTreeSet<_> = info
        .models
        .iter()
        .flat_map(|m| m.shader_indices.iter().copied())
        .collect();
    used.into_iter()
        .filter_map(|i| info.shaders.get(i as usize))
        .flat_map(|s| &s.textures)
        .filter_map(|t| u64::from_str_radix(&t.hash64, 16).ok())
        .collect()
}
pub fn uses_texture(r: &Resource, member: Option<&str>, hash: u64) -> Result<bool> {
    Ok(has_hash(&selected(r, member)?, hash))
}

/// Named drawable users, limited to shaders actually bound by each member's meshes.
pub fn texture_owners(r: &Resource) -> BTreeMap<u64, BTreeSet<String>> {
    let full = drawable::describe(r);
    let members: Vec<_> = if full.members.is_empty() {
        vec![None]
    } else {
        full.members.iter().map(|s| Some(s.as_str())).collect()
    };
    let mut result = BTreeMap::<u64, BTreeSet<String>>::new();
    for member in members {
        let Ok(info) = selected(r, member) else { continue };
        let Some(name) = member.or(info.name.as_deref()) else {
            continue;
        };
        for hash in used_hashes(&info) {
            result.entry(hash).or_default().insert(name.to_owned());
        }
    }
    result
}

/// Metadata-only candidate index shared by descriptions and previews. Candidates
/// are always verified against full, selected drawable geometry before display.
fn shader_candidates(
    archive: &sixng_core::game::ArchiveInfo,
    work: &Path,
    wanted: &BTreeSet<u64>,
    cancelled: &(impl Fn() -> bool + Sync),
) -> Result<BTreeSet<u64>> {
    use rayon::prelude::*;
    use std::io::{Read, Write};
    #[derive(Serialize, Deserialize)]
    struct References {
        version: String,
        offsets: BTreeMap<u64, BTreeSet<u64>>,
    }
    static BUILD: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = BUILD
        .lock()
        .map_err(|_| anyhow::anyhow!("Texture reference index interrupted"))?;
    ensure!(!cancelled(), "Texture lookup changed");
    let file = work.join("index").join(format!(
        "mod-shader-references-{}.json.gz",
        archive.id.replace(['/', '\\'], "_")
    ));
    let archive_version = crate::model::version(&archive.path);
    let version = format!("v3|{archive_version}");
    let saved = std::fs::metadata(&file)
        .ok()
        .filter(|m| m.len() <= 128 << 20)
        .and_then(|_| {
            let mut bytes = Vec::new();
            flate2::read::GzDecoder::new(std::fs::File::open(&file).ok()?)
                .take((256 << 20) + 1)
                .read_to_end(&mut bytes)
                .ok()?;
            (bytes.len() <= 256 << 20).then_some(bytes)
        })
        .and_then(|b| serde_json::from_slice::<References>(&b).ok())
        .filter(|c| {
            c.version == version
                || c.version == format!("v1|{archive_version}")
                || c.version == format!("v2|{archive_version}")
        });
    let fresh = saved.is_none();
    let mut refs = if let Some(saved) = saved {
        saved
    } else {
        let index = crate::index_cache::load(&work.join("index"), &archive.id)?;
        let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
        let rows: Vec<_> = pool.install(|| {
            index
                .entries
                .par_iter()
                .filter(|e| matches!(e.rtype.as_deref(), Some("dr" | "ft" | "dd")))
                .filter_map(|e| {
                    if cancelled() {
                        return None;
                    }
                    if !e.members.is_empty() || e.rtype.as_deref() == Some("dd") {
                        let r = Resource::load(&archive.path, e).ok()?;
                        return Some((e.off, texture_owners(&r).keys().copied().collect()));
                    }
                    let r = Resource::load_sys(&archive.path, e).ok()?;
                    let hashes: BTreeSet<_> = drawable::find_shaders(&r)
                        .iter()
                        .flat_map(|s| &s.textures)
                        .filter_map(|t| u64::from_str_radix(&t.hash64, 16).ok())
                        .collect();
                    Some((e.off, hashes))
                })
                .collect()
        });
        ensure!(!cancelled(), "Texture lookup changed");
        let mut refs = References {
            version: version.clone(),
            offsets: BTreeMap::new(),
        };
        for (offset, hashes) in rows {
            for hash in hashes {
                refs.offsets.entry(hash).or_default().insert(offset);
            }
        }
        refs
    };
    let upgrade = refs.version != version;
    if upgrade {
        // Dictionary shader arrays are selected through their member roots;
        // metadata-only scans cannot enumerate those bindings reliably.
        let index = crate::index_cache::load(&work.join("index"), &archive.id)?;
        let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
        let rows: Vec<_> = pool.install(|| {
            index
                .entries
                .par_iter()
                .filter(|e| !e.members.is_empty() || e.rtype.as_deref() == Some("dd"))
                .filter_map(|e| {
                    if cancelled() {
                        return None;
                    }
                    let r = Resource::load(&archive.path, e).ok()?;
                    Some((e.off, texture_owners(&r).keys().copied().collect::<Vec<_>>()))
                })
                .collect()
        });
        ensure!(!cancelled(), "Texture lookup changed");
        for (offset, hashes) in rows {
            for hash in hashes {
                refs.offsets.entry(hash).or_default().insert(offset);
            }
        }
        refs.version = version;
    }
    if upgrade || fresh {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&serde_json::to_vec(&refs)?)?;
        std::fs::write(&file, encoder.finish()?)?;
    }
    Ok(wanted
        .iter()
        .filter_map(|hash| refs.offsets.get(hash))
        .flatten()
        .copied()
        .collect())
}

/// Resolve a batch in one read-only pass, retaining only small, versioned name metadata.
pub fn indexed_texture_owners(
    game: &Path,
    work: &Path,
    wanted: &BTreeSet<u64>,
    cancelled: impl Fn() -> bool + Sync,
) -> Result<BTreeMap<u64, Vec<String>>> {
    use rayon::prelude::*;
    let ws = Workspace::new(game, work);
    let mut archives: Vec<_> = ws.archives().into_iter().filter(|a| ws.is_indexed(a)).collect();
    archives.sort_by_key(|a| a.id != "levels.rpf");
    let version = "full-resource-users-v4|".to_owned()
        + &archives
            .iter()
            .map(|a| format!("{}:{}", a.id, crate::model::version(&a.path)))
            .collect::<Vec<_>>()
            .join("|");
    #[derive(Serialize, Deserialize)]
    struct Owners {
        version: String,
        names: BTreeMap<u64, Vec<String>>,
    }
    let file = work.join("index/mod-texture-owners-v1.json");
    let mut cache = std::fs::metadata(&file)
        .ok()
        .filter(|m| m.len() <= 8 << 20)
        .and_then(|_| std::fs::read(&file).ok())
        .and_then(|b| serde_json::from_slice::<Owners>(&b).ok())
        .filter(|c| c.version == version)
        .unwrap_or_else(|| Owners {
            version,
            names: BTreeMap::new(),
        });
    let missing: BTreeSet<_> = wanted
        .iter()
        .filter(|h| !cache.names.contains_key(h))
        .copied()
        .collect();
    if !missing.is_empty() {
        let mut names = BTreeMap::<u64, BTreeSet<String>>::new();
        let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
        for archive in archives {
            ensure!(!cancelled(), "Description request changed");
            let remaining: BTreeSet<_> = missing.difference(&names.keys().copied().collect()).copied().collect();
            if remaining.is_empty() {
                break;
            }
            let candidates = shader_candidates(&archive, work, &remaining, &cancelled)?;
            let index = crate::index_cache::load(&work.join("index"), &archive.id)?;
            let found: Vec<_> = pool.install(|| {
                index
                    .entries
                    .par_iter()
                    .filter(|e| candidates.contains(&e.off))
                    .filter_map(|e| {
                        if cancelled() {
                            return None;
                        }
                        let r = Resource::load(&archive.path, e).ok()?;
                        Some(
                            texture_owners(&r)
                                .into_iter()
                                .filter(|(h, _)| missing.contains(h))
                                .collect::<Vec<_>>(),
                        )
                    })
                    .collect()
            });
            for (hash, users) in found.into_iter().flatten() {
                let known = names.entry(hash).or_default();
                known.extend(users);
                while known.len() > 3 {
                    known.pop_last();
                }
            }
        }
        ensure!(!cancelled(), "Description request changed");
        for hash in missing {
            cache
                .names
                .insert(hash, names.remove(&hash).unwrap_or_default().into_iter().collect());
        }
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::write(&file, serde_json::to_vec(&cache)?)?;
    }
    Ok(cache.names.into_iter().filter(|(h, _)| wanted.contains(h)).collect())
}
/// Search only already-indexed, readable resource pages; preserve a versioned metadata-only result.
pub fn texture_models(game: &Path, work: &Path, hash: u64, cancelled: impl Fn() -> bool + Sync) -> Result<Vec<Choice>> {
    use rayon::prelude::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let ws = Workspace::new(game, work);
    let mut archives: Vec<_> = ws.archives().into_iter().filter(|a| ws.is_indexed(a)).collect();
    archives.sort_by_key(|a| a.id != "levels.rpf");
    let version = format!(
        "full-resource-users-v4|{}",
        archives
            .iter()
            .map(|a| format!("{}:{}", a.id, crate::model::version(&a.path)))
            .collect::<Vec<_>>()
            .join("|")
    );
    let cache = work.join("index").join(format!("mod-texture-users-{hash:016x}.json"));
    #[derive(Serialize, Deserialize)]
    struct Cache {
        version: String,
        models: Vec<(String, u64, String, Option<String>)>,
    }
    let saved = std::fs::read(&cache)
        .ok()
        .and_then(|b| serde_json::from_slice::<Cache>(&b).ok())
        .filter(|c| c.version == version);
    let rows = if let Some(saved) = saved {
        saved.models
    } else {
        let count = AtomicUsize::new(0);
        let mut rows = Vec::new();
        let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
        for archive in &archives {
            ensure!(!cancelled(), "Preview selection changed");
            if !rows.is_empty() {
                break;
            }
            let candidates = shader_candidates(archive, work, &BTreeSet::from([hash]), &cancelled)?;
            let index = crate::index_cache::load(&work.join("index"), &archive.id)?;
            let mut found = pool.install(|| {
                index
                    .entries
                    .par_iter()
                    .filter(|e| candidates.contains(&e.off))
                    .flat_map_iter(|e| {
                        if cancelled() || count.load(Ordering::Relaxed) >= 24 {
                            return Vec::new();
                        }
                        let Ok(r) = Resource::load(&archive.path, e) else {
                            return Vec::new();
                        };
                        let info = drawable::describe(&r);
                        if info.members.is_empty() && !has_hash(&info, hash) {
                            return Vec::new();
                        }
                        let members: Vec<_> = if info.members.is_empty() {
                            vec![None]
                        } else {
                            info.members.iter().map(|s| Some(s.as_str())).collect()
                        };
                        members
                            .into_iter()
                            .filter_map(|m| {
                                let selected = selected(&r, m).ok()?;
                                if !has_hash(&selected, hash) {
                                    return None;
                                }
                                count.fetch_add(1, Ordering::Relaxed);
                                Some((
                                    archive.id.clone(),
                                    e.off,
                                    m.map(str::to_owned)
                                        .or_else(|| e.name.clone())
                                        .unwrap_or_else(|| e.id.clone()),
                                    m.map(str::to_owned),
                                ))
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>()
            });
            rows.append(&mut found);
        }
        ensure!(!cancelled(), "Preview selection changed");
        rows.sort();
        rows.dedup();
        rows.truncate(24);
        let encoded = Cache {
            version: version.clone(),
            models: rows.clone(),
        };
        std::fs::write(&cache, serde_json::to_vec(&encoded)?)?;
        rows
    };
    Ok(rows
        .into_iter()
        .map(|(archive, offset, name, member)| Choice {
            key: format!("{archive}@{offset:x}#{}", member.as_deref().unwrap_or("")),
            name,
            archive: Some(archive),
            offset,
            member,
            lod: 0,
        })
        .collect())
}

fn rgba(doc: &Value, bin: &[u8], index: &Value) -> Option<Vec<[u8; 4]>> {
    let a = &doc["accessors"][index.as_u64()? as usize];
    if a["componentType"] != 5121 || a["type"] != "VEC4" {
        return None;
    }
    let v = &doc["bufferViews"][a["bufferView"].as_u64()? as usize];
    let start = v["byteOffset"].as_u64().unwrap_or(0) + a["byteOffset"].as_u64().unwrap_or(0);
    let stride = v["byteStride"].as_u64().unwrap_or(4);
    (0..a["count"].as_u64()?)
        .map(|i| {
            bin.get((start + i * stride) as usize..(start + i * stride + 4) as usize)?
                .try_into()
                .ok()
        })
        .collect()
}
type Tints = HashMap<usize, HashMap<[u8; 8], [u8; 4]>>;
fn tints(doc: &Value, bin: &[u8]) -> Tints {
    let mut result = Tints::new();
    for mesh in doc["meshes"].as_array().into_iter().flatten() {
        let Some(gi) = mesh["name"]
            .as_str()
            .and_then(|s| s.strip_prefix("geom"))
            .and_then(|s| s.split('_').next())
            .and_then(|s| s.parse().ok())
        else {
            continue;
        };
        for p in mesh["primitives"].as_array().into_iter().flatten() {
            let a = &p["attributes"];
            let (Some(c), Some(t)) = (rgba(doc, bin, &a["_COLOR0"]), rgba(doc, bin, &a["COLOR_0"])) else {
                continue;
            };
            let c1 = rgba(doc, bin, &a["_COLOR1"]).unwrap_or(vec![[0; 4]; c.len()]);
            let map = result.entry(gi).or_default();
            for ((c, c1), t) in c.into_iter().zip(c1).zip(t) {
                let mut key = [0; 8];
                key[..4].copy_from_slice(&c);
                key[4..].copy_from_slice(&c1);
                map.insert(key, t);
            }
        }
    }
    result
}

fn embedded_tint(r: &Resource, info: &drawable::DrawableInfo, shader: Option<&u16>) -> Option<Vec<[u8; 4]>> {
    // Resolve new *indices into the existing palette*, rather than requiring a
    // colour key to have occurred on a vertex in the original GLB. Vehicle part
    // palettes use a different lookup and retain the original interpretation.
    if !info.skeleton.is_empty() {
        return None;
    }
    let shader = info.shaders.get(usize::from(*shader?))?;
    let hash = shader
        .textures
        .iter()
        .find(|t| t.param_hash == "2c8d7182")?
        .hash64
        .clone();
    let hash = u64::from_str_radix(&hash, 16).ok()?;
    let texture = sixng_core::texture::find_textures(r)
        .into_iter()
        .find(|t| sixng_core::texture::embedded_hash(r, t) == Some(hash) && t.height == 1)?;
    let rgba = sixng_core::texture::embedded_rgba(r, &texture).ok()?;
    let lin = |v: u8| {
        let v = f32::from(v) / 255.;
        let v = if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        };
        (v * 255. + 0.5) as u8
    };
    Some(
        rgba.as_chunks::<4>()
            .0
            .iter()
            .map(|p| [lin(p[0]), lin(p[1]), lin(p[2]), 255])
            .collect(),
    )
}
fn replace_strings(value: &mut Value, mapped: &HashMap<String, String>) {
    match value {
        Value::String(s) => {
            if let Some(next) = mapped.get(s) {
                *s = next.clone();
            }
        }
        Value::Array(a) => {
            for v in a {
                replace_strings(v, mapped)
            }
        }
        Value::Object(o) => {
            for v in o.values_mut() {
                replace_strings(v, mapped)
            }
        }
        _ => {}
    }
}

/// Apply enabled texture edits to a configured preview's resolved store images.
/// The fitted vehicle has a combined material table, so its image URIs are the
/// stable association; recursively update shader-only image references as well.
pub fn overlay_resolved(preview: &Path, textures: &[Texture]) -> Result<Vec<u64>> {
    let (mut doc, bin) = crate::model_group::read(preview)?;
    let folder = preview.parent().context("Preview has no folder")?;
    let mut mapped = HashMap::new();
    let mut applied = Vec::new();
    for texture in textures {
        let hash = format!("{:016x}", texture.hash);
        let uris: Vec<_> = doc["images"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|image| image["uri"].as_str())
            .filter(|uri| {
                Path::new(uri)
                    .file_stem()
                    .is_some_and(|stem| stem.to_string_lossy().eq_ignore_ascii_case(&hash))
            })
            .map(str::to_owned)
            .collect();
        if uris.is_empty() {
            continue;
        }
        let replacement = format!("overrides/mod-{hash}.png");
        std::fs::create_dir_all(folder.join("overrides"))?;
        std::fs::copy(&texture.image, folder.join(&replacement))?;
        for uri in uris {
            mapped.insert(uri, replacement.clone());
        }
        applied.push(texture.hash);
    }
    replace_strings(&mut doc, &mapped);
    crate::model_group::write(preview, &doc, &bin)?;
    Ok(applied)
}

/// Generate the imported geometry, borrowing the original preview's material interpretation only.
pub fn native_model(
    game: &Path,
    work: &Path,
    path: &Path,
    choice: &Choice,
    out: &Path,
) -> Result<(PathBuf, Vec<String>)> {
    let r = resource(path)?;
    let info = selected(&r, choice.member.as_deref())?;
    let name = choice.member.as_deref().or(info.name.as_deref()).unwrap_or("model");
    let stem = path.file_name().unwrap_or_default().to_string_lossy();
    let stem = stem.strip_suffix(".openvi-disabled").unwrap_or(&stem);
    let stem = Path::new(stem).file_stem().unwrap_or_default().to_string_lossy();
    let found = lookup(game, work, name)?.or(lookup(game, work, &stem)?);
    let mut warnings = Vec::new();
    let mut original = None;
    if let Some((archive, found)) = found {
        let glb = crate::model::model_member_glb(
            game,
            work,
            &archive,
            found.offset,
            choice.member.as_deref().or(found.member.as_deref()),
        )?;
        std::fs::create_dir_all(out)?;
        let packaged = crate::model_package::copy_model(&glb, work, &out.join("model"))?;
        let (doc, bin) = crate::model_group::read(&packaged)?;
        original = Some((glb, packaged, doc, bin));
    } else {
        warnings
            .push("The original material source was not found; showing imported geometry with plain materials.".into());
        std::fs::create_dir_all(out.join("model"))?;
    }
    let palette = original.as_ref().map(|(_, _, d, b)| tints(d, b)).unwrap_or_default();
    let mut groups = Vec::new();
    let mut missing_tints = 0;
    for (mi, model) in info
        .models
        .iter()
        .enumerate()
        .filter(|(_, m)| !m.part && m.lod == choice.lod)
    {
        let mut prims = Vec::new();
        for (slot, &gi) in model.geometries.iter().enumerate() {
            let g = &info.geometries[gi];
            let (vb, ib) = (&info.buffers[g.vertex_buffer], &info.buffers[g.index_buffer]);
            let h = vb.mesh_blob.as_ref().context("Unreadable imported vertex layout")?;
            let v = r
                .gfx
                .get(vb.gfx_off as usize..(vb.gfx_off + vb.bytes) as usize)
                .context("Imported vertex buffer outside resource")?;
            let i = r
                .gfx
                .get(ib.gfx_off as usize..(ib.gfx_off + ib.bytes) as usize)
                .context("Imported index buffer outside resource")?;
            let m = drawable::decode_mesh(v, h, i);
            let tint = if let (Some(palette), Some(c)) = (palette.get(&gi), &m.colors) {
                let c1 = m.colors1.clone().unwrap_or(vec![[0; 4]; c.len()]);
                let mut t: Option<Vec<_>> = c
                    .iter()
                    .zip(c1)
                    .map(|(a, b)| {
                        let mut k = [0; 8];
                        k[..4].copy_from_slice(a);
                        k[4..].copy_from_slice(&b);
                        palette.get(&k).copied()
                    })
                    .collect();
                if t.is_none()
                    && let Some(existing) = embedded_tint(&r, &info, model.shader_indices.get(slot))
                {
                    t = c
                        .iter()
                        .map(|color| existing.get(usize::from(color[2])).copied())
                        .collect();
                }
                if t.is_none() {
                    missing_tints += 1;
                }
                t
            } else {
                None
            };
            prims.push(gltf::TriPrim {
                name: format!("geom{gi:02}_{:x}", vb.gfx_off),
                positions: crate::model_import::positions(v, m.positions.len())?,
                normals: m.normals,
                tangents: m.tangents,
                uvs: m.uvs.into_iter().map(|(_, v)| v).collect(),
                colors: m.colors,
                colors1: m.colors1,
                tint,
                indices: m.indices,
                material: model.shader_indices.get(slot).map(|s| *s as usize),
                joints: m.joints,
                weights: m.weights,
                joints1: m.joints1,
                weights1: m.weights1,
            });
        }
        groups.push(gltf::NodeGroup {
            name: format!("model{mi}"),
            prims,
        });
    }
    ensure!(!groups.is_empty(), "Selected LOD has no geometry");
    if missing_tints > 0 {
        warnings.push(format!(
            "{missing_tints} imported surfaces have new palette values that the original preview cannot interpret."
        ));
    }
    let joints: Vec<_> = info
        .skeleton
        .iter()
        .map(|b| {
            Ok(gltf::Joint {
                name: b.name.clone(),
                parent: b.parent.map(usize::from),
                bind: b.bind_matrix.context("Imported joint has no bind matrix")?,
                pose: None,
            })
        })
        .collect::<Result<_>>()?;
    let materials: Vec<_> = info
        .shaders
        .iter()
        .map(|s| gltf::Material {
            name: format!("shader{:02}_{}", s.index, s.name_hash),
            base_color_uri: None,
            normal_uri: None,
            gltf: json!({"doubleSided":true}),
            extras: Value::Null,
        })
        .collect();
    let file = out.join("model/preview.glb");
    std::fs::write(
        &file,
        gltf::mesh_glb(
            name,
            &groups,
            &materials,
            &joints,
            json!({"importedMod":true,"lod":choice.lod}),
        ),
    )?;
    if let Some((source, packaged, old, _)) = original {
        let (mut doc, bin) = crate::model_group::read(&file)?;
        let mut old_materials = old["materials"].as_array().cloned().unwrap_or_default();
        let mut map = Vec::new();
        for m in doc["materials"].as_array().into_iter().flatten() {
            let index = old_materials
                .iter()
                .position(|o| o["name"] == m["name"])
                .unwrap_or_else(|| {
                    old_materials.push(m.clone());
                    old_materials.len() - 1
                });
            map.push(index);
        }
        for mesh in doc["meshes"].as_array_mut().into_iter().flatten() {
            for p in mesh["primitives"].as_array_mut().into_iter().flatten() {
                if let Some(index) = p["material"].as_u64() {
                    p["material"] = json!(map[index as usize]);
                }
            }
        }
        doc["materials"] = json!(old_materials);
        for key in ["images", "textures", "samplers", "extensionsUsed", "extensionsRequired"] {
            if !old[key].is_null() {
                doc[key] = old[key].clone();
            }
        }
        crate::model_group::write(&file, &doc, &bin)?;
        std::fs::write(
            out.join("source-model.json"),
            serde_json::to_vec(&json!({"source":source,"packaged":packaged}))?,
        )?;
    }
    Ok((file, warnings))
}

/// Patch an isolated preview's image references; shared original exports remain untouched.
pub fn overlay(source: &Path, preview: &Path, textures: &[Texture]) -> Result<Vec<u64>> {
    let folder = preview.parent().context("Preview has no folder")?;
    let (mut doc, bin) = crate::model_group::read(preview)?;
    let original = crate::model_group::read(source)?.0;
    let reports = crate::model::material_report(source)?;
    let mut mapped = HashMap::new();
    let mut applied = Vec::new();
    for texture in textures {
        let hash = format!("{:016x}", texture.hash);
        let slots: Vec<_> = reports
            .iter()
            .flat_map(|m| &m.textures)
            .filter(|t| t.texture_hash.as_deref() == Some(&hash))
            .collect();
        if slots.is_empty() {
            continue;
        }
        let replacement = format!("overrides/mod-{hash}.png");
        std::fs::create_dir_all(folder.join("overrides"))?;
        std::fs::copy(&texture.image, folder.join(&replacement))?;
        let mut matched = false;
        for material in doc["materials"].as_array_mut().into_iter().flatten() {
            let layered = material["extras"]["multilayer"]["layers"]
                .as_array()
                .is_some_and(|v| v.len() == 2);
            if layered {
                for slot in material["extras"]["textures"].as_array_mut().into_iter().flatten() {
                    if slot["hash64"] == hash {
                        slot["png"] = replacement.clone().into();
                        matched = true;
                    }
                }
            }
        }
        for (index, image) in original["images"].as_array().into_iter().flatten().enumerate() {
            let Some(uri) = image["uri"].as_str() else { continue };
            let path = source
                .parent()
                .unwrap()
                .join(crate::model_package::image_path(uri)?)
                .canonicalize()
                .ok();
            if slots.iter().any(|s| {
                s.file
                    .as_ref()
                    .and_then(|f| f.canonicalize().ok())
                    .is_some_and(|f| Some(f) == path)
            }) {
                if let Some(old) = doc["images"][index]["uri"].as_str() {
                    mapped.insert(old.to_owned(), replacement.clone());
                    matched = true;
                }
                mapped.insert(uri.to_owned(), replacement.clone());
            }
        }
        // Printed signs can bind their artwork as the dirt/secondary colour
        // layer, which the original single-layer GLB omits. Display that actual
        // imported atlas on the layer's UV1, retaining native/raw mask attributes.
        if !matched {
            for report in &reports {
                let Some(slot) = report.textures.iter().find(|slot| {
                    slot.texture_hash.as_deref() == Some(&hash)
                        && matches!(slot.slot.as_str(), "diffusetex2" | "dirtdiffusetex")
                }) else {
                    continue;
                };
                let Some(source_material) = original["materials"].get(report.index) else {
                    continue;
                };
                let Some(material_index) = doc["materials"]
                    .as_array()
                    .and_then(|materials| materials.iter().position(|m| m["name"] == source_material["name"]))
                else {
                    continue;
                };
                let displayed = doc["meshes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|m| m["primitives"].as_array().into_iter().flatten())
                    .any(|p| {
                        p["material"].as_u64() == Some(material_index as u64)
                            && p["attributes"]["TEXCOORD_1"].is_number()
                    });
                if !displayed {
                    continue;
                }
                if doc["images"].is_null() {
                    doc["images"] = json!([]);
                }
                if doc["textures"].is_null() {
                    doc["textures"] = json!([]);
                }
                let images = doc["images"].as_array_mut().context("Invalid preview images")?;
                let image_index = images.len();
                images.push(json!({"uri":replacement}));
                let images = doc["textures"].as_array_mut().context("Invalid preview textures")?;
                let texture_index = images.len();
                images.push(json!({"source":image_index}));
                let material = &mut doc["materials"][material_index];
                material["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index":texture_index,"texCoord":1});
                material["pbrMetallicRoughness"]["baseColorFactor"] = json!([1, 1, 1, 1]);
                material["extras"]["openviPreviewColorLayer"] = json!(slot.slot);
                for mesh in doc["meshes"].as_array_mut().into_iter().flatten() {
                    for p in mesh["primitives"].as_array_mut().into_iter().flatten() {
                        if p["material"].as_u64() == Some(material_index as u64)
                            && p["attributes"]["TEXCOORD_1"].is_number()
                        {
                            p["attributes"]
                                .as_object_mut()
                                .context("Invalid attributes")?
                                .remove("COLOR_0");
                        }
                    }
                }
                matched = true;
            }
        }
        if matched {
            applied.push(texture.hash);
        }
    }
    replace_strings(&mut doc, &mapped);
    crate::model_group::write(preview, &doc, &bin)?;
    let report_path = folder.join("materials.json");
    if let Ok(bytes) = std::fs::read(&report_path) {
        let mut report: Value = serde_json::from_slice(&bytes)?;
        for material in report["materials"].as_array_mut().into_iter().flatten() {
            for slot in material["textures"]
                .as_object_mut()
                .into_iter()
                .flat_map(|o| o.values_mut())
            {
                if let Some(texture) = textures
                    .iter()
                    .find(|t| slot["texture_hash"] == format!("{:016x}", t.hash))
                {
                    slot["file"] = json!(format!("overrides/{:016x}.png", texture.hash));
                    slot["status"] = json!("imported replacement");
                    slot["width"] = json!(texture.width);
                    slot["height"] = json!(texture.height);
                }
            }
        }
        std::fs::write(report_path, serde_json::to_vec(&report)?)?;
    }
    Ok(applied)
}
pub fn original_model(game: &Path, work: &Path, choice: &Choice, out: &Path) -> Result<(PathBuf, PathBuf)> {
    let source = crate::model::model_member_glb(
        game,
        work,
        choice.archive.as_deref().context("Missing source archive")?,
        choice.offset,
        choice.member.as_deref(),
    )?;
    std::fs::create_dir_all(out)?;
    let preview = crate::model_package::copy_model(&source, work, &out.join("model"))?;
    Ok((source, preview))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_texture_overlay_preserves_geometry_and_unrelated_images() {
        let root = std::env::temp_dir().join(format!("openvi-configured-texture-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("preview.glb");
        let original_image = root.join("0000000000000001.png");
        std::fs::write(&original_image, b"original").unwrap();
        let edited = root.join("edited.png");
        std::fs::write(&edited, b"replacement").unwrap();
        let doc = json!({"asset":{"version":"2.0"},"buffers":[{"byteLength":4}],"images":[{"uri":"0000000000000001.png"},{"uri":"0000000000000002.png"}],"materials":[{"extras":{"layer":{"uri":"0000000000000001.png"}}}],"meshes":[{"name":"custom rear"}]});
        crate::model_group::write(&file, &doc, &[1, 2, 3, 4]).unwrap();
        let edits = [
            Texture {
                hash: 1,
                image: edited.clone(),
                width: 1,
                height: 1,
            },
            Texture {
                hash: 3,
                image: edited,
                width: 1,
                height: 1,
            },
        ];
        assert_eq!(overlay_resolved(&file, &edits).unwrap(), [1]);
        let (after, bin) = crate::model_group::read(&file).unwrap();
        assert_eq!(bin, [1, 2, 3, 4]);
        assert_eq!(after["meshes"], doc["meshes"]);
        assert_eq!(after["images"][1], doc["images"][1]);
        assert_eq!(
            after["materials"][0]["extras"]["layer"]["uri"],
            "overrides/mod-0000000000000001.png"
        );
        assert_eq!(std::fs::read(&original_image).unwrap(), b"original");
        assert_eq!(
            std::fs::read(root.join("overrides/mod-0000000000000001.png")).unwrap(),
            b"replacement"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn secondary_sign_artwork_uses_its_uv_layer_and_keeps_native_masks() {
        let root = std::env::temp_dir().join(format!("openvi-secondary-sign-{}", std::process::id()));
        let original = root.join("original");
        std::fs::create_dir_all(&original).unwrap();
        let material = json!({"name":"shader00_sign","pbrMetallicRoughness":{"baseColorFactor":[0.5,0.5,0.5,1]}});
        let doc = json!({"asset":{"version":"2.0"},"buffers":[{"byteLength":4}],
            "materials":[material.clone(),{"name":"other"}],
            "meshes":[{"primitives":[{"material":0,"attributes":{"COLOR_0":0,"_COLOR0":1,"TEXCOORD_1":2}},
                {"material":1,"attributes":{"COLOR_0":0,"_COLOR0":1,"TEXCOORD_1":2}}]}]});
        let source = original.join("model.glb");
        crate::model_group::write(&source, &doc, &[1, 2, 3, 4]).unwrap();
        let before = std::fs::read(&source).unwrap();
        std::fs::write(original.join("atlas.png"), b"original").unwrap();
        std::fs::write(original.join("materials.json"),serde_json::to_vec(&json!({"materials":[{
            "index":0,"textures":{"diffusetex2":{"texture_hash":"0000000000000001","file":"atlas.png","status":"ok"}}
        }]})).unwrap()).unwrap();
        let dest = root.join("preview");
        let preview = crate::model_package::copy_model(&source, &root, &dest).unwrap();
        let image = root.join("edit.png");
        std::fs::write(&image, b"edited").unwrap();
        assert_eq!(
            overlay(
                &source,
                &preview,
                &[Texture {
                    hash: 1,
                    image,
                    width: 4,
                    height: 4
                }]
            )
            .unwrap(),
            [1]
        );
        let (after, bin) = crate::model_group::read(&preview).unwrap();
        assert_eq!(bin, [1, 2, 3, 4]);
        assert_eq!(
            after["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["texCoord"],
            1
        );
        assert_eq!(after["images"][0]["uri"], "overrides/mod-0000000000000001.png");
        assert!(after["meshes"][0]["primitives"][0]["attributes"]["COLOR_0"].is_null());
        assert_eq!(after["meshes"][0]["primitives"][0]["attributes"]["_COLOR0"], 1);
        assert_eq!(after["meshes"][0]["primitives"][1], doc["meshes"][0]["primitives"][1]);
        assert_eq!(std::fs::read(source).unwrap(), before);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn descriptions_ignore_unbound_shared_dictionary_shaders() {
        let shader = |index, hash| {
            json!({"index":index,"record_off":0,"name_hash":"synthetic",
            "param_hashes":[],"textures":[{"param":0,"param_hash":"c8e8c282","hash64":hash,"hash32":"00000000"}]})
        };
        let mut info: drawable::DrawableInfo = serde_json::from_value(json!({
            "name":"synthetic_billboard","tag":"dr","bounds_raw":[],"buffers":[],"embedded_textures":[],"strings":[],
            "models":[{"struct_off":0,"geometries":[0,1],"shader_indices":[0,0]}],
            "shaders":[shader(0,"0000000000000001"),shader(1,"0000000000000002")]
        }))
        .unwrap();
        assert_eq!(used_hashes(&info), BTreeSet::from([1]));
        info.models[0].shader_indices = vec![1];
        assert_eq!(used_hashes(&info), BTreeSet::from([2]));
    }
    #[test]
    fn overlay_changes_only_the_preview_and_preserves_geometry_and_other_images() {
        let root = std::env::temp_dir().join(format!("openvi-preview-overlay-{}", std::process::id()));
        let original = root.join("original");
        let dest = root.join("preview");
        std::fs::create_dir_all(&original).unwrap();
        let doc = json!({"asset":{"version":"2.0"},"buffers":[{"byteLength":4}],"images":[{"uri":"old.png"},{"uri":"untouched.png"}],"materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}]});
        for name in ["old.png", "untouched.png"] {
            std::fs::write(original.join(name), b"original image").unwrap();
        }
        let source = original.join("model.glb");
        crate::model_group::write(&source, &doc, &[1, 2, 3, 4]).unwrap();
        let source_bytes = std::fs::read(&source).unwrap();
        std::fs::write(original.join("materials.json"),serde_json::to_vec(&json!({"materials":[{"index":0,"shader":"standard","textures":{"diffusetex":{"texture_hash":"0000000000000001","file":"old.png","status":"ok"}}}]})).unwrap()).unwrap();
        let preview = crate::model_package::copy_model(&source, &root, &dest).unwrap();
        let before = crate::model_group::read(&preview).unwrap().0;
        let image = root.join("replacement.png");
        std::fs::write(&image, b"edited image").unwrap();
        let textures = [Texture {
            hash: 1,
            image,
            width: 1,
            height: 1,
        }];
        assert_eq!(overlay(&source, &preview, &textures).unwrap(), [1]);
        let (after, bin) = crate::model_group::read(&preview).unwrap();
        assert_eq!(bin, [1, 2, 3, 4]);
        assert_eq!(after["images"][0]["uri"], "overrides/mod-0000000000000001.png");
        assert_eq!(after["images"][1], before["images"][1]);
        assert_eq!(after["materials"], doc["materials"]);
        assert_eq!(
            std::fs::read(dest.join("overrides/mod-0000000000000001.png")).unwrap(),
            b"edited image"
        );
        assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
        assert_eq!(std::fs::read(original.join("old.png")).unwrap(), b"original image");
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn malformed_native_and_texture_inputs_fail_before_decode() {
        let root = std::env::temp_dir().join(format!("openvi-mod-preview-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("bad.zft");
        std::fs::write(&file, b"RSC8 truncated").unwrap();
        assert!(resource(&file).is_err());
        assert!(texture(&file, &root).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn image_rewrites_do_not_change_material_indices_or_embedded_data() {
        let mut doc = json!({"images":[{"uri":"old.png"},{"uri":"unchanged.png"}],"materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}},"extras":{"normal":{"uri":"old.png"}}}]});
        let mut map = HashMap::new();
        map.insert("old.png".into(), "overrides/new.png".into());
        replace_strings(&mut doc, &map);
        assert_eq!(doc["images"][0]["uri"], "overrides/new.png");
        assert_eq!(doc["images"][1]["uri"], "unchanged.png");
        assert_eq!(
            doc["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"],
            0
        );
        assert_eq!(doc["materials"][0]["extras"]["normal"]["uri"], "overrides/new.png");
    }
}
