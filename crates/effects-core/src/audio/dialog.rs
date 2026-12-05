//! The audio settings dialog (`AudioSettings`): capture device, amplitude, averaging, FFT
//! window, decay, filter constant, normalisation and a 16-band equaliser. Used for the global
//! defaults and by every audio effect for its own settings.

use crate::i18n::tr;
use crate::settings::AudioSettings;
use openrgb_plugin_core::ui::{Combo, Event, Float, Form, Item, Panel, Slider, Update, Window};

const CTX: &str = "AudioSettings";

fn t(text: &str) -> String {
    tr(CTX, text)
}

fn combo(id: String, text: &str, options: Vec<String>, value: i64) -> Item {
    Item::Combo(Combo {
        id,
        label: t(text),
        options,
        value,
        tooltip: String::new(),
    })
}

fn int(id: String, text: &str, value: u32, min: i64, max: i64) -> Item {
    Item::Int {
        id,
        label: t(text),
        value: value.into(),
        min,
        max,
        step: 1,
        suffix: String::new(),
        tooltip: String::new(),
    }
}

fn float(id: String, text: &str, value: f32, max: f64) -> Item {
    Item::Float(Float {
        id,
        label: t(text),
        value: f64::from(value),
        min: 0.0,
        max,
        step: 0.01,
        decimals: 2,
        ..Float::default()
    })
}

fn heading(text: &str) -> Item {
    Item::Label {
        id: String::new(),
        text: format!("<b>{}</b>", t(text)),
    }
}

fn button(id: String, text: &str) -> Item {
    Item::Button { id, label: t(text) }
}

/// Equaliser slider position of a gain (`equalizer[eq] * 100` in float, truncated by
/// `setValue(int)`).
#[allow(clippy::cast_possible_truncation)] // gains are 0..=2
fn eq_value(gain: f32) -> i64 {
    (gain * 100.0) as i64
}

/// The dialog for `s`; item ids start with `prefix`.
#[must_use]
pub fn window(window_id: &str, prefix: &str, s: &AudioSettings, devices: &[String]) -> Window {
    let id = |item: &str| format!("{prefix}{item}");
    let modes = |list: &[&str]| list.iter().map(|m| (*m).to_owned()).collect::<Vec<_>>();
    let eq: Vec<Item> = s
        .equalizer
        .iter()
        .enumerate()
        .map(|(i, g)| {
            Item::Slider(Slider {
                id: id(&format!("eq{i}")),
                value: eq_value(*g),
                max: 200,
                vertical: true,
                ..Slider::default()
            })
        })
        .collect();
    let items = vec![
        heading("Capture settings"),
        Item::Panel(Panel {
            form: true,
            items: vec![
                combo(
                    id("audio_device"),
                    "AudioDevice",
                    devices.to_vec(),
                    s.audio_device.into(),
                ),
                int(id("amplitude"), "Amplitude", s.amplitude, 0, 1_000_000_000),
                combo(
                    id("avg_mode"),
                    "Average mode",
                    modes(&["Binning", "Low Pass"]),
                    s.avg_mode.into(),
                ),
                int(id("avg_size"), "Average size", s.avg_size, 1, 256),
                combo(
                    id("window_mode"),
                    "FFT Window mode",
                    modes(&["None", "Hanning", "Hamming", "Blackman"]),
                    s.window_mode.into(),
                ),
                int(id("decay"), "Decay (% per step)", s.decay, 0, 100),
                float(
                    id("filter_constant"),
                    "Filter constant",
                    s.filter_constant,
                    99.99,
                ),
                float(id("nrml_ofst"), "Normalization offset", s.nrml_ofst, 10.0),
                float(id("nrml_scl"), "Normalization scale", s.nrml_scl, 10.0),
            ],
            ..Panel::default()
        }),
        button(id("defaults"), "Restore default"),
        heading("Equalizer"),
        Item::Panel(Panel {
            id: id("eq"),
            horizontal: true,
            items: eq,
            ..Panel::default()
        }),
        button(id("reset_eq"), "Reset EQ"),
    ];
    Window {
        id: window_id.into(),
        title: "Audio settings".into(),
        modal: false,
        width: 0,
        height: 0,
        form: Form { items },
    }
}

/// What an event of the dialog changed besides plain settings.
#[derive(Debug, Clone, Default)]
pub struct Applied {
    /// Updates the dialog needs (after "Restore default" / "Reset EQ"), ids with the prefix
    pub updates: Vec<Update>,
    /// The normalisation curve must be recomputed (`NormalizationChanged`)
    pub normalization: bool,
    /// The capture device was switched (`AudioDeviceChanged`); the owner applies it
    pub device: Option<i32>,
}

/// Applies an event of the dialog to `s` (`item` is the id without the prefix). The device is
/// not written to `s`: like the C++ dialog, it is reported for the owner to switch.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // spin box values are f64 shown as f32 settings
pub fn apply(s: &mut AudioSettings, prefix: &str, item: &str, event: &Event) -> Applied {
    let int = event.value_int();
    let uint = int.and_then(|v| u32::try_from(v).ok());
    let float = event.value_f64().map(|v| v as f32);
    let mut out = Applied::default();
    let defaults = AudioSettings::default();
    match item {
        "audio_device" => {
            out.device = Some(int.and_then(|v| i32::try_from(v).ok()).unwrap_or(-1));
        }
        "amplitude" => s.amplitude = uint.unwrap_or(s.amplitude),
        "avg_mode" => s.avg_mode = uint.unwrap_or(s.avg_mode),
        "avg_size" => s.avg_size = uint.unwrap_or(s.avg_size).max(1),
        "window_mode" => s.window_mode = uint.unwrap_or(s.window_mode),
        "decay" => s.decay = uint.unwrap_or(s.decay),
        "filter_constant" => s.filter_constant = float.unwrap_or(s.filter_constant),
        "nrml_ofst" => {
            s.nrml_ofst = float.unwrap_or(s.nrml_ofst);
            out.normalization = true;
        }
        "nrml_scl" => {
            s.nrml_scl = float.unwrap_or(s.nrml_scl);
            out.normalization = true;
        }
        "defaults" => {
            // SetSettingsValues(defaults): every capture setting, the device index too (which
            // emits AudioDeviceChanged(-1)); the equaliser stays.
            *s = AudioSettings {
                audio_device: s.audio_device,
                equalizer: s.equalizer,
                ..defaults
            };
            out.device = Some(defaults.audio_device);
            out.normalization = true;
            out.updates = values(prefix, s, defaults.audio_device);
        }
        "reset_eq" => {
            s.equalizer = defaults.equalizer;
            out.updates = values(prefix, s, s.audio_device);
        }
        eq => {
            if let Some(i) = eq.strip_prefix("eq").and_then(|n| n.parse::<usize>().ok())
                && i < 16
                && let Some(v) = int.and_then(|v| i32::try_from(v).ok())
            {
                // value * 0.01, as the C++ slider handler computes it
                s.equalizer[i] = (f64::from(v) * 0.01) as f32;
            }
        }
    }
    out
}

/// Updates that show `s` (with `device` selected) in the dialog.
fn values(prefix: &str, s: &AudioSettings, device: i32) -> Vec<Update> {
    let id = |item: &str| format!("{prefix}{item}");
    let mut out = vec![
        Update::value(id("audio_device"), device),
        Update::value(id("amplitude"), s.amplitude),
        Update::value(id("avg_mode"), s.avg_mode),
        Update::value(id("avg_size"), s.avg_size),
        Update::value(id("window_mode"), s.window_mode),
        Update::value(id("decay"), s.decay),
        Update::value(id("filter_constant"), f64::from(s.filter_constant)),
        Update::value(id("nrml_ofst"), f64::from(s.nrml_ofst)),
        Update::value(id("nrml_scl"), f64::from(s.nrml_scl)),
    ];
    for (i, g) in s.equalizer.iter().enumerate() {
        out.push(Update::value(id(&format!("eq{i}")), eq_value(*g)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn changed(id: &str, value: &serde_json::Value) -> Event {
        serde_json::from_value(json!({"id": id, "event": "changed", "value": value})).unwrap()
    }

    #[test]
    fn events_edit_the_settings() {
        let mut s = AudioSettings::default();
        let _ = apply(&mut s, "p.", "eq3", &changed("p.eq3", &json!(150)));
        assert!((s.equalizer[3] - 1.5).abs() < 1e-6);
        let a = apply(
            &mut s,
            "p.",
            "nrml_scl",
            &changed("p.nrml_scl", &json!(0.25)),
        );
        assert!(a.normalization && (s.nrml_scl - 0.25).abs() < 1e-6);
        let a = apply(
            &mut s,
            "p.",
            "reset_eq",
            &changed("p.reset_eq", &json!(null)),
        );
        assert!((s.equalizer[3] - 1.0).abs() < 1e-6);
        assert_eq!(a.updates.len(), 25);
    }

    #[test]
    fn the_device_is_reported_not_written() {
        let mut s = AudioSettings {
            audio_device: 2,
            amplitude: 5,
            ..AudioSettings::default()
        };
        let a = apply(
            &mut s,
            "",
            "audio_device",
            &changed("audio_device", &json!(1)),
        );
        assert_eq!((a.device, s.audio_device), (Some(1), 2));
        let a = apply(&mut s, "", "defaults", &changed("defaults", &json!(null)));
        assert_eq!((a.device, s.amplitude), (Some(-1), 100));
    }
}
