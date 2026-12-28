use anyhow::{Context, Result, ensure};
use serde_json::json;
use sixng_core::{drawable, resource::Resource, scan};
use std::{fs, path::PathBuf};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    ensure!(
        args.len() == 4,
        "Expected imported source, game, work and output folders"
    );
    let (source, game, work, out) = (&args[0], &args[1], &args[2], &args[3]);
    fs::create_dir_all(out)?;
    let index = scan::load_index(&scan::index_path(&work.join("index"), "levels.rpf"))?;
    let entry = index
        .entries
        .iter()
        .filter(|e| e.name.as_deref() == Some("buffalo6_mid"))
        .max_by_key(|e| e.usize)
        .context("No original Buffalo MID")?;
    let mut original = Resource::load(&game.join("levels.rpf"), entry)?;
    original.sys.resize(original.sys.len().next_multiple_of(16), 0);
    original.gfx.resize(original.gfx.len().next_multiple_of(16), 0);
    let mut bytes = b"RSC8\x62\x1f\0\0".to_vec();
    bytes.extend(((original.sys.len() as u32) | 6).to_le_bytes());
    bytes.extend(((original.gfx.len() as u32) | 2).to_le_bytes());
    bytes.extend(&original.sys);
    bytes.extend(&original.gfx);
    let stock = out.join("original-buffalo6_mid.zft");
    fs::write(&stock, bytes)?;
    for (label, path) in [("original", &stock), ("imported", source)] {
        let resource = openvi_formats::mod_preview::resource(path)?;
        let info = drawable::describe(&resource);
        fs::write(out.join(format!("{label}-native.json")), serde_json::to_vec(&info)?)?;
        for choice in openvi_formats::mod_preview::choices(&resource)? {
            let folder = out.join(format!("{label}-raw-{}", choice.lod));
            let (file, warnings) = openvi_formats::mod_preview::native_model(game, work, path, &choice, &folder)?;
            println!("{label} LOD {} raw: {} ({warnings:?})", choice.lod, file.display());
        }
        let choice = openvi_formats::vehicle_preview::choices(game, work, path)?
            .into_iter()
            .find(|c| c.lod == 1 && c.key.split(':').nth(2) == Some("0"))
            .context("Missing config 1 at MID LOD 1")?;
        let file = openvi_formats::vehicle_preview::model(
            game,
            work,
            path,
            &choice,
            &out.join(format!("{label}-configured-1")),
        )?;
        println!("{label} configured LOD 1: {}", file.display());
    }
    fs::write(
        out.join("comparison.json"),
        serde_json::to_vec_pretty(
            &json!({"originalArchiveOffset":entry.off,"originalSys":original.sys.len(),"originalGfx":original.gfx.len(),"source":source}),
        )?,
    )?;
    Ok(())
}
