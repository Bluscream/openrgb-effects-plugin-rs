//! Crossing Beams: a horizontal and a vertical beam sweeping independently.

use super::common::{load, slider};
use super::two_hsv::TwoHsv;
use crate::color::{BlendFn, Color, Hsv, hsv2rgb};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, BaseField, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Two beams that move horizontally and vertically",
    min_speed: 1,
    max_speed: 10,
    user_colors: 2,
    has_custom_settings: true,
    ..EffectInfo::new("CrossingBeams", "Crossing Beams", Category::Beams)
};

/// Crossing Beams.
#[derive(Debug)]
pub struct CrossingBeams {
    progress: f64,
    sine_x: f64,
    sine_y: f64,
    v_speed: i32,
    h_speed: i32,
    glow: i32,
    thickness: i32,
    colors: TwoHsv,
}

impl Default for CrossingBeams {
    fn default() -> Self {
        Self {
            progress: 0.0,
            sine_x: 0.0,
            sine_y: 0.0,
            v_speed: 1,
            h_speed: 1,
            glow: 1,
            thickness: 0,
            colors: TwoHsv::default(),
        }
    }
}

/// One beam's colour at `distance` from it along an axis of `length`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn beam(hsv: Hsv, distance: f32, length: f32, thickness: i32, glow: i32) -> Color {
    let exponent = if distance > thickness as f32 {
        0.01 * f64::from(glow)
    } else {
        1.0
    };
    let percent = cpp::min(1.0_f32, f64::from(distance / length).powf(exponent) as f32);
    let mut tmp = hsv;
    tmp.value = (f32::from(hsv.value) * (1.0 - percent)) as u8;
    hsv2rgb(&tmp)
}

impl CrossingBeams {
    #[allow(clippy::cast_possible_truncation)] // float progress from double maths
    fn color(&self, x: usize, y: usize, w: usize, h: usize) -> Color {
        let x_progress = (f64::midpoint(1.0, self.sine_x) * cpp::d(w)) as f32;
        let y_progress = (f64::midpoint(1.0, self.sine_y) * cpp::d(h)) as f32;
        let dx = (x_progress - cpp::f(x)).abs();
        let dy = (y_progress - cpp::f(y)).abs();
        let c1 = beam(self.colors.first, dx, cpp::f(w), self.thickness, self.glow);
        let c2 = beam(self.colors.second, dy, cpp::f(h), self.thickness, self.glow);
        BlendFn::Screen.apply(c1, c2)
    }
}

impl Effect for CrossingBeams {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 5;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        self.sine_x = (0.01 * f64::from(self.h_speed) * self.progress).sin();
        self.sine_y = (0.01 * f64::from(self.v_speed) * self.progress).sin();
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
        self.progress += f64::from(b.speed_f32() / b.fps_f32());
        self.colors.advance(b);
    }

    fn base_changed(&mut self, field: BaseField, base: &Base, _rng: &mut Rng) {
        self.colors.base_changed(field, base);
    }

    fn save(&self) -> Value {
        json!({
            "v_speed": self.v_speed,
            "h_speed": self.h_speed,
            "glow": self.glow,
            "thickness": self.thickness,
        })
    }

    fn load(&mut self, settings: &Value) {
        load(settings, "v_speed", &mut self.v_speed);
        load(settings, "h_speed", &mut self.h_speed);
        load(settings, "glow", &mut self.glow);
        load(settings, "thickness", &mut self.thickness);
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![
            slider(
                ids.id("h_speed"),
                "Horizontal speed",
                self.h_speed.into(),
                1,
                100,
            ),
            slider(
                ids.id("v_speed"),
                "Vertical speed",
                self.v_speed.into(),
                1,
                100,
            ),
            slider(ids.id("glow"), "Glow", self.glow.into(), 1, 100),
            slider(
                ids.id("thickness"),
                "Thickness",
                self.thickness.into(),
                0,
                99,
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation)] // slider values
    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        let Some(v) = event.value_int() else { return };
        let v = v.clamp(0, 100) as i32;
        match event.id.as_str() {
            "h_speed" => self.h_speed = v,
            "v_speed" => self.v_speed = v,
            "glow" => self.glow = v,
            "thickness" => self.thickness = v,
            _ => {}
        }
    }
}
