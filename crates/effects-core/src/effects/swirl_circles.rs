//! Swirl Circles: two glowing circles orbiting the centre.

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
    description: "Rotating circles around the center of your devices",
    reversible: true,
    min_speed: 1,
    max_speed: 100,
    user_colors: 2,
    min_slider2: 1,
    max_slider2: 100,
    slider2_name: "Glow",
    ..EffectInfo::new("SwirlCircles", "Swirl Circles", Category::Advanced)
};

/// Swirl Circles.
#[derive(Debug, Default)]
pub struct SwirlCircles {
    progress: f64,
    radius: i32,
    colors: TwoHsv,
}

/// The two circle centres: `x1, y1` orbit, the second is mirrored (`w - x1, h - y1`).
#[allow(clippy::cast_possible_truncation)] // float x1/y1 from double maths
pub(crate) fn orbit(width: usize, height: usize, angle: f64) -> (f32, f32) {
    let hx = (0.5 * cpp::d(width)) as f32;
    let hy = (0.5 * cpp::d(height)) as f32;
    let y1 = (f64::from(hy) + f64::from(hy) * angle.sin()) as f32;
    let x1 = (f64::from(hx) + f64::from(hx) * angle.cos()) as f32;
    (x1, y1)
}

/// One circle's colour at a distance: full inside `radius`, fading with `glow` outside.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ float / uchar stores
pub(crate) fn circle(hsv: Hsv, distance: f64, radius: f64, size: f64, glow: f32) -> Color {
    let percent = if distance < radius {
        0.0
    } else {
        (distance / size).powf(f64::from(glow)) as f32
    };
    let mut tmp = hsv;
    tmp.value = (f32::from(hsv.value) * (1.0 - percent)) as u8;
    hsv2rgb(&tmp)
}

pub(crate) fn distance(x1: f32, y1: f32, x: usize, y: usize) -> f64 {
    let dx = f64::from(x1 - cpp::f(x));
    let dy = f64::from(y1 - cpp::f(y));
    (dx.powf(2.0) + dy.powf(2.0)).sqrt()
}

impl SwirlCircles {
    #[allow(clippy::cast_possible_truncation)] // float glow = 0.01 * Slider2Val
    fn color(
        &self,
        base: &Base,
        x: usize,
        y: usize,
        width: usize,
        height: usize,
        centre: (f32, f32),
    ) -> Color {
        let glow = (0.01 * f64::from(base.slider2)) as f32;
        let size = cpp::d(height + width);
        let radius = f64::from(self.radius);
        let (x1, y1) = centre;
        let c1 = circle(
            self.colors.first,
            distance(x1, y1, x, y),
            radius,
            size,
            glow,
        );
        let (x2, y2) = (cpp::f(width) - x1, cpp::f(height) - y1);
        let c2 = circle(
            self.colors.second,
            distance(x2, y2, x, y),
            radius,
            size,
            glow,
        );
        BlendFn::Screen.apply(c1, c2)
    }
}

impl Effect for SwirlCircles {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 50;
        base.slider2 = 50;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        for zone in zones.iter_mut() {
            let angle = if zone.reverse {
                -self.progress
            } else {
                self.progress
            };
            if zone.shape.is_linear() {
                let width = zone.leds();
                let centre = orbit(width, 1, angle);
                for i in 0..width {
                    zone.set_led(i, self.color(b, i, 0, width, 1, centre));
                }
            } else if zone.shape.is_matrix() {
                let (width, height) = (zone.shape.width, zone.shape.height);
                let centre = orbit(width, height, angle);
                for y in 0..height {
                    for x in 0..width {
                        zone.set_cell(x, y, self.color(b, x, y, width, height, centre));
                    }
                }
            }
        }
        self.progress += 0.1 * f64::from(b.speed_f32()) / f64::from(b.fps_f32());
        self.colors.advance(b);
    }

    fn base_changed(&mut self, field: BaseField, base: &Base, _rng: &mut Rng) {
        self.colors.base_changed(field, base);
    }

    fn save(&self) -> Value {
        json!({ "radius": self.radius })
    }

    fn load(&mut self, settings: &Value) {
        load(settings, "radius", &mut self.radius);
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![slider(
            ids.id("radius"),
            "Radius",
            self.radius.into(),
            0,
            99,
        )]
    }

    #[allow(clippy::cast_possible_truncation)] // slider range 0..=99
    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if event.id == "radius"
            && let Some(v) = event.value_int()
        {
            self.radius = v.clamp(0, 99) as i32;
        }
    }
}
