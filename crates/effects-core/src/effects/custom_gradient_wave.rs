//! Custom Gradient Wave: a user-defined (or preset) gradient scrolling horizontally,
//! vertically or radially.

use super::common::{
    colors_item, colors_json, combo, event_colors, event_slider, get, get_clamped, json_colors,
    picker_colors, slider,
};
use crate::color::{Color, to_hex};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::qt_gradient::linear_row;
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Canvas, Event, Image, Item, Update};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Create your own gradient wave or use predefined color set",
    reversible: true,
    supports_random: false,
    min_speed: 1,
    max_speed: 200,
    has_custom_settings: true,
    ..EffectInfo::new(
        "CustomGradientWave",
        "Custom Gradient Wave",
        Category::Rainbow,
    )
};

/// `HEXCOLOR(0xRRGGBB)`.
#[allow(clippy::cast_possible_truncation)] // byte extraction
const fn hex(rgb: u32) -> Color {
    Color::new((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// The presets, in the C++ order.
// `HEXCOLOR` values as `0xRR_GGBB`.
const PRESETS: [(&str, &[u32]); 12] = [
    (
        "Unicorn Vomit",
        &[
            0xff_0000, 0xff_00e6, 0x00_00ff, 0x00_b3ff, 0x00_ff51, 0xea_ff00, 0xff_b300, 0xff_0000,
        ],
    ),
    (
        "Borealis",
        &[
            0x14_e81e, 0x00_ea8d, 0x01_7ed5, 0xb5_3dff, 0x8d_00c4, 0x14_e81e,
        ],
    ),
    (
        "Ocean",
        &[0x00_007f, 0x00_00ff, 0x00_ffff, 0x00_aaff, 0x00_007f],
    ),
    ("Pink/Blue", &[0xfe_00c5, 0x00_c5ff, 0x00_c5ff, 0xfe_00c5]),
    ("Pink/Gold", &[0xfe_e000, 0xfe_00fe, 0xfe_00fe, 0xfe_e000]),
    ("Pulse", &[0xff_5500, 0, 0, 0, 0xff_5500]),
    (
        "Purple/Orange",
        &[
            0xff_2100, 0xaa_00ff, 0xaa_00ff, 0xff_2100, 0xff_2100, 0xff_2100,
        ],
    ),
    (
        "LightBlue/Purple",
        &[0x03_fffa, 0x55_007f, 0x55_007f, 0x03_fffa],
    ),
    (
        "Police Beacon",
        &[0xff_0000, 0x00_00ff, 0x00_00ff, 0xff_0000, 0xff_0000],
    ),
    (
        "Seabed",
        &[0x00_ff00, 0x00_32ff, 0x00_32ff, 0x00_ff00, 0x00_ff00],
    ),
    (
        "Sunset",
        &[
            0xff_2100, 0xab_006d, 0xc0_1c52, 0xd5_3737, 0xea_531b, 0xff_6e00, 0xff_0000, 0xff_2100,
        ],
    ),
    (
        "Vaporwave",
        &[
            0xff_71ce, 0xb9_67ff, 0x01_cdfe, 0x05_ffa1, 0xff_fb96, 0xff_71ce,
        ],
    ),
];

const DIRECTIONS: [&str; 4] = ["Horizontal", "Vertical", "Radial out", "Radial in"];

/// Sliders: id, label, minimum, maximum.
const SLIDERS: [(&str, &str, i64, i64); 3] = [
    ("height", "Height", 0, 100),
    ("width", "Width", 0, 100),
    ("spread", "Spread", 0, 100),
];

fn preset_colors(index: usize) -> Vec<Color> {
    PRESETS[index].1.iter().map(|c| hex(*c)).collect()
}

/// Custom Gradient Wave.
#[derive(Debug)]
pub struct CustomGradientWave {
    progress: f64,
    colors: Vec<Color>,
    gradient: Vec<Color>,
    /// The preview needs redrawing (sent through `canvas` on the next frame)
    gradient_dirty: bool,
    spread: i32,
    /// 0–3, or −1 after an out-of-range index (draws the gradient's first pixel)
    direction: i32,
    height: i32,
    width: i32,
}

impl Default for CustomGradientWave {
    fn default() -> Self {
        let mut s = Self {
            progress: 0.0,
            colors: Vec::new(),
            gradient: Vec::new(),
            gradient_dirty: true,
            spread: 100,
            direction: 0,
            height: 50,
            width: 50,
        };
        s.set_colors(preset_colors(0));
        s
    }
}

impl CustomGradientWave {
    /// `ColorsPicker::SetColors` + `GenerateGradient`: stops every `1 / (n - 1)`, accumulated
    /// in float (a last stop past 1 is dropped by Qt).
    #[allow(clippy::cast_precision_loss)] // colour counts
    fn set_colors(&mut self, colors: Vec<Color>) {
        self.colors = picker_colors(colors);
        let increment = 1.0 / (self.colors.len() - 1) as f32;
        let mut start = 0.0_f32;
        let stops: Vec<(f64, Color)> = self
            .colors
            .iter()
            .map(|c| {
                let stop = (f64::from(start), *c);
                start += increment;
                stop
            })
            .collect();
        self.gradient = linear_row(&stops, 100);
        self.gradient_dirty = true;
    }

    fn gradient_image(&self) -> Image {
        Image::from_colors(100, 1, &self.gradient)
    }

    /// The preset matching the colours, else "Custom" (`SyncPresetSelection`).
    fn preset_index(&self) -> usize {
        (0..PRESETS.len())
            .find(|&i| preset_colors(i) == self.colors)
            .unwrap_or(PRESETS.len())
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ float maths
    fn color(&self, x: f32, y: f32, w: f32, h: f32) -> Color {
        let spread = self.spread as f32 / 100.0;
        let cy = (f64::from(h - 1.0) * (0.01 * f64::from(self.height))) as f32;
        let cx = (f64::from(w - 1.0) * (0.01 * f64::from(self.width))) as f32;
        let distance = || (f64::from(x - cx).powf(2.0) + f64::from(y - cy).powf(2.0)).sqrt() as f32;
        let mut pos: f32 = match self.direction {
            0 => (f64::from(spread * x / w) + self.progress) as f32,
            1 => (f64::from(spread * y / h) + self.progress) as f32,
            3 => (f64::from(spread * distance() / w) + self.progress).abs() as f32,
            2 => (f64::from(spread * distance() / w) - self.progress).abs() as f32,
            _ => 0.0,
        };
        // i -= (long) i
        pos -= pos.trunc();
        let px = (100.0 * f64::from(pos)) as i32;
        self.gradient[usize::try_from(px.clamp(0, 99)).unwrap_or(0)]
    }

    fn slider_value(&self, id: &str) -> i32 {
        match id {
            "height" => self.height,
            "width" => self.width,
            _ => self.spread,
        }
    }

    fn set_slider(&mut self, id: &str, v: i32) {
        match id {
            "height" => self.height = v,
            "width" => self.width = v,
            "spread" => self.spread = v,
            _ => {}
        }
    }
}

impl Effect for CustomGradientWave {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 25;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let n = zone.leds();
                for led in 0..n {
                    let x = if reverse { n - led - 1 } else { led };
                    zone.set_led(led, self.color(cpp::f(x), 0.0, cpp::f(n), 1.0));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    let x = if reverse { cols - col - 1 } else { col };
                    for row in 0..rows {
                        let c = self.color(cpp::f(x), cpp::f(row), cpp::f(cols), cpp::f(rows));
                        zone.set_cell(col, row, c);
                    }
                }
            }
        }
        self.progress += 0.01 * f64::from(b.speed) / f64::from(b.fps_f32());
    }

    fn canvas(&mut self) -> Option<(&'static str, Image)> {
        if self.gradient_dirty {
            self.gradient_dirty = false;
            return Some(("gradient", self.gradient_image()));
        }
        None
    }

    fn save(&self) -> Value {
        json!({
            "colors": colors_json(&self.colors),
            "spread": self.spread,
            "direction": self.direction,
            "height": self.height,
            "width": self.width,
        })
    }

    fn load(&mut self, settings: &Value) {
        if let Some(colors) = settings.get("colors").and_then(json_colors) {
            self.set_colors(colors);
        }
        if let Some(v) = get::<i64>(settings, "direction") {
            // QComboBox::setCurrentIndex with an invalid index selects nothing (-1).
            self.direction = i32::try_from(v)
                .ok()
                .filter(|d| (0..4).contains(d))
                .unwrap_or(-1);
        }
        for (id, _, min, max) in SLIDERS {
            if let Some(v) = get_clamped(settings, id, min, max) {
                self.set_slider(id, v);
            }
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let mut presets: Vec<&str> = PRESETS.iter().map(|p| p.0).collect();
        presets.push("Custom");
        let mut items = vec![
            colors_item(ids.id("colors"), "Colors", &self.colors),
            // The `gradient` label showing the 100 x 1 gradient image.
            Item::Canvas(Canvas {
                id: ids.id("gradient"),
                width: 0,
                height: 20,
                scale: true,
                fill: true,
                ..Canvas::default()
            }),
            combo(ids.id("preset"), "Preset", &presets, self.preset_index()),
            combo(
                ids.id("direction"),
                "Direction",
                &DIRECTIONS,
                usize::try_from(self.direction).unwrap_or(0),
            ),
        ];
        items.extend(SLIDERS.iter().map(|&(id, label, min, max)| {
            slider(ids.id(id), label, self.slider_value(id).into(), min, max)
        }));
        items
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        match event.id.as_str() {
            "colors" => {
                self.set_colors(event_colors(event.value.as_ref()));
                // SyncPresetSelection
                ui.update(Update::value("preset", self.preset_index()));
                ui.show_image("gradient", &self.gradient_image());
            }
            "preset" => {
                if let Some(i) = event_slider::<usize>(event, 0, 12)
                    && i < PRESETS.len()
                {
                    self.set_colors(preset_colors(i));
                    let hex: Vec<String> = self.colors.iter().map(|c| to_hex(*c)).collect();
                    ui.update(Update::value("colors", hex));
                    ui.show_image("gradient", &self.gradient_image());
                }
            }
            "direction" => self.direction = event_slider(event, 0, 3).unwrap_or(self.direction),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_and_custom_colours() {
        let mut e = CustomGradientWave::default();
        assert_eq!(e.preset_index(), 0);
        assert_eq!(e.colors[1], Color::new(0xff, 0x00, 0xe6));
        e.load(&json!({"colors": [255, 65280]}));
        assert_eq!(e.preset_index(), PRESETS.len(), "custom");
        assert_eq!(e.save()["colors"], json!([255, 65280]));
        e.load(&json!({"direction": 9}));
        assert_eq!(e.save()["direction"], -1);
    }
}
