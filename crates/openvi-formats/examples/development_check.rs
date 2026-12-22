//! Local, read-only diagnostics of unencrypted metadata. Never copy its game-specific output into the repository.
use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result, bail};
use openvi_formats::model;
use sixng_core::ttpf::Ttpf;

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("map-mod-preview") if args.len() >= 6 => {
            use openvi_formats::{area, bake, world_mods};
            let game = Path::new(&args[2]);
            let work = Path::new(&args[3]);
            let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(&args[4])?)?;
            let paths = |key: &str| {
                manifest[key]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(std::path::PathBuf::from))
                    .collect::<Vec<_>>()
            };
            let keys = args[5..]
                .iter()
                .map(|s| s.parse::<u64>())
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let scope = work.join("diagnostic-map-scope");
            bake::reset(&scope);
            world_mods::configure(&scope, world_mods::Snapshot::default());
            let original = area::world_models(game, work, &scope, &keys, &vec![false; keys.len()])?;
            let update =
                world_mods::configure(&scope, world_mods::Snapshot::read(&paths("assets"), &paths("textures")));
            let imported = area::world_models(game, work, &scope, &keys, &vec![false; keys.len()])?;
            if let Some(folder) = std::env::var_os("OPENVI_MAP_AUDIT_OUT") {
                let folder = Path::new(&folder);
                std::fs::create_dir_all(folder)?;
                std::fs::write(folder.join("original.bin"), &original)?;
                std::fs::write(folder.join("imported.bin"), &imported)?;
            }
            anyhow::ensure!(original != imported, "Enabled imports did not change the map payload");
            let disabled = world_mods::configure(&scope, world_mods::Snapshot::default());
            let reverted = area::world_models(game, work, &scope, &keys, &vec![false; keys.len()])?;
            anyhow::ensure!(original == reverted, "Original map payload did not restore exactly");
            let enabled_again =
                world_mods::configure(&scope, world_mods::Snapshot::read(&paths("assets"), &paths("textures")));
            let again = area::world_models(game, work, &scope, &keys, &vec![false; keys.len()])?;
            anyhow::ensure!(
                again == imported,
                "Repeated Edit Mode activation changed the imported map payload"
            );
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({"enabled":update,"disabled":disabled,"originalBytes":original.len(),"importedBytes":imported.len(),"revertedExactly":true,"repeatEnabledExactly":true,"enabledAgain":enabled_again})
                )?
            );
            bake::release(&scope);
            world_mods::release(&scope);
        }
        Some("mod-owners") if args.len() >= 4 => {
            let r = openvi_formats::mod_preview::resource(Path::new(&args[2]))?;
            let wanted: BTreeSet<_> = args[3..]
                .iter()
                .map(|v| u64::from_str_radix(v, 16))
                .collect::<std::result::Result<_, _>>()?;
            let owners: std::collections::BTreeMap<_, _> = openvi_formats::mod_preview::texture_owners(&r)
                .into_iter()
                .filter(|(h, _)| wanted.contains(h))
                .map(|(h, names)| (format!("{h:016x}"), names))
                .collect();
            println!("{}", serde_json::to_string_pretty(&owners)?);
        }
        Some("dgtex-preview") if args.len() == 5 => {
            let bytes = std::fs::read(&args[3])?;
            anyhow::ensure!(
                bytes.len() >= 512 && bytes.get(..4) == Some(b"DGTX"),
                "Expected a native texture override"
            );
            let key = u64::from_le_bytes(bytes[16..24].try_into()?);
            let (_, texture) = sixng_core::ttpf::global(Path::new(&args[2]))
                .get(key)
                .context("Original texture descriptor unavailable")?;
            anyhow::ensure!(texture.slices() == 1, "Only 2D override previews supported");
            let (rgba, width, height) = sixng_core::ttpf::decode_rgba(texture, &bytes[512..], 0)?;
            image::save_buffer(Path::new(&args[4]), &rgba, width, height, image::ColorType::Rgba8)?;
            println!("Decoded override {key:016x}: {width}x{height}");
        }

        Some("stores") if args.len() == 4 => {
            let document: serde_json::Value = serde_json::from_slice(&std::fs::read(&args[3])?)?;
            let unresolved: BTreeSet<u64> = document["materials"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|material| {
                    material["textures"]
                        .as_object()
                        .into_iter()
                        .flatten()
                        .map(|(_, slot)| slot)
                })
                .filter(|slot| slot["status"] == "not in any ttpf store")
                .filter_map(|slot| u64::from_str_radix(slot["texture_hash"].as_str()?, 16).ok())
                .collect();
            let paths = model::texture_stores(Path::new(&args[2]));
            let mut found = BTreeSet::new();
            let mut errors = Vec::new();
            let mut opened = 0;
            for path in &paths {
                match Ttpf::open(path) {
                    Ok(store) => {
                        opened += 1;
                        for hash in &unresolved {
                            if store.get(*hash).is_some() {
                                found.insert(*hash);
                            }
                        }
                    }
                    Err(error) => errors.push(format!("{}: {error:#}", path.display())),
                }
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "storesDiscovered": paths.len(), "storesOpened": opened, "storeErrors": errors,
                    "uniqueUnresolvedReferences": unresolved.len(), "foundByFreshLookup": found.len(),
                    "stillUnresolved": unresolved.difference(&found).map(|hash| format!("{hash:016x}")).collect::<Vec<_>>()
                }))?
            );
        }
        Some("model-template") if args.len() == 6 => {
            let game = Path::new(&args[2]);
            let index_dir = Path::new(&args[3]);
            let found = model::find_model(index_dir, &args[4])?.context("Original model not found")?;
            let directory = Path::new(&args[5]);
            std::fs::create_dir_all(directory)?;
            let target = openvi_formats::model_import::prepare(
                &game.join("levels.rpf"),
                index_dir,
                "levels.rpf",
                found.offset,
                &args[4],
                directory,
                found.member.as_deref(),
            )?;
            println!("{}", serde_json::to_string(&target)?);
        }
        Some("mod-native-preview") if args.len() == 6 => {
            let game = Path::new(&args[2]);
            let work = Path::new(&args[3]);
            let input = Path::new(&args[4]);
            let out = Path::new(&args[5]);
            let resource = openvi_formats::mod_preview::resource(input)?;
            let choices = openvi_formats::mod_preview::choices(&resource)?;
            for (i, choice) in choices.iter().enumerate() {
                let (file, warnings) =
                    openvi_formats::mod_preview::native_model(game, work, input, choice, &out.join(i.to_string()))?;
                println!("{}: {} {:?}", choice.name, file.display(), warnings);
            }
        }
        Some("mod-texture-preview") if args.len() == 4 => {
            let texture = openvi_formats::mod_preview::texture(Path::new(&args[2]), Path::new(&args[3]))?;
            println!(
                "{:016x} {}x{} {}",
                texture.hash,
                texture.width,
                texture.height,
                texture.image.display()
            );
        }
        Some("model-validate") if args.len() == 4 => {
            let (vertices, triangles) =
                openvi_formats::model_import::validate(Path::new(&args[2]), Path::new(&args[3]))?;
            println!("Verified {vertices} vertices and {triangles} triangles");
        }
        Some("named-model") if args.len() == 5 => {
            let game = Path::new(&args[2]);
            let work = Path::new(&args[3]);
            let found = model::find_model(&work.join("index"), &args[4])?.context("Model name not found")?;
            let glb = model::model_member_glb(game, work, "levels.rpf", found.offset, found.member.as_deref())?;
            println!(
                "{}",
                serde_json::to_string(
                    &serde_json::json!({"model": found, "glb": glb, "materials": model::material_report(&glb)?})
                )?
            );
        }
        Some("vehicle") if args.len() == 5 => {
            let output = model::vehicle_model_glb(Path::new(&args[2]), Path::new(&args[3]), &args[4])?;
            println!("{}", output.display());
        }
        Some("textures") if args.len() == 7 => {
            let format = if args[6] == "dds" {
                openvi_formats::export::Format::Dds
            } else {
                openvi_formats::export::Format::Png
            };
            let report = openvi_formats::material_export::save(
                Path::new(&args[2]),
                Path::new(&args[3]),
                Path::new(&args[4]),
                Path::new(&args[5]),
                format,
            )?;
            println!(
                "written={}, unavailable={}, manifest={}",
                report.written,
                report.failed.len(),
                report.manifest.display()
            );
        }
        Some("full-package") if args.len() == 6 => {
            let report = openvi_formats::material_export::save_package(
                Path::new(&args[2]),
                Path::new(&args[3]),
                Path::new(&args[4]),
                Path::new(&args[5]),
            )?;
            println!("{}", serde_json::to_string(&report)?);
        }
        Some("package") if args.len() == 5 => {
            let output = openvi_formats::model_package::copy_model(
                Path::new(&args[2]),
                Path::new(&args[3]),
                Path::new(&args[4]),
            )?;
            println!("{}", output.display());
        }
        _ => bail!(
            "usage: development_check stores <game> <materials.json> | vehicle <game> <isolated-work> <name-or-hash> | package <glb> <allowed-cache-root> <destination>"
        ),
    }
    std::io::Write::flush(&mut std::io::stdout()).context("writing diagnostic output")?;
    Ok(())
}
