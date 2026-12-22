//! Template-based static drawable replacement. Only reads the unencrypted indexed resource.
//! GLB conversion runs in the bundled tool; native positions/indices are independently decoded here.
use std::path::Path;

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sixng_core::{drawable, resource::Resource};

// GTA VI 1.0.2.1 drawable resource version 0xB1, as in the pinned VISE
// stream-prop default donor flags 0x00005DAB / 0x00011D71. Geometry-only
// decoding cannot validate this streaming-store contract.
const LIMIT: u64 = 256 << 20;

fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    ensure!(size <= limit, "Model conversion file exceeds its size limit");
    let mut bytes = Vec::new();
    file.by_ref().take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 == size,
        "Model conversion file changed while reading"
    );
    Ok(bytes)
}

fn stored(bytes: &[u8]) -> Result<Resource> {
    ensure!(
        bytes.len() >= 16 && &bytes[..8] == b"RSC8\xb1\x1f\0\0",
        "Expected a stored static drawable"
    );
    let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let (s, g) = (word(8), word(12));
    ensure!(
        s & 15 == 11 && g & 15 == 1 && s < 1 << 28 && g < 1 << 28,
        "Unsupported drawable section flags"
    );
    let (s, g) = ((s & !15) as usize, (g & !15) as usize);
    ensure!(
        s > 0 && g > 0 && bytes.len() == 16 + s + g,
        "Drawable section lengths do not match"
    );
    Ok(Resource {
        sys: bytes[16..16 + s].to_vec(),
        gfx: bytes[16 + s..].to_vec(),
        gfx_base: 0,
    })
}

/// Decode the documented packed lanes directly. SixNG's preview helper mixes their low
/// bytes and requires a separate axis transform, so it is unsuitable for exact validation.
fn positions(blob: &[u8], count: usize) -> Result<Vec<[f32; 3]>> {
    ensure!(
        blob.len() >= 128 && 128 + count * 8 <= blob.len(),
        "Truncated position stream"
    );
    let word = |at| u32::from_le_bytes(blob[at..at + 4].try_into().unwrap());
    let axis = word(108) as usize;
    let order = [[2, 1, 0], [2, 0, 1], [0, 1, 2]]
        .get(axis)
        .context("Unknown position axis")?;
    let base: [f64; 3] = std::array::from_fn(|k| f64::from(f32::from_bits(word(96 + 4 * k))));
    let step: [f64; 3] = std::array::from_fn(|k| f64::from(f32::from_bits(word(112 + 4 * k))));
    ensure!(
        base.iter().chain(&step).all(|v| v.is_finite()) && step.iter().all(|v| *v > 0.0),
        "Invalid position quantization"
    );
    Ok((0..count)
        .map(|i| {
            let (a, b) = (word(128 + 8 * i), word(132 + 8 * i));
            let packed = [a >> 8, ((b & 65535) << 8) | (a & 255), b >> 16];
            let mut point = [0.0; 3];
            for k in 0..3 {
                point[order[k]] = (base[k] + f64::from(packed[k]) * step[k]) as f32;
            }
            point
        })
        .collect())
}

/// Write a small disposable template, retaining all shader, collision and object structures.
/// The caller owns and removes the staging directory.
pub fn prepare(
    archive: &Path,
    index_dir: &Path,
    archive_id: &str,
    offset: u64,
    name: &str,
    directory: &Path,
    member: Option<&str>,
) -> Result<crate::model_stream::Target> {
    let index = crate::index_cache::load(index_dir, archive_id)?;
    ensure!(
        std::fs::metadata(archive)?.len() == index.size,
        "Game archive changed; rescan it before importing"
    );
    let entry = index
        .entries
        .iter()
        .find(|entry| entry.off == offset)
        .context("Original resource is not indexed")?;
    ensure!(
        (member.is_some() || entry.name.as_deref() == Some(name)) && entry.rtype.as_deref() == Some("dr"),
        "Select the original standalone drawable to replace"
    );
    let resource = Resource::load(archive, entry)?;
    ensure!(
        resource.sys.len() + resource.gfx.len() <= LIMIT as usize,
        "Original model exceeds 256 MiB"
    );
    let selection = member
        .map(|member| crate::grouped_model::select(&resource, member))
        .transpose()?;
    let info = selection
        .as_ref()
        .map(|s| s.info.clone())
        .unwrap_or_else(|| drawable::describe(&resource));
    ensure!(
        info.members.is_empty() && info.skeleton.is_empty(),
        "Select one static member; rigged and whole-group rebuilding are unsupported"
    );
    ensure!(
        member.is_none_or(|member| member == name),
        "Selected member differs from the import target"
    );
    ensure!(
        !info.geometries.is_empty() && !info.models.is_empty(),
        "Original has no validated native geometry"
    );
    let target = if let Some(member) = member {
        crate::model_stream::dictionary_target(archive, index_dir, &index, &resource, member)?
    } else {
        let name = entry.name.clone().context("Original resource has no streaming name")?;
        crate::model_stream::Target {
            key: sixng_core::meta7a::asset_id(&name),
            name,
            extension: "zdr".into(),
        }
    };
    let mut bytes = b"RSC8\xb1\x1f\0\0".to_vec();
    for (section, flags) in [(&resource.sys, 11_u32), (&resource.gfx, 1_u32)] {
        ensure!(
            !section.is_empty() && section.len() % 16 == 0 && section.len() < 1 << 28,
            "Unsupported original section layout"
        );
        bytes.extend((section.len() as u32 | flags).to_le_bytes());
    }
    bytes.extend(&resource.sys);
    bytes.extend(&resource.gfx);
    let _ = stored(&bytes)?;
    std::fs::write(directory.join("template.rsc8"), bytes)?;
    // The export-space baseline permits Blender's vertex splitting/reordering without
    // re-encoding untouched native surfaces. Keep it only in disposable import staging.
    let baseline: Vec<_> = info
        .geometries
        .iter()
        .map(|geometry| -> Result<_> {
            let vb = &info.buffers[geometry.vertex_buffer];
            let ib = &info.buffers[geometry.index_buffer];
            let vertex = resource
                .gfx
                .get(vb.gfx_off as usize..(vb.gfx_off + vb.bytes) as usize)
                .context("Original vertex buffer out of bounds")?;
            let index = resource
                .gfx
                .get(ib.gfx_off as usize..(ib.gfx_off + ib.bytes) as usize)
                .context("Original index buffer out of bounds")?;
            let mesh = drawable::decode_mesh(
                vertex,
                vb.mesh_blob.as_ref().context("Original mesh layout unreadable")?,
                index,
            );
            ensure!(
                mesh.dropped == 0,
                "Original preview drops triangles; replacement is unsupported"
            );
            Ok(serde_json::json!({"positions": mesh.positions, "normals": mesh.normals,
            "uvs": mesh.uvs, "colors": mesh.colors, "colors1": mesh.colors1, "indices": mesh.indices}))
        })
        .collect::<Result<_>>()?;
    let mut metadata = serde_json::to_value(&info)?;
    metadata["export_baseline"] = serde_json::to_value(baseline)?;
    if let Some(selection) = selection {
        metadata["selected_member"] = serde_json::to_value(member)?;
        metadata["drawable_roots"] = serde_json::json!([selection.root]);
        metadata["native_shader_indices"] = serde_json::to_value(selection.native_shaders)?;
    }
    std::fs::write(directory.join("template.json"), serde_json::to_vec(&metadata)?)?;
    Ok(target)
}

#[derive(Deserialize)]
pub struct Check {
    pub geometries: Vec<GeometryCheck>,
}
#[derive(Deserialize)]
pub struct GeometryCheck {
    pub record: u64,
    #[serde(default)]
    pub shader: Option<u16>,
    #[serde(default)]
    pub preserved: bool,
    #[serde(default)]
    pub positions: Vec<[f32; 3]>,
    #[serde(default)]
    pub indices: Vec<u32>,
    #[serde(default)]
    pub uvs: Vec<Vec<[f32; 2]>>,
    #[serde(default)]
    pub colors: [Option<Vec<[u8; 4]>>; 2],
}

/// Decode every installed geometry with the existing independent reader, and retain original materials.
pub fn validate(directory: &Path, output: &Path) -> Result<(usize, usize)> {
    let original = stored(&read(&directory.join("template.rsc8"), LIMIT)?)?;
    let replacement = stored(&read(output, LIMIT)?)?;
    let old = drawable::describe(&original);
    let new = drawable::describe(&replacement);
    ensure!(
        old.name == new.name && old.tag == new.tag,
        "Converted resource changed its original identity"
    );
    ensure!(
        serde_json::to_value(&old.shaders)? == serde_json::to_value(&new.shaders)?,
        "Converted resource changed native shader properties"
    );
    ensure!(
        old.geometries.len() == new.geometries.len(),
        "Converted resource changed native geometry ownership"
    );
    let check: Check = serde_json::from_slice(&read(&directory.join("geometry-check.json"), 32 << 20)?)?;
    let metadata: serde_json::Value = serde_json::from_slice(&read(&directory.join("template.json"), 32 << 20)?)?;
    let member = metadata["selected_member"].as_str();
    let expected_records: std::collections::HashSet<_> = if let Some(member) = member {
        let selection = crate::grouped_model::select(&original, member)?;
        let changed = check
            .geometries
            .iter()
            .filter(|g| !g.preserved)
            .map(|g| g.record)
            .collect();
        crate::grouped_model::validate_untouched(&original, &replacement, member, &changed)?;
        selection.info.geometries.iter().map(|g| g.record_off).collect()
    } else {
        old.geometries.iter().map(|g| g.record_off).collect()
    };
    ensure!(
        check.geometries.len() == expected_records.len()
            && check.geometries.iter().all(|g| expected_records.contains(&g.record)),
        "Converted geometry report is incomplete or targets another member"
    );
    ensure!(old.models.len() == new.models.len(), "Native model count changed");
    for (previous, current) in old.models.iter().zip(&new.models) {
        let mut normalized = serde_json::to_value(current)?;
        normalized["shader_indices"] = serde_json::to_value(&previous.shader_indices)?;
        ensure!(
            serde_json::to_value(previous)? == normalized,
            "Native model grouping changed"
        );
        for (slot, &gi) in previous.geometries.iter().enumerate() {
            let record = old.geometries[gi].record_off;
            let desired = check
                .geometries
                .iter()
                .find(|g| g.record == record)
                .and_then(|g| g.shader)
                .unwrap_or(previous.shader_indices[slot]);
            ensure!(
                current.shader_indices[slot] == desired,
                "Native material binding differs from import"
            );
            ensure!(
                crate::grouped_model::family(&original, &old, previous, previous.shader_indices[slot])?
                    == crate::grouped_model::family(&replacement, &new, current, desired)?,
                "Native material reuse crossed shader families"
            );
        }
    }
    let mut vertices = 0;
    let mut triangles = 0;
    let mut seen = std::collections::HashSet::new();
    for expected in &check.geometries {
        ensure!(seen.insert(expected.record), "Duplicate converted geometry");
        let geometry = new
            .geometries
            .iter()
            .find(|g| g.record_off == expected.record)
            .context("Converted geometry record not found")?;
        let record = geometry.record_off as usize - 8;
        ensure!(
            original.sys.get(record + 48..record + 56) == replacement.sys.get(record + 48..record + 56),
            "Unknown native geometry word was changed"
        );
        let vertex = &new.buffers[geometry.vertex_buffer];
        let index = &new.buffers[geometry.index_buffer];
        let header = vertex
            .mesh_blob
            .as_ref()
            .context("Converted vertex layout is unreadable")?;
        let blob = replacement
            .gfx
            .get(vertex.gfx_off as usize..(vertex.gfx_off + vertex.bytes) as usize)
            .context("Vertex buffer outside graphics section")?;
        let ib = replacement
            .gfx
            .get(index.gfx_off as usize..(index.gfx_off + index.bytes) as usize)
            .context("Index buffer outside graphics section")?;
        if expected.preserved {
            let previous = old
                .geometries
                .iter()
                .find(|g| g.record_off == geometry.record_off)
                .context("Preserved geometry missing from original")?;
            ensure!(
                serde_json::to_value(previous)? == serde_json::to_value(geometry)?,
                "Preserved geometry descriptor changed"
            );
            for (before, after) in [
                (previous.vertex_buffer, geometry.vertex_buffer),
                (previous.index_buffer, geometry.index_buffer),
            ] {
                let a = &old.buffers[before];
                let b = &new.buffers[after];
                ensure!(
                    serde_json::to_value(a)? == serde_json::to_value(b)?,
                    "Preserved buffer descriptor changed"
                );
                ensure!(
                    original.gfx.get(a.gfx_off as usize..(a.gfx_off + a.bytes) as usize)
                        == replacement.gfx.get(b.gfx_off as usize..(b.gfx_off + b.bytes) as usize),
                    "Preserved native buffer changed"
                );
                let at = a.struct_off as usize;
                ensure!(
                    original.sys.get(at..at + 80) == replacement.sys.get(at..at + 80),
                    "Preserved native buffer structure changed"
                );
            }
            let count = header.vertex_count_guess.unwrap_or(0) as usize;
            let (indices, dropped) = drawable::decode_meshlets(ib, count);
            ensure!(dropped == 0, "Preserved native triangles unreadable");
            vertices += count;
            triangles += indices.len() / 3;
            continue;
        }
        let positions = positions(blob, header.vertex_count_guess.unwrap_or(0) as usize)?;
        ensure!(
            positions.len() == expected.positions.len() && !positions.is_empty(),
            "Converted vertex count disagrees with glTF"
        );
        let tolerance = header.position_step.iter().copied().fold(0.0002_f32, f32::max) * 1.1;
        for (actual, expected) in positions.iter().zip(&expected.positions) {
            ensure!(
                (0..3).all(|axis| actual[axis].is_finite()
                    && expected[axis].is_finite()
                    && (actual[axis] - expected[axis]).abs() <= tolerance),
                "Native position verification failed for {:#x}: actual {:?}, expected {:?}, tolerance {}",
                geometry.record_off,
                actual,
                expected,
                tolerance
            );
        }
        let (indices, dropped) = drawable::decode_meshlets(ib, positions.len());
        ensure!(
            dropped == 0 && indices == expected.indices,
            "Native triangle verification failed"
        );
        let decoded = drawable::decode_mesh(blob, header, ib);
        ensure!(
            decoded.uvs.len() == expected.uvs.len(),
            "Native UV channel count changed"
        );
        for ((_, actual), expected) in decoded.uvs.iter().zip(&expected.uvs) {
            ensure!(actual.len() == expected.len(), "Native UV vertex count changed");
            for (actual, expected) in actual.iter().zip(expected) {
                ensure!(
                    (0..2).all(|k| actual[k].is_finite()
                        && expected[k].is_finite()
                        && (actual[k] - expected[k]).abs() <= 1.0 / 16384.0 + 0.000001),
                    "Native UV verification failed"
                );
            }
        }
        for (actual, expected) in [&decoded.colors, &decoded.colors1].into_iter().zip(&expected.colors) {
            if let Some(expected) = expected {
                ensure!(
                    actual.as_ref() == Some(expected),
                    "Native material-mask verification failed"
                );
            }
        }
        vertices += positions.len();
        triangles += indices.len() / 3;
    }
    Ok((vertices, triangles))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packed_positions_preserve_lane_low_bytes_and_all_axis_orders() {
        let mut blob = vec![0; 136];
        let packed = [0x123456_u32, 0x654321, 0x9876];
        blob[128..132].copy_from_slice(&((packed[0] << 8) | (packed[1] & 255)).to_le_bytes());
        blob[132..136].copy_from_slice(&((packed[2] << 16) | (packed[1] >> 8)).to_le_bytes());
        for k in 0..3 {
            blob[112 + 4 * k..116 + 4 * k].copy_from_slice(&1.0_f32.to_le_bytes());
        }
        for (axis, order) in [[2, 1, 0], [2, 0, 1], [0, 1, 2]].iter().enumerate() {
            blob[108..112].copy_from_slice(&(axis as u32).to_le_bytes());
            let decoded = positions(&blob, 1).unwrap()[0];
            for k in 0..3 {
                assert_eq!(decoded[order[k]], packed[k] as f32);
            }
        }
        blob[108..112].copy_from_slice(&3_u32.to_le_bytes());
        assert!(positions(&blob, 1).is_err());
        assert!(positions(&blob[..130], 1).is_err());
    }

    #[test]
    fn rejects_bad_headers_and_truncated_sections() {
        assert!(stored(b"glTF synthetic").is_err());
        let mut bytes = b"RSC8\xb1\x1f\0\0".to_vec();
        bytes.extend(27_u32.to_le_bytes());
        bytes.extend(17_u32.to_le_bytes());
        bytes.extend([0; 32]);
        assert!(stored(&bytes).is_ok());
        let mut wrong_version = bytes.clone();
        wrong_version[4] = 0x41;
        wrong_version[8] = 20;
        assert!(stored(&wrong_version).is_err());
        bytes.pop();
        assert!(stored(&bytes).is_err());
    }
}
