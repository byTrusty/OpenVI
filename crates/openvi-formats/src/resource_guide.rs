//! Content-derived explorer labels. These are display aliases, never native filenames or archive paths.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sixng_core::{
    classify::Kind,
    export::Workspace,
    meta7a::{self, Meta},
    names, pso,
    resource::Resource,
    scan,
};
use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
    sync::{Arc, Mutex, OnceLock},
};

const MODEL: u32 = 0xe59aa857;
const NAME: u32 = 0xe6e17f14;
const MODEL_NAME: u32 = 0x0b939623;
const LINK: u32 = 0xda592d57;
const GROUP: u32 = 0x865400aa;
const PATTERN: u32 = 0x0f93517e;
const PART: u32 = 0x0caef606;
const APPEARANCE: u32 = 0xf14244fd;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Label {
    pub offset: u64,
    pub name: String,
    pub folders: Vec<String>,
    pub description: String,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Guide {
    pub labels: Vec<Label>,
}
#[derive(Default)]
struct Facts {
    offset: u64,
    models: Vec<String>,
    counts: HashMap<u32, usize>,
    names: Vec<u32>,
    light_refs: Vec<u32>,
    asset: Option<u64>,
    handling: bool,
}
#[derive(Default)]
struct Vocabulary {
    names: HashMap<u64, BTreeSet<String>>,
}
impl Vocabulary {
    fn add(&mut self, name: &str) {
        if name.len() < 2
            || name.len() > 255
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_./:-".contains(&b))
        {
            return;
        }
        self.names
            .entry(meta7a::joaat(name) as u64)
            .or_default()
            .insert(name.into());
        self.names
            .entry(meta7a::asset_id(name))
            .or_default()
            .insert(name.into());
    }
    fn candidates(&self, key: u64) -> Vec<String> {
        let mut found = self.names.get(&key).cloned().unwrap_or_default();
        if key <= u32::MAX as u64 {
            for (name, _) in names::all(key as u32) {
                found.insert(name);
            }
        }
        found.into_iter().collect()
    }
    fn resolved(&self, key: u64) -> Option<String> {
        let c = self.candidates(key);
        (c.len() == 1).then(|| c[0].clone())
    }
    fn annotate(&self, key: u64) -> Value {
        let c = self.candidates(key);
        let hash = if key > u32::MAX as u64 {
            format!("0x{key:016x}")
        } else {
            format!("0x{key:08x}")
        };
        match c.len() {
            0 => json!({"unresolvedIdentifier":hash}),
            1 => json!({"name":c[0],"identifier":hash}),
            _ => json!({"identifier":hash,"possibleNames":c}),
        }
    }
}
struct Cached {
    stamp: (u64, u64),
    guide: Guide,
    vocabulary: Arc<Vocabulary>,
}
static CACHE: OnceLock<Mutex<HashMap<String, Arc<Cached>>>> = OnceLock::new();

pub(crate) fn safe_meta(m: &Meta<'_>) -> bool {
    m.structs.len() <= 1024
        && m.blocks.len() <= 4095
        && m.blocks
            .iter()
            .all(|(_, n, p)| *p == usize::MAX || p.checked_add(*n as usize).is_some_and(|end| end <= m.r.sys.len()))
}
fn string(m: &Meta<'_>, at: usize) -> Option<String> {
    let (_, p) = m.ptr(m.r.u64(at))?;
    let data = m.r.sys.get(p..)?;
    let end = data.iter().take(256).position(|b| *b == 0)?;
    let s = std::str::from_utf8(&data[..end]).ok()?;
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))).then(|| s.into())
}
fn facts(m: &Meta<'_>, offset: u64) -> Facts {
    let mut f = Facts {
        offset,
        ..Facts::default()
    };
    if !safe_meta(m) {
        return f;
    }
    for (&h, sd) in &m.structs {
        if m.pso
            && sd.members.iter().any(|f| f.hash == pso::HANDLING_NAME)
            && sd.members.iter().any(|f| f.hash == pso::HANDLING_COMPONENTS)
        {
            f.handling = true;
        }
        let count = m
            .blocks
            .iter()
            .filter(|(t, _, p)| *t == h && *p != usize::MAX)
            .map(|(_, n, _)| *n as usize / (sd.size.max(1) as usize))
            .sum();
        if count > 0 {
            f.counts.insert(h, count);
        }
        if let Some(member) = sd.members.iter().find(|v| v.hash == NAME && v.ty == 0x4a && v.off == 8) {
            for at in m.objects(h) {
                f.names.push(m.r.u32(at + member.off as usize));
            }
        }
    }
    if let Some(sd) = m.structs.get(&MODEL)
        && let Some(member) = sd
            .members
            .iter()
            .find(|v| v.hash == MODEL_NAME && matches!(v.ty, 0x42 | 0x44))
    {
        for at in m.objects(MODEL) {
            if let Some(name) = string(m, at + member.off as usize) {
                f.models.push(name);
            }
        }
    }
    if f.models.len() == 1
        && let Some(sd) = m.structs.get(&LINK)
    {
        for at in m.objects(LINK) {
            for key in [0x37b97719, 0xa7ef3d20, 0xcd638ac6] {
                if let Some(member) = sd.members.iter().find(|v| v.hash == key && v.ty == 0x4a) {
                    let h = m.r.u32(at + member.off as usize);
                    if h != 0 {
                        f.light_refs.push(h);
                    }
                }
            }
        }
    }
    if let Some(at) = m.objects(APPEARANCE).first() {
        f.asset = Some(m.r.u64(at + 8));
    }
    f
}
pub(crate) fn bounded_schema(r: &Resource) -> bool {
    let length = r.sys.len();
    if length < 0x50 || !meta7a::is_meta(r) {
        return false;
    }
    let count = r.u16(0x48) as usize;
    let blocks = r.u16(0x4c) as usize;
    let Some(table) = r.sys_off(r.u64(0x28)) else {
        return false;
    };
    let Some(instances) = r.sys_off(r.u64(0x38)) else {
        return false;
    };
    if count == 0
        || count > 1024
        || table.saturating_add(32 * count) > length
        || instances.saturating_add(16 * blocks) > length
    {
        return false;
    }
    let mut total = 0;
    for i in 0..count {
        let at = table + 32 * i;
        let members = r.u16(at + 30) as usize;
        total += members;
        let Some(pointer) = r.sys_off(r.u64(at + 16)) else {
            if members == 0 {
                continue;
            }
            return false;
        };
        if total > 65536 || pointer.saturating_add(16 * members) > length {
            return false;
        }
    }
    true
}
fn with_meta<T>(archive: &Path, e: &scan::Entry, f: impl FnOnce(&Meta<'_>) -> T) -> Result<T> {
    if e.kind == Kind::Pso {
        let bytes = scan::read_entry(archive, e)?;
        let p = pso::parse(&bytes).context("PSO metadata could not be decoded")?;
        let m = p.meta();
        ensure!(safe_meta(&m), "Metadata bounds are invalid");
        Ok(f(&m))
    } else {
        let r = Resource::load_sys(archive, e)?;
        ensure!(bounded_schema(&r), "Native metadata schema bounds are invalid");
        let m = Meta::parse(&r).context("Native metadata could not be decoded")?;
        ensure!(safe_meta(&m), "Metadata bounds are invalid");
        Ok(f(&m))
    }
}
fn metadata(e: &scan::Entry) -> bool {
    e.kind == Kind::Pso || e.kind == Kind::Resource && e.sub == "7a"
}

fn cached(archive: &Path, id: &str, work: &Path) -> Result<Arc<Cached>> {
    let _workspace = Workspace::new(archive.parent().unwrap_or(archive), work);
    let index = scan::load_index(&scan::index_path(&work.join("index"), id))?;
    ensure!(
        crate::metadata_names::archive_matches(archive, &index),
        "Archive changed; reopen it before organizing resources"
    );
    let key = format!("{}|{}", work.display(), archive.display());
    let stamp = (index.size, index.mtime);
    if let Some(value) = CACHE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(&key)
        .filter(|v| v.stamp == stamp)
    {
        return Ok(Arc::clone(value));
    }
    let mut vocabulary = Vocabulary::default();
    let mut model_names = BTreeSet::new();
    // Recovered strings are candidates, never guessed from neighbouring archive offsets.
    for source in ["packs.rpf", "levels.rpf"] {
        if let Ok(ix) = scan::load_index(&scan::index_path(&work.join("index"), source)) {
            for e in &ix.entries {
                if let Some(n) = &e.name {
                    vocabulary.add(n);
                    vocabulary.add(n.strip_suffix("_hi").or_else(|| n.strip_suffix("_mid")).unwrap_or(n));
                }
            }
        }
    }
    for e in &index.entries {
        if let Some(n) = &e.name {
            vocabulary.add(n);
        }
    }
    let mut all = Vec::new();
    for e in index
        .entries
        .iter()
        .filter(|e| metadata(e) && e.usize <= 40 * 1024 * 1024)
    {
        if let Ok(f) = with_meta(archive, e, |m| facts(m, e.off)) {
            for n in &f.models {
                vocabulary.add(n);
                model_names.insert(n.clone());
            }
            all.push(f);
        }
    }
    let mut light_owners: HashMap<u32, BTreeSet<String>> = HashMap::new();
    for f in &all {
        if f.models.len() == 1 {
            for h in &f.light_refs {
                light_owners.entry(*h).or_default().insert(f.models[0].clone());
            }
        }
    }
    let assets: HashMap<_, _> = model_names.iter().map(|n| (meta7a::asset_id(n), n.clone())).collect();
    let mut labels = Vec::new();
    let label = |f: &Facts, name: &str, folders: Vec<String>, description: &str| Label {
        offset: f.offset,
        name: name.into(),
        folders,
        description: description.into(),
    };
    for f in &all {
        let n = f.counts.get(&MODEL).copied().unwrap_or(0);
        let entry = if n > 1 {
            Some(label(
                f,
                "vehicles.data",
                vec!["Vehicles".into(), "Data".into()],
                "Vehicle definitions, configurations, parts and light links",
            ))
        } else if f.models.len() == 1 {
            Some(label(
                f,
                "vehicle-info.data",
                vec!["Vehicles".into(), f.models[0].clone(), "Data".into()],
                "Vehicle-specific configuration and parts",
            ))
        } else if let Some(owner) = f.asset.and_then(|a| assets.get(&a)) {
            Some(label(
                f,
                "appearance.data",
                vec!["Vehicles".into(), owner.clone(), "Data".into()],
                "Paint, material palettes and appearance selections",
            ))
        } else if f.handling {
            Some(label(
                f,
                "handling.data",
                vec!["Vehicles".into(), "Data".into()],
                "Vehicle handling and physics records",
            ))
        } else if f.counts.get(&GROUP).copied().unwrap_or(0) > 100 && f.counts.get(&PATTERN).copied().unwrap_or(0) > 100
        {
            Some(label(
                f,
                "common-vehicle.data",
                vec!["Vehicles".into(), "Data".into()],
                "Shared vehicle parts, lamps and operating patterns",
            ))
        } else {
            let owners: BTreeSet<_> = f
                .names
                .iter()
                .filter_map(|h| light_owners.get(h))
                .flatten()
                .cloned()
                .collect();
            if owners.len() == 1 {
                Some(label(
                    f,
                    "lights.data",
                    vec!["Vehicles".into(), owners.iter().next().unwrap().clone(), "Data".into()],
                    "Vehicle-specific light settings",
                ))
            } else {
                None
            }
        };
        if let Some(l) = entry {
            labels.push(l);
        }
    }
    // Handling sources are explicitly recorded by the parsed handling catalog.
    if let Ok(bytes) = std::fs::read(work.join("catalog/pso/handling.json"))
        && let Ok(v) = serde_json::from_slice::<Value>(&bytes)
    {
        for row in v["records"].as_array().into_iter().flatten() {
            let Some(source) = row["file"].as_str() else { continue };
            let Some((a, o)) = source.rsplit_once('@') else {
                continue;
            };
            if a == id
                && let Ok(off) = u64::from_str_radix(o, 16)
                && index.entries.iter().any(|e| e.off == off && e.kind == Kind::Pso)
                && !labels.iter().any(|l| l.offset == off)
            {
                labels.push(Label {
                    offset: off,
                    name: "handling.data".into(),
                    folders: vec!["Vehicles".into(), "Data".into()],
                    description: "Vehicle handling and physics records".into(),
                });
            }
        }
    }
    let mut models: Vec<_> = model_names.into_iter().collect();
    models.sort_by_key(|n| std::cmp::Reverse(n.len()));
    for e in &index.entries {
        if labels.iter().any(|l| l.offset == e.off) {
            continue;
        }
        if let Some(name) = &e.name {
            let owner = models
                .iter()
                .find(|m| name == m.as_str() || name.strip_prefix(m.as_str()).is_some_and(|r| r.starts_with('_')));
            if let Some(owner) = owner {
                let folder = match e.kind {
                    Kind::Pso => "Data",
                    _ if e.sub == "7a" => "Data",
                    _ => "Models",
                };
                labels.push(Label {
                    offset: e.off,
                    name: name.clone(),
                    folders: vec!["Vehicles".into(), owner.clone(), folder.into()],
                    description: "Identified by its embedded vehicle/model name".into(),
                });
            }
        }
    }
    let result = Arc::new(Cached {
        stamp,
        guide: Guide { labels },
        vocabulary: Arc::new(vocabulary),
    });
    CACHE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(key, Arc::clone(&result));
    Ok(result)
}
pub fn archive_guide(archive: &Path, id: &str, work: &Path) -> Result<Guide> {
    Ok(cached(archive, id, work)?.guide.clone())
}

fn handling_type(m: &Meta<'_>, h: u32) -> bool {
    m.structs.get(&h).is_some_and(|s| {
        s.members.iter().any(|f| f.hash == pso::HANDLING_NAME)
            && s.members.iter().any(|f| f.hash == pso::HANDLING_COMPONENTS)
    })
}
fn type_label(h: u32) -> String {
    type_label_with_names(h, true)
}
fn type_label_with_names(h: u32, suggestions: bool) -> String {
    match h {
        MODEL => "Vehicle definitions",
        0x51019114 => "Vehicle configurations",
        0xfc1c7000 => "Vehicle variations",
        PART => "Parts and modifications",
        0x77f2b89e => "Part models",
        LINK => "Light links",
        GROUP => "Lamp groups",
        PATTERN => "Operating light patterns",
        0x17d70f63 => "Bone intensity settings",
        0xb07176ab => "Appearance palettes",
        0x825d57ab => "Material palette entries",
        0xfe88b23d => "Component tints",
        APPEARANCE => "Appearance definitions",
        _ => {
            return meta7a::struct_name(h)
                .map(str::to_owned)
                .or_else(|| crate::community_names::lookup(h, "struct", suggestions).map(|n| n.label()))
                .unwrap_or_else(|| format!("Other records ({h:08x})"));
        }
    }
    .into()
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordKind {
    kind: String,
    label: String,
    count: usize,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    index: usize,
    title: String,
    identifier: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    kinds: Vec<RecordKind>,
    kind: String,
    records: Vec<Record>,
    total: usize,
    more: bool,
}
fn record_title(m: &Meta<'_>, h: u32, at: usize, v: &Vocabulary, index: usize) -> (String, String) {
    if h == MODEL
        && let Some(field) = m.structs[&h].members.iter().find(|f| f.hash == MODEL_NAME)
        && let Some(name) = string(m, at + field.off as usize)
    {
        return (name, String::new());
    }
    let field = m.structs[&h]
        .members
        .iter()
        .find(|f| [NAME, pso::HANDLING_NAME].contains(&f.hash) && matches!(f.ty, 0x4a | 0x17));
    let key = field.map(|f| {
        if f.ty == 0x17 {
            m.r.u64(at + f.off as usize)
        } else {
            m.r.u32(at + f.off as usize) as u64
        }
    });
    let identifier = key.map(|k| format!("0x{k:08x}")).unwrap_or_default();
    (
        key.and_then(|k| v.resolved(k))
            .unwrap_or_else(|| format!("{} {}", type_label(h), index + 1)),
        identifier,
    )
}
pub fn records(
    archive: &Path,
    id: &str,
    work: &Path,
    offset: u64,
    kind: Option<u32>,
    query: &str,
    start: usize,
) -> Result<Page> {
    let cache = cached(archive, id, work)?;
    let e = crate::cached_entry(id, &work.join("index"), offset)?;
    with_meta(archive, &e, |m| {
        let mut kinds: Vec<_> = m
            .structs
            .iter()
            .filter_map(|(&h, sd)| {
                let count = m.objects(h).len();
                (count > 0 && h > 0xffff && !sd.members.is_empty()).then(|| RecordKind {
                    kind: format!("{h:08x}"),
                    label: if handling_type(m, h) {
                        "Vehicle handling".into()
                    } else {
                        type_label(h)
                    },
                    count,
                })
            })
            .collect();
        kinds.sort_by_key(|k| {
            (
                k.label != "Vehicle handling",
                k.label.starts_with("Other"),
                k.label.clone(),
            )
        });
        if let Some(i) = kinds.iter().position(|k| k.kind == format!("{MODEL:08x}")) {
            let model = kinds.remove(i);
            kinds.insert(0, model);
        }
        let h = kind
            .filter(|h| kinds.iter().any(|k| k.kind == format!("{h:08x}")))
            .or_else(|| kinds.first().and_then(|k| u32::from_str_radix(&k.kind, 16).ok()))
            .unwrap_or(0);
        let q = query.trim().to_lowercase();
        let mut matched = Vec::new();
        for (i, at) in m.objects(h).into_iter().enumerate() {
            let (title, identifier) = record_title(m, h, at, &cache.vocabulary, i);
            if q.is_empty() || title.to_lowercase().contains(&q) || identifier.to_lowercase().contains(&q) {
                matched.push(Record {
                    index: i,
                    title,
                    identifier,
                });
            }
        }
        let total = matched.len();
        let records = matched.into_iter().skip(start).take(200).collect();
        Page {
            kinds,
            kind: format!("{h:08x}"),
            records,
            total,
            more: start.saturating_add(200) < total,
        }
    })
}
#[derive(Default)]
struct ResolutionStats {
    named: BTreeSet<(u32, u32)>,
    unresolved: BTreeSet<(u32, u32)>,
    suggested: BTreeSet<(u32, u32)>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordPreview {
    pub text: String,
    pub named_fields: usize,
    pub unresolved_fields: usize,
    pub suggested_fields: usize,
}
#[cfg(test)]
fn decorate(m: &Meta<'_>, v: Value, names: &Vocabulary, depth: usize) -> Value {
    decorate_display(m, v, names, depth, true, &mut ResolutionStats::default())
}
fn decorate_display(
    m: &Meta<'_>,
    v: Value,
    names: &Vocabulary,
    depth: usize,
    suggestions: bool,
    stats: &mut ResolutionStats,
) -> Value {
    if depth > 32 {
        return v;
    }
    match v {
        Value::Array(a) => Value::Array(
            a.into_iter()
                .map(|v| decorate_display(m, v, names, depth + 1, suggestions, stats))
                .collect(),
        ),
        Value::Object(mut fields) => {
            let h = fields
                .get("_struct")
                .and_then(Value::as_str)
                .and_then(|s| u32::from_str_radix(s, 16).ok());
            let mut out = serde_json::Map::new();
            for (key, val) in std::mem::take(&mut fields) {
                if key == "_struct" {
                    out.insert(
                        "Record type".into(),
                        h.map(|h| json!({"name":if handling_type(m,h){"Vehicle handling".into()}else{type_label_with_names(h,suggestions)},"identifier":format!("0x{h:08x}")}))
                            .unwrap_or(val),
                    );
                    continue;
                }
                let member = h
                    .and_then(|h| m.structs.get(&h))
                    .and_then(|s| s.members.iter().find(|f| meta7a::field_name(f.hash) == key));
                let hash_value = |v: Value| v.as_u64().map(|n| names.annotate(n)).unwrap_or(v);
                let val = if let Some(f) = member {
                    if h == Some(0xba860a07) && f.hash == 0x079baba7 {
                        val.as_str()
                            .and_then(|s| u64::from_str_radix(s, 16).ok())
                            .map(|n| names.annotate(n as u32 as u64))
                            .unwrap_or(val)
                    } else if f.ty == 0x4a {
                        hash_value(val)
                    } else if matches!(f.ty, 0x52 | 0x5c)
                        && h.and_then(|h| m.structs.get(&h))
                            .and_then(|s| s.members.get(f.reference as usize))
                            .is_some_and(|e| e.ty == 0x4a)
                    {
                        match val {
                            Value::Array(a) => Value::Array(a.into_iter().map(hash_value).collect()),
                            v => v,
                        }
                    } else if f.ty == 0x17 {
                        if let Some(k) = val
                            .as_str()
                            .and_then(|s| u64::from_str_radix(s, 16).ok())
                            .filter(|k| !names.candidates(*k).is_empty())
                        {
                            names.annotate(k)
                        } else {
                            decorate_display(m, val, names, depth + 1, suggestions, stats)
                        }
                    } else {
                        decorate_display(m, val, names, depth + 1, suggestions, stats)
                    }
                } else {
                    decorate_display(m, val, names, depth + 1, suggestions, stats)
                };
                let hash = member
                    .map(|f| f.hash)
                    .or_else(|| (key.len() == 8).then(|| u32::from_str_radix(&key, 16).ok()).flatten());
                let unknown = key.len() == 8 && u32::from_str_radix(&key, 16).is_ok();
                let candidate = hash
                    .filter(|_| unknown)
                    .and_then(|h| crate::community_names::lookup(h, "field", suggestions));
                let label = if member.is_some_and(|f| f.hash == pso::HANDLING_NAME) {
                    "HandlingName".into()
                } else if let Some(name) = candidate {
                    name.label()
                } else if unknown {
                    format!("Unresolved field [{key}]")
                } else {
                    key
                };
                if let Some(hash) = hash {
                    let identity = (h.unwrap_or(0), hash);
                    if label.starts_with("Unresolved field [") {
                        stats.unresolved.insert(identity);
                    } else {
                        stats.named.insert(identity);
                    }
                    if candidate.is_some_and(|c| c.suggested()) {
                        stats.suggested.insert(identity);
                    }
                }
                out.insert(label, val);
            }
            Value::Object(out)
        }
        v => v,
    }
}
pub fn record(
    archive: &Path,
    id: &str,
    work: &Path,
    offset: u64,
    kind: u32,
    index: usize,
    readable: bool,
) -> Result<String> {
    Ok(record_with_names(archive, id, work, offset, kind, index, readable, true)?.text)
}
#[allow(clippy::too_many_arguments)]
pub fn record_with_names(
    archive: &Path,
    id: &str,
    work: &Path,
    offset: u64,
    kind: u32,
    index: usize,
    readable: bool,
    suggestions: bool,
) -> Result<RecordPreview> {
    let cache = cached(archive, id, work)?;
    let e = crate::cached_entry(id, &work.join("index"), offset)?;
    with_meta(archive, &e, |m| -> Result<RecordPreview> {
        let at = *m.objects(kind).get(index).context("This record no longer exists")?;
        let mut value = m.object(kind, at, 0).context("This record could not be decoded")?;
        // Resolve the native model string that the generic reader exposes as opaque bytes.
        if kind == MODEL
            && let Some(f) = m.structs[&kind].members.iter().find(|f| f.hash == MODEL_NAME)
            && let Some(s) = string(m, at + f.off as usize)
        {
            value["modelName"] = json!(s);
        }
        let mut stats = ResolutionStats::default();
        if readable {
            value = decorate_display(m, value, &cache.vocabulary, 0, suggestions, &mut stats);
        }
        Ok(RecordPreview {
            text: serde_json::to_string_pretty(&value)?,
            named_fields: stats.named.len(),
            unresolved_fields: stats.unresolved.len(),
            suggested_fields: stats.suggested.len(),
        })
    })?
}

/// Decode an actual imported record using the same honest labels as the archive browser.
pub(crate) fn imported_record_value(m: &Meta<'_>, kind: u32, at: usize) -> Result<Value> {
    let mut vocabulary = Vocabulary::default();
    for name in [
        "buffalo6",
        "gauntlet4",
        "boot",
        "boot_mesh",
        "boot_latch",
        "boot_breakin",
        "taillight_l",
        "taillight_r",
        "taillight_l_glass",
        "taillight_r_glass",
        "indicator_lr",
        "indicator_rr",
        "reversinglight_l",
        "reversinglight_r",
        "brakelight_m",
    ] {
        vocabulary.add(name);
    }
    if let Some(schema) = m.structs.get(&MODEL)
        && let Some(field) = schema.members.iter().find(|f| f.hash == MODEL_NAME)
    {
        for pos in m.objects(MODEL) {
            if let Some(name) = string(m, pos + field.off as usize) {
                vocabulary.add(&name);
            }
        }
    }
    let value = m.object(kind, at, 0).context("Imported record could not be decoded")?;
    Ok(decorate_display(
        m,
        value,
        &vocabulary,
        0,
        true,
        &mut ResolutionStats::default(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn field_names_are_rendered_with_honest_coverage_and_physical_values_unchanged() {
        use sixng_core::meta7a::{Member, StructDef};
        let r = Resource {
            sys: vec![],
            gfx: vec![],
            gfx_base: 0,
        };
        let h = 0xb4e0f8b0;
        let sd = StructDef {
            hash: h,
            size: 16,
            members: vec![
                Member {
                    hash: 0x29c2d5d0,
                    off: 0,
                    ty: 1,
                    sub: 0,
                    reference: 0,
                    extra: 0,
                },
                Member {
                    hash: names::joaat_exact("fMass"),
                    off: 4,
                    ty: 0x21,
                    sub: 0,
                    reference: 0,
                    extra: 0,
                },
                Member {
                    hash: 0x534fbfc9,
                    off: 8,
                    ty: 0x21,
                    sub: 0,
                    reference: 0,
                    extra: 0,
                },
            ],
        };
        let m = Meta {
            r: &r,
            pso: false,
            blocks: vec![],
            structs: HashMap::from([(h, sd)]),
        };
        let input = json!({"_struct":"b4e0f8b0","29c2d5d0":false,"fMass":1880.0,"534fbfc9":7.0});
        let mut stats = ResolutionStats::default();
        let output = decorate_display(
            &m,
            json!([input.clone(), input.clone()]),
            &Vocabulary::default(),
            0,
            true,
            &mut stats,
        );
        assert_eq!(output[0]["bIsBonnet ~"], false);
        assert_eq!(output[0]["fMass"], 1880.0);
        assert_eq!(output[0]["Unresolved field [534fbfc9]"], 7.0);
        assert_eq!(output[0]["Record type"]["name"], "ChassisHandlingData ~");
        assert_eq!(
            (stats.named.len(), stats.unresolved.len(), stats.suggested.len()),
            (2, 1, 1)
        );
        let mut stats = ResolutionStats::default();
        let output = decorate_display(&m, input, &Vocabulary::default(), 0, false, &mut stats);
        assert!(output.get("bIsBonnet ~").is_none());
        assert_eq!(output["Unresolved field [29c2d5d0]"], false);
        assert_eq!(
            (stats.named.len(), stats.unresolved.len(), stats.suggested.len()),
            (1, 2, 0)
        );
    }
    #[test]
    fn collisions_remain_candidates_not_false_names() {
        let mut v = Vocabulary::default();
        v.names.insert(7, BTreeSet::from(["first".into(), "second".into()]));
        assert!(v.resolved(7).is_none());
        assert_eq!(v.annotate(7)["possibleNames"].as_array().unwrap().len(), 2);
    }
    #[test]
    fn values_are_not_resolved_without_a_hash_typed_member() {
        let r = Resource {
            sys: vec![],
            gfx: vec![],
            gfx_base: 0,
        };
        let m = Meta {
            r: &r,
            pso: false,
            blocks: vec![],
            structs: HashMap::new(),
        };
        let mut v = Vocabulary::default();
        v.names.insert(100, BTreeSet::from(["car".into()]));
        assert_eq!(
            decorate(&m, json!({"speed":100,"flags":"00000064"}), &v, 0),
            json!({"speed":100,"flags":"00000064"})
        );
    }
}
