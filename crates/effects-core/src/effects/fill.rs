//! Fill: fills the devices with a colour, then fades it out.

use super::common::paint_columns;
use crate::color::{Color, enlight, random_rgb};
use crate::cpp;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Progressivly fills your devices with a defined color",
    reversible: true,
    min_speed: 10,
    max_speed: 100,
    user_colors: 1,
    ..EffectInfo::new("Fill", "Fill", Category::Simple)
};

/// Fill.
#[derive(Debug, Default)]
pub struct Fill {
    time: f64,
    progress: f64,
    random: Color,
}

impl Effect for Fill {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, rng: &mut Rng) {
        self.random = random_rgb(rng);
        base.speed = 50;
    }

    #[allow(clippy::cast_possible_truncation)] // std::modf(float) on the double time
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            paint_columns(zone, reverse, |i, n| self.color(b, i, n));
        }
        self.time += 0.01 * f64::from(b.speed) / f64::from(b.fps_f32());
        let old = self.progress;
        self.progress = f64::from(cpp::fract(self.time as f32));
        if old > self.progress && b.random {
            self.random = random_rgb(ctx.rng);
        }
    }
}

impl Fill {
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ casts
    fn color(&self, b: &Base, idx: usize, width: usize) -> Color {
        let color = if b.random { self.random } else { b.color(0) };
        // ((long) floorf(time)) % 2 == 1: every other period fades out.
        if ((self.time as f32).floor() as i64) % 2 == 1 {
            return enlight(color, 1.0 - self.progress);
        }
        let distance = self.progress * width as f64 - idx as f64;
        if distance > 1.0 {
            color
        } else if distance > 0.0 {
            enlight(color, distance)
        } else {
            Color::BLACK
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::color::Color;
    use crate::info::BaseField;
    use crate::testing::Harness;
    use crate::zone::ZoneShape;

    #[test]
    fn fills_then_fades() {
        let mut h = Harness::new("Fill", vec![ZoneShape::linear(10)]);
        h.set(BaseField::UserColors, |b| {
            b.user_colors = vec![Color::new(0, 255, 0)];
        });
        // speed 50: 0.5/60 per frame; frame 61 draws progress 0.5 -> LEDs 0..4 filled.
        h.frames(61);
        assert_eq!(h.led(0, 0), Color::new(0, 255, 0));
        assert_eq!(h.led(0, 3), Color::new(0, 255, 0));
        assert_eq!(h.led(0, 6), Color::BLACK);
        // Second period (time 1..2): everything fades together.
        h.frames(90);
        let c = h.led(0, 9);
        assert!(c.g > 0 && c.g < 255 && c == h.led(0, 0), "{c:?}");
    }
}
