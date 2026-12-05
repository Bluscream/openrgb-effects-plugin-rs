//! Spectrum Cycling: every zone shows the same colour, walking the hue circle.

use super::common::{load, slider};
use crate::color::{Hsv, hsv2rgb, hue_from_int};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Goes through every solid color of the rainbow",
    min_speed: 1,
    max_speed: 100,
    has_custom_settings: true,
    supports_random: false,
    ..EffectInfo::new("SpectrumCycling", "Spectrum Cycling", Category::Rainbow)
};

/// Spectrum Cycling.
#[derive(Debug)]
pub struct SpectrumCycling {
    progress: f64,
    saturation: i32,
}

impl Default for SpectrumCycling {
    fn default() -> Self {
        Self {
            progress: 0.0,
            saturation: 255,
        }
    }
}

impl Effect for SpectrumCycling {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 50;
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // unsigned char saturation
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let hsv = Hsv {
            hue: hue_from_int(cpp::trunc_i32(self.progress) % 360),
            saturation: self.saturation as u8,
            value: 255,
        };
        let color = hsv2rgb(&hsv);
        for zone in zones {
            zone.set_all(color);
        }
        self.progress += f64::from(b.speed_f32() / b.fps_f32());
    }

    fn save(&self) -> Value {
        json!({ "saturation": self.saturation })
    }

    fn load(&mut self, settings: &Value) {
        load(settings, "saturation", &mut self.saturation);
        self.saturation = self.saturation.clamp(0, 255);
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

    #[allow(clippy::cast_possible_truncation)] // slider range 0..=255
    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if event.id == "saturation"
            && let Some(v) = event.value_int()
        {
            self.saturation = v.clamp(0, 255) as i32;
        }
    }
}
