//! Checked edits to one existing drawable inside a grouped resource.
use anyhow::{Context, Result, ensure};
use sixng_core::{
    drawable::{self, DrawableInfo, Model},
    resource::Resource,
};
use std::collections::HashSet;

pub struct Selection {
    pub info: DrawableInfo,
    pub root: usize,
    pub native_shaders: Vec<u16>,
}

pub fn select(resource: &Resource, name: &str) -> Result<Selection> {
    let full = drawable::describe(resource);
    let index = full
        .members
        .iter()
        .position(|member| member == name)
        .context("Selected model is not in this resource")?;
    let root = drawable::dictionary_members(resource)[index].root;
    let mut info = full.clone();
    drawable::select_member(resource, &mut info, name)?;
    ensure!(
        !info.models.is_empty() && !info.geometries.is_empty() && info.skeleton.is_empty(),
        "Only static grouped members with readable geometry are supported"
    );
    let owned: HashSet<_> = info.geometries.iter().map(|g| g.record_off).collect();
    let buffers: HashSet<_> = info.buffers.iter().map(|b| b.struct_off).collect();
    for model in full.models.iter().filter(|m| m.member != Some(index as u32)) {
        for &geometry in &model.geometries {
            let geometry = &full.geometries[geometry];
            ensure!(
                !owned.contains(&geometry.record_off)
                    && ![geometry.vertex_buffer, geometry.index_buffer]
                        .iter()
                        .any(|&i| buffers.contains(&full.buffers[i].struct_off)),
                "This member shares native geometry/buffers with another model; independent replacement is unsupported"
            );
        }
    }
    let mut native_shaders = vec![None; info.shaders.len()];
    for model in &info.models {
        let table = resource
            .sys_off(resource.u64(model.struct_off as usize - 8 + 32))
            .context("Invalid native shader map")?;
        for (slot, &shader) in model.shader_indices.iter().enumerate() {
            let native = resource.u16(table + slot * 2);
            let mapped = native_shaders
                .get_mut(shader as usize)
                .context("Unresolved member shader")?;
            ensure!(
                mapped.is_none_or(|old| old == native),
                "Inconsistent member shader mapping"
            );
            *mapped = Some(native);
        }
    }
    let native_shaders = native_shaders
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .context("Unused member shader mapping")?;
    info.members.clear();
    Ok(Selection {
        info,
        root,
        native_shaders,
    })
}

pub fn family(resource: &Resource, info: &DrawableInfo, model: &Model, index: u16) -> Result<u32> {
    if let Some(member) = model.member {
        let roots = drawable::dictionary_members(resource);
        let root = roots.get(member as usize).context("Missing member root")?.root;
        let group = resource
            .sys_off(resource.u64(root + 16))
            .context("Missing member shader group")?;
        let array = resource
            .sys_off(resource.u64(group + 16))
            .context("Missing member shader array")?;
        let record = resource
            .sys_off(resource.u64(array + 8 * usize::from(index)))
            .context("Missing member shader")?;
        ensure!(record + 4 <= resource.sys.len(), "Truncated member shader");
        Ok(resource.u32(record))
    } else {
        let shader = info.shaders.get(index as usize).context("Missing shader")?;
        Ok(u32::from_str_radix(&shader.name_hash, 16)?)
    }
}

/// Only measured geometry, bounds, material bindings and the resource page-map pointer may change.
/// All old graphics bytes and every other system byte must survive a member edit exactly.
pub fn validate_untouched(old: &Resource, new: &Resource, name: &str, changed: &HashSet<u64>) -> Result<()> {
    let selected = select(old, name)?;
    ensure!(
        drawable::dictionary_members(old) == drawable::dictionary_members(new),
        "Grouped member identities/roots changed"
    );
    ensure!(
        new.gfx.starts_with(&old.gfx) && new.sys.len() >= old.sys.len(),
        "Grouped replacement overwrote original resource data"
    );
    let mut allowed = vec![false; old.sys.len()];
    let mut mark = |at: usize, length: usize| -> Result<()> {
        allowed
            .get_mut(at..at.checked_add(length).context("Range overflow")?)
            .context("Native edit range outside original resource")?
            .fill(true);
        Ok(())
    };
    mark(8, 8)?; // Resource page-map pointer; the converter appends a fresh page map.
    mark(selected.root + 32, 44)?;
    for geometry in &selected.info.geometries {
        if !changed.contains(&geometry.record_off) {
            continue;
        }
        let vb = &selected.info.buffers[geometry.vertex_buffer];
        let ib = &selected.info.buffers[geometry.index_buffer];
        for buffer in [vb, ib] {
            mark(buffer.struct_off as usize + 8, 4)?;
            mark(buffer.struct_off as usize + 24, 8)?;
        }
        mark(vb.struct_off as usize + 64, 8)?;
        let holder = old
            .sys_off(old.u64(geometry.record_off as usize - 8 + 64))
            .context("Invalid index holder")?;
        mark(holder + 8, 8)?;
    }
    for model in &selected.info.models {
        let at = model.struct_off as usize - 8;
        let count = model.geometries.len();
        let bounds = old.sys_off(old.u64(at + 24)).context("Invalid model bounds")?;
        mark(bounds, 32 * (count + usize::from(count > 1)))?;
        let shaders = old.sys_off(old.u64(at + 32)).context("Invalid material map")?;
        mark(shaders, 2 * count)?;
    }
    if let Some(table) = old.sys_off(old.u64(selected.root + 176)) {
        ensure!(
            old.sys.get(selected.root + 184) == Some(&3),
            "Unsupported member texture-streaming table"
        );
        for (row, width) in [(3, 4), (4, 80)] {
            let count = usize::from(old.u16(table + row * 16 + 8));
            if count > 0 {
                mark(
                    old.sys_off(old.u64(table + row * 16))
                        .context("Invalid streaming array")?,
                    count * width,
                )?;
            }
        }
        mark(table + 72, 4)?;
    }
    ensure!(
        old.sys
            .iter()
            .zip(&new.sys)
            .zip(&allowed)
            .all(|((a, b), allowed)| a == b || *allowed),
        "Converted member changed unrelated native structures"
    );
    // Shared bounds/shader tables must not let a permitted edit affect another member.
    for member in drawable::dictionary_members(old).iter().filter(|m| m.name != name) {
        ensure!(
            old.sys.get(member.root..member.root + 192) == new.sys.get(member.root..member.root + 192),
            "Another member's root changed"
        );
        let mut a = drawable::describe(old);
        drawable::select_member(old, &mut a, &member.name)?;
        let mut b = drawable::describe(new);
        drawable::select_member(new, &mut b, &member.name)?;
        ensure!(
            serde_json::to_value(&a.models)? == serde_json::to_value(&b.models)?
                && serde_json::to_value(&a.geometries)? == serde_json::to_value(&b.geometries)?
                && serde_json::to_value(&a.buffers)? == serde_json::to_value(&b.buffers)?
                && serde_json::to_value(&a.shaders)? == serde_json::to_value(&b.shaders)?,
            "An unselected member's geometry/materials changed"
        );
        for model in &a.models {
            let count = model.geometries.len();
            for (field, length) in [(24, 32 * (count + usize::from(count > 1))), (32, 2 * count)] {
                let at = old
                    .sys_off(old.u64(model.struct_off as usize - 8 + field))
                    .context("Invalid sibling array")?;
                ensure!(
                    old.sys.get(at..at + length) == new.sys.get(at..at + length),
                    "An unselected member's bounds/bindings changed"
                );
            }
        }
    }
    Ok(())
}
