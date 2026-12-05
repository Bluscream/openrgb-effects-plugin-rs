//! Custom Marquee: a repeating sequence of user colours moving along.

use super::common::{
    colors_item, colors_json, event_colors, json_colors, paint_columns, picker_colors,
};
use crate::color::Color;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Create your own marquee effect",
    reversible: true,
    min_speed: 1,
    max_speed: 50,
    has_custom_settings: true,
    supports_random: false,
    ..EffectInfo::new("CustomMarquee", "Custom Marquee", Category::Advanced)
};

/// Custom Marquee.
#[derive(Debug)]
pub struct CustomMarquee {
    progress: f64,
    colors: Vec<Color>,
}

impl Default for CustomMarquee {
    fn default() -> Self {
        Self {
            progress: 0.0,
            colors: vec![Color::BLACK],
        }
    }
}

impl Effect for CustomMarquee {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 25;
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // (i + (int) progress)
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let shift = crate::cpp::trunc_i32(self.progress) as usize;
        let colors = &self.colors;
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            paint_columns(zone, reverse, |i, _| {
                colors[i.wrapping_add(shift) % colors.len()]
            });
        }
        self.progress += f64::from(b.speed_f32() / b.fps_f32());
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
