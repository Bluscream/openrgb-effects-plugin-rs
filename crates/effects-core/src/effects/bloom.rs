//! Bloom: every LED cycles through the hues at its own random pace.

use super::common::{get, slider};
use crate::color::{Hsv, hsv2rgb, hue_from_int, random_hsv};
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::{Zone, ZoneShape};
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Flower blooming effect",
    supports_random: false,
    min_speed: 10,
    max_speed: 200,
    has_custom_settings: true,
    ..EffectInfo::new("Bloom", "Bloom", Category::Random)
};

#[derive(Debug, Clone, Copy)]
struct Flower {
    hsv: Hsv,
    hue: f32,
    speed_mult: f32,
}

impl Flower {
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ float stores
    fn new(rng: &mut Rng) -> Self {
        let hsv = random_hsv(rng);
        Self {
            hsv,
            hue: hsv.hue as f32,
            speed_mult: (rng.f64() + 1.0) as f32,
        }
    }
}

/// Bloom.
#[derive(Debug)]
pub struct Bloom {
    flowers: Vec<Vec<Flower>>,
    saturation: u8,
}

impl Default for Bloom {
    fn default() -> Self {
        Self {
            flowers: Vec::new(),
            saturation: 255,
        }
    }
}

impl Bloom {
    fn reset(&mut self, sizes: impl Iterator<Item = usize>, rng: &mut Rng) {
        self.flowers = sizes
            .map(|n| (0..n).map(|_| Flower::new(rng)).collect())
            .collect();
    }

    #[allow(clippy::cast_possible_truncation)] // (int) flower.hue % 360
    fn update(&mut self, i: usize, base: &Base) {
        let delta = base.speed_f32() / base.fps_f32();
        for flower in &mut self.flowers[i] {
            flower.hue += flower.speed_mult * delta;
            flower.hsv.hue = hue_from_int((flower.hue as i32) % 360);
            flower.hsv.saturation = self.saturation;
        }
    }
}

impl Effect for Bloom {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 100;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        for i in 0..zones.len() {
            if self.flowers.get(i).map(Vec::len) != Some(zones[i].shape.size()) {
                self.reset(zones.iter().map(|z| z.shape.size()), ctx.rng);
            }
            self.update(i, ctx.base);
            let flowers = &self.flowers[i];
            let zone = &mut zones[i];
            if zone.shape.is_linear() {
                let n = zone.leds();
                for (led, flower) in flowers.iter().enumerate().take(n) {
                    zone.set_led(led, hsv2rgb(&flower.hsv));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    for row in 0..rows {
                        zone.set_cell(col, row, hsv2rgb(&flowers[row * cols + col].hsv));
                    }
                }
            }
        }
    }

    fn zones_changed(&mut self, zones: &[&ZoneShape], rng: &mut Rng) {
        self.reset(zones.iter().map(|z| z.size()), rng);
    }

    fn save(&self) -> Value {
        json!({ "saturation": self.saturation })
    }

    fn load(&mut self, settings: &Value) {
        if let Some(v) = get::<i64>(settings, "saturation") {
            self.saturation = u8::try_from(v.clamp(0, 255)).unwrap_or(255);
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![slider(
            ids.id("saturation"),
            "Saturation",
            self.saturation.into(),
            0,
            255,
        )]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if event.id == "saturation"
            && let Some(v) = event.value_int()
        {
            self.saturation = u8::try_from(v.clamp(0, 255)).unwrap_or(255);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::Harness;
    use crate::zone::ZoneShape;
    use serde_json::json;

    #[test]
    fn leds_are_saturated_hues_and_saturation_applies() {
        let mut h = Harness::new(
            "Bloom",
            vec![ZoneShape::linear(10), ZoneShape::matrix(3, 2)],
        );
        h.frames(3);
        // Full saturation and value: one channel is 255, one is 0.
        for c in h.buffers.iter().flatten() {
            let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
            assert_eq!((max, min), (255, 0), "{c:?}");
        }
        h.effect.load(&json!({"saturation": 0}));
        h.frame();
        assert!(
            h.buffers[0]
                .iter()
                .all(|c| c.r == 255 && c.g == 255 && c.b == 255)
        );
        assert_eq!(h.effect.save(), json!({"saturation": 0}));
    }
}
