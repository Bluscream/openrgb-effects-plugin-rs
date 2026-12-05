//! The device list (`DeviceList`, `DeviceListItem`, `ZoneListItem`): which zones the shown
//! effect drives, their direction and brightness.

use super::{ids, label, row, t};
use crate::state::State;
use effects_core::engine::{LiveZone, ZoneKey};
use openrgb_plugin::ui::{Event, Item, Panel, Scroll, Slider, Toggle, Update};

const LIST: &str = "DeviceList";
const ITEM: &str = "DeviceListItem";

/// The right-hand column: toolbar and scrollable device rows.
pub fn column(state: &State) -> Item {
    Item::Panel(Panel {
        id: "devices.column".into(),
        fill: true,
        items: vec![
            row(
                "devices.bar",
                vec![
                    Item::Toggle(Toggle {
                        id: ids::SHOW_BRIGHTNESS.into(),
                        label: "☀".into(),
                        value: state.show_brightness,
                        tooltip: t(LIST, "Toggle brightness sliders"),
                    }),
                    Item::Toggle(Toggle {
                        id: ids::SELECT_ALL.into(),
                        label: t(LIST, "Select all"),
                        value: state.select_all,
                        tooltip: String::new(),
                    }),
                    Item::Toggle(Toggle {
                        id: ids::REVERSE_ALL.into(),
                        label: t(LIST, "Reverse all"),
                        value: state.reverse_all,
                        tooltip: String::new(),
                    }),
                ],
            ),
            Item::Scroll(Scroll {
                id: ids::DEVICES.into(),
                stretch: true,
                items: rows(state),
            }),
        ],
        ..Panel::default()
    })
}

fn toggle(id: String, text: &str, value: bool, tooltip: String) -> Item {
    Item::Toggle(Toggle {
        id,
        label: text.into(),
        value,
        tooltip,
    })
}

fn brightness(id: String, value: u32) -> Item {
    Item::Slider(Slider {
        id,
        value: value.into(),
        max: 100,
        ..Slider::default()
    })
}

/// One framed block per controller, with its zones below when it has several.
fn rows(state: &State) -> Vec<Item> {
    let zones = state.engine.zones();
    let selected = selected(state);
    let add = t(ITEM, "Add to current effect");
    let flip = t(ITEM, "Change direction");
    state
        .devices
        .iter()
        .enumerate()
        .map(|(n, group)| {
            let all_on = group
                .zones
                .iter()
                .all(|z| selected.contains(&zones[*z].key));
            let all_rev = group.zones.iter().all(|z| zones[*z].reverse);
            let mut title = group.name.clone();
            if !group.has_direct {
                title = format!("⚠ {title}");
            }
            let mut items = vec![row(
                format!("dev.{n}.row"),
                vec![
                    label("", title),
                    toggle(ids::device(n, "enable"), "✔", all_on, add.clone()),
                    toggle(ids::device(n, "reverse"), "⇄", all_rev, flip.clone()),
                ],
            )];
            if state.show_brightness {
                items.push(brightness(
                    ids::device(n, "brightness"),
                    zones[group.zones[0]].brightness,
                ));
            }
            if group.zones.len() > 1 {
                for z in &group.zones {
                    items.extend(zone_row(state, &zones[*z], *z, &selected, &add, &flip));
                }
            }
            Item::Panel(Panel {
                id: format!("dev.{n}.frame"),
                title: " ".into(),
                items,
                ..Panel::default()
            })
        })
        .collect()
}

fn zone_row(
    state: &State,
    zone: &LiveZone,
    index: usize,
    selected: &[ZoneKey],
    add: &str,
    flip: &str,
) -> Vec<Item> {
    let mut items = vec![row(
        format!("zone.{index}.row"),
        vec![
            label("", format!("• {}", zone.display_name)),
            toggle(
                ids::zone(index, "enable"),
                "✔",
                selected.contains(&zone.key),
                add.to_owned(),
            ),
            toggle(
                ids::zone(index, "reverse"),
                "⇄",
                zone.reverse,
                flip.to_owned(),
            ),
        ],
    )];
    if state.show_brightness {
        items.push(brightness(ids::zone(index, "brightness"), zone.brightness));
    }
    items
}

/// The shown effect's zones (empty on the placeholder tab).
fn selected(state: &State) -> Vec<ZoneKey> {
    state
        .current
        .map(|id| state.engine.assignment(id).zones)
        .unwrap_or_default()
}

/// Rebuilds the rows (device list changed, sliders toggled) and the enabled state.
pub fn rebuild(state: &State) {
    state
        .host
        .update_ui(&Update::items(ids::DEVICES, rows(state)));
    sync_enabled(state);
}

/// Disables the list on the placeholder tab (`DisableControls`).
pub fn sync_enabled(state: &State) {
    let on = state.current.is_some();
    for id in [ids::DEVICES, ids::SELECT_ALL, ids::REVERSE_ALL] {
        state.host.update_ui(&Update::enabled(id, on));
    }
}

/// Gives the shown effect `keys` (in list order) — `on_device_list_SelectionChanged`.
fn assign(state: &State, keys: &[ZoneKey]) {
    if let Some(id) = state.current {
        let ordered: Vec<ZoneKey> = state
            .zone_keys
            .iter()
            .filter(|k| keys.contains(k))
            .copied()
            .collect();
        state.engine.assign(id, &ordered);
    }
}

/// An event of the toolbar or a row. Returns whether the rows must be rebuilt.
pub fn on_event(state: &mut State, target: ids::Target<'_>, event: &Event) -> bool {
    let on = event.value_bool().unwrap_or(false);
    match target {
        ids::Target::Global(ids::SHOW_BRIGHTNESS) => {
            state.show_brightness = on;
            true
        }
        ids::Target::Global(ids::SELECT_ALL) => {
            state.select_all = on;
            let keys = if on { state.direct_keys() } else { Vec::new() };
            assign(state, &keys);
            true
        }
        ids::Target::Global(ids::REVERSE_ALL) => {
            state.reverse_all = on;
            for key in &state.zone_keys {
                state.engine.set_zone(*key, Some(on), None);
            }
            assign(state, &selected(state));
            true
        }
        ids::Target::Device(n, what) => {
            let keys: Vec<ZoneKey> = state
                .devices
                .get(n)
                .map(|g| g.zones.iter().map(|z| state.zone_keys[*z]).collect())
                .unwrap_or_default();
            on_zones(state, &keys, what, event)
        }
        ids::Target::Zone(n, what) => {
            let keys: Vec<ZoneKey> = state.zone_keys.get(n).copied().into_iter().collect();
            on_zones(state, &keys, what, event)
        }
        _ => false,
    }
}

fn on_zones(state: &State, keys: &[ZoneKey], what: &str, event: &Event) -> bool {
    match what {
        "enable" => {
            let on = event.value_bool().unwrap_or(false);
            let mut now = selected(state);
            now.retain(|k| !keys.contains(k));
            if on {
                now.extend_from_slice(keys);
            }
            assign(state, &now);
            true
        }
        "reverse" => {
            let on = event.value_bool().unwrap_or(false);
            for k in keys {
                state.engine.set_zone(*k, Some(on), None);
            }
            assign(state, &selected(state));
            true
        }
        "brightness" => {
            let value = event
                .value_int()
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(100);
            for k in keys {
                state.engine.set_zone(*k, None, Some(value));
            }
            false
        }
        _ => false,
    }
}
