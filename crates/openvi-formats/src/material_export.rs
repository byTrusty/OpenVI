//! Texture-only exports of native material references, with one manifest for the entire export.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use sixng_core::resource::Resource;
use sixng_core::{texture, ttpf};

use crate::export::{Format, texture_file, texture_record, write_texture};
use crate::{model, texture_data};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub written: usize,
    pub failed: Vec<String>,
    pub manifest: PathBuf,
}

fn embedded(root: &Path, work: &Path, glb: &Path) -> Result<Option<Resource>> {
    let source = glb.parent().context("model has no folder")?.join("model.json");
    if !source.is_file() {
        return Ok(None);
    }
    let metadata: serde_json::Value = serde_json::from_slice(&std::fs::read(source)?)?;
    let Some(archive) = metadata["source"]["archive"].as_str() else {
        return Ok(None);
    };
    let Some(offset) = metadata["source"]["offset"].as_u64() else {
        return Ok(None);
    };
    let path = root.join(archive).canonicalize()?;
    ensure!(
        path.starts_with(root.canonicalize()?),
        "model source is outside the game folder"
    );
    let entry = crate::cached_entry(archive, &work.join("index"), offset)?;
    Ok(Some(Resource::load(&path, &entry)?))
}

fn store_dds(store: &ttpf::Ttpf, info: &ttpf::TtpfTex) -> Result<(Vec<u8>, texture::TexInfo)> {
    ensure!(
        info.slices() == 1 && !info.is_3d(),
        "native array/cube/volume DDS export is not validated"
    );
    let (data, skipped) = store.data_ex(info)?;
    ensure!(
        skipped == 0,
        "native texture bytes are unavailable in unsupported or incomplete store chunks; no lower-resolution DDS is substituted"
    );
    let layout = info.layout().context("native tiling mode is unsupported")?;
    let native = info.tex_info(&format!("{:016x}", info.hash));
    let mut mips = Vec::new();
    for (mip, level) in layout.mips.iter().enumerate() {
        let end = layout.addr(mip, 0, level.w - 1, level.h - 1) + u64::from(layout.bpe);
        ensure!(end <= data.len() as u64, "native mip {mip} is truncated");
        mips.push(layout.untile(&data, mip));
    }
    Ok((texture_data::dds(&native, &mips)?, native))
}

/// Export each unique reference once. PNGs can use the existing decoded preview; its dimensions and metadata are
/// recorded. DDS requires the original available bytes and exports the complete validated 2D store mip chain.
pub fn save(root: &Path, work: &Path, glb: &Path, folder: &Path, format: Format) -> Result<Report> {
    save_selected(root, work, glb, folder, format, None)
}

/// A material number is a zero-based shader/material index, not an instance or texture dictionary.
pub fn save_selected(
    root: &Path,
    work: &Path,
    glb: &Path,
    folder: &Path,
    format: Format,
    material: Option<usize>,
) -> Result<Report> {
    let extension = match format {
        Format::Png => "png",
        Format::Dds => "dds",
        _ => anyhow::bail!("choose PNG or DDS"),
    };
    ensure!(folder.is_dir(), "choose an existing export folder");
    let work = work.canonicalize()?;
    let glb = glb.canonicalize()?;
    ensure!(glb.starts_with(&work), "model is outside the export cache");
    let mut materials = model::material_report(&glb)?;
    if let Some(index) = material {
        materials.retain(|item| item.index == index);
    }
    ensure!(
        !materials.is_empty(),
        "this model has no native material report; open the original asset to export its texture references"
    );
    // Fresh lookup: do not inherit the dependency's once-per-process store snapshot.
    let mut stores = Vec::new();
    let mut store_errors = Vec::new();
    for path in model::texture_stores(root) {
        match ttpf::Ttpf::open(&path) {
            Ok(store) => stores.push(store),
            Err(error) => store_errors.push(format!("{}: {error:#}", path.display())),
        }
    }
    let resource = embedded(root, &work, &glb);
    let embedded_textures = resource
        .as_ref()
        .ok()
        .and_then(Option::as_ref)
        .map(texture::find_textures)
        .unwrap_or_default();
    let mut taken: HashSet<String> = std::fs::read_dir(folder)?
        .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().to_lowercase()))
        .collect::<std::io::Result<_>>()?;
    let mut seen = HashSet::new();
    let mut references: HashMap<String, Vec<serde_json::Value>> = HashMap::new();
    for material in &materials {
        for slot in &material.textures {
            let key = slot
                .texture_hash
                .clone()
                .or_else(|| slot.file.as_ref().map(|file| file.to_string_lossy().into_owned()))
                .unwrap_or_else(|| format!("unresolved_{}_{}", material.index, slot.slot));
            references
                .entry(key)
                .or_default()
                .push(serde_json::json!({ "material": material.index, "slot": slot.slot }));
        }
    }
    let mut records = Vec::new();
    let mut report = Report {
        written: 0,
        failed: Vec::new(),
        manifest: PathBuf::new(),
    };
    for material in &materials {
        for slot in &material.textures {
            let key = slot
                .texture_hash
                .clone()
                .or_else(|| slot.file.as_ref().map(|file| file.to_string_lossy().into_owned()))
                .unwrap_or_else(|| format!("unresolved_{}_{}", material.index, slot.slot));
            if !seen.insert(key.clone()) {
                continue;
            }
            let hash = slot
                .texture_hash
                .as_deref()
                .and_then(|hash| u64::from_str_radix(hash, 16).ok());
            let store = hash.and_then(|hash| {
                stores
                    .iter()
                    .find_map(|store| store.get(hash).map(|info| (store, info)))
            });
            let embedded_info = hash.and_then(|hash| {
                embedded_textures.iter().find(|info| {
                    resource
                        .as_ref()
                        .ok()
                        .and_then(Option::as_ref)
                        .and_then(|resource| texture::embedded_hash(resource, info))
                        == Some(hash)
                })
            });
            let stem = embedded_info
                .map(|info| info.name.as_str())
                .filter(|name| !name.is_empty())
                .or(slot.texture_hash.as_deref())
                .unwrap_or("texture");
            let name = texture_file(stem, extension, &mut taken);
            let target = folder.join(&name);
            let outcome = (|| -> Result<serde_json::Value> {
                if format == Format::Png
                    && let Some(source) = &slot.file
                {
                    let source = source.canonicalize()?;
                    ensure!(source.starts_with(&work), "texture is outside the export cache");
                    let dimensions = image::image_dimensions(&source)?;
                    let metadata: Option<serde_json::Value> = std::fs::read(source.with_extension("json"))
                        .ok()
                        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
                    std::fs::copy(&source, &target)?;
                    return Ok(serde_json::json!({ "file": name, "exportedDimensions": dimensions,
                        "original": store.map(|(_, info)| info.tex_info(stem)), "previewMetadata": metadata,
                        "note": "PNG is a decoded preview; inspect dimensions and mip metadata before native replacement." }));
                }
                if let Some((store, info)) = store {
                    if format == Format::Dds {
                        let (bytes, native) = store_dds(store, info)?;
                        std::fs::write(&target, bytes)?;
                        return Ok(texture_record(&native, &target, native.mips));
                    }
                    let (bytes, skipped) = store.data_ex(info)?;
                    ensure!(
                        skipped == 0,
                        "full-resolution pixels unavailable; no decoded preview exists"
                    );
                    let (rgba, width, height) = ttpf::decode_rgba(info, &bytes, 0)?;
                    texture::save_png(&target, &rgba, width, height)?;
                    return Ok(texture_record(&info.tex_info(stem), &target, 1));
                }
                if let Some(info) = embedded_info {
                    let resource = resource
                        .as_ref()
                        .ok()
                        .and_then(Option::as_ref)
                        .context("embedded resource unavailable")?;
                    let mips = write_texture(resource, info, &target)?;
                    return Ok(texture_record(info, &target, mips));
                }
                anyhow::bail!("reference is unresolved in the current stores and model's embedded textures")
            })();
            let mut record = match outcome {
                Ok(record) => {
                    report.written += 1;
                    record
                }
                Err(error) => {
                    let error = format!("{key}: {error:#}");
                    report.failed.push(error.clone());
                    serde_json::json!({ "error": error })
                }
            };
            record["textureHash"] = slot.texture_hash.clone().into();
            record["references"] = serde_json::to_value(references.get(&key))?;
            records.push(record);
        }
    }
    report.manifest = folder.join(texture_file("textures", "json", &mut taken));
    std::fs::write(
        &report.manifest,
        serde_json::to_vec_pretty(&serde_json::json!({
            "schemaVersion": 1, "format": extension, "material": material, "textures": records, "storeErrors": store_errors,
            "written": report.written, "failed": report.failed.len(),
            "embeddedReadError": resource.err().map(|error| format!("{error:#}")),
            "note": "No native resource was rebuilt. Unavailable textures and native bytes are reported, not substituted."
        }))?,
    )?;
    Ok(report)
}

/// The complete export keeps glTF image bindings and also exports every native material texture as DDS.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageReport {
    pub path: PathBuf,
    pub texture_report: Option<Report>,
    pub warnings: Vec<String>,
}

pub fn save_package(root: &Path, work: &Path, glb: &Path, folder: &Path) -> Result<PackageReport> {
    crate::model_package::copy_model(glb, work, folder)?;
    let mut report = PackageReport {
        path: folder.to_owned(),
        texture_report: None,
        warnings: Vec::new(),
    };
    if model::material_report(glb)?.is_empty() {
        report
            .warnings
            .push("Native texture report unavailable for this assembly; linked glTF images were copied.".into());
        return Ok(report);
    }
    let native = folder.join("textures").join("dds");
    std::fs::create_dir_all(&native)?;
    let textures = save(root, work, glb, &native, Format::Dds)?;
    if !textures.failed.is_empty() {
        report.warnings.push(format!(
            "{} DDS exported; {} unavailable. See textures/dds/{}.",
            textures.written,
            textures.failed.len(),
            textures.manifest.file_name().unwrap_or_default().to_string_lossy()
        ));
    }
    report.texture_report = Some(textures);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_package_includes_shader_only_dds_even_when_the_glb_does_not_use_the_image() {
        let root = std::env::temp_dir().join(format!("openvi-full-material-export-{}", std::process::id()));
        let work = root.join("work");
        let asset = work.join("models/asset");
        std::fs::create_dir_all(&asset).unwrap();
        let (bytes, offsets) = crate::fixtures::archive();
        let archive = root.join("common.rpf");
        std::fs::write(&archive, bytes).unwrap();
        crate::scan_archive(&archive, "common.rpf", &work.join("index"), |_, _, _| {}).unwrap();
        let hash = format!(
            "{:016x}",
            u64::from_le_bytes(crate::fixtures::TEXTURE_NAME.as_bytes()[..8].try_into().unwrap())
        );
        let glb = asset.join("model.glb");
        std::fs::write(
            &glb,
            crate::fixtures::glb(&serde_json::json!({"asset":{"version":"2.0"}}), &[]),
        )
        .unwrap();
        let slot = serde_json::json!({"texture_hash": hash, "status": "embedded in the model"});
        std::fs::write(
            asset.join("materials.json"),
            serde_json::to_vec(&serde_json::json!({"materials":[
                {"index":0,"textures":{"dirtdiffusetex":slot.clone()}},
                {"index":1,"textures":{"diffusetex2":slot}}
            ]}))
            .unwrap(),
        )
        .unwrap();
        std::fs::write(
            asset.join("model.json"),
            serde_json::to_vec(&serde_json::json!({"source":{
                "archive":"common.rpf","offset":offsets[4]
            }}))
            .unwrap(),
        )
        .unwrap();
        let out = root.join("package");
        let report = save_package(&root, &work, &glb, &out).unwrap();
        assert!(report.warnings.is_empty());
        let native = report.texture_report.unwrap();
        assert_eq!((native.written, native.failed.len()), (1, 0));
        let dds = out
            .join("textures/dds")
            .join(format!("{}.dds", crate::fixtures::TEXTURE_NAME));
        let bytes = std::fs::read(dds).unwrap();
        assert_eq!(&bytes[..4], b"DDS ");
        assert_eq!(&bytes[148..152], &crate::fixtures::TEXTURE_BGRA);
        let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(native.manifest).unwrap()).unwrap();
        assert_eq!(manifest["textures"][0]["references"].as_array().unwrap().len(), 2);
        assert!(out.join("model.glb").is_file());
        let filtered = root.join("one-material");
        std::fs::create_dir_all(&filtered).unwrap();
        let report = save_selected(&root, &work, &glb, &filtered, Format::Dds, Some(1)).unwrap();
        let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(report.manifest).unwrap()).unwrap();
        assert_eq!(manifest["material"], 1);
        assert_eq!(manifest["textures"][0]["references"].as_array().unwrap().len(), 1);
        assert_eq!(manifest["textures"][0]["references"][0]["slot"], "diffusetex2");
        assert!(save_selected(&root, &work, &glb, &filtered, Format::Dds, Some(99)).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn png_export_deduplicates_references_and_uses_one_manifest() {
        let root = std::env::temp_dir().join(format!("openvi-material-export-{}", std::process::id()));
        let cache = root.join("cache/models/asset");
        let out = root.join("out");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        let glb = cache.join("model.glb");
        std::fs::write(&glb, b"glTF").unwrap();
        let pixels = image::RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 128]));
        pixels.save(cache.join("a.png")).unwrap();
        std::fs::write(cache.join("a.json"), b"{\"mip\":1}").unwrap();
        let slot = serde_json::json!({ "file": "a.png", "texture_hash": "00000000000000aa", "status": "ok" });
        std::fs::write(cache.join("materials.json"), serde_json::to_vec(&serde_json::json!({ "materials": [
            { "textures": { "diffuse": slot.clone(), "other": slot, "missing": { "texture_hash": "bb", "status": "not in any ttpf store" } } }
        ] })).unwrap()).unwrap();
        let report = save(&root, &root.join("cache"), &glb, &out, Format::Png).unwrap();
        assert_eq!((report.written, report.failed.len()), (1, 1));
        let files: Vec<_> = std::fs::read_dir(&out)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(files.len(), 2);
        let metadata: serde_json::Value = serde_json::from_slice(&std::fs::read(report.manifest).unwrap()).unwrap();
        assert_eq!(metadata["textures"][0]["references"].as_array().unwrap().len(), 2);
        assert_eq!(metadata["textures"][0]["previewMetadata"]["mip"], 1);
        assert_eq!(
            image::open(out.join("00000000000000aa.png"))
                .unwrap()
                .to_rgba8()
                .get_pixel(0, 0)
                .0,
            [1, 2, 3, 128]
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
