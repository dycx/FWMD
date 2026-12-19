//! Straight-alpha ARGB. The same book is drawn at native resolution for
//! the window chrome and each Windows icon, without a bitmap dependency.
pub fn raster(side: usize) -> Vec<u32> {
    let mut pixels = Vec::with_capacity(side * side);
    let gap = (0.58 / side as f32).max(0.023);
    for y in 0..side {
        for x in 0..side {
            let mut rgb = [0u32; 3];
            let mut coverage = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let u = (x as f32 + (sx as f32 + 0.5) * 0.25) / side as f32;
                    let v = (y as f32 + (sy as f32 + 0.5) * 0.25) / side as f32;
                    let dx = (u - 0.5).abs();
                    let dy = (v - 0.5).abs();
                    if (dx - 0.26).max(0.).powi(2) + (dy - 0.26).max(0.).powi(2) > 0.24 * 0.24 {
                        continue;
                    }
                    // The pages turn down at the spine. Leave one pixel of
                    // separation even on a 16 px title bar.
                    let fold = (1. - dx / 0.33).max(0.);
                    let top = 0.218 + 0.145 * fold * fold;
                    let page = dx >= gap && dx < 0.33 && v >= top && v < top + 0.472;
                    let shade = 0.32 * u + 0.68 * v;
                    let color = if page && u < 0.5 {
                        [255, 255, 251]
                    } else if page && u < 0.70 && u > 0.60 && v < 0.51 - (0.65 - u).abs() {
                        [8, 104, 99] // bookmark
                    } else if page {
                        [(217. - 100. * fold) as u32, 251, (238. - 20. * fold) as u32]
                    } else {
                        [5, (162. - 82. * shade) as u32, (139. - 48. * shade) as u32]
                    };
                    for (sum, value) in rgb.iter_mut().zip(color) {
                        *sum += value;
                    }
                    coverage += 1;
                }
            }
            let n = coverage.max(1);
            pixels.push(
                ((coverage * 255 + 8) / 16) << 24
                    | (rgb[0] / n) << 16
                    | (rgb[1] / n) << 8
                    | rgb[2] / n,
            );
        }
    }
    pixels
}

#[cfg(test)]
#[test]
#[ignore = "writes a local multi-DPI preview"]
fn icon_preview() {
    use crate::paint::{DARK, LIGHT, blend};
    let mut rgb = Vec::new();
    const WIDTH: usize = 480;
    const HEIGHT: usize = 88;
    for background in [LIGHT[0], DARK[0]] {
        let mut strip = vec![background; WIDTH * HEIGHT];
        for (i, side) in [16, 20, 24, 28, 32, 40, 48, 56, 64].into_iter().enumerate() {
            let left = [24, 56, 94, 136, 184, 238, 298, 366, 442][i] - side / 2;
            for (j, pixel) in raster(side).into_iter().enumerate() {
                let pos = ((HEIGHT - side) / 2 + j / side) * WIDTH + left + j % side;
                strip[pos] = blend(background, pixel & 0xffffff, pixel >> 24);
            }
        }
        rgb.extend(
            strip
                .iter()
                .flat_map(|p| p.to_be_bytes().into_iter().skip(1)),
        );
    }
    std::fs::create_dir_all("runs/quote").unwrap();
    image::save_buffer(
        "runs/quote/icons.png",
        &rgb,
        WIDTH as u32,
        (HEIGHT * 2) as u32,
        image::ColorType::Rgb8,
    )
    .unwrap();
}

#[cfg(test)]
#[test]
fn icon_frames_match_app() {
    let ico = include_bytes!("../assets/MoRead.ico");
    let u32_at = |p: usize| u32::from_le_bytes(ico[p..p + 4].try_into().unwrap()) as usize;
    let sizes = [16, 20, 24, 28, 32, 40, 48, 56, 64, 256];
    assert_eq!(&ico[..6], &[0, 0, 1, 0, sizes.len() as u8, 0]);
    for (i, n) in sizes.into_iter().enumerate() {
        let p = 6 + i * 16;
        assert_eq!(ico[p..p + 2], [n as u8; 2]);
        let offset = u32_at(p + 12);
        assert_eq!(u32_at(offset + 4), n);
        assert_eq!(u32_at(offset + 8), n * 2);
        let pixels = raster(n);
        assert_eq!(pixels[0], 0);
        for (j, pixel) in pixels.iter().enumerate() {
            let x = j % n;
            let y = n - 1 - j / n;
            let pos = offset + 40 + 4 * (y * n + x);
            assert_eq!(u32_at(pos), *pixel as usize);
        }
    }
}
