//! Template-based drawable and original-rig vehicle replacement. Reads unencrypted indexed resources.
//! GLB conversion runs in the bundled tool; native positions/indices are independently decoded here.
use std::path::Path;

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sixng_core::{drawable, resource::Resource};

// GTA VI 1.0.2.1 drawable resource version 0xB1, as in the pinned VISE
// stream-prop default donor flags 0x00005DAB / 0x00011D71. Geometry-only
// decoding cannot validate this streaming-store contract.
// Vehicle FragmentStore resources instead require version 0x62, as in the
// pinned Vehicle Forge stored_vehicle_fragment writer.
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

pub(crate) fn stored(bytes: &[u8]) -> Result<Resource> {
    ensure!(
        bytes.len() >= 16 && &bytes[..4] == b"RSC8" && matches!(bytes[4], 0xb1 | 0x62) && bytes[5..8] == [0x1f, 0, 0],
        "Expected a supported stored drawable or vehicle fragment"
    );
    let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let (s, g) = (word(8), word(12));
    ensure!(
        ((s & 15) << 4 | (g & 15)) == u32::from(bytes[4]) && s < 1 << 28 && g < 1 << 28,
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
pub(crate) fn positions(blob: &[u8], count: usize) -> Result<Vec<[f32; 3]>> {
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
        (member.is_some() || entry.name.as_deref() == Some(name))
            && matches!(entry.rtype.as_deref(), Some("dr" | "ft")),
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
    let vehicle = info.tag.as_deref() == Some("ft") && !info.skeleton.is_empty();
    ensure!(
        info.members.is_empty() && (info.skeleton.is_empty() || vehicle),
        "Select a static member or a vehicle retaining its original skeleton"
    );
    ensure!(
        !vehicle || (member.is_none() && info.models.iter().all(|m| !m.part)),
        "Vehicle replacement currently requires its complete main drawable and LODs"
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
            extension: if vehicle { "zft" } else { "zdr" }.into(),
        }
    };
    let version: u8 = if vehicle { 0x62 } else { 0xb1 };
    let mut bytes = b"RSC8".to_vec();
    bytes.extend([version, 0x1f, 0, 0]);
    for (section, flags) in [
        (&resource.sys, u32::from(version >> 4)),
        (&resource.gfx, u32::from(version & 15)),
    ] {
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
            validate_triangle_padding(index, mesh.positions.len(), mesh.dropped)?;
            Ok(serde_json::json!({"positions": mesh.positions, "normals": mesh.normals,
            "uvs": mesh.uvs, "colors": mesh.colors, "colors1": mesh.colors1, "indices": mesh.indices,
            "joints": mesh.joints, "weights": mesh.weights}))
        })
        .collect::<Result<_>>()?;
    let mut metadata = serde_json::to_value(&info)?;
    metadata["export_baseline"] = serde_json::to_value(baseline)?;
    if vehicle {
        metadata["skeleton_layout"] = skeleton_layout(&resource, &info.skeleton)?;
        let root = resource
            .sys_off(resource.u64(0x18))
            .context("Vehicle drawable pointer is invalid")?;
        metadata["drawable_roots"] = serde_json::json!([root]);
        metadata["native_extension"] = serde_json::json!("zft");
    } else {
        metadata["native_extension"] = serde_json::json!("zdr");
    }
    if let Some(selection) = selection {
        metadata["selected_member"] = serde_json::to_value(member)?;
        metadata["drawable_roots"] = serde_json::json!([selection.root]);
        metadata["native_shader_indices"] = serde_json::to_value(selection.native_shaders)?;
    }
    std::fs::write(directory.join("template.json"), serde_json::to_vec(&metadata)?)?;
    Ok(target)
}

/// Native strips may contain repeated-index padding triangles. Never accept an
/// invalid descriptor/remap as padding, and retain untouched buffers byte-exact.
fn validate_triangle_padding(ib: &[u8], count: usize, dropped: usize) -> Result<()> {
    ensure!(ib.len() >= 12, "Truncated native meshlet header");
    let short = |at| u16::from_le_bytes(ib[at..at + 2].try_into().unwrap()) as usize;
    let word = |at| u32::from_le_bytes(ib[at..at + 4].try_into().unwrap()) as usize;
    let groups = short(0);
    let triangles = word(4);
    let remaps = word(8);
    let tri = 12_usize
        .checked_add(16_usize.checked_mul(groups).context("Meshlet count overflow")?)
        .context("Meshlet offset overflow")?;
    let remap = tri
        .checked_add(4_usize.checked_mul(triangles).context("Triangle count overflow")?)
        .context("Remap offset overflow")?;
    ensure!(
        remap
            .checked_add(2_usize.checked_mul(remaps).context("Remap count overflow")?)
            .is_some_and(|end| end <= ib.len()),
        "Truncated native meshlet arrays"
    );
    let mut starts = Vec::new();
    let mut previous = 0;
    let mut wrap = 0;
    for i in 0..groups {
        let value = short(16 + 16 * i);
        if value < previous {
            wrap += 65536;
        }
        previous = value;
        starts.push(value + wrap);
    }
    let mut padding = 0;
    for i in 0..triangles {
        let value = word(tri + 4 * i);
        let group = value >> 21;
        ensure!(group < starts.len(), "Native triangle owns an invalid meshlet");
        let mut indices = [0; 3];
        for (k, shift) in [0, 7, 14].into_iter().enumerate() {
            let at = starts[group] + ((value >> shift) & 127);
            ensure!(at < remaps, "Native triangle remap outside table");
            indices[k] = short(remap + 2 * at);
            ensure!(indices[k] < count, "Native triangle vertex outside buffer");
        }
        if indices[0] == indices[1] || indices[1] == indices[2] || indices[0] == indices[2] {
            padding += 1;
        }
    }
    ensure!(padding == dropped, "Native preview dropped non-padding triangles");
    Ok(())
}

fn skeleton_layout(r: &Resource, bones: &[drawable::Bone]) -> Result<serde_json::Value> {
    let n = bones.len();
    ensure!(n > 1 && n <= 65535, "Invalid original vehicle skeleton size");
    let arrays: Vec<_> = (0..r.sys.len().saturating_sub(80 * n))
        .step_by(16)
        .filter(|&start| {
            bones.iter().enumerate().all(|(i, b)| {
                let at = start + 80 * i;
                r.u16(at + 0x48) == b.index
                    && r.u16(at + 0x46) == b.parent.unwrap_or(65535)
                    && r.sys_off(r.u64(at + 0x30)).and_then(|p| r.cstr(p)).as_deref() == Some(b.name.as_str())
            })
        })
        .collect();
    ensure!(arrays.len() == 1, "Original skeleton records are ambiguous");
    let start = arrays[0];
    for at in (0..r.sys.len().saturating_sub(32)).step_by(8) {
        if r.u64(at) != 0x50000000 + start as u64 {
            continue;
        }
        let (Some(inverse), Some(local), Some(parents)) = (
            r.sys_off(r.u64(at + 8)),
            r.sys_off(r.u64(at + 16)),
            r.sys_off(r.u64(at + 24)),
        ) else {
            continue;
        };
        if inverse + 64 * n > r.sys.len() || local + 64 * n > r.sys.len() || parents + 2 * n > r.sys.len() {
            continue;
        }
        let valid = bones.iter().all(|b| {
            let i = usize::from(b.index);
            r.u16(parents + 2 * i) == b.parent.unwrap_or(65535)
                && (0..3).all(|k| (r.f32(local + 64 * i + 48 + 4 * k) - b.translation[k]).abs() < 0.00001)
                && b.bind_matrix.is_some_and(|world| {
                    let expected = drawable::affine_inverse(&world);
                    (0..16).filter(|k| ![3, 7, 11, 15].contains(k)).all(|k| {
                        r.f32(inverse + 64 * i + 4 * k).is_finite()
                            && (r.f32(inverse + 64 * i + 4 * k) - expected[k]).abs() < 0.0003
                    })
                })
        });
        if valid {
            return Ok(
                serde_json::json!({"bones":start,"local_matrices":local,"inverse_matrices":inverse,"parents":parents}),
            );
        }
    }
    anyhow::bail!("Original vehicle bind tables are not validated")
}

fn validate_skeleton(old: &[drawable::Bone], new: &[drawable::Bone], changes: &[BoneCheck]) -> Result<()> {
    ensure!(old.len() == new.len(), "Native skeleton bone count changed");
    let mut seen = std::collections::HashSet::new();
    for c in changes {
        ensure!(
            seen.insert(c.index) && usize::from(c.index) < old.len(),
            "Duplicate or invalid edited bone"
        );
    }
    for (a, b) in old.iter().zip(new) {
        ensure!(
            a.index == b.index
                && a.name == b.name
                && a.parent == b.parent
                && a.next_sibling == b.next_sibling
                && a.flags == b.flags
                && a.hash16 == b.hash16
                && a.rotation == b.rotation
                && a.scale == b.scale
                && a.parent_hash == b.parent_hash,
            "Native bone identity, hierarchy or orientation changed"
        );
        if let Some(c) = changes.iter().find(|c| c.index == a.index) {
            ensure!(
                c.name == a.name
                    && b.pivot
                        .is_some_and(|p| (0..3).all(|k| (p[k] - c.pivot[k]).abs() < 0.0003))
                    && (0..3).all(|k| (b.translation[k] - c.translation[k]).abs() < 0.0003)
                    && b.bind_matrix
                        .is_some_and(|m| (0..16).all(|k| (m[k] - c.bind_matrix[k]).abs() < 0.0003)),
                "Native edited light-bone transform verification failed"
            );
        } else {
            ensure!(
                a.translation == b.translation && a.bind_matrix == b.bind_matrix && a.pivot == b.pivot,
                "Unedited native bone transform changed"
            );
        }
    }
    Ok(())
}

fn validate_provenance(
    r: &Resource,
    info: &drawable::DrawableInfo,
    record: u64,
    blob: &[u8],
    header: &drawable::MeshBlobHeader,
    indices: &[usize],
) -> Result<()> {
    let geo = info
        .geometries
        .iter()
        .find(|g| g.record_off == record)
        .context("Original provenance geometry missing")?;
    let buffer = &info.buffers[geo.vertex_buffer];
    let h = buffer
        .mesh_blob
        .as_ref()
        .context("Original provenance layout missing")?;
    let old = &r.gfx[buffer.gfx_off as usize..(buffer.gfx_off + buffer.bytes) as usize];
    let count = h.vertex_count_guess.unwrap_or(0) as usize;
    ensure!(
        indices.len() == header.vertex_count_guess.unwrap_or(0) as usize && indices.iter().all(|i| *i < count),
        "Invalid native source provenance"
    );
    let decl = r
        .sys_off(r.u64(buffer.struct_off as usize + 64))
        .context("Original declaration missing")?;
    for &(slot, offset, _) in &h.sections {
        if [0, 1, 2, 3, 4, 6, 8, 11, 12, 14, 15, 18, 19].contains(&slot) {
            continue;
        }
        let semantic = (0..52)
            .find(|s| r.sys[decl + 208 + s] != 0 && r.u32(decl + 4 * s) == offset)
            .context("Unknown native declaration channel")?;
        let width = usize::from(r.sys[decl + 208 + semantic]);
        let after = header
            .sections
            .iter()
            .find(|x| x.0 == slot)
            .context("Opaque native stream disappeared")?
            .1 as usize;
        for (i, source) in indices.iter().enumerate() {
            ensure!(
                old.get(offset as usize + source * width..offset as usize + (source + 1) * width)
                    == blob.get(after + i * width..after + (i + 1) * width),
                "Opaque vehicle channel changed from declared source vertex"
            );
        }
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct Check {
    pub geometries: Vec<GeometryCheck>,
    #[serde(default)]
    pub skeleton: Vec<BoneCheck>,
}
#[derive(Deserialize)]
pub struct BoneCheck {
    pub index: u16,
    pub name: String,
    pub pivot: [f32; 3],
    pub translation: [f32; 3],
    pub bind_matrix: [f32; 16],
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
    #[serde(default)]
    pub joints: Option<Vec<[u16; 4]>>,
    #[serde(default)]
    pub weights: Option<Vec<[u8; 4]>>,
    #[serde(default)]
    pub source_indices: Option<Vec<usize>>,
}

/// Decode every installed geometry with the existing independent reader, and retain original materials.
pub fn validate(directory: &Path, output: &Path) -> Result<(usize, usize)> {
    let original_bytes = read(&directory.join("template.rsc8"), LIMIT)?;
    let replacement_bytes = read(output, LIMIT)?;
    let original = stored(&original_bytes)?;
    let replacement = stored(&replacement_bytes)?;
    let old = drawable::describe(&original);
    let new = drawable::describe(&replacement);
    let version = if old.tag.as_deref() == Some("ft") { 0x62 } else { 0xb1 };
    ensure!(
        original_bytes[4] == version && replacement_bytes[4] == version,
        "Native resource version differs from the original model type"
    );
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
    let check: Check = serde_json::from_slice(&read(&directory.join("geometry-check.json"), LIMIT)?)?;
    validate_skeleton(&old.skeleton, &new.skeleton, &check.skeleton)?;
    let metadata: serde_json::Value = serde_json::from_slice(&read(&directory.join("template.json"), LIMIT)?)?;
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
            validate_triangle_padding(ib, count, dropped)?;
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
        if let Some(joints) = &expected.joints {
            ensure!(
                decoded.joints.as_ref() == Some(joints),
                "Native vehicle joint verification failed"
            );
            ensure!(
                joints.iter().flatten().all(|i| usize::from(*i) < new.skeleton.len()),
                "Vehicle joint outside original skeleton"
            );
        }
        if let Some(weights) = &expected.weights {
            ensure!(
                decoded.weights.as_ref() == Some(weights),
                "Native vehicle weight verification failed"
            );
        }
        if let Some(indices) = &expected.source_indices {
            validate_provenance(&original, &old, geometry.record_off, blob, header, indices)?;
        }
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

    #[test]
    fn fragment_header_uses_both_62_nibbles() {
        let mut bytes = b"RSC8\x62\x1f\0\0".to_vec();
        bytes.extend(22_u32.to_le_bytes());
        bytes.extend(18_u32.to_le_bytes());
        bytes.extend([0; 32]);
        assert!(stored(&bytes).is_ok());
        bytes[8] = 27;
        bytes[12] = 17;
        assert!(stored(&bytes).is_err());
    }
}
