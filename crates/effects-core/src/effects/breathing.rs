//! Breathing: fades the zone in and out, cycling through a colour list.

use super::common::{colors_item, colors_json, event_colors, json_colors, picker_colors};
use crate::color::{Color, Hsv, hsv2rgb, random_hsv, rgb2hsv, u8_from_f64};
use crate::cpp::pi::PI5;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Fading in and out user selected colors across an entire zone",
    min_speed: 10,
    max_speed: 200,
    has_custom_settings: true,
    supports_random: true,
    ..EffectInfo::new("Breathing", "Breathing", Category::Simple)
};

/// Breathing.
#[derive(Debug)]
pub struct Breathing {
    // Starts at π so the first frame picks the first colour.
    progress: f32,
    current: Hsv,
    index: usize,
    colors: Vec<Color>,
}

impl Default for Breathing {
    fn default() -> Self {
        Self {
            #[allow(clippy::cast_possible_truncation)] // float Progress = 3.14159
            progress: PI5 as f32,
            current: Hsv::default(),
            index: 0,
            colors: vec![Color::BLACK],
        }
    }
}

impl Effect for Breathing {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 100;
    }

    #[allow(clippy::cast_possible_truncation)] // float += double, as in the C++
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let step = (f64::from(b.speed) / 100.0) / f64::from(b.fps_f32());
        self.progress = (f64::from(self.progress) + step) as f32;
        // The C++ compares and subtracts the double 3.14159.
        if f64::from(self.progress) >= PI5 {
            self.progress = (f64::from(self.progress) - PI5) as f32;
            if b.random {
                self.current = random_hsv(ctx.rng);
            } else {
                self.current = rgb2hsv(self.colors.get(self.index).copied().unwrap_or_default());
                self.index = if self.index + 1 < self.colors.len() {
                    self.index + 1
                } else {
                    0
                };
            }
        }
        // pow(), not powi(): the C runtime's pow rounds like the C++.
        self.current.value = u8_from_f64(f64::from(self.progress).sin().powf(3.0) * 255.0);
        let color = hsv2rgb(&self.current);
        for zone in zones {
            zone.set_all(color);
        }
    }

    fn save(&self) -> Value {
        json!({ "colors": colors_json(&self.colors) })
    }

    fn load(&mut self, settings: &Value) {
        if let Some(colors) = settings.get("colors").and_then(json_colors) {
            self.set_colors(colors);
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![colors_item(ids.id("colors"), "Colors", &self.colors)]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if event.id == "colors" {
            self.set_colors(event_colors(event.value.as_ref()));
        }
    }
}

impl Breathing {
    fn set_colors(&mut self, colors: Vec<Color>) {
        self.colors = picker_colors(colors);
        // Fewer colours: restart the loop (on_colorsPicker_ColorsChanged).
        if self.index >= self.colors.len() {
            self.index = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;
    use crate::zone::ZoneShape;

    #[test]
    fn breathes_through_the_colour_list() {
        let mut h = Harness::new("Breathing", vec![ZoneShape::linear(3)]);
        h.effect
            .load(&json!({"colors": [0x0000_00FF_u32, 0x00FF_0000]}));
        // First frame: progress wraps to ~0, colour 0 (red) at value ~0.
        h.frame();
        assert_eq!(h.led(0, 0), Color::BLACK);
        // Half a period later the zone is at full red.
        for _ in 0..94 {
            h.frame();
        }
        let c = h.led(0, 1);
        assert!(c.r > 250 && c.g == 0 && c.b == 0, "{c:?}");
        // After a full period (frame 189) the second colour (blue) takes over.
        for _ in 0..135 {
            h.frame();
        }
        assert!(h.led(0, 2).b > 0 && h.led(0, 2).r == 0);
    }

    #[test]
    fn settings_round_trip_in_cpp_format() {
        let mut e = Breathing::default();
        e.load(&json!({"colors": [255, 65280]}));
        assert_eq!(e.save(), json!({"colors": [255, 65280]}));
        e.load(&json!({"colors": []}));
        assert_eq!(
            e.save(),
            json!({"colors": [0]}),
            "ColorsPicker keeps one colour"
        );
    }
}
