//! Exports to files the user picks: a resource as stored (inflated), a texture as PNG, a model or vehicle export.
//! Everything is written on the user's machine, for their own use (see the clean-room rules in README.md).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use openvi_formats::export::save_texture as save_texture_as;
use openvi_formats::resource_bytes;
use tauri::AppHandle;

use crate::fs::{Located, is_archive, locate};
use crate::index;

/// The archive inside `root`, its id and the offset a resource path (`<archive>#<offset in hex>`) points at.
fn resolve(root: &Path, resource: &str) -> Result<(PathBuf, String, u64)> {
    let (archive, offset) = resource
        .rsplit_once('#')
        .with_context(|| format!("{resource} is not a resource path"))?;
    let offset = u64::from_str_radix(offset, 16).with_context(|| format!("bad offset in {resource}"))?;
    let Located { path, relative, .. } = locate(root, Path::new(archive))?;
    ensure!(
        path.is_file() && is_archive(&path),
        "{} is not an archive",
        path.display()
    );
    Ok((path, relative, offset))
}

fn write_resource(root: &Path, cache: &Path, resource: &str, dest: &Path) -> Result<()> {
    let (archive, relative, offset) = resolve(root, resource)?;
    std::fs::write(dest, resource_bytes(&archive, &relative, cache, offset)?)?;
    Ok(())
}

fn write_texture(root: &Path, cache: &Path, resource: &str, texture: usize, dest: &Path) -> Result<()> {
    let (archive, relative, offset) = resolve(root, resource)?;
    save_texture_as(&archive, &relative, cache, offset, texture, dest)
}

/// Copies the folder of the GLB `glb` (which must be an export inside `work`) into `dest`, as `<dest>/<folder>`.
fn copy_model(
    root: &Path,
    work: &Path,
    glb: &Path,
    dest: &Path,
) -> Result<openvi_formats::material_export::PackageReport> {
    let work = dunce::canonicalize(work)?;
    let glb = dunce::canonicalize(glb)?;
    ensure!(
        ["models", "vehicles", "characters", "weapons"]
            .iter()
            .any(|folder| glb.starts_with(work.join(folder))),
        "{} is not a model export",
        glb.display()
    );
    let folder = glb.parent().context("the export has no folder")?;
    let target = dest.join(folder.file_name().context("the export folder has no name")?);
    openvi_formats::material_export::save_package(root, &work, &glb, &target)
}

/// Export texture references independently of the model package, using a fresh store lookup.
#[tauri::command]
pub async fn save_material_textures(
    app: AppHandle,
    root: PathBuf,
    glb: PathBuf,
    folder: PathBuf,
    format: openvi_formats::export::Format,
    material: Option<usize>,
) -> Result<openvi_formats::material_export::Report, String> {
    let root = index::canonical_root(&root)?;
    let work = index::work_dir(&app)?;
    blocking(move || {
        let work = dunce::canonicalize(work)?;
        let glb = dunce::canonicalize(glb)?;
        ensure!(
            ["models", "vehicles", "characters", "weapons"]
                .iter()
                .any(|kind| glb.starts_with(work.join(kind))),
            "not a cached model export"
        );
        openvi_formats::material_export::save_selected(&root, &work, &glb, &folder, format, material)
    })
    .await
}

/// Runs `job` off the async runtime; errors become the message the frontend shows.
async fn blocking<T: Send + 'static>(job: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("{error:#}"))
}

/// Writes the resource at `path` (`<archive>#<offset>`), inflated, to `dest`.
#[tauri::command]
pub async fn save_resource(app: AppHandle, root: PathBuf, path: String, dest: PathBuf) -> Result<(), String> {
    let cache = index::cache_dir(&app)?;
    blocking(move || write_resource(&root, &cache, &path, &dest)).await
}

/// Writes texture `texture` of the resource at `path` to `dest`: a full-size PNG, or a DDS with its mips.
#[tauri::command]
pub async fn save_texture(
    app: AppHandle,
    root: PathBuf,
    path: String,
    texture: usize,
    dest: PathBuf,
) -> Result<(), String> {
    let cache = index::cache_dir(&app)?;
    blocking(move || write_texture(&root, &cache, &path, texture, &dest)).await
}

/// Copies a model or vehicle export (the GLB and its textures) into the folder `dest`; returns where it went.
#[tauri::command]
pub async fn save_model(
    app: AppHandle,
    root: PathBuf,
    glb: PathBuf,
    dest: PathBuf,
) -> Result<openvi_formats::material_export::PackageReport, String> {
    let root = index::canonical_root(&root)?;
    let work = index::work_dir(&app)?;
    blocking(move || copy_model(&root, &work, &glb, &dest)).await
}

/// Undoes `encodeURIComponent`.
fn decode_component(text: &str) -> Result<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let digits = [rest.next(), rest.next()].map(|digit| digit.and_then(|d| char::from(d).to_digit(16)));
        let [Some(high), Some(low)] = digits else {
            anyhow::bail!("bad escape in {text}");
        };
        bytes.push(u8::try_from(high * 16 + low)?);
    }
    Ok(String::from_utf8(bytes)?)
}

fn write_capture(dest: &Path, bytes: &[u8]) -> Result<()> {
    let extension = dest.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
    ensure!(
        matches!(extension.as_deref(), Some("png" | "webm")),
        "captures are .png or .webm files"
    );
    std::fs::write(dest, bytes)?;
    Ok(())
}

/// Writes a capture of a 3D view: the request's body, to the file its `dest` header names (picked in the save dialog).
#[tauri::command]
pub async fn save_capture(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("a capture is sent as bytes".into());
    };
    let dest = request
        .headers()
        .get("dest")
        .and_then(|value| value.to_str().ok())
        .ok_or("a capture needs a destination")?;
    let dest = PathBuf::from(decode_component(dest).map_err(|error| format!("{error:#}"))?);
    let bytes = bytes.clone();
    blocking(move || write_capture(&dest, &bytes)).await
}

#[cfg(test)]
mod tests {
    use openvi_formats::{fixtures, scan_archive};

    use super::*;

    fn game(test: &str) -> (PathBuf, PathBuf, Vec<u64>) {
        let root = std::env::temp_dir().join(format!("openvi-export-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let root = dunce::canonicalize(root).unwrap();
        let (bytes, offsets) = fixtures::archive();
        std::fs::write(root.join("common.rpf"), bytes).unwrap();
        let cache = root.join(".work").join("index");
        scan_archive(&root.join("common.rpf"), "common.rpf", &cache, |_, _, _| {}).unwrap();
        (root, cache, offsets)
    }

    #[test]
    fn captures_go_where_they_are_sent_and_nowhere_else() {
        assert_eq!(
            decode_component("C%3A%5CUsers%5Cun%20%C3%A9t%C3%A9.png").unwrap(),
            r"C:\Users\un été.png"
        );
        assert!(decode_component("%zz").is_err() && decode_component("%4").is_err());
        assert!(write_capture(Path::new("capture.exe"), b"MZ").is_err());
    }

    #[test]
    fn writes_a_resource_and_a_texture() {
        let (root, cache, offsets) = game("files");
        let archive = root.join("common.rpf").display().to_string();
        let xml = root.join("out.xml");
        let png = root.join("out.png");
        let wrote_xml = write_resource(&root, &cache, &format!("{archive}#{:x}", offsets[2]), &xml);
        let wrote_png = write_texture(&root, &cache, &format!("{archive}#{:x}", offsets[4]), 0, &png);
        let (xml, png) = (std::fs::read(&xml), std::fs::read(&png));
        std::fs::remove_dir_all(&root).unwrap();

        assert!(wrote_xml.is_ok() && wrote_png.is_ok());
        assert!(xml.unwrap().starts_with(b"<?xml"));
        assert!(png.unwrap().starts_with(b"\x89PNG"));
    }

    #[test]
    fn copies_model_exports_only() {
        let (root, _, _) = game("model");
        let work = root.join(".work");
        let export = work.join("models").join("levels").join("car_10");
        std::fs::create_dir_all(export.join("textures")).unwrap();
        std::fs::write(
            export.join("model.glb"),
            fixtures::glb(
                &serde_json::json!({
                    "asset": { "version": "2.0" }, "images": [{ "uri": "textures/body.png" }]
                }),
                &[],
            ),
        )
        .unwrap();
        std::fs::write(export.join("textures").join("body.png"), b"png").unwrap();
        let dest = root.join("out");
        std::fs::create_dir_all(&dest).unwrap();

        let copied = copy_model(&root, &work, &export.join("model.glb"), &dest);
        let outside = copy_model(&root, &work, &root.join("common.rpf"), &dest);
        let texture = dest.join("car_10").join("textures").join("body.png").is_file();
        std::fs::remove_dir_all(&root).unwrap();

        assert_eq!(copied.unwrap().path, dest.join("car_10"));
        assert!(texture);
        assert!(outside.unwrap_err().to_string().contains("not a model export"));
    }
}
