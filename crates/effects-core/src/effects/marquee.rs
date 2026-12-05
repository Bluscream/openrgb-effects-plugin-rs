//! Marquee: every n-th LED lit, moving along.

use super::common::paint_columns;
use crate::color::{Color, Hsv, hsv2rgb};
use crate::cpp;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A simple marquee for your devices",
    reversible: true,
    min_speed: 1,
    max_speed: 200,
    user_colors: 1,
    min_slider2: 2,
    max_slider2: 20,
    slider2_name: "Spacing",
    ..EffectInfo::new("Marquee", "Marquee", Category::Simple)
};

/// Marquee.
#[derive(Debug, Default)]
pub struct Marquee {
    progress: f64,
    random: Hsv,
}

impl Effect for Marquee {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        self.random = Hsv::hue(0);
        base.speed = 50;
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // (int) progress
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let lit = if b.random {
            hsv2rgb(&self.random)
        } else {
            b.color(0)
        };
        // (i + (int) progress) % spacing, in unsigned arithmetic.
        let offset = cpp::trunc_i32(self.progress) as u32;
        let spacing = b.slider2.max(1);
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            paint_columns(zone, reverse, |i, _| {
                let i = u32::try_from(i).unwrap_or(u32::MAX);
                if i.wrapping_add(offset) % spacing == 0 {
                    lit
                } else {
                    Color::BLACK
                }
            });
        }
        self.progress += 0.1 * f64::from(b.speed) / f64::from(b.fps_f32());
        if b.random {
            self.random.hue = (self.random.hue + 1) % 360;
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
    fn every_spacing_led_is_lit_and_moves() {
        let mut h = Harness::new("Marquee", vec![ZoneShape::linear(6)]);
        let red = Color::new(255, 0, 0);
        h.set(BaseField::UserColors, |b| b.user_colors = vec![red]);
        h.set(BaseField::Slider2, |b| b.slider2 = 3);
        h.frame();
        let lit: Vec<bool> = h.buffers[0].iter().map(|c| *c == red).collect();
        assert_eq!(lit, [true, false, false, true, false, false]);
        // speed 50 at 60 FPS: progress +1/12 per frame -> one LED further after 12 frames
        // (13 to stay clear of float rounding at exactly 1.0).
        h.frames(13);
        let lit: Vec<bool> = h.buffers[0].iter().map(|c| *c == red).collect();
        assert_eq!(lit, [false, false, true, false, false, true]);
    }
}
