//! Motion Points: dots entering from a random edge and crossing the devices.

use crate::color::{Color, enlight, random_rgb};
use crate::cpp;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, BaseField, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Multiple points that moves in all directions on your devices",
    reversible: true,
    min_speed: 1,
    max_speed: 200,
    user_colors: 2,
    min_slider2: 1,
    max_slider2: 100,
    slider2_name: "Number of points",
    ..EffectInfo::new("MotionPoints", "Motion Points", Category::Random)
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
    speed_mult: f32,
    dir: Dir,
    color: Color,
}

impl Point {
    #[allow(clippy::cast_possible_truncation)] // (double) rand() / RAND_MAX stored in float
    fn new(color: Color, rng: &mut Rng) -> Self {
        let dir = [Dir::Left, Dir::Right, Dir::Up, Dir::Down][rng.usize(0..4)];
        let speed_mult = (rng.f64() + 1.0) as f32;
        let r = rng.f64() as f32;
        let (x, y) = match dir {
            Dir::Left => (1.0, r),
            Dir::Right => (0.0, r),
            Dir::Up => (r, 1.0),
            Dir::Down => (r, 0.0),
        };
        Self {
            x,
            y,
            speed_mult,
            dir,
            color,
        }
    }

    fn step(&mut self, delta: f32) {
        match self.dir {
            Dir::Left => self.x -= delta,
            Dir::Right => self.x += delta,
            Dir::Up => self.y -= delta,
            Dir::Down => self.y += delta,
        }
    }

    fn is_out(&self) -> bool {
        self.x < 0.0 || self.y < 0.0 || self.x > 1.0 || self.y > 1.0
    }
}

/// Motion Points.
#[derive(Debug, Default)]
pub struct MotionPoints {
    points: Vec<Point>,
}

fn point_color(base: &Base, rng: &mut Rng) -> Color {
    if base.random {
        random_rgb(rng)
    } else {
        // UserColors[rand() % UserColors.size()] (resized to 2 by SetSlider2Val)
        base.color(rng.usize(0..2))
    }
}

impl MotionPoints {
    /// `SetSlider2Val`: a fresh set of points.
    fn reset(&mut self, base: &Base, rng: &mut Rng) {
        self.points = (0..base.slider2)
            .map(|_| Point::new(point_color(base, rng), rng))
            .collect();
    }

    fn color(&self, x: f32, y: f32, w: f32, h: f32) -> Color {
        for p in &self.points {
            let dx = f64::from(p.x * w - x);
            let dy = f64::from(p.y * h - y);
            #[allow(clippy::cast_possible_truncation)] // float distance = sqrt(double)
            let distance = (dx.powf(2.0) + dy.powf(2.0)).sqrt() as f32;
            if distance <= 1.0 {
                return enlight(p.color, f64::from(1.0 - distance));
            }
        }
        Color::BLACK
    }
}

impl Effect for MotionPoints {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, rng: &mut Rng) {
        base.speed = 100;
        base.slider2 = 20;
        base.user_colors.resize(2, Color::BLACK);
        self.reset(base, rng);
    }

    #[allow(clippy::cast_possible_truncation)] // float Move(0.0001 * Speed * mult)
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        for i in 0..self.points.len() {
            let delta = (0.0001 * f64::from(b.speed) * f64::from(self.points[i].speed_mult)) as f32;
            self.points[i].step(delta);
            if self.points[i].is_out() {
                self.points[i] = Point::new(point_color(b, ctx.rng), ctx.rng);
            }
        }
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let n = zone.leds();
                for led in 0..n {
                    zone.set_led(led, self.color(cpp::f(led), 0.0, cpp::f(n), 1.0));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    for row in 0..rows {
                        let c = self.color(cpp::f(col), cpp::f(row), cpp::f(cols), cpp::f(rows));
                        zone.set_cell(col, row, c);
                    }
                }
            }
        }
    }

    fn base_changed(&mut self, field: BaseField, base: &Base, rng: &mut Rng) {
        if field == BaseField::Slider2 {
            self.reset(base, rng);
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
    fn slider_sets_the_number_of_points_and_points_light_leds() {
        let mut h = Harness::new("MotionPoints", vec![ZoneShape::matrix(20, 20)]);
        h.set(BaseField::UserColors, |b| {
            b.user_colors = vec![Color::new(255, 0, 0), Color::new(255, 0, 0)];
        });
        h.set(BaseField::Slider2, |b| b.slider2 = 30);
        h.frames(5);
        let lit = h.buffers[0].iter().filter(|c| c.r > 0).count();
        assert!(lit > 0 && lit <= 30 * 4, "{lit} LEDs lit");
        assert!(h.buffers[0].iter().all(|c| c.g == 0 && c.b == 0));
    }
}
