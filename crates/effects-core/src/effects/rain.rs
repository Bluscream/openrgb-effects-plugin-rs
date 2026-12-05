//! Rain: drops falling down the rows with a fading trail.

use super::common::{get, slider};
use crate::color::{Color, enlight, interpolate, random_rgb};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::{Zone, ZoneShape};
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Droplet effect",
    reversible: true,
    min_speed: 1,
    max_speed: 200,
    min_slider2: 1,
    max_slider2: 50,
    slider2_name: "Drops",
    user_colors: 5,
    allow_only_first: true,
    has_custom_settings: true,
    ..EffectInfo::new("Rain", "Rain", Category::Advanced)
};

#[derive(Debug, Clone, Copy)]
struct Drop {
    progress: f64,
    color: Color,
    col: u32,
    speed_mult: f32,
    size: u32,
}

impl Drop {
    /// `GetColor` for one drop: `None` when the drop does not cover `(x, y)`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ conversions
    fn color(&self, x: u32, y: u32) -> Option<Color> {
        if self.col < x || self.col > (x + self.size).wrapping_sub(1) {
            return None;
        }
        let distance = (self.progress - f64::from(y)) as f32;
        let trail = ((self.speed_mult - 1.0) * (self.size / 2 + 1) as f32) as i32;
        let reach = self
            .size
            .wrapping_add(1)
            .wrapping_add(trail.cast_unsigned());
        if !(distance >= 0.0 && distance <= reach as f32) {
            return None;
        }
        let whole = distance.trunc();
        let frac = distance - whole;
        Some(if whole == 0.0 {
            enlight(self.color, f64::from(frac))
        } else if whole > 0.0 && whole <= self.size as f32 {
            self.color
        } else {
            interpolate(
                Color::BLACK,
                self.color,
                (0.75 / f64::from(whole - self.size as f32)) as f32,
            )
        })
    }
}

/// Rain.
#[derive(Debug)]
pub struct Rain {
    drops: Vec<Vec<Drop>>,
    size: u32,
}

impl Default for Rain {
    fn default() -> Self {
        Self {
            drops: Vec::new(),
            size: 1,
        }
    }
}

impl Rain {
    fn color(&self, zone: usize, x: u32, y: u32) -> Color {
        self.drops[zone]
            .iter()
            .find_map(|d| d.color(x, y))
            .unwrap_or(Color::BLACK)
    }

    fn trigger(&mut self, zone: usize, w: u32, base: &Base, rng: &mut Rng) {
        let max_drops = cpp::min(w, base.slider2) as usize;
        if self.drops[zone].len() < max_drops
            && cpp::rand_mod(rng, 2 + base.fps.max(1) / w.max(1)) == 0
        {
            let color = if base.only_first {
                base.color(0)
            } else if base.random {
                random_rgb(rng)
            } else {
                base.color(rng.usize(0..base.user_colors.len().max(1)))
            };
            let col = cpp::rand_mod(rng, w);
            #[allow(clippy::cast_precision_loss)] // rand() % 3 + 1 as float
            let speed_mult = cpp::rand_mod(rng, 3) as f32 + 1.0 + cpp::rand_unit(rng);
            self.drops[zone].push(Drop {
                progress: 0.0,
                color,
                col,
                speed_mult,
                size: self.size,
            });
        }
    }

    fn run(&mut self, zone: usize, base: &Base) {
        let fps = f64::from(base.fps_f32());
        for d in &mut self.drops[zone] {
            d.progress += 0.5 * f64::from(d.speed_mult) * f64::from(base.speed) / fps;
        }
    }

    fn clean(&mut self, zone: usize, h: u32) {
        self.drops[zone]
            .retain(|d| d.progress <= f64::from(h.wrapping_add(d.size.wrapping_mul(3))));
    }

    fn set_size(&mut self, v: i64) {
        self.size = u32::try_from(v.clamp(1, 10)).unwrap_or(1);
    }
}

/// An index as the C++ `unsigned int`.
fn u(x: usize) -> u32 {
    u32::try_from(x).unwrap_or(u32::MAX)
}

impl Effect for Rain {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 25;
        base.slider2 = 20;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        if self.drops.len() < zones.len() {
            self.drops.resize(zones.len(), Vec::new());
        }
        for (i, zone) in zones.iter_mut().enumerate() {
            let reverse = zone.reverse;
            let (w, h) = if zone.shape.is_linear() {
                let n = zone.leds();
                for led in 0..n {
                    let y = if reverse { n - led - 1 } else { led };
                    zone.set_led(led, self.color(i, 0, u(y)));
                }
                (1, u(n))
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    for row in 0..rows {
                        let y = if reverse { rows - row - 1 } else { row };
                        zone.set_cell(col, row, self.color(i, u(col), u(y)));
                    }
                }
                (u(cols), u(rows))
            } else {
                continue;
            };
            self.trigger(i, w, ctx.base, ctx.rng);
            self.run(i, ctx.base);
            self.clean(i, h);
        }
    }

    fn zones_changed(&mut self, zones: &[&ZoneShape], _rng: &mut Rng) {
        self.drops = vec![Vec::new(); zones.len()];
    }

    fn save(&self) -> Value {
        json!({ "size": self.size })
    }

    fn load(&mut self, settings: &Value) {
        if let Some(v) = get::<i64>(settings, "size") {
            self.set_size(v);
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![slider(ids.id("size"), "Drop Size", self.size.into(), 1, 10)]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if event.id == "size"
            && let Some(v) = event.value_int()
        {
            self.set_size(v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    fn drop(progress: f64, speed_mult: f32, size: u32) -> Drop {
        Drop {
            progress,
            color: Color::new(0, 0, 200),
            col: 2,
            speed_mult,
            size,
        }
    }

    #[test]
    fn head_body_and_tail() {
        let d = drop(5.5, 2.0, 2);
        // trail = (2 - 1) * (2 / 2 + 1) = 2: lit from y = 5.5 - (2 + 1 + 2) up to 5.5
        assert_eq!(d.color(2, 6), None);
        assert_eq!(d.color(2, 5), Some(enlight(d.color, 0.5)));
        assert_eq!(d.color(2, 4), Some(d.color));
        assert_eq!(d.color(2, 3), Some(d.color));
        assert_eq!(
            d.color(2, 2),
            Some(interpolate(Color::BLACK, d.color, 0.75))
        );
        assert_eq!(d.color(2, 0), None, "distance 5.5 > 5");
        // Width: a drop of size 2 at column 2 covers x = 1 and 2.
        assert!(d.color(1, 4).is_some() && d.color(3, 4).is_none() && d.color(0, 4).is_none());
    }

    #[test]
    fn drops_fall_and_are_cleaned() {
        let mut h = Harness::new("Rain", vec![ZoneShape::linear(10)]);
        h.set(crate::BaseField::UserColors, |b| {
            b.user_colors = vec![Color::new(255, 0, 0); 5];
        });
        h.frames(300);
        assert!(h.buffers[0].iter().all(|c| c.g == 0 && c.b == 0));
        let mut r = Rain {
            drops: vec![vec![drop(13.1, 1.0, 1), drop(12.9, 1.0, 1)]],
            ..Rain::default()
        };
        r.clean(0, 10);
        assert_eq!(r.drops[0].len(), 1);
    }
}
