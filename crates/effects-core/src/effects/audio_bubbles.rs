//! Audio Bubbles: loud frequencies spawn expanding rings coloured by a gradient.

use super::audio_common::number_clamped;
use super::common::{colors_item, colors_json, event_colors, json_colors, picker_colors, slider};
use crate::audio::AudioClient;
use crate::color::{BlendFn, Color, hsv2rgb, rgb2hsv, to_hex, u8_from_f64};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::i18n::tr;
use crate::info::{Category, EffectInfo};
use crate::qt_gradient::linear_row;
use crate::services::Services;
use crate::zone::Zone;
use openrgb_plugin_core::ui::{Canvas, Combo, Event, Image, Item, Update};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Bloop bloop",
    supports_random: false,
    has_custom_settings: true,
    ..EffectInfo::new("AudioBubbles", "Audio Bubbles", Category::Audio)
};

const SPAWN_MODES: [&str; 4] = ["Random XY", "Random X", "Random Y", "Center"];

/// `HEXCOLOR(0xRRGGBB)`.
#[allow(clippy::cast_possible_truncation)] // byte extraction
const fn hex(v: u32) -> Color {
    Color::new((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// The gradient presets (name, colours), written like the C++ `HEXCOLOR` lists.
#[allow(clippy::unreadable_literal)]
static PRESETS: &[(&str, &[Color])] = &[
    (
        "Unicorn Vomit",
        &[
            hex(0xff0000),
            hex(0xff00e6),
            hex(0x0000ff),
            hex(0x00b3ff),
            hex(0x00ff51),
            hex(0xeaff00),
            hex(0xffb300),
            hex(0xff0000),
        ],
    ),
    (
        "Borealis",
        &[
            hex(0x14e81e),
            hex(0x00ea8d),
            hex(0x017ed5),
            hex(0xb53dff),
            hex(0x8d00c4),
            hex(0x14e81e),
        ],
    ),
    (
        "Ocean",
        &[
            hex(0x00007f),
            hex(0x0000ff),
            hex(0x00ffff),
            hex(0x00aaff),
            hex(0x00007f),
        ],
    ),
    (
        "Pink/Blue",
        &[hex(0xfe00c5), hex(0x00c5ff), hex(0x00c5ff), hex(0xfe00c5)],
    ),
    (
        "Pink/Gold",
        &[hex(0xfee000), hex(0xfe00fe), hex(0xfe00fe), hex(0xfee000)],
    ),
    (
        "Pulse",
        &[
            hex(0xff5500),
            hex(0x000000),
            hex(0x000000),
            hex(0x000000),
            hex(0xff5500),
        ],
    ),
    (
        "Purple/Orange",
        &[
            hex(0xff2100),
            hex(0xaa00ff),
            hex(0xaa00ff),
            hex(0xff2100),
            hex(0xff2100),
            hex(0xff2100),
        ],
    ),
    (
        "LightBlue/Purple",
        &[hex(0x03fffa), hex(0x55007f), hex(0x55007f), hex(0x03fffa)],
    ),
    (
        "Police Beacon",
        &[
            hex(0xff0000),
            hex(0x0000ff),
            hex(0x0000ff),
            hex(0xff0000),
            hex(0xff0000),
        ],
    ),
    (
        "Seabed",
        &[
            hex(0x00ff00),
            hex(0x0032ff),
            hex(0x0032ff),
            hex(0x00ff00),
            hex(0x00ff00),
        ],
    ),
    (
        "Sunset",
        &[
            hex(0xff2100),
            hex(0xab006d),
            hex(0xc01c52),
            hex(0xd53737),
            hex(0xea531b),
            hex(0xff6e00),
            hex(0xff0000),
            hex(0xff2100),
        ],
    ),
    (
        "Vaporwave",
        &[
            hex(0xFF71CE),
            hex(0xB967FF),
            hex(0x01CDFE),
            hex(0x05FFA1),
            hex(0xFFFB96),
            hex(0xFF71CE),
        ],
    ),
];

/// One ring.
#[derive(Debug, Clone, Copy)]
struct Bubble {
    freq_id: u32,
    amp: f64,
    center: (f64, f64),
    progress: f64,
    speed: f64,
}

/// Audio Bubbles.
#[derive(Debug)]
pub struct AudioBubbles {
    audio: AudioClient,
    bubbles: Vec<Bubble>,
    colors: Vec<Color>,
    gradient: Vec<Color>,
    gradient_dirty: bool,
    graph: Option<Image>,
    spawn_mode: i32,
    trigger: u32,
    max_bubbles: u32,
    speed_mult: u32,
    max_expansion: u32,
    bubbles_thickness: u32,
}

impl Default for AudioBubbles {
    fn default() -> Self {
        let colors = PRESETS[0].1.to_vec();
        let gradient = gradient(&colors);
        Self {
            audio: AudioClient::new(),
            bubbles: Vec::new(),
            colors,
            gradient,
            gradient_dirty: true,
            graph: None,
            spawn_mode: 0,
            trigger: 30,
            max_bubbles: 8,
            // The .ui shows 50, but setupUi sets it before the slots are connected: the
            // effect runs with the member's default.
            speed_mult: 1,
            max_expansion: 100,
            bubbles_thickness: 10,
        }
    }
}

/// `GenerateGradient`: stops every `1 / (n - 1)`, accumulated in float.
fn gradient(colors: &[Color]) -> Vec<Color> {
    #[allow(clippy::cast_precision_loss)] // colour counts
    let step = 1.0f32 / (colors.len() as f32 - 1.0);
    let mut start = 0.0f32;
    let mut stops = Vec::with_capacity(colors.len());
    for c in colors {
        stops.push((f64::from(start), *c));
        start += step;
    }
    linear_row(&stops, 256)
}

impl AudioBubbles {
    fn set_colors(&mut self, colors: Vec<Color>) {
        self.colors = picker_colors(colors);
        self.gradient = gradient(&self.colors);
        self.gradient_dirty = true;
    }

    /// `SyncPresetSelection`: the preset with these colours, else "Custom".
    fn preset_index(&self) -> usize {
        PRESETS
            .iter()
            .position(|(_, c)| *c == self.colors.as_slice())
            .unwrap_or(PRESETS.len())
    }

    /// The 256 x 100 spectrum graph in the gradient's colours, with the trigger line.
    #[allow(clippy::cast_precision_loss)] // y < 100
    fn graph(&self) -> Image {
        let fltr = &self.audio.data().fft_fltr;
        let mut pixels = vec![Color::BLACK; 256 * 100];
        let trigger_row = usize::try_from(100u32.saturating_sub(self.trigger))
            .unwrap_or(0)
            .min(99);
        for (i, v) in fltr.iter().enumerate() {
            let value = v * 100.0;
            for y in 0..100usize {
                if value > y as f32 || y == 0 {
                    pixels[(99 - y) * 256 + i] = self.gradient[i];
                }
            }
            pixels[trigger_row * 256 + i] = Color::new(255, 255, 255);
        }
        Image::from_colors(256, 100, &pixels)
    }

    /// `GetColor(x, y, w, h)`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ conversions
    fn color(&self, x: i32, y: i32, w: i32, h: i32) -> Color {
        let mut pixel = Color::BLACK;
        for b in &self.bubbles {
            let dx = f64::from(w) * b.center.0 - f64::from(x);
            let dy = f64::from(h) * b.center.1 - f64::from(y);
            let distance = (dx.powi(2) + dy.powi(2)).sqrt();
            let shallow =
                (distance - b.progress).abs() / (0.1 * f64::from(self.bubbles_thickness) * b.amp);
            let value = cpp::min(255.0, 255.0 * (1.0 / shallow.powf(3.0))) as i64 as u32;
            let progress = cpp::min(1.0, b.progress / (f64::from(self.max_expansion) * b.amp));
            if value > 0 && progress > 0.0 {
                let mut hsv = rgb2hsv(self.gradient[b.freq_id as usize % 256]);
                hsv.value = u8_from_f64(f64::from(value) * (1.0 - progress).powf(0.5));
                pixel = BlendFn::Screen.apply(pixel, hsv2rgb(&hsv));
            }
        }
        pixel
    }

    /// `TriggerBubbles`: the loudest frequencies above the trigger spawn rings.
    fn trigger(&mut self, rng: &mut fastrand::Rng) {
        #[allow(clippy::cast_possible_truncation)]
        let trigger_value = (0.01 * f64::from(self.trigger)) as f32;
        let step = self.audio.settings.avg_size.max(1) as usize;
        let fltr = &self.audio.data().fft_fltr;
        let mut loud: Vec<(f32, u32)> = (0..256u32)
            .step_by(step)
            .map(|i| (fltr[i as usize], i))
            .filter(|(amp, _)| *amp >= trigger_value)
            .collect();
        // std::sort is not stable; a stable sort keeps equal amplitudes in frequency order.
        loud.sort_by(|l, r| r.0.partial_cmp(&l.0).unwrap_or(std::cmp::Ordering::Equal));
        let occupied: Vec<u32> = self.bubbles.iter().map(|b| b.freq_id).collect();
        for (amp, idx) in loud {
            if self.bubbles.len() >= self.max_bubbles as usize {
                break;
            }
            if !occupied.contains(&idx) {
                self.spawn(rng, idx, f64::from(amp));
            }
        }
    }

    /// `InitBubble`.
    fn spawn(&mut self, rng: &mut fastrand::Rng, idx: u32, amp: f64) {
        let amp = amp.clamp(0.2, 0.8);
        // ((double)rand() / RAND_MAX - 1) * (-1); rounding is symmetric, so 1 - r is exact.
        let mut r = || 1.0 - f64::from(cpp::rand(rng)) / 32767.0;
        let along = 1.0 - f64::from(idx) / 256.0;
        let center = match self.spawn_mode {
            0 => (r(), r()),
            1 => (r(), along),
            2 => (f64::from(idx) / 256.0, r()),
            _ => (0.5, 0.5),
        };
        self.bubbles.push(Bubble {
            freq_id: idx,
            amp,
            center,
            progress: 0.0,
            speed: 1.0 / amp,
        });
    }

    fn combo(ids: &Ids, id: &str, label: &str, options: Vec<String>, value: usize) -> Item {
        Item::Combo(Combo {
            id: ids.id(id),
            label: tr(INFO.class_name, label),
            options,
            value: i64::try_from(value).unwrap_or(-1),
            tooltip: String::new(),
        })
    }
}

/// Index or count as `i32` (zones are far smaller).
fn int(v: usize) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

impl Effect for AudioBubbles {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let fps = ctx.base.fps;
        self.audio.process(fps, ctx.services);
        self.graph = Some(self.graph());
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let leds = zone.leds();
                for led in 0..leds {
                    zone.set_led(led, self.color(int(led), 0, int(leds), 1));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    for row in 0..rows {
                        let c = self.color(int(col), int(row), int(cols), int(rows));
                        zone.set_cell(col, row, c);
                    }
                }
            }
        }
        let fps_f = f64::from(ctx.base.fps_f32());
        for b in &mut self.bubbles {
            b.progress += 0.1 * f64::from(self.speed_mult) * b.speed / fps_f;
        }
        self.trigger(ctx.rng);
        let max_expansion = f64::from(self.max_expansion);
        self.bubbles.retain(|b| b.progress < max_expansion * b.amp);
    }

    fn state_changed(&mut self, running: bool, services: &Services) {
        self.audio.state_changed(running, services);
    }

    fn ui_updates(&mut self) -> Vec<Update> {
        self.audio.ui_updates()
    }

    fn canvas(&mut self) -> Option<(&'static str, Image)> {
        if self.gradient_dirty {
            self.gradient_dirty = false;
            return Some(("gradient", Image::from_colors(256, 1, &self.gradient)));
        }
        self.graph.take().map(|g| ("preview", g))
    }

    fn save(&self) -> Value {
        json!({
            "colors": colors_json(&self.colors),
            "trigger": self.trigger,
            "max_bubbles": self.max_bubbles,
            "speed_mult": self.speed_mult,
            "max_expansion": self.max_expansion,
            "bubbles_thickness": self.bubbles_thickness,
            "audio_settings": self.audio.save(),
            "spawnMode": self.spawn_mode,
        })
    }

    fn load(&mut self, s: &Value) {
        let set = |key: &str, min: i16, max: i16, target: &mut u32| {
            if let Some(v) = number_clamped(s, key, min, max) {
                *target = u32::try_from(v).unwrap_or(0);
            }
        };
        // The C++ loads "trigger" into the max bubbles slider; the trigger keeps its value.
        set("trigger", 1, 32, &mut self.max_bubbles);
        set("max_bubbles", 1, 32, &mut self.max_bubbles);
        if let Some(v) = s.get("speed_mult").and_then(Value::as_i64) {
            self.speed_mult = u32::try_from(v.clamp(1, 1000)).unwrap_or(1);
        }
        if let Some(v) = s.get("max_expansion").and_then(Value::as_i64) {
            self.max_expansion = u32::try_from(v.clamp(1, 1000)).unwrap_or(1);
        }
        set("bubbles_thickness", 1, 200, &mut self.bubbles_thickness);
        if let Some(c) = s.get("colors").and_then(json_colors) {
            self.set_colors(c);
        }
        if let Some(v) = number_clamped(s, "spawnMode", -1, 4) {
            self.spawn_mode = if v < 4 { v.into() } else { -1 };
        }
        self.audio.load(s);
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let c = INFO.class_name;
        let t = |s: &str| tr(c, s);
        let mut presets: Vec<String> = PRESETS.iter().map(|(n, _)| t(n)).collect();
        presets.push(t("Custom"));
        let spawn = usize::try_from(self.spawn_mode).unwrap_or(usize::MAX);
        vec![
            AudioClient::button(ids, c),
            colors_item(ids.id("colorsPicker"), "", &self.colors),
            Item::Canvas(Canvas {
                id: ids.id("preview"),
                width: 0,
                height: 100,
                scale: true,
                fill: true,
                ..Canvas::default()
            }),
            Item::Canvas(Canvas {
                id: ids.id("gradient"),
                width: 0,
                height: 20,
                scale: true,
                fill: true,
                ..Canvas::default()
            }),
            Self::combo(ids, "preset", "Preset", presets, self.preset_index()),
            Self::combo(
                ids,
                "spawnMode",
                "Bubbles spawn",
                SPAWN_MODES.iter().map(|m| t(m)).collect(),
                spawn,
            ),
            slider(
                ids.id("trigger"),
                &t("Volume trigger"),
                self.trigger.into(),
                1,
                100,
            ),
            slider(
                ids.id("max_bubbles"),
                &t("Max bubbles"),
                self.max_bubbles.into(),
                1,
                32,
            ),
            slider(
                ids.id("max_expansion"),
                &t("Max expansion"),
                self.max_expansion.into(),
                1,
                1000,
            ),
            slider(
                ids.id("bubbles_thickness"),
                &t("Bubbles thickness"),
                self.bubbles_thickness.into(),
                1,
                200,
            ),
            slider(
                ids.id("speed_mult"),
                &t("Speed"),
                self.speed_mult.into(),
                1,
                1000,
            ),
        ]
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        if self.audio.on_ui(event, ui) {
            return;
        }
        match event.id.as_str() {
            "preset" => {
                if let Some(i) = event.value_int().and_then(|v| usize::try_from(v).ok())
                    && let Some((_, colors)) = PRESETS.get(i)
                {
                    self.set_colors(colors.to_vec());
                    let hex: Vec<String> = self.colors.iter().map(|c| to_hex(*c)).collect();
                    ui.update(Update::value("colorsPicker", hex));
                    ui.show_image("gradient", &Image::from_colors(256, 1, &self.gradient));
                }
            }
            "colorsPicker" => {
                self.set_colors(event_colors(event.value.as_ref()));
                ui.update(Update::value("preset", self.preset_index()));
                ui.show_image("gradient", &Image::from_colors(256, 1, &self.gradient));
            }
            id => {
                let Some(v) = event.value_int() else { return };
                let clamp = |min: i64, max: i64| u32::try_from(v.clamp(min, max)).unwrap_or(0);
                match id {
                    "trigger" => self.trigger = clamp(1, 100),
                    "max_bubbles" => self.max_bubbles = clamp(1, 32),
                    "speed_mult" => self.speed_mult = clamp(1, 1000),
                    "max_expansion" => self.max_expansion = clamp(1, 1000),
                    "bubbles_thickness" => self.bubbles_thickness = clamp(1, 200),
                    "spawnMode" => self.spawn_mode = i32::try_from(v).unwrap_or(-1),
                    _ => {}
                }
            }
        }
    }
}
