//! The visualizer's 256 x 64 drawing (`DrawPattern` and its helpers) and the zone grids
//! (`SetupLinearGrid` / `SetupMatrixGrid`), on raw `RGBColor` values like the C++: channels
//! packed without masking, so out-of-range products spill into the next channel as they do
//! there.

use crate::color::{Color, Hsv, hsv2rgb, hue_from_int, interpolate};
use crate::cpp;

/// Pixel columns.
pub const COLS: usize = 256;
/// Pixel rows.
pub const ROWS: usize = 64;
/// Row of the bar graph (linear zones).
pub const ROW_BAR_GRAPH: usize = 0;
/// Row of the single-colour strip (single-LED zones).
pub const ROW_SINGLE_COLOR: usize = 1;
/// First spectrograph row.
pub const ROW_SPECTROGRAPH_TOP: usize = 2;
/// Spectrograph rows.
pub const SPECTROGRAPH_ROWS: usize = ROWS - ROW_SPECTROGRAPH_TOP;

/// First animated pattern (`VISUALIZER_PATTERN_ANIM_RAINBOW_SINUSOIDAL`).
pub const PATTERN_ANIM_FIRST: i32 = 20;
/// `VISUALIZER_PATTERN_NOW_PLAYING_BARS`.
pub const PATTERN_NOW_PLAYING_BARS: i32 = 26;

/// `vis_pixels`: `pixels[y][x]` as one row-major buffer of `RGBColor` values.
pub type Pixels = Vec<u32>;

/// An all-black pixel buffer.
#[must_use]
pub fn pixels() -> Pixels {
    vec![0; COLS * ROWS]
}

/// `RGBGetRValue` / `RGBGetGValue` / `RGBGetBValue`.
#[must_use]
pub fn channels(c: u32) -> (i32, i32, i32) {
    let [r, g, b, _] = c.to_le_bytes();
    (i32::from(r), i32::from(g), i32::from(b))
}

/// `ToRGBColor(r, g, b)`: `(b << 16) | (g << 8) | r` on ints, without masking.
#[must_use]
#[allow(clippy::cast_sign_loss)] // the (RGBColor) cast of the macro
pub fn pack(r: i32, g: i32, b: i32) -> u32 {
    (b.wrapping_shl(16) | g.wrapping_shl(8) | r) as u32
}

/// MSVC's float-to-int conversion: truncation, `INT_MIN` for NaN and out-of-range values.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub fn to_int(v: f32) -> i32 {
    if v.is_finite() && v >= i32::MIN as f32 && v < i32::MAX as f32 {
        v as i32
    } else {
        i32::MIN
    }
}

/// `int(amount * channel)` for each channel, in the given output order.
#[must_use]
#[allow(clippy::cast_precision_loss)] // channels are 0..=255
pub fn scaled(amount: f32, c: u32, swap_red_blue: bool) -> u32 {
    let (red, green, blue) = channels(c);
    let ch = |v: i32| to_int(amount * v as f32);
    if swap_red_blue {
        pack(ch(blue), ch(green), ch(red))
    } else {
        pack(ch(red), ch(green), ch(blue))
    }
}

/// A `0xRRGGBB` constant of OpenRGB's `Colors.h`.
pub type Hex = u32;

const BLACK: Hex = 0x00_0000;
const WHITE: Hex = 0xff_ffff;
const RED: Hex = 0xff_0000;
const ORANGE: Hex = 0xff_a500;
const YELLOW: Hex = 0xff_ff00;
const LIME: Hex = 0x00_ff00;
const CYAN: Hex = 0x00_ffff;
const BLUE: Hex = 0x00_00ff;
const PURPLE: Hex = 0x80_0080;
const ELECTRIC_ULTRAMARINE: Hex = 0x40_00ff;

/// The solid colours of patterns 0–9 and single-colour modes 0–9, in enum order.
pub const SOLIDS: [Hex; 10] = [
    BLACK,
    WHITE,
    RED,
    ORANGE,
    YELLOW,
    LIME,
    CYAN,
    BLUE,
    PURPLE,
    ELECTRIC_ULTRAMARINE,
];

/// The colour a hex constant stands for (the C++ reads it back with swapped getters).
#[must_use]
#[allow(clippy::cast_possible_truncation)] // byte extraction
pub const fn hex_color(v: Hex) -> Color {
    Color::new((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// `(int)(bright * (255.0f / 100.0f))`.
#[allow(clippy::cast_precision_loss)] // 0..=100
fn bright255(bright: i32) -> i32 {
    to_int(bright as f32 * (255.0f32 / 100.0))
}

/// A pixel coordinate or count as `int`.
fn int(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// `(unsigned char)bright`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn uchar(v: i32) -> u8 {
    v as u8
}

fn fill(pixels: &mut Pixels, color: u32) {
    pixels.fill(color);
}

/// `DrawSolidColor`.
pub fn solid(bright: i32, color: Color, pixels: &mut Pixels) {
    let bright = bright255(bright);
    let ch = |v: u8| (bright * i32::from(v)) / 256;
    fill(pixels, pack(ch(color.r), ch(color.g), ch(color.b)));
}

/// `DrawSingleColorStatic`.
pub fn single_static(amplitude: f32, color: Color, out: &mut Pixels) {
    let a = clamp_amplitude(amplitude);
    #[allow(clippy::cast_precision_loss)]
    let ch = |v: u8| to_int(a * f32::from(v));
    let c = pack(ch(color.r), ch(color.g), ch(color.b));
    out[ROW_SINGLE_COLOR * COLS..(ROW_SINGLE_COLOR + 1) * COLS].fill(c);
}

/// The C++ amplitude clamp: `>= 1` gives 1, `<= 0` gives 0 (NaN passes through).
#[must_use]
pub fn clamp_amplitude(a: f32) -> f32 {
    // f32::clamp keeps NaN as well.
    a.clamp(0.0, 1.0)
}

/// `DrawSingleColorForeground`: static patterns follow the row the amplitude reaches,
/// animated ones (`frgd_mode >= ANIM_RAINBOW_SINUSOIDAL`) the single-colour row.
pub fn single_foreground(amplitude: f32, frgd_mode: i32, fg: &Pixels, out: &mut Pixels) {
    let a = clamp_amplitude(amplitude);
    let last = i32::try_from(ROW_SPECTROGRAPH_TOP + SPECTROGRAPH_ROWS - 1).unwrap_or(63);
    let top = i32::try_from(ROW_SPECTROGRAPH_TOP).unwrap_or(2);
    let idx = to_int(64.0 - a * 62.0).clamp(top, last);
    let idx = usize::try_from(idx).unwrap_or(ROW_SPECTROGRAPH_TOP);
    for x in 0..COLS {
        let in_color = if frgd_mode >= PATTERN_ANIM_FIRST {
            fg[ROW_SINGLE_COLOR * COLS + x]
        } else {
            fg[idx * COLS]
        };
        out[ROW_SINGLE_COLOR * COLS + x] = scaled(a, in_color, false);
    }
}

/// `DrawSingleColorBackground`.
pub fn single_background(amplitude: f32, bg: &Pixels, out: &mut Pixels) {
    let a = clamp_amplitude(amplitude);
    for x in 0..COLS {
        let i = ROW_SINGLE_COLOR * COLS + x;
        out[i] = scaled(a, bg[i], false);
    }
}

fn hsv_pixel(hue: i32, bright: i32) -> u32 {
    hsv2rgb(&Hsv {
        hue: hue_from_int(hue),
        saturation: 255,
        value: uchar(bright),
    })
    .to_openrgb()
}

/// `DrawSpectrumCycle`.
pub fn spectrum_cycle(bright: i32, step: f32, pixels: &mut Pixels) {
    fill(pixels, hsv_pixel(to_int(step), bright255(bright)));
}

/// The three sine channels of the sinusoidal patterns for a phase in degrees (float maths
/// with `sinf`, as the float overloads of `sin` compute them).
fn sine_rgb(degrees: i32) -> (i32, i32, i32) {
    #[allow(clippy::cast_precision_loss)] // |degrees| < 360
    let angle = ((degrees % 360) as f32 / 360.0) * 2.0 * cpp::pi::PI2;
    // 6.28f is exactly 2 * 3.14f (doubling keeps the nearest float).
    let third = (2.0 * cpp::pi::PI2) / 3.0;
    let ch = |a: f32| to_int(127.0 * (a.sin() + 1.0));
    (ch(angle), ch(angle - third), ch(angle + third))
}

/// `DrawSinusoidalCycle`.
pub fn sinusoidal_cycle(bright: i32, step: f32, pixels: &mut Pixels) {
    let bright = bright255(bright);
    let (r, g, b) = sine_rgb(to_int((360.0f32 / 255.0) - step));
    fill(
        pixels,
        pack((bright * r) / 256, (bright * g) / 256, (bright * b) / 256),
    );
}

/// `DrawRainbow`.
#[allow(clippy::cast_precision_loss)] // x < 256
pub fn rainbow(bright: i32, step: f32, pixels: &mut Pixels) {
    let bright = bright255(bright);
    for x in 0..COLS {
        let hue = to_int(step + (256 - x) as f32) % 360;
        let c = hsv_pixel(hue, bright);
        for y in 0..ROWS {
            pixels[y * COLS + x] = c;
        }
    }
}

/// `DrawRainbowSinusoidal`.
#[allow(clippy::cast_precision_loss)] // x < 256
pub fn rainbow_sinusoidal(bright: i32, step: f32, pixels: &mut Pixels) {
    let bright = bright255(bright);
    for x in 0..COLS {
        let (r, g, b) = sine_rgb(to_int((x as f32 * (360.0f32 / 255.0)) - step));
        let c = pack((bright * r) / 256, (bright * g) / 256, (bright * b) / 256);
        for y in 0..ROWS {
            pixels[y * COLS + x] = c;
        }
    }
}

/// `DrawColorWheel` around (`cx`, `cy`).
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ conversions
pub fn color_wheel(bright: i32, step: f32, cx: i32, cy: i32, pixels: &mut Pixels) {
    let bright = bright255(bright);
    for x in 0..COLS {
        for y in 0..ROWS {
            let (dx, dy) = (int(x) - cx, int(y) - cy);
            let angle = 180.0 + f64::from(dy).atan2(f64::from(dx)) * (180.0 / cpp::pi::PI5);
            let hue = step + ((angle as i32) % 360) as f32;
            pixels[y * COLS + x] = hsv_pixel(to_int(hue), bright);
        }
    }
}

/// `DrawHorizontalBars`: the bar graph row mirrors the colours from the middle, the other
/// rows stack them bottom to top.
#[allow(clippy::cast_precision_loss)] // small counts
pub fn horizontal_bars(bright: i32, colors: &[Color], pixels: &mut Pixels) {
    let bright = bright255(bright);
    let n = i32::try_from(colors.len()).unwrap_or(i32::MAX);
    let nf = n as f32;
    let px = |idx: i32| {
        // Out-of-range indices read past the C++ array; black here.
        usize::try_from(idx)
            .ok()
            .and_then(|i| colors.get(i))
            .map_or(0, |c| {
                let ch = |v: u8| (bright * i32::from(v)) / 256;
                pack(ch(c.r), ch(c.g), ch(c.b))
            })
    };
    for x in 0..COLS {
        for y in 0..ROWS {
            let idx = if y == ROW_BAR_GRAPH {
                if x < 128 {
                    to_int(nf - x as f32 * (nf / 128.0)).min(n - 1)
                } else {
                    to_int((x - 128) as f32 * (nf / 128.0))
                }
            } else {
                to_int(nf - y as f32 * (nf / 63.0))
            };
            pixels[y * COLS + x] = px(idx);
        }
    }
}

/// `DrawNowPlayingWave`: the palette interpolated around the width, moving with the step.
#[allow(clippy::cast_precision_loss)] // small counts
pub fn now_playing_wave(bright: i32, step: f32, palette: &[Color], pixels: &mut Pixels) {
    let n = palette.len();
    if n == 0 {
        return;
    }
    let nf = n as f32;
    let scale = bright as f32 / 100.0;
    for x in 0..COLS {
        let pos = (((x as f32 + step) / 256.0) * nf) % nf;
        let i = to_int(pos);
        let iu = usize::try_from(i.rem_euclid(i32::try_from(n).unwrap_or(1))).unwrap_or(0);
        let c = interpolate(palette[iu], palette[(iu + 1) % n], pos - i as f32);
        let ch = |v: u8| to_int(f32::from(v) * scale);
        let c = pack(ch(c.r), ch(c.g), ch(c.b));
        for y in 0..ROWS {
            pixels[y * COLS + x] = c;
        }
    }
}

/// The bar colours of the static patterns 10–19.
const BAR_PATTERNS: [&[Hex]; 10] = [
    &[RED, BLUE],
    &[CYAN, ORANGE],
    &[CYAN, PURPLE],
    &[CYAN, ELECTRIC_ULTRAMARINE],
    &[LIME, YELLOW, RED],
    &[LIME, WHITE, RED],
    &[BLUE, CYAN, WHITE],
    &[RED, WHITE, BLUE],
    &[RED, YELLOW, LIME, CYAN, BLUE, PURPLE],
    &[PURPLE, BLUE, CYAN, LIME, YELLOW, RED],
];

/// `DrawPattern`. Unknown patterns (an invalid saved index) leave the buffer as it was.
pub fn pattern(pattern: i32, bright: i32, step: f32, palette: &[Color], pixels: &mut Pixels) {
    match pattern {
        0..=9 => solid(
            bright,
            hex_color(SOLIDS[usize::try_from(pattern).unwrap_or(0)]),
            pixels,
        ),
        10..=19 => {
            let hexes = BAR_PATTERNS[usize::try_from(pattern - 10).unwrap_or(0)];
            let colors: Vec<Color> = hexes.iter().map(|h| hex_color(*h)).collect();
            horizontal_bars(bright, &colors, pixels);
        }
        20 => rainbow_sinusoidal(bright, step, pixels),
        21 => rainbow(bright, step, pixels),
        22 => color_wheel(bright, step, 128, 32, pixels),
        23 => color_wheel(bright, step, 128, 64, pixels),
        24 => spectrum_cycle(bright, step, pixels),
        25 => sinusoidal_cycle(bright, step, pixels),
        26 => horizontal_bars(bright, palette, pixels),
        27 => now_playing_wave(bright, step, palette, pixels),
        _ => {}
    }
}

/// `SetupLinearGrid`: the pixel column each LED of a strip shows.
#[must_use]
#[allow(clippy::cast_precision_loss)] // LED counts
pub fn linear_grid(count: usize) -> Vec<i32> {
    let n = i32::try_from(count).unwrap_or(i32::MAX);
    if n % 2 == 0 {
        // (int)(x * (256 / n)) + (128 / n), stored in an int: float sum, truncated.
        (0..n)
            .map(|x| to_int(to_int(x as f32 * (256.0 / n as f32)) as f32 + 128.0 / n as f32))
            .collect()
    } else {
        (0..n)
            .map(|x| {
                if x == n / 2 {
                    128
                } else if x < n / 2 + 1 {
                    n / 2 + (x + 1) * (256 / (n + 1))
                } else {
                    (n / 2 + 1) + x * (256 / (n + 1))
                }
            })
            .collect()
    }
}

/// `SetupMatrixGrid`: the pixel column of each matrix column and the row of each matrix row.
#[must_use]
#[allow(clippy::cast_precision_loss)] // LED counts
pub fn matrix_grid(x_count: usize, y_count: usize) -> (Vec<i32>, Vec<i32>) {
    let n = i32::try_from(x_count).unwrap_or(i32::MAX);
    let cols = COLS as f32;
    let xs = (0..n)
        .map(|x| {
            let xf = x as f32;
            if n < 10 {
                let w = cols / n as f32;
                to_int(xf * w + 0.5 * w)
            } else {
                let w = cols / (n - 1) as f32;
                if x < n / 2 {
                    to_int(xf * w + 0.5 * w)
                } else {
                    to_int(xf * w - 0.5 * w)
                }
            }
        })
        .collect();
    let rows = SPECTROGRAPH_ROWS as f32;
    let yc = y_count as f32;
    let ys = (0..y_count)
        .map(|y| {
            let h = rows / yc;
            to_int(ROW_SPECTROGRAPH_TOP as f32 + y as f32 * h + 0.5 * h)
        })
        .collect();
    (xs, ys)
}

/// `pixels[y][x]` with the C++'s flat-array reads past a row (black past the buffer).
#[must_use]
pub fn at(pixels: &Pixels, y: i32, x: i32) -> Color {
    let i = i64::from(y) * i64::from(int(COLS)) + i64::from(x);
    usize::try_from(i)
        .ok()
        .and_then(|i| pixels.get(i))
        .map_or(Color::BLACK, |c| Color::from_openrgb(*c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_does_not_mask_overflowing_channels() {
        assert_eq!(pack(300, 0, 0), 0x0000_012C);
        assert_eq!(Color::from_openrgb(pack(300, 0, 0)), Color::new(44, 1, 0));
        assert_eq!(scaled(1.5, pack(200, 0, 10), true), pack(15, 0, 300));
    }

    #[test]
    fn solid_colors_use_the_hex_constants() {
        let mut p = pixels();
        solid(100, hex_color(ORANGE), &mut p);
        // bright 255: 255 * 255 / 256 = 254, 255 * 165 / 256 = 164
        assert_eq!(Color::from_openrgb(p[0]), Color::new(254, 164, 0));
        solid(50, hex_color(WHITE), &mut p);
        // (int)(50 * 2.55f) = 127; 127 * 255 / 256 = 126
        assert_eq!(Color::from_openrgb(p[100]), Color::new(126, 126, 126));
    }

    #[test]
    fn horizontal_bars_mirror_the_bar_row() {
        let mut p = pixels();
        pattern(14, 100, 0.0, &[], &mut p); // lime / yellow / red
        let row0 = |x: i32| at(&p, 0, x);
        assert_eq!(row0(0), Color::new(254, 0, 0), "left end: last colour");
        assert_eq!(row0(127), Color::new(0, 254, 0), "middle: first colour");
        assert_eq!(row0(128), Color::new(0, 254, 0));
        assert_eq!(row0(255), Color::new(254, 0, 0));
        assert_eq!(
            at(&p, 63, 5),
            Color::new(0, 254, 0),
            "bottom row: first colour"
        );
        assert_eq!(at(&p, 2, 5), Color::new(254, 0, 0), "top rows: last colour");
    }

    #[test]
    fn animated_patterns_at_a_fixed_step() {
        let mut p = pixels();
        spectrum_cycle(100, 120.0, &mut p);
        assert_eq!(Color::from_openrgb(p[0]), Color::new(0, 255, 0));
        rainbow(100, 0.0, &mut p);
        // x = 136: hue (256 - 136) % 360 = 120
        assert_eq!(at(&p, 10, 136), Color::new(0, 255, 0));
        rainbow_sinusoidal(100, 0.0, &mut p);
        // x = 0: red = (int)(127 * (sinf(0) + 1)) = 127 -> 255 * 127 / 256 = 126
        assert_eq!(at(&p, 0, 0).r, 126);
        color_wheel(100, 0.0, 128, 32, &mut p);
        // straight right of the centre: atan2(0, 1) = 0 -> hue 180
        assert_eq!(at(&p, 32, 200), Color::new(0, 255, 255));
    }

    #[test]
    fn now_playing_wave_interpolates_the_palette() {
        let mut p = pixels();
        let pal = [Color::new(255, 0, 0), Color::new(0, 0, 255)];
        now_playing_wave(100, 0.0, &pal, &mut p);
        assert_eq!(at(&p, 0, 0), Color::new(255, 0, 0));
        // x = 64: pos 0.5 -> halfway, Interpolate truncates 127.5
        assert_eq!(at(&p, 5, 64), Color::new(127, 0, 127));
    }

    #[test]
    fn grids_match_the_cpp_scaling() {
        assert_eq!(linear_grid(4), vec![32, 96, 160, 224]);
        assert_eq!(linear_grid(3), vec![65, 128, 130]);
        assert_eq!(linear_grid(1), vec![128]);
        let (xs, ys) = matrix_grid(4, 2);
        assert_eq!(xs, vec![32, 96, 160, 224]);
        assert_eq!(ys, vec![17, 48]);
        let (xs, _) = matrix_grid(12, 1);
        // n >= 10: 256 / 11 per column, +half before the middle, -half after
        assert_eq!((xs[0], xs[7], xs[11]), (11, 151, 244));
    }

    #[test]
    fn single_color_modes() {
        let mut fg = pixels();
        pattern(14, 100, 0.0, &[], &mut fg);
        let mut out = pixels();
        single_foreground(0.5, 14, &fg, &mut out);
        // idx = (int)(64 - 31) = 33: row 33 of green/yellow/red is yellow
        assert_eq!(at(&out, 1, 7), Color::new(127, 127, 0));
        single_static(2.0, hex_color(BLUE), &mut out);
        assert_eq!(at(&out, 1, 0), Color::new(0, 0, 255));
        single_background(0.0, &fg, &mut out);
        assert_eq!(at(&out, 1, 3), Color::BLACK);
    }
}
