//! Policing: a light bar sweeping back and forth with a flash at each turn.

use crate::color::{Color, enlight, interpolate, random_rgb};
use crate::cpp;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A back and forth effect motion with a flash before changing direction",
    min_speed: 1,
    max_speed: 100,
    user_colors: 1,
    min_slider2: 1,
    max_slider2: 100,
    slider2_name: "Width",
    ..EffectInfo::new("Policing", "Policing", Category::Simple)
};

/// Policing.
#[derive(Debug)]
pub struct Policing {
    progress: f32,
    p_step: f32,
    step: bool,
    last_step: bool,
    flash_length: f32,
    width: f32,
    c0: Color,
}

impl Default for Policing {
    fn default() -> Self {
        Self {
            progress: 0.0,
            p_step: 0.0,
            step: false,
            last_step: false,
            flash_length: 1.0,
            width: 0.0,
            c0: Color::BLACK,
        }
    }
}

impl Effect for Policing {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, rng: &mut Rng) {
        base.speed = 50;
        base.slider2 = 20;
        self.c0 = random_rgb(rng);
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ float maths
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        self.progress = (f64::from(self.progress)
            + 0.01 * f64::from(b.speed_f32()) / f64::from(b.fps_f32()))
            as f32;
        if self.flash_length < 0.0 {
            self.flash_length = 1.0;
            self.last_step = self.step;
        }
        self.width = (0.01 * f64::from(b.slider2)) as f32;
        let p = self.progress - (self.progress as i64) as f32;
        self.step = p < 0.5;
        self.p_step = if self.step {
            (2.0 * f64::from(p)) as f32
        } else {
            (2.0 * (1.0 - f64::from(p))) as f32
        };
        self.c0 = if b.random {
            random_rgb(ctx.rng)
        } else {
            b.color(0)
        };
        let flipping = self.last_step != self.step;
        // Every LED (or column) drawn during a flash shortens it: 0.03 * Speed / FPS in double.
        let decay = 0.03 * f64::from(b.speed) / f64::from(b.fps.max(1));
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let n = zone.leds();
                for led in 0..n {
                    if flipping {
                        zone.set_led(led, self.c0);
                        self.flash_length = (f64::from(self.flash_length) - decay) as f32;
                    } else {
                        zone.set_led(led, self.color(cpp::f(led), cpp::f(n)));
                    }
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    let c = if flipping {
                        self.flash_length = (f64::from(self.flash_length) - decay) as f32;
                        self.c0
                    } else {
                        self.color(cpp::f(col), cpp::f(cols))
                    };
                    for row in 0..rows {
                        zone.set_cell(col, row, c);
                    }
                }
            }
        }
    }
}

impl Policing {
    #[allow(clippy::cast_possible_truncation)] // C++ double -> float stores
    fn color(&self, i: f32, count: f32) -> Color {
        let w = cpp::max((1.5 / f64::from(count)) as f32, self.width);
        let x_step =
            (f64::from(self.p_step) * (1.0 + 4.0 * f64::from(w)) - 1.5 * f64::from(w)) as f32;
        let count = if count <= 1.0 { 2.0 } else { count };
        let dist = x_step - i / (count - 1.0);
        let off = Color::BLACK;
        if dist < 0.0 {
            let l = cpp::max(0.0_f32, cpp::min((w + dist) / w, 1.0_f32));
            return enlight(if self.step { off } else { self.c0 }, f64::from(l));
        }
        if dist > w {
            let l = cpp::max(
                0.0_f32,
                cpp::min((1.0 - f64::from((dist - w) / w)) as f32, 1.0_f32),
            );
            return enlight(if self.step { self.c0 } else { off }, f64::from(l));
        }
        let interp = cpp::min(cpp::max((w - dist) / w, 0.0_f32), 1.0_f32);
        if self.step {
            interpolate(self.c0, off, interp)
        } else {
            interpolate(off, self.c0, interp)
        }
    }
}
