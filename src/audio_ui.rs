//! The audio settings dialog (`AudioSettings`): capture device, amplitude, averaging, FFT
//! window, decay, filter constant, normalisation and a 16-band equaliser. Used for the global
//! defaults and by every audio effect for its own settings.

use crate::state::State;
use crate::ui::{button, label, row, t};
use effects_core::settings::AudioSettings;
use openrgb_plugin::ui::{Combo, Event, Float, Form, Item, Panel, Slider, Update, Window};

const CTX: &str = "AudioSettings";

/// Window id of the global audio settings.
pub const GLOBAL: &str = "win.audio";

fn combo(id: String, text: &str, options: Vec<String>, value: i64) -> Item {
    Item::Combo(Combo {
        id,
        label: t(CTX, text),
        options,
        value,
        tooltip: String::new(),
    })
}

fn int(id: String, text: &str, value: u32, min: i64, max: i64) -> Item {
    Item::Int {
        id,
        label: t(CTX, text),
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
        label: t(CTX, text),
        value: f64::from(value),
        min: 0.0,
        max,
        step: 0.01,
        decimals: 2,
        ..Float::default()
    })
}

/// The dialog's contents for `s`; item ids start with `prefix`.
pub fn window(window_id: &str, prefix: &str, s: &AudioSettings, devices: &[String]) -> Window {
    let id = |item: &str| format!("{prefix}{item}");
    let modes = |list: &[&str]| list.iter().map(|m| (*m).to_owned()).collect::<Vec<_>>();
    #[allow(clippy::cast_possible_truncation)] // equaliser gains are 0..=2
    let eq: Vec<Item> = s
        .equalizer
        .iter()
        .enumerate()
        .map(|(i, g)| {
            Item::Slider(Slider {
                id: id(&format!("eq{i}")),
                value: (f64::from(*g) * 100.0).round() as i64,
                max: 200,
                vertical: true,
                ..Slider::default()
            })
        })
        .collect();
    let items = vec![
        label("", format!("<b>{}</b>", t(CTX, "Capture settings"))),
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
        button(id("defaults"), t(CTX, "Restore default")),
        label("", format!("<b>{}</b>", t(CTX, "Equalizer"))),
        row(id("eq"), eq),
        button(id("reset_eq"), t(CTX, "Reset EQ")),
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

/// Applies an event of the dialog to `s` (`item` without the prefix). Returns the updates the
/// dialog needs (after "Restore default" / "Reset EQ") and whether the normalisation changed.
#[allow(clippy::cast_possible_truncation)] // spin box ranges fit
pub fn apply(
    s: &mut AudioSettings,
    prefix: &str,
    item: &str,
    event: &Event,
) -> (Vec<Update>, bool) {
    let int = event.value_int();
    let uint = int.and_then(|v| u32::try_from(v).ok());
    let float = event.value_f64().map(|v| v as f32);
    let mut normalisation = false;
    let defaults = AudioSettings::default();
    match item {
        "audio_device" => s.audio_device = int.and_then(|v| i32::try_from(v).ok()).unwrap_or(-1),
        "amplitude" => s.amplitude = uint.unwrap_or(s.amplitude),
        "avg_mode" => s.avg_mode = uint.unwrap_or(s.avg_mode),
        "avg_size" => s.avg_size = uint.unwrap_or(s.avg_size).max(1),
        "window_mode" => s.window_mode = uint.unwrap_or(s.window_mode),
        "decay" => s.decay = uint.unwrap_or(s.decay),
        "filter_constant" => s.filter_constant = float.unwrap_or(s.filter_constant),
        "nrml_ofst" | "nrml_scl" => {
            let v = float.unwrap_or_default();
            if item == "nrml_ofst" {
                s.nrml_ofst = v;
            } else {
                s.nrml_scl = v;
            }
            normalisation = true;
        }
        "defaults" => {
            // Restores the capture settings (the device and EQ stay), like the C++ dialog.
            let device = s.audio_device;
            let eq = s.equalizer;
            *s = AudioSettings {
                audio_device: device,
                equalizer: eq,
                ..defaults
            };
            normalisation = true;
            return (values(prefix, s), normalisation);
        }
        "reset_eq" => {
            s.equalizer = defaults.equalizer;
            return (values(prefix, s), false);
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
    (Vec::new(), normalisation)
}

/// Updates that show `s` in the dialog.
#[allow(clippy::cast_possible_truncation)] // equaliser gains are 0..=2
fn values(prefix: &str, s: &AudioSettings) -> Vec<Update> {
    let id = |item: &str| format!("{prefix}{item}");
    let mut out = vec![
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
        out.push(Update::value(
            id(&format!("eq{i}")),
            (f64::from(*g) * 100.0).round() as i64,
        ));
    }
    out
}

/// Opens the global audio settings (from the global settings dialog).
pub fn open(state: &State) {
    let devices = state.engine.services().audio_devices();
    let prefix = format!("{GLOBAL}.");
    state.host.open_window(&window(
        GLOBAL,
        &prefix,
        &state.settings.audio_settings,
        &devices,
    ));
}

/// An event of the global audio settings window.
pub fn on_event(state: &mut State, item: &str, event: &Event) {
    if event.event == "closed" {
        state.save_settings();
        return;
    }
    let prefix = format!("{GLOBAL}.");
    let (updates, _) = apply(&mut state.settings.audio_settings, &prefix, item, event);
    for u in updates {
        state.host.update_ui(&u);
    }
}

/// Whether an event id belongs to the global audio window.
#[must_use]
pub fn owns(id: &str) -> Option<&str> {
    if id == GLOBAL {
        return Some("");
    }
    id.strip_prefix(GLOBAL).and_then(|r| r.strip_prefix('.'))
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
        apply(&mut s, "p.", "eq3", &changed("p.eq3", &json!(150)));
        assert!((s.equalizer[3] - 1.5).abs() < 1e-6);
        let (_, norm) = apply(
            &mut s,
            "p.",
            "nrml_scl",
            &changed("p.nrml_scl", &json!(0.25)),
        );
        assert!(norm && (s.nrml_scl - 0.25).abs() < 1e-6);
        let (updates, _) = apply(
            &mut s,
            "p.",
            "reset_eq",
            &changed("p.reset_eq", &json!(null)),
        );
        assert!((s.equalizer[3] - 1.0).abs() < 1e-6);
        assert_eq!(updates.len(), 24);
    }
}
