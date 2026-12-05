//! Wavy: a standing wave blending two colours.

use super::common::{load, slider};
use crate::color::{Color, interpolate, invert, random_rgb};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Alternate colors like waves",
    user_colors: 2,
    has_custom_settings: true,
    ..EffectInfo::new("Wavy", "Wavy", Category::Advanced)
};

/// Wavy.
#[derive(Debug)]
pub struct Wavy {
    dir: bool,
    sine_progress: f32,
    wave_progress: f32,
    wave_frequency: f32,
    wave_speed: f32,
    oscillation_speed: f32,
    random: [Color; 2],
}

impl Default for Wavy {
    fn default() -> Self {
        Self {
            dir: true,
            sine_progress: 0.0,
            wave_progress: 0.0,
            // The constructor sets the sliders (and through them these) to 1, 50 and 100.
            wave_frequency: 1.0,
            wave_speed: 50.0,
            oscillation_speed: 100.0,
            random: [Color::BLACK; 2],
        }
    }
}

impl Wavy {
    fn randomize(&mut self, rng: &mut Rng) {
        let c = random_rgb(rng);
        self.random = [c, invert(c)];
    }

    #[allow(clippy::cast_possible_truncation)] // float stores of double maths
    fn color(&self, base: &Base, index: usize, count: usize) -> Color {
        let count = cpp::f(count);
        let pos = (cpp::f(index) + (count * self.wave_progress) / 100.0) / count;
        let pi = 1.0_f64.atan() * 4.0;
        let rad = (f64::from(360.0 * pos) * pi / 180.0) as f32;
        let wave_height = self.sine_progress * (self.wave_frequency * rad).sin();
        let mix = (0.5 + f64::from(wave_height) / 2.0) as f32;
        let (first, second) = if base.random {
            (self.random[0], self.random[1])
        } else {
            (base.color(0), base.color(1))
        };
        interpolate(first, second, mix)
    }
}

/// `float += double`.
#[allow(clippy::cast_possible_truncation)]
fn add(x: &mut f32, delta: f64) {
    *x = (f64::from(*x) + delta) as f32;
}

impl Effect for Wavy {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, _base: &mut Base, rng: &mut Rng) {
        self.randomize(rng);
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let n = zone.leds();
                for led in 0..n {
                    zone.set_led(led, self.color(b, led, n));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    let c = self.color(b, col, cols);
                    for row in 0..rows {
                        zone.set_cell(col, row, c);
                    }
                }
            }
        }
        let fps = f64::from(b.fps.max(1));
        let osc = 0.01 * f64::from(self.oscillation_speed) / fps;
        if self.dir {
            if self.sine_progress < 1.0 {
                add(&mut self.sine_progress, osc);
            } else {
                self.dir = false;
                add(&mut self.sine_progress, -osc);
            }
        } else if self.sine_progress > -1.0 {
            add(&mut self.sine_progress, -osc);
        } else {
            self.dir = true;
            add(&mut self.sine_progress, osc);
        }
        if b.random && (-0.01..=0.01).contains(&self.sine_progress) {
            self.randomize(ctx.rng);
        }
        self.sine_progress = cpp::max(cpp::min(self.sine_progress, 1.0), -1.0);
        if self.wave_progress < 100.0 {
            add(
                &mut self.wave_progress,
                0.05 * f64::from(self.wave_speed) / fps,
            );
        } else {
            self.wave_progress = 0.0;
        }
    }

    fn save(&self) -> Value {
        json!({
            "WaveFrequency": self.wave_frequency,
            "WaveSpeed": self.wave_speed,
            "OscillationSpeed": self.oscillation_speed,
        })
    }

    fn load(&mut self, settings: &Value) {
        load(settings, "WaveFrequency", &mut self.wave_frequency);
        load(settings, "WaveSpeed", &mut self.wave_speed);
        load(settings, "OscillationSpeed", &mut self.oscillation_speed);
    }

    #[allow(clippy::cast_possible_truncation)] // slider values are small integers
    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![
            slider(
                ids.id("WaveFrequency"),
                "Wave frequency",
                self.wave_frequency as i64,
                1,
                20,
            ),
            slider(
                ids.id("WaveSpeed"),
                "Wave speed",
                self.wave_speed as i64,
                1,
                200,
            ),
            slider(
                ids.id("OscillationSpeed"),
                "Oscillation speed",
                self.oscillation_speed as i64,
                1,
                200,
            ),
        ]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        let Some(v) = event.value_int() else { return };
        // Slider values are 1..=200.
        let v = f32::from(i16::try_from(v.clamp(1, 200)).unwrap_or(1));
        match event.id.as_str() {
            "WaveFrequency" => self.wave_frequency = v,
            "WaveSpeed" => self.wave_speed = v,
            "OscillationSpeed" => self.oscillation_speed = v,
            _ => {}
        }
    }
}
