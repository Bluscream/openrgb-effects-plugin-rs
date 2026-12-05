//! `plugins/settings/EffectSettings.json` (`GlobalSettingsStruct`), key for key, and the
//! audio settings it contains (`Audio::AudioSettingsStruct`).

use crate::color::Color;
use crate::engine::NewEffectDefaults;
use serde::{Deserialize, Serialize};

/// Global settings. Unknown or missing keys fall back to the defaults, as in
/// `LoadGlobalSettings`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalSettings {
    /// Ambient capture FPS
    pub fpscapture: i32,
    /// New effects' FPS
    pub fps: i32,
    /// New effects' brightness
    pub brightness: i32,
    /// New effects' temperature
    pub temperature: i32,
    /// New effects' tint
    pub tint: i32,
    /// Hide devices without a Direct mode
    pub hide_unsupported: bool,
    /// Tick "Random" on new effects
    pub prefer_random: bool,
    /// Preferred colours (packed `RGBColor`)
    pub prefered_colors: Vec<u32>,
    /// Use the preferred colours
    pub use_prefered_colors: bool,
    /// Audio defaults
    pub audio_settings: AudioSettings,
    /// Startup timeout in ms (stored; unused, as in the C++)
    pub startup_timeout: i32,
    /// Rust-only: widths of the Effects tab's columns (list, page, devices) in pixels;
    /// empty for the default layout. The C++ ignores the key.
    pub effects_tab_columns: Vec<u32>,
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self {
            fpscapture: 60,
            fps: 60,
            brightness: 100,
            temperature: 0,
            tint: 0,
            hide_unsupported: true,
            prefer_random: false,
            prefered_colors: Vec::new(),
            use_prefered_colors: false,
            audio_settings: AudioSettings::default(),
            startup_timeout: 2000,
            effects_tab_columns: Vec::new(),
        }
    }
}

impl GlobalSettings {
    /// Parses the file's JSON; malformed content gives the defaults.
    #[must_use]
    pub fn from_json(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    /// The file's JSON, indented by four like `json::dump(4)`.
    #[must_use]
    pub fn to_json(&self) -> String {
        let value = serde_json::to_value(self).unwrap_or_default();
        crate::json::dump4(&value)
    }

    /// The preferred colours as colours.
    #[must_use]
    pub fn preferred(&self) -> Vec<Color> {
        self.prefered_colors
            .iter()
            .map(|c| Color::from_openrgb(*c))
            .collect()
    }

    /// What a newly added effect gets (`EffectList::AddEffect`).
    #[must_use]
    #[allow(clippy::cast_sign_loss)] // clamped non-negative
    pub fn new_effect_defaults(&self) -> NewEffectDefaults {
        NewEffectDefaults {
            fps: self.fps.clamp(1, 60) as u32,
            brightness: self.brightness.clamp(0, 100) as u32,
            temperature: self.temperature,
            tint: self.tint,
            use_preferred: self.use_prefered_colors,
            preferred: self.preferred(),
            prefer_random: self.prefer_random,
        }
    }
}

/// Audio capture and processing settings (`AudioSettingsStruct`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    /// Index in the device list (-1: none)
    pub audio_device: i32,
    /// Input gain
    pub amplitude: u32,
    /// 0: binning, 1: low pass
    pub avg_mode: u32,
    /// Averaging width
    pub avg_size: u32,
    /// 0: none, 1: Hanning, 2: Hamming, 3: Blackman
    pub window_mode: u32,
    /// Decay in percent per step
    pub decay: u32,
    /// Smoothing filter constant
    pub filter_constant: f32,
    /// Normalisation offset
    pub nrml_ofst: f32,
    /// Normalisation scale
    pub nrml_scl: f32,
    /// 16-band equaliser gains
    pub equalizer: [f32; 16],
    /// Rust-only: follow the level automatically instead of the fixed `amplitude`
    /// ([`crate::audio::agc`]). Missing in C++ files (off); the C++ ignores the key.
    pub auto_amplitude: bool,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            audio_device: -1,
            amplitude: 100,
            avg_mode: 0,
            avg_size: 8,
            window_mode: 0,
            decay: 80,
            filter_constant: 1.0,
            nrml_ofst: 0.04,
            nrml_scl: 0.5,
            equalizer: [1.0; 16],
            auto_amplitude: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_cpp_settings_file() {
        let s = GlobalSettings::from_json(
            r#"{"fpscapture": 30, "fps": 45, "brightness": 80, "temperature": -5, "tint": 3,
                "hide_unsupported": false, "prefer_random": true, "prefered_colors": [255, 65280],
                "use_prefered_colors": true, "startup_timeout": 1000,
                "audio_settings": {"audio_device": 2, "amplitude": 150, "avg_mode": 1, "avg_size": 4,
                  "window_mode": 3, "decay": 70, "filter_constant": 0.5, "nrml_ofst": 0.1,
                  "nrml_scl": 0.7, "equalizer": [1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,2]}}"#,
        );
        assert_eq!(s.fps, 45);
        assert!(!s.hide_unsupported);
        assert_eq!(s.preferred()[1], Color::new(0, 255, 0));
        assert_eq!(s.audio_settings.audio_device, 2);
        assert!((s.audio_settings.equalizer[15] - 2.0).abs() < f32::EPSILON);
        let round = GlobalSettings::from_json(&s.to_json());
        assert_eq!(round, s);
    }

    #[test]
    fn automatic_amplitude_is_an_optional_extra_key() {
        // C++ files have no such key: off, everything else as written.
        let s: AudioSettings =
            serde_json::from_str(r#"{"audio_device": 1, "amplitude": 250}"#).expect("parses");
        assert!(!s.auto_amplitude);
        assert_eq!(s.amplitude, 250);
        let on = AudioSettings {
            auto_amplitude: true,
            ..s
        };
        let json = serde_json::to_value(&on).expect("serialises");
        assert_eq!(json["auto_amplitude"], true);
        assert_eq!(json["amplitude"], 250);
        let back: AudioSettings = serde_json::from_value(json).expect("parses");
        assert_eq!(back, on);
        let global = GlobalSettings {
            audio_settings: on.clone(),
            ..GlobalSettings::default()
        };
        assert_eq!(
            GlobalSettings::from_json(&global.to_json()).audio_settings,
            on
        );
    }

    #[test]
    fn column_widths_are_an_optional_extra_key() {
        assert_eq!(
            GlobalSettings::from_json("{\"fps\": 30}").effects_tab_columns,
            Vec::<u32>::new()
        );
        let s = GlobalSettings {
            effects_tab_columns: vec![260, 640, 400],
            ..GlobalSettings::default()
        };
        let back = GlobalSettings::from_json(&s.to_json());
        assert_eq!(back.effects_tab_columns, vec![260, 640, 400]);
    }

    #[test]
    fn partial_or_broken_files_fall_back() {
        assert_eq!(GlobalSettings::from_json("{\"fps\": 30}").fpscapture, 60);
        assert_eq!(
            GlobalSettings::from_json("not json"),
            GlobalSettings::default()
        );
    }
}
