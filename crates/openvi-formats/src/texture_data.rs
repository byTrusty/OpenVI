//! Checked access to the embedded layouts already implemented by the pinned decoder.
//! This does not infer layouts for packed lower mips, arrays or volumes.

use anyhow::{Result, ensure};
use sixng_core::gfx10::{Layout, Swizzle};
use sixng_core::resource::Resource;
use sixng_core::texture::{self, Fmt, TexInfo};

/// Read one supported mip, refusing missing source bytes before the decoder can zero-fill them.
pub(crate) fn linear(resource: &Resource, info: &TexInfo, mip: u32) -> Result<(Fmt, Vec<u8>, u32, u32)> {
    ensure!(
        mip < info.mips && mip < texture::exportable_mips(info),
        "mip {mip} has no validated embedded layout"
    );
    let format = Fmt::from_dxgi(info.dxgi_format);
    ensure!(format != Fmt::Unknown, "unsupported format {}", info.format);
    let (width, height) = ((info.width >> mip).max(1), (info.height >> mip).max(1));
    let (ew, eh) = (width.div_ceil(format.block_dim()), height.div_ceil(format.block_dim()));
    let bpe = u64::from(format.bytes_per_elem());
    let one_row = mip == 0 && info.height == 1;
    let required = if one_row {
        texture::mip_offset(format, info, mip) + texture::mip_bytes(format, width, height, 0)
    } else if let Some(layout) = (mip == 0 && info.mips > 1)
        .then(|| Layout::new(Swizzle::S4K, ew, eh, info.mips, bpe as u32))
        .flatten()
        .filter(|layout| layout.mips[0].tail.is_some())
    {
        layout.addr(0, 0, ew - 1, eh - 1) + bpe
    } else {
        // Last addressed element, allowing omitted padding after the final pixel.
        let (x, y) = ((ew - 1) % 16, (eh - 1) % 16);
        let element: u64 = texture::pattern(bpe as u32)
            .iter()
            .enumerate()
            .map(|(bit, &(is_x, coordinate))| u64::from((if is_x { x } else { y }) >> coordinate & 1) << bit)
            .sum();
        let tile = u64::from((eh - 1) / 16) * u64::from(ew.div_ceil(16)) + u64::from((ew - 1) / 16);
        texture::mip_offset(format, info, mip) + (tile * 256 + element + 1) * bpe
    };
    ensure!(
        info.data_off
            .checked_add(required)
            .is_some_and(|end| end <= resource.gfx.len() as u64),
        "texture {:?} mip {mip} is truncated: required source bytes are missing",
        info.name
    );
    let result = if mip == 0 {
        let (format, bytes) = texture::mip0_linear(resource, info, one_row)?;
        (format, bytes, width, height)
    } else {
        texture::mip_linear(resource, info, mip)?
    };
    ensure!(
        result.1.len() as u64 == texture::mip_bytes(format, width, height, 0),
        "incorrect decoded mip size"
    );
    Ok(result)
}

/// A standard DX10 DDS, with the original DXGI format and unchanged linear mip payloads.
/// Header fields follow Microsoft's DDS_HEADER documentation.
pub(crate) fn dds(info: &TexInfo, mips: &[Vec<u8>]) -> Result<Vec<u8>> {
    ensure!(
        info.depth == 1,
        "DDS export for arrays or volumes is not validated (depth {})",
        info.depth
    );
    let format = Fmt::from_dxgi(info.dxgi_format);
    ensure!(format != Fmt::Unknown, "unsupported format {}", info.format);
    ensure!(
        !mips.is_empty() && mips.len() <= info.mips as usize,
        "invalid DDS mip count"
    );
    for (level, bytes) in mips.iter().enumerate() {
        ensure!(
            bytes.len() as u64 == texture::mip_bytes(format, info.width, info.height, level as u32),
            "DDS mip {level} has an incorrect byte length"
        );
    }
    let compressed = format.block_dim() == 4;
    let mut bytes = vec![0; 148];
    bytes[..4].copy_from_slice(b"DDS ");
    bytes[84..88].copy_from_slice(b"DX10");
    let multiple = mips.len() > 1;
    let pitch = if compressed {
        u32::try_from(mips[0].len())?
    } else {
        info.width * format.bytes_per_elem()
    };
    for (at, value) in [
        (4, 124),
        (
            8,
            0x1007 | if compressed { 0x80000 } else { 0x8 } | if multiple { 0x20000 } else { 0 },
        ),
        (12, info.height),
        (16, info.width),
        (20, pitch),
        (28, mips.len() as u32),
        (76, 32),
        (80, 4),
        (108, 0x1000 | if multiple { 0x400008 } else { 0 }),
        (128, info.dxgi_format),
        (132, 3),
        (140, 1),
    ] {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    for mip in mips {
        bytes.extend_from_slice(mip);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(dxgi_format: u32, width: u32, height: u32, mips: u32) -> TexInfo {
        TexInfo {
            name: "synthetic".into(),
            width,
            height,
            depth: 1,
            mips,
            dxgi_format,
            format: texture::dxgi_name(dxgi_format),
            struct_off: 0,
            data_off: 0,
            size_field: 0,
            swizzle: "unverified".into(),
        }
    }

    #[test]
    fn dds_keeps_format_payload_and_mip_dimensions() {
        for dxgi in [28, 29, 87, 91, 61, 65, 71, 72, 77, 80, 83, 98, 99] {
            let info = info(dxgi, 64, 32, 3);
            let format = Fmt::from_dxgi(dxgi);
            let mips: Vec<Vec<u8>> = (0..3)
                .map(|mip| vec![mip as u8 + 17; texture::mip_bytes(format, 64, 32, mip) as usize])
                .collect();
            let bytes = dds(&info, &mips).unwrap();
            let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            assert_eq!((word(12), word(16), word(28), word(128)), (32, 64, 3, dxgi));
            assert_eq!(
                (word(76), word(80), word(108), word(132), word(140)),
                (32, 4, 0x401008, 3, 1)
            );
            assert_eq!(&bytes[84..88], b"DX10");
            assert_eq!(&bytes[148..], mips.concat());
            let compressed = format.block_dim() == 4;
            assert_eq!(word(8) & 0x80008, if compressed { 0x80000 } else { 8 });
            assert_eq!(
                word(20),
                if compressed {
                    mips[0].len() as u32
                } else {
                    64 * format.bytes_per_elem()
                }
            );
        }
    }

    #[test]
    fn dds_refuses_missing_payloads_and_unsupported_dimensions() {
        let mut info = info(87, 4, 4, 1);
        assert!(dds(&info, &[]).is_err());
        assert!(dds(&info, &[vec![0; 63]]).is_err());
        info.depth = 6;
        assert!(dds(&info, &[vec![0; 64]]).is_err());
    }

    #[test]
    fn missing_source_bytes_are_errors_instead_of_black_pixels() {
        let resource = Resource {
            sys: vec![],
            gfx: vec![0; 64 * 64 * 4 - 1],
            gfx_base: 0,
        };
        assert!(linear(&resource, &info(87, 64, 64, 1), 0).is_err());
        assert!(linear(&resource, &info(87, 64, 64, 1), 1).is_err());
        let resource = Resource {
            sys: vec![],
            gfx: vec![0; 15],
            gfx_base: 0,
        };
        assert!(linear(&resource, &info(87, 4, 1, 1), 0).is_err());
    }

    #[test]
    fn rgba_and_bgra_keep_colours_under_zero_and_partial_alpha() {
        for (dxgi, stored) in [(28, [240, 128, 16, 0]), (87, [16, 128, 240, 0])] {
            let mut pixels = stored.repeat(64 * 64);
            pixels[3] = 128;
            let resource = Resource {
                sys: vec![],
                gfx: pixels,
                gfx_base: 0,
            };
            let (format, bytes, w, h) = linear(&resource, &info(dxgi, 64, 64, 1), 0).unwrap();
            let rgba = texture::to_rgba(format, &bytes, w, h).unwrap();
            assert_eq!(&rgba[..8], &[240, 128, 16, 128, 240, 128, 16, 0]);
        }
    }
}
