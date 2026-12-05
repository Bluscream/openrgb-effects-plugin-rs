//! Rainbow Wave: a sliding rainbow.

use crate::color::{Color, Hsv, hsv2rgb, hue_from_int};
use crate::cpp;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A sliding Rainbow",
    reversible: true,
    min_speed: 1,
    max_speed: 100,
    min_slider2: 1,
    max_slider2: 50,
    slider2_name: "Frequency",
    supports_random: false,
    ..EffectInfo::new("RainbowWave", "Rainbow Wave", Category::Rainbow)
};

/// Rainbow Wave.
#[derive(Debug, Default)]
pub struct RainbowWave {
    progress: f32,
}

#[allow(clippy::cast_possible_truncation)] // int HUE = float expression
fn hue_at(progress: f32, position: usize, width: f32) -> Color {
    // (Progress + position) * Width: float maths, truncated to int, stored unsigned.
    let hue = ((progress + cpp::f(position)) * width) as i32;
    hsv2rgb(&Hsv::hue(hue_from_int(hue)))
}

impl Effect for RainbowWave {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 40;
        base.slider2 = 10;
    }

    #[allow(clippy::cast_possible_truncation)] // C++ int HUE = float expression
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let width = b.slider2_f32();
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            match zone.zone_type() {
                crate::zone::ZoneType::Single => {
                    let c = hsv2rgb(&Hsv::hue(hue_from_int((self.progress * width) as i32)));
                    zone.set_all(c);
                }
                _ if zone.shape.is_linear() => {
                    let n = zone.leds();
                    for led in 0..n {
                        let pos = if reverse { n - 1 - led } else { led };
                        zone.set_led(led, hue_at(self.progress, pos, width));
                    }
                }
                _ if zone.shape.is_matrix() => {
                    let (cols, rows) = (zone.shape.width, zone.shape.height);
                    for col in 0..cols {
                        let pos = if reverse { cols - 1 - col } else { col };
                        let c = hue_at(self.progress, pos, width);
                        for row in 0..rows {
                            zone.set_cell(col, row, c);
                        }
                    }
                }
                _ => {}
            }
        }
        if self.progress < 360.0 {
            self.progress += b.speed_f32() / b.fps_f32();
        } else {
            self.progress = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::color::from_hue;
    use crate::testing::Harness;
    use crate::zone::ZoneShape;

    #[test]
    fn neighbours_are_frequency_degrees_apart() {
        let mut h = Harness::new(
            "RainbowWave",
            vec![ZoneShape::linear(4), ZoneShape::single(2)],
        );
        h.frame();
        // progress 0, frequency 10: hues 0, 10, 20, 30.
        for led in 0..4 {
            assert_eq!(h.led(0, led), from_hue(i32::try_from(led).unwrap() * 10));
        }
        assert_eq!(h.led(1, 1), from_hue(0));
        // speed 40 at 60 FPS: progress 2/3 per frame -> hue (2/3 + 0) * 10 = 6 on frame 2.
        h.frame();
        assert_eq!(h.led(0, 0), from_hue(6));
    }

    #[test]
    fn reverse_flips_the_direction() {
        let mut h = Harness::new("RainbowWave", vec![ZoneShape::linear(4)]);
        h.reverse[0] = true;
        h.frame();
        assert_eq!(h.led(0, 3), from_hue(0));
        assert_eq!(h.led(0, 0), from_hue(30));
    }
}
