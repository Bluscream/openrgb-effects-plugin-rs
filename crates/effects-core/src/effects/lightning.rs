//! Lightning: random flashes that fade out, per zone or per LED.

use super::common::{combo, get};
use crate::color::{Color, Hsv, hsv2rgb, rgb2hsv};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, BaseField, Category, EffectInfo};
use crate::zone::{Zone, ZoneShape};
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Prepare yourself for thunderstorm",
    min_speed: 1,
    max_speed: 100,
    user_colors: 1,
    min_slider2: 2,
    max_slider2: 60,
    slider2_name: "Decay",
    has_custom_settings: true,
    ..EffectInfo::new("Lightning", "Lightning", Category::Random)
};

/// Lightning.
#[derive(Debug, Default)]
pub struct Lightning {
    user_hsv: Hsv,
    lightnings: Vec<Vec<Hsv>>,
    per_led: bool,
}

impl Lightning {
    fn reset(&mut self, sizes: impl Iterator<Item = usize>) {
        let initial = Hsv {
            value: 0,
            ..self.user_hsv
        };
        self.lightnings = sizes.map(|n| vec![initial; n]).collect();
    }

    /// `TriggerLightning` for LED `n` of zone `z` with `leds` LEDs.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // float to unsigned char
    fn trigger(&mut self, base: &Base, rng: &mut Rng, z: usize, n: usize, leds: usize) -> Color {
        let decrease = 1.0 + base.slider2_f32() / base.fps_f32();
        let modulo = if self.per_led {
            1000_u32.wrapping_mul(u32::try_from(leds).unwrap_or(u32::MAX))
        } else {
            1000
        };
        let user = self.user_hsv;
        let l = &mut self.lightnings[z][n];
        // MSVC's rand() stops at 32767, which caps the flash rate of long zones.
        let value: f32 = if cpp::rand(rng) % modulo.max(1) < base.speed {
            f32::from(if base.random { 255 } else { user.value })
        } else if l.value > 0 {
            f32::from(l.value) / decrease
        } else {
            0.0
        };
        l.value = value as u8;
        if base.random {
            if l.value == 0 {
                l.hue = cpp::rand(rng) % 360;
                l.saturation = (cpp::rand(rng) % 255) as u8;
            }
        } else {
            l.hue = user.hue;
            l.saturation = user.saturation;
        }
        hsv2rgb(l)
    }
}

impl Effect for Lightning {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 20;
        base.slider2 = 10;
        self.user_hsv = rgb2hsv(base.color(0));
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        if self.lightnings.len() != zones.len() {
            self.reset(zones.iter().map(Zone::leds));
        }
        for (z, zone) in zones.iter_mut().enumerate() {
            let leds = zone.leds();
            if self.per_led {
                for i in 0..leds {
                    let c = self.trigger(ctx.base, ctx.rng, z, i, leds);
                    zone.set_led(i, c);
                }
            } else if leds > 0 {
                let c = self.trigger(ctx.base, ctx.rng, z, 0, leds);
                zone.set_all(c);
            }
        }
    }

    fn zones_changed(&mut self, zones: &[&ZoneShape], _rng: &mut Rng) {
        self.reset(zones.iter().map(|z| z.leds));
    }

    fn base_changed(&mut self, field: BaseField, base: &Base, _rng: &mut Rng) {
        if field == BaseField::UserColors {
            self.user_hsv = rgb2hsv(base.color(0));
        }
    }

    fn save(&self) -> Value {
        json!({ "lightning_mode": i32::from(self.per_led) })
    }

    fn load(&mut self, settings: &Value) {
        if let Some(v) = get::<i64>(settings, "lightning_mode")
            && (0..=1).contains(&v)
        {
            self.per_led = v == 1;
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![combo(
            ids.id("lightning_mode"),
            "Mode",
            &["Whole strip", "Per LED"],
            usize::from(self.per_led),
        )]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if event.id == "lightning_mode"
            && let Some(v) = event.value_int()
        {
            self.per_led = v == 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    #[test]
    fn flashes_decay_by_one_plus_decay_over_fps() {
        let mut h = Harness::new("Lightning", vec![ZoneShape::linear(4)]);
        h.set(BaseField::UserColors, |b| {
            b.user_colors = vec![Color::new(0, 0, 255)];
        });
        h.set(BaseField::Slider2, |b| b.slider2 = 30);
        h.zones_changed();
        let mut l = Lightning::default();
        l.base_changed(BaseField::UserColors, &h.base, &mut h.rng);
        l.reset([4].into_iter());
        l.lightnings[0][0].value = 200;
        // Speed 0: no new flash, the old one decays.
        let mut base = h.base.clone();
        base.speed = 0;
        let c = l.trigger(&base, &mut h.rng, 0, 0, 4);
        // 200 / (1 + 30 / 60) = 133.33 -> 133
        assert_eq!(l.lightnings[0][0].value, 133);
        assert_eq!(c, Color::new(0, 0, 133));
        base.speed = 1000;
        let c = l.trigger(&base, &mut h.rng, 0, 0, 4);
        assert_eq!(c, Color::new(0, 0, 255));
    }

    #[test]
    fn modes_light_whole_zone_or_single_leds() {
        let mut h = Harness::new("Lightning", vec![ZoneShape::linear(5)]);
        h.set(BaseField::UserColors, |b| {
            b.user_colors = vec![Color::new(255, 255, 255)];
        });
        h.set(BaseField::Speed, |b| b.speed = 100);
        h.frames(200);
        let first = h.led(0, 0);
        assert!(h.buffers[0].iter().all(|c| *c == first));
        h.effect.load(&json!({"lightning_mode": 1}));
        assert_eq!(h.effect.save(), json!({"lightning_mode": 1}));
    }
}
