//! Audio Star: a frequency star around the centre, with an optional beat on the edges.

use super::audio_common::number_clamped;
use super::common::{check, load, slider};
use crate::audio::AudioClient;
use crate::color::{BlendFn, Color, Hsv, hsv2rgb, hue_from_int, u8_from_f64};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::services::Services;
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item, Panel, Update};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Star audio visualizer (frequency based) with an edge beat",
    supports_random: false,
    min_speed: 1,
    max_speed: 100,
    has_custom_settings: true,
    ..EffectInfo::new("AudioStar", "Audio Star", Category::Audio)
};

/// Audio Star.
#[derive(Debug)]
pub struct AudioStar {
    audio: AudioClient,
    edge_beat: bool,
    edge_beat_sensivity: i32,
    edge_beat_saturation: i32,
    edge_beat_hue: i32,
    time: f64,
    amp: f64,
}

impl Default for AudioStar {
    fn default() -> Self {
        Self {
            audio: AudioClient::new(),
            edge_beat: false,
            edge_beat_sensivity: 100,
            edge_beat_saturation: 0,
            edge_beat_hue: 0,
            time: 0.0,
            amp: 0.0,
        }
    }
}

impl AudioStar {
    /// `GetColor(x, y, w, h)`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ conversions
    fn color(&self, x: f32, y: f32, w: f32, h: f32) -> Color {
        let fltr = &self.audio.data().fft_fltr;
        let cx = (f64::from(w) * 0.5) as f32;
        let cy = (f64::from(h) * 0.5) as f32;
        let pi = cpp::pi::PI2;
        let angle = (x - cx).atan2(y - cy).abs();
        let index = (256.0 * (angle / (pi * 2.0))) as i32;
        let freq_amp = f64::from(fltr[usize::try_from(index).unwrap_or(0).min(255)]);
        let hue = cpp::trunc_i32(f64::from((angle / pi) * 360.0) + self.time) % 360;
        let value = cpp::min(
            255.0f32,
            (freq_amp.powf(1.0 / (self.amp + 1.0)) * 255.0) as f32,
        );
        let color = hsv2rgb(&Hsv {
            hue: hue_from_int(hue),
            saturation: 255,
            value: u8_from_f64(f64::from(value)),
        });
        // Exact comparisons of integral coordinates, as the C++ does.
        #[allow(clippy::float_cmp)]
        let is_edge = x == 0.0 || x == w || y == 0.0 || y == h;
        if self.edge_beat && is_edge {
            let beat = 0.01 * f64::from(self.edge_beat_sensivity) * f64::from(fltr[0] + fltr[8]);
            let edge = Hsv {
                hue: hue_from_int(self.edge_beat_hue),
                saturation: self.edge_beat_saturation as u8,
                value: u8_from_f64(f64::from(255.0 * cpp::min(1.0f32, beat as f32))),
            };
            return BlendFn::Screen.apply(color, hsv2rgb(&edge));
        }
        color
    }
}

impl Effect for AudioStar {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 50;
    }

    #[allow(clippy::cast_precision_loss)] // LED counts
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        self.audio.process(b.fps, ctx.services);
        let step = usize::try_from(self.audio.settings.avg_size.max(1)).unwrap_or(1);
        self.amp = 0.0;
        for i in (0..256).step_by(step) {
            self.amp += f64::from(self.audio.data().fft_fltr[i]);
        }
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let width = zone.leds();
                for i in 0..width {
                    zone.set_led(i, self.color(i as f32, 0.5, width as f32, 1.0));
                }
            } else if zone.shape.is_matrix() {
                let (width, height) = (zone.shape.width, zone.shape.height);
                for w in 0..width {
                    for h in 0..height {
                        let c =
                            self.color(w as f32, h as f32, (width - 1) as f32, (height - 1) as f32);
                        zone.set_cell(w, h, c);
                    }
                }
            }
        }
        self.time += f64::from(b.speed as f32 / b.fps as f32);
    }

    fn state_changed(&mut self, running: bool, services: &Services) {
        self.audio.state_changed(running, services);
    }

    fn ui_updates(&mut self) -> Vec<Update> {
        self.audio.ui_updates()
    }

    fn save(&self) -> Value {
        json!({
            "edge_beat": self.edge_beat,
            "edge_beat_sensivity": self.edge_beat_sensivity,
            "edge_beat_saturation": self.edge_beat_saturation,
            "edge_beat_hue": self.edge_beat_hue,
            "audio_settings": self.audio.save(),
        })
    }

    fn load(&mut self, s: &Value) {
        load(s, "edge_beat", &mut self.edge_beat);
        if let Some(v) = number_clamped(s, "edge_beat_sensivity", 0, 100) {
            self.edge_beat_sensivity = v.into();
        }
        if let Some(v) = number_clamped(s, "edge_beat_saturation", 0, 255) {
            self.edge_beat_saturation = v.into();
        }
        if let Some(v) = number_clamped(s, "edge_beat_hue", 0, 359) {
            self.edge_beat_hue = v.into();
        }
        self.audio.load(s);
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let c = INFO.class_name;
        let mut items = vec![
            AudioClient::button(ids, c),
            check(ids.id("edge_beat"), "Edge beat", self.edge_beat),
        ];
        // The frame is shown only while "Edge beat" is checked.
        if self.edge_beat {
            items.push(Item::Panel(Panel {
                id: ids.id("edge_beatFrame"),
                form: true,
                items: vec![
                    slider(
                        ids.id("edge_beat_saturation"),
                        "Saturation",
                        self.edge_beat_saturation.into(),
                        0,
                        255,
                    ),
                    slider(
                        ids.id("edge_beat_hue"),
                        "Hue",
                        self.edge_beat_hue.into(),
                        0,
                        359,
                    ),
                    slider(
                        ids.id("edge_beat_sensivity"),
                        "Beat Sensivity",
                        self.edge_beat_sensivity.into(),
                        0,
                        100,
                    ),
                ],
                ..Panel::default()
            }));
        }
        items
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        if self.audio.on_ui(event, ui) {
            return;
        }
        if event.id == "edge_beat"
            && let Some(v) = event.value_bool()
        {
            // edge_beatFrame->setVisible(value)
            self.edge_beat = v;
            ui.rebuild();
            return;
        }
        let Some(v) = event.value_int().and_then(|v| i32::try_from(v).ok()) else {
            return;
        };
        match event.id.as_str() {
            "edge_beat_saturation" => self.edge_beat_saturation = v.clamp(0, 255),
            "edge_beat_hue" => self.edge_beat_hue = v.clamp(0, 359),
            "edge_beat_sensivity" => self.edge_beat_sensivity = v.clamp(0, 100),
            _ => {}
        }
    }
}
