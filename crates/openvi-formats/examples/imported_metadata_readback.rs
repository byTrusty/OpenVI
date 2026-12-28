use std::{fs, path::PathBuf};
fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    anyhow::ensure!(
        args.len() == 4,
        "Expected replacement, game folder, work folder and output folder"
    );
    fs::create_dir_all(&args[3])?;
    for key in [
        "metadata:changes",
        "metadata:buffalo6",
        "metadata:gauntlet4",
        "metadata:schema",
    ] {
        let r = openvi_formats::imported_metadata::preview(&args[1], &args[2], &args[0], Some(key))?;
        let value: serde_json::Value = serde_json::from_str(&r.text)?;
        anyhow::ensure!(value["streamFilename"] == "lights_and_vehicleinfo.zmt");
        let name = key.trim_start_matches("metadata:");
        if ["buffalo6", "gauntlet4"].contains(&name) {
            anyhow::ensure!(value["currentRecords"]["vehicle"] == name);
            anyhow::ensure!(
                value["currentRecords"]["compiledBulbMap"]["pointCount"]
                    .as_u64()
                    .unwrap_or(0)
                    > 100
            );
        }
        if name == "changes" {
            anyhow::ensure!(value["vehicles"].as_array().is_some_and(|a| a.len() == 2));
        }
        fs::write(args[3].join(format!("{name}.json")), r.text)?;
        println!("{key}: decoded successfully");
    }
    Ok(())
}
