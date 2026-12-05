//! Moving Panes: vertical panes whose two colours slide in opposite directions.

use crate::color::{Color, interpolate};
use crate::cpp;
use crate::cpp::pi::PI2;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Parts of your devices in symmetrical motion",
    reversible: true,
    min_speed: 1,
    max_speed: 100,
    user_colors: 2,
    min_slider2: 2,
    max_slider2: 50,
    slider2_name: "Divisions",
    supports_random: false,
    ..EffectInfo::new("MovingPanes", "Moving Panes", Category::Advanced)
};

/// Moving Panes.
#[derive(Debug, Default)]
pub struct MovingPanes {
    time: f64,
}

impl Effect for MovingPanes {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 50;
        base.slider2 = 4;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let n = zone.leds();
                for led in 0..n {
                    let (p, len) = (cpp::f(led), cpp::f(n));
                    zone.set_led(led, self.color(b, p, p, len, len, reverse));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    for row in 0..rows {
                        let c = self.color(
                            b,
                            cpp::f(col),
                            cpp::f(row),
                            cpp::f(cols),
                            cpp::f(rows),
                            reverse,
                        );
                        zone.set_cell(col, row, c);
                    }
                }
            }
        }
        self.time += 0.1 * f64::from(b.speed_f32()) / f64::from(b.fps_f32());
    }
}

impl MovingPanes {
    #[allow(clippy::cast_possible_truncation)] // C++ int / float conversions
    fn color(&self, b: &Base, x: f32, y: f32, width: f32, height: f32, reverse: bool) -> Color {
        let pane = (x / (width / b.slider2_f32())) as i32;
        let odd = pane % 2 != 0;
        let pi4: f32 = PI2 * 0.25;
        let time = (if reverse { self.time } else { -self.time }) as f32;
        let sign = if odd { 1.0 } else { -1.0 };
        let angle =
            f64::from(y) / (f64::from(height) * 0.25) + f64::from(sign * time) + f64::from(pi4);
        let mix = f64::midpoint(1.0, angle.sin()) as f32;
        let (from, to) = if odd {
            (b.color(1), b.color(0))
        } else {
            (b.color(0), b.color(1))
        };
        interpolate(from, to, mix)
    }
}

#[cfg(test)]
mod tests {
    use crate::color::Color;
    use crate::info::BaseField;
    use crate::testing::Harness;
    use crate::zone::ZoneShape;

    #[test]
    fn neighbouring_panes_mirror_each_other() {
        let mut h = Harness::new("MovingPanes", vec![ZoneShape::matrix(8, 1)]);
        h.set(BaseField::UserColors, |b| {
            b.user_colors = vec![Color::new(255, 0, 0), Color::new(0, 0, 255)];
        });
        h.frame();
        // 4 divisions of 8 columns: panes [0,1] [2,3] [4,5] [6,7]; at time 0 pane 0 and pane 1
        // interpolate with mirrored colours and the same phase.
        let (a, b) = (h.led(0, 0), h.led(0, 2));
        assert_eq!((a.r, a.b), (b.b, b.r));
        assert_eq!(h.led(0, 0), h.led(0, 4));
    }
}
