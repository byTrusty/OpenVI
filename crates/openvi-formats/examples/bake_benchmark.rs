//! Synthetic preview-baking benchmark; creates and removes only its own temporary fixture.
use anyhow::Result;
use std::{path::PathBuf, time::Instant};
struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn main() -> Result<()> {
    let path = std::env::temp_dir().join(format!("openvi-bake-benchmark-{}", std::process::id()));
    std::fs::create_dir(&path)?;
    let fixture = Fixture(path);
    let count = 30_000_u32;
    let mut binary = Vec::new();
    for vertex in 0..count {
        let point = match vertex % 3 {
            0 => [0_f32, 0., 0.],
            1 => [1., 0., 0.],
            _ => [0., 1., 0.],
        };
        for part in point {
            binary.extend_from_slice(&part.to_le_bytes());
        }
    }
    let indices_at = binary.len();
    for vertex in 0..count {
        binary.extend_from_slice(&vertex.to_le_bytes());
    }
    let mut json = serde_json::to_vec(&serde_json::json!({
        "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1,"material":0}]}],
        "materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}],
        "textures":[{"source":0}],"images":[{"uri":"gradient.png"}],
        "buffers":[{"byteLength":binary.len()}],
        "bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":indices_at},{"buffer":0,"byteOffset":indices_at,"byteLength":binary.len()-indices_at}],
        "accessors":[{"bufferView":0,"componentType":5126,"type":"VEC3","count":count},{"bufferView":1,"componentType":5125,"type":"SCALAR","count":count}]
    }))?;
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    let mut glb = b"glTF".to_vec();
    for value in [
        2,
        (28 + json.len() + binary.len()) as u32,
        json.len() as u32,
        0x4e4f534a,
    ] {
        glb.extend_from_slice(&value.to_le_bytes());
    }
    glb.extend_from_slice(&json);
    glb.extend_from_slice(&(binary.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004e4942_u32.to_le_bytes());
    glb.extend_from_slice(&binary);
    let source = fixture.0.join("model.glb");
    std::fs::write(&source, glb)?;
    image::RgbaImage::from_fn(512, 512, |x, y| {
        image::Rgba([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8, 255])
    })
    .save(fixture.0.join("gradient.png"))?;
    let scope = fixture.0.join("uploads");
    let mut first = None;
    for run in 0..3 {
        openvi_formats::bake::reset(&scope);
        let start = Instant::now();
        let mesh = openvi_formats::bake::model(&fixture.0, &scope, &source, false)?.unwrap();
        println!(
            "run={} vertices={} output_bytes={} elapsed_ms={:.2}",
            run + 1,
            count,
            mesh.len(),
            start.elapsed().as_secs_f64() * 1000.
        );
        if let Some(ref first) = first {
            assert_eq!(first, &mesh);
        } else {
            first = Some(mesh);
        }
        openvi_formats::bake::release(&scope);
    }
    Ok(())
}
