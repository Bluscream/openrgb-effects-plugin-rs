//! Swirl Circles Audio: Swirl Circles whose glow follows the audio level.

use super::audio_common::number_clamped;
use super::common::slider;
use super::swirl_circles::{distance, orbit};
use super::two_hsv::TwoHsv;
use crate::audio::AudioClient;
use crate::color::{BlendFn, Color, Hsv, hsv2rgb, u8_from_f64};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::i18n::tr;
use crate::info::{Base, BaseField, Category, EffectInfo};
use crate::services::Services;
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item, Update};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Rotating circles reacting to audio",
    reversible: true,
    min_speed: 1,
    max_speed: 100,
    user_colors: 2,
    min_slider2: 1,
    max_slider2: 100,
    slider2_name: "Glow",
    has_custom_settings: true,
    ..EffectInfo::new("SwirlCirclesAudio", "Swirl Circles Audio", Category::Audio)
};

/// Swirl Circles Audio.
#[derive(Debug, Default)]
pub struct SwirlCirclesAudio {
    audio: AudioClient,
    progress: f64,
    radius: i32,
    current_level: f32,
    colors: TwoHsv,
}

impl SwirlCirclesAudio {
    /// One circle (`GetColor`'s two halves).
    #[allow(clippy::cast_possible_truncation)] // C++ float stores
    fn circle(&self, hsv: Hsv, distance: f64, size: f64, glow_mult: f32) -> Color {
        let level = self.current_level;
        let percent = if distance < f64::from(self.radius) {
            (1.0 / (0.000_001 + f64::from(level))) as f32
        } else {
            (distance / size).powf(f64::from(glow_mult * level)) as f32
        };
        let v = cpp::min(
            255.0f32,
            cpp::max(0.0f32, f32::from(hsv.value) * (1.0 - percent)),
        );
        hsv2rgb(&Hsv {
            value: u8_from_f64(f64::from(v)),
            ..hsv
        })
    }

    /// `GetColor(x, y, w, h, x1, y1)`.
    #[allow(clippy::cast_possible_truncation)] // float glow_mult = 0.001 * Slider2Val
    fn color(
        &self,
        base: &Base,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        centre: (f32, f32),
    ) -> Color {
        let glow_mult = (0.001 * f64::from(base.slider2)) as f32;
        let size = cpp::d(h + w);
        let (x1, y1) = centre;
        let c1 = self.circle(self.colors.first, distance(x1, y1, x, y), size, glow_mult);
        let (x2, y2) = (cpp::f(w) - x1, cpp::f(h) - y1);
        let c2 = self.circle(self.colors.second, distance(x2, y2, x, y), size, glow_mult);
        BlendFn::Screen.apply(c1, c2)
    }
}

impl Effect for SwirlCirclesAudio {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 50;
        base.slider2 = 50;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        self.audio.process(b.fps, ctx.services);
        // Summed in order from 0, as the C++ loop does.
        self.current_level = self
            .audio
            .data()
            .fft_fltr
            .iter()
            .fold(0.0f32, |acc, v| acc + v);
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

    fn state_changed(&mut self, running: bool, services: &Services) {
        self.audio.state_changed(running, services);
    }

    fn ui_updates(&mut self) -> Vec<Update> {
        self.audio.ui_updates()
    }

    fn save(&self) -> Value {
        json!({ "radius": self.radius, "audio_settings": self.audio.save() })
    }

    fn load(&mut self, s: &Value) {
        if let Some(v) = number_clamped(s, "radius", 0, 99) {
            self.radius = v.into();
        }
        self.audio.load(s);
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let c = INFO.class_name;
        vec![
            AudioClient::button(ids, c),
            slider(
                ids.id("radius"),
                &tr(c, "Radius"),
                self.radius.into(),
                0,
                99,
            ),
        ]
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        if self.audio.on_ui(event, ui) {
            return;
        }
        if event.id == "radius"
            && let Some(v) = event
                .value_int()
                .and_then(|v| i32::try_from(v.clamp(0, 99)).ok())
        {
            self.radius = v;
        }
    }
}
