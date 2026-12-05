//! Rotating Beam: a glowing line rotating, swinging or wiping across the devices.

use super::common::{combo, load, slider};
use super::two_hsv::TwoHsv;
use crate::color::{Color, hsv2rgb, interpolate, u8_from_f64};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, BaseField, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A beam that rotates in different ways",
    reversible: true,
    min_speed: 1,
    max_speed: 100,
    user_colors: 2,
    min_slider2: 1,
    max_slider2: 50,
    slider2_name: "Glow",
    has_custom_settings: true,
    ..EffectInfo::new("RotatingBeam", "Rotating Beam", Category::Beams)
};

const MODES: [&str; 6] = [
    "Clockwise",
    "Counter clockwise",
    "Pendulum",
    "Wipers",
    "Swing H",
    "Swing V",
];

/// Rotating Beam.
#[derive(Debug, Default)]
pub struct RotatingBeam {
    progress: f64,
    thickness: i32,
    mode: i32,
    colors: TwoHsv,
}

/// A line in unit coordinates (`QLineF`).
type Line = ((f64, f64), (f64, f64));

impl RotatingBeam {
    /// `Rotate()`: the beam for the current progress and mode.
    #[allow(clippy::cast_possible_truncation)] // float x = 0.5 * (1 + cos(...))
    fn line(&self) -> Line {
        // x is a float; 1 - x is float arithmetic too, before QPointF widens it.
        let half = |v: f64| f64::midpoint(1.0, v) as f32;
        let wide = f64::from;
        let flip = |x: f32| f64::from(1.0 - x);
        let p = self.progress;
        match self.mode {
            0 => {
                let (x, y) = (half(p.cos()), half(p.sin()));
                ((wide(x), wide(y)), (flip(x), flip(y)))
            }
            1 => {
                let (x, y) = (half((-p).cos()), half((-p).sin()));
                ((wide(x), wide(y)), (flip(x), flip(y)))
            }
            2 => ((0.5, 0.0), (wide(half(p.cos())), 1.0)),
            3 => ((wide(half(p.cos())), 0.0), (0.5, 1.0)),
            4 => {
                let x = half(p.cos());
                ((0.0, wide(x)), (1.0, flip(x)))
            }
            5 => {
                let x = half(p.cos());
                ((wide(x), 0.0), (flip(x), 1.0))
            }
            _ => ((0.0, 0.0), (1.0, 1.0)),
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ float maths
    fn color(&self, b: &Base, x0: f32, y0: f32, line: Line, w: f32, h: f32) -> Color {
        let glow = (0.01 * f64::from(b.slider2)) as f32;
        let ((p1x, p1y), (p2x, p2y)) = line;
        let x1 = (p1x * f64::from(w)) as f32;
        let x2 = (p2x * f64::from(w)) as f32;
        let y1 = (p1y * f64::from(h)) as f32;
        let y2 = (p2y * f64::from(h)) as f32;
        let numerator = ((x2 - x1) * (y1 - y0) - (x1 - x0) * (y2 - y1)).abs();
        let length = (f64::from(x2 - x1).powf(2.0) + f64::from(y2 - y1).powf(2.0)).sqrt();
        let distance = (f64::from(numerator) / length) as f32;
        let half_size = 0.5 * f64::from(w + h);
        let exponent = if distance < self.thickness as f32 {
            1.0
        } else {
            glow
        };
        let value = i32::from(self.colors.first.value);
        let mut tmp = self.colors.first;
        tmp.value = u8_from_f64(
            f64::from(value)
                - f64::from(value) * (f64::from(distance) / half_size).powf(f64::from(exponent)),
        );
        let c1 = hsv2rgb(&tmp);
        let c2 = hsv2rgb(&self.colors.second);
        interpolate(c2, c1, (1.0 - f64::from(distance) / half_size) as f32)
    }
}

impl Effect for RotatingBeam {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 50;
        base.slider2 = 10;
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ float maths
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let line = self.line();
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let width = zone.leds();
                let side = (width as u32).wrapping_sub(1) as f32;
                let y0 = (cpp::d(width) * 0.25) as f32;
                for i in 0..width {
                    zone.set_led(i, self.color(b, cpp::f(i), y0, line, side, side));
                }
            } else if zone.shape.is_matrix() {
                let (width, height) = (zone.shape.width, zone.shape.height);
                let w = (width as u32).wrapping_sub(1) as f32;
                let h = (height as u32).wrapping_sub(1) as f32;
                for y in 0..height {
                    for x in 0..width {
                        zone.set_cell(x, y, self.color(b, cpp::f(x), cpp::f(y), line, w, h));
                    }
                }
            }
        }
        self.progress += 0.1 * f64::from(b.speed_f32()) / f64::from(b.fps_f32());
        self.colors.advance(b);
    }

    fn base_changed(&mut self, field: BaseField, base: &Base, _rng: &mut Rng) {
        self.colors.base_changed(field, base);
    }

    fn save(&self) -> Value {
        json!({ "mode": self.mode, "thickness": self.thickness })
    }

    fn load(&mut self, settings: &Value) {
        load(settings, "mode", &mut self.mode);
        load(settings, "thickness", &mut self.thickness);
    }

    #[allow(clippy::cast_sign_loss)] // mode is a combo index
    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![
            combo(ids.id("mode"), "Mode", &MODES, self.mode.max(0) as usize),
            slider(
                ids.id("thickness"),
                "Thickness",
                self.thickness.into(),
                0,
                99,
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation)] // combo index / slider value
    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        let Some(v) = event.value_int() else { return };
        match event.id.as_str() {
            "mode" => self.mode = v.clamp(0, 5) as i32,
            "thickness" => self.thickness = v.clamp(0, 99) as i32,
            _ => {}
        }
    }
}
