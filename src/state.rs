//! The plugin's state while loaded: host, engine, settings and what the tab shows.

use crate::files::Files;
use crate::sink::{HostSink, PreviewBrightness};
use effects_core::engine::{Engine, ZoneKey};
use effects_core::services::{Clock, LocalTime, Services};
use effects_core::settings::GlobalSettings;
use openrgb_plugin::{Host, LogLevel};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Wall-clock time from the system.
struct SystemClock {
    start: std::time::Instant,
}

impl Clock for SystemClock {
    #[allow(clippy::cast_sign_loss)] // chrono's fields are non-negative
    fn local_time(&self) -> LocalTime {
        use chrono::Timelike;
        let now = chrono::Local::now();
        LocalTime {
            hour: now.hour(),
            minute: now.minute(),
            second: now.second(),
            millis: now.timestamp_subsec_millis().min(999),
        }
    }

    #[allow(clippy::cast_possible_truncation)] // u64 milliseconds last 584 million years
    fn millis(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }
}

/// Preview window settings of one effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewSettings {
    /// Index into the presets, or `None` for "Custom"
    pub preset: Option<usize>,
    /// Width in LEDs
    pub width: u32,
    /// Height in LEDs
    pub height: u32,
    /// "Reverse"
    pub reverse: bool,
    /// "Scale content"
    pub scale: bool,
}

/// One controller in the device list: its zones as indices into `State::zone_keys`.
#[derive(Debug, Clone)]
pub struct DeviceGroup {
    /// Controller name
    pub name: String,
    /// Has a Direct mode
    pub has_direct: bool,
    /// Zone list indices
    pub zones: Vec<usize>,
}

/// Everything the plugin keeps while loaded.
pub struct State {
    /// OpenRGB
    pub host: Host,
    /// Running effects
    pub engine: Engine,
    /// Settings folder (unknown until OpenRGB reports its config dir)
    pub files: Option<Files>,
    /// `EffectSettings.json`
    pub settings: GlobalSettings,
    /// The effect whose tab is shown (`None`: the placeholder tab)
    pub current: Option<u64>,
    /// "Select all"
    pub select_all: bool,
    /// "Reverse all"
    pub reverse_all: bool,
    /// Brightness sliders shown in the device list
    pub show_brightness: bool,
    /// Effects whose description and timing are expanded
    pub info_open: HashSet<u64>,
    /// Open preview windows
    pub previews: HashMap<u64, PreviewSettings>,
    /// Preview brightness, shared with the frame threads
    pub preview_brightness: PreviewBrightness,
    /// The zone list the device list shows, in order
    pub zone_keys: Vec<ZoneKey>,
    /// Device list grouping
    pub devices: Vec<DeviceGroup>,
    /// Windows effects opened (audio settings, selections, editors), closed with the effect
    pub effect_windows: Arc<std::sync::Mutex<Vec<String>>>,
}

impl State {
    /// Sets everything up after `Plugin::load`.
    pub fn new(host: Host, on_track_changed: crate::media::OnChange) -> Self {
        let files = host.config_dir().map(|d| Files::new(&d));
        let settings = files.as_ref().map(Files::load_settings).unwrap_or_default();
        let preview_brightness = PreviewBrightness::default();
        let sink = Arc::new(HostSink::new(host.clone(), Arc::clone(&preview_brightness)));
        let services = Services {
            clock: Arc::new(SystemClock {
                start: std::time::Instant::now(),
            }),
            audio: Some(Arc::new(crate::capture::CpalAudio::new())),
            media: Some(Arc::new(crate::media::MediaPoller::start(on_track_changed))),
            screen: Some(Arc::new(crate::screen::XcapScreens)),
            shaders: Some(Arc::new(effects_shaders::GpuShaders)),
        };
        effects_core::services::set_settings_dir(files.as_ref().map(|f| f.root().to_path_buf()));
        effects_core::services::set_screen_names(crate::screen::names());
        effects_core::services::set_capture_fps(settings.fpscapture);
        effects_core::engine::set_new_effect_defaults(settings.new_effect_defaults());
        effects_core::audio::client::set_defaults(&settings.audio_settings);
        let engine = Engine::new(sink, services);
        let mut state = Self {
            host,
            engine,
            files,
            settings,
            current: None,
            select_all: false,
            reverse_all: false,
            show_brightness: false,
            info_open: HashSet::new(),
            previews: HashMap::new(),
            preview_brightness,
            zone_keys: Vec::new(),
            devices: Vec::new(),
            effect_windows: Arc::default(),
        };
        state.apply_language();
        state.refresh_controllers();
        state
    }

    /// Logs with the C++ plugin's prefix.
    pub fn log(&self, level: LogLevel, message: impl AsRef<str>) {
        self.host.log(
            level,
            format!("[OpenRGBEffectsPlugin] {}", message.as_ref()),
        );
    }

    /// Picks the UI language from OpenRGB's settings, else the system locale. Returns whether
    /// it changed.
    pub fn apply_language(&self) -> bool {
        let ui = self.host.settings_key("UserInterface");
        let preferred = ui.get("language").and_then(serde_json::Value::as_str);
        let system = sys_locale::get_locale();
        let before = effects_core::i18n::language();
        let after = effects_core::i18n::set_language(preferred, system.as_deref());
        before != after
    }

    /// Reads OpenRGB's controllers again and remaps the effects onto them.
    pub fn refresh_controllers(&mut self) {
        let controllers = self.host.controllers();
        self.engine
            .set_controllers(&controllers, self.settings.hide_unsupported);
        let zones = self.engine.zones();
        self.zone_keys = zones.iter().map(|z| z.key).collect();
        self.devices.clear();
        for (i, z) in zones.iter().enumerate() {
            match self.devices.last_mut() {
                Some(g) if zones[g.zones[0]].key.controller == z.key.controller => g.zones.push(i),
                _ => self.devices.push(DeviceGroup {
                    name: z.device.name.clone(),
                    has_direct: z.has_direct,
                    zones: vec![i],
                }),
            }
        }
        // UpdateDeviceList with "Select all": every Direct zone goes to the shown effect.
        if self.select_all
            && let Some(id) = self.current
        {
            let keys = self.direct_keys();
            self.engine.assign(id, &keys);
        }
    }

    /// Zones of controllers with a Direct mode, in list order.
    #[must_use]
    pub fn direct_keys(&self) -> Vec<ZoneKey> {
        let zones = self.engine.zones();
        zones
            .iter()
            .filter(|z| z.has_direct)
            .map(|z| z.key)
            .collect()
    }

    /// Closes the preview and every window effect `id` opened (the C++ dialogs are owned by
    /// the effect widget and go with it).
    pub fn close_effect_windows(&mut self, id: u64) {
        self.previews.remove(&id);
        self.host.close_window(&crate::ui::ids::preview_window(id));
        let prefix = crate::ui::ids::custom_prefix(id);
        let owned: Vec<String> = {
            let mut list = self
                .effect_windows
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let (mine, rest) = list.drain(..).partition(|w| w.starts_with(&prefix));
            *list = rest;
            mine
        };
        for w in owned {
            self.host.close_window(&w);
        }
    }

    /// Saves `EffectSettings.json`, logging failures.
    pub fn save_settings(&self) {
        effects_core::services::set_capture_fps(self.settings.fpscapture);
        effects_core::engine::set_new_effect_defaults(self.settings.new_effect_defaults());
        effects_core::audio::client::set_defaults(&self.settings.audio_settings);
        if let Some(files) = &self.files
            && let Err(e) = files.save_settings(&self.settings)
        {
            self.log(LogLevel::Warning, format!("Cannot write settings: {e}"));
        }
    }
}
