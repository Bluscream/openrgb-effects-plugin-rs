//! Random Spin: each zone spins a two-colour gradient, stopping and reversing at random.

use crate::color::Color;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, BaseField, Category, EffectInfo};
use crate::qt_gradient::linear_row;
use crate::zone::{Zone, ZoneShape};
use fastrand::Rng;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A simple Random Spin for your devices",
    reversible: true,
    min_speed: 1,
    max_speed: 100,
    user_colors: 2,
    supports_random: false,
    ..EffectInfo::new("RandomSpin", "Random Spin", Category::Random)
};

#[derive(Debug, Clone, Copy)]
struct Entry {
    stop_progress: f64,
    progress: f64,
    speed_mult: f64,
    dir: bool,
    stop: bool,
    next_time_point: f64,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            stop_progress: 0.0,
            progress: 0.0,
            speed_mult: 1.0,
            dir: true,
            stop: true,
            next_time_point: 0.0,
        }
    }
}

/// Random Spin.
#[derive(Debug, Default)]
pub struct RandomSpin {
    entries: Vec<Entry>,
    gradient: Vec<Color>,
    progress: f64,
}

fn custom_rand(rng: &mut Rng, min: f64, max: f64) -> f64 {
    min + rng.f64() * (max - min)
}

impl RandomSpin {
    /// The 100x1 gradient image (the C++ list has unsorted and duplicate stops; Qt sorts them).
    fn generate(&mut self, base: &Base) {
        let (a, b) = (base.color(0), base.color(1));
        let stops = [
            (0.0, a),
            (0.15, a),
            (0.25, b),
            (0.35, a),
            (0.0, a),
            (0.65, a),
            (0.75, b),
            (0.85, a),
            (0.8, a),
        ];
        // The C++ stores float positions; Qt sees them as qreal.
        let stops = stops.map(|(p, c): (f32, Color)| (f64::from(p), c));
        self.gradient = linear_row(&stops, 100);
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn color(&self, i: usize, w: usize, entry: &Entry) -> Color {
        let progress = if entry.stop {
            entry.stop_progress
        } else {
            entry.progress
        };
        let mut percent = i as f64 / w as f64;
        percent += progress.abs();
        percent -= (percent as u64) as f64;
        let x = (percent * 100.0) as usize;
        self.gradient.get(x).copied().unwrap_or_default()
    }
}

impl Effect for RandomSpin {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 50;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        if self.gradient.is_empty() {
            self.generate(b);
        }
        self.entries.resize(zones.len(), Entry::default());
        let speed = 0.01 * f64::from(b.speed) / f64::from(b.fps_f32());
        for (zone, index) in zones.iter_mut().zip(0..) {
            let n = zone.leds();
            if n == 0 {
                continue;
            }
            let entry = &mut self.entries[index];
            if entry.next_time_point < self.progress {
                entry.stop = !entry.stop;
                let until = if entry.stop { 1.5 } else { 3.5 };
                entry.next_time_point = self.progress + custom_rand(ctx.rng, 1.0, until);
                entry.speed_mult = custom_rand(ctx.rng, 1.0, 5.0);
                entry.dir = ctx.rng.bool();
                entry.stop_progress = entry.progress;
            } else {
                // Same evaluation order as the C++: ((sign * mult) * 0.01 * Speed) / FPS.
                let sign = if entry.dir { -1.0 } else { 1.0 };
                entry.progress +=
                    sign * entry.speed_mult * 0.01 * f64::from(b.speed) / f64::from(b.fps_f32());
            }
            let entry = *entry;
            let reverse = zone.reverse;
            for led in 0..n {
                let pos = if reverse { n - led - 1 } else { led };
                zone.set_led(led, self.color(pos, n, &entry));
            }
        }
        self.progress += speed;
    }

    fn zones_changed(&mut self, zones: &[&ZoneShape], _rng: &mut Rng) {
        self.gradient.clear();
        self.entries = vec![Entry::default(); zones.len()];
    }

    fn base_changed(&mut self, field: BaseField, base: &Base, _rng: &mut Rng) {
        if field == BaseField::UserColors {
            self.generate(base);
        }
    }
}
