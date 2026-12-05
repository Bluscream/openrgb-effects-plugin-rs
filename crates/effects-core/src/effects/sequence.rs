//! Sequence: shows the colours of a list one after the other, fading between them.

use super::common::{colors_item, colors_json, event_colors, json_colors, picker_colors};
use crate::color::{Color, interpolate};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Alternates colors with a fade effect",
    min_speed: 1,
    max_speed: 20,
    min_slider2: 1,
    max_slider2: 100,
    slider2_name: "Fade time",
    has_custom_settings: true,
    supports_random: false,
    ..EffectInfo::new("Sequence", "Sequence", Category::Advanced)
};

/// Sequence.
#[derive(Debug)]
pub struct Sequence {
    progress: f64,
    colors: Vec<Color>,
}

impl Default for Sequence {
    fn default() -> Self {
        Self {
            progress: 0.0,
            colors: vec![Color::BLACK],
        }
    }
}

impl Effect for Sequence {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 10;
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ int/float maths
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let count = self.colors.len();
        // ((int) ceil(progress)) % colors_count, in unsigned arithmetic
        let current = (cpp::trunc_i32(self.progress.ceil()) as u32 as usize) % count;
        // std::modf(float) on the double progress
        let frac = cpp::fract(self.progress as f32);
        let (color, fade_mult) = if f64::from(frac) >= 0.8 {
            let next = if current < count - 1 { current + 1 } else { 0 };
            let t = ((f64::from(frac) - 0.8) * 5.0) as f32;
            (
                interpolate(self.colors[current], self.colors[next], t),
                1.0 / b.slider2_f32(),
            )
        } else {
            (self.colors[current], 1.0)
        };
        for zone in zones {
            zone.set_all(color);
        }
        self.progress +=
            f64::from(fade_mult) * 0.1 * f64::from(b.speed_f32()) / f64::from(b.fps_f32());
    }

    fn save(&self) -> Value {
        json!({ "colors": colors_json(&self.colors) })
    }

    fn load(&mut self, settings: &Value) {
        if let Some(colors) = settings.get("colors").and_then(json_colors) {
            self.colors = picker_colors(colors);
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![colors_item(ids.id("colors"), "Colors", &self.colors)]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if event.id == "colors" {
            self.colors = event_colors(event.value.as_ref());
        }
    }
}
