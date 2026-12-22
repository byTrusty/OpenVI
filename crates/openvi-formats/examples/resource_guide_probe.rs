use openvi_formats::resource_guide;
use std::path::Path;
fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    anyhow::ensure!(
        args.len() == 3 || args.len() == 5,
        "Usage: resource_guide_probe <archive> <work> [offset-hex output-json]"
    );
    let archive = Path::new(&args[1]);
    let work = Path::new(&args[2]);
    let id = archive.file_name().unwrap().to_str().unwrap();
    let timer = std::time::Instant::now();
    let guide = resource_guide::archive_guide(archive, id, work)?;
    println!("{} labels in {:?}", guide.labels.len(), timer.elapsed());
    for l in &guide.labels {
        if l.folders.iter().any(|s| s == "buffalo6")
            || ["handling.data", "vehicles.data", "common-vehicle.data"].contains(&l.name.as_str())
        {
            println!("{:x}: {} > {}", l.offset, l.folders.join(" > "), l.name);
        }
    }
    if let Some(off) = args.get(3) {
        let offset = u64::from_str_radix(off, 16)?;
        let page = resource_guide::records(archive, id, work, offset, None, "buffalo", 0)?;
        let page = serde_json::to_value(&page)?;
        println!("{}", serde_json::to_string_pretty(&page["records"])?);
        if let Some(row) = page["records"]
            .as_array()
            .and_then(|a| a.iter().find(|r| r["title"] == "buffalo6").or_else(|| a.first()))
        {
            let kind = u32::from_str_radix(page["kind"].as_str().unwrap(), 16)?;
            let record = resource_guide::record_with_names(
                archive,
                id,
                work,
                offset,
                kind,
                row["index"].as_u64().unwrap() as usize,
                true,
                true,
            )?;
            println!(
                "Named fields: {}, unknown fields: {}, suggested: {}",
                record.named_fields, record.unresolved_fields, record.suggested_fields
            );
            let target = Path::new(&args[4]);
            std::fs::write(target, record.text)?;
            println!("Readable native record saved to {}", target.display());
        }
    }
    Ok(())
}
