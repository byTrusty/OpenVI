//! Read-only model-load profiling. Intermediate exports are removed when the probe exits.
use anyhow::{Result, ensure};
use sixng_core::{
    export::{ExportOptions, Workspace, export_entry},
    scan,
};
use std::{path::PathBuf, time::Instant};
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        args.len() == 4,
        "usage: map_loading_probe <game> <index-dir> <model-name>"
    );
    let game = PathBuf::from(&args[1]);
    let index = scan::load_index(&scan::index_path(&PathBuf::from(&args[2]), "levels.rpf"))?;
    let name = &args[3];
    let mut entry = index
        .entries
        .iter()
        .find(|e| e.name.as_deref() == Some(name) || e.members.contains(name))
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("model not found"))?;
    if entry.members.contains(name) {
        entry.id = format!("{}#{name}", entry.id);
        entry.name = Some(name.clone());
    }
    let archive = Workspace::new(&game, PathBuf::from(&args[2]).parent().unwrap()).resolve("levels.rpf")?;
    let store_begin = Instant::now();
    let _ = sixng_core::ttpf::global(&game);
    println!("initial_store_ms={:.1}", store_begin.elapsed().as_secs_f64() * 1000.);
    let mut original_binary = None;
    let mut direct_output = None;
    for png in [false, true, false] {
        let path = std::env::temp_dir().join(format!("openvi-map-probe-{}-{png}", std::process::id()));
        std::fs::create_dir(&path)?;
        let scratch = Scratch(path);
        let opts: ExportOptions = serde_json::from_value(
            serde_json::json!({"out":scratch.0,"png":png,"dds":false,"raw":false,"force":false,"skip_embedded_textures":false,"body_shape":[]}),
        )?;
        let begin = Instant::now();
        let item = export_entry(&archive, &entry, &opts)?;
        if let Some(error) = item.error {
            anyhow::bail!("{error}");
        }
        let file = item
            .files
            .iter()
            .find(|f| f.ends_with("model.glb"))
            .ok_or_else(|| anyhow::anyhow!("no model.glb"))?;
        let bytes = std::fs::read(scratch.0.join(file))?;
        let n = u32::from_le_bytes(bytes[12..16].try_into()?) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&bytes[20..20 + n])?;
        let binary = bytes[28 + n..].to_vec();
        println!(
            "model={name} png={png} export_ms={:.1} glb_bytes={} binary_equal={}",
            begin.elapsed().as_secs_f64() * 1000.,
            bytes.len(),
            original_binary.as_ref().is_none_or(|old| old == &binary)
        );
        if !png {
            original_binary = Some(binary);
        }
        let scope = scratch.0.join("uploads");
        openvi_formats::bake::reset(&scope);
        let baked = if png {
            openvi_formats::bake::model(&game, &scope, &scratch.0.join(file), false)?
        } else {
            openvi_formats::bake::direct_model(&game, &scope, &scratch.0.join(file), false)?
        };
        println!(
            "  export_and_bake_ms={:.1} gpu_output_available={}",
            begin.elapsed().as_secs_f64() * 1000.,
            baked.is_some()
        );
        if let Some(mesh) = baked {
            let mut keys = std::collections::BTreeSet::new();
            if mesh.len() >= 20 {
                let mut at = 20;
                let count = u32::from_le_bytes(mesh[16..20].try_into()?) as usize;
                for _ in 0..count {
                    let key = u64::from_le_bytes(mesh[at + 4..at + 12].try_into()?);
                    if key != 0 {
                        keys.insert(key);
                    }
                    let vertices = u32::from_le_bytes(mesh[at + 12..at + 16].try_into()?) as usize;
                    let indices = u32::from_le_bytes(mesh[at + 16..at + 20].try_into()?) as usize;
                    at += 20 + vertices * 28 + indices * 4;
                }
            }
            let textures: Vec<_> = keys
                .into_iter()
                .map(|key| openvi_formats::bake::texture(&scope, key).map(|bytes| (key, bytes)))
                .collect::<Result<_>>()?;
            if png {
                if let Some((native_mesh, native_textures)) = direct_output.as_ref() {
                    println!(
                        "  gpu_geometry_equal={} gpu_textures_equal={}",
                        native_mesh == &mesh,
                        native_textures == &textures
                    );
                    ensure!(
                        native_mesh == &mesh && native_textures == &textures,
                        "map-only output differs from full export"
                    );
                }
            } else {
                direct_output = Some((mesh, textures));
            }
        }
        openvi_formats::bake::release(&scope);
        if !png {
            for material in doc["materials"].as_array().into_iter().flatten() {
                let ex = &material["extras"];
                if !ex["texture_fallback"].is_null()
                    || !ex["classification"]["stand_in"].is_null()
                    || !ex["stitches"].is_null()
                {
                    println!(
                        "  fallback_diagnostic={} reason={} stand_in={} stitches={}",
                        material["name"],
                        ex["texture_fallback"],
                        ex["classification"]["stand_in"],
                        !ex["stitches"].is_null()
                    );
                }
            }
        }
        let classes: std::collections::BTreeSet<_> = doc["materials"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| {
                format!(
                    "{}:{}:{}",
                    m["extras"]["classification"]["class"], m["alphaMode"], m["extras"]["classification"]["stand_in"]
                )
            })
            .collect();
        println!("  classes={classes:?}");
        for mat in doc["materials"].as_array().into_iter().flatten().take(8) {
            let ex = &mat["extras"];
            let slots: Vec<_> = ex["textures"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|t| matches!(t["role_guess"].as_str(), Some("base_color" | "colour (sRGB)")))
                .map(|t| format!("{}:{}:{}x{}", t["hash64"], t["role_guess"], t["width"], t["height"]))
                .collect();
            println!(
                "  {} class={} family={} image={} slots={:?}",
                mat["name"],
                ex["classification"]["class"],
                ex["classification"]["family"],
                mat["pbrMetallicRoughness"]["baseColorTexture"],
                slots
            );
        }
    }
    Ok(())
}
