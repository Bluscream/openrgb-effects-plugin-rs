//! OpenRGB Effects plugin, rewritten in Rust. The effects live in `openrgb-effects-core`;
//! this crate is the OpenRGB side: the tab, devices, persistence and platform inputs.
//!
//! Threads: OpenRGB calls `load`, `ui`, `on_ui_event` and the profile hooks on its GUI thread;
//! effects run on their own threads (see `effects_core::engine`).

mod audio_ui;
mod capture;
mod files;
mod media;
mod nowplaying;
mod profiles;
mod screen;
mod sdk;
mod sink;
mod state;
mod ui;

use effects_core::registry;
use openrgb_plugin::ui::{Event, Form, MenuEntry, TrayMenu};
use openrgb_plugin::{Host, LogLevel, Plugin, PluginInfo, export_plugin};
use serde_json::Value;
use state::State;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use ui::ids::{self, Target};

/// The plugin instance OpenRGB loads.
#[derive(Default)]
struct EffectsPlugin {
    // Shared with the now-playing worker, which applies album-art palettes on track changes.
    state: Arc<Mutex<Option<State>>>,
}

/// `NowPlayingService::TrackChanged` → `OpenRGBEffectPage::ApplyNowPlayingColors`. Runs on the
/// media worker; it never blocks on the state lock (unload joins the worker while holding it).
fn on_track_changed(state: &Weak<Mutex<Option<State>>>) {
    for _ in 0..20 {
        let Some(shared) = state.upgrade() else {
            return;
        };
        match shared.try_lock() {
            Ok(mut guard) => {
                if let Some(s) = guard.as_mut() {
                    nowplaying::track_changed(s);
                }
                return;
            }
            Err(std::sync::TryLockError::Poisoned(p)) => {
                if let Some(s) = p.into_inner().as_mut() {
                    nowplaying::track_changed(s);
                }
                return;
            }
            Err(std::sync::TryLockError::WouldBlock) => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
}

impl EffectsPlugin {
    fn state(&self) -> MutexGuard<'_, Option<State>> {
        // A panic in one handler must not disable the plugin for the rest of the session.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Plugin for EffectsPlugin {
    fn info(&self) -> PluginInfo {
        // Same name and description as the C++ plugin: OpenRGB keys profile data and the
        // enabled flag by them, so existing profiles load into this drop-in replacement.
        PluginInfo {
            description: "Provides a variety of custom effects".into(),
            version: concat!(env!("CARGO_PKG_VERSION"), " (Rust)").into(),
            url: "https://github.com/Bluscream/openrgb-effects-plugin-rs".into(),
            tab_label: "Effects".into(),
            icon_png: include_bytes!("../docs/icon.png").to_vec(),
            protocol_version: 2,
            live_events: true,
            ..PluginInfo::new("EffectsPluginRs", "OpenRGB Effects Plugin")
        }
    }

    fn load(&self, host: Host) {
        let weak = Arc::downgrade(&self.state);
        let state = State::new(host, Box::new(move || on_track_changed(&weak)));
        state.log(
            LogLevel::Info,
            format!(
                "version {} (Rust), {} effects registered",
                env!("CARGO_PKG_VERSION"),
                registry::all().len()
            ),
        );
        profiles::migrate_legacy(&state);
        *self.state() = Some(state);
    }

    fn unload(&self) {
        if let Some(state) = self.state().take() {
            state.log(LogLevel::Info, "Unloading");
            state.engine.stop_all();
        }
    }

    fn ui(&self) -> Option<Form> {
        let guard = self.state();
        let state = guard.as_ref()?;
        let form = ui::tab::form(state);
        // Queued by the shim, applied once the tab exists.
        ui::devices::sync_enabled(state);
        ui::tab::sync_toggle_all(state);
        Some(form)
    }

    fn on_ui_event(&self, event: Event) {
        if let Some(state) = self.state().as_mut() {
            dispatch(state, &event);
        }
    }

    fn on_controllers_changed(&self) {
        if let Some(state) = self.state().as_mut() {
            state.refresh_controllers();
            ui::devices::rebuild(state);
        }
    }

    fn on_profile_about_to_load(&self) {
        if let Some(state) = self.state().as_mut() {
            profiles::clear(state);
            redraw(state);
        }
    }

    fn on_profile_load(&self, data: Value) {
        if let Some(state) = self.state().as_mut() {
            profiles::load(state, &data);
            redraw(state);
        }
    }

    fn on_profile_save(&self) -> Value {
        self.state()
            .as_ref()
            .map(|s| s.engine.profile_json(s.select_all, true))
            .unwrap_or_default()
    }

    fn on_sdk_command(&self, packet_id: u32, data: &[u8]) -> Option<Vec<u8>> {
        let mut guard = self.state();
        let state = guard.as_mut()?;
        sdk_command(state, packet_id, data)
    }

    fn tray_menu(&self) -> Option<TrayMenu> {
        let entry = |id: &str, label: &str| MenuEntry {
            id: id.into(),
            label: label.into(),
            entries: Vec::new(),
        };
        Some(TrayMenu {
            title: "Effects".into(),
            entries: vec![
                entry(ids::TRAY_START, "Start All Effects"),
                entry(ids::TRAY_STOP, "Stop All Effects"),
            ],
        })
    }

    fn on_settings_changed(&self) {
        if let Some(state) = self.state().as_mut()
            && state.apply_language()
        {
            ui::relabel(state);
        }
    }
}

/// Redraws tabs and devices after effects were added or removed.
fn redraw(state: &State) {
    ui::tab::refresh(state);
    ui::devices::rebuild(state);
    ui::tab::sync_toggle_all(state);
}

fn sdk_command(state: &mut State, packet_id: u32, data: &[u8]) -> Option<Vec<u8>> {
    match packet_id {
        sdk::REQUEST_EFFECT_LIST => {
            let entries: Vec<sdk::Entry> = state
                .engine
                .ids()
                .into_iter()
                .filter_map(|id| {
                    let running = state.engine.is_running(id);
                    state.engine.with(id, |i| sdk::Entry {
                        name: ui::t(i.info().class_name, i.info().ui_name),
                        description: ui::t(i.info().class_name, i.info().description),
                        enabled: running,
                    })
                })
                .collect();
            Some(sdk::effect_list(&entries, data.len()))
        }
        sdk::START_EFFECT | sdk::STOP_EFFECT => {
            let name = sdk::packet_name(data)?;
            let target = state.engine.ids().into_iter().find(|id| {
                state
                    .engine
                    .with(*id, |i| ui::t(i.info().class_name, i.info().ui_name))
                    == Some(name.clone())
            })?;
            if packet_id == sdk::START_EFFECT {
                state.engine.start(target);
            } else {
                state.engine.stop(target);
            }
            ui::tab::refresh(state);
            None
        }
        _ => None,
    }
}

fn dispatch(state: &mut State, event: &Event) {
    if let Some(item) = audio_ui::owns(&event.id) {
        audio_ui::on_event(state, item, event);
        return;
    }
    if event.id == ids::GLOBAL_WINDOW {
        ui::global::on_event(state, "", event);
        return;
    }
    if let Some(item) = event
        .id
        .strip_prefix(ids::GLOBAL_WINDOW)
        .and_then(|r| r.strip_prefix('.'))
    {
        ui::global::on_event(state, item, event);
        return;
    }
    match ids::parse(&event.id) {
        Target::Global(ids::TRAY_START) => {
            state.engine.start_all();
            ui::tab::refresh(state);
        }
        Target::Global(ids::TRAY_STOP) => {
            state.engine.stop_all();
            ui::tab::refresh(state);
        }
        Target::Global(ids::COLUMNS) if event.event == "resized" => {
            // Saved when a dragged handle comes to rest; restored with the next start.
            let sizes: Vec<u32> = event
                .value
                .as_ref()
                .and_then(serde_json::Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_u64().and_then(|w| u32::try_from(w).ok()))
                        .collect()
                })
                .unwrap_or_default();
            if sizes.len() == ui::tab::DEFAULT_COLUMNS.len() {
                state.settings.effects_tab_columns = sizes;
                state.save_settings();
            }
        }
        Target::Global(ids::TABS) if event.event == "current" => {
            state.current = event
                .key
                .as_deref()
                .and_then(|k| k.strip_prefix('e'))
                .and_then(|n| n.parse().ok());
            ui::devices::rebuild(state);
        }
        Target::Global(ids::MENU) => match event.key.as_deref() {
            Some("settings") => ui::global::open(state),
            Some(key) => {
                if let Some(class) = key.strip_prefix("add:") {
                    add_effect(state, class);
                }
            }
            None => {}
        },
        Target::Global(ids::TOGGLE_ALL) => {
            if state.engine.any_running() {
                state.engine.stop_all();
            } else {
                state.engine.start_all();
            }
            ui::tab::refresh(state);
        }
        Target::Page(id, item) => {
            if ui::page::on_event(state, id, item, event) {
                redraw(state);
            }
        }
        target => {
            if ui::devices::on_event(state, target, event) {
                ui::devices::rebuild(state);
            }
        }
    }
}

/// "Effects..." → an effect (`EffectList::AddEffect` + `CreateEffectTab`).
fn add_effect(state: &mut State, class: &str) {
    let Some(mut instance) = state.engine.create(class) else {
        return;
    };
    instance.apply_new_defaults(&state.settings.new_effect_defaults());
    let id = state.engine.add(instance);
    state.current = Some(id);
    redraw(state);
}

export_plugin!(EffectsPlugin::default());
