//! Fractal Motion: a sum of sines drawn as a line across the rows.

use super::common::{color_item, event_color, get, json_color, slider};
use crate::color::{Color, interpolate, random_rgb};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Map, Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    // The C++ constructor declares SetDynamicStrings instead of calling it, so its name and
    // description stay empty there; the Rust port shows them.
    description: "Psychedelic sinusoid",
    min_speed: 20,
    max_speed: 200,
    user_colors: 1,
    has_custom_settings: true,
    ..EffectInfo::new("FractalMotion", "Fractal Motion", Category::Advanced)
};

/// `inv_val_mult = 1.f / val_mult`.
const INV: f32 = 1.0 / 100.0;

/// The float settings: key, label, slider maximum, default.
const KNOBS: [(&str, &str, i32, f32); 14] = [
    ("amplitude", "Amplitude", 10000, 1.0),
    ("frequency", "Frequency", 10000, 1.0),
    ("freq_m1", "Freq m1", 10000, 2.1),
    ("freq_m2", "Freq m2", 10000, 4.5),
    ("freq_m3", "Freq m3", 10000, 1.72),
    ("freq_m4", "Freq m4", 1000, 1.121),
    ("freq_m5", "Freq m5", 10000, 4.0),
    ("freq_m6", "Freq m6", 10000, 2.221),
    ("freq_m7", "Freq m7", 100, 0.437),
    ("freq_m8", "Freq m8", 10000, 5.0),
    ("freq_m9", "Freq m9", 10000, 2.1122),
    ("freq_m10", "Freq m10", 10000, 1.5),
    ("freq_m11", "Freq m11", 10000, 1.72),
    ("freq_m12", "Freq m12", 100, 0.06),
];

/// A float setting behind an integer slider (value × 100). The value only follows the slider
/// when the slider actually moves, exactly like the Qt signal.
#[derive(Debug, Clone, Copy)]
struct Knob {
    value: f32,
    slider: i32,
    max: i32,
}

impl Knob {
    /// `ui->x->setValue(int)`.
    fn set_slider(&mut self, v: i32) {
        let v = v.clamp(1, self.max);
        if v != self.slider {
            self.slider = v;
            #[allow(clippy::cast_precision_loss)] // slider values
            {
                self.value = v as f32 * INV;
            }
        }
    }

    /// `x = settings[key]; ui->x->setValue(x * val_mult)`.
    #[allow(clippy::cast_possible_truncation)] // float to int, as the implicit C++ conversion
    fn load(&mut self, raw: f32) {
        self.value = raw;
        self.set_slider((raw * 100.0) as i32);
    }
}

/// Fractal Motion.
#[derive(Debug)]
pub struct FractalMotion {
    progress: f64,
    background: Color,
    thickness: u32,
    thickness_slider: i32,
    knobs: [Knob; 14],
    random_tick: f32,
    random: [Color; 2],
}

impl Default for FractalMotion {
    fn default() -> Self {
        let mut s = Self {
            progress: 0.0,
            background: Color::BLACK,
            thickness: 2,
            thickness_slider: 2,
            knobs: KNOBS.map(|(_, _, max, default)| Knob {
                value: default,
                slider: 1,
                max,
            }),
            random_tick: 0.0,
            random: [Color::BLACK; 2],
        };
        s.reset_defaults();
        s
    }
}

impl FractalMotion {
    /// `Defaults()`.
    #[allow(clippy::cast_possible_truncation)] // float to int, as the implicit C++ conversion
    fn reset_defaults(&mut self) {
        self.set_thickness(2);
        for (knob, (.., default)) in self.knobs.iter_mut().zip(KNOBS) {
            knob.set_slider((default * 100.0) as i32);
        }
    }

    fn set_thickness(&mut self, v: i64) {
        let v = i32::try_from(v.clamp(2, 20)).unwrap_or(2);
        if v != self.thickness_slider {
            self.thickness_slider = v;
            self.thickness = v.unsigned_abs();
        }
    }

    fn k(&self, i: usize) -> f32 {
        self.knobs[i].value
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ float maths
    fn color(&self, base: &Base, x: u32, ly: u32, h: u32) -> Color {
        let freq = (f64::from(self.k(1)) * 0.01) as f32;
        let xf = x as f32 * freq;
        let phase = (0.01 * (-self.progress * f64::from(base.speed))) as f32;
        let mut y = xf.sin();
        y += (xf * self.k(2) + phase).sin() * self.k(3);
        y += (xf * self.k(4) + phase * self.k(5)).sin() * self.k(6);
        y += (xf * self.k(7) + phase * self.k(8)).sin() * self.k(9);
        y += (xf * self.k(10) + phase * self.k(11)).sin() * self.k(12);
        y = (f64::from(y) * (0.1 * f64::from(self.k(0)) * f64::from(self.k(13)))) as f32;
        y = (f64::from(1.0 + y) * 0.5 * f64::from(h)) as f32;
        let distance = (y - ly as f32).abs();
        let thickness = self.thickness as f32;
        if distance > thickness {
            return self.background;
        }
        let color = if base.random {
            interpolate(
                self.random[0],
                self.random[1],
                cpp::min(1.0, self.random_tick),
            )
        } else {
            base.color(0)
        };
        interpolate(color, self.background, distance / thickness)
    }
}

impl Effect for FractalMotion {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, rng: &mut Rng) {
        self.random = [random_rgb(rng), random_rgb(rng)];
        base.speed = 50;
    }

    #[allow(clippy::cast_possible_truncation)] // float random_tick += double
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let u = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                for led in 0..zone.leds() {
                    zone.set_led(led, self.color(b, u(led), 0, 1));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    for row in 0..rows {
                        zone.set_cell(col, row, self.color(b, u(col), u(row), u(rows)));
                    }
                }
            }
        }
        let delta = b.speed_f32() / b.fps_f32();
        if self.random_tick >= 1.0 {
            self.random = [self.random[1], random_rgb(ctx.rng)];
            self.random_tick = 0.0;
        }
        self.random_tick = (f64::from(self.random_tick) + 0.005 * f64::from(delta)) as f32;
        self.progress += 0.1 * f64::from(delta);
    }

    fn save(&self) -> Value {
        let mut map = Map::new();
        map.insert("background".into(), self.background.to_openrgb().into());
        map.insert("thickness".into(), self.thickness.into());
        for (knob, (key, ..)) in self.knobs.iter().zip(KNOBS) {
            map.insert(key.into(), json!(knob.value));
        }
        Value::Object(map)
    }

    #[allow(clippy::cast_possible_truncation)] // float settings stored as JSON numbers
    fn load(&mut self, settings: &Value) {
        if let Some(c) = settings.get("background").and_then(json_color) {
            self.background = c;
        }
        let thickness = get::<u32>(settings, "thickness").unwrap_or(self.thickness);
        self.thickness = thickness;
        let raw: Vec<f32> = self
            .knobs
            .iter()
            .zip(KNOBS)
            .map(|(k, (key, ..))| get::<f64>(settings, key).map_or(k.value, |v| v as f32))
            .collect();
        // All values are assigned first, then every slider is set (the C++ order).
        self.set_thickness(thickness.into());
        for (knob, value) in self.knobs.iter_mut().zip(raw) {
            knob.load(value);
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let mut items = vec![
            color_item(ids.id("background"), "Background color:", self.background),
            slider(
                ids.id("thickness"),
                "Thickness",
                self.thickness_slider.into(),
                2,
                20,
            ),
        ];
        items.extend(
            self.knobs
                .iter()
                .zip(KNOBS)
                .map(|(k, (key, label, max, _))| {
                    slider(ids.id(key), label, k.slider.into(), 1, max.into())
                }),
        );
        items.push(Item::Button {
            id: ids.id("defaults"),
            label: "Defaults".to_owned(),
        });
        items
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        match event.id.as_str() {
            "background" => {
                if let Some(c) = event_color(event.value.as_ref()) {
                    self.background = c;
                }
            }
            "thickness" => {
                if let Some(v) = event.value_int() {
                    self.set_thickness(v);
                }
            }
            "defaults" => {
                self.reset_defaults();
                ui.rebuild();
            }
            id => {
                if let Some(i) = KNOBS.iter().position(|k| k.0 == id)
                    && let Some(v) = event.value_int()
                {
                    self.knobs[i].set_slider(i32::try_from(v).unwrap_or(1));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knobs_follow_the_sliders_like_qt() {
        let e = FractalMotion::default();
        // Defaults() moved every slider from its minimum: values are slider * (1 / 100.f), and
        // 2.1f * 100 truncates to 209 (the oracle confirms 2.09 for the C++ too).
        assert_eq!(e.knobs[2].slider, 209);
        assert!((e.k(2) - 209.0 * INV).abs() < f32::EPSILON);
        let mut e = e;
        // Loading the value the slider already shows keeps the raw value.
        e.load(&json!({"freq_m2": 4.5}));
        assert!((e.k(3) - 4.5).abs() < f32::EPSILON);
        e.load(&json!({"freq_m12": 5.0, "thickness": 50}));
        assert!(
            (e.k(13) - 100.0 * INV).abs() < f32::EPSILON,
            "clamped to 100"
        );
        assert_eq!(e.save()["thickness"], 20);
    }
}
