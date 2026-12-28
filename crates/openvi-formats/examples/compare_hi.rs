//! Read-only count comparison of the installed Buffalo HI with the original archive.
use anyhow::{Context, Result, ensure};
use sixng_core::{drawable, resource::Resource, scan};
use std::{fs, path::PathBuf};
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    ensure!(args.len() == 4, "Expected installed HI, game, work and output folders");
    let (source, game, work, out) = (&args[0], &args[1], &args[2], &args[3]);
    let before = fs::read(source)?;
    let imported = openvi_formats::mod_preview::resource(source)?;
    let name = drawable::describe(&imported).name.context("No model name")?;
    ensure!(name == "buffalo6_hi", "This comparison is Buffalo HI only");
    let index = scan::load_index(&scan::index_path(&work.join("index"), "levels.rpf"))?;
    let entry = index
        .entries
        .iter()
        .filter(|e| e.name.as_deref() == Some(name.as_str()))
        .max_by_key(|e| e.usize)
        .context("Original HI is not indexed")?;
    let mut original = Resource::load(&game.join("levels.rpf"), entry)?;
    original.sys.resize(original.sys.len().next_multiple_of(16), 0);
    original.gfx.resize(original.gfx.len().next_multiple_of(16), 0);
    let mut bytes = b"RSC8\x62\x1f\0\0".to_vec();
    bytes.extend(((original.sys.len() as u32) | 6).to_le_bytes());
    bytes.extend(((original.gfx.len() as u32) | 2).to_le_bytes());
    bytes.extend(&original.sys);
    bytes.extend(&original.gfx);
    fs::create_dir_all(out)?;
    let stock = out.join("original-buffalo6_hi.zft");
    fs::write(&stock, bytes)?;
    for (label, path) in [("original", &stock), ("imported", source)] {
        let resource = openvi_formats::mod_preview::resource(path)?;
        fs::write(
            out.join(format!("{label}-native.json")),
            serde_json::to_vec(&drawable::describe(&resource))?,
        )?;
        for choice in openvi_formats::mod_preview::choices(&resource)? {
            let (file, warnings) = openvi_formats::mod_preview::native_model(
                game,
                work,
                path,
                &choice,
                &out.join(format!("{label}-raw-{}", choice.lod)),
            )?;
            println!("{label} HI LOD {}: {} ({warnings:?})", choice.lod, file.display());
        }
    }
    ensure!(fs::read(source)? == before, "Installed HI changed during comparison");
    println!("Installed HI bytes unchanged.");
    Ok(())
}
