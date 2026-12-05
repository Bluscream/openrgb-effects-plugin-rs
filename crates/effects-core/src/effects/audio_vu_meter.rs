//! Audio VU Meter: fills the devices up to the current audio level, with a falling peak.

use super::audio_common::number_clamped;
use super::common::{check, load, slider};
use crate::audio::AudioClient;
use crate::color::{Color, Hsv, hsv2rgb, hue_from_int, u8_from_f64};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::services::Services;
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item, Update};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Fill your led strip based on audio load",
    supports_random: false,
    min_speed: 1,
    max_speed: 20,
    has_custom_settings: true,
    ..EffectInfo::new("AudioVUMeter", "Audio VU Meter", Category::Audio)
};

/// Audio VU Meter.
#[derive(Debug)]
pub struct AudioVUMeter {
    audio: AudioClient,
    last_height: f32,
    color_offset: f32,
    color_spread: f32,
    invert_hue: bool,
    saturation: i32,
}

impl Default for AudioVUMeter {
    fn default() -> Self {
        Self {
            audio: AudioClient::new(),
            last_height: 0.0,
            color_offset: 180.0,
            color_spread: 50.0,
            invert_hue: false,
            saturation: 255,
        }
    }
}

impl AudioVUMeter {
    /// `GetColor(a, y, h)`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ conversions
    fn color(&self, a: f32, y: f32, h: f32) -> Color {
        let r_amp = a * h;
        let r_l_amp = self.last_height * h;
        let hue = cpp::trunc_i32(
            f64::from(self.color_offset) + f64::from(y / h * 360.0 * self.color_spread) * 0.01,
        ) % 360;
        let mut hsv = Hsv {
            hue: hue_from_int(hue),
            saturation: self.saturation as u8,
            value: 0,
        };
        if self.invert_hue {
            hsv.hue = 360u32.wrapping_sub(hsv.hue);
        }
        if y <= r_amp {
            hsv.value = 255;
            return hsv2rgb(&hsv);
        }
        if (y - r_l_amp).abs() <= 1.0 {
            let v = if y < r_l_amp {
                255.0 * (1.0 - (r_l_amp - y))
            } else {
                255.0 * (1.0 - (y - r_l_amp))
            };
            hsv.value = u8_from_f64(f64::from(v));
            return hsv2rgb(&hsv);
        }
        Color::BLACK
    }
}

impl Effect for AudioVUMeter {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 10;
    }

    #[allow(clippy::cast_precision_loss)] // LED counts
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        self.audio.process(b.fps, ctx.services);
        let step = usize::try_from(self.audio.settings.avg_size.max(1)).unwrap_or(1);
        let mut amp = 0.0f32;
        for i in (0..256).step_by(step) {
            amp += self.audio.data().fft_fltr[i];
        }
        amp = cpp::min(1.0, amp);
        if self.last_height > amp {
            self.last_height -= 0.1 * b.speed as f32 / b.fps as f32;
            self.last_height = cpp::max(0.0, self.last_height);
        } else {
            self.last_height = amp;
        }
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let width = zone.leds();
                for i in 0..width {
                    let y = if reverse { width - i - 1 } else { i };
                    zone.set_led(i, self.color(amp, y as f32, width as f32));
                }
            } else if zone.shape.is_matrix() {
                let (width, height) = (zone.shape.width, zone.shape.height);
                for h in 0..height {
                    let y = if reverse { height - h - 1 } else { h };
                    let c = self.color(amp, y as f32, height as f32);
                    for w in 0..width {
                        zone.set_cell(w, h, c);
                    }
                }
            }
        }
    }

    fn state_changed(&mut self, running: bool, services: &Services) {
        self.audio.state_changed(running, services);
    }

    fn ui_updates(&mut self) -> Vec<Update> {
        self.audio.ui_updates()
    }

    fn save(&self) -> Value {
        json!({
            "color_offset": self.color_offset,
            "color_spread": self.color_spread,
            "saturation": self.saturation,
            "invert_hue": self.invert_hue,
            "audio_settings": self.audio.save(),
        })
    }

    fn load(&mut self, s: &Value) {
        // The C++ saves the hue sliders' floats and loads them through setValue(int).
        if let Some(v) = number_clamped(s, "color_offset", 0, 360) {
            self.color_offset = f32::from(v);
        }
        if let Some(v) = number_clamped(s, "color_spread", 0, 100) {
            self.color_spread = f32::from(v);
        }
        if let Some(v) = number_clamped(s, "saturation", 0, 255) {
            self.saturation = i32::from(v);
        }
        load(s, "invert_hue", &mut self.invert_hue);
        self.audio.load(s);
    }

    #[allow(clippy::cast_possible_truncation)] // slider positions
    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let c = INFO.class_name;
        vec![
            AudioClient::button(ids, c),
            slider(
                ids.id("color_offset"),
                "Hue offset",
                self.color_offset as i64,
                0,
                360,
            ),
            slider(
                ids.id("color_spread"),
                "Hue spread",
                self.color_spread as i64,
                0,
                100,
            ),
            slider(
                ids.id("saturation"),
                "Saturation",
                self.saturation.into(),
                0,
                255,
            ),
            check(
                ids.id("invert_hue"),
                "Invert hue direction",
                self.invert_hue,
            ),
        ]
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        if self.audio.on_ui(event, ui) {
            return;
        }
        let int = event.value_int().and_then(|v| i16::try_from(v).ok());
        match (event.id.as_str(), int) {
            ("color_offset", Some(v)) => self.color_offset = f32::from(v.clamp(0, 360)),
            ("color_spread", Some(v)) => self.color_spread = f32::from(v.clamp(0, 100)),
            ("saturation", Some(v)) => self.saturation = i32::from(v.clamp(0, 255)),
            _ => {}
        }
        if event.id == "invert_hue"
            && let Some(v) = event.value_bool()
        {
            self.invert_hue = v;
        }
    }
}
