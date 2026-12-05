//! Comet: a bright head with a fading tail sweeps across the devices.

use super::common::paint_columns;
use crate::color::{Color, Hsv, hsv2rgb, rgb2hsv, u8_from_f64};
use crate::cpp;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A comet that travels through your devices",
    reversible: true,
    min_speed: 1,
    max_speed: 50,
    user_colors: 1,
    min_slider2: 1,
    max_slider2: 100,
    slider2_name: "Comet size",
    ..EffectInfo::new("Comet", "Comet", Category::Simple)
};

/// Comet.
#[derive(Debug, Default)]
pub struct Comet {
    time: f64,
    progress: f64,
    tmp: Hsv,
}

impl Effect for Comet {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 25;
        base.slider2 = 50;
    }

    #[allow(clippy::cast_possible_truncation)] // std::modf(float) on the double time
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            paint_columns(zone, reverse, |i, n| self.color(b, i, n));
        }
        self.time += 0.01 * f64::from(b.speed) / f64::from(b.fps_f32());
        self.progress = f64::from(cpp::fract(self.time as f32));
    }
}

impl Comet {
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ float maths
    fn color(&mut self, b: &Base, i: usize, width: usize) -> Color {
        let comet_size = (0.01 * f64::from(b.slider2) * width as f64) as f32;
        let position = (self.progress * 2.0 * width as f64) as f32;
        if i as f32 > position {
            return Color::BLACK;
        }
        let distance = position - i as f32;
        let value: f64 = if distance > comet_size {
            0.0
        } else if distance == 0.0 {
            1.0
        } else {
            f64::from(1.0 - distance / comet_size)
        };
        if b.random {
            let hue =
                cpp::trunc_i32(1000.0 * self.time + f64::from(distance / comet_size) * 360.0) % 360;
            self.tmp.hue = crate::color::hue_from_int(hue);
            self.tmp.saturation = u8_from_f64(value.powf(0.2) * 255.0);
            self.tmp.value = u8_from_f64(value.powf(3.0) * 255.0);
        } else {
            let user = rgb2hsv(b.color(0));
            self.tmp.hue = user.hue;
            self.tmp.saturation = u8_from_f64(value.powf(0.2) * f64::from(user.saturation));
            self.tmp.value = u8_from_f64(value.powf(3.0) * f64::from(user.value));
        }
        hsv2rgb(&self.tmp)
    }
}

#[cfg(test)]
mod tests {
    use crate::color::Color;
    use crate::info::BaseField;
    use crate::testing::Harness;
    use crate::zone::ZoneShape;

    #[test]
    fn head_is_brightest_tail_fades() {
        let mut h = Harness::new("Comet", vec![ZoneShape::linear(20)]);
        h.set(BaseField::UserColors, |b| {
            b.user_colors = vec![Color::new(255, 0, 0)];
        });
        // speed 25 at 60 FPS: progress 0.25/60 per frame; frame 61 draws progress 1/4, so the
        // head (position = progress * 2 * width) is at LED 10.
        h.frames(61);
        let near_head = h.led(0, 9);
        // value 0.9: V = 0.9^3 * 255 = 185, saturation 0.9^0.2 * 255 = 249
        assert_eq!((near_head.r, near_head.g, near_head.b), (185, 5, 5));
        assert!(h.led(0, 5).r < near_head.r && h.led(0, 5).r > 0);
        assert_eq!(h.led(0, 12), Color::BLACK, "nothing ahead of the head");
    }
}
