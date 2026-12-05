//! Audio Party: three spectrum zones drive motion, colour and triggered flash effects.

use super::audio_common::number_clamped;
use super::common::slider;
use crate::audio::AudioClient;
use crate::color::{BlendFn, Color, Hsv, enlight, hsv2rgb, interpolate, random_rgb};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::i18n::tr;
use crate::info::{Base, Category, EffectInfo};
use crate::services::Services;
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Canvas, Event, Float, Image, Item, Range, Update};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Movement, color change, effects according to audio zones.<br/>Blue zone: motion<br/>Green zone: colors<br/>Red zone: effects",
    supports_random: false,
    min_speed: 1,
    max_speed: 100,
    min_slider2: 1,
    max_slider2: 50,
    slider2_name: "Color change speed",
    has_custom_settings: true,
    ..EffectInfo::new("AudioParty", "Audio Party", Category::Audio)
};

/// Audio Party.
#[derive(Debug)]
pub struct AudioParty {
    audio: AudioClient,
    x_shift: f64,
    color_shift: f64,
    divisions: f32,
    effect_threshold: f32,
    motion_zone_stop: u32,
    color_zone_stop: u32,
    effect_progress: f64,
    effect_idx: u32,
    graph: Option<Image>,
}

impl Default for AudioParty {
    fn default() -> Self {
        Self {
            audio: AudioClient::new(),
            x_shift: 0.0,
            color_shift: 0.0,
            divisions: 2.0,
            effect_threshold: 0.2,
            motion_zone_stop: 64,
            color_zone_stop: 192,
            effect_progress: 1.0,
            effect_idx: 0,
            graph: None,
        }
    }
}

impl AudioParty {
    /// The 256 x 64 spectrum graph. The C++ hands `RGBColor` values to a `QImage` as `QRgb`,
    /// so its red and blue appear swapped: motion shows blue, effects red.
    #[allow(clippy::cast_precision_loss)] // y < 64
    fn graph(&self) -> Image {
        let fltr = &self.audio.data().fft_fltr;
        let threshold = (self.effect_threshold * 100.0).round();
        let mut pixels = vec![Color::BLACK; 256 * 64];
        for (i, value) in fltr.iter().enumerate() {
            let value = value * 100.0;
            let i32_i = u32::try_from(i).unwrap_or(u32::MAX);
            let color = if i32_i < self.motion_zone_stop {
                Color::new(0, 0, 255)
            } else if i32_i < self.color_zone_stop {
                Color::new(0, 255, 0)
            } else {
                Color::new(255, 0, 0)
            };
            for y in 0..64usize {
                let yf = y as f32;
                #[allow(clippy::float_cmp)] // round() result against an integer, as the C++
                let px = if yf == threshold {
                    Color::new(255, 255, 255)
                } else if value > yf || y == 0 {
                    color
                } else {
                    Color::BLACK
                };
                pixels[(63 - y) * 256 + i] = px;
            }
        }
        Image::from_colors(256, 64, &pixels)
    }

    /// `GetColor(x, y, w, h)`.
    #[allow(clippy::cast_possible_truncation)] // C++ conversions
    #[allow(clippy::many_single_char_names)] // GetColor's names, for line-by-line comparison
    fn color(&self, rng: &mut Rng, x: f32, y: f32, w: f32, h: f32) -> Color {
        let pi = cpp::pi::PI11 as f32;
        let pos_x = x / w;
        let s = f64::midpoint(
            1.0,
            (f64::from(pos_x * self.divisions * pi) + self.x_shift).sin(),
        ) as f32;
        let hue = 180.0 + (f64::from(y / h) + self.color_shift).sin() * 180.0;
        #[allow(clippy::cast_sign_loss)] // double -> unsigned int as MSVC converts it
        let hsv = Hsv {
            hue: hue as i64 as u32,
            saturation: 255,
            value: 255,
        };
        let white = Color::new(255, 255, 255);
        let p = self.effect_progress;
        let (x, y, w, h) = (f64::from(x), f64::from(y), f64::from(w), f64::from(h));
        let mut effect = Color::BLACK;
        if p < 1.0 {
            effect = match self.effect_idx {
                0 if (x - p * w).abs() <= 1.0 => white,
                1 if (x - (w - p * w)).abs() <= 1.0 => white,
                2 if (y - p * h).abs() <= 1.0 => white,
                3 if (y - (h - p * h)).abs() <= 1.0 => white,
                4 => random_rgb(rng),
                5 => enlight(white, f64::from(cpp::rand_unit(rng))),
                6 => enlight(white, f64::from((1.0 - p) as f32)),
                _ => Color::BLACK,
            };
        }
        let c = BlendFn::Screen.apply(hsv2rgb(&hsv), effect);
        interpolate(c, Color::BLACK, s)
    }

    /// The first bin of `range` (stepping by `avg`) that is louder than the next step.
    fn falling_bin(&self, range: std::ops::Range<u32>, avg: u32) -> Option<(u32, usize)> {
        let data = self.audio.data();
        range
            .step_by(avg as usize)
            .enumerate()
            .map(|(c, i)| (i, c))
            .find(|(i, _)| data.fft_fltr[*i as usize] > data.fltr_at((i + avg) as usize))
    }
}

impl Effect for AudioParty {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, rng: &mut Rng) {
        base.speed = 50;
        base.slider2 = 25;
        // The constructor draws a random colour it never uses.
        let _ = random_rgb(rng);
    }

    #[allow(clippy::cast_precision_loss)] // LED counts and slider values
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        self.audio.process(b.fps, ctx.services);
        self.graph = Some(self.graph());
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let width = zone.leds();
                for i in 0..width {
                    let c = self.color(ctx.rng, i as f32, 0.0, width as f32, 1.0);
                    zone.set_led(i, c);
                }
            } else if zone.shape.is_matrix() {
                let (width, height) = (zone.shape.width, zone.shape.height);
                for w in 0..width {
                    for h in 0..height {
                        let c =
                            self.color(ctx.rng, w as f32, h as f32, width as f32, height as f32);
                        zone.set_cell(w, h, c);
                    }
                }
            }
        }
        let fps = b.fps_f32();
        let delta = b.speed as f32 / fps;
        let color_delta = b.slider2 as f32 / fps;
        let avg = self.audio.settings.avg_size.max(1);
        let sign = |c: usize| if c.is_multiple_of(2) { 1.0f32 } else { -1.0 };
        if let Some((i, c)) = self.falling_bin(0..self.motion_zone_stop, avg) {
            let v = self.audio.data().fft[i as usize] * delta * sign(c);
            self.x_shift += f64::from(v);
        }
        if let Some((i, c)) = self.falling_bin(self.motion_zone_stop..self.color_zone_stop, avg) {
            let v = self.audio.data().fft_fltr[i as usize] * color_delta * sign(c);
            self.color_shift += f64::from(v);
        }
        if self.effect_progress >= 1.0 {
            let data = self.audio.data();
            let threshold = self.effect_threshold;
            let triggered = (self.color_zone_stop..256).step_by(avg as usize).any(|i| {
                let v = data.fft_fltr[i as usize];
                v > threshold && v > data.fltr_at((i + avg) as usize)
            });
            if triggered {
                self.effect_idx = cpp::rand_mod(ctx.rng, 7);
                self.effect_progress = 0.0;
            }
        }
        if self.effect_progress < 1.0 {
            self.effect_progress += 0.1 * f64::from(delta);
        }
    }

    fn state_changed(&mut self, running: bool, services: &Services) {
        self.audio.state_changed(running, services);
    }

    fn ui_updates(&mut self) -> Vec<Update> {
        self.audio.ui_updates()
    }

    fn canvas(&mut self) -> Option<(&'static str, Image)> {
        self.graph.take().map(|g| ("preview", g))
    }

    fn save(&self) -> Value {
        json!({
            "divisions": self.divisions,
            "effect_threshold": self.effect_threshold,
            "motion_zone_stop": self.motion_zone_stop,
            "color_zone_stop": self.color_zone_stop,
            "audio_settings": self.audio.save(),
        })
    }

    #[allow(clippy::cast_possible_truncation)] // spin box value
    fn load(&mut self, s: &Value) {
        if let Some(v) = number_clamped(s, "divisions", 2, 16) {
            self.divisions = f32::from(v);
        }
        if let Some(v) = s.get("effect_threshold").and_then(Value::as_f64) {
            // QDoubleSpinBox: two decimals, 0 to 99.99.
            self.effect_threshold = ((v * 100.0).round() / 100.0).clamp(0.0, 99.99) as f32;
        }
        let zone = |key: &str| number_clamped(s, key, 0, 256).and_then(|v| u32::try_from(v).ok());
        if let Some(v) = zone("motion_zone_stop") {
            // ctkRangeSlider::setMinimumValue pushes the upper handle along.
            self.motion_zone_stop = v;
            self.color_zone_stop = self.color_zone_stop.max(v);
        }
        if let Some(v) = zone("color_zone_stop") {
            self.color_zone_stop = v;
            self.motion_zone_stop = self.motion_zone_stop.min(v);
        }
        self.audio.load(s);
    }

    #[allow(clippy::cast_possible_truncation)] // slider position
    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let c = INFO.class_name;
        vec![
            Item::Canvas(Canvas {
                id: ids.id("preview"),
                width: 0,
                height: 128,
                stretch: false,
                scale: true,
                interactive: false,
                tooltip: String::new(),
                fill: true,
            }),
            AudioClient::button(ids, c),
            slider(
                ids.id("divisions"),
                &tr(c, "Divisions"),
                self.divisions as i64,
                2,
                16,
            ),
            Item::Range(Range {
                id: ids.id("zones"),
                label: tr(c, "Zones"),
                min: 0,
                max: 256,
                low: self.motion_zone_stop.into(),
                high: self.color_zone_stop.into(),
                tooltip: String::new(),
            }),
            Item::Float(Float {
                id: ids.id("effect_threshold"),
                label: tr(c, "Effect threshold"),
                value: f64::from(self.effect_threshold),
                ..Float::default()
            }),
        ]
    }

    #[allow(clippy::cast_possible_truncation)] // spin box value
    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        if self.audio.on_ui(event, ui) {
            return;
        }
        match event.id.as_str() {
            "divisions" => {
                if let Some(v) = event
                    .value_int()
                    .and_then(|v| i16::try_from(v.clamp(2, 16)).ok())
                {
                    self.divisions = f32::from(v);
                }
            }
            "effect_threshold" => {
                if let Some(v) = event.value_f64() {
                    self.effect_threshold = v as f32;
                }
            }
            "zones" => {
                let pair = event.value.as_ref().and_then(Value::as_array);
                if let Some([low, high]) = pair.map(Vec::as_slice)
                    && let (Some(low), Some(high)) = (low.as_u64(), high.as_u64())
                {
                    self.motion_zone_stop = u32::try_from(low.min(256)).unwrap_or(0);
                    self.color_zone_stop = u32::try_from(high.min(256)).unwrap_or(256);
                }
            }
            _ => {}
        }
    }
}
