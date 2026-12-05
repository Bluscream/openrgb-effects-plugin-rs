//! Zig Zag: a snake filling a matrix column by column, up and down.

use crate::color::{Color, Hsv, hsv2rgb, hue_from_int, rgb2hsv};
use crate::cpp;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A snake moving on your matrix typed devices",
    reversible: true,
    min_speed: 1,
    max_speed: 20,
    user_colors: 1,
    ..EffectInfo::new("ZigZag", "ZigZag", Category::Advanced)
};

/// Zig Zag.
#[derive(Debug, Default)]
pub struct ZigZag {
    time: f64,
    progress: f64,
}

impl Effect for ZigZag {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 10;
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // (long) time
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let n = zone.leds();
                for led in 0..n {
                    let x = if reverse { n - led - 1 } else { led };
                    zone.set_led(led, self.color(b, cpp::f(x), 0.0, cpp::f(n), 1.0));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    for row in 0..rows {
                        let x = if reverse { cols - col - 1 } else { col };
                        let y = if reverse { rows - row - 1 } else { row };
                        let c = self.color(b, cpp::f(x), cpp::f(y), cpp::f(cols), cpp::f(rows));
                        zone.set_cell(col, row, c);
                    }
                }
            }
        }
        self.time += 0.01 * f64::from(b.speed_f32()) / f64::from(b.fps_f32());
        self.progress = 2.0 * (self.time - (self.time as i64) as f64);
    }
}

impl ZigZag {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ conversions
    fn color(&self, base: &Base, x: f32, y: f32, width: f32, height: f32) -> Color {
        let total = width * height;
        let along = if (x as i32) % 2 == 0 {
            y
        } else {
            height - y - 1.0
        };
        let percent = (along + x * height) / total;
        if f64::from(percent) >= self.progress {
            return Color::BLACK;
        }
        let distance = (f64::from(percent) / self.progress).powf(3.0) as f32;
        let mut hsv = if base.random {
            let hue = cpp::trunc_i32(f64::from(distance) * 360.0 - 100.0 * self.time) % 360;
            Hsv::hue(hue_from_int(hue))
        } else {
            rgb2hsv(base.color(0))
        };
        // unsigned char *= float
        hsv.value = (f32::from(hsv.value) * distance) as u8;
        hsv2rgb(&hsv)
    }
}
