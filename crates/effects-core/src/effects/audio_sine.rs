//! Audio Sine: a sum of sines weighted by the spectrum, drawn as a glowing wave.

use super::audio_common::number_clamped;
use super::common::{color_item, color_json, event_color, json_color, slider};
use crate::audio::AudioClient;
use crate::color::{Color, Hsv, enlight, hsv2rgb, hue_from_int, interpolate, u8_from_f64};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::i18n::tr;
use crate::info::{Base, Category, EffectInfo};
use crate::services::Services;
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Combo, Event, Item, Update};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Sinusoidal audio rendering",
    reversible: true,
    supports_random: false,
    min_speed: 1,
    max_speed: 100,
    has_custom_settings: true,
    ..EffectInfo::new("AudioSine", "Audio Sine", Category::Audio)
};

/// Audio Sine.
#[derive(Debug)]
pub struct AudioSine {
    audio: AudioClient,
    x_time: f64,
    oscillation_time: f64,
    color_time: f64,
    height_mult: f64,
    repeat: i32,
    glow: i32,
    thickness: i32,
    oscillation: i32,
    color_change_speed: i32,
    color_mode: i32,
    background: Color,
    wave_color: Color,
}

impl Default for AudioSine {
    fn default() -> Self {
        Self {
            audio: AudioClient::new(),
            x_time: 0.0,
            oscillation_time: 0.0,
            color_time: 0.0,
            height_mult: 0.0,
            repeat: 1,
            // The constructor sets the sliders to 10, 50 and 50.
            glow: 50,
            thickness: 10,
            oscillation: 0,
            color_change_speed: 50,
            color_mode: 0,
            background: Color::BLACK,
            wave_color: Color::new(0, 255, 0),
        }
    }
}

/// C++ `unsigned int x = double`: truncation through 64 bits, low 32 bits kept.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn to_unsigned(v: f64) -> u32 {
    v as i64 as u32
}

impl AudioSine {
    /// `GetSineValue(x, width, reverse)`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ conversions
    fn sine_value(&self, x: usize, width: usize, reverse: bool, speed: u32) -> f32 {
        let pi = cpp::pi::PI11;
        let mut x = u32::try_from(x).unwrap_or(u32::MAX).wrapping_add(1);
        let width = u32::try_from(width).unwrap_or(u32::MAX).wrapping_add(1);
        if speed > 0 {
            x = if reverse {
                to_unsigned(f64::from(x) - self.x_time)
            } else {
                to_unsigned(f64::from(x) + self.x_time)
            };
        }
        let x_percent = x as f32 / width as f32;
        let avg = self.audio.settings.avg_size.max(1);
        let fltr = &self.audio.data().fft_fltr;
        let mut value = 0.0f32;
        for i in (0..256u32).step_by(avg as usize) {
            let arg = f64::from(x_percent)
                * 0.25
                * f64::from(self.repeat)
                * f64::from(i as f32 / avg as f32)
                * pi;
            value = (f64::from(value) + self.height_mult * f64::from(fltr[i as usize]) * arg.sin())
                as f32;
        }
        value
    }

    /// `GetColor(sine, y, height)`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ conversions
    fn color(&self, sine: f32, y: usize, height: usize) -> Color {
        let half_height = (height as f64 * 0.5) as f32;
        let peak = half_height + sine * half_height;
        let real_distance = (peak - y as f32).abs();
        let mut distance =
            if f64::from(real_distance) > 0.01 * f64::from(self.thickness) * height as f64 {
                f64::from(real_distance / height as f32).powf(0.01 * f64::from(self.glow)) as f32
            } else {
                0.0
            };
        distance = cpp::min(cpp::max(distance, 0.0), 1.0);
        let color = if self.color_mode == 0 {
            hsv2rgb(&Hsv {
                hue: hue_from_int(cpp::trunc_i32(self.color_time) % 360),
                saturation: 255,
                value: u8_from_f64(f64::from(255.0 - 255.0 * distance)),
            })
        } else {
            enlight(self.wave_color, f64::from(1.0 - distance))
        };
        interpolate(color, self.background, distance)
    }

    fn combo(&self, ids: &Ids) -> Item {
        let c = INFO.class_name;
        Item::Combo(Combo {
            id: ids.id("color_mode"),
            label: tr(c, "Color mode"),
            options: vec![tr(c, "Spectrum cycle"), tr(c, "Static")],
            value: self.color_mode.into(),
            tooltip: String::new(),
        })
    }
}

impl Effect for AudioSine {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 50;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        self.audio.process(b.fps, ctx.services);
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let width = zone.leds();
                for i in 0..width {
                    let sine = self.sine_value(i, width, reverse, b.speed);
                    zone.set_led(i, self.color(sine, 0, 1));
                }
            } else if zone.shape.is_matrix() {
                let (width, height) = (zone.shape.width, zone.shape.height);
                for w in 0..width {
                    let sine = self.sine_value(w, width, reverse, b.speed);
                    for h in 0..height {
                        zone.set_cell(w, h, self.color(sine, h, height));
                    }
                }
            }
        }
        let fps = b.fps_f32();
        #[allow(clippy::cast_precision_loss)] // slider values
        {
            self.x_time += f64::from(b.speed as f32 / fps);
            self.oscillation_time += f64::from(self.oscillation as f32 / fps);
            self.color_time += f64::from(self.color_change_speed as f32 / fps);
        }
        self.height_mult = if self.oscillation > 0 {
            (self.oscillation_time * 0.1).sin()
        } else {
            1.0
        };
    }

    fn state_changed(&mut self, running: bool, services: &Services) {
        self.audio.state_changed(running, services);
    }

    fn ui_updates(&mut self) -> Vec<Update> {
        self.audio.ui_updates()
    }

    fn save(&self) -> Value {
        json!({
            "color_mode": self.color_mode,
            "repeat": self.repeat,
            "glow": self.glow,
            "thickness": self.thickness,
            "oscillation": self.oscillation,
            "color_change_speed": self.color_change_speed,
            "background": color_json(self.background),
            "wave_color": color_json(self.wave_color),
            "audio_settings": self.audio.save(),
        })
    }

    fn load(&mut self, s: &Value) {
        if let Some(v) = number_clamped(s, "color_mode", -1, 2) {
            // setCurrentIndex with an index outside the two entries selects nothing (-1).
            self.color_mode = if (0..2).contains(&v) { v.into() } else { -1 };
        }
        let int = |key: &str, min: i16, max: i16, target: &mut i32| {
            if let Some(v) = number_clamped(s, key, min, max) {
                *target = v.into();
            }
        };
        int("repeat", 1, 40, &mut self.repeat);
        int("glow", 1, 100, &mut self.glow);
        int("thickness", 0, 100, &mut self.thickness);
        int("oscillation", 0, 100, &mut self.oscillation);
        int("color_change_speed", 0, 100, &mut self.color_change_speed);
        if let Some(c) = s.get("background").and_then(json_color) {
            self.background = c;
        }
        if let Some(c) = s.get("wave_color").and_then(json_color) {
            self.wave_color = c;
        }
        self.audio.load(s);
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let c = INFO.class_name;
        let t = |s: &str| tr(c, s);
        vec![
            AudioClient::button(ids, c),
            slider(ids.id("repeat"), &t("Repeat"), self.repeat.into(), 1, 40),
            slider(ids.id("glow"), &t("Glow"), self.glow.into(), 1, 100),
            slider(
                ids.id("thickness"),
                &t("Thickness"),
                self.thickness.into(),
                0,
                100,
            ),
            slider(
                ids.id("oscillation"),
                &t("Oscillation"),
                self.oscillation.into(),
                0,
                100,
            ),
            self.combo(ids),
            slider(
                ids.id("color_change_speed"),
                &t("Cycle speed"),
                self.color_change_speed.into(),
                0,
                100,
            ),
            color_item(ids.id("background"), &t("Background"), self.background),
            color_item(ids.id("wave_color"), &t("Wave color"), self.wave_color),
        ]
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        if self.audio.on_ui(event, ui) {
            return;
        }
        match event.id.as_str() {
            "background" => {
                if let Some(c) = event_color(event.value.as_ref()) {
                    self.background = c;
                }
                return;
            }
            "wave_color" => {
                if let Some(c) = event_color(event.value.as_ref()) {
                    self.wave_color = c;
                }
                return;
            }
            _ => {}
        }
        let Some(v) = event.value_int().and_then(|v| i32::try_from(v).ok()) else {
            return;
        };
        match event.id.as_str() {
            "color_mode" => {
                self.color_mode = v;
                // The wave colour only applies to the static mode.
                ui.update(Update::enabled("wave_color", v != 0));
            }
            "glow" => self.glow = v.clamp(1, 100),
            "thickness" => self.thickness = v.clamp(0, 100),
            "repeat" => self.repeat = v.clamp(1, 40),
            "oscillation" => self.oscillation = v.clamp(0, 100),
            "color_change_speed" => self.color_change_speed = v.clamp(0, 100),
            _ => {}
        }
    }
}
