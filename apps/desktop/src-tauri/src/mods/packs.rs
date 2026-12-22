//! Versioned portable packs of catalog-managed native assets. Never distribute loader binaries.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashSet};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const FILE_LIMIT: u64 = 256 << 20;
const PACK_LIMIT: u64 = 32 << 30;
const ENTRY_LIMIT: usize = 4096;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Membership {
    pub id: String,
    pub title: String,
    pub item_title: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportItem {
    id: String,
    title: String,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    format: String,
    version: u32,
    title: String,
    entries: Vec<PackFile>,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PackFile {
    file: String,
    name: String,
    title: String,
    kind: String,
    enabled: bool,
    size: u64,
    sha256: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackInfo {
    title: String,
    entries: Vec<FileInfo>,
    conflicts: Vec<String>,
    bytes: u64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileInfo {
    name: String,
    title: String,
    kind: String,
    enabled: bool,
    size: u64,
}
struct Prepared {
    scratch: Scratch,
    manifest: Manifest,
}
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().join(format!("openvi-pack-{}", stamp()));
        plain_path(&path)?;
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        // This is an exclusively created staging directory, never a user-selected path.
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn text(value: &str, limit: usize) -> bool {
    !value.trim().is_empty() && value.chars().count() <= limit && !value.chars().any(char::is_control)
}
fn payload_name(entry: &ModEntry) -> Result<String> {
    Ok(entry
        .relative
        .file_name()
        .context("Missing mod filename")?
        .to_str()
        .context("Non-Unicode mod filename")?
        .into())
}
fn digest(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut block = [0; 65536];
    loop {
        let count = file.read(&mut block)?;
        if count == 0 {
            break;
        }
        hash.update(&block[..count]);
    }
    Ok(hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}
fn validate_payload(path: &Path, kind: &str, scratch: &Path) -> Result<Option<u64>> {
    match kind {
        "asset" => {
            validate_asset(path)?;
            Ok(None)
        }
        "texture" => {
            let texture = openvi_formats::mod_preview::texture(path, scratch)?;
            let bytes = read_small(path, FILE_LIMIT)?;
            let length = usize::from(u16::from_le_bytes(bytes[176..178].try_into()?));
            ensure!((1..=300).contains(&length), "Invalid texture pool path");
            let pool = std::str::from_utf8(&bytes[178..178 + length])?.replace('\\', "/");
            ensure!(
                pool.split('/').all(safe_name) && !pool.contains(':'),
                "Unsafe texture pool path"
            );
            ensure!(
                pool.to_ascii_lowercase().ends_with(".ttpf"),
                "Invalid texture pool extension"
            );
            Ok(Some(texture.hash))
        }
        _ => bail!("Mod packs support native assets and texture overrides only"),
    }
}
fn prepare(source: &Path) -> Result<Prepared> {
    plain_path(source)?;
    ensure!(
        fs::metadata(source)?.len() <= PACK_LIMIT + (16 << 20),
        "Pack exceeds 32 GiB"
    );
    let mut archive = ZipArchive::new(fs::File::open(source)?).context("Open an OpenVI .ovimod pack")?;
    ensure!(
        (2..=ENTRY_LIMIT + 1).contains(&archive.len()),
        "Invalid pack file count"
    );
    let manifest: Manifest = {
        let mut entry = archive.by_name("manifest.json")?;
        ensure!(entry.size() <= 4 << 20, "Pack manifest is too large");
        let mut bytes = Vec::new();
        entry.by_ref().take((4 << 20) + 1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 4 << 20, "Pack manifest is too large");
        serde_json::from_slice(&bytes).context("Invalid mod-pack manifest")?
    };
    ensure!(
        manifest.format == "OpenVI Mod Pack" && manifest.version == 1,
        "Unsupported mod-pack format/version"
    );
    ensure!(text(&manifest.title, 80), "Invalid pack title");
    ensure!(
        !manifest.entries.is_empty() && manifest.entries.len() <= ENTRY_LIMIT,
        "Pack is empty or has too many files"
    );
    let mut expected = HashSet::from(["manifest.json".to_owned()]);
    let mut names = HashSet::new();
    let mut total = 0_u64;
    for item in &manifest.entries {
        ensure!(
            text(&item.title, 100) && safe_name(&item.name),
            "Invalid pack file title/name"
        );
        ensure!(
            matches!(item.kind.as_str(), "asset" | "texture"),
            "Scripts and plugins cannot be imported in a mod pack"
        );
        ensure!(
            if item.kind == "asset" {
                native_extension(Path::new(&item.name))
            } else {
                item.name.ends_with(".dgtex")
            },
            "Unsupported pack payload extension"
        );
        ensure!(
            item.file.split('/').count() == 3
                && item.file.split('/').all(safe_name)
                && item.file.starts_with("payload/")
                && item.file.ends_with(&format!("/{}", item.name)),
            "Unsafe pack payload path"
        );
        ensure!(
            expected.insert(item.file.clone()) && names.insert((item.kind.clone(), item.name.to_ascii_lowercase())),
            "Duplicate pack payload"
        );
        ensure!(
            (16..=FILE_LIMIT).contains(&item.size),
            "Pack file exceeds 256 MiB or is empty"
        );
        total = total.checked_add(item.size).context("Invalid pack sizes")?;
        ensure!(total <= PACK_LIMIT, "Unpacked files exceed 32 GiB");
        ensure!(
            item.sha256.len() == 64 && item.sha256.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid pack checksum"
        );
    }
    let mut seen = HashSet::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        let name = entry.name()?.into_owned();
        ensure!(
            expected.contains(&name) && seen.insert(name),
            "Unexpected or duplicate archive file"
        );
        ensure!(
            !entry.is_symlink() && !entry.is_dir() && !entry.encrypted(),
            "Linked, encrypted or directory entries are unsupported"
        );
    }
    ensure!(seen == expected, "Pack payload is missing");
    let scratch = Scratch::new()?;
    let mut texture_keys = HashSet::new();
    for (index, item) in manifest.entries.iter().enumerate() {
        let folder = scratch.0.join(index.to_string());
        fs::create_dir(&folder)?;
        let path = folder.join(&item.name);
        let mut entry = archive.by_name(&item.file)?;
        ensure!(entry.size() == item.size, "Pack size mismatch: {}", item.name);
        let mut output = OpenOptions::new().write(true).create_new(true).open(&path)?;
        let copied = std::io::copy(&mut entry.by_ref().take(item.size + 1), &mut output)?;
        ensure!(copied == item.size, "Truncated pack file: {}", item.name);
        drop(output);
        ensure!(
            digest(&path)?.eq_ignore_ascii_case(&item.sha256),
            "Checksum mismatch: {}",
            item.name
        );
        if let Some(key) = validate_payload(&path, &item.kind, &folder.join("validation"))? {
            ensure!(texture_keys.insert(key), "Duplicate texture key in pack");
        }
    }
    Ok(Prepared { scratch, manifest })
}
fn staged(prepared: &Prepared, index: usize) -> PathBuf {
    prepared
        .scratch
        .0
        .join(index.to_string())
        .join(&prepared.manifest.entries[index].name)
}
fn texture_key(path: &Path) -> Result<u64> {
    let mut head = [0; 24];
    fs::File::open(path)?.read_exact(&mut head)?;
    ensure!(&head[..4] == b"DGTX", "Invalid installed texture override");
    Ok(u64::from_le_bytes(head[16..24].try_into()?))
}
fn conflicts(l: &Layout, pack: &Prepared) -> Result<Vec<String>> {
    let catalog = catalog(l)?;
    let stream = files_under(&l.stream)?;
    let textures = files_under(&l.textures)?;
    let mut native_names: HashSet<String> = stream
        .iter()
        .filter_map(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .collect();
    let mut texture_names = HashSet::new();
    let mut keys = HashSet::new();
    for path in &textures {
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dgtex")) {
            keys.insert(texture_key(path)?);
        }
    }
    for entry in &catalog.entries {
        if entry.kind == "asset" {
            native_names.insert(payload_name(entry)?.to_ascii_lowercase());
        }
        if entry.kind == "texture" {
            texture_names.insert(payload_name(entry)?.to_ascii_lowercase());
            keys.insert(texture_key(&managed(l, entry)?)?);
        }
    }
    let mut result = BTreeSet::new();
    for (index, entry) in pack.manifest.entries.iter().enumerate() {
        if (entry.kind == "asset" && native_names.contains(&entry.name.to_ascii_lowercase()))
            || (entry.kind == "texture"
                && (texture_names.contains(&entry.name.to_ascii_lowercase())
                    || keys.contains(&texture_key(&staged(pack, index))?)))
        {
            result.insert(format!(
                "{} is already supplied by an installed mod; remove the conflicting import before installing this pack",
                entry.name
            ));
        }
    }
    Ok(result.into_iter().collect())
}
fn info(l: &Layout, prepared: &Prepared) -> Result<PackInfo> {
    Ok(PackInfo {
        title: prepared.manifest.title.clone(),
        conflicts: conflicts(l, prepared)?,
        bytes: prepared.manifest.entries.iter().map(|e| e.size).sum(),
        entries: prepared
            .manifest
            .entries
            .iter()
            .map(|e| FileInfo {
                name: e.name.clone(),
                title: e.title.clone(),
                kind: e.kind.clone(),
                enabled: e.enabled,
                size: e.size,
            })
            .collect(),
    })
}
fn export(l: &Layout, destination: &Path, title: String, items: Vec<ExportItem>) -> Result<()> {
    ensure!(
        text(&title, 80) && !items.is_empty() && items.len() <= ENTRY_LIMIT,
        "Choose a named, nonempty group"
    );
    plain_path(destination)?;
    ensure!(
        !destination.starts_with(&l.root),
        "Save shared packs outside the runtime folder"
    );
    ensure!(
        !destination.exists(),
        "A file already exists at the chosen path; choose a new filename"
    );
    let catalog = catalog(l)?;
    let scratch = Scratch::new()?;
    let mut manifest = Manifest {
        format: "OpenVI Mod Pack".into(),
        version: 1,
        title,
        entries: Vec::new(),
    };
    let mut ids = HashSet::new();
    let mut sources = Vec::new();
    let mut total = 0_u64;
    for (index, item) in items.into_iter().enumerate() {
        ensure!(
            ids.insert(item.id.clone()) && text(&item.title, 100),
            "Duplicate import or invalid display title"
        );
        let entry = catalog
            .entries
            .iter()
            .find(|e| e.id == item.id)
            .context("Import was removed before export")?;
        ensure!(entry.kind != "script", "Scripts cannot be distributed in a mod pack");
        let source = managed(l, entry)?;
        let size = fs::metadata(&source)?.len();
        ensure!((16..=FILE_LIMIT).contains(&size), "Pack file exceeds 256 MiB");
        total += size;
        ensure!(total <= PACK_LIMIT, "Pack exceeds 32 GiB");
        validate_payload(&source, &entry.kind, &scratch.0.join(index.to_string()))?;
        let name = payload_name(entry)?;
        manifest.entries.push(PackFile {
            file: format!("payload/{index}/{name}"),
            name,
            title: item.title,
            kind: entry.kind.clone(),
            enabled: entry.enabled,
            size,
            sha256: digest(&source)?,
        });
        sources.push(source);
    }
    // Write alongside the requested destination and publish only a complete ZIP. Never overwrite.
    let temp = destination.with_file_name(format!(".openvi-pack-{}.tmp", stamp()));
    let write: Result<()> = (|| {
        let output = OpenOptions::new().read(true).write(true).create_new(true).open(&temp)?;
        let mut zip = ZipWriter::new(output);
        let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file("manifest.json", options)?;
        zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
        for (source, item) in sources.iter().zip(&manifest.entries) {
            zip.start_file(&item.file, options)?;
            ensure!(
                std::io::copy(&mut fs::File::open(source)?, &mut zip)? == item.size && digest(source)? == item.sha256,
                "Mod changed during export; retry"
            );
        }
        zip.finish()?.sync_all()?;
        // Hard link publishes without replacing a destination created by another process.
        fs::hard_link(&temp, destination)?;
        Ok(())
    })();
    let _ = fs::remove_file(temp);
    write
}
fn install(l: &Layout, prepared: &Prepared, activate: bool) -> Result<Vec<ModEntry>> {
    let _lock = workspace_lock(l)?;
    let conflicts = conflicts(l, prepared)?;
    ensure!(conflicts.is_empty(), "{}", conflicts.join("\n"));
    let mut catalog = catalog(l)?;
    let group_id = format!("pack-{}", stamp());
    let mut added = Vec::new();
    let mut copied = Vec::new();
    let transaction: Result<()> = (|| {
        for (index, item) in prepared.manifest.entries.iter().enumerate() {
            let folder = if item.kind == "texture" { &l.textures } else { &l.stream };
            let target = folder.join("openvi").join(&item.name);
            let entry = ModEntry {
                pack: Some(Membership {
                    id: group_id.clone(),
                    title: prepared.manifest.title.clone(),
                    item_title: item.title.clone(),
                }),
                id: format!("{}-{index}", stamp()),
                name: item.name.clone(),
                relative: target.strip_prefix(&l.root)?.to_owned(),
                kind: item.kind.clone(),
                detail: "Native mod-pack import; restart the game after changes".into(),
                enabled: activate && item.enabled,
                size: item.size,
            };
            let destination = managed(l, &entry)?;
            copy_new(&staged(prepared, index), &destination)?;
            copied.push(destination);
            added.push(entry);
        }
        catalog.entries.extend(added.clone());
        save_catalog(l, &catalog)?;
        Ok(())
    })();
    if transaction.is_err() {
        for path in copied.into_iter().rev() {
            let _ = fs::remove_file(path);
        }
    }
    transaction?;
    Ok(added)
}
#[tauri::command]
pub async fn mod_pack_export(
    app: AppHandle,
    game: PathBuf,
    runner: PathBuf,
    destination: PathBuf,
    title: String,
    items: Vec<ExportItem>,
) -> Result<(), String> {
    command(app, false, move |_| {
        let l = layout(&game, &runner)?;
        let _lock = workspace_lock(&l)?;
        ensure!(
            !destination.starts_with(dunce::canonicalize(&game)?),
            "Save shared packs outside the game folder"
        );
        export(&l, &destination, title, items)
    })
    .await
}
#[tauri::command]
pub async fn mod_pack_inspect(
    app: AppHandle,
    game: PathBuf,
    runner: PathBuf,
    source: PathBuf,
) -> Result<PackInfo, String> {
    command(app, false, move |_| {
        let prepared = prepare(&source)?;
        info(&layout(&game, &runner)?, &prepared)
    })
    .await
}
#[tauri::command]
pub async fn mod_pack_import(
    app: AppHandle,
    game: PathBuf,
    runner: PathBuf,
    source: PathBuf,
    activate: bool,
) -> Result<Environment, String> {
    command(app, true, move |bundle| {
        game_closed()?;
        let prepared = prepare(&source)?;
        let l = layout(&game, &runner)?;
        ensure!(
            inspect(&game, &runner, bundle)?.ready,
            "Set up the runtime in Manage imports first"
        );
        game_closed()?;
        install(&l, &prepared, activate)?;
        inspect(&game, &runner, bundle)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (Scratch, Layout) {
        let scratch = Scratch::new().unwrap();
        let game = scratch.0.join("game");
        fs::create_dir(&game).unwrap();
        let runner = scratch.0.join("runtime/vodka.exe");
        fs::create_dir(runner.parent().unwrap()).unwrap();
        fs::write(&runner, b"fixture").unwrap();
        let l = layout(&game, &runner).unwrap();
        (scratch, l)
    }
    fn native(l: &Layout, name: &str, enabled: bool) -> ModEntry {
        let mut bytes = b"RSC8".to_vec();
        bytes.extend(0x1fb1_u32.to_le_bytes());
        bytes.extend(27_u32.to_le_bytes());
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend([7; 16]);
        let target = l.stream.join("openvi").join(name);
        let entry = ModEntry {
            pack: None,
            id: name.into(),
            name: name.into(),
            relative: target.strip_prefix(&l.root).unwrap().into(),
            kind: "asset".into(),
            detail: "local detail".into(),
            enabled,
            size: bytes.len() as u64,
        };
        let path = managed(l, &entry).unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
        entry
    }
    fn make_pack(l: &Layout, path: &Path) {
        let entries = vec![native(l, "warehouse.zdr", true), native(l, "distant.zdr", false)];
        let items = entries
            .iter()
            .map(|e| ExportItem {
                id: e.id.clone(),
                title: format!("Friendly {}", e.name),
            })
            .collect();
        save_catalog(l, &Catalog { version: 1, entries }).unwrap();
        export(l, path, "Marina Warehouse".into(), items).unwrap();
    }
    #[test]
    fn texture_roundtrip_preserves_native_tiling_and_conflicts_by_key_not_filename() {
        let (source, l) = fixture();
        let mut bytes = vec![0; 512 + 4096];
        bytes[..4].copy_from_slice(b"DGTX");
        for (at, value) in [
            (4, 2_u32),
            (8, 1),
            (12, 4096),
            (16, 0x12345678),
            (24, 3 | (3 << 14)),
            (28, (72 << 3) | (2 << 20) | (2 << 24)),
            (40, 4096),
            (44, 1),
            (48, 4096),
        ] {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        let pool = b"data/ttdb/synthetic.ttpf";
        bytes[176..178].copy_from_slice(&(pool.len() as u16).to_le_bytes());
        bytes[178..178 + pool.len()].copy_from_slice(pool);
        let target = l.textures.join("openvi/artwork.dgtex");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, &bytes).unwrap();
        let entry = ModEntry {
            pack: None,
            id: "art".into(),
            name: "artwork.png".into(),
            relative: target.strip_prefix(&l.root).unwrap().into(),
            kind: "texture".into(),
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
        let archive = source.0.join("textures.ovimod");
        export(
            &l,
            &archive,
            "Marina signs".into(),
            vec![ExportItem {
                id: "art".into(),
                title: "Sign artwork".into(),
            }],
        )
        .unwrap();
        let prepared = prepare(&archive).unwrap();
        let (_target, to) = fixture();
        let added = install(&to, &prepared, true).unwrap();
        assert_eq!(fs::read(managed(&to, &added[0]).unwrap()).unwrap(), bytes);
        let foreign = to.textures.join("foreign/other-name.dgtex");
        fs::create_dir_all(foreign.parent().unwrap()).unwrap();
        fs::write(&foreign, &bytes).unwrap();
        fs::remove_file(managed(&to, &added[0]).unwrap()).unwrap();
        save_catalog(
            &to,
            &Catalog {
                version: 1,
                entries: vec![],
            },
        )
        .unwrap();
        assert_eq!(conflicts(&to, &prepared).unwrap().len(), 1);
    }
    #[test]
    fn native_roundtrip_preserves_bytes_names_titles_states_and_revert_catalog() {
        let (source, l) = fixture();
        let path = source.0.join("marina.ovimod");
        make_pack(&l, &path);
        let before = fs::read(catalog_path(&l)).unwrap();
        let prepared = prepare(&path).unwrap();
        let (_target, to) = fixture();
        assert!(info(&to, &prepared).unwrap().conflicts.is_empty());
        let added = install(&to, &prepared, true).unwrap();
        assert_eq!(added.len(), 2);
        assert!(added[0].enabled);
        assert!(!added[1].enabled);
        assert_eq!(added[0].pack.as_ref().unwrap().id, added[1].pack.as_ref().unwrap().id);
        assert_eq!(added[0].pack.as_ref().unwrap().title, "Marina Warehouse");
        assert_eq!(added[1].pack.as_ref().unwrap().item_title, "Friendly distant.zdr");
        for (old, new) in catalog(&l).unwrap().entries.iter().zip(&added) {
            assert_eq!(
                fs::read(managed(&l, old).unwrap()).unwrap(),
                fs::read(managed(&to, new).unwrap()).unwrap()
            );
        }
        assert_eq!(fs::read(catalog_path(&l)).unwrap(), before);
        assert_eq!(catalog(&to).unwrap().entries.len(), 2);
        assert_eq!(info(&to, &prepared).unwrap().conflicts.len(), 2);
        assert!(install(&to, &prepared, true).is_err());
        assert_eq!(catalog(&to).unwrap().entries.len(), 2);
        assert!(
            export(
                &l,
                &path,
                "Do not overwrite".into(),
                vec![ExportItem {
                    id: "warehouse.zdr".into(),
                    title: "Warehouse".into()
                }]
            )
            .is_err()
        );
    }
    #[test]
    fn catalog_commit_failure_rolls_back_every_payload() {
        let (source, l) = fixture();
        let path = source.0.join("marina.ovimod");
        make_pack(&l, &path);
        let prepared = prepare(&path).unwrap();
        let (_target, to) = fixture();
        fs::create_dir_all(catalog_path(&to).parent().unwrap()).unwrap();
        fs::write(catalog_path(&to).with_extension("json.new"), b"another transaction").unwrap();
        assert!(install(&to, &prepared, true).is_err());
        assert!(files_under(&to.stream).unwrap().is_empty());
        assert!(catalog(&to).unwrap().entries.is_empty());
    }
    fn rewrite(source: &Path, destination: &Path, change: impl FnOnce(&mut serde_json::Value)) {
        let mut source = ZipArchive::new(fs::File::open(source).unwrap()).unwrap();
        let mut manifest: serde_json::Value =
            serde_json::from_reader(source.by_name("manifest.json").unwrap()).unwrap();
        change(&mut manifest);
        let mut zip = ZipWriter::new(fs::File::create(destination).unwrap());
        let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file("manifest.json", options).unwrap();
        zip.write_all(&serde_json::to_vec(&manifest).unwrap()).unwrap();
        for index in 0..source.len() {
            let mut file = source.by_index(index).unwrap();
            let name = file.name().unwrap().into_owned();
            if name != "manifest.json" {
                zip.start_file(name, options).unwrap();
                std::io::copy(&mut file, &mut zip).unwrap();
            }
        }
        zip.finish().unwrap();
    }
    #[test]
    fn rejects_traversal_plugins_wrong_sizes_checksums_and_missing_payloads() {
        let (source, l) = fixture();
        let path = source.0.join("marina.ovimod");
        make_pack(&l, &path);
        for (index, field, value) in [
            (0, "file", serde_json::json!("payload/../outside.zdr")),
            (1, "kind", serde_json::json!("script")),
            (2, "name", serde_json::json!("vise-vfs.asi")),
            (3, "size", serde_json::json!(1024)),
            (4, "sha256", serde_json::json!("0".repeat(64))),
            (5, "file", serde_json::json!("payload/99/warehouse.zdr")),
        ] {
            let changed = source.0.join(format!("invalid-{index}.ovimod"));
            rewrite(&path, &changed, |m| m["entries"][0][field] = value);
            assert!(prepare(&changed).is_err(), "accepted invalid {field}");
        }
        assert_eq!(catalog(&l).unwrap().entries.len(), 2);
    }
    #[test]
    fn foreign_collision_stops_whole_group_and_disabled_install_stays_parked() {
        let (source, l) = fixture();
        let path = source.0.join("marina.ovimod");
        make_pack(&l, &path);
        let prepared = prepare(&path).unwrap();
        let (_target, to) = fixture();
        let foreign = to.stream.join("foreign/warehouse.zdr");
        fs::create_dir_all(foreign.parent().unwrap()).unwrap();
        fs::write(&foreign, b"foreign").unwrap();
        assert!(install(&to, &prepared, true).is_err());
        assert_eq!(fs::read(&foreign).unwrap(), b"foreign");
        assert!(catalog(&to).unwrap().entries.is_empty());
        fs::remove_file(foreign).unwrap();
        let added = install(&to, &prepared, false).unwrap();
        assert!(
            added
                .iter()
                .all(|e| !e.enabled && managed(&to, e).unwrap().extension().unwrap() == "openvi-disabled")
        );
    }
}
