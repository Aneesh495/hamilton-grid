//! Pure-Rust lossless PNG and PPM image rasterizer for dense board captures,
//! including 1000x1000 final occupied states and heatmap overlays.

use hg_core::{CellKind, DenseSim};
use hg_replay::write_atomic_bytes;
use std::path::Path;

/// Renders a 1000x1000 (or WxH) grid state into a valid uncompressed DEFLATE-stored PNG
/// (zero external libraries!) where each pixel encodes snake head, body gradient, tail,
/// food, obstacles, pickups, hazards, or heatmap intensity.
pub fn write_sim_png(sim: &DenseSim, path: &Path, show_heatmap: bool) -> Result<(), String> {
    let w = sim.config.width;
    let h = sim.config.height;
    let total = (w as usize) * (h as usize);

    // Precompute segment age rank for rainbow/phosphor body gradient
    let mut seg_pos = vec![0u32; total];
    let body_len = sim.body.len().max(1) as u32;
    for i in 0..sim.body.len() {
        if let Some(cell) = sim.body.get_from_tail(i) {
            seg_pos[cell as usize] = i as u32 + 1;
        }
    }

    let max_heat = if show_heatmap && !sim.occ.heatmap.is_empty() {
        sim.occ.heatmap.iter().copied().max().unwrap_or(1).max(1)
    } else {
        1
    };

    let mut rgb = Vec::with_capacity(total * 3);
    for idx in 0..total {
        let kind = sim.occ.kind(idx as u32);
        let color: [u8; 3] = match kind {
            CellKind::Head => [255, 245, 130],
            CellKind::Tail => [40, 175, 195],
            CellKind::Body => {
                let rank = seg_pos[idx];
                let t = (rank as f64) / (body_len as f64);
                // Smooth teal -> emerald -> gold phosphor gradient along body from tail to head
                let r = (24.0 + 210.0 * t * t) as u8;
                let g = (145.0 + 100.0 * t) as u8;
                let b = (185.0 - 110.0 * t) as u8;
                [r, g, b]
            }
            CellKind::Food => [255, 72, 96],
            CellKind::Obstacle => [92, 98, 118],
            CellKind::Pickup => [120, 230, 255],
            CellKind::Hazard => [255, 128, 32],
            CellKind::Empty => {
                if show_heatmap && !sim.occ.heatmap.is_empty() && sim.occ.heatmap[idx] > 0 {
                    let v = ((sim.occ.heatmap[idx] as f64).ln_1p() / (max_heat as f64).ln_1p())
                        .clamp(0.0, 1.0);
                    [
                        (18.0 + 140.0 * v) as u8,
                        (24.0 + 52.0 * v) as u8,
                        (44.0 + 96.0 * v) as u8,
                    ]
                } else {
                    [11, 16, 24]
                }
            }
        };
        rgb.extend_from_slice(&color);
    }

    let png_bytes = encode_rgb_png(w, h, &rgb);
    write_atomic_bytes(path, &png_bytes)
}

/// Encodes an RGB24 buffer into a valid PNG using stored DEFLATE blocks (RFC 1950/1951).
pub fn encode_rgb_png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let row_bytes = (width as usize) * 3;
    let raw_stride = 1 + row_bytes;
    let raw_len = raw_stride * (height as usize);
    let mut raw = Vec::with_capacity(raw_len);
    for y in 0..height as usize {
        raw.push(0); // PNG filter type 0 (None)
        let start = y * row_bytes;
        raw.extend_from_slice(&rgb[start..start + row_bytes]);
    }

    // Wrap raw scanlines in stored zlib stream (CM=8, CINFO=7, FCHECK, 65535-byte stored blocks, Adler-32)
    let mut zlib = Vec::with_capacity(raw.len() + 64 + (raw.len() / 65535) * 5);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut pos = 0usize;
    while pos < raw.len() {
        let rem = raw.len() - pos;
        let chunk = rem.min(65535);
        let is_final = pos + chunk == raw.len();
        zlib.push(if is_final { 1 } else { 0 });
        let len16 = chunk as u16;
        let nlen16 = !len16;
        zlib.extend_from_slice(&len16.to_le_bytes());
        zlib.extend_from_slice(&nlen16.to_le_bytes());
        zlib.extend_from_slice(&raw[pos..pos + chunk]);
        pos += chunk;
    }
    let adler = adler32(&raw);
    zlib.extend_from_slice(&adler.to_be_bytes());

    let mut out = Vec::with_capacity(64 + zlib.len());
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(2); // color type 2 = RGB
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_png_chunk(&mut out, *b"IHDR", &ihdr);
    write_png_chunk(&mut out, *b"IDAT", &zlib);
    write_png_chunk(&mut out, *b"IEND", &[]);
    out
}

fn write_png_chunk(out: &mut Vec<u8>, tag: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&tag);
    out.extend_from_slice(data);
    let mut crc_buf = Vec::with_capacity(4 + data.len());
    crc_buf.extend_from_slice(&tag);
    crc_buf.extend_from_slice(data);
    let crc = crc32_ieee(&crc_buf);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65521;
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in data {
        a = (a + (byte as u32)) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}
