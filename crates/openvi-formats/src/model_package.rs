//! Portable glTF packages: keep material bindings, bring shared image dependencies beside the GLB.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};

fn word(bytes: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        bytes.get(at..at + 4).context("GLB header is truncated")?.try_into()?,
    ))
}

/// Decode a relative glTF image URI. All image reads remain inside the canonical export cache root.
pub(crate) fn image_path(uri: &str) -> Result<PathBuf> {
    let mut decoded = Vec::new();
    let mut bytes = uri.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = bytes.next().and_then(|b| char::from(b).to_digit(16));
            let low = bytes.next().and_then(|b| char::from(b).to_digit(16));
            let (Some(high), Some(low)) = (high, low) else {
                anyhow::bail!("invalid image URI escape")
            };
            decoded.push((high * 16 + low) as u8);
        } else {
            decoded.push(byte);
        }
    }
    let text = String::from_utf8(decoded)?.replace('\\', "/");
    ensure!(
        !text.starts_with('/') && !text.contains([':', '?', '#', '\0']),
        "image URI must be a relative file path"
    );
    Ok(text.split('/').collect())
}

/// Copy an existing model folder, including external shared image files, and rewrite only image URIs.
/// Materials, mesh data, image indices and binary chunks remain intact, so glTF importers retain assignments.
pub fn copy_model(glb: &Path, allowed_root: &Path, dest: &Path) -> Result<PathBuf> {
    let allowed_root = allowed_root.canonicalize()?;
    let glb = glb.canonicalize()?;
    ensure!(glb.starts_with(&allowed_root), "model is outside the export cache");
    let folder = glb.parent().context("model has no folder")?;
    let resolved_dest = if dest.exists() {
        dest.canonicalize()?
    } else {
        dest.parent()
            .context("destination has no parent")?
            .canonicalize()?
            .join(dest.file_name().context("destination has no name")?)
    };
    ensure!(
        !resolved_dest.starts_with(folder) && !folder.starts_with(&resolved_dest),
        "destination must not overlap the source model folder"
    );
    let bytes = std::fs::read(&glb)?;
    ensure!(
        bytes.get(..4) == Some(b"glTF") && word(&bytes, 4)? == 2,
        "expected a glTF 2 GLB"
    );
    ensure!(word(&bytes, 8)? as usize == bytes.len(), "GLB length is incorrect");
    ensure!(word(&bytes, 16)? == 0x4e4f_534a, "GLB must start with a JSON chunk");
    let end = 20usize
        .checked_add(word(&bytes, 12)? as usize)
        .context("GLB chunk length overflow")?;
    let json = bytes.get(20..end).context("GLB JSON is truncated")?;
    let mut document: serde_json::Value = serde_json::from_slice(json)?;
    let mut files = Vec::new();
    let mut aliases = HashMap::new();
    let mut mapped: HashMap<PathBuf, String> = HashMap::new();
    let mut names: HashSet<String> = std::fs::read_dir(folder.join("textures"))
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().to_lowercase())
        .collect();
    for image in document["images"].as_array_mut().into_iter().flatten() {
        let Some(uri) = image["uri"].as_str() else { continue };
        if uri.starts_with("data:") {
            continue;
        }
        let source = folder
            .join(image_path(uri)?)
            .canonicalize()
            .with_context(|| format!("model texture is missing: {uri}"))?;
        ensure!(
            source.starts_with(&allowed_root) && source.is_file(),
            "texture is outside the export cache: {uri}"
        );
        let relative = if let Some(relative) = mapped.get(&source) {
            relative.clone()
        } else {
            let name = crate::export::file_name(&source.file_name().context("texture has no name")?.to_string_lossy());
            let mut name = name;
            // URI-safe filenames: keep the original name in the package manifest.
            name = name
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || "._-".contains(c) {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let base = name.clone();
            let mut suffix = 1;
            while !names.insert(name.to_lowercase()) {
                let path = Path::new(&base);
                name = format!(
                    "{}_{}.{}",
                    path.file_stem().unwrap().to_string_lossy(),
                    suffix,
                    path.extension().unwrap_or_default().to_string_lossy()
                );
                suffix += 1;
            }
            let relative = format!("textures/{name}");
            files.push((source.clone(), relative.clone(), uri.to_owned()));
            mapped.insert(source, relative.clone());
            relative
        };
        image["uri"] = relative.into();
    }
    // Validate every dependency before creating the destination package.
    copy_package_tree(folder, dest)?;
    let mut manifest = Vec::new();
    for (source, relative, original_uri) in files {
        let target = dest.join(&relative);
        std::fs::create_dir_all(target.parent().unwrap())?;
        std::fs::copy(&source, &target)?;
        let metadata: Vec<serde_json::Value> = [
            source.with_extension("json"),
            source.with_extension(format!(
                "{}.json",
                source.extension().unwrap_or_default().to_string_lossy()
            )),
        ]
        .iter()
        .filter_map(|sidecar| {
            std::fs::read(sidecar)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        })
        .collect();
        manifest.push(serde_json::json!({ "originalUri": original_uri, "file": relative,
            "originalFileName": source.file_name().map(|name| name.to_string_lossy()), "metadata": metadata }));
    }
    // The material inspector includes maps the GLB renderer does not use (packed
    // masks, detail layers, palettes). Its paths are relative to an ancestor of
    // the original export, so copying materials.json verbatim breaks the panel.
    let report = folder.join("materials.json");
    if report.is_file() {
        let mut report: serde_json::Value = serde_json::from_slice(&std::fs::read(report)?)?;
        for material in report["materials"].as_array_mut().into_iter().flatten() {
            for slot in material["textures"]
                .as_object_mut()
                .into_iter()
                .flat_map(|m| m.values_mut())
            {
                let Some(file) = slot["file"].as_str() else { continue };
                let original_uri = file.to_owned();
                let relative = image_path(file)?;
                let source = folder
                    .ancestors()
                    .filter_map(|base| base.join(&relative).canonicalize().ok())
                    .find(|path| path.starts_with(&allowed_root) && path.is_file());
                if let Some(source) = source {
                    let relative = if let Some(relative) = mapped.get(&source) {
                        relative.clone()
                    } else {
                        let base = crate::export::file_name(
                            &source.file_name().context("texture has no name")?.to_string_lossy(),
                        );
                        let mut name = base.clone();
                        let mut suffix = 1;
                        while !names.insert(name.to_lowercase()) {
                            let path = Path::new(&base);
                            name = format!(
                                "{}_{}.{}",
                                path.file_stem().unwrap().to_string_lossy(),
                                suffix,
                                path.extension().unwrap_or_default().to_string_lossy()
                            );
                            suffix += 1;
                        }
                        let relative = format!("textures/{name}");
                        std::fs::create_dir_all(dest.join("textures"))?;
                        std::fs::copy(&source, dest.join(&relative))?;
                        mapped.insert(source, relative.clone());
                        relative
                    };
                    aliases.insert(original_uri, relative.clone());
                    slot["file"] = relative.into();
                }
            }
        }
        std::fs::write(dest.join("materials.json"), serde_json::to_vec(&report)?)?;
    }
    // Shader extras also name secondary colour maps and palettes which PBR's image table
    // does not reference. Keep those bindings portable for the Map's layered materials.
    remap_strings(&mut document, &aliases);
    let mut json = serde_json::to_vec(&document)?;
    json.resize(json.len().next_multiple_of(4), b' ');
    let length = 20 + json.len() + bytes.len() - end;
    let mut packed = b"glTF".to_vec();
    packed.extend_from_slice(&2u32.to_le_bytes());
    packed.extend_from_slice(&u32::try_from(length)?.to_le_bytes());
    packed.extend_from_slice(&u32::try_from(json.len())?.to_le_bytes());
    packed.extend_from_slice(&0x4e4f_534au32.to_le_bytes());
    packed.extend_from_slice(&json);
    packed.extend_from_slice(&bytes[end..]);
    let target = dest.join(glb.file_name().unwrap());
    std::fs::write(&target, packed)?;
    std::fs::write(
        dest.join("model-textures.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "schemaVersion": 1, "images": manifest,
            "note": "glTF material bindings are retained. This lists images referenced by the GLB, not every shader texture in the native model."
        }))?,
    )?;
    Ok(target)
}

fn remap_strings(value: &mut serde_json::Value, mapped: &HashMap<String, String>) {
    match value {
        serde_json::Value::String(s) => {
            if let Some(next) = mapped.get(s) {
                *s = next.clone();
            }
        }
        serde_json::Value::Array(values) => {
            for value in values {
                remap_strings(value, mapped);
            }
        }
        serde_json::Value::Object(values) => {
            for value in values.values_mut() {
                remap_strings(value, mapped);
            }
        }
        _ => {}
    }
}

/// Copy package files while consolidating image metadata in model-textures.json.
fn copy_package_tree(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let source = entry.path();
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_package_tree(&source, &target)?;
        } else {
            let is_sidecar = source
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
                && (source.with_extension("png").is_file()
                    || source.with_extension("dds").is_file()
                    || source.file_stem().is_some_and(|stem| from.join(stem).is_file()));
            if !is_sidecar {
                std::fs::copy(source, target)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_textures_follow_the_model_and_keep_material_bindings() {
        let root = std::env::temp_dir().join(format!("openvi-portable-{}", std::process::id()));
        let model = root.join("cache/models/common/car");
        let textures = root.join("cache/textures");
        std::fs::create_dir_all(&model).unwrap();
        std::fs::create_dir_all(&textures).unwrap();
        std::fs::write(textures.join("body paint.png"), b"synthetic image").unwrap();
        std::fs::write(textures.join("body paint.json"), b"{}").unwrap();
        std::fs::write(textures.join("roughness mask.png"), b"packed mask").unwrap();
        std::fs::write(
            model.join("materials.json"),
            serde_json::to_vec(&serde_json::json!({"materials":[{
                "textures":{"diffusetex":{"file":"textures/body paint.png","status":"ok"},
                    "speculartex":{"file":"textures/roughness mask.png","status":"ok"}}
            }]}))
            .unwrap(),
        )
        .unwrap();
        let json = serde_json::json!({ "asset": { "version": "2.0" }, "images": [
            { "uri": "../../../textures/body%20paint.png" }, { "uri": "../../../textures/body%20paint.png" }],
            "textures": [{ "source": 0 }], "materials": [{ "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } },
                "extras":{"textures":[{"png":"textures/roughness mask.png","param":4}]}}] });
        let source = model.join("model.glb");
        std::fs::write(&source, crate::fixtures::glb(&json, &[1, 2, 3, 4])).unwrap();
        let dest = root.join("out");
        let target = copy_model(&source, &root.join("cache"), &dest).unwrap();
        let bytes = std::fs::read(target).unwrap();
        let end = 20 + word(&bytes, 12).unwrap() as usize;
        let actual: serde_json::Value = serde_json::from_slice(&bytes[20..end]).unwrap();
        assert_eq!(
            actual["materials"][0]["pbrMetallicRoughness"],
            json["materials"][0]["pbrMetallicRoughness"]
        );
        assert_eq!(
            actual["materials"][0]["extras"]["textures"][0]["png"],
            "textures/roughness mask.png"
        );
        assert_eq!(actual["textures"], json["textures"]);
        assert_eq!(actual["images"][0]["uri"], "textures/body_paint.png");
        assert_eq!(actual["images"][0], actual["images"][1]);
        assert_eq!(
            std::fs::read(dest.join("textures/body_paint.png")).unwrap(),
            b"synthetic image"
        );
        assert!(!dest.join("textures/body_paint.json").exists());
        let report = crate::model::material_report(&dest.join("model.glb")).unwrap();
        assert_eq!(report[0].textures.len(), 2);
        for slot in &report[0].textures {
            let file = slot.file.as_ref().expect("material panel texture was not packaged");
            assert!(file.starts_with(&dest));
            assert!(file.is_file());
        }
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dest.join("model-textures.json")).unwrap()).unwrap();
        assert_eq!(manifest["images"][0]["metadata"][0], serde_json::json!({}));
        assert_eq!(&bytes[end + 8..], &[1, 2, 3, 4]);
        assert_eq!(word(&bytes, 8).unwrap() as usize, bytes.len());
        assert!(copy_model(&source, &root.join("cache"), &model.join("out")).is_err());
        // Escaping dependencies must be rejected even if the image exists.
        assert!(copy_model(&source, &model, &root.join("escape")).is_err());
        // Missing or escaping dependencies must not produce a success report.
        std::fs::remove_file(textures.join("body paint.png")).unwrap();
        assert!(copy_model(&source, &root.join("cache"), &root.join("missing")).is_err());
        assert!(!root.join("missing").exists());
        assert!(copy_model(&source, &model, &root.join("escape")).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
