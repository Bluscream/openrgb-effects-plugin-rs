//! The tab's layout, the effect tabs and the "Effects..." menu (`OpenRGBEffectTab`,
//! `EffectList`, `EffectTabHeader`).

use super::{icons, ids, label, page, t};
use crate::state::State;
use effects_core::info::Category;
use effects_core::registry;
use openrgb_plugin::ui::{Form, Item, Menu, MenuEntry, Page, Tabs, Update};

/// The whole tab.
pub fn form(state: &State) -> Form {
    Form {
        items: vec![
            icons::font_item(),
            Item::Columns {
                stretch: true,
                items: vec![
                    Item::Tabs(Tabs {
                        id: ids::TABS.into(),
                        pages: pages(state),
                        current: current_key(state),
                        stretch: true,
                        position: "west".into(),
                        // EffectList / EffectTabHeader are 220 px wide.
                        header_width: HEADER_WIDTH,
                    }),
                    super::devices::column(state),
                ],
            },
        ],
    }
}

/// Width of the left-hand list rows.
const HEADER_WIDTH: u32 = 220;

/// The key of the page to show.
pub fn current_key(state: &State) -> String {
    state
        .current
        .map_or_else(|| ids::HOME.to_owned(), ids::page_key)
}

/// The placeholder page and one page per effect, in tab order.
pub fn pages(state: &State) -> Vec<Page> {
    let mut pages = vec![home(state)];
    for id in state.engine.ids() {
        if let Some(p) = page::page(state, id) {
            pages.push(p);
        }
    }
    pages
}

/// Pushes the current page list (new or removed effects, renamed or started tabs).
pub fn refresh(state: &State) {
    state.host.update_ui(&Update {
        id: ids::TABS.into(),
        pages: Some(pages(state)),
        current: Some(current_key(state)),
        ..Update::default()
    });
}

fn home(_state: &State) -> Page {
    Page {
        key: ids::HOME.into(),
        title: String::new(),
        // EffectList: start/stop-all button, then the full-width "Effects..." menu.
        header: vec![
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
        items: vec![label(
            "",
            t(
                "OpenRGBEffectTab",
                "No effects added yet.\n Please select one from the list to get started.",
            ),
        )],
        disabled: true,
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
