//! The global settings dialog (`GlobalSettings`): defaults for new effects, device and ambient
//! options, audio settings; saved when it closes.

use super::{button, ids, label, t};
use crate::state::State;
use effects_core::color::{Color, to_hex};
use openrgb_plugin::ui::{ColorList, Event, Form, Item, Panel, Slider, Window};

const CTX: &str = "GlobalSettings";

fn id(item: &str) -> String {
    format!("{}.{item}", ids::GLOBAL_WINDOW)
}

fn group(title: String, items: Vec<Item>) -> Item {
    Item::Panel(Panel {
        title,
        form: true,
        items,
        ..Panel::default()
    })
}

fn slider(item: &str, text: &str, value: i32, min: i64, max: i64) -> Item {
    Item::Slider(Slider {
        id: id(item),
        label: t(CTX, text),
        value: value.into(),
        min,
        max,
        ..Slider::default()
    })
}

fn spin(item: &str, text: &str, value: i32, min: i64, max: i64) -> Item {
    Item::Int {
        id: id(item),
        label: t(CTX, text),
        value: value.into(),
        min,
        max,
        step: 1,
        suffix: String::new(),
        tooltip: String::new(),
    }
}

fn check(item: &str, text: &str, value: bool) -> Item {
    Item::Check {
        id: id(item),
        label: t(CTX, text),
        value,
        tooltip: String::new(),
    }
}

/// Opens the dialog.
pub fn open(state: &State) {
    let s = &state.settings;
    let items = vec![
        group(
            t(CTX, "Effects settings:"),
            vec![
                label("", t(CTX, "Set default values for new effects")),
                slider("fps", "FPS", s.fps, 1, 60),
                slider("brightness", "Brightness", s.brightness, 0, 100),
                spin("temperature", "Temperature", s.temperature, -100, 100),
                spin("tint", "Tint", s.tint, -100, 100),
                check(
                    "prefer_random",
                    "Always use random colors when supported",
                    s.prefer_random,
                ),
                check(
                    "use_prefered_colors",
                    "Use prefered colors",
                    s.use_prefered_colors,
                ),
                Item::Colors(ColorList {
                    id: id("prefered_colors"),
                    label: "Prefered colors".into(),
                    value: s.preferred().iter().map(|c| to_hex(*c)).collect(),
                    min: 1,
                    max: 100,
                    tooltip: String::new(),
                }),
            ],
        ),
        group(
            t(CTX, "Device settings:"),
            vec![
                label("", t(CTX, "Configure devices behavior")),
                check(
                    "hide_unsupported",
                    "Hide devices without Direct mode (restart required)",
                    s.hide_unsupported,
                ),
            ],
        ),
        group(
            t(CTX, "Ambient settings:"),
            vec![
                label("", t(CTX, "Configure screen recorder behavior")),
                slider("fpscapture", "FPS capture", s.fpscapture, 1, 60),
            ],
        ),
        group(
            t(CTX, "Audio settings:"),
            vec![
                label("", t(CTX, "Set default values for audio effects")),
                button(id("audio"), t(CTX, "Audio settings")),
            ],
        ),
        spin(
            "startup_timeout",
            "Startup timeout (ms)",
            s.startup_timeout,
            1,
            30000,
        ),
    ];
    state.host.open_window(&Window {
        id: ids::GLOBAL_WINDOW.into(),
        title: "Global settings".into(),
        modal: true,
        width: 0,
        height: 0,
        form: Form { items },
    });
    state.host.update_ui(&openrgb_plugin::ui::Update::enabled(
        id("prefered_colors"),
        s.use_prefered_colors,
    ));
}

/// An event of the dialog (`item` after `win.global.`, empty for the window itself).
pub fn on_event(state: &mut State, item: &str, event: &Event) {
    if event.event == "closed" {
        state.save_settings();
        return;
    }
    let int = event.value_int().and_then(|v| i32::try_from(v).ok());
    let on = event.value_bool().unwrap_or(false);
    let s = &mut state.settings;
    match item {
        "fps" => s.fps = int.unwrap_or(s.fps),
        "brightness" => s.brightness = int.unwrap_or(s.brightness),
        "temperature" => s.temperature = int.unwrap_or(s.temperature),
        "tint" => s.tint = int.unwrap_or(s.tint),
        "fpscapture" => s.fpscapture = int.unwrap_or(s.fpscapture),
        "startup_timeout" => s.startup_timeout = int.unwrap_or(s.startup_timeout),
        "prefer_random" => s.prefer_random = on,
        "hide_unsupported" => {
            s.hide_unsupported = on;
            state.refresh_controllers();
            super::devices::rebuild(state);
        }
        "use_prefered_colors" => {
            s.use_prefered_colors = on;
            state.host.update_ui(&openrgb_plugin::ui::Update::enabled(
                id("prefered_colors"),
                on,
            ));
        }
        "prefered_colors" => {
            let colors: Vec<Color> = effects_core::effects::event_colors(event.value.as_ref());
            s.prefered_colors = colors.iter().map(|c| c.to_openrgb()).collect();
        }
        "audio" => crate::audio_ui::open(state),
        _ => {}
    }
}
