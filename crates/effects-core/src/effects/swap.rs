//! Swap: two colours take turns filling the devices from one side.

use super::common::paint_columns;
use crate::color::{Color, random_rgb};
use crate::cpp;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Alternate two colors on your devices from left to right",
    reversible: true,
    min_speed: 1,
    max_speed: 20,
    user_colors: 2,
    ..EffectInfo::new("Swap", "Swap", Category::Simple)
};

/// Swap. Colours and direction computed at the end of a frame are drawn on the next one, as
/// in the C++ (its first frame draws uninitialised colours; here black).
#[derive(Debug, Default)]
pub struct Swap {
    c1: Color,
    c2: Color,
    random1: Color,
    random2: Color,
    time: f64,
    progress: f32,
    dir: bool,
    old_dir: bool,
}

impl Effect for Swap {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, rng: &mut Rng) {
        self.random1 = random_rgb(rng);
        self.random2 = random_rgb(rng);
        base.speed = 10;
    }

    #[allow(clippy::cast_possible_truncation)] // std::modf(float), (int) whole
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let x = if self.dir {
            self.progress
        } else {
            1.0 - self.progress
        };
        let (c1, c2) = (self.c1, self.c2);
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            paint_columns(zone, reverse, |i, w| {
                if cpp::f(i + 1) <= x * cpp::f(w + 1) {
                    c1
                } else {
                    c2
                }
            });
        }
        self.time += 0.1 * f64::from(b.speed) / f64::from(b.fps_f32());
        let t = self.time as f32;
        self.progress = cpp::fract(t);
        self.dir = (t.trunc() as i32) % 2 != 0;
        self.c1 = if b.random { self.random1 } else { b.color(0) };
        self.c2 = if b.random { self.random2 } else { b.color(1) };
        if !self.old_dir && self.dir {
            self.random1 = random_rgb(ctx.rng);
        } else if self.old_dir && !self.dir {
            self.random2 = random_rgb(ctx.rng);
        }
        self.old_dir = self.dir;
    }
}
