//! What a resource becomes when it leaves the app: textures as PNG or DDS, models as GLB, metadata as JSON, the rest
//! as stored.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sixng_core::classify::Kind;
use sixng_core::meta7a::Meta;
use sixng_core::resource::Resource;
use sixng_core::{bounds, navmesh, pso, rbf, scan, texture};

use crate::{TextPreview, cached_entry, texture_data};

/// The form a batch gives each resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// Inflated, otherwise as stored.
    Raw,
    /// Its textures as PNG.
    Png,
    /// Its textures as DDS.
    Dds,
    /// Its metadata or text as JSON or XML.
    Text,
    /// Its mesh as GLB, with the textures.
    Glb,
}

/// `name` as a file name: no separator, no character a file system refuses.
pub fn file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_end_matches('.');
    if clean.is_empty() {
        "unnamed".into()
    } else {
        let device = clean
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        if matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (device.len() == 4
                && (device.starts_with("COM") || device.starts_with("LPT"))
                && device.as_bytes()[3].is_ascii_digit()
                && device.as_bytes()[3] != b'0')
        {
            format!("_{clean}")
        } else {
            clean.to_owned()
        }
    }
}

/// Whether an entry is self-describing metadata that reads as JSON or XML.
fn is_metadata(entry: &scan::Entry) -> bool {
    matches!(entry.kind, Kind::Pso | Kind::Rbf) || (entry.kind == Kind::Resource && entry.sub == "7a")
}

/// The metadata of the resource at `offset` as text: JSON for the self-describing kinds, XML for binary XML. `None`
/// when the resource is something else.
pub fn metadata_text(path: &Path, archive_id: &str, cache_dir: &Path, offset: u64) -> Result<Option<String>> {
    let entry = cached_entry(archive_id, cache_dir, offset)?;
    if !is_metadata(&entry) {
        return Ok(None);
    }
    let json = match entry.kind {
        Kind::Rbf => {
            let bytes = scan::read_entry(path, &entry)?;
            return match rbf::to_xml(&bytes) {
                Ok((xml, _)) => Ok(Some(xml)),
                Err(_) => bail!("this binary XML has a part that is not understood yet"),
            };
        }
        Kind::Pso => {
            let bytes = scan::read_entry(path, &entry)?;
            pso::parse(&bytes).context("this metadata does not parse")?.to_json()
        }
        _ => {
            let resource = Resource::load_sys(path, &entry)?;
            Meta::parse(&resource).context("this metadata does not parse")?.dump()
        }
    };
    Ok(Some(serde_json::to_string_pretty(&json)?))
}

/// [`metadata_text`] cut at `max_bytes`, for the text viewer.
pub fn metadata_preview(
    path: &Path,
    archive_id: &str,
    cache_dir: &Path,
    offset: u64,
    max_bytes: usize,
) -> Result<TextPreview> {
    let text = metadata_text(path, archive_id, cache_dir, offset)?
        .with_context(|| format!("the resource at {offset:#x} is not metadata"))?;
    let truncated = text.len() > max_bytes;
    let mut end = text.len().min(max_bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Ok(TextPreview {
        text: text[..end].to_owned(),
        truncated,
    })
}

/// What [`object_glb`] found a RAGE object to be.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectModel {
    pub glb: PathBuf,
    /// `Collision` or `Navigation mesh`.
    pub kind: &'static str,
}

/// The mesh of an object that is not drawn (collision bounds, a navigation mesh), as a GLB in the work folder; `None`
/// when the object at `offset` is something else.
pub fn object_glb(path: &Path, archive_id: &str, work_dir: &Path, offset: u64) -> Result<Option<ObjectModel>> {
    let entry = cached_entry(archive_id, &work_dir.join("index"), offset)?;
    if entry.kind != Kind::RageObj {
        return Ok(None);
    }
    let mut resource = Resource::load(path, &entry)?;
    if bounds::is_bound(&resource) {
        // The last vertices of a bound may follow its system page, uncompressed.
        let need = bounds::sys_extent(&resource);
        if need > resource.sys.len() {
            resource.extend_sys_tail(path, &entry, need)?;
        }
    }
    let extras = serde_json::json!({ "source": entry.id });
    let name = entry.name.clone().unwrap_or_else(|| format!("{offset:#x}"));
    let (kind, glb) = if navmesh::is_navmesh(&resource) {
        let glb = navmesh::decode(&resource).and_then(|mesh| mesh.glb(&name, false, extras));
        ("Navigation mesh", glb)
    } else if bounds::is_bound(&resource) {
        (
            "Collision",
            bounds::decode(&resource).map(|shape| shape.glb(&name, extras)),
        )
    } else {
        return Ok(None);
    };
    let Some(glb) = glb else { return Ok(None) };
    let folder = work_dir.join("models").join("objects").join(file_name(archive_id));
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(format!("{offset:x}.glb"));
    std::fs::write(&file, glb)?;
    Ok(Some(ObjectModel { glb: file, kind }))
}

/// Writes a texture without recompressing its DDS blocks. Returns the number of exported mips.
pub(crate) fn write_texture(resource: &Resource, info: &texture::TexInfo, dest: &Path) -> Result<u32> {
    let extension = dest.extension().and_then(|e| e.to_str()).unwrap_or_default();
    ensure!(
        extension.eq_ignore_ascii_case("png") || extension.eq_ignore_ascii_case("dds"),
        "textures are written as PNG or DDS"
    );
    let (format, first, ..) = texture_data::linear(resource, info, 0)?;
    if extension.eq_ignore_ascii_case("dds") {
        let mut mips = vec![first];
        for mip in 1..texture::exportable_mips(info) {
            // A promised readable level that is missing is an error; do not hide damaged input.
            mips.push(texture_data::linear(resource, info, mip)?.1);
        }
        std::fs::write(dest, texture_data::dds(info, &mips)?)?;
        return Ok(mips.len() as u32);
    }
    let rgba = texture::to_rgba(format, &first, info.width, info.height)?;
    texture::save_png(dest, &rgba, info.width, info.height)?;
    Ok(1)
}

pub(crate) fn texture_record(info: &texture::TexInfo, file: &Path, exported_mips: u32) -> serde_json::Value {
    serde_json::json!({
        "original": info,
        "file": file.file_name().map(|name| name.to_string_lossy()),
        "exportedMips": exported_mips,
        "mipsComplete": exported_mips == info.mips,
        "note": "PNG is an RGBA8 rendering of mip 0; DDS keeps the original DXGI format and readable mip payloads. Packed lower embedded mips are not inferred.",
    })
}

/// A unique name on case-insensitive filesystems, including names already in the output folder.
pub(crate) fn texture_file(name: &str, extension: &str, taken: &mut HashSet<String>) -> String {
    let stem = file_name(name);
    let mut candidate = format!("{stem}.{extension}");
    let mut suffix = 1;
    while !taken.insert(candidate.to_lowercase()) {
        candidate = format!("{stem}_{suffix}.{extension}");
        suffix += 1;
    }
    candidate
}

/// Writes texture `index` of the resource at `offset` to `dest`, as DDS or PNG by its extension.
pub fn save_texture(
    path: &Path,
    archive_id: &str,
    cache_dir: &Path,
    offset: u64,
    index: usize,
    dest: &Path,
) -> Result<()> {
    let entry = cached_entry(archive_id, cache_dir, offset)?;
    let resource = Resource::load(path, &entry)?;
    let info = texture::find_textures(&resource)
        .into_iter()
        .nth(index)
        .with_context(|| format!("no texture {index} in the resource at {offset:#x}"))?;
    let mips = write_texture(&resource, &info, dest)?;
    static METADATA: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = METADATA.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let sidecar = dest.parent().unwrap_or(Path::new(".")).join("texture-exports.json");
    let mut records: serde_json::Map<String, serde_json::Value> = if sidecar.is_file() {
        serde_json::from_slice(&std::fs::read(&sidecar)?)?
    } else {
        serde_json::Map::new()
    };
    let record = serde_json::json!({ "schemaVersion": 1, "archive": archive_id, "offset": format!("{offset:x}"),
        "texture": texture_record(&info, dest, mips) });
    records.insert(
        dest.file_name()
            .context("texture has no filename")?
            .to_string_lossy()
            .into_owned(),
        record,
    );
    std::fs::write(sidecar, serde_json::to_vec_pretty(&records)?)?;
    Ok(())
}

/// Writes every texture of the resource at `offset` into `folder`, named after themselves; returns how many, and the
/// ones that failed.
pub fn save_textures(
    path: &Path,
    archive_id: &str,
    cache_dir: &Path,
    offset: u64,
    folder: &Path,
    format: Format,
) -> Result<(usize, Vec<String>)> {
    let extension = match format {
        Format::Png => "png",
        Format::Dds => "dds",
        _ => bail!("textures are written as PNG or DDS"),
    };
    let entry = cached_entry(archive_id, cache_dir, offset)?;
    let resource = Resource::load(path, &entry)?;
    let textures = texture::find_textures(&resource);
    std::fs::create_dir_all(folder)?;
    let mut taken: HashSet<String> = std::fs::read_dir(folder)?
        .map(|entry| entry.map(|e| e.file_name().to_string_lossy().to_lowercase()))
        .collect::<std::io::Result<_>>()?;
    let mut failed = Vec::new();
    let mut records = Vec::new();
    let mut written = 0;
    for info in &textures {
        let name = texture_file(&info.name, extension, &mut taken);
        let dest = folder.join(&name);
        match write_texture(&resource, info, &dest) {
            Ok(mips) => {
                written += 1;
                records.push(texture_record(info, &dest, mips));
            }
            Err(error) => {
                let message = format!("{name}: {error:#}");
                records.push(serde_json::json!({ "original": info, "error": message }));
                failed.push(message);
            }
        }
    }
    if !textures.is_empty() {
        let manifest = texture_file("textures", "json", &mut taken);
        let report = serde_json::json!({ "schemaVersion": 1, "archive": archive_id,
            "offset": format!("{offset:x}"), "scope": "embedded", "textures": records });
        std::fs::write(folder.join(manifest), serde_json::to_vec_pretty(&report)?)?;
    }
    Ok((written, failed))
}

/// The resource an export reads.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    pub game_root: &'a Path,
    /// Its archive, and the archive's id (path from the game folder).
    pub path: &'a Path,
    pub archive_id: &'a str,
    pub work_dir: &'a Path,
    pub offset: u64,
}

/// Writes the resource of `source` into `folder` in `format`, under `name`. Returns what was written; `None` when the
/// resource has nothing in that form (a batch skips it).
pub fn save_as(source: &Source, format: Format, folder: &Path, name: &str) -> Result<Option<PathBuf>> {
    let Source {
        game_root,
        path,
        archive_id,
        work_dir,
        offset,
    } = *source;
    let cache = work_dir.join("index");
    let entry = cached_entry(archive_id, &cache, offset)?;
    // Two resources of one name do not overwrite each other.
    let name = file_name(name);
    let free = |extension: &str| {
        let first = folder.join(format!("{name}.{extension}"));
        if first.exists() {
            folder.join(format!("{name}_{offset:x}.{extension}"))
        } else {
            first
        }
    };
    match format {
        Format::Raw => {
            let dest = free(&entry.ext);
            std::fs::write(&dest, scan::read_entry(path, &entry)?)?;
            Ok(Some(dest))
        }
        Format::Text => {
            if matches!(entry.kind, Kind::Xml | Kind::Text) {
                let dest = free(&entry.ext);
                std::fs::write(&dest, scan::read_entry(path, &entry)?)?;
                return Ok(Some(dest));
            }
            let Some(text) = metadata_text(path, archive_id, &cache, offset)? else {
                return Ok(None);
            };
            let dest = free(if entry.kind == Kind::Rbf { "xml" } else { "json" });
            std::fs::write(&dest, text)?;
            Ok(Some(dest))
        }
        Format::Png | Format::Dds => {
            if entry.kind == Kind::Png && format == Format::Png {
                let dest = free("png");
                std::fs::write(&dest, scan::read_entry(path, &entry)?)?;
                return Ok(Some(dest));
            }
            if !crate::may_hold_textures(&entry) {
                return Ok(None);
            }
            let target = folder.join(&name);
            let target = if target.exists() {
                folder.join(format!("{name}_{offset:x}"))
            } else {
                target
            };
            let (written, failed) = save_textures(path, archive_id, &cache, offset, &target, format)?;
            if written == 0 {
                let _ = std::fs::remove_dir(&target);
            }
            ensure!(failed.is_empty(), "{written} textures written; {}", failed.join("; "));
            Ok((written > 0).then_some(target))
        }
        Format::Glb => {
            let drawn = matches!(entry.rtype.as_deref(), Some("dr" | "ft" | "dd"));
            let glb = if drawn {
                crate::model::model_glb(game_root, work_dir, archive_id, offset)?
            } else {
                match object_glb(path, archive_id, work_dir, offset)? {
                    Some(object) => object.glb,
                    None => return Ok(None),
                }
            };
            if !drawn {
                let dest = free("glb");
                std::fs::copy(&glb, &dest)?;
                return Ok(Some(dest));
            }
            // The GLB names its textures by relative path: its folder goes as a whole.
            let target = folder.join(&name);
            let target = if target.exists() {
                folder.join(format!("{name}_{offset:x}"))
            } else {
                target
            };
            let report = crate::material_export::save_package(game_root, work_dir, &glb, &target)?;
            ensure!(
                report.warnings.is_empty(),
                "Model exported to {}. {}",
                target.display(),
                report.warnings.join(" ")
            );
            Ok(Some(target))
        }
    }
}

/// Copies a folder; returns how many files.
pub fn copy_tree(from: &Path, to: &Path) -> Result<usize> {
    std::fs::create_dir_all(to)?;
    let mut files = 0;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            files += copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
            files += 1;
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fixtures, scan_archive};

    fn game(test: &str) -> (PathBuf, PathBuf, Vec<u64>) {
        let root = std::env::temp_dir().join(format!("openvi-export-formats-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (bytes, offsets) = fixtures::archive();
        std::fs::write(root.join("common.rpf"), bytes).unwrap();
        let work = root.join("work");
        scan_archive(
            &root.join("common.rpf"),
            "common.rpf",
            &work.join("index"),
            |_, _, _| {},
        )
        .unwrap();
        (root, work, offsets)
    }

    #[test]
    fn writes_a_texture_dictionary_as_png_and_dds() {
        let (root, work, offsets) = game("textures");
        let archive = root.join("common.rpf");
        let out = root.join("out");
        let cache = work.join("index");
        let png = save_textures(&archive, "common.rpf", &cache, offsets[4], &out, Format::Png).unwrap();
        let dds = save_textures(&archive, "common.rpf", &cache, offsets[4], &out, Format::Dds).unwrap();
        let refused = save_textures(&archive, "common.rpf", &cache, offsets[4], &out, Format::Raw).is_err();
        let file =
            |extension: &str| std::fs::read(out.join(format!("{}.{extension}", fixtures::TEXTURE_NAME))).unwrap();
        let (png_bytes, dds_bytes) = (file("png"), file("dds"));
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(out.join("textures.json")).unwrap()).unwrap();
        assert_eq!(manifest["textures"][0]["original"]["name"], fixtures::TEXTURE_NAME);
        assert_eq!(manifest["textures"][0]["original"]["dxgi_format"], 87);
        assert_eq!(manifest["textures"][0]["mipsComplete"], true);
        let again = save_textures(&archive, "common.rpf", &cache, offsets[4], &out, Format::Png).unwrap();
        assert_eq!(again.0, 1);
        assert!(out.join(format!("{}_1.png", fixtures::TEXTURE_NAME)).is_file());
        let image = image::load_from_memory_with_format(&png_bytes, image::ImageFormat::Png)
            .unwrap()
            .to_rgba8();
        assert_eq!(image.dimensions(), (64, 64));
        assert_eq!(image.get_pixel(0, 0).0, [0xf0, 0x80, 0x10, 0xff]);
        std::fs::remove_dir_all(&root).unwrap();

        assert_eq!((png, dds), ((1, vec![]), (1, vec![])));
        assert!(refused);
        assert!(png_bytes.starts_with(b"\x89PNG"));
        assert!(dds_bytes.starts_with(b"DDS "));
        let word = |at| u32::from_le_bytes(dds_bytes[at..at + 4].try_into().unwrap());
        assert_eq!(word(8) & (0x8 | 0x80000), 0x8, "uncompressed DDS must use row pitch");
        assert_eq!(word(20), u32::from(fixtures::TEXTURE_SIZE) * 4);
    }

    #[test]
    fn a_batch_skips_what_has_no_such_form_and_keeps_names_apart() {
        let (root, work, offsets) = game("batch");
        let archive = root.join("common.rpf");
        let out = root.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let save = |offset, format| {
            let source = Source {
                game_root: &root,
                path: &archive,
                archive_id: "common.rpf",
                work_dir: &work,
                offset,
            };
            save_as(&source, format, &out, "a:b")
        };
        let xml = save(offsets[2], Format::Text).unwrap().unwrap();
        let again = save(offsets[2], Format::Text).unwrap().unwrap();
        let no_texture = save(offsets[2], Format::Png).unwrap();
        let no_mesh = save(offsets[2], Format::Glb).unwrap();
        std::fs::remove_dir_all(&root).unwrap();

        assert!(xml.file_name().unwrap().to_string_lossy().starts_with("a_b."));
        assert_ne!(xml, again);
        assert!(no_texture.is_none() && no_mesh.is_none());
    }

    #[test]
    fn single_exports_keep_metadata_and_reject_unknown_extensions() {
        let (root, work, offsets) = game("single-metadata");
        let archive = root.join("common.rpf");
        let target = root.join("individual.DDS");
        save_texture(&archive, "common.rpf", &work.join("index"), offsets[4], 0, &target).unwrap();
        let record: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("texture-exports.json")).unwrap()).unwrap();
        assert_eq!(
            record["individual.DDS"]["texture"]["original"]["name"],
            fixtures::TEXTURE_NAME
        );
        assert_eq!(record["individual.DDS"]["texture"]["exportedMips"], 1);
        let wrong = root.join("individual.jpg");
        assert!(save_texture(&archive, "common.rpf", &work.join("index"), offsets[4], 0, &wrong).is_err());
        assert!(!wrong.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn packed_mips_are_reported_without_inventing_their_layout() {
        let info = texture::TexInfo {
            name: "synthetic".into(),
            width: 64,
            height: 64,
            depth: 1,
            mips: 7,
            dxgi_format: 87,
            format: "B8G8R8A8_UNORM".into(),
            struct_off: 0,
            data_off: 0,
            size_field: 0,
            swizzle: "unverified".into(),
        };
        let record = texture_record(&info, Path::new("synthetic.dds"), 2);
        assert_eq!(record["original"]["mips"], 7);
        assert_eq!(record["exportedMips"], 2);
        assert_eq!(record["mipsComplete"], false);
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("CON.png"), "_CON.png");
        assert_eq!(file_name("lpt9"), "_lpt9");
        let mut taken = HashSet::from(["body.png".into(), "body_1.png".into()]);
        assert_eq!(texture_file("BODY", "png", &mut taken), "BODY_2.png");
        assert_eq!(texture_file("body", "png", &mut taken), "body_3.png");
        assert_eq!(file_name("a/b:c?"), "a_b_c_");
        assert_eq!(file_name(" .. "), "unnamed");
        assert_eq!(file_name("prop_bench_01"), "prop_bench_01");
    }
}
