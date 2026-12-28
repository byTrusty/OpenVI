//! Reversible loose mods through VISE. No archive writer or game-file mutation.
pub(crate) mod packs;
#[path = "mods/runtime_compat.rs"]
mod runtime_compat;

use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

#[derive(Default)]
pub struct Mods(pub Mutex<bool>);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pack: Option<packs::Membership>,
    id: String,
    name: String,
    relative: PathBuf,
    kind: String,
    detail: String,
    enabled: bool,
    size: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct Catalog {
    version: u32,
    entries: Vec<ModEntry>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    runner: PathBuf,
    mods: PathBuf,
    scripts: PathBuf,
    stream: PathBuf,
    textures: PathBuf,
    log: PathBuf,
    log_exists: bool,
    ready: bool,
    can_auto_setup: bool,
    conflicts: Vec<String>,
    pending: Vec<String>,
    entries: Vec<ModEntry>,
}

fn safe_name(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && openvi_formats::export::file_name(value) == value
        && !value.ends_with(['.', ' '])
}

/// Refuse links and junctions, including in ancestors of a not-yet-created folder.
fn plain_path(path: &Path) -> Result<()> {
    ensure!(path.is_absolute(), "Choose an absolute local path");
    for component in path.components() {
        ensure!(
            matches!(component, Component::Prefix(_) | Component::RootDir)
                || matches!(component, Component::Normal(s) if s.to_str().is_some_and(safe_name)),
            "Unsafe path: {}",
            path.display()
        );
    }
    for part in path.ancestors() {
        match fs::symlink_metadata(part) {
            Ok(meta) => {
                #[cfg(windows)]
                let linked = {
                    use std::os::windows::fs::MetadataExt;
                    meta.file_attributes() & 0x400 != 0
                };
                #[cfg(not(windows))]
                let linked = meta.is_symlink();
                ensure!(!linked, "Linked paths cannot be managed: {}", part.display());
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn child(root: &Path, relative: &Path) -> Result<PathBuf> {
    ensure!(
        relative
            .components()
            .all(|c| matches!(c, Component::Normal(n) if n.to_str().is_some_and(safe_name)))
            && !relative.as_os_str().is_empty(),
        "Expected a relative mods path"
    );
    let path = root.join(relative);
    plain_path(&path)?;
    Ok(path)
}

fn read_small(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "{} is too large", path.display());
    Ok(bytes)
}

fn ini_path(root: &Path, file: &str, key: &str, fallback: &str) -> Result<PathBuf> {
    let path = root.join(file);
    let bytes = if path.exists() {
        read_small(&path, 256 << 10)?
    } else {
        Vec::new()
    };
    let text = std::str::from_utf8(&bytes).context("Loader configuration must be UTF-8")?;
    let mut value = fallback;
    for raw in text.trim_start_matches('\u{feff}').lines() {
        let line = raw.split([';', '#']).next().unwrap_or_default().trim();
        if let Some((k, v)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case(key)
        {
            value = v.trim();
        }
    }
    child(root, Path::new(&value.replace('\\', "/")))
}

struct Layout {
    root: PathBuf,
    mods: PathBuf,
    scripts: PathBuf,
    stream: PathBuf,
    textures: PathBuf,
    plugins: PathBuf,
}

fn layout(game: &Path, runner: &Path) -> Result<Layout> {
    plain_path(runner)?;
    ensure!(runner.is_file(), "Select your Vodka runtime executable");
    ensure!(
        runner
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("vodka.exe") || n.eq_ignore_ascii_case("larp.exe")),
        "Select vodka.exe or larp.exe, not the launcher"
    );
    let root = dunce::canonicalize(runner.parent().context("Runner has no folder")?)?;
    plain_path(game)?;
    let game = dunce::canonicalize(game).context("Open an existing game folder first")?;
    ensure!(
        root != game,
        "Use a runner folder separate from the original game folder"
    );
    let plugins = ini_path(&root, "vise.ini", "plugins_dir", "plugins")?;
    let scripts = ini_path(&root, "vise.ini", "scripts_dir", "scripts")?;
    let vfs_ini = if plugins.join("vise-vfs.ini").exists() {
        plugins.join("vise-vfs.ini")
    } else {
        root.join("vise-vfs.ini")
    };
    let vfs_relative = vfs_ini.strip_prefix(&root)?.to_string_lossy();
    let mods = ini_path(&root, &vfs_relative, "mods_dir", "mods")?;
    let stream = ini_path(&root, &vfs_relative, "stream_dir", "mods/stream")?;
    let textures = root.join("mods/textures"); // vise-textures 0.9.1 uses this fixed location.
    for path in [&plugins, &scripts, &mods, &stream, &textures] {
        ensure!(
            !path.starts_with(&game),
            "Mod folders must stay outside the original game folder"
        );
        ensure!(
            !path.starts_with(root.join("profiles")),
            "Mod folders cannot use the loader profiles folder"
        );
    }
    Ok(Layout {
        root,
        mods,
        scripts,
        stream,
        textures,
        plugins,
    })
}

fn catalog_path(l: &Layout) -> PathBuf {
    l.root.join("mods/.openvi/catalog.json")
}

fn workspace_lock(l: &Layout) -> Result<fs::File> {
    let path = l.root.join("mods/.openvi/write.lock");
    plain_path(&path)?;
    fs::create_dir_all(path.parent().unwrap())?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.try_lock()
        .context("Another OpenVI instance is changing these mods")?;
    Ok(file)
}

fn catalog(l: &Layout) -> Result<Catalog> {
    let path = catalog_path(l);
    plain_path(&path)?;
    if !path.exists() {
        return Ok(Catalog {
            version: 1,
            entries: Vec::new(),
        });
    }
    let result: Catalog = serde_json::from_slice(&read_small(&path, 4 << 20)?)?;
    ensure!(result.version == 1, "Unsupported OpenVI mods catalog version");
    for entry in &result.entries {
        managed(l, entry)?;
    }
    Ok(result)
}

fn save_catalog(l: &Layout, catalog: &Catalog) -> Result<()> {
    let path = catalog_path(l);
    fs::create_dir_all(path.parent().unwrap())?;
    let temp = path.with_extension("json.new");
    plain_path(&temp)?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(&temp)?;
    file.write_all(&serde_json::to_vec_pretty(catalog)?)?;
    file.sync_all()?;
    drop(file);
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(temp);
        return Err(error.into());
    }
    Ok(())
}

fn managed(l: &Layout, entry: &ModEntry) -> Result<PathBuf> {
    let path = child(&l.root, &entry.relative)?;
    let allowed = match entry.kind.as_str() {
        "texture" => {
            path.parent() == Some(l.textures.join("openvi").as_path()) && path.extension().is_some_and(|e| e == "dgtex")
        }
        "asset" => path.parent() == Some(l.stream.join("openvi").as_path()) && native_extension(&path),
        "script" => {
            path.parent() == Some(l.scripts.as_path())
                && path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("openvi_"))
                && path.extension().is_some_and(|e| e == "luau")
        }
        _ => false,
    };
    ensure!(allowed, "Catalog points outside OpenVI-managed mod files");
    let result = if entry.enabled {
        path
    } else {
        path.with_file_name(format!(
            "{}.openvi-disabled",
            path.file_name().unwrap().to_string_lossy()
        ))
    };
    plain_path(&result)?;
    Ok(result)
}

const FILES: &[&str] = &[
    "xinput1_4.dll",
    "vise_core.dll",
    "profiles/1.0.2.1.json",
    "profiles/natives.1.0.2.1.json",
    "plugins/vise-vfs.asi",
    "plugins/vise-textures.asi",
    "licenses/VISE.txt",
    "licenses/Luau.txt",
];

fn runtime_files(bundle: &Path, l: &Layout) -> Result<Vec<(PathBuf, PathBuf)>> {
    FILES
        .iter()
        .map(|name| {
            let source = bundle.join("vise").join(name);
            let dest = if let Some(name) = name.strip_prefix("plugins/") {
                child(&l.plugins, Path::new(name))?
            } else {
                child(&l.root, Path::new(name))?
            };
            Ok((source, dest))
        })
        .collect()
}

const CONFIG_MARKER: &str = "; OpenVI managed texture paths\r\n";

fn texture_config(game: &Path, l: &Layout) -> Result<Vec<u8>> {
    let game = dunce::canonicalize(game)?;
    ensure!(
        game.join("data/ttdb").is_dir(),
        "The selected game folder has no data/ttdb texture directory"
    );
    let runner = l.root.to_str().context("Runner path must be Unicode")?;
    let game = game.to_str().context("Game path must be Unicode")?;
    ensure!(
        !runner.contains(['\r', '\n', ';', '#', '"']) && !game.contains(['\r', '\n', ';', '#', '"']),
        "Game and runner paths contain unsupported configuration characters"
    );
    let text = format!("{CONFIG_MARKER}[textures]\r\nrunner_dir={runner}\r\ngame_dir={game}\r\n");
    Ok(std::iter::once(0xfeff_u16)
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect())
}

fn owned_config(bytes: &[u8]) -> bool {
    let marker: Vec<_> = std::iter::once(0xfeff_u16)
        .chain(CONFIG_MARKER.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    bytes.starts_with(&marker)
}

fn compatible_vfs(bundle: &Path, l: &Layout, dest: &Path) -> Result<bool> {
    Ok(dest == l.plugins.join("vise-vfs.asi")
        && runtime_compat::classify(bundle, &read_small(dest, 8 << 20)?)? == runtime_compat::Decision::Compatible)
}

fn known_runtime_upgrade(bundle: &Path, l: &Layout, dest: &Path) -> Result<bool> {
    if dest == l.plugins.join("vise-vfs.asi") {
        Ok(runtime_compat::classify(bundle, &read_small(dest, 8 << 20)?)? == runtime_compat::Decision::Upgrade)
    } else {
        known_texture_upgrade(bundle, l, dest)
    }
}

fn known_texture_upgrade(bundle: &Path, l: &Layout, dest: &Path) -> Result<bool> {
    let original = bundle.join("vise-pristine-textures.asi");
    Ok(dest == l.plugins.join("vise-textures.asi")
        && original.is_file()
        && read_small(dest, 8 << 20)? == read_small(&original, 8 << 20)?)
}

fn replace_file(dest: &Path, bytes: &[u8]) -> Result<()> {
    plain_path(dest)?;
    fs::create_dir_all(dest.parent().context("No destination folder")?)?;
    let temp = dest.with_extension(format!("openvi-{}.new", stamp()));
    plain_path(&temp)?;
    let result: Result<()> = (|| {
        let mut out = OpenOptions::new().write(true).create_new(true).open(&temp)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        drop(out);
        fs::rename(&temp, dest)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn inspect(game: &Path, runner: &Path, bundle: &Path) -> Result<Environment> {
    let l = layout(game, runner)?;
    let mut conflicts = Vec::new();
    let mut pending = Vec::new();
    let mut automatic_upgrades = 0;
    if let Err(error) = runtime_compat::policy(bundle) {
        pending.push(format!(
            "Bundled streaming dependency policy unavailable: {error}. Rebuild the mod tools before importing models."
        ));
    }
    for (source, dest) in runtime_files(bundle, &l)? {
        if !source.is_file() {
            pending.push(format!("{}: bundled runtime file unavailable (possibly quarantined). Imports are locked; revert controls remain available.", source.display()));
        } else if !dest.exists() {
            pending.push(dest.display().to_string());
        } else if match (read_small(&source, 8 << 20), read_small(&dest, 8 << 20)) {
            (Ok(a), Ok(b)) => a != b,
            (Err(error), _) | (_, Err(error)) => {
                pending.push(format!("Runtime verification unavailable for {}: {error}. Imports are locked; revert controls remain available.", dest.display()));
                continue;
            }
        } {
            if compatible_vfs(bundle, &l, &dest).unwrap_or(false) {
                continue;
            }
            if known_runtime_upgrade(bundle, &l, &dest).unwrap_or(false) {
                automatic_upgrades += 1;
                pending.push(format!(
                    "{}: update known VISE runtime plugin automatically on import (original retained)",
                    dest.display()
                ));
                continue;
            }
            conflicts.push(format!(
                "{} belongs to another loader/version; it will not be overwritten",
                dest.display()
            ));
        }
    }
    for path in [
        l.plugins.join("texswap.asi"),
        l.root.join("mods/texswap.asi"),
        l.root.join("texswap.asi"),
    ] {
        if path.exists() {
            conflicts.push(format!("{} conflicts with vise-textures", path.display()));
        }
    }
    for path in [l.root.join("vise-vfs.ini"), l.plugins.join("vise-vfs.ini")] {
        if path.is_file() {
            let text = String::from_utf8(read_small(&path, 256 << 10)?)?;
            for raw in text.lines() {
                let line = raw.split([';', '#']).next().unwrap_or_default();
                if let Some((key, value)) = line.split_once('=')
                    && matches!(
                        key.trim().to_ascii_lowercase().as_str(),
                        "enabled" | "enable_stream_overrides"
                    )
                    && matches!(value.trim().to_ascii_lowercase().as_str(), "false" | "0")
                {
                    conflicts.push(format!(
                        "{} disables {}. Existing configuration is retained.",
                        path.display(),
                        key.trim()
                    ));
                }
            }
        }
    }
    let config = child(&l.plugins, Path::new("openvi-textures.ini"))?;
    let expected = texture_config(game, &l)?;
    if !config.exists() {
        pending.push(format!("{}: connect selected game folder", config.display()));
    } else {
        let bytes = read_small(&config, 256 << 10)?;
        if !owned_config(&bytes) {
            conflicts.push(format!(
                "{} is not OpenVI-managed; it will not be overwritten",
                config.display()
            ));
        } else if bytes != expected {
            pending.push(format!("{}: update selected game folder", config.display()));
        }
    }
    let entries = catalog(&l)?.entries;
    let log = child(&l.root, Path::new("vise.log"))?;
    let log_exists = log.is_file();
    Ok(Environment {
        runner: runner.to_owned(),
        mods: l.mods,
        scripts: l.scripts,
        stream: l.stream,
        textures: l.textures,
        log,
        log_exists,
        ready: pending.is_empty() && conflicts.is_empty(),
        can_auto_setup: !pending.is_empty() && pending.len() == automatic_upgrades && conflicts.is_empty(),
        conflicts,
        pending,
        entries,
    })
}

fn copy_new(source: &Path, dest: &Path) -> Result<()> {
    plain_path(dest)?;
    fs::create_dir_all(dest.parent().context("No destination folder")?)?;
    let mut src = fs::File::open(source)?;
    let mut out = OpenOptions::new().write(true).create_new(true).open(dest)?;
    if let Err(error) = std::io::copy(&mut src, &mut out).and_then(|_| out.sync_all()) {
        drop(out);
        let _ = fs::remove_file(dest);
        return Err(error.into());
    }
    Ok(())
}

fn setup(game: &Path, runner: &Path, bundle: &Path) -> Result<Environment> {
    let info = inspect(game, runner, bundle)?;
    ensure!(info.conflicts.is_empty(), "{}", info.conflicts.join("\n"));
    let l = layout(game, runner)?;
    let _lock = workspace_lock(&l)?;
    let current = inspect(game, runner, bundle)?;
    ensure!(current.conflicts.is_empty(), "{}", current.conflicts.join("\n"));
    let mut created = Vec::new();
    let mut replaced = Vec::new();
    let result: Result<()> = (|| {
        for (source, dest) in runtime_files(bundle, &l)? {
            if !dest.exists() {
                copy_new(&source, &dest)?;
                created.push(dest);
            } else if read_small(&source, 8 << 20)? != read_small(&dest, 8 << 20)? {
                if compatible_vfs(bundle, &l, &dest)? {
                    continue;
                }
                ensure!(known_runtime_upgrade(bundle, &l, &dest)?, "Loader changed during setup");
                let bytes = read_small(&dest, 8 << 20)?;
                let backup_name = if dest == l.plugins.join("vise-vfs.asi") {
                    format!(
                        ".openvi-backup/vise-vfs.asi-{}.openvi-original",
                        &runtime_compat::fingerprint(&bytes)[..16]
                    )
                } else {
                    ".openvi-backup/vise-textures.asi.openvi-original".to_owned()
                };
                let backup = child(&l.plugins, Path::new(&backup_name))?;
                if backup.exists() {
                    ensure!(
                        read_small(&backup, 8 << 20)? == bytes,
                        "Original runtime plugin backup differs; retained unchanged"
                    );
                } else {
                    copy_new(&dest, &backup)?;
                    created.push(backup);
                }
                replace_file(&dest, &read_small(&source, 8 << 20)?)?;
                replaced.push((dest, bytes));
            }
        }
        let config = child(&l.plugins, Path::new("openvi-textures.ini"))?;
        let expected = texture_config(game, &l)?;
        if config.exists() {
            let bytes = read_small(&config, 256 << 10)?;
            ensure!(owned_config(&bytes), "Texture path configuration changed during setup");
            if bytes != expected {
                replace_file(&config, &expected)?;
                replaced.push((config, bytes));
            }
        } else {
            replace_file(&config, &expected)?;
            created.push(config);
        }
        for path in [&l.mods, &l.stream, &l.textures, &l.scripts] {
            plain_path(path)?;
            fs::create_dir_all(path)?;
        }
        Ok(())
    })();
    if result.is_err() {
        for (path, bytes) in replaced.into_iter().rev() {
            if let Err(error) = replace_file(&path, &bytes) {
                return Err(error.context(format!(
                    "Setup rollback failed for {}; retained backup is available",
                    path.display()
                )));
            }
        }
        for path in created.into_iter().rev() {
            let _ = fs::remove_file(path);
        }
    }
    result?;
    inspect(game, runner, bundle)
}

fn native_extension(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().to_str(),
            Some("zdr" | "zft" | "ztd" | "zdd" | "zbn" | "zmap" | "ztyp" | "zmt")
        )
    })
}

fn validate_asset(source: &Path) -> Result<()> {
    let mut head = [0; 16];
    fs::File::open(source)?.read_exact(&mut head)?;
    ensure!(
        &head[..4] == b"RSC8",
        "Native streaming imports require an RSC8 resource, not a GLB/OBJ or renamed export"
    );
    // Only the loose, uncompressed resource layout written by VISE is validated.
    let word = |at| u32::from_le_bytes(head[at..at + 4].try_into().unwrap());
    let (version, sys, gfx) = (word(4), word(8), word(12));
    ensure!(
        version & 0xff00 == 0x1f00 && version & 0xff == ((sys & 15) << 4 | (gfx & 15)),
        "Unsupported RSC8 header version"
    );
    let filename = source.file_name().context("No native filename")?.to_string_lossy();
    let filename = filename.strip_suffix(".openvi-disabled").unwrap_or(&filename);
    if Path::new(filename)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zdr"))
    {
        ensure!(
            version & 0xff == 0xb1,
            "Drawable resource version must be 0xB1 for the supported GTA VI build; this replacement was not enabled"
        );
    }
    if Path::new(filename)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zft"))
    {
        ensure!(
            version & 0xff == 0x62,
            "Vehicle fragment resource version must be 0x62 for the supported GTA VI build; this replacement was not enabled"
        );
    }
    let expected = 16 + u64::from(sys & 0x7fff_fff0) + u64::from(gfx & 0xffff_fff0);
    ensure!(
        expected > 16 && fs::metadata(source)?.len() == expected,
        "RSC8 section sizes do not match this loose file; compressed/packed exports are not accepted"
    );
    Ok(())
}

fn stamp() -> String {
    format!(
        "{:x}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}

fn files_under(root: &Path) -> Result<Vec<PathBuf>> {
    let mut pending = vec![root.to_owned()];
    let mut files = Vec::new();
    let mut visited = 0;
    while let Some(folder) = pending.pop() {
        plain_path(&folder)?;
        if !folder.exists() {
            continue;
        }
        for item in fs::read_dir(folder)? {
            let item = item?;
            visited += 1;
            ensure!(visited <= 65536, "Mods folder scan exceeds 65536 entries");
            plain_path(&item.path())?;
            if item.file_type()?.is_dir() {
                pending.push(item.path());
            } else if item.file_type()?.is_file() {
                files.push(item.path());
            }
        }
    }
    Ok(files)
}

fn import_file(game: &Path, runner: &Path, source: &Path, bundle: &Path) -> Result<Environment> {
    import_file_named(game, runner, source, None, bundle)
}

fn import_file_named(
    game: &Path,
    runner: &Path,
    source: &Path,
    target: Option<&str>,
    bundle: &Path,
) -> Result<Environment> {
    let info = prepare_import_runtime(game, runner, bundle)?;
    ensure!(info.ready, "Set up the mod runtime and resolve loader conflicts first");
    let l = layout(game, runner)?;
    let _lock = workspace_lock(&l)?;
    plain_path(source)?;
    ensure!(source.is_file(), "Choose a file");
    let size = fs::metadata(source)?.len();
    ensure!(size <= 256 << 20, "Import limit is 256 MiB per file");
    let name = source
        .file_name()
        .context("No filename")?
        .to_str()
        .context("Filename must be Unicode")?;
    ensure!(safe_name(name), "Unsafe filename");
    let replacement;
    let name = if let Some(target) = target {
        ensure!(
            native_extension(source),
            "GLB/glTF-to-native game conversion is not implemented in this build. Your model and original game files are unchanged."
        );
        ensure!(
            safe_name(target) && target.is_ascii() && !target.contains('.'),
            "The viewed asset has no usable native replacement name"
        );
        replacement = format!("{}.{}", target, source.extension().unwrap().to_string_lossy());
        replacement.as_str()
    } else {
        name
    };
    let (kind, dest, detail) = if native_extension(source) {
        validate_asset(source)?;
        for path in files_under(&l.stream)? {
            ensure!(
                !path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name)),
                "Another stream mod already supplies {name}; existing mods are retained"
            );
        }
        (
            "asset",
            l.stream.join("openvi").join(name),
            "Native RSC8 asset; restart the game after changes".to_owned(),
        )
    } else if source.extension().is_some_and(|e| e.eq_ignore_ascii_case("luau")) {
        bail!("Script imports are temporarily unavailable while the quarantined third-party Lua plugin is reviewed");
    } else {
        bail!(
            "Choose a native RSC8 asset or .luau script. Use Import texture for PNG/DDS; GLB/OBJ native conversion is not implemented."
        );
    };
    let mut catalog = catalog(&l)?;
    let relative = dest.strip_prefix(&l.root)?.to_owned();
    ensure!(
        !catalog.entries.iter().any(|e| e
            .relative
            .to_string_lossy()
            .eq_ignore_ascii_case(&relative.to_string_lossy())),
        "This file is already imported. Remove it before importing its replacement."
    );
    copy_new(source, &dest)?;
    catalog.entries.push(ModEntry {
        pack: None,
        id: stamp(),
        name: name.into(),
        relative,
        kind: kind.into(),
        detail,
        enabled: true,
        size,
    });
    if let Err(error) = save_catalog(&l, &catalog) {
        let _ = fs::remove_file(dest);
        return Err(error);
    }
    inspect(game, runner, bundle)
}

fn prepare_import_runtime(game: &Path, runner: &Path, bundle: &Path) -> Result<Environment> {
    let info = inspect(game, runner, bundle)?;
    if info.can_auto_setup {
        setup(game, runner, bundle)
    } else {
        Ok(info)
    }
}

/// Rebuild a drawable or original-rig vehicle, then use the reversible stream installer.
#[allow(clippy::too_many_arguments)]
fn import_model(
    game: &Path,
    runner: &Path,
    source: &Path,
    target: &str,
    target_path: Option<&str>,
    member: Option<&str>,
    keep_shading: bool,
    work: &Path,
    bundle: &Path,
) -> Result<Environment> {
    ensure!(
        safe_name(target) && target.is_ascii() && !target.contains('.'),
        "Choose an original model to replace"
    );
    plain_path(source)?;
    ensure!(
        prepare_import_runtime(game, runner, bundle)?.ready,
        "Set up the mod runtime first"
    );
    let (archive, archive_id, offset, selected_member) = if let Some(path) = target_path {
        let (archive, offset) = path.rsplit_once('#').context("Invalid original resource path")?;
        let located = crate::fs::locate(game, Path::new(archive))?;
        let offset = u64::from_str_radix(offset, 16).context("Invalid original resource offset")?;
        (located.path, located.relative, offset, member.map(str::to_owned))
    } else {
        ensure!(
            member.is_none(),
            "A member replacement needs its original resource path"
        );
        let found = openvi_formats::model::find_model(&work.join("index"), target)?
            .context("Original model not found in the scanned levels archive")?;
        (
            crate::fs::locate(game, &game.join("levels.rpf"))?.path,
            "levels.rpf".to_owned(),
            found.offset,
            found.member,
        )
    };
    let staging_root = work.join("model-import");
    plain_path(&staging_root)?;
    fs::create_dir_all(&staging_root)?;
    let stage = staging_root.join(stamp());
    fs::create_dir(&stage)?;
    struct Stage(PathBuf);
    impl Drop for Stage {
        fn drop(&mut self) {
            // This unique staging directory was created above, inside the owned preview session.
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let scratch = Stage(stage);
    let target_stream = openvi_formats::model_import::prepare(
        &archive,
        &work.join("index"),
        &archive_id,
        offset,
        target,
        &scratch.0,
        selected_member.as_deref(),
    )?;
    ensure!(
        safe_name(&target_stream.name) && target_stream.name.is_ascii() && !target_stream.name.contains('.'),
        "Containing resource has no safe native streaming name"
    );
    let tool = bundle.join("texture-tool").join("openvi-texture-tool.exe");
    ensure!(
        tool.is_file(),
        "Bundled model converter is missing; rebuild the mod tools"
    );
    let install_name = target_stream.name;
    let output = scratch.0.join(format!("{install_name}.{}", target_stream.extension));
    let mut command = std::process::Command::new(tool);
    command
        .arg("--model")
        .arg("--input")
        .arg(source)
        .arg("--template")
        .arg(scratch.0.join("template.rsc8"))
        .arg("--metadata")
        .arg(scratch.0.join("template.json"))
        .arg("--output")
        .arg(&output);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    if !keep_shading {
        command.arg("--import-normal-edits");
    }
    let result = command.output().context("Running the bundled model converter")?;
    ensure!(
        result.status.success(),
        "Model conversion failed: {}",
        String::from_utf8_lossy(&result.stderr).trim()
    );
    let _ = openvi_formats::model_import::validate(&scratch.0, &output)?;
    // Do not install if the user started the game while conversion was running.
    game_closed()?;
    import_file_named(game, runner, &output, Some(&install_name), bundle)
}

#[allow(clippy::too_many_arguments)]
fn import_texture(
    game: &Path,
    runner: &Path,
    source: &Path,
    key: &str,
    name: Option<&str>,
    normal: bool,
    bundle: &Path,
) -> Result<Environment> {
    let info = inspect(game, runner, bundle)?;
    ensure!(info.ready, "Set up the mod runtime and resolve loader conflicts first");
    ensure!(
        key.len() == 16 && key.bytes().all(|b| b.is_ascii_hexdigit()),
        "Use the original 16-digit texture hash"
    );
    if let Some(name) = name {
        ensure!(
            safe_name(name) && name.is_ascii() && name.len() <= 100,
            "Use a short ASCII texture name"
        );
    }
    plain_path(source)?;
    ensure!(source.is_file(), "Choose an edited PNG or DDS");
    let l = layout(game, runner)?;
    let _lock = workspace_lock(&l)?;
    let mut catalog = catalog(&l)?;
    let file_name = format!("{}.dgtex", name.unwrap_or(key));
    let dest = l.textures.join("openvi").join(file_name);
    let relative = dest.strip_prefix(&l.root)?.to_owned();
    ensure!(
        !catalog.entries.iter().any(|e| e
            .relative
            .to_string_lossy()
            .eq_ignore_ascii_case(&relative.to_string_lossy())),
        "This texture is already imported. Remove it before importing its replacement."
    );
    plain_path(&dest)?;
    ensure!(!dest.exists(), "Destination already exists; existing mods are retained");
    fs::create_dir_all(dest.parent().unwrap())?;
    let temp = dest.with_extension(format!("{}.tmp", stamp()));
    let _scratch = TextureScratch(temp.clone());
    let original = openvi_formats::texture_import::original(game, u64::from_str_radix(key, 16)?)?;
    let tool = bundle.join("texture-tool/openvi-texture-tool.exe");
    ensure!(tool.is_file(), "Texture converter is missing from this build");
    let mut command = std::process::Command::new(tool);
    command
        .args(["--game"])
        .arg(game)
        .arg("--input")
        .arg(source)
        .arg("--key")
        .arg(key)
        .arg("--output")
        .arg(&temp);
    if let Some(name) = name {
        command.arg("--name").arg(name);
    }
    if normal {
        command.arg("--normal");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
        .arg("--pool")
        .arg(dunce::canonicalize(&original.pool)?)
        .arg("--mips")
        .arg(original.mips.to_string());
    let result = command.output().context("Starting the texture converter")?;
    if !result.status.success() {
        let _ = fs::remove_file(&temp);
        bail!("{}", String::from_utf8_lossy(&result.stderr).trim());
    }
    let converted: serde_json::Value = match serde_json::from_slice(&result.stdout) {
        Ok(value) => value,
        Err(error) => {
            let _ = fs::remove_file(&temp);
            return Err(error.into());
        }
    };
    let detail = format!(
        "{} · {}×{} · {} · {} mips · key {}{}",
        converted["action"].as_str().unwrap_or("replace"),
        converted["width"],
        converted["height"],
        converted["formatName"].as_str().unwrap_or("unknown"),
        converted["mips"],
        converted["key"].as_str().unwrap_or(key),
        converted["name"]
            .as_str()
            .map(|n| format!(" · name {n}"))
            .unwrap_or_default()
    );
    let encoded = read_small(&temp, 256 << 20)?;
    let linear = read_small(&linear_path(&temp), 256 << 20)?;
    original.validate(&encoded, &linear)?;
    let size = fs::metadata(&temp)?.len();
    let collision_check: Result<()> = (|| {
        let mut incoming = [0; 24];
        fs::File::open(&temp)?.read_exact(&mut incoming)?;
        for path in files_under(&l.textures)? {
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dgtex")) {
                let mut head = [0; 24];
                fs::File::open(&path)?.read_exact(&mut head)?;
                ensure!(
                    &head[..4] != b"DGTX" || head[16..24] != incoming[16..24],
                    "Another texture mod already supplies this key: {}",
                    path.display()
                );
            }
        }
        Ok(())
    })();
    if let Err(error) = collision_check {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    // create_new also protects against a destination created while conversion was running.
    let copied = copy_new(&temp, &dest);
    let _ = fs::remove_file(&temp);
    copied?;
    catalog.entries.push(ModEntry {
        pack: None,
        id: stamp(),
        name: source.file_name().unwrap().to_string_lossy().into_owned(),
        relative,
        kind: "texture".into(),
        detail,
        enabled: true,
        size,
    });
    if let Err(error) = save_catalog(&l, &catalog) {
        let _ = fs::remove_file(dest);
        return Err(error);
    }
    inspect(game, runner, bundle)
}

#[cfg(test)]
fn change(game: &Path, runner: &Path, id: &str, remove: bool, bundle: &Path) -> Result<Environment> {
    change_to(game, runner, id, remove, None, bundle)
}

fn change_to(
    game: &Path,
    runner: &Path,
    id: &str,
    remove: bool,
    enabled: Option<bool>,
    bundle: &Path,
) -> Result<Environment> {
    let l = layout(game, runner)?;
    let _lock = workspace_lock(&l)?;
    let mut catalog = catalog(&l)?;
    let index = catalog
        .entries
        .iter()
        .position(|e| e.id == id)
        .context("Import is no longer in the catalog")?;
    let old = catalog.entries[index].clone();
    let source = managed(&l, &old)?;
    if remove {
        // Keep the file until the catalog update succeeds, then discard only this managed import.
        let parked = source.with_file_name(format!(
            "{}.{}.removing",
            source.file_name().unwrap().to_string_lossy(),
            stamp()
        ));
        fs::rename(&source, &parked)?;
        catalog.entries.remove(index);
        if let Err(error) = save_catalog(&l, &catalog) {
            let _ = fs::rename(&parked, &source);
            return Err(error);
        }
        fs::remove_file(parked)?;
    } else {
        let requested = enabled.unwrap_or(!old.enabled);
        if requested == old.enabled {
            return inspect(game, runner, bundle);
        }
        catalog.entries[index].enabled = requested;
        let dest = managed(&l, &catalog.entries[index])?;
        if catalog.entries[index].enabled {
            if old.kind == "asset" {
                validate_asset(&source)?;
                for file in files_under(&l.stream)? {
                    ensure!(
                        !file.file_name().is_some_and(|n| n
                            .to_string_lossy()
                            .eq_ignore_ascii_case(&dest.file_name().unwrap().to_string_lossy())),
                        "Another stream mod now supplies this asset"
                    );
                }
            } else if old.kind == "texture" {
                let mut incoming = [0; 24];
                fs::File::open(&source)?.read_exact(&mut incoming)?;
                for file in files_under(&l.textures)? {
                    if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("dgtex")) {
                        let mut head = [0; 24];
                        fs::File::open(file)?.read_exact(&mut head)?;
                        ensure!(
                            head[16..24] != incoming[16..24],
                            "Another texture mod now supplies this key"
                        );
                    }
                }
            }
        }
        ensure!(
            !dest.exists(),
            "Destination already exists; refusing to overwrite another mod"
        );
        fs::rename(&source, &dest)?;
        if let Err(error) = save_catalog(&l, &catalog) {
            let _ = fs::rename(dest, source);
            return Err(error);
        }
    }
    inspect(game, runner, bundle)
}

#[tauri::command]
pub fn mod_runners() -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let root = PathBuf::from(local);
        found.push(root.join("AmericasLauncher/sources/vodka/target/release/vodka.exe"));
        for file in [
            "Kerosene/installer-vodka-folder.txt",
            "Kerosene/installer-vodka-rdna-folder.txt",
        ] {
            if let Ok(bytes) = read_small(&root.join(file), 8192)
                && let Ok(text) = std::str::from_utf8(&bytes)
            {
                found.push(Path::new(text.trim()).join("vodka.exe"));
            }
        }
    }
    if let Some(roaming) = std::env::var_os("APPDATA") {
        for app in ["app.skuza.vodka", "app.vglalala.vodka-rdna"] {
            if let Ok(bytes) = read_small(&PathBuf::from(&roaming).join(app).join("launcher-config.json"), 1 << 20)
                && let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes)
                && let Some(exe) = json["paths"]["larpExe"].as_str()
            {
                found.push(PathBuf::from(exe));
            }
        }
    }
    found.retain(|p| p.is_file());
    found.sort();
    found.dedup();
    found
}

#[tauri::command]
pub async fn mod_environment(app: AppHandle, game: PathBuf, runner: PathBuf) -> Result<Environment, String> {
    command(app, false, move |bundle| inspect(&game, &runner, bundle)).await
}

/// Prepare a read-only map overlay from enabled, catalog-managed imports.
#[tauri::command]
pub async fn mod_map_preview(
    app: AppHandle,
    game: PathBuf,
    runner: Option<PathBuf>,
    view: String,
    enabled: bool,
) -> Result<openvi_formats::world_mods::Update, String> {
    let work = crate::index::work_dir(&app)?;
    let scope = crate::map::texture_scope(&work, &view).map_err(|e| e.to_string())?;
    let enabled = enabled
        && *app
            .state::<Mods>()
            .0
            .lock()
            .map_err(|_| "Mods operation was interrupted".to_string())?;
    command(app, false, move |_| {
        let snapshot = if enabled {
            map_snapshot(&game, runner)?
        } else {
            openvi_formats::world_mods::Snapshot::default()
        };
        Ok(openvi_formats::world_mods::configure(&scope, snapshot))
    })
    .await
}

pub(crate) fn map_snapshot(game: &Path, runner: Option<PathBuf>) -> Result<openvi_formats::world_mods::Snapshot> {
    let runner = runner.or_else(|| mod_runners().into_iter().next());
    let mut assets = Vec::new();
    let mut textures = Vec::new();
    if let Some(runner) = runner {
        let layout = layout(game, &runner)?;
        for entry in catalog(&layout)?.entries.into_iter().filter(|entry| entry.enabled) {
            if entry.kind == "asset" {
                assets.push(managed(&layout, &entry)?);
            }
            if entry.kind == "texture" {
                textures.push(managed(&layout, &entry)?);
            }
        }
    }
    Ok(openvi_formats::world_mods::Snapshot::read(&assets, &textures))
}

/// Descriptions never take the mod-management or preview worker locks.
fn descriptions(
    game: &Path,
    runner: &Path,
    work: &Path,
    indexed: bool,
    cancelled: impl Fn() -> bool + Sync,
) -> Result<std::collections::BTreeMap<String, Vec<String>>> {
    use openvi_formats::mod_preview as preview;
    use std::collections::{BTreeMap, BTreeSet};
    let layout = layout(game, runner)?;
    let catalog = catalog(&layout)?;
    let mut hashes = BTreeMap::new();
    for entry in catalog.entries.iter().filter(|e| e.kind == "texture") {
        let read = || -> Result<u64> {
            let mut head = [0; 24];
            fs::File::open(managed(&layout, entry)?)?.read_exact(&mut head)?;
            ensure!(
                &head[..4] == b"DGTX" && u32::from_le_bytes(head[4..8].try_into()?) == 2,
                "Unsupported texture metadata"
            );
            Ok(u64::from_le_bytes(head[16..24].try_into()?))
        };
        if let Ok(hash) = read() {
            hashes.insert(entry.id.clone(), hash);
        }
    }
    let wanted: BTreeSet<_> = hashes.values().copied().collect();
    let mut users = BTreeMap::<u64, BTreeSet<String>>::new();
    for entry in catalog.entries.iter().filter(|e| e.kind == "asset") {
        ensure!(!cancelled(), "Description request changed");
        if let Ok(path) = managed(&layout, entry)
            && let Ok(r) = preview::resource(&path)
        {
            for (hash, names) in preview::texture_owners(&r) {
                if wanted.contains(&hash) {
                    users.entry(hash).or_default().extend(names);
                }
            }
        }
    }
    let remaining = wanted.difference(&users.keys().copied().collect()).copied().collect();
    if indexed && let Ok(found) = preview::indexed_texture_owners(game, work, &remaining, &cancelled) {
        for (hash, names) in found {
            users.entry(hash).or_default().extend(names);
        }
    }
    Ok(hashes
        .into_iter()
        .map(|(id, hash)| {
            (
                id,
                users
                    .get(&hash)
                    .map(|names| names.iter().take(3).cloned().collect())
                    .unwrap_or_default(),
            )
        })
        .collect())
}

#[tauri::command]
pub async fn mod_descriptions(
    app: AppHandle,
    game: PathBuf,
    runner: PathBuf,
    indexed: bool,
) -> Result<std::collections::BTreeMap<String, Vec<String>>, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static GENERATION: AtomicU64 = AtomicU64::new(0);
    static WORK: Mutex<()> = Mutex::new(());
    let generation = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
    let game = crate::index::canonical_root(&game)?;
    let work = crate::index::work_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = WORK
            .lock()
            .map_err(|_| anyhow::anyhow!("Description worker was interrupted"))?;
        descriptions(&game, &runner, &work, indexed, || {
            GENERATION.load(Ordering::Relaxed) != generation
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModPreview {
    title: String,
    enabled: bool,
    choices: Vec<openvi_formats::mod_preview::Choice>,
    selected: Option<String>,
    path: Option<PathBuf>,
    image: Option<PathBuf>,
    width: Option<u32>,
    height: Option<u32>,
    text: Option<String>,
    warnings: Vec<String>,
    fitted_models: Vec<String>,
}

/// Read only catalog-managed files; selection keys never supply arbitrary paths.
fn preview_mod(
    game: &Path,
    runner: &Path,
    id: &str,
    selection: Option<&str>,
    work: &Path,
    cancelled: impl Fn() -> bool + Sync,
) -> Result<ModPreview> {
    use openvi_formats::mod_preview as preview;
    let layout = layout(game, runner)?;
    let catalog = catalog(&layout)?;
    let entry = catalog
        .entries
        .iter()
        .find(|e| e.id == id)
        .context("Import is no longer in the catalog")?;
    let source = managed(&layout, entry)?;
    ensure!(source.is_file(), "Imported file is missing");
    let out = work.join("mod-previews").join(stamp());
    fs::create_dir_all(&out)?;
    let mut result = ModPreview {
        title: entry.name.clone(),
        enabled: entry.enabled,
        choices: Vec::new(),
        selected: None,
        path: None,
        image: None,
        width: None,
        height: None,
        text: None,
        warnings: Vec::new(),
        fitted_models: Vec::new(),
    };
    if entry.kind == "script" {
        let b = read_small(&source, 2 << 20)?;
        result.text = Some(String::from_utf8(b).context("Imported script is not UTF-8")?);
        return Ok(result);
    }
    if source.extension().is_some_and(|e| e.eq_ignore_ascii_case("zmt")) {
        let metadata = openvi_formats::imported_metadata::preview(game, work, &source, selection)?;
        result.text = Some(metadata.text);
        result.choices = metadata.choices;
        result.selected = Some(metadata.selected);
        return Ok(result);
    }
    let mut textures = Vec::new();
    for other in catalog
        .entries
        .iter()
        .filter(|e| e.kind == "texture" && e.enabled && e.id != id)
    {
        match preview::texture(&managed(&layout, other)?, &out.join("textures")) {
            Ok(t) => textures.push(t),
            Err(e) => result
                .warnings
                .push(format!("{} could not be applied: {e:#}", other.name)),
        }
    }
    if entry.kind == "texture" {
        let t = preview::texture(&source, &out.join("textures"))?;
        result.image = Some(t.image.clone());
        result.width = Some(t.width);
        result.height = Some(t.height);
        let hash = t.hash;
        textures.retain(|x| x.hash != hash);
        textures.push(t);
        let mut native_choices = Vec::new();
        for asset in catalog.entries.iter().filter(|e| e.kind == "asset" && e.enabled) {
            let path = managed(&layout, asset)?;
            let Ok(r) = preview::resource(&path) else { continue };
            let Ok(choices) = preview::choices(&r) else { continue };
            for mut choice in choices {
                if preview::uses_texture(&r, choice.member.as_deref(), hash).unwrap_or(false) {
                    choice.key = format!("native:{}:{}", asset.id, choice.key);
                    choice.name = format!("{} · {}", asset.name, choice.name);
                    native_choices.push((choice, path.clone()));
                }
            }
        }
        result.choices = native_choices.iter().map(|(c, _)| c.clone()).collect();
        if result.choices.is_empty() {
            result.choices = preview::texture_models(game, work, hash, &cancelled)?;
        }
        let choice = if let Some(key) = selection {
            result
                .choices
                .iter()
                .find(|c| c.key == key)
                .context("Preview model is no longer available")?
        } else {
            match result.choices.first() {
                Some(c) => c,
                None => {
                    result.warnings.push(
                        "No matching model was found in the indexed archives. The imported texture is shown below."
                            .into(),
                    );
                    return Ok(result);
                }
            }
        };
        result.selected = Some(choice.key.clone());
        let folder = out.join("selected");
        let (original, file) = if let Some((_, path)) = native_choices.iter().find(|(c, _)| c.key == choice.key) {
            let (file, warnings) = preview::native_model(game, work, path, choice, &folder)?;
            result.warnings.extend(warnings);
            let original = if folder.join("source-model.json").is_file() {
                let manifest: serde_json::Value = serde_json::from_slice(&fs::read(folder.join("source-model.json"))?)?;
                Some(PathBuf::from(
                    manifest["source"].as_str().context("Missing original preview source")?,
                ))
            } else {
                None
            };
            (original, file)
        } else {
            let (original, file) = preview::original_model(game, work, choice, &folder)?;
            (Some(original), file)
        };
        let applied = if let Some(original) = original {
            preview::overlay(&original, &file, &textures)?
        } else {
            Vec::new()
        };
        if !applied.contains(&hash) {
            result.warnings.push("This model uses the texture in a shader slot that OpenVI does not display directly. Choose Show texture to inspect the imported image.".into());
        }
        result.path = Some(file);
    } else {
        let r = match preview::resource(&source) {
            Ok(r) => r,
            Err(_) => {
                let bytes = read_small(&source, 256 << 20)?;
                result.text = Some(serde_json::to_string_pretty(
                    &serde_json::json!({"file":entry.name,"bytes":bytes.len(),"header":bytes.iter().take(32).map(|b|format!("{b:02x}")).collect::<Vec<_>>().join(" "),"note":"This native asset has no 3D preview."}),
                )?);
                return Ok(result);
            }
        };
        result.choices = openvi_formats::vehicle_preview::choices(game, work, &source)?;
        result.choices.extend(preview::choices(&r)?);
        let hint = entry
            .detail
            .split("member ")
            .nth(1)
            .and_then(|s| s.split(|c: char| c == ';' || c.is_whitespace()).next());
        let choice = if let Some(key) = selection {
            result
                .choices
                .iter()
                .find(|c| c.key == key)
                .context("Selected LOD or member is no longer available")?
        } else {
            result
                .choices
                .iter()
                .find(|c| c.member.as_deref() == hint && hint.is_some())
                .unwrap_or(&result.choices[0])
        };
        result.selected = Some(choice.key.clone());
        let folder = out.join("selected");
        let (file, warnings) = if choice.key.starts_with("vehicle:") {
            let file = openvi_formats::vehicle_preview::model(game, work, &source, choice, &folder)?;
            let report: serde_json::Value = serde_json::from_slice(&fs::read(folder.join("configuration.json"))?)?;
            let mut fitted = std::collections::BTreeSet::new();
            for piece in report["pieces"].as_array().into_iter().flatten() {
                if let Some(name) = piece["sourceModel"].as_str() {
                    fitted.insert(format!(
                        "{name} · LOD {}{}",
                        piece["sourceLod"].as_u64().unwrap_or(0),
                        if piece["imported"] == true {
                            " (imported body)"
                        } else {
                            ""
                        }
                    ));
                }
            }
            result.fitted_models = fitted.into_iter().collect();
            preview::overlay_resolved(&file, &textures)?;
            (file, Vec::new())
        } else {
            preview::native_model(game, work, &source, choice, &folder)?
        };
        result.warnings.extend(warnings);
        if folder.join("source-model.json").is_file() {
            let manifest: serde_json::Value = serde_json::from_slice(&fs::read(folder.join("source-model.json"))?)?;
            let original = PathBuf::from(manifest["source"].as_str().context("Missing preview source")?);
            preview::overlay(&original, &file, &textures)?;
        }
        result.path = Some(file);
    }
    Ok(result)
}

#[tauri::command]
pub async fn mod_preview(
    app: AppHandle,
    game: PathBuf,
    runner: PathBuf,
    id: String,
    selection: Option<String>,
) -> Result<ModPreview, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static GENERATION: AtomicU64 = AtomicU64::new(0);
    // Serialize expensive previews without holding the Mods state/write lock.
    // Stale queued clicks skip their work as soon as they reach this worker.
    static PREVIEW_WORK: Mutex<()> = Mutex::new(());
    let generation = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
    let game = crate::index::canonical_root(&game)?;
    let work = crate::index::work_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = PREVIEW_WORK
            .lock()
            .map_err(|_| anyhow::anyhow!("Preview worker was interrupted"))?;
        ensure!(
            GENERATION.load(Ordering::Relaxed) == generation,
            "Preview selection changed"
        );
        preview_mod(&game, &runner, &id, selection.as_deref(), &work, || {
            GENERATION.load(Ordering::Relaxed) != generation
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}
#[tauri::command]
pub async fn mod_setup(app: AppHandle, game: PathBuf, runner: PathBuf) -> Result<Environment, String> {
    command(app, true, move |bundle| {
        game_closed()?;
        setup(&game, &runner, bundle)
    })
    .await
}
#[tauri::command]
pub async fn mod_smoke_test(app: AppHandle, game: PathBuf, runner: PathBuf) -> Result<Environment, String> {
    command(app, true, move |bundle| {
        game_closed()?;
        import_file(&game, &runner, &bundle.join("smoke-test.luau"), bundle)
    })
    .await
}
// Tauri binds each named invoke argument at this command boundary.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn mod_import(
    app: AppHandle,
    game: PathBuf,
    runner: PathBuf,
    source: PathBuf,
    target: Option<String>,
    target_path: Option<String>,
    member: Option<String>,
    keep_shading: Option<bool>,
) -> Result<Environment, String> {
    let work = crate::index::work_dir(&app)?;
    command(app, true, move |bundle| {
        game_closed()?;
        if source.extension().is_some_and(|e| e.eq_ignore_ascii_case("glb") || e.eq_ignore_ascii_case("gltf")) {
            import_model(&game, &runner, &source, target.as_deref().context("Open the original model and choose Import for a GLB/glTF replacement; add-on registration is not implemented yet")?, target_path.as_deref(), member.as_deref(), keep_shading.unwrap_or(true), &work, bundle)
        } else {
            ensure!(member.is_none(), "Choose an edited GLB/glTF to replace a grouped member; raw files cannot target one member");
            import_file_named(&game, &runner, &source, target.as_deref(), bundle)
        }
    })
    .await
}
#[tauri::command]
pub async fn mod_import_texture(
    app: AppHandle,
    game: PathBuf,
    runner: PathBuf,
    source: PathBuf,
    key: String,
    name: Option<String>,
    normal: bool,
) -> Result<Environment, String> {
    command(app, true, move |bundle| {
        game_closed()?;
        import_texture(&game, &runner, &source, &key, name.as_deref(), normal, bundle)
    })
    .await
}
#[tauri::command]
pub async fn mod_change(
    app: AppHandle,
    game: PathBuf,
    runner: PathBuf,
    id: String,
    remove: bool,
    enabled: Option<bool>,
) -> Result<Environment, String> {
    command(app, true, move |bundle| {
        game_closed()?;
        change_to(&game, &runner, &id, remove, enabled, bundle)
    })
    .await
}

fn require_edit_mode(enabled: bool, write: bool) -> Result<()> {
    ensure!(
        !write || enabled,
        "Enable Edit Mode and accept its warning before changing imports"
    );
    Ok(())
}

#[tauri::command]
pub fn mod_edit_mode(app: AppHandle, enabled: Option<bool>) -> Result<bool, String> {
    let state = app.state::<Mods>();
    let mut mode = state
        .0
        .lock()
        .map_err(|_| "Mods operation was interrupted".to_string())?;
    if let Some(enabled) = enabled {
        *mode = enabled;
    }
    Ok(*mode)
}

fn open_location(game: &Path, runner: &Path, log: bool) -> Result<PathBuf> {
    let l = layout(game, runner)?;
    let path = if log {
        child(&l.root, Path::new("vise.log"))?
    } else {
        l.mods
    };
    plain_path(&path)?;
    ensure!(
        if log { path.is_file() } else { path.is_dir() },
        "The requested log or mods folder does not exist yet"
    );
    Ok(path)
}

#[tauri::command]
pub async fn mod_open_location(app: AppHandle, game: PathBuf, runner: PathBuf, log: bool) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let path = open_location(&game, &runner, log).map_err(|e| format!("{e:#}"))?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

fn game_closed() -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let status = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "if (Get-Process -Name vodka,larp -ErrorAction SilentlyContinue) { exit 1 }; exit 0",
            ])
            .creation_flags(0x08000000)
            .status()
            .context("Checking whether the game is running")?;
        ensure!(
            status.success(),
            "Close Vodka/the game before setting up or changing imports. Your running game has not been changed."
        );
    }
    Ok(())
}

async fn command<T: Send + 'static>(
    app: AppHandle,
    write: bool,
    action: impl FnOnce(&Path) -> Result<T> + Send + 'static,
) -> Result<T, String> {
    let bundle = app.path().resource_dir().map_err(|e| e.to_string())?.join("mod-tools");
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mods>();
        let _guard = state
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("Mods operation was interrupted"))?;
        require_edit_mode(*_guard, write)?;
        action(&bundle)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

fn linear_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".linear");
    PathBuf::from(name)
}
struct TextureScratch(PathBuf);
impl Drop for TextureScratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
        let _ = fs::remove_file(linear_path(&self.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disabled_script_preview_is_read_only_and_cannot_open_an_arbitrary_path() {
        let f = Fixture::new();
        setup(&f.game, &f.runner, &f.bundle).unwrap();
        let l = layout(&f.game, &f.runner).unwrap();
        fs::create_dir_all(&l.scripts).unwrap();
        let source = l.scripts.join("openvi_preview_test.luau");
        let bytes = b"print('preview only')";
        fs::write(&source, bytes).unwrap();
        let entry = ModEntry {
            pack: None,
            id: "preview-test".into(),
            name: "preview-test.luau".into(),
            relative: source.strip_prefix(&l.root).unwrap().to_owned(),
            kind: "script".into(),
            detail: String::new(),
            enabled: true,
            size: bytes.len() as u64,
        };
        save_catalog(
            &l,
            &Catalog {
                version: 1,
                entries: vec![entry],
            },
        )
        .unwrap();
        change_to(&f.game, &f.runner, "preview-test", false, Some(false), &f.bundle).unwrap();
        let before = fs::read(catalog_path(&l)).unwrap();
        let work = f.root.join("preview-work");
        let preview = preview_mod(&f.game, &f.runner, "preview-test", None, &work, || false).unwrap();
        assert!(!preview.enabled);
        assert_eq!(preview.text.as_deref(), Some("print('preview only')"));
        assert!(!source.exists());
        assert_eq!(
            fs::read(managed(&l, &catalog(&l).unwrap().entries[0]).unwrap()).unwrap(),
            bytes
        );
        assert_eq!(fs::read(catalog_path(&l)).unwrap(), before);
        assert!(preview_mod(&f.game, &f.runner, "../../game/secret", None, &work, || false).is_err());
    }
    struct Fixture {
        root: PathBuf,
        game: PathBuf,
        runner: PathBuf,
        bundle: PathBuf,
    }
    impl Fixture {
        fn vfs_policy(&self, compatible: &[&[u8]], upgrades: &[&[u8]]) {
            let source = fs::read(self.bundle.join("vise/plugins/vise-vfs.asi")).unwrap();
            fs::write(
                self.bundle.join("vfs-runtime.json"),
                serde_json::to_vec(&serde_json::json!({
                    "schemaVersion":1,"stockDependencyVersion":1,"bundledSha256":runtime_compat::fingerprint(&source),
                    "compatibleSha256":compatible.iter().map(|v| runtime_compat::fingerprint(v)).collect::<Vec<_>>(),
                    "upgradeSha256":upgrades.iter().map(|v| runtime_compat::fingerprint(v)).collect::<Vec<_>>()
                }))
                .unwrap(),
            )
            .unwrap();
        }

        fn new() -> Self {
            let root = std::env::temp_dir().join(format!("openvi-mods-{}", stamp()));
            let game = root.join("game");
            let runner = root.join("runner/vodka.exe");
            let bundle = root.join("bundle");
            fs::create_dir_all(game.join("data/ttdb")).unwrap();
            fs::create_dir_all(runner.parent().unwrap()).unwrap();
            fs::write(&runner, b"synthetic runner").unwrap();
            for name in FILES {
                let path = bundle.join("vise").join(name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, name).unwrap();
            }
            let fixture = Self {
                root,
                game,
                runner,
                bundle,
            };
            fixture.vfs_policy(&[], &[]);
            fixture
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
    #[test]
    fn model_import_automatically_updates_only_an_approved_vfs_and_retains_backup() {
        let f = Fixture::new();
        setup(&f.game, &f.runner, &f.bundle).unwrap();
        let old = b"known older streaming plugin";
        f.vfs_policy(&[], &[old]);
        let l = layout(&f.game, &f.runner).unwrap();
        let native = l.plugins.join("vise-vfs.asi");
        fs::write(&native, old).unwrap();
        let before = inspect(&f.game, &f.runner, &f.bundle).unwrap();
        assert!(!before.ready && before.can_auto_setup && before.conflicts.is_empty());
        fs::write(l.mods.join("unrelated-mod.txt"), b"retain").unwrap();
        let result = prepare_import_runtime(&f.game, &f.runner, &f.bundle).unwrap();
        assert!(result.ready && !result.can_auto_setup);
        assert_eq!(
            fs::read(&native).unwrap(),
            fs::read(f.bundle.join("vise/plugins/vise-vfs.asi")).unwrap()
        );
        let backup = l.plugins.join(format!(
            ".openvi-backup/vise-vfs.asi-{}.openvi-original",
            &runtime_compat::fingerprint(old)[..16]
        ));
        assert_eq!(fs::read(backup).unwrap(), old);
        assert_eq!(fs::read(l.mods.join("unrelated-mod.txt")).unwrap(), b"retain");
    }

    #[test]
    fn game_verified_compatible_vfs_is_accepted_without_replacing_it() {
        let f = Fixture::new();
        setup(&f.game, &f.runner, &f.bundle).unwrap();
        let working = b"game verified streaming plugin";
        f.vfs_policy(&[working], &[]);
        let native = layout(&f.game, &f.runner).unwrap().plugins.join("vise-vfs.asi");
        fs::write(&native, working).unwrap();
        assert!(prepare_import_runtime(&f.game, &f.runner, &f.bundle).unwrap().ready);
        assert!(setup(&f.game, &f.runner, &f.bundle).unwrap().ready);
        assert_eq!(fs::read(&native).unwrap(), working);
    }

    #[test]
    fn automatic_import_never_overwrites_foreign_vfs_or_accepts_stale_policy() {
        let f = Fixture::new();
        setup(&f.game, &f.runner, &f.bundle).unwrap();
        let native = layout(&f.game, &f.runner).unwrap().plugins.join("vise-vfs.asi");
        fs::write(&native, b"unrelated loader").unwrap();
        let info = prepare_import_runtime(&f.game, &f.runner, &f.bundle).unwrap();
        assert!(!info.ready && !info.can_auto_setup && !info.conflicts.is_empty());
        assert_eq!(fs::read(&native).unwrap(), b"unrelated loader");
        fs::write(
            f.bundle.join("vise/plugins/vise-vfs.asi"),
            b"changed after policy was verified",
        )
        .unwrap();
        let info = inspect(&f.game, &f.runner, &f.bundle).unwrap();
        assert!(!info.ready && !info.can_auto_setup);
        assert!(info.pending.iter().any(|message| message.contains("policy")));
    }

    #[test]
    fn setup_reuses_folders_and_never_overwrites_existing_loader() {
        let f = Fixture::new();
        let parent = f.runner.parent().unwrap();
        fs::create_dir_all(parent.join("mods")).unwrap();
        fs::write(parent.join("mods/Kerosene.asi"), b"keep").unwrap();
        fs::write(parent.join("xinput1_4.dll"), b"foreign proxy").unwrap();
        assert!(setup(&f.game, &f.runner, &f.bundle).is_err());
        assert!(!parent.join("vise_core.dll").exists());
        assert_eq!(fs::read(parent.join("xinput1_4.dll")).unwrap(), b"foreign proxy");
        fs::remove_file(parent.join("xinput1_4.dll")).unwrap();
        assert!(setup(&f.game, &f.runner, &f.bundle).unwrap().ready);
        assert!(setup(&f.game, &f.runner, &f.bundle).unwrap().ready);
        assert_eq!(fs::read(parent.join("mods/Kerosene.asi")).unwrap(), b"keep");
    }
    #[test]
    fn imported_asset_can_be_disabled_enabled_and_removed() {
        let f = Fixture::new();
        setup(&f.game, &f.runner, &f.bundle).unwrap();
        let source = f.root.join("example.zdr");
        let mut bytes = b"RSC8".to_vec();
        bytes.extend(0x1fb1_u32.to_le_bytes());
        bytes.extend(27_u32.to_le_bytes());
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend([0; 16]);
        fs::write(&source, bytes).unwrap();
        let first = import_file(&f.game, &f.runner, &source, &f.bundle).unwrap();
        let id = &first.entries[0].id;
        assert!(import_file(&f.game, &f.runner, &source, &f.bundle).is_err());
        assert!(!change(&f.game, &f.runner, id, false, &f.bundle).unwrap().entries[0].enabled);
        assert!(change(&f.game, &f.runner, id, false, &f.bundle).unwrap().entries[0].enabled);
        assert!(
            change(&f.game, &f.runner, id, true, &f.bundle)
                .unwrap()
                .entries
                .is_empty()
        );
        assert!(source.is_file());
        assert!(fs::read_dir(f.game.join("data/ttdb")).unwrap().next().is_none());
    }
    #[test]
    fn repeated_disable_request_never_reenables_an_import() {
        let f = Fixture::new();
        setup(&f.game, &f.runner, &f.bundle).unwrap();
        let source = f.root.join("explicit.zdr");
        let mut bytes = b"RSC8".to_vec();
        bytes.extend(0x1fb1_u32.to_le_bytes());
        bytes.extend(27_u32.to_le_bytes());
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend([0; 16]);
        fs::write(&source, bytes).unwrap();
        let first = import_file(&f.game, &f.runner, &source, &f.bundle).unwrap();
        for _ in 0..2 {
            let result = change_to(&f.game, &f.runner, &first.entries[0].id, false, Some(false), &f.bundle).unwrap();
            assert!(!result.entries[0].enabled);
        }
        assert!(
            change_to(&f.game, &f.runner, &first.entries[0].id, false, Some(true), &f.bundle)
                .unwrap()
                .entries[0]
                .enabled
        );
    }

    #[test]
    fn unavailable_bundle_component_does_not_block_reverting_imports() {
        let f = Fixture::new();
        setup(&f.game, &f.runner, &f.bundle).unwrap();
        let source = f.root.join("revert.zdr");
        let mut bytes = b"RSC8".to_vec();
        bytes.extend(0x1fb1_u32.to_le_bytes());
        bytes.extend(27_u32.to_le_bytes());
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend([0; 16]);
        fs::write(&source, bytes).unwrap();
        let first = import_file(&f.game, &f.runner, &source, &f.bundle).unwrap();
        fs::remove_file(f.bundle.join("vise/vise_core.dll")).unwrap();
        let unavailable = inspect(&f.game, &f.runner, &f.bundle).unwrap();
        assert!(!unavailable.ready);
        assert_eq!(unavailable.entries.len(), 1);
        let disabled = change(&f.game, &f.runner, &first.entries[0].id, false, &f.bundle).unwrap();
        assert!(!disabled.entries[0].enabled);
        assert!(!disabled.ready);
        let removed = change(&f.game, &f.runner, &first.entries[0].id, true, &f.bundle).unwrap();
        assert!(removed.entries.is_empty());
        assert!(source.is_file());
    }

    #[test]
    fn streaming_setup_does_not_read_or_install_lua_and_script_imports_stop() {
        let f = Fixture::new();
        // A directory cannot be read as a plugin; streaming must ignore it completely.
        fs::create_dir_all(f.bundle.join("vise/plugins/vise-luau.asi")).unwrap();
        let info = setup(&f.game, &f.runner, &f.bundle).unwrap();
        assert!(info.ready);
        let l = layout(&f.game, &f.runner).unwrap();
        assert!(!l.plugins.join("vise-luau.asi").exists());
        let script = f.root.join("test.luau");
        fs::write(&script, "print('synthetic')").unwrap();
        assert!(
            format!(
                "{:#}",
                import_file(&f.game, &f.runner, &script, &f.bundle).err().unwrap()
            )
            .contains("temporarily unavailable")
        );
        assert!(catalog(&l).unwrap().entries.is_empty());
    }

    #[test]
    fn rejects_traversal_original_game_and_renamed_glb() {
        let f = Fixture::new();
        assert!(child(&f.root, Path::new("../game")).is_err());
        fs::write(f.game.join("vodka.exe"), b"runner").unwrap();
        assert!(layout(&f.game, &f.game.join("vodka.exe")).is_err());
        let asset = f.root.join("bad.zdr");
        fs::write(&asset, b"glTF not an RSC8 resource").unwrap();
        assert!(validate_asset(&asset).is_err());
        let l = layout(&f.game, &f.runner).unwrap();
        let entry = ModEntry {
            pack: None,
            id: "x".into(),
            name: "x".into(),
            relative: PathBuf::from("vise_core.dll"),
            kind: "asset".into(),
            detail: String::new(),
            enabled: true,
            size: 1,
        };
        assert!(managed(&l, &entry).is_err());
    }

    #[test]
    fn fragment_import_rejects_static_header_even_with_matching_size() {
        let f = Fixture::new();
        let source = f.root.join("vehicle.zft");
        let mut bytes = b"RSC8\xb1\x1f\0\0".to_vec();
        bytes.extend(27_u32.to_le_bytes());
        bytes.extend(17_u32.to_le_bytes());
        bytes.extend([0; 32]);
        fs::write(&source, &bytes).unwrap();
        assert!(validate_asset(&source).is_err());
        bytes[4] = 0x62;
        bytes[8] = 22;
        bytes[12] = 18;
        fs::write(&source, &bytes).unwrap();
        assert!(validate_asset(&source).is_ok());
        let disabled = f.root.join("vehicle.zft.openvi-disabled");
        fs::write(&disabled, &bytes).unwrap();
        assert!(validate_asset(&disabled).is_ok());
        let drawable = f.root.join("wrong.zdr");
        fs::write(&drawable, &bytes).unwrap();
        assert!(validate_asset(&drawable).is_err());
    }
    #[test]
    fn native_import_refuses_duplicate_stream_mod_and_bad_section_lengths() {
        let f = Fixture::new();
        setup(&f.game, &f.runner, &f.bundle).unwrap();
        let l = layout(&f.game, &f.runner).unwrap();
        let source = f.root.join("custom.zdr");
        let mut bytes = Vec::from(*b"RSC8");
        bytes.extend(0x1fb1_u32.to_le_bytes());
        bytes.extend(27_u32.to_le_bytes());
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend([0; 16]);
        fs::write(&source, &bytes).unwrap();
        fs::create_dir_all(l.stream.join("other-pack")).unwrap();
        fs::write(l.stream.join("other-pack/CUSTOM.zdr"), &bytes).unwrap();
        assert!(import_file(&f.game, &f.runner, &source, &f.bundle).is_err());
        fs::remove_file(l.stream.join("other-pack/CUSTOM.zdr")).unwrap();
        let report = import_file(&f.game, &f.runner, &source, &f.bundle).unwrap();
        assert_eq!(report.entries[0].kind, "asset");
        assert_eq!(fs::read(l.stream.join("openvi/custom.zdr")).unwrap(), bytes);
        bytes.pop();
        fs::write(&source, bytes).unwrap();
        assert!(validate_asset(&source).is_err());
    }
    #[test]
    fn custom_vise_folders_are_respected_and_unsafe_overrides_rejected() {
        let f = Fixture::new();
        let root = f.runner.parent().unwrap();
        fs::write(
            root.join("vise.ini"),
            "[vise]\nplugins_dir = extensions\nscripts_dir = user-scripts\n",
        )
        .unwrap();
        let result = setup(&f.game, &f.runner, &f.bundle).unwrap();
        assert!(result.ready);
        assert!(root.join("extensions/vise-vfs.asi").is_file());
        assert!(result.scripts.ends_with("user-scripts"));
        fs::write(root.join("vise-vfs.ini"), "[vfs]\nenabled = false\n").unwrap();
        assert!(!inspect(&f.game, &f.runner, &f.bundle).unwrap().ready);
        fs::write(root.join("vise.ini"), "plugins_dir = ../outside\n").unwrap();
        assert!(inspect(&f.game, &f.runner, &f.bundle).is_err());
    }
    #[test]
    fn replacement_uses_viewed_name_and_refuses_glb_without_touching_source() {
        let f = Fixture::new();
        setup(&f.game, &f.runner, &f.bundle).unwrap();
        let source = f.root.join("edited.zdr");
        let mut bytes = Vec::from(*b"RSC8");
        bytes.extend(0x1fb1_u32.to_le_bytes());
        bytes.extend(27_u32.to_le_bytes());
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend([0; 16]);
        fs::write(&source, &bytes).unwrap();
        let report = import_file_named(&f.game, &f.runner, &source, Some("warehouse"), &f.bundle).unwrap();
        let l = layout(&f.game, &f.runner).unwrap();
        assert!(report.entries[0].relative.ends_with("warehouse.zdr"));
        assert_eq!(fs::read(&source).unwrap(), bytes);
        let mut wrong = bytes.clone();
        wrong[4] = 0x41;
        wrong[8] = 20;
        fs::write(&source, wrong).unwrap();
        assert!(validate_asset(&source).is_err());
        let glb = f.root.join("edited.glb");
        fs::write(&glb, b"glTF synthetic").unwrap();
        assert!(import_file_named(&f.game, &f.runner, &glb, Some("warehouse"), &f.bundle).is_err());
        assert!(!l.stream.join("openvi/warehouse.glb").exists());
    }

    #[test]
    fn exclusive_workspace_lock_does_not_survive_process_handle() {
        let f = Fixture::new();
        let l = layout(&f.game, &f.runner).unwrap();
        let held = workspace_lock(&l).unwrap();
        assert!(workspace_lock(&l).is_err());
        drop(held);
        assert!(workspace_lock(&l).is_ok());
    }
    #[test]
    fn edit_mode_defaults_off_and_guards_writes_only() {
        let mode = Mods::default();
        assert!(!*mode.0.lock().unwrap());
        assert!(require_edit_mode(false, false).is_ok());
        assert!(require_edit_mode(false, true).is_err());
        assert!(require_edit_mode(true, true).is_ok());
    }
    #[test]
    fn texture_setup_connects_game_and_migrates_only_known_plugin() {
        let f = Fixture::new();
        let l = layout(&f.game, &f.runner).unwrap();
        fs::create_dir_all(&l.plugins).unwrap();
        let plugin = l.plugins.join("vise-textures.asi");
        let pristine = f.bundle.join("vise-pristine-textures.asi");
        fs::write(&pristine, b"known upstream").unwrap();
        fs::write(&plugin, b"known upstream").unwrap();
        assert!(inspect(&f.game, &f.runner, &f.bundle).unwrap().conflicts.is_empty());
        assert!(setup(&f.game, &f.runner, &f.bundle).unwrap().ready);
        assert_eq!(fs::read(&plugin).unwrap(), b"plugins/vise-textures.asi");
        assert_eq!(
            fs::read(l.plugins.join(".openvi-backup/vise-textures.asi.openvi-original")).unwrap(),
            b"known upstream"
        );
        let config = l.plugins.join("openvi-textures.ini");
        assert_eq!(fs::read(&config).unwrap(), texture_config(&f.game, &l).unwrap());
        fs::write(&config, b"foreign config").unwrap();
        assert!(setup(&f.game, &f.runner, &f.bundle).is_err());
        assert_eq!(fs::read(config).unwrap(), b"foreign config");
        fs::write(plugin, b"unknown plugin").unwrap();
        assert!(!inspect(&f.game, &f.runner, &f.bundle).unwrap().conflicts.is_empty());
    }
    #[test]
    fn log_location_is_fixed_and_refuses_links() {
        let f = Fixture::new();
        assert!(open_location(&f.game, &f.runner, true).is_err());
        let log = f.runner.parent().unwrap().join("vise.log");
        fs::write(&log, b"synthetic log").unwrap();
        // `layout` canonicalizes the runner root. Windows may spell the same
        // temp directory with either the long username or its 8.3 alias.
        assert_eq!(
            open_location(&f.game, &f.runner, true).unwrap(),
            dunce::canonicalize(&log).unwrap()
        );
        #[cfg(windows)]
        {
            fs::remove_file(&log).unwrap();
            // Hardlinks cannot escape: opening the fixed log is read-only, while reparse points are refused.
            if std::os::windows::fs::symlink_file(f.root.join("other.log"), &log).is_ok() {
                assert!(open_location(&f.game, &f.runner, true).is_err());
            }
        }
    }
    #[test]
    fn failed_setup_rolls_back_plugin_upgrade_and_config() {
        let f = Fixture::new();
        let l = layout(&f.game, &f.runner).unwrap();
        fs::create_dir_all(&l.plugins).unwrap();
        fs::write(f.bundle.join("vise-pristine-textures.asi"), b"known upstream").unwrap();
        let plugin = l.plugins.join("vise-textures.asi");
        fs::write(&plugin, b"known upstream").unwrap();
        fs::write(&l.scripts, b"foreign file blocks folder creation").unwrap();
        assert!(setup(&f.game, &f.runner, &f.bundle).is_err());
        assert_eq!(fs::read(plugin).unwrap(), b"known upstream");
        assert!(!l.plugins.join("openvi-textures.ini").exists());
        assert!(!l.root.join("vise_core.dll").exists());
        assert_eq!(fs::read(&l.scripts).unwrap(), b"foreign file blocks folder creation");
    }
}
