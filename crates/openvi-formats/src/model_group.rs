//! Assemble member previews with their own material tables, without changing native resources.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub(crate) fn relative(from: &Path, to: &Path) -> PathBuf {
    let a: Vec<_> = from.components().collect();
    let b: Vec<_> = to.components().collect();
    let common = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let mut result = PathBuf::new();
    for _ in common..a.len() {
        result.push("..");
    }
    for component in &b[common..] {
        result.push(component.as_os_str());
    }
    result
}
fn bump(value: &mut Value, by: usize) {
    if let Some(index) = value.as_u64() {
        *value = json!(index + by as u64);
    }
}
fn bump_field(value: &mut Value, key: &str, by: usize) {
    if let Some(index) = value.get_mut(key) {
        bump(index, by);
    }
}
fn material_textures(value: &mut Value, by: usize) {
    if let Some(object) = value.as_object_mut() {
        for (key, value) in object {
            if key == "extras" {
                continue;
            }
            if key.ends_with("Texture") {
                bump(&mut value["index"], by);
            } else {
                material_textures(value, by);
            }
        }
    }
}
pub(crate) fn read(path: &Path) -> Result<(Value, Vec<u8>)> {
    let bytes = std::fs::read(path)?;
    let word = |at| -> Result<usize> {
        Ok(u32::from_le_bytes(bytes.get(at..at + 4).context("Truncated GLB")?.try_into()?) as usize)
    };
    ensure!(
        bytes.starts_with(b"glTF") && word(4)? == 2 && word(8)? == bytes.len(),
        "Invalid member GLB"
    );
    let length = word(12)?;
    ensure!(
        word(16)? == 0x4e4f534a && word(24 + length)? == 0x004e4942,
        "Unexpected GLB chunks"
    );
    let doc = serde_json::from_slice(bytes.get(20..20 + length).context("Truncated JSON")?)?;
    Ok((doc, bytes.get(28 + length..).context("Truncated binary")?.to_vec()))
}
pub(crate) fn write(path: &Path, doc: &Value, binary: &[u8]) -> Result<()> {
    let mut json = serde_json::to_vec(doc)?;
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut bytes = b"glTF".to_vec();
    for value in [
        2,
        (28 + json.len() + binary.len()) as u32,
        json.len() as u32,
        0x4e4f534a,
    ] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend(json);
    bytes.extend((binary.len() as u32).to_le_bytes());
    bytes.extend(0x004e4942_u32.to_le_bytes());
    bytes.extend(binary);
    std::fs::write(path, bytes)?;
    Ok(())
}

pub fn combine(members: &[(String, PathBuf)], allowed_root: &Path, folder: &Path) -> Result<PathBuf> {
    ensure!(!members.is_empty(), "No member previews");
    std::fs::create_dir_all(folder)?;
    let folder = folder.canonicalize()?;
    let allowed_root = allowed_root.canonicalize()?;
    ensure!(
        folder.starts_with(&allowed_root),
        "Combined preview outside session exports"
    );
    let mut doc = json!({"asset":{"version":"2.0","generator":"sixng-extractor"},"scene":0,"scenes":[{"name":"Grouped models","nodes":[]}],"nodes":[],"meshes":[],"materials":[],"textures":[],"images":[],"samplers":[],"bufferViews":[],"accessors":[],"buffers":[{"byteLength":0}]});
    let mut binary = Vec::new();
    let mut reports = Vec::new();
    for (name, path) in members {
        ensure!(
            path.canonicalize()?.starts_with(&allowed_root),
            "Member preview outside session"
        );
        let (mut source, data) = read(path)?;
        ensure!(
            source["skins"].as_array().is_none_or(Vec::is_empty)
                && source["animations"].as_array().is_none_or(Vec::is_empty),
            "Grouped rigged/animated previews are unsupported"
        );
        let base = path.parent().context("Member has no folder")?;
        let counts = |key: &str| doc[key].as_array().map_or(0, Vec::len);
        let (nodes, meshes, materials, textures, images, samplers, views, accessors) = (
            counts("nodes"),
            counts("meshes"),
            counts("materials"),
            counts("textures"),
            counts("images"),
            counts("samplers"),
            counts("bufferViews"),
            counts("accessors"),
        );
        binary.resize(binary.len().next_multiple_of(4), 0);
        let start = binary.len();
        binary.extend(data);
        let relocate_file = |file: &str| -> Result<String> {
            let file = base.join(crate::model_package::image_path(file)?).canonicalize()?;
            ensure!(file.starts_with(&allowed_root), "Texture outside session exports");
            Ok(relative(&folder, &file).to_string_lossy().replace('\\', "/"))
        };
        for image in source["images"].as_array_mut().into_iter().flatten() {
            if let Some(uri) = image["uri"].as_str().filter(|uri| !uri.starts_with("data:")) {
                image["uri"] = json!(relocate_file(uri)?);
            }
            bump_field(image, "bufferView", views);
        }
        for texture in source["textures"].as_array_mut().into_iter().flatten() {
            bump_field(texture, "source", images);
            bump_field(texture, "sampler", samplers);
        }
        for material in source["materials"].as_array_mut().into_iter().flatten() {
            material_textures(material, textures);
            material["name"] = json!(format!("{name} / {}", material["name"].as_str().unwrap_or("Material")));
        }
        for view in source["bufferViews"].as_array_mut().into_iter().flatten() {
            ensure!(view["buffer"].as_u64().unwrap_or(0) == 0, "Unexpected member buffer");
            view["buffer"] = json!(0);
            view["byteOffset"] = json!(start as u64 + view["byteOffset"].as_u64().unwrap_or(0));
        }
        for accessor in source["accessors"].as_array_mut().into_iter().flatten() {
            bump_field(accessor, "bufferView", views);
            if !accessor["sparse"].is_null() {
                for key in ["indices", "values"] {
                    bump(&mut accessor["sparse"][key]["bufferView"], views);
                }
            }
        }
        for mesh in source["meshes"].as_array_mut().into_iter().flatten() {
            for primitive in mesh["primitives"].as_array_mut().into_iter().flatten() {
                bump_field(primitive, "indices", accessors);
                bump_field(primitive, "material", materials);
                for index in primitive["attributes"]
                    .as_object_mut()
                    .into_iter()
                    .flatten()
                    .map(|(_, value)| value)
                {
                    bump(index, accessors);
                }
                for target in primitive
                    .get_mut("targets")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                {
                    for index in target.as_object_mut().into_iter().flatten().map(|(_, value)| value) {
                        bump(index, accessors);
                    }
                }
            }
        }
        for node in source["nodes"].as_array_mut().into_iter().flatten() {
            bump_field(node, "mesh", meshes);
            for child in node
                .get_mut("children")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                bump(child, nodes);
            }
        }
        let children: Vec<_> = source["scenes"][source["scene"].as_u64().unwrap_or(0) as usize]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|n| n.as_u64().map(|n| n + nodes as u64))
            .collect();
        for key in [
            "nodes",
            "meshes",
            "materials",
            "textures",
            "images",
            "samplers",
            "bufferViews",
            "accessors",
        ] {
            doc[key]
                .as_array_mut()
                .unwrap()
                .extend(source[key].as_array().into_iter().flatten().cloned());
        }
        let parent = doc["nodes"].as_array().unwrap().len();
        doc["nodes"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name":name,"children":children}));
        doc["scenes"][0]["nodes"].as_array_mut().unwrap().push(json!(parent));
        for key in ["extensionsUsed", "extensionsRequired"] {
            for extension in source[key].as_array().into_iter().flatten() {
                if doc[key].is_null() {
                    doc[key] = json!([]);
                }
                let values = doc[key].as_array_mut().unwrap();
                if !values.contains(extension) {
                    values.push(extension.clone());
                }
            }
        }
        let mut report: Value = serde_json::from_slice(&std::fs::read(base.join("materials.json"))?)?;
        let items = report["materials"]
            .as_array_mut()
            .context("Missing member material report")?;
        ensure!(
            items.len() == source["materials"].as_array().map_or(0, Vec::len),
            "Member material report count differs"
        );
        for (i, material) in items.iter_mut().enumerate() {
            material["index"] = json!(materials + i);
            material["shader"] = json!(format!(
                "{name} / {}",
                material["shader"].as_str().unwrap_or("Material")
            ));
            for texture in material["textures"]
                .as_object_mut()
                .into_iter()
                .flatten()
                .map(|(_, value)| value)
            {
                if let Some(file) = texture["file"].as_str() {
                    // Reports use export-root-relative paths, unlike glTF image URIs.
                    let resolved = base
                        .ancestors()
                        .map(|p| p.join(file))
                        .find(|p| p.is_file())
                        .context("Missing reported texture")?
                        .canonicalize()?;
                    ensure!(resolved.starts_with(&allowed_root), "Reported texture outside session");
                    texture["file"] = json!(relative(&folder, &resolved).to_string_lossy().replace('\\', "/"));
                }
            }
        }
        reports.extend(items.iter().cloned());
        if !folder.join("model.json").exists() {
            std::fs::copy(base.join("model.json"), folder.join("model.json"))?;
        }
    }
    binary.resize(binary.len().next_multiple_of(4), 0);
    doc["buffers"][0]["byteLength"] = json!(binary.len());
    let output = folder.join("model.glb");
    write(&output, &doc, &binary)?;
    std::fs::write(
        folder.join("materials.json"),
        serde_json::to_vec(&json!({"materials":reports}))?,
    )?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn members_keep_separate_materials_textures_and_geometry_references() {
        let root = std::env::temp_dir().join(format!("openvi-group-materials-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut members = Vec::new();
        for (name, colour) in [("first", [1.0, 0.0, 0.0, 1.0]), ("second", [0.0, 1.0, 0.0, 1.0])] {
            let folder = root.join(name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("colour.png"), b"synthetic").unwrap();
            std::fs::write(folder.join("model.json"), b"{}").unwrap();
            let doc = json!({"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0}]}],"materials":[{"name":"same local shader slot","pbrMetallicRoughness":{"baseColorFactor":colour,"baseColorTexture":{"index":0}},"normalTexture":{"index":0}}],"images":[{"uri":"colour.png"}],"textures":[{"source":0}],"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":12}],"accessors":[{"bufferView":0,"componentType":5126,"count":1,"type":"VEC3"}],"buffers":[{"byteLength":12}]});
            let path = folder.join("model.glb");
            write(&path, &doc, &[0; 12]).unwrap();
            std::fs::write(folder.join("materials.json"),serde_json::to_vec(&json!({"materials":[{"index":0,"shader":"same slot","textures":{"diffuse":{"file":"colour.png","texture_hash":name}}}]})).unwrap()).unwrap();
            members.push((name.to_owned(), path));
        }
        let output = combine(&members, &root, &root.join("combined")).unwrap();
        let (doc, binary) = read(&output).unwrap();
        assert_eq!(binary.len(), 24);
        assert_eq!(doc["meshes"][1]["primitives"][0]["material"], 1);
        assert_eq!(doc["meshes"][1]["primitives"][0]["attributes"]["POSITION"], 1);
        assert_eq!(doc["nodes"][2]["mesh"], 1);
        assert_eq!(doc["bufferViews"][1]["byteOffset"], 12);
        assert_eq!(
            doc["materials"][1]["pbrMetallicRoughness"]["baseColorTexture"]["index"],
            1
        );
        assert_eq!(doc["materials"][1]["normalTexture"]["index"], 1);
        assert_eq!(doc["images"][1]["uri"], "../second/colour.png");
        assert!(doc["nodes"][0].get("children").is_none());
        assert!(doc["nodes"][1].get("mesh").is_none());
        assert!(doc["images"][0].get("bufferView").is_none());
        assert!(doc["textures"][0].get("sampler").is_none());
        assert!(doc["meshes"][0]["primitives"][0].get("targets").is_none());
        let report = crate::model::material_report(&output).unwrap();
        assert_eq!(report.len(), 2);
        assert_eq!(report[1].index, 1);
        assert_eq!(report[1].textures[0].texture_hash.as_deref(), Some("second"));
        assert!(
            report[1].textures[0]
                .file
                .as_ref()
                .unwrap()
                .ends_with("second/colour.png")
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
