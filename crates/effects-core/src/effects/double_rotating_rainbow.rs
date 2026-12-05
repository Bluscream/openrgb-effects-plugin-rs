//! Double Rotating Rainbow: two mirrored rainbows rotating together.

use super::common::{load, slider};
use crate::color::{Color, Hsv, hsv2rgb, hue_from_int};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Two rainbows that rotate synchronously",
    reversible: true,
    min_speed: 1,
    max_speed: 100,
    min_slider2: 1,
    max_slider2: 100,
    slider2_name: "Color speed",
    has_custom_settings: true,
    supports_random: false,
    ..EffectInfo::new(
        "DoubleRotatingRainbow",
        "Double Rotating Rainbow",
        Category::Rainbow,
    )
};

/// Double Rotating Rainbow.
#[derive(Debug)]
pub struct DoubleRotatingRainbow {
    time: f64,
    // Uninitialised in the C++ until the first step.
    cos_time: f64,
    sin_time: f64,
    frequency: i32,
}

impl Default for DoubleRotatingRainbow {
    fn default() -> Self {
        Self {
            time: 1000.0,
            cos_time: 0.0,
            sin_time: 0.0,
            frequency: 1,
        }
    }
}

impl Effect for DoubleRotatingRainbow {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 50;
        base.slider2 = 20;
    }

    #[allow(clippy::cast_possible_truncation)] // float parameters of GetColor
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let n = zone.leds();
                let cx = (cpp::d(n) * 0.5) as f32;
                for led in 0..n {
                    zone.set_led(led, self.color(b, cpp::f(led), 0.5, cx, 0.5, reverse));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                let cx = ((cpp::d(cols) - 1.0) * 0.5) as f32;
                let cy = ((cpp::d(rows) - 1.0) * 0.5) as f32;
                for col in 0..cols {
                    for row in 0..rows {
                        let c = self.color(b, cpp::f(col), cpp::f(row), cx, cy, reverse);
                        zone.set_cell(col, row, c);
                    }
                }
            }
        }
        self.time += 0.01 * f64::from(b.speed) / f64::from(b.fps_f32());
        self.cos_time = self.time.cos();
        self.sin_time = self.time.sin();
    }

    fn save(&self) -> Value {
        json!({ "frequency": self.frequency })
    }

    fn load(&mut self, settings: &Value) {
        load(settings, "frequency", &mut self.frequency);
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![slider(
            ids.id("frequency"),
            "Frequency",
            self.frequency.into(),
            1,
            20,
        )]
    }

    #[allow(clippy::cast_possible_truncation)] // slider range 1..=20
    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if event.id == "frequency"
            && let Some(v) = event.value_int()
        {
            self.frequency = v.clamp(1, 20) as i32;
        }
    }
}

impl DoubleRotatingRainbow {
    #[allow(clippy::cast_precision_loss)] // frequency is 1..=20
    fn color(&self, base: &Base, x: f32, y: f32, cx: f32, cy: f32, reverse: bool) -> Color {
        let cosine = self.cos_time;
        let sine = if reverse {
            -self.sin_time
        } else {
            self.sin_time
        };
        let freq = self.frequency as f32;
        let along = f64::from(freq * (y - cy)) * cosine;
        let across = f64::from((56.0 - (x - cx).abs()) * freq) * sine;
        let hue =
            cpp::trunc_i32(self.time * f64::from(base.slider2) + 360.0 * (along + across) / 128.0)
                % 360;
        hsv2rgb(&Hsv::hue(hue_from_int(hue)))
    }
}
