//! Sunrise: a glowing disc growing from the centre, sampled from a four-stop gradient.

use super::common::{check, event_slider, get, get_clamped, slider};
use crate::color::Color;
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::qt_gradient::linear_row;
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Sunrise / Sunset effect",
    supports_random: false,
    min_speed: 1,
    max_speed: 20,
    user_colors: 4,
    has_custom_settings: true,
    ..EffectInfo::new("Sunrise", "Sunrise", Category::Advanced)
};

/// Sliders: id, label, minimum, maximum.
const SLIDERS: [(&str, &str, i64, i64); 4] = [
    ("max_intensity", "Intensity", 1, 99),
    ("intensity_speed", "Intensity speed", 1, 100),
    ("radius", "Radius", 1, 100),
    ("grow_speed", "Grow speed", 1, 50),
];

/// Sunrise.
#[derive(Debug)]
pub struct Sunrise {
    time: f64,
    progress: f64,
    y_shift: f64,
    image: Vec<Color>,
    max_intensity: i32,
    intensity_speed: i32,
    motion: bool,
    radius: i32,
    grow_speed: i32,
    run_once: bool,
}

impl Default for Sunrise {
    fn default() -> Self {
        Self {
            time: 0.0,
            progress: 0.0,
            y_shift: -1.0,
            image: vec![Color::BLACK; 100],
            max_intensity: 80,
            intensity_speed: 10,
            motion: false,
            radius: 50,
            grow_speed: 10,
            run_once: false,
        }
    }
}

impl Sunrise {
    #[allow(clippy::cast_possible_truncation)] // C++ float stores
    fn paint(&mut self, base: &Base) {
        let first = cpp::min(
            (0.01 * f64::from(self.max_intensity)) as f32,
            self.progress.powf(0.1 * f64::from(self.intensity_speed)) as f32,
        );
        let second = (f64::from(first) + f64::from(1.0 - first) * 0.5) as f32;
        let stops = [
            (0.0, base.color(0)),
            (f64::from(first), base.color(1)),
            (f64::from(second), base.color(2)),
            (1.0, base.color(3)),
        ];
        self.image = linear_row(&stops, 100);
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ conversions
    fn color(&self, x: f32, y: f32, w: f32, h: f32) -> Color {
        let real_radius = (0.01
            * f64::from(self.radius)
            * f64::from(w)
            * self.progress.powf(0.1 * f64::from(self.grow_speed)))
            as f32;
        let hx = (0.5 * f64::from(w - 1.0)) as f32;
        let hy = (0.5 * f64::from(h - 1.0)) as f32;
        let shift = if self.motion {
            f64::from(hy) * self.y_shift
        } else {
            0.0
        };
        let dy = f64::from(y) + shift - f64::from(hy);
        let distance = (f64::from(x - hx).powf(2.0) + dy.powf(2.0)).sqrt();
        let ratio = (distance / f64::from(real_radius)) as f32;
        let percent = f64::from(cpp::max(0.0, cpp::min(1.0, ratio)));
        let px = (99.0 * percent) as i32;
        self.image[px.clamp(0, 99) as usize]
    }

    fn slider_value(&self, id: &str) -> i32 {
        match id {
            "max_intensity" => self.max_intensity,
            "intensity_speed" => self.intensity_speed,
            "radius" => self.radius,
            _ => self.grow_speed,
        }
    }

    fn set_slider(&mut self, id: &str, v: i32) {
        match id {
            "max_intensity" => self.max_intensity = v,
            "intensity_speed" => self.intensity_speed = v,
            "radius" => self.radius = v,
            "grow_speed" => self.grow_speed = v,
            _ => {}
        }
    }
}

impl Effect for Sunrise {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.user_colors = vec![
            Color::new(255, 255, 255),
            Color::new(255, 255, 0),
            Color::new(255, 0, 0),
            Color::BLACK,
        ];
        base.speed = 10;
    }

    #[allow(clippy::cast_possible_truncation)] // progress = std::min<float>(1, time)
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        self.paint(b);
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let n = zone.leds();
                for i in 0..n {
                    zone.set_led(i, self.color(cpp::f(i), 0.0, cpp::f(n), 1.0));
                }
            } else if zone.shape.is_matrix() {
                let (width, height) = (zone.shape.width, zone.shape.height);
                for y in 0..height {
                    for x in 0..width {
                        let c = self.color(cpp::f(x), cpp::f(y), cpp::f(width), cpp::f(height));
                        zone.set_cell(x, y, c);
                    }
                }
            }
        }
        self.time += 0.1 * f64::from(b.speed_f32()) / f64::from(b.fps_f32());
        if self.run_once {
            self.progress = f64::from(cpp::min(1.0, self.time as f32));
            self.y_shift = 0.0;
        } else {
            // 0.5 * (1 + sin(time)); halving is exact, so midpoint gives the same value.
            self.progress = f64::midpoint(1.0, self.time.sin());
            self.y_shift = -1.0 + 2.0 * self.progress;
        }
    }

    fn save(&self) -> Value {
        json!({
            "max_intensity": self.max_intensity,
            "intensity_speed": self.intensity_speed,
            "motion": self.motion,
            "radius": self.radius,
            "grow_speed": self.grow_speed,
            "run_once": self.run_once,
        })
    }

    fn load(&mut self, settings: &Value) {
        for (id, _, min, max) in SLIDERS {
            if let Some(v) = get_clamped(settings, id, min, max) {
                self.set_slider(id, v);
            }
        }
        if let Some(v) = get::<bool>(settings, "motion") {
            self.motion = v;
        }
        if let Some(v) = get::<bool>(settings, "run_once") {
            self.run_once = v;
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let mut items: Vec<Item> = SLIDERS
            .iter()
            .map(|&(id, label, min, max)| {
                slider(ids.id(id), label, self.slider_value(id).into(), min, max)
            })
            .collect();
        items.push(check(ids.id("run_once"), "Run only once", self.run_once));
        items.push(check(ids.id("motion"), "Motion", self.motion));
        items
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        match event.id.as_str() {
            "motion" => self.motion = event.value_bool().unwrap_or(self.motion),
            "run_once" => self.run_once = event.value_bool().unwrap_or(self.run_once),
            id => {
                if let Some(&(_, _, min, max)) = SLIDERS.iter().find(|s| s.0 == id)
                    && let Some(v) = event_slider(event, min, max)
                {
                    self.set_slider(id, v);
                }
            }
        }
    }
}
