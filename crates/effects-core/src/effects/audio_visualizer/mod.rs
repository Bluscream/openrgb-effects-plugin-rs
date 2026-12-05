//! Audio Visualizer: Keyboard Visualizer's spectrograph, bar graph and single-colour strip
//! drawn on a 256 x 64 image that the devices sample.
//!
//! The C++ renders into two swapped buffers and hands them to the LEDs from the same
//! `StepEffect`; every pixel is rewritten each frame, so one output buffer gives the same
//! result here. Its never-set `shutdown_flag` branches are omitted.

mod draw;

use super::audio_common::number_clamped;
use super::common::check;
use crate::audio::AudioClient;
use crate::color::Color;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::i18n::tr;
use crate::info::{Category, EffectInfo};
use crate::services::Services;
use crate::zone::{Zone, ZoneType};
use draw::{COLS, PATTERN_NOW_PLAYING_BARS, Pixels, ROW_BAR_GRAPH, ROWS};
use openrgb_plugin_core::ui::{Canvas, Combo, Event, Float, Image, Item, Update};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Display audio equalizer on your devices. A ported version of <a href=\"https://gitlab.com/CalcProgrammer1/KeyboardVisualizer\">KeyboardVisualizer</a>",
    supports_random: false,
    has_custom_settings: true,
    ..EffectInfo::new("AudioVisualizer", "Audio Visualizer", Category::Audio)
};

/// Translation context of the settings form (`Ui::AudioVisualizerUi`).
const UI_CTX: &str = "AudioVisualizerUi";

/// `visualizer_pattern_labels` (added to the boxes untranslated, as in the C++).
const PATTERN_LABELS: [&str; 28] = [
    "Black",
    "White",
    "Red",
    "Orange",
    "Yellow",
    "Green",
    "Cyan",
    "Blue",
    "Purple",
    "Electric Aquamarine",
    "Red/Blue",
    "Cyan/Orange",
    "Cyan/Purple",
    "Cyan/Electric Aquamarine",
    "Green/Yellow/Red",
    "Green/White/Red",
    "Blue/Cyan/White",
    "Red/White/Blue",
    "Rainbow Bars",
    "Rainbow Bars Inverse",
    "Original",
    "Rainbow",
    "Color Wheel",
    "Color Wheel 2",
    "Spectrum Cycle",
    "Sinusoidal Cycle",
    "Now Playing Bars",
    "Now Playing Wave",
];

/// `visualizer_single_color_labels`.
const SINGLE_COLOR_LABELS: [&str; 13] = [
    "Black",
    "White",
    "Red",
    "Orange",
    "Yellow",
    "Green",
    "Cyan",
    "Blue",
    "Purple",
    "Electric Aquamarine",
    "Background",
    "Follow Background",
    "Follow Foreground",
];

const SINGLE_COLOR_BACKGROUND: i32 = 10;
const SINGLE_COLOR_FOLLOW_BACKGROUND: i32 = 11;
const SINGLE_COLOR_FOLLOW_FOREGROUND: i32 = 12;

/// `NowPlayingService::PALETTE_SIZE`.
const PALETTE_SIZE: usize = 6;

/// Audio Visualizer.
#[derive(Debug)]
pub struct AudioVisualizer {
    audio: AudioClient,
    anim_speed: f32,
    bkgd_bright: i32,
    bkgd_mode: i32,
    reactive_bkgd: bool,
    silent_bkgd: bool,
    background_timeout: f32,
    background_timer: f32,
    single_color_mode: i32,
    frgd_mode: i32,
    bkgd_step: f32,
    palette: Vec<Color>,
    bg: Pixels,
    fg: Pixels,
    out: Pixels,
    graph: Option<Image>,
}

impl Default for AudioVisualizer {
    fn default() -> Self {
        Self {
            audio: AudioClient::new(),
            anim_speed: 100.0,
            bkgd_bright: 100,
            bkgd_mode: 20,
            reactive_bkgd: false,
            silent_bkgd: false,
            background_timeout: 120.0,
            background_timer: 0.0,
            single_color_mode: SINGLE_COLOR_FOLLOW_FOREGROUND,
            frgd_mode: 14,
            bkgd_step: 0.0,
            palette: Vec::new(),
            bg: draw::pixels(),
            fg: draw::pixels(),
            out: draw::pixels(),
            graph: None,
        }
    }
}

/// `QDoubleSpinBox::setValue` with two decimals and a range.
fn spin(v: f64, max: f64) -> f64 {
    ((v * 100.0).round() / 100.0).clamp(0.0, max)
}

/// A combo index as `setCurrentIndex` keeps it: out-of-range indices select nothing (-1).
fn combo_index(s: &Value, key: &str, count: i16) -> Option<i32> {
    number_clamped(s, key, -1, count).map(|v| if v < count { v.into() } else { -1 })
}

impl AudioVisualizer {
    /// `UpdateNowPlayingPalette`: the palette repeated to six colours, white without one.
    fn update_palette(&mut self, services: &Services) {
        if self.bkgd_mode < PATTERN_NOW_PLAYING_BARS && self.frgd_mode < PATTERN_NOW_PLAYING_BARS {
            return;
        }
        let palette = services.now_playing().palette;
        self.palette = if palette.is_empty() {
            vec![Color::new(255, 255, 255)]
        } else {
            (0..PALETTE_SIZE)
                .map(|i| palette[i % palette.len()])
                .collect()
        };
    }

    /// The single-colour brightness: the bass bin, faded in after `background_timeout`
    /// (in 60 FPS frames) of silence.
    fn brightness(&mut self, fps: u32) -> f32 {
        let fltr = &self.audio.data().fft_fltr;
        let mut brightness = fltr[5];
        #[allow(clippy::cast_precision_loss)] // FPS
        {
            self.background_timer += 60.0 / fps as f32;
        }
        if self.background_timeout > 0.0 {
            if (0..128).any(|i| fltr[2 * i] >= 0.0001) {
                self.background_timer = 0.0;
            }
            if self.background_timer >= self.background_timeout {
                if self.background_timer >= 3.0 * self.background_timeout {
                    self.background_timer = 3.0 * self.background_timeout;
                }
                brightness = (self.background_timer - self.background_timeout)
                    / (2.0 * self.background_timeout);
            }
        }
        brightness
    }

    /// The background under the spectrum: dimmed by `brightness` when reactive or silent.
    /// The bar graph row swaps red and blue there, and its right half skips the
    /// `timeout > 0` check — both as in the C++.
    fn background(&self, brightness: f32, color: u32, bar_row: bool, check_timeout: bool) -> u32 {
        if !(self.reactive_bkgd || self.silent_bkgd) {
            return color;
        }
        let timed_out = self.background_timer >= self.background_timeout
            && (!check_timeout || self.background_timeout > 0.0);
        if !self.silent_bkgd || timed_out {
            draw::scaled(brightness, color, bar_row)
        } else {
            0
        }
    }

    /// The spectrograph and bar graph over the background.
    #[allow(clippy::cast_precision_loss)] // pixel coordinates
    fn render(&mut self, brightness: f32) {
        let fltr = self.audio.data().fft_fltr;
        let bass = fltr[5] - 0.05;
        for (x, level) in fltr.iter().enumerate().take(COLS) {
            for y in 0..ROWS {
                let i = y * COLS + x;
                let mut px = if *level > (1.0 / 64.0) * (64.0 - y as f32) {
                    self.fg[i]
                } else {
                    self.background(brightness, self.bg[i], false, true)
                };
                if y == ROW_BAR_GRAPH {
                    let (on, left) = if x < 128 {
                        (bass > (1.0 / 128.0) * (127 - x) as f32, true)
                    } else {
                        (bass > (1.0 / 128.0) * (x - 128) as f32, false)
                    };
                    px = if on {
                        self.fg[i]
                    } else {
                        self.background(brightness, self.bg[i], true, left)
                    };
                }
                self.out[i] = px;
            }
        }
    }

    /// The strip for single-LED devices (row 1).
    fn single_color(&mut self, mut brightness: f32) {
        if self.single_color_mode == SINGLE_COLOR_FOLLOW_BACKGROUND {
            #[allow(clippy::cast_precision_loss)] // 0..=100
            {
                brightness *= self.bkgd_bright as f32 / 100.0;
            }
        }
        if self.background_timeout > 0.0 && self.background_timer >= self.background_timeout {
            return;
        }
        match self.single_color_mode {
            m @ 0..=9 => {
                let hex = draw::SOLIDS[usize::try_from(m).unwrap_or(0)];
                draw::single_static(brightness, draw::hex_color(hex), &mut self.out);
            }
            SINGLE_COLOR_FOLLOW_BACKGROUND => {
                draw::single_background(brightness, &self.bg, &mut self.out);
            }
            SINGLE_COLOR_FOLLOW_FOREGROUND => {
                draw::single_foreground(brightness, self.frgd_mode, &self.fg, &mut self.out);
            }
            // SINGLE_COLOR_BACKGROUND intentionally does nothing (the row keeps the rendered
            // background), like unknown modes.
            _ => debug_assert!(
                self.single_color_mode == SINGLE_COLOR_BACKGROUND
                    || self.single_color_mode < 0
                    || self.single_color_mode > SINGLE_COLOR_FOLLOW_FOREGROUND
            ),
        }
    }

    /// One visualizer frame (everything before the LEDs sample the image).
    fn frame(&mut self, fps: u32, services: &Services) {
        if self.bkgd_step >= 360.0 {
            self.bkgd_step = 0.0;
        }
        if self.bkgd_step < 0.0 {
            self.bkgd_step = 360.0;
        }
        self.update_palette(services);
        draw::pattern(
            self.bkgd_mode,
            self.bkgd_bright,
            self.bkgd_step,
            &self.palette,
            &mut self.bg,
        );
        draw::pattern(
            self.frgd_mode,
            100,
            self.bkgd_step,
            &self.palette,
            &mut self.fg,
        );
        let brightness = self.brightness(fps);
        self.render(brightness);
        self.single_color(brightness);
        #[allow(clippy::cast_precision_loss)] // FPS
        {
            self.bkgd_step += (self.anim_speed * 100.0) / (100.0 * fps as f32);
        }
    }

    fn set_reactive(&mut self, v: bool) -> bool {
        self.reactive_bkgd = v;
        let uncheck = v && self.silent_bkgd;
        if v {
            self.silent_bkgd = false;
        }
        uncheck
    }

    fn set_silent(&mut self, v: bool) -> bool {
        self.silent_bkgd = v;
        let uncheck = v && self.reactive_bkgd;
        if v {
            self.reactive_bkgd = false;
        }
        uncheck
    }

    /// `on_doubleSpinBox_Background_Timeout_valueChanged` (only on a change).
    #[allow(clippy::cast_possible_truncation)] // spin box double into the float member
    fn set_timeout(&mut self, v: f64) {
        if (v - f64::from(self.background_timeout)).abs() > f64::EPSILON {
            self.background_timeout = v as f32;
            self.background_timer = 0.0;
        }
    }
}

/// Paints one zone from the image (`StepEffect`'s zone loop).
fn paint(out: &Pixels, zone: &mut Zone<'_>) {
    let pixel = |y: i32, x: i32| draw::at(out, y, x);
    match zone.zone_type() {
        ZoneType::Matrix | ZoneType::MatrixLoopX | ZoneType::MatrixLoopY => {
            let (xs, ys) = draw::matrix_grid(zone.shape.width, zone.shape.height);
            for (y, row) in ys.iter().enumerate() {
                for (x, col) in xs.iter().enumerate() {
                    zone.set_cell(x, y, pixel(*row, *col));
                }
            }
        }
        ZoneType::Single => {
            let c = pixel(1, 0);
            for led in 0..zone.leds() {
                zone.set_led(led, c);
            }
        }
        ZoneType::Linear | ZoneType::LinearLoop => {
            let row = i32::try_from(ROW_BAR_GRAPH).unwrap_or(0);
            for (led, col) in draw::linear_grid(zone.leds()).iter().enumerate() {
                zone.set_led(led, pixel(row, *col));
            }
        }
        // The C++ switch has no case for other zone types.
        ZoneType::Segmented => {}
    }
}

impl Effect for AudioVisualizer {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let fps = ctx.base.fps.max(1);
        self.audio.process(fps, ctx.services);
        self.frame(fps, ctx.services);
        for zone in zones.iter_mut() {
            paint(&self.out, zone);
        }
        let colors: Vec<Color> = self.out.iter().map(|c| Color::from_openrgb(*c)).collect();
        self.graph = Some(Image::from_colors(256, 64, &colors));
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
            "BackgroundBrightness": self.bkgd_bright,
            "BackgroundMode": self.bkgd_mode,
            "ForegroundMode": self.frgd_mode,
            "SingleColorMode": self.single_color_mode,
            "AnimationSpeed": self.anim_speed,
            "ReactiveBackground": self.reactive_bkgd,
            "SilentBackground": self.silent_bkgd,
            "BackgroundTimeout": self.background_timeout,
            "audio_settings": self.audio.save(),
        })
    }

    #[allow(clippy::cast_possible_truncation)] // spin box doubles into float members
    fn load(&mut self, s: &Value) {
        if let Some(v) = number_clamped(s, "BackgroundBrightness", 0, 100) {
            self.bkgd_bright = v.into();
        }
        if let Some(v) = combo_index(s, "BackgroundMode", 28) {
            self.bkgd_mode = v;
        }
        if let Some(v) = combo_index(s, "ForegroundMode", 28) {
            self.frgd_mode = v;
        }
        if let Some(v) = combo_index(s, "SingleColorMode", 13) {
            self.single_color_mode = v;
        }
        if let Some(v) = s.get("AnimationSpeed").and_then(Value::as_f64) {
            self.anim_speed = spin(v, 1_000_000.0) as f32;
        }
        if let Some(v) = s.get("ReactiveBackground").and_then(Value::as_bool) {
            self.set_reactive(v);
        }
        if let Some(v) = s.get("SilentBackground").and_then(Value::as_bool) {
            self.set_silent(v);
        }
        if let Some(v) = s.get("BackgroundTimeout").and_then(Value::as_f64) {
            self.set_timeout(spin(v, 120_000_000_000.0));
        }
        self.audio.load(s);
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let t = |s: &str| tr(UI_CTX, s);
        let combo = |id: &str, label: &str, labels: &[&str], value: i32| {
            Item::Combo(Combo {
                id: ids.id(id),
                label: t(label),
                options: labels.iter().map(|l| (*l).to_owned()).collect(),
                value: value.into(),
                tooltip: String::new(),
            })
        };
        let float = |id: &str, label: &str, value: f32, max: f64| {
            Item::Float(Float {
                id: ids.id(id),
                label: t(label),
                value: f64::from(value),
                min: 0.0,
                max,
                step: 1.0,
                decimals: 2,
                ..Float::default()
            })
        };
        vec![
            Item::Canvas(Canvas {
                id: ids.id("preview"),
                width: 0,
                height: 64,
                scale: true,
                fill: true,
                ..Canvas::default()
            }),
            AudioClient::button(ids, UI_CTX),
            Item::Label {
                id: String::new(),
                text: format!("<b>{}</b>", t("Rendering options")),
            },
            Item::Int {
                id: ids.id("spinBox_Background_Brightness"),
                label: t("Background Brightness"),
                value: self.bkgd_bright.into(),
                min: 0,
                max: 100,
                step: 1,
                suffix: String::new(),
                tooltip: String::new(),
            },
            combo(
                "comboBox_Single_Color_Mode",
                "Single Color Mode",
                &SINGLE_COLOR_LABELS,
                self.single_color_mode,
            ),
            combo(
                "comboBox_Background_Mode",
                "Background Mode",
                &PATTERN_LABELS,
                self.bkgd_mode,
            ),
            combo(
                "comboBox_Foreground_Mode",
                "Foreground Mode",
                &PATTERN_LABELS,
                self.frgd_mode,
            ),
            float(
                "doubleSpinBox_Background_Timeout",
                "Background Timeout",
                self.background_timeout,
                120_000_000_000.0,
            ),
            float(
                "doubleSpinBox_Animation_Speed",
                "Animation Speed",
                self.anim_speed,
                1_000_000.0,
            ),
            check(
                ids.id("checkBox_Reactive_Background"),
                &t("Reactive Background"),
                self.reactive_bkgd,
            ),
            check(
                ids.id("checkBox_Silent_Background"),
                &t("Silent Background"),
                self.silent_bkgd,
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation)] // spin box double into the float member
    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        if self.audio.on_ui(event, ui) {
            return;
        }
        let int = event.value_int().and_then(|v| i32::try_from(v).ok());
        match event.id.as_str() {
            "spinBox_Background_Brightness" => {
                if let Some(v) = int {
                    self.bkgd_bright = v.clamp(0, 100);
                }
            }
            "doubleSpinBox_Animation_Speed" => {
                if let Some(v) = event.value_f64() {
                    self.anim_speed = v as f32;
                }
            }
            "doubleSpinBox_Background_Timeout" => {
                if let Some(v) = event.value_f64() {
                    self.set_timeout(v);
                }
            }
            "comboBox_Background_Mode" => self.bkgd_mode = int.unwrap_or(-1),
            "comboBox_Foreground_Mode" => self.frgd_mode = int.unwrap_or(-1),
            "comboBox_Single_Color_Mode" => self.single_color_mode = int.unwrap_or(-1),
            "checkBox_Reactive_Background" => {
                if let Some(v) = event.value_bool()
                    && self.set_reactive(v)
                {
                    ui.update(Update::value("checkBox_Silent_Background", false));
                }
            }
            "checkBox_Silent_Background" => {
                if let Some(v) = event.value_bool()
                    && self.set_silent(v)
                {
                    ui.update(Update::value("checkBox_Reactive_Background", false));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;
    use crate::zone::ZoneShape;

    #[test]
    fn silence_draws_the_background_and_follows_the_foreground() {
        let mut h = Harness::new(
            "AudioVisualizer",
            vec![ZoneShape::linear(4), ZoneShape::single(1)],
        );
        h.frames(1);
        // Silent spectrum: the bar graph row is the rainbow background at step 0.
        let mut bg = draw::pixels();
        draw::rainbow_sinusoidal(100, 0.0, &mut bg);
        let cols = draw::linear_grid(4);
        for (led, col) in cols.iter().enumerate() {
            assert_eq!(h.led(0, led), draw::at(&bg, 0, *col), "led {led}");
        }
        // Follow foreground with zero amplitude: the single-colour strip is black.
        assert_eq!(h.led(1, 0), Color::BLACK);
    }

    #[test]
    fn settings_round_trip_with_the_cpp_keys() {
        let mut v = AudioVisualizer::default();
        v.load(&json!({
            "BackgroundBrightness": 150, "BackgroundMode": 99, "ForegroundMode": 3,
            "SingleColorMode": 2, "AnimationSpeed": 12.345, "ReactiveBackground": true,
            "SilentBackground": true, "BackgroundTimeout": 30.0
        }));
        assert_eq!(
            (v.bkgd_bright, v.bkgd_mode, v.frgd_mode, v.single_color_mode),
            (100, -1, 3, 2)
        );
        assert!((v.anim_speed - 12.35).abs() < 1e-5);
        assert!(
            v.silent_bkgd && !v.reactive_bkgd,
            "silent unchecks reactive"
        );
        assert!((v.background_timeout - 30.0).abs() < f32::EPSILON);
        let saved = v.save();
        assert_eq!(saved["BackgroundMode"], -1);
        assert_eq!(saved["SilentBackground"], true);
    }

    #[test]
    fn silence_times_out_into_the_background_fade() {
        let mut v = AudioVisualizer {
            background_timeout: 2.0,
            ..AudioVisualizer::default()
        };
        // 60 / 60 per frame: after 3 silent frames the timer passed the timeout.
        let b = (0..3).map(|_| v.brightness(60)).last().unwrap();
        assert!((v.background_timer - 3.0).abs() < f32::EPSILON);
        assert!((b - 0.25).abs() < f32::EPSILON, "(3 - 2) / (2 * 2)");
        for _ in 0..10 {
            v.brightness(60);
        }
        assert!(
            (v.background_timer - 6.0).abs() < f32::EPSILON,
            "capped at 3x"
        );
    }
}
