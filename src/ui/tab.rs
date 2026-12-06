//! The tab's layout, the effect list and the "Effects..." menu (`OpenRGBEffectTab`,
//! `EffectList`, `EffectTabHeader`): three resizable columns — the effect list, the shown
//! effect's page and the device list — whose widths are kept in the plugin settings.

use super::{icons, ids, label, page, t};
use crate::state::State;
use effects_core::info::Category;
use effects_core::registry;
use openrgb_plugin::ui::{Form, Item, Menu, MenuEntry, Page, Panel, Scroll, Split, Tabs, Update};

/// Width of one tool button in an effect-list row (start/stop, rename, close) with its spacing.
const ROW_BUTTON: u32 = 44;
/// Row frame and margins, the list's frame and its vertical scroll bar.
const ROW_CHROME: u32 = 48;
/// Average character width of the row font, in pixels.
const CHAR_WIDTH: u32 = 7;

/// Width the effect list needs so a row shows chars characters of the effect name next to its
/// three buttons. Below that the name is cut to its first letter and an ellipsis, and the list
/// scrolls sideways.
#[must_use]
pub const fn list_width_for(chars: u32) -> u32 {
    3 * ROW_BUTTON + ROW_CHROME + chars * CHAR_WIDTH
}

/// Default column widths: list (room for "Audio Visualizer"-length names), page (takes the
/// rest), devices. The device column fits typical device and zone names at a 1280 px window.
pub const DEFAULT_COLUMNS: [u32; 3] = [list_width_for(17), 0, 380];
/// Smallest column widths; the list keeps room for about ten characters of a name.
pub const MIN_COLUMNS: [u32; 3] = [list_width_for(10), 380, 260];

/// The column widths to start with: the saved ones when they are complete, else the defaults.
#[must_use]
pub fn column_sizes(saved: &[u32]) -> Vec<u32> {
    if saved.len() == DEFAULT_COLUMNS.len() && saved.iter().all(|w| *w > 0) {
        saved
            .iter()
            .zip(MIN_COLUMNS)
            .map(|(w, min)| (*w).max(min))
            .collect()
    } else {
        DEFAULT_COLUMNS.to_vec()
    }
}

/// The whole tab.
pub fn form(state: &State) -> Form {
    Form {
        items: vec![
            icons::font_item(),
            Item::Split(Split {
                id: ids::COLUMNS.into(),
                items: vec![
                    list_column(state),
                    Item::Tabs(Tabs {
                        id: ids::TABS.into(),
                        pages: pages(state),
                        current: current_key(state),
                        stretch: true,
                        hide_bar: true,
                        ..Tabs::default()
                    }),
                    super::devices::column(state),
                ],
                sizes: column_sizes(&state.settings.effects_tab_columns),
                min_sizes: MIN_COLUMNS.to_vec(),
                stretch: true,
                ..Split::default()
            }),
        ],
    }
}

/// `EffectList`: start/stop-all and the "Effects..." menu over one row per effect.
fn list_column(state: &State) -> Item {
    Item::Panel(Panel {
        items: vec![
            Item::Panel(Panel {
                horizontal: true,
                frame: true,
                items: vec![
                    icons::tool(
                        ids::TOGGLE_ALL,
                        icons::glyph::PLAY_TRACK_NEXT_O,
                        t("EffectList", "Start/Stop all effects"),
                    ),
                    Item::Menu(Menu {
                        id: ids::MENU.into(),
                        label: t("EffectList", "Effects..."),
                        entries: menu_entries(),
                        searchable: true,
                        stretch: true,
                        ..Menu::default()
                    }),
                ],
                ..Panel::default()
            }),
            Item::Scroll(Scroll {
                id: ids::LIST.into(),
                stretch: true,
                items: rows(state),
            }),
        ],
        stretch: true,
        ..Panel::default()
    })
}

/// One clickable row per effect, in tab order.
fn rows(state: &State) -> Vec<Item> {
    state
        .engine
        .ids()
        .into_iter()
        .filter_map(|id| page::list_row(state, id))
        .collect()
}

/// The key of the page to show.
pub fn current_key(state: &State) -> String {
    state
        .current
        .map_or_else(|| ids::HOME.to_owned(), ids::page_key)
}

/// The placeholder page and one page per effect, in tab order.
pub fn pages(state: &State) -> Vec<Page> {
    let mut pages = vec![home()];
    for id in state.engine.ids() {
        if let Some(p) = page::page(state, id) {
            pages.push(p);
        }
    }
    pages
}

/// Pushes the effect list and the pages (new or removed effects, renamed or started ones,
/// another effect shown).
pub fn refresh(state: &State) {
    state.host.update_ui(&Update {
        id: ids::TABS.into(),
        pages: Some(pages(state)),
        current: Some(current_key(state)),
        ..Update::default()
    });
    state.host.update_ui(&Update::items(ids::LIST, rows(state)));
}

fn home() -> Page {
    Page {
        key: ids::HOME.into(),
        title: String::new(),
        header: Vec::new(),
        items: vec![label(
            "",
            t(
                "OpenRGBEffectTab",
                "No effects added yet.\n Please select one from the list to get started.",
            ),
        )],
        disabled: false,
    }
}

/// Category submenus sorted by name, then "Settings" (`AddEffectsMenus` + global menu).
fn menu_entries() -> Vec<MenuEntry> {
    let mut entries: Vec<MenuEntry> = Category::ALL
        .iter()
        .map(|cat| MenuEntry {
            id: String::new(),
            label: t("RGBEffect", cat.name()),
            entries: registry::by_category(*cat)
                .into_iter()
                .map(|r| MenuEntry {
                    id: format!("add:{}", r.info.class_name),
                    label: t(r.info.class_name, r.info.ui_name),
                    entries: Vec::new(),
                })
                .collect(),
        })
        .filter(|m| !m.entries.is_empty())
        .collect();
    entries.push(MenuEntry {
        id: "settings".into(),
        label: t("OpenRGBEffectTab", "Settings"),
        entries: Vec::new(),
    });
    entries
}

/// Enables the start/stop-all button only while effects exist.
pub fn sync_toggle_all(state: &State) {
    state.host.update_ui(&Update::enabled(
        ids::TOGGLE_ALL,
        !state.engine.ids().is_empty(),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_columns_are_used_when_complete_and_kept_above_the_minimum() {
        assert_eq!(column_sizes(&[]), DEFAULT_COLUMNS.to_vec());
        assert_eq!(column_sizes(&[300, 700]), DEFAULT_COLUMNS.to_vec());
        assert_eq!(column_sizes(&[300, 0, 400]), DEFAULT_COLUMNS.to_vec());
        assert_eq!(column_sizes(&[300, 700, 400]), vec![300, 700, 400]);
        assert_eq!(column_sizes(&[10, 10, 10]), MIN_COLUMNS.to_vec());
    }

    #[test]
    fn effect_list_leaves_room_for_names() {
        // The three row buttons alone take 132 px; the list must leave room for text too.
        assert!(MIN_COLUMNS[0] > 3 * ROW_BUTTON + ROW_CHROME + 5 * CHAR_WIDTH);
        assert!(DEFAULT_COLUMNS[0] >= list_width_for(16)); // "Audio Visualizer"
        assert!(DEFAULT_COLUMNS[0] > MIN_COLUMNS[0]);
    }
}
