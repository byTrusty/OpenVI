//! Models of the world made ready for the GPU: the vertices of each as one block of bytes, and its colour textures as
//! compressed blocks, so the view uploads them as they are. Intermediate exports are disposable; textures wait in
//! a bounded memory queue until uploaded, rather than being saved to disk.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use sixng_core::texture::Fmt;
use sixng_core::ttpf;

use crate::blocks::{self, Block};

/// Sides of the textures baked.
pub const SIDES: [u32; 3] = [128, 256, 512];

/// Bytes of a vertex: position (3 f32), normal (3 i8 and one spare), texture coordinates (2 f32), colour (4 u8).
pub const VERTEX_BYTES: usize = 28;

/// How a part is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Kind {
    Opaque = 0,
    /// Drawn where the alpha of its texture is enough.
    Cut = 1,
    Glass = 2,
    /// The second colour layer of an opaque native material, composited after its base.
    Layer = 3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    colour: [u8; 4],
}

/// The triangles of a model that share a texture and a way of being drawn.
struct Part {
    kind: Kind,
    both_sides: bool,
    /// Key of its texture; 0 for none.
    texture: u64,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

const PENDING_LIMIT: usize = 128 * 1024 * 1024;

#[derive(Default)]
struct Textures {
    pending: HashMap<u64, Vec<u8>>,
    delivered: HashSet<u64>,
    bytes: usize,
}

fn textures() -> &'static Mutex<HashMap<PathBuf, Textures>> {
    static TEXTURES: OnceLock<Mutex<HashMap<PathBuf, Textures>>> = OnceLock::new();
    TEXTURES.get_or_init(Default::default)
}

/// Start a fresh map view; no baked meshes or textures survive reopening it.
pub fn reset(work_dir: &Path) {
    textures()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(work_dir.to_path_buf(), Textures::default());
}

/// Drop a closed view's pending uploads. Late model requests cannot recreate it.
pub fn release(work_dir: &Path) {
    textures()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(work_dir);
}

fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Consume a queued texture after sending it to the map's GPU uploader.
pub fn texture(work_dir: &Path, key: u64) -> Result<Vec<u8>> {
    let mut held = textures().lock().unwrap_or_else(|poison| poison.into_inner());
    let queue = held.get_mut(work_dir).context("Map texture upload queue is closed")?;
    let bytes = queue
        .pending
        .remove(&key)
        .with_context(|| format!("no queued texture {key:016x}"))?;
    queue.bytes -= bytes.len();
    queue.delivered.insert(key);
    Ok(bytes)
}

/// The model in the GLB at glb, baked without saving another mesh copy.
pub fn model(game_root: &Path, work_dir: &Path, glb: &Path, far: bool) -> Result<Option<Vec<u8>>> {
    let bytes = std::fs::read(glb)?;
    let mut queue_error = None;
    let mut palettes = HashMap::new();
    let parts = parts_with_palettes(
        &bytes,
        |uri, alpha| {
            let path = image_beside(glb, uri);
            match bake_texture(game_root, work_dir, &path, alpha, if far { 256 } else { 512 }) {
                Ok(key) => key,
                Err(error) => {
                    if error.to_string().starts_with("Map texture upload queue") {
                        queue_error = Some(error);
                    }
                    0
                }
            }
        },
        |material| {
            let slot = palette_slot(material)?;
            let uri = slot["png"].as_str()?;
            let path = image_beside(glb, uri);
            palettes
                .entry(path.clone())
                .or_insert_with(|| {
                    image::open(path)
                        .ok()
                        .map(|im| im.to_rgba8().pixels().map(|p| p.0).collect())
                })
                .clone()
        },
    )?;
    if let Some(error) = queue_error {
        return Err(error);
    }
    Ok((!parts.is_empty()).then(|| pack(&parts)))
}

/// Map-only conversion from the decoder's geometry-only GLB. Unsupported material semantics
/// return None so the caller can use its normal exporter. This never changes a native asset.
pub fn direct_model(game_root: &Path, work_dir: &Path, glb: &Path, far: bool) -> Result<Option<Vec<u8>>> {
    direct_model_with_palettes(game_root, work_dir, glb, far, || Ok(HashMap::new()))
}

pub(crate) fn direct_model_with_palettes(
    game_root: &Path,
    work_dir: &Path,
    glb: &Path,
    far: bool,
    palettes: impl FnOnce() -> Result<HashMap<u64, Vec<[u8; 4]>>>,
) -> Result<Option<Vec<u8>>> {
    let bytes = std::fs::read(glb)?;
    let mut means = HashMap::new();
    let Some(prepared) = prepare_direct_with_mean(&bytes, |key| {
        *means.entry(key).or_insert_with(|| native_colour_mean(game_root, key))
    })?
    else {
        return Ok(None);
    };
    let doc = Glb::read(&prepared)?;
    let palettes = if doc.json["materials"].as_array().into_iter().flatten().any(two_layer) {
        palettes()?
    } else {
        HashMap::new()
    };
    // A caller without source palettes must use the full exporter, never paint a tinted wall white.
    if palettes.is_empty()
        && doc.json["materials"].as_array().into_iter().flatten().any(|material| {
            two_layer(material)
                && palette_slot(material).is_some_and(|p| p["status"].as_str().is_some_and(|s| s.contains("embedded")))
        })
    {
        return Ok(None);
    }
    let mut failure = None;
    let parts = parts_with_palettes(
        &prepared,
        |uri, alpha| {
            let Some(hash) = uri
                .strip_prefix("openvi-ttpf:")
                .and_then(|hash| u64::from_str_radix(hash, 16).ok())
            else {
                failure = Some(anyhow::anyhow!("unexpected map texture reference"));
                return 0;
            };
            match bake_native_texture(game_root, work_dir, hash, alpha, if far { 256 } else { 512 }) {
                Ok(key) => key,
                Err(error) => {
                    failure = Some(error);
                    0
                }
            }
        },
        |material| {
            let key = palette_slot(material)?["hash64"]
                .as_str()
                .and_then(|s| u64::from_str_radix(s, 16).ok())?;
            palettes.get(&key).cloned()
        },
    )?;
    if let Some(error) = failure {
        if error.to_string().starts_with("Map texture upload queue") {
            return Err(error);
        }
        return Ok(None);
    }
    Ok(Some(if parts.is_empty() { Vec::new() } else { pack(&parts) }))
}

// Only static materials whose colour binding is described by the existing decoder.
// Vehicle/ped presets, generated colour images and unsupported colour fallbacks stay on the
// full exporter. Embedded one-row palettes are already applied to the geometry's colour stream.
#[cfg(test)]
fn prepare_direct(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    prepare_direct_with_mean(bytes, |_| None)
}

fn average_colour(doc: &Value, mean: &mut impl FnMut(u64) -> Option<[f64; 4]>) -> Option<[f64; 4]> {
    let mut decoded = Vec::new();
    for entry in doc["materials"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|material| material["extras"]["textures"].as_array().into_iter().flatten())
    {
        if entry["status"] != "found (PNG output off)"
            || !matches!(entry["role_guess"].as_str(), Some("base_color" | "colour (sRGB)"))
        {
            continue;
        }
        if let Some(values) = entry["hash64"]
            .as_str()
            .and_then(|hash| u64::from_str_radix(hash, 16).ok())
            .and_then(&mut *mean)
        {
            decoded.push(values);
        }
    }
    if decoded.is_empty() {
        return None;
    }
    // Match the normal exporter's order of averaging, including repeated references.
    let mut average = [0.0_f64; 4];
    for values in &decoded {
        for channel in 0..4 {
            average[channel] += values[channel] / decoded.len() as f64;
        }
    }
    Some(average.map(f64::round))
}

fn prepare_direct_with_mean(bytes: &[u8], mut mean: impl FnMut(u64) -> Option<[f64; 4]>) -> Result<Option<Vec<u8>>> {
    let glb = Glb::read(bytes)?;
    let mut doc = glb.json;
    if doc["asset"]["generator"] != "sixng-extractor" {
        return Ok(None);
    }
    let Some(mut materials) = doc["materials"].as_array().cloned() else {
        return Ok(None);
    };
    let mut images = Vec::new();
    let mut textures = Vec::new();
    let mut average = None;
    for material in &mut materials {
        let extras = &material["extras"];
        let class = &extras["classification"];
        let family = class["family"].as_str().unwrap_or_default().to_ascii_lowercase();
        let shader = extras["shader_name"].as_str().unwrap_or_default().to_ascii_lowercase();
        if !matches!(
            class["class"].as_str(),
            Some("opaque" | "cutout" | "terrain_multilayer" | "glass" | "window" | "decal" | "emissive")
        ) || ["vehicle", "ped", "weapon"]
            .iter()
            .any(|word| family.contains(word) || shader.contains(word))
            || !extras["stitches"].is_null()
            || !extras["weapon_preset"].is_null()
            || !extras["ped_tint"].is_null()
            || !class["stand_in"].is_null()
            || material["pbrMetallicRoughness"]["baseColorTexture"].is_object()
        {
            return Ok(None);
        }
        let Some(entries) = extras["textures"].as_array() else {
            return Ok(None);
        };
        if entries.iter().any(|entry| {
            entry["status"]
                .as_str()
                .is_some_and(|status| status.contains("embedded"))
                && entry["height"].as_u64().unwrap_or(0) > 1
        }) {
            return Ok(None);
        }
        let found = |entry: &&Value| entry["status"] == "found (PNG output off)";
        let selected = entries
            .iter()
            .filter(found)
            .find(|entry| entry["role_guess"] == "base_color")
            .or_else(|| {
                entries.iter().filter(found).find(|entry| {
                    entry["role_guess"] == "colour (sRGB)"
                        && entry["width"].as_u64().unwrap_or(0) >= 32
                        && entry["height"].as_u64().unwrap_or(0) >= 32
                })
            });
        let Some(selected) = selected else {
            let fallback = &extras["texture_fallback"];
            if !fallback.is_null() {
                let Some(source) = fallback["source"].as_str() else {
                    return Ok(None);
                };
                if source.contains("no decoded colour texture") || source.starts_with("average of ") {
                    let mut colour = average
                        .get_or_insert_with(|| average_colour(&doc, &mut mean))
                        .unwrap_or([128.0, 128.0, 128.0, 255.0]);
                    if source.contains("alpha 0") {
                        colour[3] = 0.0;
                    }
                    if material["pbrMetallicRoughness"].is_null() {
                        material["pbrMetallicRoughness"] = serde_json::json!({});
                    }
                    material["pbrMetallicRoughness"]["baseColorFactor"] =
                        serde_json::json!(colour.map(|value| (value / 255.0) as f32));
                }
            }
            continue;
        };
        let Some(hash) = selected["hash64"]
            .as_str()
            .filter(|hash| hash.len() == 16)
            .and_then(|hash| u64::from_str_radix(hash, 16).ok())
        else {
            return Ok(None);
        };
        let fallback = !extras["texture_fallback"].is_null();
        let stand_in_factor =
            sixng_core::material::gltf_fields(class, false)["pbrMetallicRoughness"]["baseColorFactor"].clone();
        let default_factor =
            !stand_in_factor.is_null() && material["pbrMetallicRoughness"]["baseColorFactor"] == stand_in_factor;
        let index = textures.len();
        images.push(serde_json::json!({"uri": format!("openvi-ttpf:{hash:016x}")}));
        textures.push(serde_json::json!({"source": index}));
        let mut look = material["pbrMetallicRoughness"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        if fallback || default_factor {
            look.remove("baseColorFactor");
        }
        look.insert("baseColorTexture".into(), serde_json::json!({"index": index}));
        material["pbrMetallicRoughness"] = Value::Object(look);
        for slot in material["extras"]["textures"].as_array_mut().into_iter().flatten() {
            if slot["status"] == "found (PNG output off)"
                && let Some(hash) = slot["hash64"].as_str()
            {
                slot["png"] = format!("openvi-ttpf:{hash}").into();
            }
        }
    }
    doc["materials"] = materials.into();
    doc["images"] = images.into();
    doc["textures"] = textures.into();
    let mut json = serde_json::to_vec(&doc)?;
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    let mut out = b"glTF".to_vec();
    for value in [
        2,
        (28 + json.len() + glb.binary.len()) as u32,
        json.len() as u32,
        0x4e4f534a,
    ] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&json);
    out.extend_from_slice(&(glb.binary.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004e4942_u32.to_le_bytes());
    out.extend_from_slice(glb.binary);
    Ok(Some(out))
}

/// `uri` resolved beside the GLB.
fn beside(glb: &Path, uri: &str) -> PathBuf {
    let mut path = glb.parent().unwrap_or(Path::new("")).to_path_buf();
    for part in uri.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            part => path.push(part),
        }
    }
    path
}

fn image_beside(glb: &Path, uri: &str) -> PathBuf {
    let direct = beside(glb, uri);
    if direct.is_file() {
        return direct;
    }
    glb.parent()
        .into_iter()
        .flat_map(Path::ancestors)
        .map(|base| base.join(uri))
        .find(|p| p.is_file())
        .unwrap_or(direct)
}

/// The palette supplied to the material, rather than a single global wall colour.
fn palette_slot(material: &Value) -> Option<&Value> {
    material["extras"]["textures"]
        .as_array()?
        .iter()
        .find(|t| t["param_hash"] == "2c8d7182")
}
fn two_layer(material: &Value) -> bool {
    matches!(
        material["extras"]["shader_name_hash"].as_str(),
        Some("77d8ab27" | "b217b263" | "1251cae5" | "cd8ceb5e" | "4f0b809b" | "89c8fe07")
    ) && material["extras"]["multilayer"]["layers"]
        .as_array()
        .is_some_and(|v| v.len() == 2)
}
fn layer_uri(material: &Value, layer: usize) -> Option<&str> {
    let param = &material["extras"]["multilayer"]["layers"][layer]["colour"]["param"];
    material["extras"]["textures"]
        .as_array()?
        .iter()
        .find(|t| &t["param"] == param)?["png"]
        .as_str()
}

/// Read a source model's small embedded palettes only when a layered map material needs them.
/// This uses the same unencrypted resource reader as the existing model exporter.
pub(crate) fn native_palettes(archive: &Path, entry: &sixng_core::scan::Entry) -> Result<HashMap<u64, Vec<[u8; 4]>>> {
    let r = sixng_core::resource::Resource::load(archive, entry)?;
    let members = sixng_core::drawable::dictionary_members(&r);
    let root = if let Some((_, member)) = entry.id.split_once('#') {
        members
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(member))
            .map(|m| m.root)
    } else if members.is_empty() {
        Some(if entry.rtype.as_deref() == Some("ft") {
            r.sys_off(r.u64(0x18)).unwrap_or(0)
        } else {
            0
        })
    } else {
        None
    };
    let mut owned = HashSet::new();
    if let Some(root) = root
        && let Some(group) = r.sys_off(r.u64(root + 0x10))
        && let Some(table) = r.sys_off(r.u64(group + 0x30))
    {
        for at in [table, table + 8] {
            if let Some(palette) = r.sys_off(r.u64(at))
                && r.u32(palette + 0x10) == 0x982
            {
                owned.insert(palette as u64);
            }
        }
    }
    let mut found = HashMap::new();
    for texture in sixng_core::texture::find_textures(&r)
        .into_iter()
        .filter(|t| t.height == 1 && (owned.contains(&t.struct_off) || (owned.is_empty() && members.is_empty())))
    {
        if let Some(key) = sixng_core::texture::embedded_hash(&r, &texture) {
            let rgba = sixng_core::texture::embedded_rgba(&r, &texture)?;
            found.insert(key, rgba.as_chunks::<4>().0.to_vec());
        }
    }
    Ok(found)
}

/// The sphere around the parts (centre, radius), then each: how it is drawn, its texture, its vertices and its indices.
fn pack(parts: &[Part]) -> Vec<u8> {
    let all = || parts.iter().flat_map(|part| &part.vertices);
    let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
    for vertex in all() {
        for axis in 0..3 {
            min[axis] = min[axis].min(vertex.position[axis]);
            max[axis] = max[axis].max(vertex.position[axis]);
        }
    }
    let centre: [f32; 3] = std::array::from_fn(|axis| (min[axis] + max[axis]) / 2.0);
    let radius = all()
        .map(|vertex| {
            (0..3)
                .map(|axis| (vertex.position[axis] - centre[axis]).powi(2))
                .sum::<f32>()
        })
        .fold(0.0, f32::max)
        .sqrt();
    let mut bytes = Vec::new();
    for value in centre.iter().chain([&radius]) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&(parts.len() as u32).to_le_bytes());
    for part in parts {
        bytes.extend_from_slice(&[part.kind as u8, u8::from(part.both_sides), 0, 0]);
        bytes.extend_from_slice(&part.texture.to_le_bytes());
        bytes.extend_from_slice(&(part.vertices.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&(part.indices.len() as u32).to_le_bytes());
        for vertex in &part.vertices {
            for value in vertex.position {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            for value in vertex.normal {
                bytes.push(((value.clamp(-1.0, 1.0) * 127.0).round() as i8) as u8);
            }
            bytes.push(0);
            for value in vertex.uv {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            bytes.extend_from_slice(&vertex.colour);
        }
        for index in &part.indices {
            bytes.extend_from_slice(&index.to_le_bytes());
        }
    }
    bytes
}

type Matrix = [f32; 16];

const IDENTITY: Matrix = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|at| {
        let (column, row) = (at / 4, at % 4);
        (0..4).map(|k| a[k * 4 + row] * b[column * 4 + k]).sum()
    })
}

/// The matrix of a glTF node.
fn local(node: &Value) -> Matrix {
    let numbers = |value: &Value| -> Vec<f32> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|number| Some(number.as_f64()? as f32))
            .collect()
    };
    if let Ok(matrix) = Matrix::try_from(numbers(&node["matrix"])) {
        return matrix;
    }
    let translation = <[f32; 3]>::try_from(numbers(&node["translation"])).unwrap_or([0.0; 3]);
    let rotation = <[f32; 4]>::try_from(numbers(&node["rotation"])).unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let scale = <[f32; 3]>::try_from(numbers(&node["scale"])).unwrap_or([1.0; 3]);
    crate::area::compose(translation, rotation, scale)
}

/// What a GLB holds: its JSON and its binary.
struct Glb<'a> {
    json: Value,
    binary: &'a [u8],
}

fn four(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

impl<'a> Glb<'a> {
    fn read(bytes: &'a [u8]) -> Result<Self> {
        ensure!(bytes.starts_with(b"glTF"), "not a GLB");
        let length = four(bytes, 12).context("a GLB cut short")? as usize;
        let json = bytes.get(20..20 + length).context("a GLB cut short")?;
        let binary = bytes.get(20 + length + 8..).unwrap_or(&[]);
        Ok(Self {
            json: serde_json::from_slice(json)?,
            binary,
        })
    }

    /// The numbers of accessor `index`, `width` each, as floats (integers normalised when they say so).
    fn floats(&self, index: &Value) -> Option<(Vec<f32>, usize)> {
        let accessor = &self.json["accessors"][index.as_u64()? as usize];
        let view = &self.json["bufferViews"][accessor["bufferView"].as_u64()? as usize];
        let count = accessor["count"].as_u64()? as usize;
        let width = match accessor["type"].as_str()? {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            _ => return None,
        };
        let kind = accessor["componentType"].as_u64()?;
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return None,
        };
        let normalised = accessor["normalized"].as_bool().unwrap_or(false);
        let start = (view["byteOffset"].as_u64().unwrap_or(0) + accessor["byteOffset"].as_u64().unwrap_or(0)) as usize;
        let stride = view["byteStride"]
            .as_u64()
            .map_or(width * size, |stride| stride as usize);
        let mut values = Vec::with_capacity(count * width);
        for item in 0..count {
            for part in 0..width {
                let at = start + item * stride + part * size;
                let raw = self.binary.get(at..at + size)?;
                let (value, most) = match kind {
                    5120 => (f32::from(raw[0] as i8), 127.0),
                    5121 => (f32::from(raw[0]), 255.0),
                    5122 => (f32::from(i16::from_le_bytes([raw[0], raw[1]])), 32767.0),
                    5123 => (f32::from(u16::from_le_bytes([raw[0], raw[1]])), 65535.0),
                    5125 => (u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as f32, 1.0),
                    _ => (f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]), 1.0),
                };
                values.push(if normalised { value / most } else { value });
            }
        }
        Some((values, width))
    }

    /// Indices, whole: a float does not hold them all.
    fn indices(&self, index: &Value) -> Option<Vec<u32>> {
        let accessor = &self.json["accessors"][index.as_u64()? as usize];
        let view = &self.json["bufferViews"][accessor["bufferView"].as_u64()? as usize];
        let count = accessor["count"].as_u64()? as usize;
        let start = (view["byteOffset"].as_u64().unwrap_or(0) + accessor["byteOffset"].as_u64().unwrap_or(0)) as usize;
        let size = match accessor["componentType"].as_u64()? {
            5121 => 1,
            5123 => 2,
            5125 => 4,
            _ => return None,
        };
        let bytes = self.binary.get(start..start + count * size)?;
        Some(match size {
            1 => bytes.iter().map(|byte| u32::from(*byte)).collect(),
            2 => bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|two| u32::from(u16::from_le_bytes(*two)))
                .collect(),
            _ => bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|four| u32::from_le_bytes(*four))
                .collect(),
        })
    }

    /// Every mesh of the scene and where it is.
    fn meshes(&self) -> Vec<(usize, Matrix)> {
        let scene = self.json["scene"].as_u64().unwrap_or(0) as usize;
        let roots = self.json["scenes"][scene]["nodes"].as_array();
        let mut stack: Vec<(usize, Matrix, usize)> = roots
            .into_iter()
            .flatten()
            .filter_map(|node| Some((node.as_u64()? as usize, IDENTITY, 0)))
            .collect();
        let mut found = Vec::new();
        while let Some((node, parent, depth)) = stack.pop() {
            let node = &self.json["nodes"][node];
            let matrix = multiply(&parent, &local(node));
            if let Some(mesh) = node["mesh"].as_u64() {
                found.push((mesh as usize, matrix));
            }
            // A node under itself would never end.
            if depth < 64 {
                for child in node["children"].as_array().into_iter().flatten() {
                    if let Some(child) = child.as_u64() {
                        stack.push((child as usize, matrix, depth + 1));
                    }
                }
            }
        }
        found
    }
}

/// The parts of a GLB; `texture` gives the key of an image (by its URI, and whether its alpha matters).
#[cfg(test)]
fn parts(bytes: &[u8], texture: impl FnMut(&str, bool) -> u64) -> Result<Vec<Part>> {
    parts_with_palettes(bytes, texture, |_| None)
}
fn parts_with_palettes(
    bytes: &[u8],
    mut texture: impl FnMut(&str, bool) -> u64,
    mut palette: impl FnMut(&Value) -> Option<Vec<[u8; 4]>>,
) -> Result<Vec<Part>> {
    let glb = Glb::read(bytes)?;
    let mut parts: HashMap<(Kind, bool, u64), Part> = HashMap::new();
    let mut keys: HashMap<(String, bool), u64> = HashMap::new();
    let mut layers = Vec::new();
    for (mesh, matrix) in glb.meshes() {
        for primitive in glb.json["meshes"][mesh]["primitives"].as_array().into_iter().flatten() {
            let attributes = &primitive["attributes"];
            let Some((positions, 3)) = glb.floats(&attributes["POSITION"]) else {
                continue;
            };
            let count = positions.len() / 3;
            let indices = match glb.indices(&primitive["indices"]) {
                Some(indices) => indices,
                None => (0..count as u32).collect(),
            };
            if indices.is_empty() || indices.iter().any(|index| *index as usize >= count) {
                continue;
            }
            let normals = glb.floats(&attributes["NORMAL"]).filter(|(_, width)| *width == 3);
            let uvs = glb.floats(&attributes["TEXCOORD_0"]).filter(|(_, width)| *width == 2);
            let colours = glb.floats(&attributes["COLOR_0"]).filter(|(_, width)| *width >= 3);
            let material = &glb.json["materials"][primitive["material"].as_u64().unwrap_or(u64::MAX) as usize];
            let kind = match material["alphaMode"].as_str() {
                Some("MASK") => Kind::Cut,
                Some("BLEND") => Kind::Glass,
                _ => Kind::Opaque,
            };
            let look = &material["pbrMetallicRoughness"];
            let factor: [f32; 4] = std::array::from_fn(|at| look["baseColorFactor"][at].as_f64().unwrap_or(1.0) as f32);
            // Nothing is seen of it.
            if kind == Kind::Glass && factor[3] <= 0.01 {
                continue;
            }
            let image = look["baseColorTexture"]["index"]
                .as_u64()
                .and_then(|at| glb.json["textures"][at as usize]["source"].as_u64())
                .and_then(|at| glb.json["images"][at as usize]["uri"].as_str());
            let key = image.map_or(0, |uri| {
                let alpha = kind != Kind::Opaque;
                *keys
                    .entry((uri.to_owned(), alpha))
                    .or_insert_with(|| texture(uri, alpha))
            });
            let both_sides = material["doubleSided"].as_bool().unwrap_or(false);
            let part = parts.entry((kind, both_sides, key)).or_insert_with(|| Part {
                kind,
                both_sides,
                texture: key,
                vertices: Vec::new(),
                indices: Vec::new(),
            });
            let first = part.vertices.len() as u32;
            for at in 0..count {
                let get = |values: &Option<(Vec<f32>, usize)>, part: usize, rest: f32| {
                    values
                        .as_ref()
                        .and_then(|(values, width)| values.get(at * width + part).copied())
                        .unwrap_or(rest)
                };
                let [x, y, z] = [positions[at * 3], positions[at * 3 + 1], positions[at * 3 + 2]];
                let place = |row: usize| matrix[row] * x + matrix[4 + row] * y + matrix[8 + row] * z + matrix[12 + row];
                let [nx, ny, nz] = [0, 1, 2].map(|axis| get(&normals, axis, 0.0));
                let turn = |row: usize| matrix[row] * nx + matrix[4 + row] * ny + matrix[8 + row] * nz;
                let colour = std::array::from_fn(|channel| {
                    let has = channel < 3 || colours.as_ref().is_some_and(|(_, width)| *width == 4);
                    let vertex = if has { get(&colours, channel, 1.0) } else { 1.0 };
                    let value = vertex * factor[channel];
                    // Kept as sRGB, where bytes are enough.
                    let value = if channel < 3 {
                        value.max(0.0).powf(1.0 / 2.2)
                    } else {
                        value
                    };
                    (value.clamp(0.0, 1.0) * 255.0).round() as u8
                });
                part.vertices.push(Vertex {
                    position: [place(0), place(1), place(2)],
                    normal: unit([turn(0), turn(1), turn(2)]),
                    uv: [get(&uvs, 0, 0.0), get(&uvs, 1, 0.0)],
                    colour,
                });
            }
            part.indices.extend(indices.iter().map(|index| first + index));
            if normals.is_none() {
                face(part, first as usize, indices.len());
            }
            if kind == Kind::Opaque
                && two_layer(material)
                && let Some(uri) = layer_uri(material, 1)
                && let Some((uv1, 2)) = glb.floats(&attributes["TEXCOORD_1"])
                && let Some((mask, 4)) = glb.floats(&attributes["_COLOR0"])
            {
                let colour1 = glb.floats(&attributes["_COLOR1"]);
                let palette = palette(material);
                let reverse = material["extras"]["shader_name_hash"] == "89c8fe07";
                let normalised = glb.json["accessors"][attributes["_COLOR0"].as_u64().unwrap_or(u64::MAX) as usize]["normalized"]
                    == true;
                let scale = if normalised { 1.0 } else { 1.0 / 255.0 };
                let vertices: Vec<_> = part.vertices[first as usize..].iter().enumerate().map(|(at, vertex)| {
                    let mut vertex = *vertex;
                    vertex.uv = [uv1.get(at * 2).copied().unwrap_or(0.0), uv1.get(at * 2 + 1).copied().unwrap_or(0.0)];
                    let alpha = mask.get(at * 4 + 3).copied().unwrap_or(0.0) * scale;
                    // Standard two-layer shaders take their paint mask from raw COLOR1.r;
                    // COLOR0.a has another material role. prop_2lyr uses its own layout.
                    let weight = if reverse { 1.0 - alpha } else {
                        colour1.as_ref().and_then(|(values, width)| values.get(at * width)).copied()
                            .map(|v| {
                                let normalised = glb.json["accessors"][attributes["_COLOR1"].as_u64().unwrap_or(u64::MAX) as usize]["normalized"] == true;
                                v * if normalised { 1.0 } else { 1.0 / 255.0 }
                            }).unwrap_or(0.0)
                    };
                    // The standard two-layer vertex program loads the second tint from the next
                    // palette row, indexed by raw COLOR1.a. It is not the base's COLOR0.b tint.
                    let tint = if reverse { None } else {
                        colour1.as_ref().and_then(|(values, width)| {
                            let value = *values.get(at * width + 3)?;
                            let normalised = glb.json["accessors"][attributes["_COLOR1"].as_u64()? as usize]["normalized"] == true;
                            let index = (value * if normalised { 255.0 } else { 1.0 }).round() as usize;
                            let palette = palette.as_ref()?;
                            let (row, rows) = sixng_core::texture::tint_layout(palette.len() as u32);
                            palette.get(if rows > 1 { row as usize } else { 0 } + index).copied()
                        })
                    };
                    vertex.colour = tint.unwrap_or([255; 4]);
                    vertex.colour[3] = (weight.clamp(0.0, 1.0) * 255.0).round() as u8;
                    vertex
                }).collect();
                if vertices.iter().any(|v| v.colour[3] != 0) {
                    let key = *keys
                        .entry((uri.to_owned(), false))
                        .or_insert_with(|| texture(uri, false));
                    layers.push(Part {
                        kind: Kind::Layer,
                        both_sides,
                        texture: key,
                        vertices,
                        indices: indices.clone(),
                    });
                }
            }
        }
    }
    let mut parts: Vec<Part> = parts
        .into_values()
        .chain(layers)
        .filter(|part| !part.indices.is_empty())
        .collect();
    if parts
        .iter()
        .flat_map(|part| &part.vertices)
        .any(|vertex| vertex.position.iter().any(|value| !value.is_finite()))
    {
        bail!("positions that are not numbers");
    }
    parts.sort_by_key(|part| (part.kind as u8, part.both_sides, part.texture));
    Ok(parts)
}

fn unit([x, y, z]: [f32; 3]) -> [f32; 3] {
    let length = (x * x + y * y + z * z).sqrt();
    if length > 1e-6 {
        [x / length, y / length, z / length]
    } else {
        [0.0, 1.0, 0.0]
    }
}

/// Gives the last `count` indices' vertices the normals of their faces.
fn face(part: &mut Part, first: usize, count: usize) {
    let from = part.indices.len() - count;
    let mut sums = vec![[0.0_f32; 3]; part.vertices.len() - first];
    for triangle in part.indices[from..].as_chunks::<3>().0 {
        let [a, b, c] = triangle.map(|index| part.vertices[index as usize].position);
        let [u, v] = [b, c].map(|point| [point[0] - a[0], point[1] - a[1], point[2] - a[2]]);
        let normal = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        for index in triangle {
            for axis in 0..3 {
                sums[*index as usize - first][axis] += normal[axis];
            }
        }
    }
    for (vertex, sum) in part.vertices[first..].iter_mut().zip(sums) {
        vertex.normal = unit(sum);
    }
}

/// Bakes the texture at `png`, at most `most` pixels a side; its key. Textures of a store are taken from there in their
/// own blocks when they fit; the others are compressed here.
fn bake_texture(game_root: &Path, work_dir: &Path, png: &Path, alpha: bool, most: u32) -> Result<u64> {
    let name = png.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let stored = (name.len() == 16)
        .then(|| u64::from_str_radix(&name, 16).ok())
        .flatten();
    // Scratch paths change for every batch. Content identities must remain stable across batches.
    let identity = match stored {
        Some(stored) => stored,
        None => hash(&std::fs::read(png)?),
    };
    let key = hash(format!("{identity:016x}|{alpha}|{most}").as_bytes()) | 1;
    queued_texture(work_dir, key, || {
        match stored.and_then(|stored| from_store(game_root, stored, most)) {
            Some(bytes) => Ok(bytes),
            None => compressed(png, alpha, most),
        }
    })
}

fn queued_texture(work_dir: &Path, key: u64, make: impl FnOnce() -> Result<Vec<u8>>) -> Result<u64> {
    {
        let held = textures().lock().unwrap_or_else(|poison| poison.into_inner());
        let queue = held.get(work_dir).context("Map texture upload queue is closed")?;
        if queue.pending.contains_key(&key) || queue.delivered.contains(&key) {
            return Ok(key);
        }
    }
    let bytes = make()?;
    let mut held = textures().lock().unwrap_or_else(|poison| poison.into_inner());
    let queue = held.get_mut(work_dir).context("Map texture upload queue is closed")?;
    if !queue.pending.contains_key(&key) && !queue.delivered.contains(&key) {
        ensure!(
            queue.bytes + bytes.len() <= PENDING_LIMIT,
            "Map texture upload queue reached 128 MiB; reopen the map to retry"
        );
        queue.bytes += bytes.len();
        queue.pending.insert(key, bytes);
    }
    Ok(key)
}

fn native_colour_mean(game_root: &Path, stored: u64) -> Option<[f64; 4]> {
    let (store, texture) = ttpf::global(game_root).get(stored)?;
    let data = store.data(texture).ok()?;
    let (rgba, _, _) = ttpf::decode_rgba(texture, &data, store.best_mip(texture)?).ok()?;
    let mut sums = [0_f64; 4];
    for pixel in rgba.as_chunks::<4>().0 {
        for channel in 0..4 {
            sums[channel] += f64::from(pixel[channel]);
        }
    }
    let mean = sums.map(|sum| (sum / (rgba.len() / 4).max(1) as f64) as f32);
    if mean[2] > 200.0 && (100.0..160.0).contains(&mean[0]) && (100.0..160.0).contains(&mean[1]) {
        return None;
    }
    Some(mean.map(|value| f64::from(value.round())))
}

fn bake_native_texture(game_root: &Path, work_dir: &Path, stored: u64, alpha: bool, most: u32) -> Result<u64> {
    let key = hash(format!("{stored:016x}|{alpha}|{most}").as_bytes()) | 1;
    queued_texture(work_dir, key, || {
        let (store, texture) = ttpf::global(game_root)
            .get(stored)
            .context("no native colour texture")?;
        let mip = store.best_mip(texture).context("no readable colour mip")?;
        let data = store.data(texture)?;
        let (rgba, width, height) = ttpf::decode_rgba(texture, &data, mip)?;
        let mut mean = [0_f64; 3];
        for pixel in rgba.as_chunks::<4>().0 {
            for channel in 0..3 {
                mean[channel] += f64::from(pixel[channel]);
            }
        }
        let count = (rgba.len() / 4).max(1) as f64;
        mean.iter_mut().for_each(|value| *value /= count);
        ensure!(
            !(mean[2] > 200.0 && (100.0..160.0).contains(&mean[0]) && (100.0..160.0).contains(&mean[1])),
            "colour candidate is a normal map"
        );
        match from_store(game_root, stored, most) {
            Some(bytes) => Ok(bytes),
            None => compressed_picture(
                image::RgbaImage::from_raw(width, height, rgba).context("invalid native colour dimensions")?,
                alpha,
                most,
            ),
        }
    })
}

fn header(block: Block, side: u32) -> Vec<u8> {
    let side = SIDES.iter().position(|known| *known == side).unwrap_or(0);
    vec![block as u8, side as u8, 0, 0]
}

/// How many mips a texture of `side` has, down to 16 pixels.
pub fn mips(side: u32) -> u32 {
    side.ilog2() - 3
}

/// A square texture of the store, in its own blocks.
fn from_store(game_root: &Path, stored: u64, most: u32) -> Option<Vec<u8>> {
    let (store, texture) = ttpf::global(game_root).get(stored)?;
    let block = match Fmt::from_dxgi(texture.dxgi_format) {
        Fmt::Bc1 => Block::Bc1,
        Fmt::Bc3 => Block::Bc3,
        Fmt::Bc7 => Block::Bc7,
        _ => return None,
    };
    if texture.width != texture.height || texture.slices() != 1 {
        return None;
    }
    let side = *SIDES.iter().rev().find(|side| **side <= most.min(texture.width))?;
    if !texture.width.is_power_of_two() {
        return None;
    }
    let first = (texture.width / side).ilog2();
    let layout = texture.layout()?;
    let last = first + mips(side);
    // Every mip there, and none of them in the parts of the store that do not read.
    if layout.mips.len() < last as usize || store.best_mip(texture)? > first {
        return None;
    }
    let data = store.data(texture).ok()?;
    let mut bytes = header(block, side);
    for mip in first..last {
        let level = layout.untile(&data, mip as usize);
        let wanted = block.bytes(side >> (mip - first));
        bytes.extend_from_slice(level.get(..wanted)?);
    }
    Some(bytes)
}

/// A picture, compressed here.
fn compressed(png: &Path, alpha: bool, most: u32) -> Result<Vec<u8>> {
    let picture = image::open(png)
        .with_context(|| format!("reading {}", png.display()))?
        .to_rgba8();
    compressed_picture(picture, alpha, most)
}

fn compressed_picture(picture: image::RgbaImage, alpha: bool, most: u32) -> Result<Vec<u8>> {
    let largest = picture.width().max(picture.height());
    let side = *SIDES
        .iter()
        .rev()
        .find(|side| **side <= most.min(largest))
        .unwrap_or(&SIDES[0]);
    let block = if alpha { Block::Bc3 } else { Block::Bc1 };
    let mut bytes = header(block, side);
    let mut level = image::imageops::resize(&picture, side, side, image::imageops::FilterType::Triangle);
    for mip in 0..mips(side) {
        if mip > 0 {
            level = image::imageops::resize(&level, side >> mip, side >> mip, image::imageops::FilterType::Triangle);
        }
        bytes.extend(blocks::compress(level.as_raw(), side >> mip, block));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A GLB of one triangle, its node moved ten metres up.
    fn triangle(material: &Value) -> Vec<u8> {
        let mut binary = Vec::new();
        for value in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0] {
            binary.extend_from_slice(&value.to_le_bytes());
        }
        for index in [0_u16, 1, 2, 0] {
            binary.extend_from_slice(&index.to_le_bytes());
        }
        let json = serde_json::json!({
            "asset": {"version": "2.0", "generator": "sixng-extractor"},
            "scene": 0, "scenes": [{ "nodes": [0] }],
            "nodes": [{ "translation": [0, 10, 0], "children": [1] }, { "mesh": 0 }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1, "material": 0 }] }],
            "materials": [material],
            "textures": [{ "source": 0 }], "images": [{ "uri": "textures/a.png" }],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
                { "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR" },
            ],
            "bufferViews": [{ "byteLength": 36 }, { "byteOffset": 36, "byteLength": 6 }],
        });
        let json = serde_json::to_vec(&json).unwrap();
        let mut glb = b"glTF".to_vec();
        glb.extend_from_slice(&[0; 8]);
        glb.extend_from_slice(&(json.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&json);
        glb.extend_from_slice(&(binary.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&binary);
        glb
    }

    fn static_material(class: &str, mode: &str) -> Value {
        serde_json::json!({
            "alphaMode": mode, "doubleSided": true,
            "extras": {"shader_name_hash": "12345678", "classification": {"class": class, "alpha_mode": mode},
                "textures": [
                    {"status": "found (PNG output off)", "role_guess": "normal", "hash64": "0000000000000001", "width": 1024, "height": 1024},
                    {"status": "found (PNG output off)", "role_guess": "base_color", "hash64": "0000000000000002", "width": 512, "height": 512},
                    {"status": "found (PNG output off)", "role_guess": "colour (sRGB)", "hash64": "0000000000000003", "width": 512, "height": 512}
                ]}
        })
    }

    #[test]
    fn direct_colour_bindings_keep_geometry_and_legacy_material_factors() {
        for (class, mode) in [("opaque", "OPAQUE"), ("cutout", "MASK"), ("glass", "BLEND")] {
            let mut material = static_material(class, mode);
            let defaults = sixng_core::material::gltf_fields(&material["extras"]["classification"], false);
            if let Some(fields) = defaults["pbrMetallicRoughness"].as_object() {
                material["pbrMetallicRoughness"] = Value::Object(fields.clone());
            }
            let before = triangle(&material);
            let prepared = prepare_direct(&before).unwrap().unwrap();
            let parsed = Glb::read(&prepared).unwrap();
            assert_eq!(parsed.binary, Glb::read(&before).unwrap().binary);
            assert_eq!(parsed.json["images"][0]["uri"], "openvi-ttpf:0000000000000002");
            assert_eq!(parsed.json["images"].as_array().unwrap().len(), 1);
            assert_eq!(parsed.json["materials"][0]["alphaMode"], mode);
            let mut legacy = material.clone();
            legacy["pbrMetallicRoughness"] = serde_json::json!({"baseColorTexture":{"index":0}});
            let direct = parts(&prepared, |uri, alpha| {
                assert_eq!(uri, "openvi-ttpf:0000000000000002");
                assert_eq!(alpha, mode != "OPAQUE");
                7
            })
            .unwrap();
            let full = parts(&triangle(&legacy), |_, _| 7).unwrap();
            assert_eq!(pack(&direct), pack(&full));
        }
    }

    #[test]
    fn missing_colour_matches_legacy_average_and_keeps_decal_transparency() {
        let mut material = static_material("decal", "BLEND");
        material["extras"]["textures"][1]["status"] = "not found".into();
        material["extras"]["textures"][2]["status"] = "not found".into();
        material["extras"]["texture_fallback"] =
            serde_json::json!({"source": "neutral grey (no decoded colour texture); alpha 0"});
        let prepared = prepare_direct_with_mean(&triangle(&material), |_| None)
            .unwrap()
            .unwrap();
        let doc = Glb::read(&prepared).unwrap().json;
        assert_eq!(
            doc["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"],
            serde_json::json!([128.0_f32 / 255.0, 128.0_f32 / 255.0, 128.0_f32 / 255.0, 0.0])
        );
        assert!(parts(&prepared, |_, _| panic!("no bound colour")).unwrap().is_empty());

        let mut doc = Glb::read(&triangle(&static_material("opaque", "OPAQUE"))).unwrap().json;
        // Repeated references count independently, as they do in a full export.
        let repeated = doc["materials"][0]["extras"]["textures"][1].clone();
        doc["materials"][0]["extras"]["textures"]
            .as_array_mut()
            .unwrap()
            .push(repeated);
        assert_eq!(
            average_colour(&doc, &mut |hash| match hash {
                2 => Some([10.0, 20.0, 30.0, 255.0]),
                3 => Some([100.0, 110.0, 120.0, 255.0]),
                _ => panic!("normal reference should not be sampled"),
            }),
            Some([40.0, 50.0, 60.0, 255.0])
        );
        assert_eq!(average_colour(&doc, &mut |_| None), None);
    }

    #[test]
    fn preset_and_unresolved_materials_use_the_legacy_exporter() {
        let mut material = static_material("opaque", "OPAQUE");
        material["extras"]["classification"]["family"] = "vehicle body".into();
        assert!(prepare_direct(&triangle(&material)).unwrap().is_none());
        let mut material = static_material("opaque", "OPAQUE");
        material["extras"]["stitches"] = serde_json::json!({"uv_set": 2});
        assert!(prepare_direct(&triangle(&material)).unwrap().is_none());
        let mut material = static_material("opaque", "OPAQUE");
        material["extras"]["textures"] = serde_json::json!([]);
        material["extras"]["texture_fallback"] = serde_json::json!({"role": "base_color"});
        assert!(prepare_direct(&triangle(&material)).unwrap().is_none());
        let material = static_material("alpha", "BLEND");
        assert!(prepare_direct(&triangle(&material)).unwrap().is_none());
        let mut material = static_material("opaque", "OPAQUE");
        material["pbrMetallicRoughness"]["baseColorTexture"] = serde_json::json!({"index": 0});
        assert!(prepare_direct(&triangle(&material)).unwrap().is_none());
    }

    fn layered_triangle(shader: &str) -> Vec<u8> {
        let bytes = triangle(&serde_json::json!({
            "pbrMetallicRoughness":{"baseColorTexture":{"index":0}},
            "extras":{"shader_name_hash":shader,"multilayer":{"layers":[{"colour":{"param":0}},{"colour":{"param":4}}]},
                "textures":[{"param":4,"png":"layer.png","hash64":"0000000000000004"},
                    {"param":1,"param_hash":"2c8d7182","hash64":"0000000000000009"}]}
        }));
        let glb = Glb::read(&bytes).unwrap();
        let mut doc = glb.json;
        let mut bin = glb.binary.to_vec();
        let mut add = |name: &str, values: &[u8], kind: u32, width: &str, normalised: bool| {
            let start = bin.len();
            bin.extend_from_slice(values);
            bin.resize(bin.len().next_multiple_of(4), 0);
            let vi = doc["bufferViews"].as_array().unwrap().len();
            let ai = doc["accessors"].as_array().unwrap().len();
            doc["bufferViews"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({"byteOffset":start,"byteLength":values.len()}));
            doc["accessors"].as_array_mut().unwrap().push(serde_json::json!({"bufferView":vi,"componentType":kind,"count":3,"type":width,"normalized":normalised}));
            doc["meshes"][0]["primitives"][0]["attributes"][name] = ai.into();
        };
        add(
            "TEXCOORD_1",
            &[0.25_f32, 0.5, 0.75, 0.5, 0.25, 1.0]
                .into_iter()
                .flat_map(f32::to_le_bytes)
                .collect::<Vec<_>>(),
            5126,
            "VEC2",
            false,
        );
        add(
            "_COLOR0",
            if shader == "89c8fe07" {
                &[255, 0, 1, 0, 255, 0, 1, 128, 255, 0, 1, 255]
            } else {
                &[255, 0, 1, 255, 255, 0, 1, 128, 255, 0, 1, 0]
            },
            5121,
            "VEC4",
            true,
        );
        add("_COLOR1", &[0, 0, 0, 1, 128, 0, 0, 2, 255, 0, 0, 3], 5121, "VEC4", true);
        let mut json = serde_json::to_vec(&doc).unwrap();
        json.resize(json.len().next_multiple_of(4), b' ');
        let mut packed = b"glTF".to_vec();
        for word in [2, (28 + json.len() + bin.len()) as u32, json.len() as u32, 0x4e4f534a] {
            packed.extend_from_slice(&word.to_le_bytes());
        }
        packed.extend(json);
        packed.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        packed.extend_from_slice(b"BIN\0");
        packed.extend(bin);
        packed
    }
    #[test]
    fn native_wall_layers_keep_their_own_uvs_palette_indices_and_blend_mask() {
        let bytes = layered_triangle("b217b263");
        let mut palette = vec![[120, 120, 120, 255]; 512];
        palette[257] = [30, 150, 200, 255];
        palette[258] = [40, 160, 210, 255];
        palette[259] = [50, 170, 220, 255];
        let parts = parts_with_palettes(
            &bytes,
            |uri, alpha| {
                assert!(!alpha);
                if uri == "layer.png" { 4 } else { 1 }
            },
            |_| Some(palette.clone()),
        )
        .unwrap();
        assert_eq!(parts.len(), 2);
        let base = parts.iter().find(|p| p.kind == Kind::Opaque).unwrap();
        let layer = parts.iter().find(|p| p.kind == Kind::Layer).unwrap();
        assert_eq!(layer.indices, vec![0, 1, 2]);
        assert_eq!(
            layer.vertices.iter().map(|v| v.position).collect::<Vec<_>>(),
            base.vertices.iter().map(|v| v.position).collect::<Vec<_>>()
        );
        assert_eq!(layer.vertices[1].uv, [0.75, 0.5]);
        assert_eq!(layer.vertices[0].colour, [30, 150, 200, 0]);
        assert_eq!(layer.vertices[1].colour, [40, 160, 210, 128]);
        assert_eq!(layer.vertices[2].colour, [50, 170, 220, 255]);
        assert_eq!(layer.texture, 4);
    }
    #[test]
    fn prop_overlay_uses_its_inverted_mask_without_tinting_rust_with_the_base_palette() {
        let parts = parts_with_palettes(
            &layered_triangle("89c8fe07"),
            |_, _| 1,
            |_| Some(vec![[255, 0, 0, 255]; 512]),
        )
        .unwrap();
        let layer = parts.iter().find(|p| p.kind == Kind::Layer).unwrap();
        assert_eq!(layer.vertices[0].colour, [255, 255, 255, 255]);
        assert_eq!(layer.vertices[2].colour, [255, 255, 255, 0]);
    }

    #[test]
    fn a_model_is_read_placed_and_packed() {
        let material = serde_json::json!({
            "doubleSided": true,
            "pbrMetallicRoughness": { "baseColorFactor": [1, 0, 0, 1], "baseColorTexture": { "index": 0 } },
        });
        let found = parts(&triangle(&material), |uri, alpha| {
            assert_eq!((uri, alpha), ("textures/a.png", false));
            7
        })
        .unwrap();
        assert_eq!(found.len(), 1);
        let part = &found[0];
        assert_eq!((part.kind, part.both_sides, part.texture), (Kind::Opaque, true, 7));
        assert_eq!(part.vertices[1].position, [1.0, 10.0, 0.0]);
        // No normals in the file: the face's own.
        assert_eq!(part.vertices[0].normal, [0.0, 1.0, 0.0]);
        assert_eq!(part.vertices[0].colour, [255, 0, 0, 255]);
        let bytes = pack(&found);
        assert_eq!(bytes.len(), 20 + 20 + 3 * VERTEX_BYTES + 3 * 4);
        assert_eq!(f32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]), 10.0);
    }

    #[test]
    fn what_is_not_seen_is_left_out() {
        let material = serde_json::json!({
            "alphaMode": "BLEND", "pbrMetallicRoughness": { "baseColorFactor": [1, 1, 1, 0] },
        });
        assert!(parts(&triangle(&material), |_, _| 0).unwrap().is_empty());
        assert!(parts(b"not a GLB", |_, _| 0).is_err());
    }

    #[test]
    fn upload_queue_reuses_identity_without_writing_texture_copies() {
        let root = std::env::temp_dir().join(format!("openvi-queue-{}", std::process::id()));
        std::fs::create_dir_all(root.join("first")).unwrap();
        std::fs::create_dir_all(root.join("second")).unwrap();
        let first = root.join("first/a.png");
        let second = root.join("second/b.png");
        image::RgbaImage::from_pixel(32, 32, image::Rgba([10, 20, 30, 255]))
            .save(&first)
            .unwrap();
        std::fs::copy(&first, &second).unwrap();
        let work = root.join("work");
        reset(&work);
        let key = bake_texture(&root, &work, &first, false, 512).unwrap();
        assert_eq!(bake_texture(&root, &work, &second, false, 512).unwrap(), key);
        assert!(!texture(&work, key).unwrap().is_empty());
        // Delivered textures stay on the GPU, without retaining a second CPU copy.
        assert_eq!(bake_texture(&root, &work, &first, false, 512).unwrap(), key);
        assert!(texture(&work, key).is_err());
        assert!(!work.exists());
        reset(&work);
        assert_eq!(bake_texture(&root, &work, &first, false, 512).unwrap(), key);
        assert!(texture(&work, key).is_ok());
        release(&work);
        assert!(bake_texture(&root, &work, &first, false, 512).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn imported_preview_images_use_content_identity_instead_of_stock_texture_hashes() {
        let folder = std::env::temp_dir().join(format!("openvi-mod-bake-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let png = folder.join("mod-0000000000000001.png");
        let scope = folder.join("upload-scope");
        reset(&scope);
        image::RgbaImage::from_pixel(16, 16, image::Rgba([250, 10, 10, 255]))
            .save(&png)
            .unwrap();
        let first = bake_texture(&folder, &scope, &png, false, 128).unwrap();
        let red = texture(&scope, first).unwrap();
        image::RgbaImage::from_pixel(16, 16, image::Rgba([10, 10, 250, 255]))
            .save(&png)
            .unwrap();
        let second = bake_texture(&folder, &scope, &png, false, 128).unwrap();
        assert_ne!(first, second);
        assert_ne!(red, texture(&scope, second).unwrap());
        release(&scope);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn pictures_are_compressed_with_their_mips() {
        let folder = std::env::temp_dir().join(format!("openvi-bake-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let png = folder.join("a.png");
        image::RgbaImage::from_pixel(300, 150, image::Rgba([200, 10, 10, 255]))
            .save(&png)
            .unwrap();
        let bytes = compressed(&png, false, 512).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        // 256 pixels a side: 256, 128, 64, 32, 16.
        assert_eq!(bytes[..2], [Block::Bc1 as u8, 1]);
        let whole: usize = [256, 128, 64, 32, 16].iter().map(|side| Block::Bc1.bytes(*side)).sum();
        assert_eq!(bytes.len(), 4 + whole);
        assert_eq!(mips(256), 5);
    }
}
