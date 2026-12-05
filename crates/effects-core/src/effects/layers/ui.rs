//! The Layers settings area: a tab per group (`Layers.ui` / `LayerGroupEntry.ui`) with its
//! layers (`LayerEntry.ui`), plus the first tab holding the help text and "New group".

use super::Layers;
use super::model::{Group, Layer};
use crate::color::BlendFn;
use crate::effect::Ids;
use crate::i18n::tr;
use crate::info::Category;
use crate::registry;
use openrgb_plugin_core::ui::{Combo, Item, Menu, MenuEntry, Page, Panel, Tabs, Tool};

const CTX: &str = "Layers";
const GROUP: &str = "LayerGroupEntry";
const ENTRY: &str = "LayerEntry";
/// Page key of the first tab.
pub const HOME: &str = "home";

fn blend_combo(id: String, label: String, value: i64) -> Item {
    Item::Combo(Combo {
        id,
        label,
        options: BlendFn::NAMES.iter().map(|n| tr("ColorUtils", n)).collect(),
        value,
        tooltip: String::new(),
    })
}

fn tool(id: String, label: &str, tooltip: String) -> Item {
    Item::Tool(Tool {
        id,
        label: label.into(),
        tooltip,
        ..Tool::default()
    })
}

/// The effect list of a group (`EffectList::AddEffectsMenus`, no start/stop button).
fn effect_menu(id: String) -> Item {
    let entries = Category::ALL
        .iter()
        .map(|cat| MenuEntry {
            id: String::new(),
            label: tr("RGBEffect", cat.name()),
            entries: registry::by_category(*cat)
                .into_iter()
                .map(|r| MenuEntry {
                    id: format!("add:{}", r.info.class_name),
                    label: tr(r.info.class_name, r.info.ui_name),
                    entries: Vec::new(),
                })
                .collect(),
        })
        .filter(|m| !m.entries.is_empty())
        .collect();
    Item::Menu(Menu {
        id,
        label: tr("EffectList", "Effects..."),
        entries,
        searchable: true,
        tooltip: String::new(),
        ..Menu::default()
    })
}

/// One layer row: blend mode, effect class name (as the C++ shows it), edit, move, remove.
fn layer_row(ids: &Ids, layer: &Layer) -> Item {
    let id = |s: &str| ids.id(&format!("l{}.{s}", layer.id));
    Item::Panel(Panel {
        horizontal: true,
        items: vec![
            Item::Label {
                id: String::new(),
                text: layer.inst.info().class_name.into(),
            },
            blend_combo(id("composer"), String::new(), layer.composer),
            tool(id("edit"), "⚙", tr(ENTRY, "Edit layer settings")),
            tool(id("up"), "▲", tr(ENTRY, "Move up")),
            tool(id("down"), "▼", tr(ENTRY, "Move down")),
            tool(id("remove"), "✕", tr(ENTRY, "Remove layer")),
        ],
        ..Panel::default()
    })
}

fn group_page(ids: &Ids, group: &Group) -> Page {
    let id = |s: &str| ids.id(&format!("g{}.{s}", group.id));
    // C++ grid: composer (row 0), effect list | delete | clear (row 1), layers (row 3).
    let items = vec![
        Item::Panel(Panel {
            form: true,
            items: vec![blend_combo(
                id("composer"),
                tr(GROUP, "Group composer function"),
                group.composer,
            )],
            ..Panel::default()
        }),
        Item::Panel(Panel {
            horizontal: true,
            items: vec![
                effect_menu(id("add")),
                Item::Button {
                    id: id("remove"),
                    label: tr(GROUP, "Delete group"),
                },
                Item::Button {
                    id: id("clear"),
                    label: tr(GROUP, "Clear"),
                },
            ],
            ..Panel::default()
        }),
        Item::Scroll(openrgb_plugin_core::ui::Scroll {
            id: id("layers"),
            stretch: true,
            items: group.layers.iter().map(|l| layer_row(ids, l)).collect(),
        }),
    ];
    Page {
        key: format!("g{}", group.id),
        title: format!("{} {}", tr(CTX, "Group"), group.number),
        header: Vec::new(),
        items,
        disabled: false,
    }
}

/// The settings area.
pub fn items(layers: &Layers, ids: &Ids) -> Vec<Item> {
    let mut pages = vec![Page {
        key: HOME.into(),
        title: String::new(),
        header: vec![tool(
            ids.id("new_group"),
            &tr(CTX, "New group"),
            String::new(),
        )],
        items: vec![Item::Label {
            id: String::new(),
            text: tr(
                CTX,
                "Combine multiple effects within a group, and combine groups together",
            ),
        }],
        disabled: false,
    }];
    pages.extend(layers.groups.iter().map(|g| group_page(ids, g)));
    vec![Item::Tabs(Tabs {
        id: ids.id("groups"),
        pages,
        current: layers.current_tab.clone(),
        stretch: true,
        position: String::new(),
        ..Tabs::default()
    })]
}

/// What a local item id addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'a> {
    /// Group `id`'s item
    Group(u64, &'a str),
    /// Layer `id`'s row or window item
    Layer(u64, &'a str),
    /// Anything else (`groups`, `new_group`)
    Other(&'a str),
}

/// Parses a local item id.
pub fn parse(id: &str) -> Target<'_> {
    fn split(rest: &str) -> Option<(u64, &str)> {
        let (n, item) = rest.split_once('.')?;
        Some((n.parse().ok()?, item))
    }
    if let Some((g, item)) = id.strip_prefix('g').and_then(split) {
        return Target::Group(g, item);
    }
    if let Some((l, item)) = id.strip_prefix('l').and_then(split) {
        return Target::Layer(l, item);
    }
    Target::Other(id)
}
