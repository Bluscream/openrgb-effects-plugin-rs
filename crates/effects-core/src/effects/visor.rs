//! Visor: a band sweeping back and forth, swapping its two colours at each end.

use crate::color::{Color, enlight, interpolate, random_rgb};
use crate::cpp;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A back and forth effect motion, flipping colors",
    min_speed: 1,
    max_speed: 100,
    user_colors: 2,
    min_slider2: 1,
    max_slider2: 100,
    slider2_name: "Width",
    ..EffectInfo::new("Visor", "Visor", Category::Simple)
};

/// Visor.
#[derive(Debug, Default)]
pub struct Visor {
    progress: f32,
    p_step: f32,
    step: bool,
    last_step: bool,
    width: f32,
    c0: Color,
    c1: Color,
}

impl Effect for Visor {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, rng: &mut Rng) {
        base.speed = 50;
        base.slider2 = 20;
        self.c0 = random_rgb(rng);
        self.c1 = random_rgb(rng);
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ float maths
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        self.progress = (f64::from(self.progress)
            + 0.01 * f64::from(b.speed_f32()) / f64::from(b.fps_f32()))
            as f32;
        self.width = (0.01 * f64::from(b.slider2)) as f32;
        // Progress - (long) Progress
        let p = self.progress - (self.progress as i64) as f32;
        self.step = p < 0.5;
        self.p_step = if self.step {
            (2.0 * f64::from(p)) as f32
        } else {
            (2.0 * (1.0 - f64::from(p))) as f32
        };
        let flipping = self.last_step != self.step;
        if flipping {
            self.last_step = self.step;
        }
        if flipping && b.random {
            self.c0 = random_rgb(ctx.rng);
            self.c1 = random_rgb(ctx.rng);
        } else if !b.random {
            self.c0 = b.color(0);
            self.c1 = b.color(1);
        }
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let n = zone.leds();
                for led in 0..n {
                    zone.set_led(led, self.color(cpp::f(led), cpp::f(n)));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    let c = self.color(cpp::f(col), cpp::f(cols));
                    for row in 0..rows {
                        zone.set_cell(col, row, c);
                    }
                }
            }
        }
    }
}

impl Visor {
    #[allow(clippy::cast_possible_truncation)] // C++ double -> float stores
    fn color(&self, i: f32, count: f32) -> Color {
        let w = cpp::max((1.5 / f64::from(count)) as f32, self.width);
        let x_step =
            (f64::from(self.p_step) * (1.0 + 4.0 * f64::from(w)) - 1.5 * f64::from(w)) as f32;
        let count = if count <= 1.0 { 2.0 } else { count };
        let x = i / (count - 1.0);
        let dist = x_step - x;
        let (head, tail) = if self.step {
            (self.c1, self.c0)
        } else {
            (self.c0, self.c1)
        };
        if dist < 0.0 {
            let l = cpp::max(0.0_f32, cpp::min((w + dist) / w, 1.0_f32));
            return enlight(head, f64::from(l));
        }
        if dist > w {
            let l = cpp::max(
                0.0_f32,
                cpp::min((1.0 - f64::from((dist - w) / w)) as f32, 1.0_f32),
            );
            return enlight(tail, f64::from(l));
        }
        let interp = cpp::min(cpp::max((w - dist) / w, 0.0_f32), 1.0_f32);
        if self.step {
            interpolate(self.c0, self.c1, interp)
        } else {
            interpolate(self.c1, self.c0, interp)
        }
    }
}
