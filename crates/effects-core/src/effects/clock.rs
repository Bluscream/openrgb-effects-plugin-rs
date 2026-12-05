//! Clock: hour, minute and second hands as three moving lights.

use super::common::{combo, load};
use crate::color::{BlendFn, Color, apply_brightness};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Category, EffectInfo};
use crate::zone::Zone;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Digital Clock",
    user_colors: 3,
    supports_random: false,
    has_custom_settings: true,
    ..EffectInfo::new("Clock", "Clock", Category::Simple)
};

/// Clock.
#[derive(Debug, Default)]
pub struct Clock {
    /// 0: 12-hour, 1: 24-hour
    mode: i32,
    h: f32,
    m: f32,
    s: f32,
}

/// A hand's colour at `x`: full on the hand, fading over one LED either side.
fn hand(color: Color, x: f32, at: f32) -> Color {
    if (x - at).abs() <= 1.0 {
        let off = if x < at { at - x } else { x - at };
        apply_brightness(color, 1.0 - off)
    } else {
        Color::BLACK
    }
}

impl Clock {
    #[allow(clippy::cast_possible_truncation)] // float steps from double maths
    fn color(&self, colors: [Color; 3], x: f32, w: f32, mode: f32) -> Color {
        let step_h = (w - 1.0) * self.h / mode;
        let step_m = (f64::from((w - 1.0) * self.m) / 60.0) as f32;
        let step_s = (f64::from((w - 1.0) * self.s) / 60.0) as f32;
        let hours = hand(colors[0], x, step_h);
        let minutes = hand(colors[1], x, step_m);
        let seconds = hand(colors[2], x, step_s);
        BlendFn::Lighten.apply(BlendFn::Lighten.apply(hours, minutes), seconds)
    }
}

impl Effect for Clock {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ float stores
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let now = ctx.services.clock.local_time();
        let mode = if self.mode == 0 { 12 } else { 24 };
        self.s = (f64::from(now.second) + f64::from(now.millis) * 0.001) as f32;
        self.m = (f64::from(now.minute) + f64::from(now.second) / 60.0) as f32;
        self.h = (f64::from(now.hour % mode) + f64::from(now.minute) / 60.0) as f32;
        let colors = [b.color(0), b.color(1), b.color(2)];
        let mode = mode as f32;
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let n = zone.leds();
                for i in 0..n {
                    let x = if reverse { n - i - 1 } else { i };
                    zone.set_led(i, self.color(colors, cpp::f(x), cpp::f(n), mode));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    let x = if reverse { cols - col - 1 } else { col };
                    let c = self.color(colors, cpp::f(x), cpp::f(cols), mode);
                    for row in 0..rows {
                        zone.set_cell(col, row, c);
                    }
                }
            }
        }
    }

    fn save(&self) -> Value {
        json!({ "clock_mode": self.mode })
    }

    fn load(&mut self, settings: &Value) {
        load(settings, "clock_mode", &mut self.mode);
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![combo(
            ids.id("clock_mode"),
            "Clock mode",
            &["12-hour", "24-hour"],
            usize::from(self.mode == 1),
        )]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if event.id == "clock_mode"
            && let Some(v) = event.value_int()
        {
            self.mode = i32::from(v == 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::color::Color;
    use crate::info::BaseField;
    use crate::services::{FixedClock, LocalTime, Services};
    use crate::testing::Harness;
    use crate::zone::ZoneShape;
    use std::sync::Arc;

    #[test]
    fn hands_sit_at_the_time() {
        let mut h = Harness::new("Clock", vec![ZoneShape::linear(13)]);
        let clock = FixedClock::default();
        *clock.local.lock().unwrap() = LocalTime {
            hour: 15,
            minute: 30,
            second: 0,
            millis: 0,
        };
        h.services = Services {
            clock: Arc::new(clock),
            ..Services::fixed()
        };
        let (r, g, b) = (
            Color::new(255, 0, 0),
            Color::new(0, 255, 0),
            Color::new(0, 0, 255),
        );
        h.set(BaseField::UserColors, |base| {
            base.user_colors = vec![r, g, b];
        });
        h.frame();
        // 12 LEDs of travel: hours 3.5/12 -> 3.5, minutes 30.0/60 -> 6, seconds 0 -> 0.
        assert_eq!(h.led(0, 0), b);
        assert_eq!(h.led(0, 6), g);
        assert_eq!(h.led(0, 3), Color::new(127, 0, 0));
        assert_eq!(h.led(0, 4), Color::new(127, 0, 0));
        assert_eq!(h.led(0, 10), Color::BLACK);
    }
}
