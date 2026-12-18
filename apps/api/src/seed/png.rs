//! A tiny PNG encoder for seed evidence, so the demo has real screenshots to
//! show without a binary fixture in the repository or an image dependency.
//!
//! It writes 8-bit RGB with no filtering and "stored" (uncompressed) deflate
//! blocks: valid PNG that every browser opens, just not small. Fine for a few
//! seed images of a couple hundred kilobytes.

use anyhow::{Context, Result};

/// An RGB canvas to draw rectangles on.
#[derive(Debug, Clone)]
pub struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<[u8; 3]>,
}

impl Canvas {
    pub fn new(width: u32, height: u32, background: [u8; 3]) -> Self {
        Self {
            width,
            height,
            pixels: vec![background; (width * height) as usize],
        }
    }

    /// Fills a rectangle, clipped to the canvas.
    pub fn fill(&mut self, x: u32, y: u32, width: u32, height: u32, color: [u8; 3]) {
        let right = (x + width).min(self.width);
        let bottom = (y + height).min(self.height);
        for row in y.min(self.height)..bottom {
            for column in x.min(self.width)..right {
                self.pixels[(row * self.width + column) as usize] = color;
            }
        }
    }

    /// The image as PNG bytes.
    pub fn to_png(&self) -> Result<Vec<u8>> {
        let mut raw = Vec::with_capacity(self.pixels.len() * 3 + self.height as usize);
        for row in self.pixels.chunks(self.width as usize) {
            raw.push(0); // filter: none
            for pixel in row {
                raw.extend_from_slice(pixel);
            }
        }

        let mut header = Vec::with_capacity(13);
        header.extend_from_slice(&self.width.to_be_bytes());
        header.extend_from_slice(&self.height.to_be_bytes());
        // Bit depth 8, colour type 2 (RGB), deflate, adaptive filtering, no interlace.
        header.extend_from_slice(&[8, 2, 0, 0, 0]);

        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        chunk(&mut png, b"IHDR", &header)?;
        chunk(&mut png, b"IDAT", &zlib_stored(&raw)?)?;
        chunk(&mut png, b"IEND", &[])?;
        Ok(png)
    }
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) -> Result<()> {
    let length = u32::try_from(data.len()).context("PNG chunk over 4 GiB")?;
    out.extend_from_slice(&length.to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
    Ok(())
}

/// A zlib stream made of stored deflate blocks.
fn zlib_stored(data: &[u8]) -> Result<Vec<u8>> {
    const BLOCK: usize = 65_535;
    let mut out = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = if data.is_empty() {
        vec![&[]]
    } else {
        data.chunks(BLOCK).collect()
    };
    let last_index = blocks.len() - 1;
    for (index, block) in blocks.into_iter().enumerate() {
        out.push(u8::from(index == last_index));
        let length = u16::try_from(block.len())?;
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    Ok(out)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let (mut a, mut b) = (1_u32, 0_u32);
    for &byte in data {
        a = (a + u32::from(byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::evidence::{EvidenceKind, sniff};

    #[test]
    fn checksums_match_known_values() {
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn writes_a_png_the_upload_rules_accept() {
        let mut canvas = Canvas::new(300, 250, [20, 22, 30]);
        canvas.fill(0, 0, 300, 24, [90, 100, 200]);
        canvas.fill(290, 240, 50, 50, [255, 0, 0]);
        let png = canvas.to_png().unwrap();
        assert_eq!(sniff(&png), Some(EvidenceKind::Png));
        // Signature, IHDR with the size, and IEND at the end.
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[16..20], &300_u32.to_be_bytes());
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
        // 250 rows of 1 + 900 bytes need two stored blocks.
        assert!(png.len() > 250 * 901);
    }
}
