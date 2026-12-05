//! Hypnotoad: rotating rainbow (or custom gradient) rings around a movable centre.

use super::common::{
    colors_item, colors_json, combo, event_colors, get, json_colors, picker_colors, slider,
};
use crate::color::{Color, Hsv, enlight, hsv2rgb, hue_from_int, u8_from_f64};
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::qt_gradient::linear_row;
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Map, Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "You wont escape this",
    reversible: true,
    supports_random: false,
    min_speed: 1,
    max_speed: 100,
    has_custom_settings: true,
    ..EffectInfo::new("Hypnotoad", "Hypnotoad", Category::Rainbow)
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `unsigned int` behind a combo box
    Combo,
    /// `unsigned int` behind a slider
    Uint,
    /// `float` behind a slider
    Float,
}

/// Settings in the C++ load order: key, kind, widget minimum, maximum, default.
const KEYS: [(&str, Kind, i64, i64, i64); 9] = [
    ("color_mode", Kind::Combo, 0, 1, 0),
    ("animation_speed", Kind::Float, 10, 99, 10),
    ("color_rotation_speed", Kind::Float, 10, 99, 10),
    ("animation_direction", Kind::Combo, 0, 1, 0),
    ("color_rotation_direction", Kind::Combo, 0, 1, 0),
    ("spacing", Kind::Uint, 1, 10, 1),
    ("thickness", Kind::Uint, 1, 10, 1),
    ("cx", Kind::Uint, 0, 100, 50),
    ("cy", Kind::Uint, 0, 100, 50),
];

/// A member and its widget: loading assigns the raw value, then sets the widget, which only
/// reports (and so overwrites the member) when its clamped position changes.
#[derive(Debug, Clone, Copy)]
struct Setting {
    /// The member (`unsigned int` values are kept as their unsigned value)
    value: f64,
    widget: i64,
}

/// Hypnotoad.
#[derive(Debug)]
pub struct Hypnotoad {
    progress: f64,
    colors: Vec<Color>,
    gradient: Vec<Color>,
    /// Indexed like [`KEYS`]
    settings: [Setting; 9],
}

impl Default for Hypnotoad {
    fn default() -> Self {
        let mut s = Self {
            progress: 1000.0,
            colors: Vec::new(),
            gradient: Vec::new(),
            settings: KEYS.map(|(.., default)| Setting {
                #[allow(clippy::cast_precision_loss)] // small defaults
                value: default as f64,
                widget: default,
            }),
        };
        s.set_colors(vec![Color::BLACK]);
        s
    }
}

/// C++ conversion of a JSON number to `unsigned int` (truncate, wrap).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn to_unsigned(v: f64) -> u32 {
    v as i64 as u32
}

impl Hypnotoad {
    fn get(&self, key: &str) -> f64 {
        KEYS.iter()
            .position(|k| k.0 == key)
            .map_or(0.0, |i| self.settings[i].value)
    }

    fn uint(&self, key: &str) -> u32 {
        to_unsigned(self.get(key))
    }

    /// `slider->setValue` / `combo->setCurrentIndex` with the member's value.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // int(member)
    fn sync_widget(&mut self, i: usize) {
        let (_, kind, min, max, _) = KEYS[i];
        let s = &mut self.settings[i];
        let requested = if kind == Kind::Float {
            s.value as i32
        } else {
            to_unsigned(s.value).cast_signed()
        };
        let requested = i64::from(requested);
        let v = if kind == Kind::Combo {
            // An invalid index selects nothing (-1).
            if (min..=max).contains(&requested) {
                requested
            } else {
                -1
            }
        } else {
            requested.clamp(min, max)
        };
        if v != s.widget {
            s.widget = v;
            s.value = if kind == Kind::Float {
                v as f64
            } else {
                f64::from(to_unsigned(v as f64))
            };
        }
    }

    /// `GenerateGradient` (stops every `1 / (n - 1)` in float, as Custom Gradient Wave).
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
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // C++ conversions
    fn color(&self, x: u32, y: u32, cx: f32, cy: f32, reverse: bool) -> Color {
        let rev = if reverse { -1.0 } else { 1.0 };
        let animation_speed = self.get("animation_speed") as f32;
        let rotation_speed = self.get("color_rotation_speed") as f32;
        let animation_dir = if self.uint("animation_direction") == 0 {
            1.0
        } else {
            -1.0
        };
        let rotation_dir = if self.uint("color_rotation_direction") == 0 {
            -1.0
        } else {
            1.0
        };
        let animation_mult = (0.01 * rev * f64::from(animation_speed) * animation_dir) as f32;
        let color_mult = (0.01 * rev * f64::from(rotation_speed) * rotation_dir) as f32;
        let (dy, dx) = (y as f32 - cy, x as f32 - cx);
        let angle = f64::from(dy.atan2(dx) * 180.0) / crate::cpp::pi::PI11;
        let distance =
            (f64::from(cx - x as f32).powf(2.0) + f64::from(cy - y as f32).powf(2.0)).sqrt();
        let spacing = self.uint("spacing") as f32;
        let value = (f64::from(animation_mult) * distance / (0.1 * f64::from(spacing))
            + self.progress)
            .cos() as f32;
        let exponent = f64::from(11_u32.wrapping_sub(self.uint("thickness")));
        let level = (f64::from(value + 1.0) * 0.5).powf(exponent);
        let turn =
            angle + distance + self.progress * f64::from(color_mult) * f64::from(rotation_speed);
        let hue = ((turn as i32) % 360).abs();
        match self.uint("color_mode") {
            0 => hsv2rgb(&Hsv {
                hue: hue_from_int(hue),
                saturation: 255,
                value: u8_from_f64(level * 255.0),
            }),
            1 => {
                let v = (f64::from(hue) / 360.0) as f32;
                let px = (f64::from(v) * 100.0) as i32;
                let c = self.gradient[usize::try_from(px.clamp(0, 99)).unwrap_or(0)];
                enlight(c, level)
            }
            _ => Color::BLACK,
        }
    }
}

impl Effect for Hypnotoad {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 50;
    }

    #[allow(clippy::cast_precision_loss)] // (width - 1) * mult in float
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        let cxm = self.uint("cx") as f32 / 100.0;
        let cym = self.uint("cy") as f32 / 100.0;
        let u = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
        for zone in zones.iter_mut() {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let width = u(zone.leds());
                let cx = width.wrapping_sub(1) as f32 * cxm;
                // The C++ uses height (1), not height - 1, here.
                let cy = cym;
                for i in 0..width {
                    zone.set_led(i as usize, self.color(i, 0, cx, cy, reverse));
                }
            } else if zone.shape.is_matrix() {
                let (width, height) = (u(zone.shape.width), u(zone.shape.height));
                let cx = width.wrapping_sub(1) as f32 * cxm;
                let cy = height.wrapping_sub(1) as f32 * cym;
                for h in 0..height {
                    for w in 0..width {
                        let c = self.color(w, h, cx, cy, reverse);
                        zone.set_cell(w as usize, h as usize, c);
                    }
                }
            }
        }
        self.progress += 0.1 * f64::from(b.speed_f32()) / f64::from(b.fps_f32());
    }

    #[allow(clippy::cast_possible_truncation)] // float members
    fn save(&self) -> Value {
        let mut map = Map::new();
        for (setting, (key, kind, ..)) in self.settings.iter().zip(KEYS) {
            let v = if kind == Kind::Float {
                json!(setting.value as f32)
            } else {
                json!(to_unsigned(setting.value))
            };
            map.insert(key.into(), v);
        }
        map.insert("colors".into(), colors_json(&self.colors));
        Value::Object(map)
    }

    #[allow(clippy::cast_possible_truncation)] // JSON numbers stored in float members
    fn load(&mut self, settings: &Value) {
        // Raw assignment first, then the widgets in the C++ order.
        for (setting, (key, kind, ..)) in self.settings.iter_mut().zip(KEYS) {
            if let Some(v) = get::<f64>(settings, key) {
                setting.value = if kind == Kind::Float {
                    f64::from(v as f32)
                } else {
                    f64::from(to_unsigned(v))
                };
            }
        }
        if let Some(colors) = settings.get("colors").and_then(json_colors) {
            self.set_colors(colors);
        }
        for i in 0..KEYS.len() {
            self.sync_widget(i);
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let index = |i: usize| usize::try_from(self.settings[i].widget).unwrap_or(0);
        let w = |i: usize| self.settings[i].widget;
        let mut items = vec![combo(
            ids.id("color_mode"),
            "Color mode",
            &["Rainbow", "Custom"],
            index(0),
        )];
        if self.uint("color_mode") == 1 {
            items.push(colors_item(ids.id("colors"), "Colors", &self.colors));
        }
        items.extend([
            slider(
                ids.id("color_rotation_speed"),
                "Rotation speed",
                w(2),
                10,
                99,
            ),
            combo(
                ids.id("color_rotation_direction"),
                "Rotation direction",
                &["Clockwise", "Counter-clockwise"],
                index(4),
            ),
            slider(ids.id("animation_speed"), "Animation speed", w(1), 10, 99),
            combo(
                ids.id("animation_direction"),
                "Animation direction",
                &["To the inside", "To the outside"],
                index(3),
            ),
            slider(ids.id("spacing"), "Spacing", w(5), 1, 10),
            slider(ids.id("thickness"), "Thickness", w(6), 1, 10),
            slider(ids.id("cx"), "X position", w(7), 0, 100),
            slider(ids.id("cy"), "Y position", w(8), 0, 100),
        ]);
        items
    }

    #[allow(clippy::cast_precision_loss)] // widget values are small
    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        if event.id == "colors" {
            self.set_colors(event_colors(event.value.as_ref()));
            return;
        }
        let Some(i) = KEYS.iter().position(|k| k.0 == event.id) else {
            return;
        };
        let Some(v) = event.value_int() else { return };
        let (_, _, min, max, _) = KEYS[i];
        let v = v.clamp(min, max);
        self.settings[i] = Setting {
            value: v as f64,
            widget: v,
        };
        if i == 0 {
            // The colour picker is only shown in custom mode.
            ui.rebuild();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widgets_overwrite_only_when_they_move() {
        let mut h = Hypnotoad::default();
        h.load(&json!({"spacing": 50, "animation_speed": 10.7, "color_mode": 7}));
        // spacing clamps to 10 and the slider moves: 10.
        assert_eq!(h.uint("spacing"), 10);
        // int(10.7) = 10 is where the slider already is: the raw float stays.
        assert!((h.get("animation_speed") - f64::from(10.7_f32)).abs() < 1e-9);
        assert_eq!(
            h.save()["color_mode"],
            json!(u32::MAX),
            "invalid index selects -1"
        );
    }
}
