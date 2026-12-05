//! Smooth Blink: a pause, then a number of smooth pulses between two colours, either solid or
//! as a circle growing from a configurable centre.

use super::common::{combo, event_slider, get, get_clamped, slider};
use crate::color::{Color, interpolate, random_rgb};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Float, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Create your own breathing sequences",
    user_colors: 2,
    has_custom_settings: true,
    ..EffectInfo::new("SmoothBlink", "Smooth Blink", Category::Advanced)
};

const PI: f64 = std::f64::consts::PI;

/// Smooth Blink.
#[derive(Debug)]
pub struct SmoothBlink {
    time: f64,
    random_fade_timer: f64,
    current: [Color; 2],
    random: [Color; 2],
    next: [Color; 2],
    interval: f32,
    strength: f32,
    pulses: u32,
    pulse_duration: f32,
    circle: bool,
    cx_shift: u32,
    cy_shift: u32,
    value: f32,
}

impl Default for SmoothBlink {
    fn default() -> Self {
        Self {
            time: 0.0,
            random_fade_timer: 0.0,
            current: [Color::BLACK; 2],
            random: [Color::BLACK; 2],
            next: [Color::BLACK; 2],
            interval: 2.0,
            strength: 0.5,
            pulses: 2,
            pulse_duration: 0.5,
            circle: false,
            cx_shift: 50,
            cy_shift: 50,
            value: 1.0,
        }
    }
}

/// `QDoubleSpinBox::setValue`: clamped, rounded to two decimals.
#[allow(clippy::cast_possible_truncation)] // spin box values are small
fn spin(v: f64, min: f64, max: f64) -> f32 {
    ((v.clamp(min, max) * 100.0).round() / 100.0) as f32
}

impl SmoothBlink {
    fn reset_defaults(&mut self) {
        let d = Self::default();
        self.interval = d.interval;
        self.pulses = d.pulses;
        self.pulse_duration = d.pulse_duration;
        self.strength = d.strength;
        self.circle = d.circle;
        self.cx_shift = 50;
        self.cy_shift = 50;
    }

    #[allow(clippy::cast_possible_truncation)] // C++ float stores
    fn colors(&mut self, base: &Base) {
        if !base.random {
            self.current = [base.color(0), base.color(1)];
            return;
        }
        let half = 0.5 * f64::from(self.interval);
        if self.random_fade_timer <= half {
            let t = (self.random_fade_timer / half) as f32;
            for i in 0..2 {
                self.current[i] = interpolate(self.random[i], self.next[i], t);
            }
        } else {
            self.random = self.next;
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ float maths
    fn update_value(&mut self, pulses_total: f32) {
        let s = (0.5 + f64::from(1.0 - self.strength) * 0.5) as f32;
        self.value = if self.time < f64::from(self.interval) {
            1.0
        } else {
            let x = (self.time - f64::from(self.interval)) as f32;
            let freq = self.pulses.wrapping_mul(2) as f32 / pulses_total * x;
            // 0.5 * (1 + sin(...)): halving is exact, so midpoint gives the same value.
            let y = f64::midpoint(1.0, (f64::from(freq) * PI - 0.5 * PI).sin()) as f32;
            y - (y - s) / s
        };
    }

    #[allow(clippy::cast_possible_truncation)] // float distance_percent = double / unsigned
    fn color(&self, x: u32, y: u32, cx: f32, cy: f32, max_distance: u32) -> Color {
        if self.value >= 1.0 {
            return self.current[1];
        }
        let dx = f64::from(cx) - f64::from(x);
        let dy = f64::from(cy) - f64::from(y);
        let distance = (dx.powf(2.0) + dy.powf(2.0)).sqrt();
        let percent = (distance / f64::from(max_distance)) as f32;
        let t = cpp::min(1.0, f64::from(self.value + percent)) as f32;
        interpolate(self.current[0], self.current[1], t)
    }

    #[allow(clippy::cast_precision_loss)] // (width - 1) * mult in float
    fn circle(&self, zones: &mut [Zone<'_>]) {
        let cxm = self.cx_shift as f32 / 100.0;
        let cym = self.cy_shift as f32 / 100.0;
        let u = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let width = u(zone.leds());
                let cx = width.wrapping_sub(1) as f32 * cxm;
                let cy = 0.0 * cym;
                for i in 0..width {
                    zone.set_led(i as usize, self.color(i, 0, cx, cy, width));
                }
            } else if zone.shape.is_matrix() {
                let (width, height) = (u(zone.shape.width), u(zone.shape.height));
                let cx = width.wrapping_sub(1) as f32 * cxm;
                let cy = height.wrapping_sub(1) as f32 * cym;
                for h in 0..height {
                    for w in 0..width {
                        let c = self.color(w, h, cx, cy, width.wrapping_add(height));
                        zone.set_cell(w as usize, h as usize, c);
                    }
                }
            }
        }
    }
}

impl Effect for SmoothBlink {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, _base: &mut Base, rng: &mut Rng) {
        self.random = [random_rgb(rng), random_rgb(rng)];
        self.next = [random_rgb(rng), random_rgb(rng)];
    }

    #[allow(clippy::cast_precision_loss)] // pulses * pulse_duration in float
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        self.colors(b);
        let pulses_total = self.pulses as f32 * self.pulse_duration;
        let total = self.interval + pulses_total;
        self.update_value(pulses_total);
        if self.circle {
            self.circle(zones);
        } else {
            let c = interpolate(self.current[0], self.current[1], self.value);
            for zone in zones.iter_mut() {
                zone.set_all(c);
            }
        }
        let dt = 1.0 / f64::from(b.fps_f32());
        self.time += dt;
        self.random_fade_timer += dt;
        if self.time >= f64::from(total) {
            self.time -= f64::from(total);
            self.next = [random_rgb(ctx.rng), random_rgb(ctx.rng)];
            self.random_fade_timer = 0.0;
        }
    }

    fn save(&self) -> Value {
        json!({
            "interval": self.interval,
            "strength": self.strength,
            "pulses": self.pulses,
            "pulse_duration": self.pulse_duration,
            "rendering": i32::from(self.circle),
            "cx": self.cx_shift,
            "cy": self.cy_shift,
        })
    }

    fn load(&mut self, settings: &Value) {
        if let Some(v) = get::<f64>(settings, "interval") {
            self.interval = spin(v, 0.1, 99.99);
        }
        if let Some(v) = get::<f64>(settings, "strength") {
            self.strength = spin(v, 0.0, 1.0);
        }
        if let Some(v) = get_clamped(settings, "pulses", 1, 200) {
            self.pulses = v;
        }
        if let Some(v) = get::<f64>(settings, "pulse_duration") {
            self.pulse_duration = spin(v, 0.1, 100.0);
        }
        if let Some(v) = get::<i64>(settings, "rendering")
            && (0..=1).contains(&v)
        {
            self.circle = v == 1;
        }
        if let Some(v) = get_clamped(settings, "cx", 0, 99) {
            self.cx_shift = v;
        }
        if let Some(v) = get_clamped(settings, "cy", 0, 99) {
            self.cy_shift = v;
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let float = |id: &str, label: &str, value: f32, min: f64, max: f64, step: f64| {
            Item::Float(Float {
                id: ids.id(id),
                label: label.to_owned(),
                value: f64::from(value),
                min,
                max,
                step,
                decimals: 2,
                ..Float::default()
            })
        };
        vec![
            combo(
                ids.id("rendering"),
                "Rendering",
                &["Solid", "Circle"],
                usize::from(self.circle),
            ),
            float("interval", "Interval (s)", self.interval, 0.1, 99.99, 1.0),
            float("strength", "Strength (%)", self.strength, 0.0, 1.0, 0.01),
            Item::Int {
                id: ids.id("pulses"),
                label: "Pulses (n)".to_owned(),
                value: self.pulses.into(),
                min: 1,
                max: 200,
                step: 1,
                suffix: String::new(),
                tooltip: String::new(),
            },
            float(
                "pulse_duration",
                "Pulse duration (s)",
                self.pulse_duration,
                0.1,
                100.0,
                0.1,
            ),
            slider(ids.id("cx"), "X position", self.cx_shift.into(), 0, 99),
            slider(ids.id("cy"), "Y position", self.cy_shift.into(), 0, 99),
            Item::Button {
                id: ids.id("defaults"),
                label: "Defaults".to_owned(),
            },
        ]
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        let float = event.value_f64();
        match event.id.as_str() {
            "rendering" => self.circle = event.value_int() == Some(1),
            "interval" => self.interval = float.map_or(self.interval, |v| spin(v, 0.1, 99.99)),
            "strength" => self.strength = float.map_or(self.strength, |v| spin(v, 0.0, 1.0)),
            "pulses" => self.pulses = event_slider(event, 1, 200).unwrap_or(self.pulses),
            "pulse_duration" => {
                self.pulse_duration = float.map_or(self.pulse_duration, |v| spin(v, 0.1, 100.0));
            }
            "cx" => self.cx_shift = event_slider(event, 0, 99).unwrap_or(self.cx_shift),
            "cy" => self.cy_shift = event_slider(event, 0, 99).unwrap_or(self.cy_shift),
            "defaults" => {
                self.reset_defaults();
                ui.rebuild();
            }
            _ => {}
        }
    }
}
