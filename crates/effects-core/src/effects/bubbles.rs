//! Bubbles: rings expanding from random centres.

use super::common::{color_item, event_color, get, json_color, slider};
use crate::color::{BlendFn, Color, hsv2rgb, random_rgb, rgb2hsv};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Bloop bloop",
    user_colors: 5,
    has_custom_settings: true,
    ..EffectInfo::new("Bubbles", "Bubbles", Category::Advanced)
};

#[derive(Debug, Clone, Copy)]
struct Bubble {
    radius: f64,
    speed: f64,
    color: Color,
    center: (f64, f64),
}

/// Bubbles.
#[derive(Debug)]
pub struct Bubbles {
    active: Vec<Bubble>,
    background: Color,
    max_count: u32,
    rarity: u32,
    speed_mult: u32,
    max_expansion: u32,
    thickness: u32,
}

impl Default for Bubbles {
    fn default() -> Self {
        Self {
            active: Vec::new(),
            background: Color::BLACK,
            max_count: 10,
            rarity: 50,
            speed_mult: 1,
            max_expansion: 100,
            thickness: 10,
        }
    }
}

/// The sliders: id, label, minimum, maximum.
const SLIDERS: [(&str, &str, u32, u32); 5] = [
    ("max_bubbles", "Max bubbles", 1, 20),
    ("rarity", "Rarity", 1, 1000),
    ("max_expansion", "Max expansion", 1, 500),
    ("bubbles_thickness", "Bubbles thickness", 1, 50),
    ("speed_mult", "Speed", 1, 100),
];

impl Bubbles {
    fn init_bubble(&mut self, base: &Base, rng: &mut Rng) {
        // 1 + 10 * (r - 1) * (-1); negating is exact, like the multiplication by -1.
        let speed = 1.0 + -(10.0 * (rng.f64() - 1.0));
        let color = if base.random {
            random_rgb(rng)
        } else {
            base.color(rng.usize(0..base.user_colors.len().max(1)))
        };
        let x = -(rng.f64() - 1.0);
        let y = -(rng.f64() - 1.0);
        self.active.push(Bubble {
            radius: 0.0,
            speed,
            color,
            center: (x, y),
        });
    }

    /// `Cleanup`: erasing inside the loop skips the bubble after each erased one.
    fn cleanup(&mut self) {
        let mut i = 0;
        while i < self.active.len() {
            if self.active[i].radius > f64::from(self.max_expansion) {
                self.active.remove(i);
            }
            i += 1;
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // int val = double value
    fn color(&self, x: usize, y: usize, w: usize, h: usize) -> Color {
        let mut brightest = None;
        let mut val: i32 = 0;
        for (index, bubble) in self.active.iter().enumerate() {
            let dx = cpp::d(w) * bubble.center.0 - cpp::d(x);
            let dy = cpp::d(h) * bubble.center.1 - cpp::d(y);
            let distance = (dx.powf(2.0) + dy.powf(2.0)).sqrt();
            let shallow = (distance - bubble.radius).abs() / (0.1 * f64::from(self.thickness));
            let value = cpp::min(255.0, 255.0 * (1.0 / shallow.powf(2.0)));
            if value > f64::from(val) {
                brightest = Some(index);
                val = value as i32;
            }
        }
        match brightest {
            Some(index) => {
                let mut hsv = rgb2hsv(self.active[index].color);
                hsv.value = val as u8;
                BlendFn::Screen.apply(hsv2rgb(&hsv), self.background)
            }
            None => self.background,
        }
    }

    fn set_slider(&mut self, id: &str, value: i64) {
        let Some(&(_, _, min, max)) = SLIDERS.iter().find(|s| s.0 == id) else {
            return;
        };
        let v = u32::try_from(value.clamp(min.into(), max.into())).unwrap_or(min);
        match id {
            "max_bubbles" => self.max_count = v,
            "rarity" => self.rarity = v,
            "max_expansion" => self.max_expansion = v,
            "bubbles_thickness" => self.thickness = v,
            _ => self.speed_mult = v,
        }
    }

    fn slider_value(&self, id: &str) -> u32 {
        match id {
            "max_bubbles" => self.max_count,
            "rarity" => self.rarity,
            "max_expansion" => self.max_expansion,
            "bubbles_thickness" => self.thickness,
            _ => self.speed_mult,
        }
    }
}

impl Effect for Bubbles {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let n = zone.leds();
                for led in 0..n {
                    zone.set_led(led, self.color(led, 0, n, 1));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    for row in 0..rows {
                        zone.set_cell(col, row, self.color(col, row, cols, rows));
                    }
                }
            }
        }
        let fps = f64::from(b.fps_f32());
        for bubble in &mut self.active {
            bubble.radius += 0.2 * f64::from(self.speed_mult) * bubble.speed / fps;
        }
        if cpp::rand_mod(ctx.rng, self.rarity) == 0 && self.active.len() < self.max_count as usize {
            self.init_bubble(b, ctx.rng);
        }
        self.cleanup();
    }

    fn save(&self) -> Value {
        json!({
            "max_bubbles": self.max_count,
            "rarity": self.rarity,
            "speed_mult": self.speed_mult,
            "max_expansion": self.max_expansion,
            "bubbles_thickness": self.thickness,
            "background": self.background.to_openrgb(),
        })
    }

    fn load(&mut self, settings: &Value) {
        for (id, ..) in SLIDERS {
            if let Some(v) = get::<i64>(settings, id) {
                self.set_slider(id, v);
            }
        }
        if let Some(c) = settings.get("background").and_then(json_color) {
            self.background = c;
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let mut items = vec![color_item(
            ids.id("background"),
            "Background",
            self.background,
        )];
        items.extend(SLIDERS.iter().map(|&(id, label, min, max)| {
            slider(
                ids.id(id),
                label,
                self.slider_value(id).into(),
                min.into(),
                max.into(),
            )
        }));
        items
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if event.id == "background" {
            if let Some(c) = event_color(event.value.as_ref()) {
                self.background = c;
            }
        } else if let Some(v) = event.value_int() {
            self.set_slider(&event.id, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;
    use crate::zone::ZoneShape;

    #[test]
    fn ring_brightness_and_cleanup_follow_the_cpp() {
        let mut b = Bubbles {
            background: Color::new(0, 0, 40),
            ..Bubbles::default()
        };
        let bubble = |radius| Bubble {
            radius,
            speed: 1.0,
            color: Color::new(255, 0, 0),
            center: (0.5, 0.0),
        };
        b.active = vec![bubble(2.0)];
        // On the ring: full value, screened over the background.
        assert_eq!(
            b.color(7, 0, 10, 1),
            BlendFn::Screen.apply(Color::new(255, 0, 0), b.background)
        );
        assert_eq!(b.color(7, 0, 10, 1), Color::new(255, 1, 41));
        // shallow = 1 / 1 -> value 255 / 1 = 255; shallow 2 -> 63.
        let far = b.color(1, 0, 10, 1);
        assert_eq!(
            far,
            BlendFn::Screen.apply(Color::new(63, 0, 0), b.background)
        );
        // Two bubbles past the maximum in a row: the second survives (erase skips it).
        b.active = vec![bubble(200.0), bubble(200.0), bubble(1.0)];
        b.cleanup();
        assert_eq!(b.active.len(), 2);
    }

    #[test]
    fn settings_round_trip_and_clamp() {
        let mut h = Harness::new("Bubbles", vec![ZoneShape::linear(8)]);
        h.effect
            .load(&json!({"max_bubbles": 99, "rarity": 1, "background": 255}));
        let saved = h.effect.save();
        assert_eq!(saved["max_bubbles"], 20);
        assert_eq!(saved["rarity"], 1);
        assert_eq!(saved["background"], 255);
        h.frames(30);
        assert!(h.buffers[0].iter().all(|c| c.r == 255));
    }
}
