//! Noise Map: 3D simplex noise (the third axis is time) mapped to a rainbow or a gradient.

use super::common::{
    colors_item, colors_json, combo, event_colors, get, json_colors, picker_colors, slider,
};
use super::simplex::Fractal;
use crate::color::{Color, Hsv, hsv2rgb, hue_from_f32};
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::qt_gradient::linear_row;
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Floor is lava",
    min_speed: 1,
    max_speed: 100,
    has_custom_settings: true,
    ..EffectInfo::new("NoiseMap", "Noise Map", Category::Rainbow)
};

/// `val_mult` and `inv_val_mult`.
const MULT: f32 = 10000.0;
const INV: f32 = 1.0 / MULT;

/// `HEXCOLOR(0xRRGGBB)` presets.
const PRESETS: [(&str, &[u32]); 4] = [
    ("Lava", &[0xff_5500, 0xff_c800, 0xc8_0000]),
    (
        "Borealis",
        &[0x14_e81e, 0x00_ea8d, 0x01_7ed5, 0xb5_3dff, 0x8d_00c4],
    ),
    ("Ocean", &[0x00_007f, 0x00_00ff, 0x00_ffff, 0x00_aaff]),
    (
        "Chemicals",
        &[0x93_46ff, 0x88_68b5, 0x7a_fc94, 0x29_ff48, 0x4b_ff00],
    ),
];

/// The float settings: key, label, slider maximum, default.
const FLOATS: [(&str, &str, i32, f32); 4] = [
    ("amplitude", "Amplitude", 50000, 3.9),
    ("frequency", "Frequency", 5000, 0.12),
    ("lacunarity", "Lacunarity", 50000, 0.75),
    ("persistence", "Persistence", 50000, 0.5),
];

#[allow(clippy::cast_possible_truncation)] // byte extraction
fn preset_colors(index: usize) -> Vec<Color> {
    PRESETS[index]
        .1
        .iter()
        .map(|c| Color::new((c >> 16) as u8, (c >> 8) as u8, *c as u8))
        .collect()
}

/// `QComboBox::setCurrentIndex`: an invalid index selects nothing (-1).
fn combo_index(v: i64, count: i64) -> i32 {
    if (0..count).contains(&v) {
        i32::try_from(v).unwrap_or(-1)
    } else {
        -1
    }
}

/// Noise Map.
#[derive(Debug)]
pub struct NoiseMap {
    progress: f64,
    /// amplitude, frequency, lacunarity, persistence (the members)
    floats: [f32; 4],
    /// Their sliders
    float_sliders: [i32; 4],
    octaves: u32,
    octaves_slider: i32,
    motion: u32,
    motion_index: i32,
    motion_speed: u32,
    motion_speed_slider: i32,
    colors_choice: i32,
    /// The noise object, rebuilt from the members whenever a noise slider moves
    noise: Fractal,
    colors: Vec<Color>,
    gradient: Vec<Color>,
}

impl Default for NoiseMap {
    fn default() -> Self {
        let mut s = Self {
            progress: 0.0,
            floats: FLOATS.map(|f| f.3),
            float_sliders: [1; 4],
            octaves: 2,
            octaves_slider: 1,
            motion: 0,
            motion_index: 0,
            motion_speed: 0,
            motion_speed_slider: 0,
            colors_choice: 0,
            noise: Fractal {
                frequency: 1.0,
                amplitude: 1.0,
                lacunarity: 2.0,
                persistence: 0.5,
            },
            colors: Vec::new(),
            gradient: Vec::new(),
        };
        s.set_colors(preset_colors(0));
        s.reset_defaults();
        s.reset_noise();
        s
    }
}

impl NoiseMap {
    /// `ResetNoise`.
    fn reset_noise(&mut self) {
        let [amplitude, frequency, lacunarity, persistence] = self.floats;
        self.noise = Fractal {
            frequency,
            amplitude,
            lacunarity,
            persistence,
        };
    }

    /// `ui->x->setValue(v)` for float setting `i`.
    #[allow(clippy::cast_precision_loss)] // slider values
    fn set_float_slider(&mut self, i: usize, v: i32) {
        let v = v.clamp(1, FLOATS[i].2);
        if v != self.float_sliders[i] {
            self.float_sliders[i] = v;
            self.floats[i] = v as f32 * INV;
            self.reset_noise();
        }
    }

    fn set_octaves_slider(&mut self, v: i32) {
        let v = v.clamp(1, 20);
        if v != self.octaves_slider {
            self.octaves_slider = v;
            self.octaves = v.unsigned_abs();
            self.reset_noise();
        }
    }

    fn set_motion_speed_slider(&mut self, v: i32) {
        let v = v.clamp(0, 99);
        if v != self.motion_speed_slider {
            self.motion_speed_slider = v;
            self.motion_speed = v.unsigned_abs();
        }
    }

    /// `Defaults()`.
    #[allow(clippy::cast_possible_truncation)] // setValue(default * val_mult)
    fn reset_defaults(&mut self) {
        for (i, f) in FLOATS.iter().enumerate() {
            self.set_float_slider(i, (f.3 * MULT) as i32);
        }
        self.set_octaves_slider(2);
    }

    /// `ColorsPicker::SetColors` + `GenerateGradient`: stops at `i / n` (the last colour is
    /// not at the end; the rest is padded).
    #[allow(clippy::cast_precision_loss)] // colour counts
    fn set_colors(&mut self, colors: Vec<Color>) {
        self.colors = picker_colors(colors);
        let step = 1.0 / self.colors.len() as f32;
        let stops: Vec<(f64, Color)> = self
            .colors
            .iter()
            .enumerate()
            .map(|(i, c)| (f64::from(i as f32 * step), *c))
            .collect();
        self.gradient = linear_row(&stops, 100);
    }

    fn preset_index(&self) -> usize {
        (0..PRESETS.len())
            .find(|&i| preset_colors(i) == self.colors)
            .unwrap_or(PRESETS.len())
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss
    )] // C++ conversions
    fn color(&self, x: u32, y: u32) -> Color {
        let shift = |sign: f64| (f64::from(self.motion_speed) * (sign * self.progress)) as f32;
        let (x_shift, y_shift) = match self.motion {
            0 => (0.0, shift(1.0)),
            1 => (0.0, shift(-1.0)),
            2 => (shift(1.0), 0.0),
            3 => (shift(-1.0), 0.0),
            _ => (0.0, 0.0),
        };
        let value = self.noise.sample(
            self.octaves,
            x as f32 + x_shift,
            y as f32 + y_shift,
            self.progress as f32,
        );
        let frac = (f64::from(1.0 + value) * 0.5) as f32;
        match self.colors_choice {
            0 => hsv2rgb(&Hsv::hue(hue_from_f32(360.0 * frac))),
            1 => hsv2rgb(&Hsv::hue(hue_from_f32(360.0 - 360.0 * frac))),
            2 => {
                let px = (f64::from(1.0 - frac) * 100.0) as i32;
                // QImage::pixelColor outside the image gives an invalid (black) colour.
                usize::try_from(px)
                    .ok()
                    .and_then(|i| self.gradient.get(i))
                    .copied()
                    .unwrap_or(Color::BLACK)
            }
            _ => Color::BLACK,
        }
    }
}

impl Effect for NoiseMap {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 50;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let u = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                for led in 0..zone.leds() {
                    zone.set_led(led, self.color(u(led), 0));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    for row in 0..rows {
                        zone.set_cell(col, row, self.color(u(col), u(row)));
                    }
                }
            }
        }
        self.progress += 0.1 * f64::from(b.speed_f32()) / f64::from(b.fps_f32());
    }

    fn save(&self) -> Value {
        let [amplitude, frequency, lacunarity, persistence] = self.floats;
        json!({
            "frequency": frequency,
            "amplitude": amplitude,
            "lacunarity": lacunarity,
            "persistence": persistence,
            "octaves": self.octaves,
            "colors": colors_json(&self.colors),
            "colors_choice": self.colors_choice,
            "motion": self.motion,
            "motion_speed": self.motion_speed,
        })
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ conversions
    fn load(&mut self, settings: &Value) {
        let unsigned = |key: &str| get::<f64>(settings, key).map(|v| v as i64 as u32);
        // The members first (frequency, amplitude, ... in the C++ order) ...
        for i in [1, 0, 2, 3] {
            if let Some(v) = get::<f64>(settings, FLOATS[i].0) {
                self.floats[i] = v as f32;
            }
        }
        self.octaves = unsigned("octaves").unwrap_or(self.octaves);
        self.motion = unsigned("motion").unwrap_or(self.motion);
        self.motion_speed = unsigned("motion_speed").unwrap_or(self.motion_speed);
        // ... then the widgets, which only report when they move.
        for i in 0..FLOATS.len() {
            self.set_float_slider(i, (self.floats[i] * MULT) as i32);
        }
        self.set_octaves_slider(self.octaves.cast_signed());
        self.set_motion_speed_slider(self.motion_speed.cast_signed());
        let index = combo_index(i64::from(self.motion.cast_signed()), 4);
        if index != self.motion_index {
            self.motion_index = index;
            self.motion = index.cast_unsigned();
        }
        if let Some(v) = get::<i64>(settings, "colors_choice") {
            self.colors_choice = combo_index(v, 3);
        }
        if let Some(colors) = settings.get("colors").and_then(json_colors) {
            self.set_colors(colors);
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let index = |v: i32| usize::try_from(v).unwrap_or(0);
        let mut items = vec![combo(
            ids.id("colors_choice"),
            "Mode",
            &["Rainbow", "Inverse rainbow", "Custom"],
            index(self.colors_choice),
        )];
        if self.colors_choice == 2 {
            let mut presets: Vec<&str> = PRESETS.iter().map(|p| p.0).collect();
            presets.push("Custom");
            items.push(combo(
                ids.id("preset_choice"),
                "Preset",
                &presets,
                self.preset_index(),
            ));
            items.push(colors_item(ids.id("colors"), "Colors", &self.colors));
        }
        for (i, (key, label, max, _)) in FLOATS.iter().enumerate() {
            items.push(slider(
                ids.id(key),
                label,
                self.float_sliders[i].into(),
                1,
                (*max).into(),
            ));
        }
        items.extend([
            slider(
                ids.id("octaves"),
                "Octaves",
                self.octaves_slider.into(),
                1,
                20,
            ),
            combo(
                ids.id("motion"),
                "Motion",
                &["Up", "Down", "Left", "Right"],
                index(self.motion_index),
            ),
            slider(
                ids.id("motion_speed"),
                "Motion speed",
                self.motion_speed_slider.into(),
                0,
                99,
            ),
            Item::Button {
                id: ids.id("defaults"),
                label: "Defaults".to_owned(),
            },
        ]);
        items
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        let int = event
            .value_int()
            .map(|v| i32::try_from(v).unwrap_or(i32::MAX));
        match (event.id.as_str(), int) {
            ("colors", _) => {
                self.set_colors(event_colors(event.value.as_ref()));
                ui.rebuild();
            }
            ("defaults", _) => {
                self.reset_defaults();
                ui.rebuild();
            }
            ("colors_choice", Some(v)) => {
                self.colors_choice = combo_index(v.into(), 3);
                ui.rebuild();
            }
            ("preset_choice", Some(v)) => {
                if let Ok(i) = usize::try_from(v)
                    && i < PRESETS.len()
                {
                    self.set_colors(preset_colors(i));
                    ui.rebuild();
                }
            }
            ("octaves", Some(v)) => self.set_octaves_slider(v),
            ("motion_speed", Some(v)) => self.set_motion_speed_slider(v),
            ("motion", Some(v)) => {
                self.motion_index = combo_index(v.into(), 4);
                self.motion = self.motion_index.cast_unsigned();
            }
            (id, Some(v)) => {
                if let Some(i) = FLOATS.iter().position(|f| f.0 == id) {
                    self.set_float_slider(i, v);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_go_through_the_sliders() {
        let n = NoiseMap::default();
        // 0.12f * 10000 = 1200 on the slider, 1200 * (1 / 10000.f) as the member.
        #[allow(clippy::float_cmp)] // exact float arithmetic is the point
        {
            assert_eq!(n.floats[1], 1200.0 * INV);
            assert_eq!(n.noise.frequency, n.floats[1]);
        }
        assert_eq!(n.octaves, 2);
        let mut n = n;
        // A loaded value the slider already shows keeps the raw member but not the noise.
        n.load(&json!({"frequency": 0.120_000_01}));
        assert_eq!(n.float_sliders[1], 1200);
        assert_eq!(n.preset_index(), 0);
    }
}
