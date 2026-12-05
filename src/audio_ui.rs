//! The global audio settings window (`GlobalSettings` → "Audio settings"): the defaults new
//! audio effects copy. The dialog itself lives in `effects_core::audio::dialog`.

use crate::state::State;
use effects_core::audio::{client, dialog};
use openrgb_plugin::ui::Event;

/// Window id of the global audio settings.
pub const GLOBAL: &str = "win.audio";

/// Opens the global audio settings (from the global settings dialog).
pub fn open(state: &State) {
    let devices = state.engine.services().audio_devices();
    let prefix = format!("{GLOBAL}.");
    state.host.open_window(&dialog::window(
        GLOBAL,
        &prefix,
        &state.settings.audio_settings,
        &devices,
    ));
    for u in dialog::opened(&prefix, &state.settings.audio_settings) {
        state.host.update_ui(&u);
    }
}

/// An event of the global audio settings window.
pub fn on_event(state: &mut State, item: &str, event: &Event) {
    if event.event == "closed" {
        state.save_settings();
        return;
    }
    let prefix = format!("{GLOBAL}.");
    let s = &mut state.settings.audio_settings;
    let applied = dialog::apply(s, &prefix, item, event);
    if let Some(device) = applied.device {
        // The global dialog stores the device directly (no capture to switch).
        s.audio_device = device;
    }
    client::set_defaults(s);
    for u in applied.updates {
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
