//! Regenerate assets/MoRead.ico with a standalone Rust compiler.
#[path = "../src/icon.rs"]
mod icon;

fn frame(n: usize) -> Vec<u8> {
    let pixels = icon::raster(n);
    let mut dib = Vec::new();
    for v in [
        40u32,
        n as u32,
        2 * n as u32,
        0x200001,
        0,
        (n * n * 4) as u32,
        0,
        0,
        0,
        0,
    ] {
        dib.extend(v.to_le_bytes());
    }
    let stride = n.div_ceil(32) * 4;
    let mut mask = vec![0; stride * n];
    for (y, row) in pixels.chunks_exact(n).rev().enumerate() {
        for (x, pixel) in row.iter().enumerate() {
            dib.extend(pixel.to_le_bytes());
            if pixel >> 24 == 0 {
                mask[y * stride + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    dib.extend(mask);
    dib
}

fn main() -> std::io::Result<()> {
    let sizes = [16, 20, 24, 28, 32, 40, 48, 56, 64, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut frames = Vec::new();
    for n in sizes {
        let bitmap = frame(n);
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((bitmap.len() as u32).to_le_bytes());
        ico.extend(((6 + sizes.len() * 16 + frames.len()) as u32).to_le_bytes());
        frames.extend(bitmap);
    }
    ico.extend(frames);
    std::fs::create_dir_all("assets")?;
    std::fs::write("assets/MoRead.ico", ico)
}
