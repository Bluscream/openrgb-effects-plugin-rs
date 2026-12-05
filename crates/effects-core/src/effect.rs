//! The [`Effect`] trait and what effects get to work with.

use crate::info::{Base, BaseField, EffectInfo};
use crate::services::Services;
use crate::zone::{Zone, ZoneShape};
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, FileDialog, Image, Item, Update, Window};
use serde_json::Value;
use std::path::PathBuf;

/// Everything one frame needs besides the zones.
pub struct StepContext<'a> {
    /// The shared settings (speed, colours, FPS, ...)
    pub base: &'a Base,
    /// Random numbers (seedable in tests)
    pub rng: &'a mut Rng,
    /// Audio, screen, media, shaders, clock
    pub services: &'a Services,
}

/// Builds item ids unique to one effect instance; effects only ever see their local ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ids {
    prefix: String,
}

impl Ids {
    /// Ids prefixed with `prefix` (the plugin uses the instance id).
    #[must_use]
    pub fn new(prefix: impl Into<String>) -> Self {
        Self {
            prefix: prefix.into(),
        }
    }

    /// The global id of a local one.
    #[must_use]
    pub fn id(&self, local: &str) -> String {
        format!("{}{local}", self.prefix)
    }

    /// The local id of a global one, if it belongs to this scope.
    #[must_use]
    pub fn local<'s>(&self, global: &'s str) -> Option<&'s str> {
        global.strip_prefix(self.prefix.as_str())
    }
}

/// What an effect may do from [`Effect::on_ui`]: update its widgets, open windows, ask for a
/// file. Ids are local; the plugin scopes them.
pub trait UiCtx {
    /// The id scope of this effect (to build items for windows).
    fn ids(&self) -> &Ids;
    /// Pushes a change to one of the effect's items (local id).
    fn update(&mut self, update: Update);
    /// Replaces the effect's settings area (after a structural change).
    fn rebuild(&mut self);
    /// Opens a window (its id and item ids must come from [`UiCtx::ids`]).
    fn open_window(&mut self, window: Window);
    /// Closes a window opened with [`UiCtx::open_window`].
    fn close_window(&mut self, id: &str);
    /// Modal file chooser.
    fn pick_file(&mut self, dialog: &FileDialog) -> Option<PathBuf>;
    /// Opens a URL or a folder.
    fn open_url(&mut self, url: &str);
    /// The plugin's settings folder (`<OpenRGB config>/plugins/settings`).
    fn settings_dir(&self) -> Option<PathBuf>;
    /// Shows an image in one of the effect's canvas items (local id).
    fn show_image(&mut self, _id: &str, _image: &Image) {}
    /// The platform services (screen capture for selection previews, ...).
    fn services(&self) -> Option<Services> {
        None
    }
    /// Names of the audio capture devices, in `audio_device` index order.
    fn audio_devices(&self) -> Vec<String> {
        Vec::new()
    }
}

/// One effect type. The plugin owns an instance with its [`Base`] settings, steps it from its
/// own thread at the configured FPS and draws its settings with [`Effect::ui`].
pub trait Effect: Send {
    /// Static metadata.
    fn info(&self) -> &'static EffectInfo;

    /// Sets the defaults the C++ constructor sets (speed, slider, colours, initial random
    /// colours ...). Called once, right after construction.
    fn defaults(&mut self, _base: &mut Base, _rng: &mut Rng) {}

    /// Draws one frame (`StepEffect`).
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]);

    /// The zones changed (`OnControllerZonesListChanged`); `step` gets them in this order.
    fn zones_changed(&mut self, _zones: &[&ZoneShape], _rng: &mut Rng) {}

    /// The effect was started or stopped (`EffectState`).
    fn state_changed(&mut self, _running: bool, _services: &Services) {}

    /// A shared setting changed (the C++ setter overrides).
    fn base_changed(&mut self, _field: BaseField, _base: &Base, _rng: &mut Rng) {}

    /// `SaveCustomSettings` (`Null` when the effect has none).
    fn save(&self) -> Value {
        Value::Null
    }

    /// `LoadCustomSettings`: missing keys keep their current values.
    fn load(&mut self, _settings: &Value) {}

    /// The effect-specific settings area (local ids through `ids`).
    fn ui(&self, _ids: &Ids) -> Vec<Item> {
        Vec::new()
    }

    /// Input from the settings area or one of the effect's windows (`event.id` is local).
    fn on_ui(&mut self, _event: &Event, _ui: &mut dyn UiCtx) {}

    /// Polled after every frame: an image for one of the effect's canvas items (local id),
    /// like the C++ effects' `UpdateGraphSignal` previews.
    fn canvas(&mut self) -> Option<(&'static str, Image)> {
        None
    }

    /// Polled after every frame: changes to the effect's own widgets (local ids) caused by
    /// the frame, like the C++ effects' queued label updates.
    fn ui_updates(&mut self) -> Vec<Update> {
        Vec::new()
    }
}
