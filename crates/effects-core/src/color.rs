//! Colour maths, ported operation for operation from the C++ plugin's `ColorUtils` and
//! OpenRGB's integer `hsv.cpp`, including their integer truncation and wrap-around, so effects
//! produce the same LED values.

use fastrand::Rng;
pub use openrgb_plugin_core::Color;

/// OpenRGB's `hsv_t`: hue in degrees (stored unsigned, taken modulo 360 when converted),
/// saturation and value 0–255.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Hsv {
    /// Hue; any value, wraps modulo 360 like the C++ `unsigned int` field
    pub hue: u32,
    /// Saturation 0–255
    pub saturation: u8,
    /// Value 0–255
    pub value: u8,
}

impl Hsv {
    /// A fully saturated, full-value hue.
    #[must_use]
    pub const fn hue(hue: u32) -> Self {
        Self {
            hue,
            saturation: 255,
            value: 255,
        }
    }
}

/// C++ `unsigned int hue = int_value`: negative values wrap around 2^32.
#[must_use]
#[allow(clippy::cast_sign_loss)] // the wrap-around is the behaviour being reproduced
pub const fn hue_from_int(hue: i32) -> u32 {
    hue as u32
}

/// C++ float-to-`unsigned int` conversion as MSVC performs it: truncate toward zero through a
/// 64-bit integer, keep the low 32 bits.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // reproduces C++ conversion
pub fn hue_from_f32(hue: f32) -> u32 {
    hue as i64 as u32
}

/// C++ float-to-`unsigned char` conversion (truncate, keep the low 8 bits).
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // reproduces C++ conversion
pub fn u8_from_f64(v: f64) -> u8 {
    v as i64 as u8
}

/// `rgb2hsv` from OpenRGB's `hsv.cpp`.
#[must_use]
#[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)] // ranges proven below
// Keeps hsv.cpp's one-letter names so the port can be checked line by line.
#[allow(clippy::many_single_char_names)]
pub fn rgb2hsv(color: Color) -> Hsv {
    let (r, g, b) = (i32::from(color.r), i32::from(color.g), i32::from(color.b));
    let m = r.min(g).min(b);
    let big_m = r.max(g).max(b);
    let delta = big_m - m;
    if delta == 0 {
        // Achromatic: hue "undefined" (-1 stored unsigned).
        return Hsv {
            hue: hue_from_int(-1),
            saturation: 0,
            value: big_m as u8,
        };
    }
    let mut h = if r == big_m {
        ((g - b) * 60) / delta
    } else if g == big_m {
        ((b - r) * 60) / delta + 120
    } else {
        ((r - g) * 60) / delta + 240
    };
    if h < 0 {
        h += 360;
    }
    Hsv {
        hue: h as u32,
        // (256 * delta - 8) / M stays within 0..=255 because delta <= M.
        saturation: ((256 * delta - 8) / big_m) as u8,
        value: big_m as u8,
    }
}

/// `hsv2rgb` from OpenRGB's `hsv.cpp`.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
// C++ unsigned char stores
// Keeps hsv.cpp's one-letter names so the port can be checked line by line.
#[allow(clippy::many_single_char_names)]
pub fn hsv2rgb(hsv: &Hsv) -> Color {
    if hsv.saturation == 0 {
        return Color::new(hsv.value, hsv.value, hsv.value);
    }
    let h = (hsv.hue % 360).cast_signed();
    let s = i32::from(hsv.saturation);
    let v = i32::from(hsv.value);
    let i = h / 60;
    let p = ((256 * v - s * v) / 256) as u8;
    let vv = v as u8;
    if i & 1 == 1 {
        let q = ((256 * 60 * v - h * s * v + 60 * s * v * i) / (256 * 60)) as u8;
        match i {
            1 => Color::new(q, vv, p),
            3 => Color::new(p, q, vv),
            _ => Color::new(vv, p, q),
        }
    } else {
        let t = ((256 * 60 * v + h * s * v - 60 * s * v * (i + 1)) / (256 * 60)) as u8;
        match i {
            0 => Color::new(vv, t, p),
            2 => Color::new(p, vv, t),
            _ => Color::new(t, p, vv),
        }
    }
}

/// `ColorUtils::FromHue`.
#[must_use]
pub fn from_hue(hue: i32) -> Color {
    hsv2rgb(&Hsv::hue(hue_from_int(hue)))
}

/// `ColorUtils::RandomHSVColor`: random hue, full saturation and value.
#[must_use]
pub fn random_hsv(rng: &mut Rng) -> Hsv {
    Hsv::hue(rng.u32(0..360))
}

/// `ColorUtils::RandomRGBColor`.
#[must_use]
pub fn random_rgb(rng: &mut Rng) -> Color {
    hsv2rgb(&random_hsv(rng))
}

/// `ColorUtils::Enlight`: scales the HSV value.
#[must_use]
pub fn enlight(color: Color, value: f64) -> Color {
    let mut hsv = rgb2hsv(color);
    hsv.value = u8_from_f64(f64::from(hsv.value) * value);
    hsv2rgb(&hsv)
}

/// `ColorUtils::Saturate`: scales the HSV saturation.
#[must_use]
pub fn saturate(color: Color, value: f32) -> Color {
    let mut hsv = rgb2hsv(color);
    hsv.saturation = u8_from_f64(f64::from(f32::from(hsv.saturation) * value));
    hsv2rgb(&hsv)
}

/// `ColorUtils::Invert`.
#[must_use]
pub fn invert(color: Color) -> Color {
    Color::new(255 - color.r, 255 - color.g, 255 - color.b)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++: (int)float, then unsigned char
fn interpolate_channel(a: u8, b: u8, x: f32) -> u8 {
    ((f32::from(i16::from(b) - i16::from(a)) * x + f32::from(a)) as i32) as u8
}

/// `ColorUtils::Interpolate`: `fraction` 0 gives `c1`, 1 gives `c2`.
#[must_use]
pub fn interpolate(c1: Color, c2: Color, fraction: f32) -> Color {
    Color::new(
        interpolate_channel(c1.r, c2.r, fraction),
        interpolate_channel(c1.g, c2.g, fraction),
        interpolate_channel(c1.b, c2.b, fraction),
    )
}

/// The blend modes of the Layers effect (`ColorBlendFn`, same order and indices).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(missing_docs)] // the names are the documentation
pub enum BlendFn {
    #[default]
    Multiply = 0,
    Screen = 1,
    Overlay = 2,
    Dodge = 3,
    Burn = 4,
    Mask = 5,
    Lighten = 6,
    Darken = 7,
    Exclusive = 8,
    Difference = 9,
}

impl BlendFn {
    /// Every mode, by index.
    pub const ALL: [Self; 10] = [
        Self::Multiply,
        Self::Screen,
        Self::Overlay,
        Self::Dodge,
        Self::Burn,
        Self::Mask,
        Self::Lighten,
        Self::Darken,
        Self::Exclusive,
        Self::Difference,
    ];

    /// UI names (`COLOR_BLEND_FN_NAMES`).
    pub const NAMES: [&'static str; 10] = [
        "Multiply",
        "Screen",
        "Overlay",
        "Dodge",
        "Burn",
        "Mask",
        "Lighten",
        "Darken",
        "Exclusive",
        "Difference",
    ];

    /// The mode stored under `index`, if any.
    #[must_use]
    pub fn from_index(index: i64) -> Option<Self> {
        usize::try_from(index)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
    }

    /// `ColorUtils::ApplyColorBlendFn`.
    #[must_use]
    pub fn apply(self, c1: Color, c2: Color) -> Color {
        let per = |f: fn(i32, i32) -> i32| channelwise(c1, c2, f);
        match self {
            Self::Multiply => per(|a, b| b * a / 255),
            Self::Screen => per(|a, b| 255 - (((255 - b) * (255 - a)) >> 8)),
            Self::Overlay => per(|a, b| {
                if 128 > a {
                    2 * b * a / 255
                } else {
                    255 - 2 * (255 - a) * (255 - b) / 255
                }
            }),
            Self::Dodge => per(|a, b| {
                if a == 255 {
                    a
                } else {
                    255.min((b << 8) / (255 - a))
                }
            }),
            Self::Burn => per(|a, b| {
                if a == 0 {
                    a
                } else {
                    0.max(255 - ((255 - b) << 8) / a)
                }
            }),
            Self::Mask => {
                if c2.to_openrgb() > 0 {
                    c1
                } else {
                    Color::BLACK
                }
            }
            Self::Lighten => per(i32::max),
            Self::Darken => per(i32::min),
            Self::Exclusive => {
                if c2.to_openrgb() > 0 {
                    c2
                } else {
                    c1
                }
            }
            Self::Difference => per(|a, b| (a - b).max(0)),
        }
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ unsigned char return
fn channelwise(c1: Color, c2: Color, f: fn(i32, i32) -> i32) -> Color {
    let ch = |a: u8, b: u8| f(i32::from(a), i32::from(b)) as u8;
    Color::new(ch(c1.r, c2.r), ch(c1.g, c2.g), ch(c1.b, c2.b))
}

/// `ColorUtils::apply_brightness`.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ (int) casts
pub fn apply_brightness(color: Color, brightness: f32) -> Color {
    let ch = |v: u8| (f32::from(v) * brightness) as i32 as u8;
    Color::new(ch(color.r), ch(color.g), ch(color.b))
}

/// `ColorUtils::apply_adjustments`: temperature shifts red against blue, tint scales green,
/// both clamped, then everything is scaled by `brightness` (0–1).
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ (int) casts
pub fn apply_adjustments(color: Color, brightness: f32, temperature: i32, tint: i32) -> Color {
    let scale = |v: u8, factor: f64| -> u8 {
        // std::clamp<int>(double) converts (truncates) before clamping.
        let clamped = ((f64::from(v) * factor) as i32).clamp(0, 255);
        let clamped = f32::from(u8::try_from(clamped).unwrap_or(u8::MAX));
        (clamped * brightness) as i32 as u8
    };
    let t = f64::from(temperature) / 255.0;
    let n = f64::from(tint) / 255.0;
    Color::new(
        scale(color.r, 1.0 + t),
        scale(color.g, 1.0 + n),
        scale(color.b, 1.0 - t),
    )
}

/// `#rrggbb`, as the colour widgets use.
#[must_use]
pub fn to_hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

/// Parses `#rrggbb` (black when malformed).
#[must_use]
pub fn from_hex(s: &str) -> Color {
    let digits = s.trim().trim_start_matches('#');
    let channel = |i: usize| {
        digits
            .get(i..i + 2)
            .and_then(|d| u8::from_str_radix(d, 16).ok())
    };
    match (digits.len(), channel(0), channel(2), channel(4)) {
        (6, Some(r), Some(g), Some(b)) => Color::new(r, g, b),
        _ => Color::BLACK,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_matches_the_c_reference_values() {
        // Values computed with OpenRGB's hsv.cpp.
        assert_eq!(from_hue(0), Color::new(255, 0, 0));
        assert_eq!(from_hue(60), Color::new(255, 255, 0));
        assert_eq!(from_hue(120), Color::new(0, 255, 0));
        assert_eq!(from_hue(30), Color::new(255, 127, 0));
        assert_eq!(from_hue(359), Color::new(255, 0, 5));
        assert_eq!(from_hue(360), from_hue(0));
    }

    #[test]
    fn negative_hues_wrap_like_unsigned_int() {
        // (unsigned)-10 % 360 == 246, not 350.
        assert_eq!(from_hue(-10), from_hue(246));
        assert_eq!(hue_from_f32(-10.7), hue_from_int(-10));
    }

    #[test]
    fn round_trip_is_close() {
        for c in [
            Color::new(10, 200, 30),
            Color::new(255, 128, 64),
            Color::new(3, 4, 250),
        ] {
            let back = hsv2rgb(&rgb2hsv(c));
            assert!(
                c.r.abs_diff(back.r) <= 1 && c.g.abs_diff(back.g) <= 1 && c.b.abs_diff(back.b) <= 1
            );
        }
        assert_eq!(rgb2hsv(Color::new(9, 9, 9)).saturation, 0);
    }

    #[test]
    fn interpolation_truncates() {
        let a = Color::new(0, 100, 255);
        let b = Color::new(255, 0, 0);
        assert_eq!(interpolate(a, b, 0.0), a);
        assert_eq!(interpolate(a, b, 1.0), b);
        assert_eq!(interpolate(a, b, 0.5), Color::new(127, 50, 127));
    }

    #[test]
    fn adjustments_match_cpp() {
        let c = Color::new(200, 100, 50);
        assert_eq!(apply_adjustments(c, 1.0, 0, 0), c);
        assert_eq!(apply_adjustments(c, 0.5, 0, 0), Color::new(100, 50, 25));
        // temperature 100: r *= 1.392 -> 278 -> 255; b *= 0.608 -> 30
        assert_eq!(apply_adjustments(c, 1.0, 100, 0), Color::new(255, 100, 30));
        // tint -100: g *= 0.608 -> 60
        assert_eq!(apply_adjustments(c, 1.0, 0, -100), Color::new(200, 60, 50));
    }

    #[test]
    fn blend_modes() {
        let a = Color::new(200, 100, 0);
        let b = Color::new(100, 255, 10);
        assert_eq!(BlendFn::Multiply.apply(a, b), Color::new(78, 100, 0));
        assert_eq!(BlendFn::Lighten.apply(a, b), Color::new(200, 255, 10));
        assert_eq!(BlendFn::Darken.apply(a, b), Color::new(100, 100, 0));
        assert_eq!(BlendFn::Difference.apply(a, b), Color::new(100, 0, 0));
        assert_eq!(BlendFn::Mask.apply(a, Color::BLACK), Color::BLACK);
        assert_eq!(BlendFn::Exclusive.apply(a, Color::BLACK), a);
        assert_eq!(BlendFn::Screen.apply(a, b), Color::new(222, 255, 11));
        assert_eq!(BlendFn::from_index(9), Some(BlendFn::Difference));
        assert_eq!(BlendFn::from_index(10), None);
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(to_hex(Color::new(1, 171, 255)), "#01abff");
        assert_eq!(from_hex("#01abff"), Color::new(1, 171, 255));
        assert_eq!(from_hex("nope"), Color::BLACK);
    }
}
