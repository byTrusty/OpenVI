//! Read-only round-trip check for an indexed grouped member. Removes all generated files on exit.
use anyhow::{Context, Result, ensure};
use sixng_core::{
    export::{ExportOptions, Workspace, export_entry},
    scan,
};
use std::{path::PathBuf, process::Command};
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    ensure!(
        matches!(args.len(), 6 | 7),
        "usage: grouped_import_probe <game> <index-dir> <member> <python-or-tool> <converter-script-or-dash> [shift|group]"
    );
    let game = PathBuf::from(&args[1]);
    let index_dir = PathBuf::from(&args[2]);
    let name = &args[3];
    let index = scan::load_index(&scan::index_path(&index_dir, "levels.rpf"))?;
    let mut entry = index
        .entries
        .iter()
        .find(|entry| entry.members.contains(name))
        .cloned()
        .context("Grouped member not found")?;
    let group = entry.name.clone();
    let archive = Workspace::new(&game, index_dir.parent().unwrap()).resolve("levels.rpf")?;
    let path = std::env::temp_dir().join(format!("openvi-group-probe-{}", std::process::id()));
    std::fs::create_dir(&path)?;
    let scratch = Scratch(path);
    let install = openvi_formats::model_import::prepare(
        &archive.path,
        &index_dir,
        "levels.rpf",
        entry.off,
        name,
        &scratch.0,
        Some(name),
    )?;
    entry.id = format!("{}#{name}", entry.id);
    entry.name = Some(name.clone());
    let opts: ExportOptions = serde_json::from_value(
        serde_json::json!({"out":scratch.0,"png":false,"dds":false,"raw":false,"force":false,"skip_embedded_textures":false,"body_shape":[]}),
    )?;
    let item = export_entry(&archive, &entry, &opts)?;
    ensure!(item.error.is_none(), "Export failed: {:?}", item.error);
    let glb = scratch.0.join(
        item.files
            .iter()
            .find(|f| f.ends_with("model.glb"))
            .context("No member GLB")?,
    );
    if args.get(6).is_some_and(|arg| arg == "shift") {
        let mut bytes = std::fs::read(&glb)?;
        let length = u32::from_le_bytes(bytes[12..16].try_into()?) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&bytes[20..20 + length])?;
        let accessor = &doc["accessors"][doc["meshes"][0]["primitives"][0]["attributes"]["POSITION"]
            .as_u64()
            .context("No position accessor")? as usize];
        let view = &doc["bufferViews"][accessor["bufferView"].as_u64().context("No position view")? as usize];
        ensure!(accessor["componentType"] == 5126, "Expected float positions");
        let start = 28
            + length
            + view["byteOffset"].as_u64().unwrap_or(0) as usize
            + accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = view["byteStride"].as_u64().unwrap_or(12) as usize;
        for i in 0..accessor["count"].as_u64().context("No position count")? as usize {
            let at = start + i * stride;
            let x = f32::from_le_bytes(bytes[at..at + 4].try_into()?);
            bytes[at..at + 4].copy_from_slice(&(x + 0.005).to_le_bytes());
        }
        std::fs::write(&glb, bytes)?;
    }
    let output = scratch.0.join(format!("replacement.{}", install.extension));
    let mut command = Command::new(&args[4]);
    if args[5] != "-" {
        command.args(["-c", "import sys,pathlib,runpy;sys.path.insert(0,str(pathlib.Path(sys.argv[1]).parent));script=sys.argv.pop(1);runpy.run_path(script,run_name='__main__')"]).arg(&args[5]);
    }
    let result = command
        .args(["--model", "--input"])
        .arg(&glb)
        .arg("--template")
        .arg(scratch.0.join("template.rsc8"))
        .arg("--metadata")
        .arg(scratch.0.join("template.json"))
        .arg("--output")
        .arg(&output)
        .output()
        .context("Starting model converter")?;
    ensure!(
        result.status.success(),
        "Converter failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let (vertices, triangles) = openvi_formats::model_import::validate(&scratch.0, &output)?;
    println!(
        "member={name} container={group:?} install_name={}.{} vertices={vertices} triangles={triangles} verified=true",
        install.name, install.extension
    );
    println!("{}", String::from_utf8_lossy(&result.stdout));
    let mut damaged = std::fs::read(&output)?;
    damaged[16 + 20] ^= 1; // An unrelated native system word must be rejected.
    std::fs::write(&output, &damaged)?;
    ensure!(
        openvi_formats::model_import::validate(&scratch.0, &output).is_err(),
        "Unrelated native mutation accepted"
    );
    println!("unrelated_byte_rejected=true");
    if args.get(6).is_some_and(|arg| arg == "group") {
        let original = index
            .entries
            .iter()
            .find(|e| e.off == entry.off)
            .context("Missing group")?;
        let opts: ExportOptions = serde_json::from_value(
            serde_json::json!({"out":scratch.0,"png":true,"dds":false,"raw":false,"force":true,"skip_embedded_textures":false,"body_shape":[]}),
        )?;
        let mut previews = Vec::new();
        let mut material_count = 0;
        for member in &original.members {
            let mut selected = original.clone();
            selected.id = format!("{}#{member}", original.id);
            selected.name = Some(member.clone());
            let result = export_entry(&archive, &selected, &opts)?;
            ensure!(result.error.is_none(), "Member export failed: {:?}", result.error);
            let path = scratch.0.join(
                result
                    .files
                    .iter()
                    .find(|f| f.ends_with("model.glb"))
                    .context("No member GLB")?,
            );
            material_count += openvi_formats::model::material_report(&path)?.len();
            previews.push((member.clone(), path));
        }
        let combined = openvi_formats::model_group::combine(&previews, &scratch.0, &scratch.0.join("combined"))?;
        let report = openvi_formats::model::material_report(&combined)?;
        ensure!(
            report.len() == material_count && report.iter().enumerate().all(|(i, m)| m.index == i),
            "Combined material ownership differs"
        );
        println!(
            "combined_members={} combined_materials={} material_ownership_verified=true",
            previews.len(),
            report.len()
        );
    }

    Ok(())
}
