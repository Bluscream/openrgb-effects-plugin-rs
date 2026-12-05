//! Album-art palette extraction (`Palette`): median cut over a 64 x 64 sample, near-duplicates
//! merged, the most vibrant colour moved first.
//!
//! Differences from the C++: `std::nth_element` and `std::sort` leave equal elements in an
//! unspecified order; here the selection is `select_nth_unstable_by` and the box sort is stable,
//! so images with many ties can split differently. The sample uses nearest-neighbour picks at
//! pixel centres, like `QImage::scaled(.., Qt::FastTransformation)`.

use crate::color::Color;

const SAMPLE_SIZE: usize = 64;
const MIN_DISTANCE_2: i32 = 24 * 24;

/// Colours `PaletteRGB`-style effects use (`NowPlayingService::PALETTE_SIZE`).
pub const PALETTE_SIZE: usize = 6;

/// An RGBA image (row by row, 4 bytes per pixel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba {
    /// Width in pixels
    pub width: usize,
    /// Height in pixels
    pub height: usize,
    /// `width * height * 4` bytes
    pub data: Vec<u8>,
}

type Pixel = [i32; 3];

fn widest_channel(pixels: &[Pixel]) -> (usize, i32) {
    let mut lo = [255; 3];
    let mut hi = [0; 3];
    for p in pixels {
        for c in 0..3 {
            lo[c] = lo[c].min(p[c]);
            hi[c] = hi[c].max(p[c]);
        }
    }
    let mut best = 0;
    for c in 1..3 {
        if hi[c] - lo[c] > hi[best] - lo[best] {
            best = c;
        }
    }
    (best, hi[best] - lo[best])
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // averages of bytes
fn average(pixels: &[Pixel]) -> Color {
    let mut sum = [0i64; 3];
    for p in pixels {
        for c in 0..3 {
            sum[c] += i64::from(p[c]);
        }
    }
    let n = i64::try_from(pixels.len().max(1)).unwrap_or(1);
    Color::new((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8)
}

fn distance2(a: Color, b: Color) -> i32 {
    let d = |x: u8, y: u8| i32::from(x) - i32::from(y);
    let (dr, dg, db) = (d(a.r, b.r), d(a.g, b.g), d(a.b, b.b));
    dr * dr + dg * dg + db * db
}

/// The opaque pixels of a 64 x 64 nearest-neighbour sample.
fn sample(image: &Rgba) -> Vec<Pixel> {
    let mut pixels = Vec::with_capacity(SAMPLE_SIZE * SAMPLE_SIZE);
    if image.width == 0 || image.height == 0 || image.data.len() < image.width * image.height * 4 {
        return pixels;
    }
    for y in 0..SAMPLE_SIZE {
        let sy = ((2 * y + 1) * image.height) / (2 * SAMPLE_SIZE);
        for x in 0..SAMPLE_SIZE {
            let sx = ((2 * x + 1) * image.width) / (2 * SAMPLE_SIZE);
            let i = (sy * image.width + sx) * 4;
            let px = &image.data[i..i + 4];
            if px[3] >= 128 {
                pixels.push([px[0].into(), px[1].into(), px[2].into()]);
            }
        }
    }
    pixels
}

/// `Palette::Extract`: up to `max_colors` distinct colours, most common first.
#[must_use]
pub fn extract(image: &Rgba, max_colors: usize) -> Vec<Color> {
    let mut pixels = sample(image);
    if pixels.is_empty() || max_colors == 0 {
        return Vec::new();
    }
    // Boxes as ranges into `pixels`.
    let mut boxes: Vec<std::ops::Range<usize>> = Vec::with_capacity(max_colors * 2);
    boxes.push(0..pixels.len());
    let target = max_colors * 2;
    while boxes.len() < target {
        let mut best: Option<(usize, usize)> = None;
        let mut best_range = 0;
        for (i, b) in boxes.iter().enumerate() {
            if b.len() < 2 {
                continue;
            }
            let (chan, range) = widest_channel(&pixels[b.clone()]);
            if range > best_range {
                best_range = range;
                best = Some((i, chan));
            }
        }
        let Some((index, chan)) = best else { break };
        let b = boxes[index].clone();
        let half = b.len() / 2;
        pixels[b.clone()].select_nth_unstable_by(half, |x, y| x[chan].cmp(&y[chan]));
        let mid = b.start + half;
        boxes[index] = b.start..mid;
        boxes.push(mid..b.end);
    }
    boxes.sort_by_key(|b| std::cmp::Reverse(b.len()));
    let mut result: Vec<Color> = Vec::new();
    for b in boxes {
        let color = average(&pixels[b]);
        if !result.iter().any(|c| distance2(*c, color) < MIN_DISTANCE_2) {
            result.push(color);
        }
        if result.len() >= max_colors {
            break;
        }
    }
    result
}

/// `Palette::PickVibrant`: saturated colours with a mid-high value score best.
#[must_use]
pub fn pick_vibrant(colors: &[Color]) -> Option<usize> {
    let mut best = None;
    let mut best_score = -1.0f32;
    for (i, c) in colors.iter().enumerate() {
        let max = c.r.max(c.g).max(c.b);
        let min = c.r.min(c.g).min(c.b);
        let s = if max == 0 {
            0.0
        } else {
            f32::from(max - min) / f32::from(max)
        };
        let v = f32::from(max) / 255.0;
        let score = s * (1.0 - (v - 0.8).abs());
        if score > best_score {
            best_score = score;
            best = Some(i);
        }
    }
    best
}

/// `Palette::ExtractForLighting`: [`extract`] with the vibrant colour moved to the front.
#[must_use]
pub fn extract_for_lighting(image: &Rgba, max_colors: usize) -> Vec<Color> {
    let mut colors = extract(image, max_colors);
    if let Some(v) = pick_vibrant(&colors)
        && v > 0
    {
        colors[..=v].rotate_right(1);
    }
    colors
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: usize, height: usize, f: impl Fn(usize, usize) -> [u8; 4]) -> Rgba {
        let mut data = Vec::new();
        for y in 0..height {
            for x in 0..width {
                data.extend_from_slice(&f(x, y));
            }
        }
        Rgba {
            width,
            height,
            data,
        }
    }

    #[test]
    fn flat_images_give_one_colour() {
        let img = image(10, 10, |_, _| [10, 200, 30, 255]);
        assert_eq!(extract(&img, 6), vec![Color::new(10, 200, 30)]);
    }

    #[test]
    fn halves_split_and_vibrant_goes_first() {
        // Left half grey (more pixels), right third bright red.
        let img = image(90, 30, |x, _| {
            if x < 60 {
                [128, 128, 128, 255]
            } else {
                [230, 20, 20, 255]
            }
        });
        let colors = extract_for_lighting(&img, 6);
        assert_eq!(colors.len(), 2);
        assert_eq!(colors[0], Color::new(230, 20, 20));
        assert_eq!(colors[1], Color::new(128, 128, 128));
    }

    #[test]
    fn transparent_pixels_are_ignored() {
        let img = image(8, 8, |_, _| [255, 0, 0, 0]);
        assert_eq!(extract(&img, 6), Vec::<Color>::new());
    }
}
