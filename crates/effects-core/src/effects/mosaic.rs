//! Mosaic: tiles light up at random and fade out.

use super::common::{
    colors_item, colors_json, event_colors, get, json_colors, picker_colors, slider,
};
use crate::color::{Color, Hsv, hsv2rgb, random_hsv, rgb2hsv};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::{Zone, ZoneShape};
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Tiles randomly spawning across your devices",
    reversible: true,
    min_speed: 1,
    max_speed: 200,
    has_custom_settings: true,
    ..EffectInfo::new("Mosaic", "Mosaic", Category::Simple)
};

#[derive(Debug, Clone, Copy)]
struct Tile {
    hsv: Hsv,
    brightness: f32,
    decrease_speed_mult: f32,
}

impl Default for Tile {
    fn default() -> Self {
        Self {
            hsv: Hsv::default(),
            brightness: 0.0,
            decrease_speed_mult: 1.0,
        }
    }
}

/// Mosaic.
#[derive(Debug)]
pub struct Mosaic {
    tiles: Vec<Vec<Tile>>,
    colors: Vec<Color>,
    rarity: u32,
}

impl Default for Mosaic {
    fn default() -> Self {
        Self {
            tiles: Vec::new(),
            colors: vec![Color::BLACK],
            rarity: 10,
        }
    }
}

impl Mosaic {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ float stores
    fn update(&mut self, i: usize, base: &Base, rng: &mut Rng) {
        for tile in &mut self.tiles[i] {
            if tile.brightness <= 0.0 && cpp::rand_mod(rng, self.rarity) == 0 {
                tile.brightness = 1.0;
                tile.decrease_speed_mult = (rng.f64() + 1.0) as f32;
                tile.hsv = if base.random {
                    random_hsv(rng)
                } else {
                    rgb2hsv(self.colors[rng.usize(0..self.colors.len())])
                };
            }
            tile.brightness = (f64::from(tile.brightness)
                - 0.0005 * f64::from(base.speed) * f64::from(tile.decrease_speed_mult))
                as f32;
            tile.hsv.value = if tile.brightness > 0.0 {
                (tile.brightness * 255.0) as u8
            } else {
                0
            };
        }
    }

    fn set_rarity(&mut self, v: i64) {
        self.rarity = u32::try_from(v.clamp(10, 2000)).unwrap_or(10);
    }
}

impl Effect for Mosaic {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 10;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        if self.tiles.len() < zones.len() {
            self.tiles.resize(zones.len(), Vec::new());
        }
        for (i, zone) in zones.iter_mut().enumerate() {
            self.tiles[i].resize(zone.shape.size(), Tile::default());
            self.update(i, ctx.base, ctx.rng);
            let tiles = &self.tiles[i];
            if zone.shape.is_linear() {
                let n = zone.leds();
                for (led, tile) in tiles.iter().enumerate().take(n) {
                    zone.set_led(led, hsv2rgb(&tile.hsv));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    for row in 0..rows {
                        zone.set_cell(col, row, hsv2rgb(&tiles[row * cols + col].hsv));
                    }
                }
            }
        }
    }

    fn zones_changed(&mut self, zones: &[&ZoneShape], _rng: &mut Rng) {
        self.tiles = zones
            .iter()
            .map(|z| vec![Tile::default(); z.size()])
            .collect();
    }

    fn save(&self) -> Value {
        json!({ "colors": colors_json(&self.colors), "rarity": self.rarity })
    }

    fn load(&mut self, settings: &Value) {
        if let Some(colors) = settings.get("colors").and_then(json_colors) {
            self.colors = picker_colors(colors);
        }
        if let Some(v) = get::<i64>(settings, "rarity") {
            self.set_rarity(v);
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![
            colors_item(ids.id("colors"), "Colors", &self.colors),
            slider(ids.id("rarity"), "Rarity", self.rarity.into(), 10, 2000),
        ]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        match event.id.as_str() {
            "colors" => self.colors = event_colors(event.value.as_ref()),
            "rarity" => {
                if let Some(v) = event.value_int() {
                    self.set_rarity(v);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    #[test]
    fn tiles_fade_from_full_value() {
        let mut m = Mosaic {
            colors: vec![Color::new(0, 255, 0)],
            ..Mosaic::default()
        };
        m.tiles = vec![vec![Tile::default(); 1]];
        let base = Base {
            speed: 100,
            ..Base::default()
        };
        let mut rng = Rng::with_seed(1);
        // Rarity 10: the tile lights within a few frames.
        while m.tiles[0][0].brightness <= 0.0 {
            m.update(0, &base, &mut rng);
        }
        let t = m.tiles[0][0];
        let expected = 1.0 - 0.0005 * 100.0 * f64::from(t.decrease_speed_mult);
        assert!((f64::from(t.brightness) - expected).abs() < 1e-6);
        assert_eq!(t.hsv.hue, 120);
    }

    #[test]
    fn settings_round_trip() {
        let mut h = Harness::new("Mosaic", vec![ZoneShape::matrix(4, 3)]);
        h.effect.load(&json!({"colors": [255, 65280], "rarity": 5}));
        assert_eq!(
            h.effect.save(),
            json!({"colors": [255, 65280], "rarity": 10})
        );
        h.frames(50);
        assert!(h.buffers[0].iter().all(|c| c.b == 0));
    }
}
