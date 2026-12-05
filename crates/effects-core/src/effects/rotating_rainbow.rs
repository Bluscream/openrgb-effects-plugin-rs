//! Rotating Rainbow: a rainbow rotating around the centre of each device.

use crate::color::{Color, Hsv, hsv2rgb, hue_from_int};
use crate::cpp;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A rainbow that rotates around the center of your devices",
    reversible: true,
    min_speed: 1,
    max_speed: 100,
    min_slider2: 1,
    max_slider2: 100,
    slider2_name: "Color speed",
    ..EffectInfo::new("RotatingRainbow", "Rotating Rainbow", Category::Rainbow)
};

/// Rotating Rainbow.
#[derive(Debug)]
pub struct RotatingRainbow {
    time: f64,
    // The C++ leaves these uninitialised until the first step; zero is the honest stand-in.
    cos_time: f64,
    sin_time: f64,
}

impl Default for RotatingRainbow {
    fn default() -> Self {
        Self {
            time: 1000.0,
            cos_time: 0.0,
            sin_time: 0.0,
        }
    }
}

impl Effect for RotatingRainbow {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 20;
        base.slider2 = 30;
    }

    #[allow(clippy::cast_possible_truncation)] // float parameters of GetColor
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let n = zone.leds();
                let cx = (cpp::d(n) * 0.5) as f32;
                for led in 0..n {
                    let c = self.color(b, cpp::f(led), 0.5, cx, 0.5, reverse);
                    zone.set_led(led, c);
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                let cx = ((cpp::d(cols) - 1.0) * 0.5) as f32;
                let cy = ((cpp::d(rows) - 1.0) * 0.5) as f32;
                for col in 0..cols {
                    for row in 0..rows {
                        let c = self.color(b, cpp::f(col), cpp::f(row), cx, cy, reverse);
                        zone.set_cell(col, row, c);
                    }
                }
            }
        }
        // 0.1 * Speed / (float) FPS is double arithmetic.
        self.time += 0.1 * f64::from(b.speed) / f64::from(b.fps_f32());
        self.cos_time = self.time.cos();
        self.sin_time = self.time.sin();
    }
}

impl RotatingRainbow {
    fn color(&self, base: &Base, x: f32, y: f32, cx: f32, cy: f32, reverse: bool) -> Color {
        // cos(-t) == cos(t), sin(-t) == -sin(t)
        let cosine = self.cos_time;
        let sine = if reverse {
            -self.sin_time
        } else {
            self.sin_time
        };
        let angle =
            360.0 * (f64::from((y - cy) * 2.0) * cosine + f64::from((x - cx) * 2.0) * sine) / 128.0;
        let hue = cpp::trunc_i32(self.time * f64::from(base.slider2) + angle) % 360;
        hsv2rgb(&Hsv::hue(hue_from_int(hue)))
    }
}

#[cfg(test)]
mod tests {
    use crate::color::from_hue;
    use crate::testing::Harness;
    use crate::zone::ZoneShape;

    #[test]
    fn hue_follows_time_and_angle() {
        let mut h = Harness::new("RotatingRainbow", vec![ZoneShape::matrix(3, 3)]);
        h.frame();
        // Frame 1: cos/sin still 0, hue = (int)(1000 * 30) % 360 = 120 everywhere.
        assert!(h.buffers[0].iter().all(|c| *c == from_hue(120)));
        h.frame();
        // The centre has no angle term: hue = (int)(time * 30) % 360.
        let time = 1000.0 + 0.1 * 20.0 / 60.0;
        let hue = crate::cpp::trunc_i32(time * 30.0) % 360;
        assert_eq!(h.led(0, 4), from_hue(hue));
    }
}
