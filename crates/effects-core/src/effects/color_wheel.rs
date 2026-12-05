//! Color Wheel: a rainbow rotating around a movable centre.

use super::common::{combo, load, slider};
use crate::color::{Color, Hsv, hsv2rgb};
use crate::cpp;
use crate::cpp::pi::PI5;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A rotating rainbow",
    reversible: true,
    min_speed: 10,
    max_speed: 200,
    has_custom_settings: true,
    ..EffectInfo::new("ColorWheel", "Color Wheel", Category::Rainbow)
};

/// Color Wheel.
#[derive(Debug)]
pub struct ColorWheel {
    progress: f64,
    cx: u32,
    cy: u32,
    direction: u32,
}

impl Default for ColorWheel {
    fn default() -> Self {
        Self {
            progress: 0.0,
            cx: 50,
            cy: 50,
            direction: 0,
        }
    }
}

impl Effect for ColorWheel {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 100;
    }

    #[allow(clippy::cast_precision_loss)] // shift percentages
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let shift_across = self.cx as f32 / 100.0;
        let shift_down = self.cy as f32 / 100.0;
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let n = zone.leds();
                let cx = f64::from(cpp::f(n) * shift_across);
                for led in 0..n {
                    zone.set_led(led, self.color(led, 0, cx, 0.0, reverse));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                let cx = f64::from((cpp::f(cols) - 1.0) * shift_across);
                let cy = f64::from((cpp::f(rows) - 1.0) * shift_down);
                for col in 0..cols {
                    for row in 0..rows {
                        zone.set_cell(col, row, self.color(col, row, cx, cy, reverse));
                    }
                }
            }
        }
        self.progress += f64::from(b.speed_f32() / b.fps_f32());
    }

    fn save(&self) -> Value {
        json!({ "cx": self.cx, "cy": self.cy, "direction": self.direction })
    }

    fn load(&mut self, settings: &Value) {
        load(settings, "cx", &mut self.cx);
        load(settings, "cy", &mut self.cy);
        load(settings, "direction", &mut self.direction);
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![
            slider(ids.id("cx"), "Center X", self.cx.into(), 0, 100),
            slider(ids.id("cy"), "Center Y", self.cy.into(), 0, 100),
            combo(
                ids.id("direction"),
                "Direction",
                &["Clockwise", "Counter-clockwise"],
                self.direction as usize,
            ),
        ]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        let Some(v) = event.value_int().and_then(|v| u32::try_from(v).ok()) else {
            return;
        };
        match event.id.as_str() {
            "cx" => self.cx = v,
            "cy" => self.cy = v,
            "direction" => self.direction = v,
            _ => {}
        }
    }
}

impl ColorWheel {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn color(&self, x: usize, y: usize, cx: f64, cy: f64, reverse: bool) -> Color {
        let mult: f32 = if self.direction == 0 { 1.0 } else { -1.0 };
        let (x, y) = (x as f64, y as f64);
        let angle = if reverse {
            (y - cy).atan2(x - cx)
        } else {
            (x - cx).atan2(y - cy)
        };
        let turned = cpp::trunc_i32(180.0 + f64::from(mult) * angle * (180.0 / PI5)) % 360;
        let hue = (self.progress + f64::from(turned)) as f32;
        hsv2rgb(&Hsv::hue(crate::color::hue_from_int(hue as i32)))
    }
}
