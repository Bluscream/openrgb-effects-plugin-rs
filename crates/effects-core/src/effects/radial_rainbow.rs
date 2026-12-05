//! Radial Rainbow: rainbow rings (or squares) moving out of, or into, a movable centre.

use super::common::{combo, load, slider};
use crate::color::{Color, Hsv, hsv2rgb};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Dive into the RGB tunnel",
    reversible: true,
    min_speed: 1,
    max_speed: 200,
    min_slider2: 1,
    max_slider2: 100,
    slider2_name: "Frequency",
    has_custom_settings: true,
    supports_random: false,
    ..EffectInfo::new("RadialRainbow", "Radial Rainbow", Category::Rainbow)
};

/// Radial Rainbow.
#[derive(Debug)]
pub struct RadialRainbow {
    progress: f64,
    cx: u32,
    cy: u32,
    shape: u32,
}

impl Default for RadialRainbow {
    fn default() -> Self {
        Self {
            progress: 0.0,
            cx: 50,
            cy: 50,
            shape: 0,
        }
    }
}

impl Effect for RadialRainbow {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 100;
        base.slider2 = 50;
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
                    zone.set_led(led, self.color(b, led, 0, cx, 0.0, reverse));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                let cx = f64::from((cpp::f(cols) - 1.0) * shift_across);
                let cy = f64::from((cpp::f(rows) - 1.0) * shift_down);
                for col in 0..cols {
                    for row in 0..rows {
                        zone.set_cell(col, row, self.color(b, col, row, cx, cy, reverse));
                    }
                }
            }
        }
        self.progress += f64::from(b.speed_f32() / b.fps_f32());
    }

    fn save(&self) -> Value {
        json!({ "cx": self.cx, "cy": self.cy, "shape": self.shape })
    }

    fn load(&mut self, settings: &Value) {
        load(settings, "cx", &mut self.cx);
        load(settings, "cy", &mut self.cy);
        load(settings, "shape", &mut self.shape);
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![
            combo(
                ids.id("shape"),
                "Shape",
                &["Circles", "Squares"],
                self.shape as usize,
            ),
            slider(ids.id("cx"), "Center X", self.cx.into(), 0, 100),
            slider(ids.id("cy"), "Center Y", self.cy.into(), 0, 100),
        ]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        let Some(v) = event.value_int().and_then(|v| u32::try_from(v).ok()) else {
            return;
        };
        match event.id.as_str() {
            "cx" => self.cx = v,
            "cy" => self.cy = v,
            "shape" => self.shape = v,
            _ => {}
        }
    }
}

impl RadialRainbow {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn color(&self, b: &Base, x: usize, y: usize, cx: f64, cy: f64, reverse: bool) -> Color {
        let width = b.slider2_f32() * 0.5;
        let (x, y) = (x as f64, y as f64);
        let distance = match self.shape {
            0 => ((cx - x).powf(2.0) + (cy - y).powf(2.0)).sqrt(),
            1 => f64::from(cpp::max((cy - y).abs() as f32, (cx - x).abs() as f32)),
            _ => return Color::BLACK,
        };
        let shift = if reverse {
            self.progress
        } else {
            -self.progress
        };
        // double -> unsigned int as MSVC converts it, then hue %= 360.
        let hue = ((distance * f64::from(width) + shift) as i64 as u32) % 360;
        hsv2rgb(&Hsv::hue(hue))
    }
}
