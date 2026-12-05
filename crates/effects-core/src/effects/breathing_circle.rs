//! Breathing Circle: a ring that grows from the centre and shrinks back.

use crate::color::{Color, random_rgb};
use crate::cpp;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A breathing circle effect",
    reversible: true,
    supports_random: true,
    min_speed: 10,
    max_speed: 100,
    user_colors: 1,
    min_slider2: 1,
    max_slider2: 20,
    slider2_name: "Thickness",
    ..EffectInfo::new("BreathingCircle", "Breathing Circle", Category::Simple)
};

/// Breathing Circle.
#[derive(Debug, Default)]
pub struct BreathingCircle {
    time: f64,
    progress: f64,
    growing: bool,
    random: Color,
}

impl Effect for BreathingCircle {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, _base: &mut Base, rng: &mut Rng) {
        self.growing = true;
        self.random = random_rgb(rng);
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let n = zone.leds();
                for led in 0..n {
                    let c = self.color(b, cpp::f(led), 0.0, cpp::f(n), 1.0);
                    zone.set_led(led, c);
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                // The C++ divides by cols-1 / rows-1 (NaN for one column, as there).
                let (w, h) = (cpp::f(cols) - 1.0, cpp::f(rows) - 1.0);
                for col in 0..cols {
                    for row in 0..rows {
                        let c = self.color(b, cpp::f(col), cpp::f(row), w, h);
                        zone.set_cell(col, row, c);
                    }
                }
            }
        }
        let previous = self.progress;
        self.time += f64::from(b.speed_f32() / b.fps_f32());
        self.progress = 0.35 * (1.0 + (0.1 * self.time).sin());
        if !self.growing && self.progress > previous {
            self.growing = true;
            self.random = random_rgb(ctx.rng);
        } else if self.growing && self.progress < previous {
            self.growing = false;
        }
    }
}

impl BreathingCircle {
    #[allow(clippy::cast_possible_truncation)] // C++ float parameters and std::min<float>
    fn color(&self, base: &Base, x: f32, y: f32, width: f32, height: f32) -> Color {
        let dx = 0.5 - f64::from(x / width);
        let dy = 0.5 - f64::from(y / height);
        // sqrt(pow + pow) as in the C++, not hypot (which rounds differently).
        let distance = f64::from(cpp::min(1.0_f32, (dx * dx + dy * dy).sqrt() as f32));
        let thickness = f64::from(base.slider2) / (0.5 * f64::from(width + height));
        if distance > self.progress || distance < self.progress - thickness {
            Color::BLACK
        } else if base.random {
            self.random
        } else {
            base.color(0)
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
    fn ring_grows_from_the_centre() {
        let mut h = Harness::new("BreathingCircle", vec![ZoneShape::matrix(9, 9)]);
        h.set(BaseField::UserColors, |b| {
            b.user_colors = vec![Color::new(0, 0, 255)];
        });
        h.set(BaseField::Slider2, |b| b.slider2 = 2);
        // Frame 1 draws with progress 0: only the exact centre (distance 0) is lit.
        h.frame();
        let lit: Vec<usize> = (0..81).filter(|&i| h.led(0, i) != Color::BLACK).collect();
        assert_eq!(lit, [4 * 9 + 4]);
        // Then progress is ~0.35: a ring 0.1–0.35 from the centre (thickness 2 / 8) is lit,
        // the centre and the corners are not.
        h.frames(10);
        assert_eq!(h.led(0, 2 * 9 + 4), Color::new(0, 0, 255));
        assert_eq!(h.led(0, 4 * 9 + 4), Color::BLACK);
        assert_eq!(h.led(0, 0), Color::BLACK);
    }
}
