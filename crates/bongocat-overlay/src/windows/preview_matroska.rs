//! Live Matroska with one straight-alpha RGBA track. The capture client can
//! present each independent frame using the capture clock, without decoding PNG.
use std::io::{self, Write};

fn size(value: usize) -> Vec<u8> {
    let value = value as u64;
    let width = (1..=8)
        .find(|width| value < (1 << (7 * width)) - 1)
        .expect("validated frame dimensions fit an EBML size");
    let encoded = value | (1 << (7 * width));
    encoded.to_be_bytes()[8 - width..].to_vec()
}

fn element(id: &[u8], data: &[u8]) -> Vec<u8> {
    [id, &size(data.len()), data].concat()
}

fn uint(id: &[u8], value: u64) -> Vec<u8> {
    let width = ((64 - value.leading_zeros()).div_ceil(8) as usize).max(1);
    element(id, &value.to_be_bytes()[8 - width..])
}

pub(super) fn header(
    out: &mut impl Write,
    (width, height): (u32, u32),
    fps: u16,
) -> io::Result<()> {
    let ebml = [
        uint(&[0x42, 0x86], 1),
        uint(&[0x42, 0xf7], 1),
        uint(&[0x42, 0xf2], 4),
        uint(&[0x42, 0xf3], 8),
        element(&[0x42, 0x82], b"matroska"),
        uint(&[0x42, 0x87], 4),
        uint(&[0x42, 0x85], 2),
    ]
    .concat();
    out.write_all(&element(&[0x1a, 0x45, 0xdf, 0xa3], &ebml))?;
    // Unknown segment size permits streaming through a non-seekable socket.
    out.write_all(&[
        0x18, 0x53, 0x80, 0x67, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    ])?;
    let info = [
        uint(&[0x2a, 0xd7, 0xb1], 1_000_000),
        element(&[0x4d, 0x80], b"BongoCat"),
        element(&[0x57, 0x41], b"BongoCat"),
    ]
    .concat();
    out.write_all(&element(&[0x15, 0x49, 0xa9, 0x66], &info))?;
    // Matroska's VFW codec private data is a little-endian BITMAPINFOHEADER.
    let mut format = [0u8; 40];
    format[..4].copy_from_slice(&40u32.to_le_bytes());
    format[4..8].copy_from_slice(&width.to_le_bytes());
    format[8..12].copy_from_slice(&height.to_le_bytes());
    format[12..14].copy_from_slice(&1u16.to_le_bytes());
    format[14..16].copy_from_slice(&32u16.to_le_bytes());
    format[16..20].copy_from_slice(b"RGBA");
    format[20..24].copy_from_slice(&(width * height * 4).to_le_bytes());
    let geometry = [uint(&[0xb0], width.into()), uint(&[0xba], height.into())].concat();
    let track = [
        uint(&[0xd7], 1),
        uint(&[0x73, 0xc5], 1),
        uint(&[0x83], 1),
        uint(&[0x9c], 0),
        element(&[0x86], b"V_MS/VFW/FOURCC"),
        element(&[0x63, 0xa2], &format),
        uint(&[0x23, 0xe3, 0x83], 1_000_000_000 / u64::from(fps)),
        element(&[0xe0], &geometry),
    ]
    .concat();
    out.write_all(&element(
        &[0x16, 0x54, 0xae, 0x6b],
        &element(&[0xae], &track),
    ))
}

pub(super) fn frame(out: &mut impl Write, millis: u64, rgba: &[u8]) -> io::Result<()> {
    // Each keyframe starts a cluster, with its timestamp relative to stream open.
    // Write pixels directly; no allocation or copy proportional to the frame size.
    let timestamp = uint(&[0xe7], millis);
    let block_size = size(4 + rgba.len());
    let cluster_size = size(timestamp.len() + 1 + block_size.len() + 4 + rgba.len());
    let prefix = [
        &[0x1f, 0x43, 0xb6, 0x75][..],
        &cluster_size,
        &timestamp,
        &[0xa3],
        &block_size,
        &[0x81, 0, 0, 0x80],
    ]
    .concat();
    out.write_all(&prefix)?;
    out.write_all(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_keyframe_preserves_timestamp_and_straight_alpha_pixels() {
        let pixels = [255, 0, 0, 128, 0, 0, 0, 0];
        let mut cluster = Vec::new();
        frame(&mut cluster, 0x1234, &pixels).unwrap();
        assert_eq!(
            cluster,
            [
                0x1f, 0x43, 0xb6, 0x75, 0x92, 0xe7, 0x82, 0x12, 0x34, 0xa3, 0x8c, 0x81, 0, 0, 0x80,
                255, 0, 0, 128, 0, 0, 0, 0
            ]
        );
        // An all-ones VINT means unknown length, so 127 needs two bytes.
        assert_eq!(size(126), [0xfe]);
        assert_eq!(size(127), [0x40, 0x7f]);
    }
}
