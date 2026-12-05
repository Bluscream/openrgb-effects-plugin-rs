//! Motion Point: a point swinging back and forth over a background colour.

use super::common::{color_item, color_json, event_color, json_color, paint_columns};
use crate::color::{Color, interpolate, random_rgb};
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A point that moves forth and back on your devices",
    min_speed: 1,
    max_speed: 50,
    user_colors: 1,
    has_custom_settings: true,
    ..EffectInfo::new("MotionPoint", "Motion Point", Category::Simple)
};

/// Motion Point.
#[derive(Debug, Default)]
pub struct MotionPoint {
    progress: f64,
    background: Color,
    current: Color,
}

impl Effect for MotionPoint {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 25;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let t = f64::midpoint(1.0, self.progress.sin());
        for zone in zones.iter_mut() {
            // Not reversible: positions always count from the start.
            paint_columns(zone, false, |x, w| self.color(b, ctx.rng, w, x, t));
        }
        self.progress += 0.1 * f64::from(b.speed_f32()) / f64::from(b.fps_f32());
    }

    fn save(&self) -> Value {
        json!({ "background": color_json(self.background) })
    }

    fn load(&mut self, settings: &Value) {
        if let Some(c) = settings.get("background").and_then(json_color) {
            self.background = c;
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![color_item(
            ids.id("background"),
            "Background",
            self.background,
        )]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if event.id == "background"
            && let Some(c) = event_color(event.value.as_ref())
        {
            self.background = c;
        }
    }
}

impl MotionPoint {
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ float maths
    fn color(&mut self, b: &Base, rng: &mut Rng, w: usize, x: usize, t: f64) -> Color {
        let w = w.max(1);
        let distance = (x as f64 - t * (w as f64 - 1.0)).abs() as f32;
        if distance > 2.0 {
            return self.background;
        }
        if b.random {
            if t <= 0.0005 || t >= 0.9995 {
                self.current = random_rgb(rng);
            }
        } else {
            self.current = b.color(0);
        }
        interpolate(self.current, self.background, distance / 2.0)
    }
}

#[cfg(test)]
mod tests {
    use crate::color::Color;
    use crate::info::BaseField;
    use crate::testing::Harness;
    use crate::zone::ZoneShape;
    use serde_json::json;

    #[test]
    fn point_starts_in_the_middle_over_the_background() {
        let mut h = Harness::new("MotionPoint", vec![ZoneShape::linear(9)]);
        h.set(BaseField::UserColors, |b| {
            b.user_colors = vec![Color::new(255, 255, 255)];
        });
        h.effect.load(&json!({"background": 0x0000_00FF_u32}));
        h.frame();
        // progress 0: t = 0.5, the point sits on LED 4.
        assert_eq!(h.led(0, 4), Color::new(255, 255, 255));
        assert_eq!(h.led(0, 0), Color::new(255, 0, 0));
        assert_eq!(h.led(0, 5), Color::new(255, 127, 127));
        assert_eq!(h.effect.save(), json!({"background": 255}));
    }
}
