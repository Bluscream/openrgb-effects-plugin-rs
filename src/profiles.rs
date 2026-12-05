//! Loading OpenRGB profiles (`OpenRGBEffectTab::LoadProfileJson` / `LoadEffect`) and migrating
//! the C++ plugin's legacy profile files (`MigrateLegacyProfiles`).

use crate::state::State;
use effects_core::engine::{PROFILE_VERSION, Source};
use openrgb_plugin::LogLevel;
use serde_json::Value;

/// Replaces every effect with the profile's (stopping them first).
pub fn load(state: &mut State, data: &Value) {
    clear(state);
    if data.get("version").and_then(Value::as_u64) != Some(PROFILE_VERSION) {
        state.log(
            LogLevel::Warning,
            "Trying to load an old settings file version. Aborting.",
        );
        return;
    }
    let effects = data
        .get("Effects")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for effect in &effects {
        load_effect(state, effect);
    }
}

/// Stops and removes every effect (`AboutToLoadProfile`).
pub fn clear(state: &mut State) {
    state.engine.clear();
    for id in std::mem::take(&mut state.previews).into_keys() {
        state.host.close_window(&crate::ui::ids::preview_window(id));
    }
    state.current = None;
}

fn load_effect(state: &mut State, json: &Value) {
    let class = json
        .get("EffectClassName")
        .and_then(Value::as_str)
        .unwrap_or_default();
    state.log(LogLevel::Verbose, format!("Creating effect: {class}"));
    let Some(mut instance) = state.engine.create(class) else {
        state.log(
            LogLevel::Warning,
            format!("Something went wrong while loading effect: unknown effect {class}."),
        );
        return;
    };
    instance.apply_json(json, Source::Profile);
    let descriptors = json
        .get("ControllerZones")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let (keys, unresolved) = state.engine.resolve(&descriptors);
    if !unresolved.is_empty() {
        state.log(
            LogLevel::Verbose,
            format!(
                "{} of {} saved zones are not available yet, waiting for them to appear",
                unresolved.len(),
                descriptors.len()
            ),
        );
    }
    let id = state.engine.add(instance);
    // CreateEffectTab shows the new tab, so the device list now edits this effect.
    state.current = Some(id);
    let select_all = json.get("SelectAll").and_then(Value::as_bool) == Some(true);
    state.select_all = select_all;
    if select_all {
        let all = state.direct_keys();
        state.engine.assign(id, &all);
    } else {
        state.engine.assign(id, &keys);
    }
    state.engine.set_unresolved(id, unresolved);
    if json.get("AutoStart").and_then(Value::as_bool) == Some(true) {
        state.engine.start(id);
    }
}

/// Saves each file of the legacy `effect-profiles` folder as an OpenRGB profile (unless one
/// with that name exists) and renames it to `.bak`.
pub fn migrate_legacy(state: &State) {
    let Some(files) = &state.files else { return };
    let Ok(entries) = std::fs::read_dir(files.legacy_profiles_dir()) else {
        return;
    };
    let existing = state.host.profiles();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || path.extension().is_some_and(|e| e == "bak") {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if !existing.contains(&name) {
            let json: Value = std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default();
            if !state.host.save_profile(&name, &json) {
                state.log(
                    LogLevel::Warning,
                    format!("Exception during profile migration: cannot save {name}"),
                );
            }
        }
        let mut bak = path.clone().into_os_string();
        bak.push(".bak");
        if let Err(e) = std::fs::rename(&path, bak) {
            state.log(
                LogLevel::Warning,
                format!("Exception during profile migration: {e}"),
            );
        }
    }
}
