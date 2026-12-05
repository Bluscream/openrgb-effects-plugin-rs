//! What every audio effect shares: its own copy of the audio settings (initialised from the
//! global defaults), a signal processor, registration with the capture service while running
//! and the "Audio settings" button with its dialog.

use super::dialog;
use super::processor::{AudioData, AudioSignalProcessor};
use crate::effect::UiCtx;
use crate::services::{AudioService, Services};
use crate::settings::AudioSettings;
use openrgb_plugin_core::ui::{Event, Item, Update};
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

static DEFAULTS: RwLock<Option<AudioSettings>> = RwLock::new(None);
static NEXT_CLIENT: AtomicU64 = AtomicU64::new(1);

/// Sets the global audio defaults new audio effects copy (`globalSettings.audio_settings`).
pub fn set_defaults(settings: &AudioSettings) {
    *DEFAULTS.write().unwrap_or_else(PoisonError::into_inner) = Some(settings.clone());
}

/// The global audio defaults.
#[must_use]
pub fn defaults() -> AudioSettings {
    DEFAULTS
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .unwrap_or_default()
}

/// Local id of the dialog window and prefix of its items.
const WINDOW: &str = "audio";
const PREFIX: &str = "audio.";
/// Local id of the "Audio settings" button.
pub const BUTTON: &str = "audio_settings";

/// The audio part of an audio effect.
pub struct AudioClient {
    /// The effect's audio settings (`audio_settings_struct`)
    pub settings: AudioSettings,
    processor: AudioSignalProcessor,
    id: u64,
    running: bool,
    service: Option<Arc<dyn AudioService>>,
    /// The automatic amplitude last shown in the dialog
    shown_gain: Option<u32>,
    frames_since_shown: u32,
}

/// Frames between refreshes of the shown automatic amplitude.
const GAIN_REFRESH_FRAMES: u32 = 15;

impl std::fmt::Debug for AudioClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioClient")
            .field("settings", &self.settings)
            .field("running", &self.running)
            .finish_non_exhaustive()
    }
}

impl Default for AudioClient {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioClient {
    /// A copy of the global defaults with the normalisation computed (the effect constructor).
    #[must_use]
    pub fn new() -> Self {
        let settings = defaults();
        let mut processor = AudioSignalProcessor::new();
        processor.set_normalization(&settings);
        Self {
            settings,
            processor,
            id: NEXT_CLIENT.fetch_add(1, Ordering::Relaxed),
            running: false,
            service: None,
            shown_gain: None,
            frames_since_shown: 0,
        }
    }

    /// The spectra of the last [`Self::process`].
    #[must_use]
    pub fn data(&self) -> &AudioData {
        self.processor.data()
    }

    /// `audio_signal_processor.Process(FPS, &audio_settings_struct)` on the latest capture.
    pub fn process(&mut self, fps: u32, services: &Services) {
        let mut window = [0.0f32; 512];
        if let Some(audio) = &services.audio {
            audio.capture(self.settings.audio_device, &mut window);
        }
        self.processor.process(fps, &self.settings, &window);
    }

    /// `EffectState`: registers with the capture service while running.
    pub fn state_changed(&mut self, running: bool, services: &Services) {
        self.service.clone_from(&services.audio);
        self.running = running;
        if running {
            self.start();
        } else {
            self.stop();
        }
    }

    fn start(&self) {
        if self.settings.audio_device >= 0
            && let Some(s) = &self.service
        {
            s.register(self.settings.audio_device, self.id);
        }
    }

    fn stop(&self) {
        if self.settings.audio_device >= 0
            && let Some(s) = &self.service
        {
            s.unregister(self.settings.audio_device, self.id);
        }
    }

    /// `OnAudioDeviceChanged`.
    fn set_device(&mut self, device: i32) {
        if self.running {
            self.stop();
        }
        self.settings.audio_device = device;
        if self.running {
            self.start();
        }
    }

    /// The settings JSON (`settings["audio_settings"]`).
    #[must_use]
    pub fn save(&self) -> Value {
        serde_json::to_value(&self.settings).unwrap_or_default()
    }

    /// Loads `settings["audio_settings"]` when present. Like the C++, this neither recomputes
    /// the normalisation nor re-registers a running capture.
    pub fn load(&mut self, settings: &Value) {
        if let Some(v) = settings.get("audio_settings")
            && let Ok(s) = serde_json::from_value(v.clone())
        {
            self.settings = s;
        }
    }

    /// After a frame: shows the automatic amplitude in the dialog's Amplitude box (local ids),
    /// a few times a second and only when the rounded gain changed.
    pub fn ui_updates(&mut self) -> Vec<Update> {
        let Some(gain) = self.processor.auto_gain() else {
            return Vec::new();
        };
        self.frames_since_shown += 1;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped gain
        let shown = gain.round() as u32;
        if self.frames_since_shown < GAIN_REFRESH_FRAMES || self.shown_gain == Some(shown) {
            return Vec::new();
        }
        self.frames_since_shown = 0;
        self.shown_gain = Some(shown);
        vec![Update::value(format!("{PREFIX}amplitude"), shown)]
    }

    /// The "Audio settings" button (translated in the effect's `class` context).
    #[must_use]
    pub fn button(ids: &crate::effect::Ids, class: &str) -> Item {
        Item::Button {
            id: ids.id(BUTTON),
            label: crate::i18n::tr(class, "Audio settings"),
        }
    }

    /// Handles the button and the dialog's events; returns whether the event was one of them.
    pub fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) -> bool {
        if event.id == BUTTON {
            let ids = ui.ids().clone();
            let devices = ui.audio_devices();
            ui.open_window(dialog::window(
                &ids.id(WINDOW),
                &ids.id(PREFIX),
                &self.settings,
                &devices,
            ));
            for u in dialog::opened(PREFIX, &self.settings) {
                ui.update(u);
            }
            self.shown_gain = None;
            return true;
        }
        if event.id == WINDOW {
            return true;
        }
        let Some(item) = event.id.strip_prefix(PREFIX) else {
            return false;
        };
        let applied = dialog::apply(&mut self.settings, PREFIX, item, event);
        if item == dialog::AUTO {
            self.shown_gain = None;
        }
        for u in applied.updates {
            ui.update(u);
        }
        if applied.normalization {
            self.processor.set_normalization(&self.settings);
        }
        if let Some(device) = applied.device {
            self.set_device(device);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Recorder(Mutex<Vec<(bool, i32, u64)>>);

    impl AudioService for Recorder {
        fn devices(&self) -> Vec<String> {
            vec!["a".into(), "b".into()]
        }
        fn register(&self, device: i32, client: u64) {
            self.0.lock().unwrap().push((true, device, client));
        }
        fn unregister(&self, device: i32, client: u64) {
            self.0.lock().unwrap().push((false, device, client));
        }
        fn capture(&self, _device: i32, out: &mut [f32; 512]) {
            out.fill(0.5);
        }
    }

    #[test]
    fn registers_while_running_and_follows_device_changes() {
        let rec = Arc::new(Recorder::default());
        let services = Services {
            audio: Some(rec.clone()),
            ..Services::fixed()
        };
        let mut c = AudioClient::new();
        c.settings.audio_device = 0;
        c.state_changed(true, &services);
        c.set_device(1);
        c.state_changed(false, &services);
        let log: Vec<(bool, i32)> = rec.0.lock().unwrap().iter().map(|e| (e.0, e.1)).collect();
        assert_eq!(log, vec![(true, 0), (false, 0), (true, 1), (false, 1)]);
        c.process(60, &services);
    }

    #[test]
    fn the_automatic_gain_is_shown_a_few_times_a_second() {
        let services = Services::fixed();
        let mut c = AudioClient::new();
        assert!(c.ui_updates().is_empty(), "manual: nothing to show");
        c.settings.auto_amplitude = true;
        let mut shown = Vec::new();
        for _ in 0..GAIN_REFRESH_FRAMES * 3 {
            c.process(60, &services);
            shown.extend(c.ui_updates());
        }
        // Silence: the gain holds at the manual amplitude, shown once.
        let json = serde_json::to_value(&shown).unwrap();
        assert_eq!(
            json,
            serde_json::json!([{"id": "audio.amplitude", "value": 100}])
        );
    }

    #[test]
    fn settings_round_trip_through_json() {
        let mut c = AudioClient::new();
        c.settings.decay = 42;
        let saved = serde_json::json!({ "audio_settings": c.save() });
        let mut d = AudioClient::new();
        d.load(&saved);
        assert_eq!(d.settings.decay, 42);
    }
}
