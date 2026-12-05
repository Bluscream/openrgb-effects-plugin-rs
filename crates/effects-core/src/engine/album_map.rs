//! "Only album-art colours" (Rust-only, any effect): a post-processing step that moves every
//! LED's output colour onto the current album palette while keeping its brightness.
//!
//! The colour's hue picks a position on a closed gradient through the palette colours (red at
//! the first colour, around the colour wheel through the others and back); grey and white
//! (no hue) take the first, dominant colour. The result is scaled so its brightest channel
//! equals the original's, so intensity and black stay as the effect drew them. On a track
//! change the old and new mappings cross-fade over [`super::instance::COLOR_FADE_MS`]; with no
//! palette, colours pass through unchanged. The effect itself never sees the mapped colours.

use super::instance::COLOR_FADE_MS;
use crate::color::Color;

/// Hue of `c` in 0..1 (0 for greys).
#[allow(clippy::cast_precision_loss, clippy::many_single_char_names)] // r, g, b: colour maths
fn hue(c: Color) -> f32 {
    let (r, g, b) = (f32::from(c.r), f32::from(c.g), f32::from(c.b));
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    if d <= 0.0 {
        return 0.0;
    }
    let h = if (max - r).abs() < f32::EPSILON {
        ((g - b) / d).rem_euclid(6.0)
    } else if (max - g).abs() < f32::EPSILON {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h / 6.0
}

/// The palette colour at position `t` (0..1) of a closed gradient through `palette`.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names // colour maths
)]
fn gradient(palette: &[Color], t: f32) -> (f32, f32, f32) {
    let n = palette.len();
    let x = t.rem_euclid(1.0) * n as f32;
    let i = (x.floor() as usize).min(n - 1);
    let f = x - i as f32;
    let (a, b) = (palette[i], palette[(i + 1) % n]);
    let mix = |p: u8, q: u8| f32::from(p) + (f32::from(q) - f32::from(p)) * f;
    (mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b))
}

/// `c` moved onto `palette`, brightness kept; unchanged without a palette.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn remap(c: Color, palette: &[Color]) -> Color {
    let value = c.r.max(c.g).max(c.b);
    if palette.is_empty() || value == 0 {
        return c;
    }
    let (r, g, b) = gradient(palette, hue(c));
    let peak = r.max(g).max(b).max(1.0);
    let scale = f32::from(value) / peak;
    let ch = |v: f32| (v * scale).round().clamp(0.0, 255.0) as u8;
    Color::new(ch(r), ch(g), ch(b))
}

/// The palette mapping of one effect, cross-fading when the palette changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlbumMap {
    from: Vec<Color>,
    to: Vec<Color>,
    start_ms: u64,
}

impl AlbumMap {
    /// Follows the current `palette` (starts a fade when it changed).
    pub fn update(&mut self, palette: &[Color], now_ms: u64) {
        if palette != self.to.as_slice() {
            self.from = std::mem::take(&mut self.to);
            self.to = palette.to_vec();
            self.start_ms = now_ms;
        }
    }

    /// `c` mapped at `now_ms`, blending the old and new palettes during a fade.
    #[must_use]
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub fn map(&self, c: Color, now_ms: u64) -> Color {
        let t =
            (now_ms.saturating_sub(self.start_ms) as f32 / COLOR_FADE_MS as f32).clamp(0.0, 1.0);
        let new = remap(c, &self.to);
        if t >= 1.0 {
            return new;
        }
        let old = remap(c, &self.from);
        let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Color::new(mix(old.r, new.r), mix(old.g, new.g), mix(old.b, new.b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(non_snake_case)]
    fn RED() -> Color {
        Color::new(255, 0, 0)
    }

    #[test]
    fn hue_picks_the_palette_position() {
        let p = [Color::new(200, 0, 0), Color::new(0, 0, 200)];
        // Red hue -> the first colour; cyan (hue 0.5) -> the second.
        assert_eq!(remap(RED(), &p), Color::new(255, 0, 0));
        assert_eq!(remap(Color::new(0, 255, 255), &p), Color::new(0, 0, 255));
    }

    #[test]
    fn brightness_and_black_are_kept() {
        let p = [Color::new(100, 50, 0)];
        assert_eq!(remap(Color::new(0, 128, 0), &p), Color::new(128, 64, 0));
        assert_eq!(remap(Color::BLACK, &p), Color::BLACK);
        // Grey takes the dominant colour at its own brightness.
        assert_eq!(remap(Color::new(50, 50, 50), &p), Color::new(50, 25, 0));
    }

    #[test]
    fn no_palette_passes_colours_through() {
        let c = Color::new(12, 34, 56);
        assert_eq!(remap(c, &[]), c);
        let m = AlbumMap::default();
        assert_eq!(m.map(c, 99_999), c);
    }

    #[test]
    fn palette_changes_cross_fade() {
        let mut m = AlbumMap::default();
        m.update(&[Color::new(0, 0, 200)], 0);
        m.update(&[Color::new(0, 0, 200)], 10_000); // unchanged: no new fade
        assert_eq!(m.map(RED(), 10_000), Color::new(0, 0, 255));
        m.update(&[Color::new(200, 0, 0)], 20_000);
        assert_eq!(m.map(RED(), 20_000), Color::new(0, 0, 255));
        assert_eq!(
            m.map(RED(), 20_000 + COLOR_FADE_MS / 2),
            Color::new(128, 0, 128)
        );
        assert_eq!(m.map(RED(), 20_000 + COLOR_FADE_MS), RED());
    }
}
