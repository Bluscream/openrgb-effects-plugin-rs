//! The device list (`DeviceList`, `DeviceListItem`, `ZoneListItem`): which zones the shown
//! effect drives, their direction and brightness.

use super::{icons, ids, label, row, t};
use crate::state::State;
use effects_core::engine::{LiveZone, ZoneKey};
use openrgb_plugin::ui::{Event, Item, Panel, Scroll, Slider, Toggle, Update};

const LIST: &str = "DeviceList";
const ITEM: &str = "DeviceListItem";
/// Characters of a device or zone name shown on its one line.
const DEVICE_NAME_CHARS: usize = 30;
/// Width of the device column in pixels.
const DEVICE_COLUMN_WIDTH: u32 = 320;

/// The right-hand column: toolbar and scrollable device rows.
pub fn column(state: &State) -> Item {
    Item::Panel(Panel {
        id: "devices.column".into(),
        fill: true,
        // OpenRGBEffectTab: the device list frame is 300 px wide at any window size.
        width: DEVICE_COLUMN_WIDTH,
        items: vec![
            row(
                "devices.bar",
                vec![
                    icons::toggle(
                        ids::SHOW_BRIGHTNESS,
                        icons::glyph::SUN,
                        state.show_brightness,
                        t(LIST, "Toggle brightness sliders"),
                    ),
                    wide_toggle(ids::SELECT_ALL, t(LIST, "Select all"), state.select_all),
                    wide_toggle(ids::REVERSE_ALL, t(LIST, "Reverse all"), state.reverse_all),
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

/// "Select all" / "Reverse all": checkable buttons sharing the toolbar's width.
fn wide_toggle(id: &str, text: String, value: bool) -> Item {
    Item::Toggle(Toggle {
        id: id.into(),
        label: text,
        value,
        stretch: true,
        ..Toggle::default()
    })
}

/// The enable glyph follows the state (`UpdateCheckState`).
fn enable_glyph(on: bool) -> char {
    if on {
        icons::glyph::CHECK_O
    } else {
        icons::glyph::CHECK
    }
}

/// A device or zone row: the name takes the spare width, the buttons line up at the right.
fn entry(
    id: String,
    name: String,
    on: bool,
    reversed: bool,
    ids: (String, String),
    tips: (&str, &str),
) -> Item {
    row(
        id,
        vec![
            // One elided line, the full name as the tooltip.
            Item::Panel(Panel {
                stretch: true,
                items: vec![label(
                    "",
                    effects_core::engine::elide(&name, DEVICE_NAME_CHARS),
                )],
                tooltip: name,
                ..Panel::default()
            }),
            icons::toggle(ids.0, enable_glyph(on), on, tips.0),
            icons::toggle(ids.1, icons::glyph::ARROWS_EXCHANGE, reversed, tips.1),
        ],
    )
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
            let mut items = vec![entry(
                format!("dev.{n}.row"),
                title,
                all_on,
                all_rev,
                (ids::device(n, "enable"), ids::device(n, "reverse")),
                (&add, &flip),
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
                frame: true,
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
    let mut items = vec![entry(
        format!("zone.{index}.row"),
        format!("• {}", zone.display_name),
        selected.contains(&zone.key),
        zone.reverse,
        (ids::zone(index, "enable"), ids::zone(index, "reverse")),
        (add, flip),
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
