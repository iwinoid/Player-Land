//! Rebuild the Windows resources from the same vector used in the player.
//! Run from IslandPreview with cargo run --release --example icon.
use std::{error::Error, fs, io::Write, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let (w, h, pixels) = rune::image::svg_rgba(&fs::read(assets.join("player-land.svg"))?, 1024)?;
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    let mut header = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for n in sizes {
        let mut rgba = rune::image::downsample_rgba(w, h, &pixels, n, n)?;
        let mask_width = n.div_ceil(32) * 4;
        let offset = 6 + 16 * sizes.len() + images.len();
        let bytes = n * (n * 4 + mask_width);
        header.write_all(&[n as u8, n as u8, 0, 0, 1, 0, 32, 0])?;
        header.write_all(&(40 + bytes).to_le_bytes())?;
        header.write_all(&(offset as u32).to_le_bytes())?;
        // ICO stores bottom-up BGRA plus a 1-bit transparency mask.
        for field in [40, n, n * 2, (32 << 16) | 1, 0, bytes, 0, 0, 0, 0] {
            images.write_all(&field.to_le_bytes())?;
        }
        let mut mask = vec![0u8; (mask_width * n) as usize];
        for (y, row) in rgba.chunks_exact_mut(n as usize * 4).rev().enumerate() {
            for (x, px) in row.chunks_exact_mut(4).enumerate() {
                px.swap(0, 2);
                if px[3] == 0 {
                    mask[y * mask_width as usize + x / 8] |= 128 >> (x % 8);
                }
            }
            images.write_all(row)?;
        }
        images.write_all(&mask)?;
    }
    header.extend(images);
    fs::write(assets.join("ktp.ico"), header)?;
    Ok(())
}
