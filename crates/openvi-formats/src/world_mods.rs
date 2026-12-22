//! Read-only enabled imports layered over existing map placements. State lives only for a map session.
use crate::mod_preview::{self as preview, Choice};
use anyhow::{Context, Result};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

#[derive(Clone, PartialEq, Eq)]
struct FileStamp {
    path: PathBuf,
    length: u64,
    modified: u128,
}
impl FileStamp {
    fn read(path: &Path) -> Result<Self> {
        let meta = std::fs::metadata(path)?;
        Ok(Self {
            path: path.into(),
            length: meta.len(),
            modified: meta.modified()?.duration_since(std::time::UNIX_EPOCH)?.as_nanos(),
        })
    }
}
#[derive(Clone)]
struct Replacement {
    file: FileStamp,
    choice: Choice,
}
#[derive(Clone, Default)]
pub struct Snapshot {
    assets: BTreeMap<String, Replacement>,
    textures: BTreeMap<u64, FileStamp>,
    warnings: Vec<String>,
}
impl Snapshot {
    pub fn read(assets: &[PathBuf], textures: &[PathBuf]) -> Self {
        let mut result = Self::default();
        for path in assets {
            let read = || -> Result<Vec<(String, Replacement)>> {
                let file = FileStamp::read(path)?;
                let r = preview::resource(path)?;
                let choices = preview::choices(&r)?;
                let mut members = BTreeMap::<String, Choice>::new();
                for choice in choices {
                    let name = choice
                        .member
                        .clone()
                        .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned())
                        .to_lowercase();
                    if members.get(&name).is_none_or(|old| choice.lod < old.lod) {
                        members.insert(name, choice);
                    }
                }
                Ok(members
                    .into_iter()
                    .map(|(name, choice)| {
                        (
                            name,
                            Replacement {
                                file: file.clone(),
                                choice,
                            },
                        )
                    })
                    .collect())
            };
            match read() {
                Ok(models) => {
                    for (name, model) in models {
                        result.assets.entry(name).or_insert(model);
                    }
                }
                Err(error) => result.warnings.push(format!(
                    "{}: no map model preview ({error:#})",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )),
            }
        }
        for path in textures {
            let read = || -> Result<(u64, FileStamp)> {
                use std::io::Read;
                let mut head = [0; 24];
                std::fs::File::open(path)?.read_exact(&mut head)?;
                anyhow::ensure!(&head[..4] == b"DGTX", "Not an imported texture");
                Ok((u64::from_le_bytes(head[16..24].try_into()?), FileStamp::read(path)?))
            };
            match read() {
                Ok((hash, file)) => {
                    result.textures.insert(hash, file);
                }
                Err(error) => result.warnings.push(format!("{}: {error:#}", path.display())),
            }
        }
        result
    }
    fn changed_assets(&self, other: &Self) -> BTreeSet<String> {
        self.assets
            .keys()
            .chain(other.assets.keys())
            .filter(|key| self.assets.get(*key).map(|a| &a.file) != other.assets.get(*key).map(|a| &a.file))
            .cloned()
            .collect()
    }
    fn changed_textures(&self, other: &Self) -> BTreeSet<u64> {
        self.textures
            .keys()
            .chain(other.textures.keys())
            .filter(|key| self.textures.get(*key) != other.textures.get(*key))
            .copied()
            .collect()
    }
    pub(crate) fn affects(&self, name: &str, textures: &BTreeSet<u64>) -> bool {
        self.assets.contains_key(&name.to_lowercase()) || textures.iter().any(|key| self.textures.contains_key(key))
    }
    fn preview(
        &self,
        game: &Path,
        work: &Path,
        entry: &sixng_core::scan::Entry,
        out: &Path,
        hashes: &BTreeSet<u64>,
    ) -> Result<PathBuf> {
        let name = entry.name.as_deref().unwrap_or_default();
        let member = entry.id.split_once('#').map(|(_, member)| member);
        let original = crate::model::model_member_glb(game, work, crate::map::MAP_ARCHIVE, entry.off, member)?;
        let file = if let Some(replacement) = self.assets.get(&name.to_lowercase()) {
            preview::native_model(game, work, &replacement.file.path, &replacement.choice, out)
                .with_context(|| format!("Preparing imported map model {name}"))?
                .0
        } else {
            copy_original(&original, work, out).with_context(|| format!("Preparing map texture overlay for {name}"))?
        };
        let textures = self
            .textures
            .iter()
            .filter(|(hash, _)| hashes.contains(hash))
            .map(|(_, stamp)| preview::texture(&stamp.path, &out.join("textures")))
            .collect::<Result<Vec<_>>>()?;
        preview::overlay(&original, &file, &textures)?;
        Ok(file)
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn bake(
        &self,
        game: &Path,
        work: &Path,
        scope: &Path,
        entry: &sixng_core::scan::Entry,
        out: &Path,
        far: bool,
        hashes: &BTreeSet<u64>,
    ) -> Result<Vec<u8>> {
        let file = self.preview(game, work, entry, out, hashes)?;
        Ok(crate::bake::model(game, scope, &file, far)?.unwrap_or_default())
    }
    /// Apply the same imports to the Map's optional bounded-area assembly.
    pub fn area(&self, game: &Path, work: &Path, mut area: crate::area::Area) -> Result<crate::area::Area> {
        if self.assets.is_empty() && self.textures.is_empty() {
            return Ok(area);
        }
        let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(&area.manifest)?)?;
        let shelf = crate::shelf::Shelf::load(&work.join("index"))?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let folder = work.join("areas").join(format!("mods-{nonce}"));
        let mut known = BTreeMap::<String, Option<PathBuf>>::new();
        for model in manifest["models"].as_array_mut().into_iter().flatten() {
            let Some(name) = model["name"].as_str().map(str::to_owned) else {
                continue;
            };
            if !known.contains_key(&name) {
                let changed = if let Some(found) = crate::model::find_model(&work.join("index"), &name)? {
                    let mut id = format!("{}@{:x}", crate::map::MAP_ARCHIVE, found.offset);
                    if let Some(member) = found.member {
                        id.push('#');
                        id.push_str(&member);
                    }
                    if let Some(entry) = shelf.key(&id).and_then(|key| shelf.entry(key)) {
                        let glb = Path::new(model["glb"].as_str().unwrap_or_default());
                        let refs = references(glb)?;
                        if self.affects(&name, &refs) {
                            Some(self.preview(
                                game,
                                work,
                                &entry,
                                &folder.join(format!("model-{}", known.len())),
                                &refs,
                            )?)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                known.insert(name.clone(), changed);
            }
            if let Some(Some(path)) = known.get(&name) {
                model["glb"] = serde_json::json!(path);
            }
        }
        if known.values().any(Option::is_some) {
            std::fs::create_dir_all(&folder)?;
            area.manifest = folder.join("area.weapon.json");
            std::fs::write(&area.manifest, serde_json::to_vec(&manifest)?)?;
        }
        Ok(area)
    }
}
/// A texture-only override still needs its own complete portable model package.
fn copy_original(original: &Path, work: &Path, out: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(out).context("Creating isolated map preview folder")?;
    crate::model_package::copy_model(original, work, &out.join("model"))
}

#[derive(Default)]
struct Binding {
    name: String,
    textures: Option<BTreeSet<u64>>,
}
#[derive(Default)]
struct View {
    closed: bool,
    snapshot: Arc<Snapshot>,
    bindings: HashMap<u64, Binding>,
}
fn views() -> &'static Mutex<HashMap<PathBuf, View>> {
    static VIEWS: OnceLock<Mutex<HashMap<PathBuf, View>>> = OnceLock::new();
    VIEWS.get_or_init(Default::default)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub changed: Vec<u64>,
    pub models: usize,
    pub textures: usize,
    pub warnings: Vec<String>,
}
pub fn configure(scope: &Path, next: Snapshot) -> Update {
    let mut views = views().lock().unwrap_or_else(|p| p.into_inner());
    let view = views.entry(scope.into()).or_default();
    if view.closed {
        return Update {
            changed: Vec::new(),
            models: 0,
            textures: 0,
            warnings: vec!["Map preview has closed".into()],
        };
    }
    let assets = view.snapshot.changed_assets(&next);
    let textures = view.snapshot.changed_textures(&next);
    let changed = if assets.is_empty() && textures.is_empty() {
        Vec::new()
    } else {
        view.bindings
            .iter()
            .filter(|(_, binding)| {
                assets.contains(&binding.name.to_lowercase())
                    || binding
                        .textures
                        .as_ref()
                        .is_none_or(|refs| !refs.is_disjoint(&textures))
            })
            .map(|(key, _)| *key)
            .collect()
    };
    let update = Update {
        changed,
        models: next.assets.len(),
        textures: next.textures.len(),
        warnings: next.warnings.clone(),
    };
    view.snapshot = Arc::new(next);
    update
}
pub(crate) fn current(scope: &Path) -> Arc<Snapshot> {
    views()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(scope)
        .map(|view| Arc::clone(&view.snapshot))
        .unwrap_or_default()
}
pub(crate) fn register(scope: &Path, key: u64, name: String, textures: Option<BTreeSet<u64>>) {
    if let Some(view) = views().lock().unwrap_or_else(|p| p.into_inner()).get_mut(scope) {
        if view.closed {
            return;
        }
        view.bindings.insert(key, Binding { name, textures });
    }
}
pub fn release(scope: &Path) {
    // Keep only a tiny closed-session marker so late requests cannot revive its assets.
    views().lock().unwrap_or_else(|p| p.into_inner()).insert(
        scope.into(),
        View {
            closed: true,
            ..View::default()
        },
    );
}

/// Shader references already present in the geometry export; no full-archive scan is needed.
pub(crate) fn references(glb: &Path) -> Result<BTreeSet<u64>> {
    let doc = crate::model_group::read(glb)?.0;
    Ok(doc["materials"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|m| m["extras"]["textures"].as_array().into_iter().flatten())
        .filter_map(|t| t["hash64"].as_str().and_then(|s| u64::from_str_radix(s, 16).ok()))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn texture_only_preview_can_be_rebuilt_after_scratch_cleanup_without_changing_originals() {
        let root = std::env::temp_dir().join(format!("openvi-texture-only-map-{}", std::process::id()));
        let source_folder = root.join("original");
        std::fs::create_dir_all(&source_folder).unwrap();
        let source = source_folder.join("model.glb");
        crate::model_group::write(
            &source,
            &serde_json::json!({"asset":{"version":"2.0"},"images":[{"uri":"atlas.png"}],"buffers":[{"byteLength":4}]}),
            &[1, 2, 3, 4],
        )
        .unwrap();
        let image = source_folder.join("atlas.png");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 10, 10, 255]))
            .save(&image)
            .unwrap();
        let original = std::fs::read(&source).unwrap();
        let original_image = std::fs::read(&image).unwrap();
        let out = root.join("scratch/overlay");
        for _ in 0..2 {
            let file = copy_original(&source, &root, &out).unwrap();
            let (doc, bytes) = crate::model_group::read(&file).unwrap();
            assert_eq!(bytes, [1, 2, 3, 4]);
            let copied_image = file.parent().unwrap().join(doc["images"][0]["uri"].as_str().unwrap());
            assert_eq!(std::fs::read(copied_image).unwrap(), original_image);
            std::fs::remove_dir_all(&out).unwrap();
        }
        assert_eq!(std::fs::read(&source).unwrap(), original);
        assert_eq!(std::fs::read(image).unwrap(), original_image);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn texture_changes_only_invalidate_dependent_or_inflight_models_and_release_session() {
        let scope = std::env::temp_dir().join(format!("openvi-world-mods-{}", std::process::id()));
        configure(&scope, Snapshot::default());
        register(&scope, 1, "wall".into(), Some(BTreeSet::from([10])));
        register(&scope, 2, "tree".into(), Some(BTreeSet::from([20])));
        register(&scope, 3, "pending".into(), None);
        let stamp = FileStamp {
            path: "art.dgtex".into(),
            length: 512,
            modified: 1,
        };
        let mut snapshot = Snapshot::default();
        snapshot.textures.insert(10, stamp);
        let update = configure(&scope, snapshot.clone());
        assert_eq!(
            update.changed.into_iter().collect::<BTreeSet<_>>(),
            BTreeSet::from([1, 3])
        );
        assert!(configure(&scope, snapshot).changed.is_empty());
        assert_eq!(
            configure(&scope, Snapshot::default())
                .changed
                .into_iter()
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([1, 3])
        );
        release(&scope);
        register(&scope, 4, "late".into(), None);
        assert!(configure(&scope, Snapshot::default()).changed.is_empty());
        release(&scope);
    }
}
