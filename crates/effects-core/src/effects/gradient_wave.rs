//! Gradient Wave: a two-colour gradient sliding back and forth.

use crate::color::{Color, random_rgb};
use crate::cpp;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, BaseField, Category, EffectInfo};
use crate::zone::{Zone, ZoneShape};
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Similar to rainbow wave but with 2 colors",
    reversible: true,
    min_speed: 1,
    max_speed: 30,
    user_colors: 2,
    ..EffectInfo::new("GradientWave", "GradientWave", Category::Advanced)
};

/// Gradient Wave.
#[derive(Debug, Default)]
pub struct GradientWave {
    progress: Vec<f32>,
    random: [Color; 2],
}

/// `GetGradientPos` folded back into `0..=count`.
fn gradient_pos(progress: f32, index: usize, count: usize) -> f32 {
    let (p, n) = (progress + cpp::f(index), cpp::f(count));
    let pos = if p > n { n - (p - n) } else { p };
    if pos <= 0.0 { -pos } else { pos }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // int(...) in the C++
fn mix(start: Color, end: Color, t: f32) -> Color {
    let ch =
        |from: u8, to: u8| (f32::from(from) + t * (f32::from(to) - f32::from(from))) as i32 as u8;
    Color::new(ch(start.r, end.r), ch(start.g, end.g), ch(start.b, end.b))
}

impl Effect for GradientWave {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 10;
    }

    #[allow(clippy::cast_possible_truncation)] // float speed_mult = 0.1 * (float) LEDCount
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let base = ctx.base;
        let (start, end) = if base.random {
            (self.random[0], self.random[1])
        } else {
            (base.color(0), base.color(1))
        };
        if self.progress.len() != zones.len() {
            self.progress = vec![0.0; zones.len()];
        }
        let speed = base.speed_f32() / base.fps_f32();
        for (zone, progress) in zones.iter_mut().zip(self.progress.iter_mut()) {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let leds = zone.leds();
                for led in 0..leds {
                    let c = mix(
                        start,
                        end,
                        gradient_pos(*progress, led, leds) / cpp::f(leds),
                    );
                    zone.set_led(if reverse { leds - 1 - led } else { led }, c);
                }
                let mult = if leds > 0 {
                    (0.1 * cpp::d(leds)) as f32
                } else {
                    1.0
                };
                advance(progress, cpp::f(leds) * 2.0, mult * speed);
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    let c = mix(
                        start,
                        end,
                        gradient_pos(*progress, col, cols) / cpp::f(cols),
                    );
                    let x = if reverse { cols - 1 - col } else { col };
                    for row in 0..rows {
                        zone.set_cell(x, row, c);
                    }
                }
                advance(progress, cpp::f(cols) * 2.0, speed);
            }
        }
    }

    fn zones_changed(&mut self, _zones: &[&ZoneShape], _rng: &mut Rng) {
        self.progress.clear();
    }

    fn base_changed(&mut self, field: BaseField, base: &Base, rng: &mut Rng) {
        if field == BaseField::Random && base.random {
            self.random = [random_rgb(rng), random_rgb(rng)];
        }
    }
}

fn advance(progress: &mut f32, limit: f32, step: f32) {
    if *progress < limit {
        *progress += step;
    } else {
        *progress = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    #[test]
    fn first_frame_is_a_plain_gradient() {
        let mut h = Harness::new(
            "GradientWave",
            vec![ZoneShape::linear(4), ZoneShape::matrix(4, 2)],
        );
        h.set(BaseField::UserColors, |b| {
            b.user_colors = vec![Color::new(0, 0, 0), Color::new(200, 100, 40)];
        });
        h.frame();
        let expect = [0.0, 0.25, 0.5, 0.75].map(|t| mix(Color::BLACK, Color::new(200, 100, 40), t));
        assert_eq!(h.buffers[0], expect.to_vec());
        assert_eq!(h.buffers[1][..4], expect);
        assert_eq!(h.buffers[1][4..], expect);
        assert_eq!(expect[1], Color::new(50, 25, 10));
    }

    #[test]
    fn position_folds_back() {
        assert!((gradient_pos(3.0, 2, 4) - 3.0).abs() < 1e-6);
        // 7 + 3 = 10 > 4: 4 - (10 - 4) = -2, folded to 2.
        assert!((gradient_pos(7.0, 3, 4) - 2.0).abs() < 1e-6);
    }
}
