//! Spiral: hues (or brightness) wound around the centre.

use crate::color::{Color, Hsv, hsv2rgb, rgb2hsv};
use crate::cpp;
use crate::cpp::pi::PI11;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Draws a hypnotic spiral on your devices",
    reversible: true,
    min_speed: 1,
    max_speed: 500,
    user_colors: 1,
    min_slider2: 1,
    max_slider2: 100,
    slider2_name: "Spiral shape",
    ..EffectInfo::new("Spiral", "Spiral", Category::Advanced)
};

/// Spiral.
#[derive(Debug)]
pub struct Spiral {
    time: f64,
}

impl Default for Spiral {
    fn default() -> Self {
        Self { time: 1000.0 }
    }
}

impl Effect for Spiral {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 200;
        base.slider2 = 10;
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
                    zone.set_led(led, self.color(b, cpp::f(led), 0.0, cx, 0.5, reverse));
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
        self.time += f64::from(b.speed_f32() / b.fps_f32());
    }
}

impl Spiral {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )] // C++ conversions; `wound` is 0..360
    fn color(&self, b: &Base, x: f32, y: f32, cx: f32, cy: f32, reverse: bool) -> Color {
        // atan2 on floats resolves to the float overload; the rest is double maths.
        let turn = (x - cx).atan2(y - cy);
        let angle = f64::from(if reverse { turn } else { -turn } * 180.0) / PI11;
        let dx = f64::from(cx - x);
        let dy = f64::from(cy - y);
        let distance = (dx * dx + dy * dy).sqrt();
        let wound =
            (cpp::trunc_i32(angle + f64::from(b.slider2) * distance - self.time) % 360).abs();
        let hsv = if b.random {
            Hsv::hue(wound as u32)
        } else {
            let mut hsv = rgb2hsv(b.color(0));
            hsv.value = (255.0 - (wound as f32 / 360.0) * 255.0) as u8;
            hsv
        };
        hsv2rgb(&hsv)
    }
}
