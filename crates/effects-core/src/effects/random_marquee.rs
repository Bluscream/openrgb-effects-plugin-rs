//! Random Marquee: a marquee that changes spacing, direction and speed every cycle.

use super::common::paint_columns;
use crate::color::{Color, Hsv, hsv2rgb};
use crate::cpp;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A simple Random Marquee for your devices",
    reversible: true,
    min_speed: 1,
    max_speed: 200,
    user_colors: 1,
    ..EffectInfo::new("RandomMarquee", "Random Marquee", Category::Random)
};

/// Random Marquee.
#[derive(Debug)]
pub struct RandomMarquee {
    progress: f64,
    last_progress: u32,
    random: Hsv,
    spacing: u32,
    speed_mult: f64,
    progress_mult: f64,
    dir: bool,
}

impl Default for RandomMarquee {
    fn default() -> Self {
        Self {
            progress: 0.0,
            last_progress: 0,
            random: Hsv::hue(0),
            spacing: 1,
            speed_mult: 0.5,
            progress_mult: 0.5,
            dir: false,
        }
    }
}

/// `custom_rand(min, max)`: uniform in `min..=max`.
fn custom_rand(rng: &mut Rng, min: f64, max: f64) -> f64 {
    min + rng.f64() * (max - min)
}

impl Effect for RandomMarquee {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 50;
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ int/unsigned maths
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let lit = if b.random {
            hsv2rgb(&self.random)
        } else {
            b.color(0)
        };
        let sign = if self.dir { -1.0 } else { 1.0 };
        let shift = cpp::trunc_i32(sign * 20.0 * self.progress * self.speed_mult) as u32;
        let modulo = 2 * self.spacing;
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            paint_columns(zone, reverse, |i, _| {
                let i = u32::try_from(i).unwrap_or(u32::MAX);
                if i.wrapping_add(shift) % modulo == 0 {
                    lit
                } else {
                    Color::BLACK
                }
            });
        }
        self.progress += 0.005 * f64::from(b.speed) * self.progress_mult / f64::from(b.fps_f32());
        let current = self.progress as u32;
        if self.last_progress != current {
            self.last_progress = current;
            self.speed_mult = custom_rand(ctx.rng, 0.5, 1.5);
            self.progress_mult = custom_rand(ctx.rng, 0.5, 1.5);
            self.dir = ctx.rng.bool();
            self.spacing = 1 + cpp::rand_mod(ctx.rng, 3);
            if b.random {
                self.random.hue = cpp::rand_mod(ctx.rng, 360);
            }
        }
    }
}
