//! Audio Sync: the dominant frequency picks a hue that rolls across the devices.

use super::audio_common::number_clamped;
use super::common::{check, color_item, color_json, event_color, json_color, slider};
use crate::audio::AudioClient;
use crate::color::{Color, Hsv, enlight, hsv2rgb, hue_from_int, u8_from_f64};
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::i18n::tr;
use crate::info::{Category, EffectInfo};
use crate::services::Services;
use crate::zone::Zone;
use openrgb_plugin_core::ui::{Canvas, Combo, Event, Image, Item, Range, Update};
use serde_json::{Value, json};
use std::collections::VecDeque;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Display frequency based colors with different modes",
    supports_random: false,
    has_custom_settings: true,
    ..EffectInfo::new("AudioSync", "Audio Sync", Category::Audio)
};

const SILENT_COLOR_TIMEOUT: u32 = 120;
const SATURATE_HIGH_AMPLITUDES: i32 = 1;
const B_W_MODE: i32 = 2;
const SATURATION_MODES: [&str; 3] = [
    "No saturation",
    "Saturate high amplitudes",
    "Black and white mode",
];
const ROLL_MODES: [&str; 5] = [
    "Linear horizontal",
    "No roll",
    "Radial",
    "Wave",
    "Linear vertical",
];

/// Audio Sync.
#[derive(Debug)]
pub struct AudioSync {
    audio: AudioClient,
    immediate_freq_hue: i32,
    current_freq_hue: i32,
    current_freq_sat: f32,
    current_freq_val: f32,
    rainbow_hues: Vec<i32>,
    colors_rotation: VecDeque<Color>,
    fade_step: i32,
    hue_shift: i32,
    bypass_min: i32,
    bypass_max: i32,
    saturation_mode: i32,
    roll_mode: i32,
    silent_color: bool,
    silent_color_value: Color,
    silent_color_timer: u32,
    graph: Option<Image>,
}

impl Default for AudioSync {
    #[allow(clippy::cast_possible_truncation)] // ceil() of small floats
    fn default() -> Self {
        // 360 down to 0 in 256 steps: ceil(start_hue + i * hue_step) in float.
        let hue_step = (0.0f32 - 360.0) / 256.0;
        let rainbow_hues = (0..256u16)
            .map(|i| (360.0 + f32::from(i) * hue_step).ceil() as i32)
            .collect();
        Self {
            audio: AudioClient::new(),
            immediate_freq_hue: 0,
            current_freq_hue: 0,
            current_freq_sat: 0.0,
            current_freq_val: 0.0,
            rainbow_hues,
            colors_rotation: VecDeque::new(),
            // The constructor's widget defaults.
            fade_step: 50,
            hue_shift: 0,
            bypass_min: 0,
            bypass_max: 256,
            saturation_mode: 0,
            roll_mode: 0,
            silent_color: false,
            silent_color_value: Color::BLACK,
            silent_color_timer: 0,
            graph: None,
        }
    }
}

impl AudioSync {
    fn hue_at(&self, i: i32) -> i32 {
        let n = i32::try_from(self.rainbow_hues.len()).unwrap_or(1);
        self.rainbow_hues[usize::try_from((i + self.hue_shift).rem_euclid(n)).unwrap_or(0)]
    }

    /// The 256 x 64 graph: the spectrum in its band-pass hue (dimmed outside the band).
    #[allow(clippy::cast_precision_loss)] // y < 64
    fn graph(&self) -> Image {
        let fltr = &self.audio.data().fft_fltr;
        let mut pixels = vec![Color::BLACK; 256 * 64];
        for i in 0..256i32 {
            let inside = i >= self.bypass_min && i <= self.bypass_max;
            let sv = if inside { 255 } else { 128 };
            // The C++ swaps R and B before handing the colour to QImage, so it shows as is.
            let color = hsv2rgb(&Hsv {
                hue: hue_from_int(self.hue_at(i)),
                saturation: sv,
                value: sv,
            });
            let idx = usize::try_from(i).unwrap_or(0);
            let value = fltr[idx] * 100.0;
            for y in 0..64usize {
                if value > y as f32 || y == 0 {
                    pixels[(63 - y) * 256 + idx] = color;
                }
            }
        }
        Image::from_colors(256, 64, &pixels)
    }

    /// The dominant bin in the band and how loud it is.
    fn dominant(&self) -> (i32, f32) {
        let fltr = &self.audio.data().fft_fltr;
        let (mut max_idx, mut max_value) = (-1, 0.0f32);
        for i in self.bypass_min.max(0)..self.bypass_max.min(256) {
            let v = fltr[usize::try_from(i).unwrap_or(0)];
            if v > max_value {
                max_value = v;
                max_idx = i;
            }
        }
        (max_idx, max_value)
    }

    /// Hue, saturation and value follow the dominant frequency.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ conversions
    fn follow(&mut self, fps: u32) {
        let (max_idx, max_value) = self.dominant();
        let fps_f = fps as f32;
        if max_idx >= self.bypass_min && max_idx <= self.bypass_max {
            self.immediate_freq_hue = self.hue_at(max_idx);
            let divisor = 1.0 - self.fade_step as f32 / 100.0;
            let (cur, imm) = (self.current_freq_hue, self.immediate_freq_hue);
            if cur < imm {
                self.current_freq_hue =
                    (cur as f32 + ((imm - cur) as f32 / divisor) / fps_f) as i32;
            } else if cur > imm {
                self.current_freq_hue =
                    (cur as f32 - ((cur - imm) as f32 / divisor) / fps_f) as i32;
            }
            self.current_freq_sat = match self.saturation_mode {
                SATURATE_HIGH_AMPLITUDES if max_value <= 0.0 => {
                    self.current_freq_sat + 1.0 / (self.current_freq_sat * fps_f)
                }
                SATURATE_HIGH_AMPLITUDES => {
                    // CRT pow(), not repeated multiplication
                    (255.0 - 255.0 * f64::from(max_value).powf(3.0)) as f32
                }
                B_W_MODE => 0.0,
                _ => 255.0,
            };
            self.current_freq_val = max_value * 255.0;
        } else {
            self.current_freq_sat -= 1.0 / (self.current_freq_sat * fps_f);
            self.current_freq_val -= 1.0 / (self.current_freq_val * fps_f);
        }
        // Like the C++ ternaries, clamp keeps NaN.
        self.current_freq_sat = self.current_freq_sat.clamp(0.0, 255.0);
        self.current_freq_val = self.current_freq_val.clamp(0.0, 255.0);
    }

    /// `GetColor(row, col, zone_width, zone_height)`; colours not drawn yet are off (the C++
    /// reads past its history there).
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ conversions
    fn color(&self, row: i32, col: i32, zone_width: i32, zone_height: i32) -> Color {
        let at = |i: i64| {
            usize::try_from(i)
                .ok()
                .and_then(|i| self.colors_rotation.get(i).copied())
                .unwrap_or(Color::BLACK)
        };
        let distance = |cx: f32, cy: f32| {
            let dx = f64::from(cx - row as f32);
            let dy = f64::from(cy - col as f32);
            (dx.powi(2) + dy.powi(2)).sqrt().round() as i64
        };
        match self.roll_mode {
            0 => at(col.into()),
            1 => at(0),
            2 => at(distance(
                (f64::from(zone_width - 1) * 0.5) as f32,
                (f64::from(zone_height - 1) * 0.5) as f32,
            )),
            3 => at(distance(
                (f64::from(zone_width - 1) * 1.1) as f32,
                (f64::from(zone_height - 1) * 0.5) as f32,
            )),
            4 => at(i64::from((zone_width - 1) - row)),
            _ => Color::BLACK,
        }
    }

    fn combo(ids: &Ids, id: &str, label: &str, options: &[&str], value: i32) -> Item {
        let c = INFO.class_name;
        Item::Combo(Combo {
            id: ids.id(id),
            label: tr(c, label),
            options: options.iter().map(|o| tr(c, o)).collect(),
            value: value.into(),
            tooltip: String::new(),
        })
    }
}

/// Index or count as `i32` (zones are far smaller).
fn int(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

impl Effect for AudioSync {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    #[allow(clippy::cast_precision_loss)] // timer <= 120
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let fps = ctx.base.fps;
        self.audio.process(fps, ctx.services);
        self.graph = Some(self.graph());
        self.follow(fps);
        let mut color = hsv2rgb(&Hsv {
            hue: hue_from_int(self.current_freq_hue),
            saturation: u8_from_f64(f64::from(self.current_freq_sat)),
            value: u8_from_f64(f64::from(self.current_freq_val)),
        });
        if color == Color::BLACK && self.silent_color {
            self.silent_color_timer = (self.silent_color_timer + 1).min(SILENT_COLOR_TIMEOUT);
            let f = self.silent_color_timer as f32 / SILENT_COLOR_TIMEOUT as f32;
            color = enlight(self.silent_color_value, f64::from(f));
        } else {
            self.silent_color_timer = 0;
        }
        self.colors_rotation.push_front(color);
        self.colors_rotation.truncate(1024);
        let count = self.colors_rotation.len();
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let leds = zone.leds();
                for led in 0..leds.min(count) {
                    let col = if reverse { leds - led - 1 } else { led };
                    zone.set_led(led, self.color(1, int(col), int(leds), 1));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols.min(count) {
                    for row in 0..rows {
                        let r = if reverse { rows - row - 1 } else { row };
                        let c = if reverse { cols - col - 1 } else { col };
                        let color = self.color(int(r), int(c), int(rows), int(cols));
                        zone.set_cell(col, row, color);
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

    fn canvas(&mut self) -> Option<(&'static str, Image)> {
        self.graph.take().map(|g| ("preview", g))
    }

    fn save(&self) -> Value {
        json!({
            "fade_step": self.fade_step,
            "hue_shift": self.hue_shift,
            "bypass_min": self.bypass_min,
            "bypass_max": self.bypass_max,
            "roll_mode": self.roll_mode,
            "saturation_mode": self.saturation_mode,
            "audio_settings": self.audio.save(),
            "silent_color": self.silent_color,
            "silent_color_value": color_json(self.silent_color_value),
        })
    }

    fn load(&mut self, s: &Value) {
        if let Some(v) = number_clamped(s, "fade_step", 1, 99) {
            self.fade_step = v.into();
        }
        if let Some(v) = number_clamped(s, "hue_shift", 0, 360) {
            self.hue_shift = v.into();
        }
        if let Some(v) = number_clamped(s, "bypass_min", 0, 256) {
            self.bypass_min = v.into();
            self.bypass_max = self.bypass_max.max(v.into());
        }
        if let Some(v) = number_clamped(s, "bypass_max", 0, 256) {
            self.bypass_max = v.into();
            self.bypass_min = self.bypass_min.min(v.into());
        }
        let index = |key: &str, count: i16| {
            number_clamped(s, key, -1, count).map(|v| if v < count { i32::from(v) } else { -1 })
        };
        if let Some(v) = index("saturation_mode", 3) {
            self.saturation_mode = v;
        }
        if let Some(v) = index("roll_mode", 5) {
            self.roll_mode = v;
        }
        if let Some(v) = s.get("silent_color").and_then(Value::as_bool) {
            self.silent_color = v;
        }
        if let Some(c) = s.get("silent_color_value").and_then(json_color) {
            self.silent_color_value = c;
        }
        self.audio.load(s);
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let c = INFO.class_name;
        let t = |s: &str| tr(c, s);
        let mut items = vec![
            Item::Canvas(Canvas {
                id: ids.id("preview"),
                width: 0,
                height: 64,
                scale: true,
                fill: true,
                ..Canvas::default()
            }),
            AudioClient::button(ids, c),
            slider(
                ids.id("hue_shift"),
                &t("Hue shift"),
                self.hue_shift.into(),
                0,
                360,
            ),
            slider(
                ids.id("color_fade_speed"),
                &t("Color fade speed"),
                self.fade_step.into(),
                1,
                99,
            ),
            Self::combo(
                ids,
                "saturation",
                "Saturation",
                &SATURATION_MODES,
                self.saturation_mode,
            ),
            Self::combo(ids, "roll_mode", "Roll mode", &ROLL_MODES, self.roll_mode),
            Item::Range(Range {
                id: ids.id("bypass"),
                label: t("Band-pass filter"),
                min: 0,
                max: 256,
                low: self.bypass_min.into(),
                high: self.bypass_max.into(),
                tooltip: String::new(),
            }),
            check(
                ids.id("silent_color"),
                &t("Silent color"),
                self.silent_color,
            ),
        ];
        if self.silent_color {
            items.push(color_item(
                ids.id("silent_color_value"),
                "",
                self.silent_color_value,
            ));
        }
        items
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        if self.audio.on_ui(event, ui) {
            return;
        }
        match event.id.as_str() {
            "silent_color" => {
                if let Some(v) = event.value_bool() {
                    // silent_color_value->setVisible(value)
                    self.silent_color = v;
                    ui.rebuild();
                }
            }
            "silent_color_value" => {
                if let Some(c) = event_color(event.value.as_ref()) {
                    self.silent_color_value = c;
                }
            }
            "bypass" => {
                let pair = event.value.as_ref().and_then(Value::as_array);
                if let Some([low, high]) = pair.map(Vec::as_slice)
                    && let (Some(low), Some(high)) = (low.as_i64(), high.as_i64())
                {
                    self.bypass_min = i32::try_from(low.clamp(0, 256)).unwrap_or(0);
                    self.bypass_max = i32::try_from(high.clamp(0, 256)).unwrap_or(256);
                }
            }
            id => {
                let Some(v) = event.value_int().and_then(|v| i32::try_from(v).ok()) else {
                    return;
                };
                match id {
                    "color_fade_speed" => self.fade_step = v.clamp(1, 99),
                    "hue_shift" => self.hue_shift = v.clamp(0, 360),
                    "saturation" => self.saturation_mode = v,
                    "roll_mode" => self.roll_mode = v,
                    _ => {}
                }
            }
        }
    }
}
