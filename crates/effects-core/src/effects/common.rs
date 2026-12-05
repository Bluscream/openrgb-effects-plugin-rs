//! Patterns shared by many effects and the JSON helpers for their custom settings.

use crate::color::Color;
use crate::zone::Zone;
use openrgb_plugin_core::ui::{ColorList, ColorPick, Combo, Item, Slider};
use serde_json::Value;

/// The most common drawing pattern: a line gets `f(position, length)` per LED, a matrix the
/// same per column. With `reverse`, positions count from the other end.
pub fn paint_columns(zone: &mut Zone<'_>, reverse: bool, mut f: impl FnMut(usize, usize) -> Color) {
    if zone.shape.is_linear() {
        let n = zone.leds();
        for led in 0..n {
            let c = f(if reverse { n - led - 1 } else { led }, n);
            zone.set_led(led, c);
        }
    } else if zone.shape.is_matrix() {
        let (cols, rows) = (zone.shape.width, zone.shape.height);
        for col in 0..cols {
            let c = f(if reverse { cols - col - 1 } else { col }, cols);
            for row in 0..rows {
                zone.set_cell(col, row, c);
            }
        }
    }
}

/// A colour stored as OpenRGB's packed `RGBColor` number.
#[must_use]
pub fn color_json(c: Color) -> Value {
    Value::from(c.to_openrgb())
}

/// Reads a packed `RGBColor` number.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // RGBColor is 32-bit
pub fn json_color(v: &Value) -> Option<Color> {
    v.as_u64().map(|n| Color::from_openrgb(n as u32))
}

/// A list of packed colours.
#[must_use]
pub fn colors_json(colors: &[Color]) -> Value {
    Value::from(colors.iter().map(|c| c.to_openrgb()).collect::<Vec<_>>())
}

/// Reads a list of packed colours (non-numbers are skipped).
#[must_use]
pub fn json_colors(v: &Value) -> Option<Vec<Color>> {
    v.as_array()
        .map(|a| a.iter().filter_map(json_color).collect())
}

/// Reads `key` from a settings object as `T`.
pub fn get<T: serde::de::DeserializeOwned>(settings: &Value, key: &str) -> Option<T> {
    settings
        .get(key)
        .and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// Sets `*target` from `settings[key]` when present and of the right type.
pub fn load<T: serde::de::DeserializeOwned>(settings: &Value, key: &str, target: &mut T) {
    if let Some(v) = get(settings, key) {
        *target = v;
    }
}

/// Reads an integer `key` clamped into a slider range, as `slider->setValue(settings[key])`.
pub fn get_clamped<T: TryFrom<i64>>(settings: &Value, key: &str, min: i64, max: i64) -> Option<T> {
    get::<i64>(settings, key).and_then(|v| T::try_from(v.clamp(min, max)).ok())
}

/// A slider item.
#[must_use]
pub fn slider(id: String, label: &str, value: i64, min: i64, max: i64) -> Item {
    Item::Slider(Slider {
        id,
        label: label.to_owned(),
        value,
        min,
        max,
        ..Slider::default()
    })
}

/// A checkbox item.
#[must_use]
pub fn check(id: String, label: &str, value: bool) -> Item {
    Item::Check {
        id,
        label: label.to_owned(),
        value,
        tooltip: String::new(),
    }
}

/// A slider value from a "changed" event, clamped into the slider's range like `setValue`.
#[must_use]
pub fn event_slider<T: TryFrom<i64>>(
    event: &openrgb_plugin_core::ui::Event,
    min: i64,
    max: i64,
) -> Option<T> {
    event
        .value_int()
        .and_then(|v| T::try_from(v.clamp(min, max)).ok())
}

/// A colour button item.
#[must_use]
pub fn color_item(id: String, label: &str, value: Color) -> Item {
    Item::Color(ColorPick {
        id,
        label: label.to_owned(),
        value: crate::color::to_hex(value),
        tooltip: String::new(),
    })
}

/// The C++ `ColorsPicker`: a count from 1 to 100 and that many colours.
#[must_use]
pub fn colors_item(id: String, label: &str, value: &[Color]) -> Item {
    Item::Colors(ColorList {
        id,
        label: label.to_owned(),
        value: value.iter().map(|c| crate::color::to_hex(*c)).collect(),
        min: 1,
        max: 100,
        tooltip: String::new(),
    })
}

/// A drop-down item.
#[must_use]
pub fn combo(id: String, label: &str, options: &[&str], value: usize) -> Item {
    Item::Combo(Combo {
        id,
        label: label.to_owned(),
        options: options.iter().map(|o| (*o).to_owned()).collect(),
        value: i64::try_from(value).unwrap_or(0),
        tooltip: String::new(),
    })
}

/// Colours of a "changed" event of a colours item (at least one, like `ColorsPicker`).
#[must_use]
pub fn event_colors(value: Option<&Value>) -> Vec<Color> {
    let colors: Vec<Color> = value
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(crate::color::from_hex)
                .collect()
        })
        .unwrap_or_default();
    if colors.is_empty() {
        vec![Color::BLACK]
    } else {
        colors
    }
}

/// Colour of a "changed" event of a colour item.
#[must_use]
pub fn event_color(value: Option<&Value>) -> Option<Color> {
    value.and_then(Value::as_str).map(crate::color::from_hex)
}

/// `ColorsPicker::SetColors`: at least one entry, at most 100.
#[must_use]
pub fn picker_colors(mut colors: Vec<Color>) -> Vec<Color> {
    if colors.is_empty() {
        colors.push(Color::BLACK);
    }
    colors.truncate(100);
    colors
}
