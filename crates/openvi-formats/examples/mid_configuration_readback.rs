use std::{fs, path::PathBuf};
fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    anyhow::ensure!(
        args.len() == 4,
        "Expected imported model, game, work and output folders"
    );
    let before = fs::read(&args[0])?;
    let choices = openvi_formats::vehicle_preview::choices(&args[1], &args[2], &args[0])?;
    fs::create_dir_all(&args[3])?;
    fs::write(args[3].join("choices.json"), serde_json::to_vec_pretty(&choices)?)?;
    let configs: Vec<_> = choices.iter().collect();
    anyhow::ensure!(!configs.is_empty(), "No configurations found");
    for (index, choice) in configs.iter().enumerate() {
        let file = openvi_formats::vehicle_preview::model(
            &args[1],
            &args[2],
            &args[0],
            choice,
            &args[3].join(index.to_string()),
        )?;
        println!("{} -> {}", choice.name, file.display());
    }
    anyhow::ensure!(fs::read(&args[0])? == before, "Preview changed the imported source");
    println!(
        "Source bytes unchanged; {} configured LOD previews exported.",
        configs.len()
    );
    Ok(())
}
