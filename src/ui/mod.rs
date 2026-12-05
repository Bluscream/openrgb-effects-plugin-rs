//! The Effects tab: effect tabs on the left, the device list on the right, plus the windows
//! (preview, patterns, rename, global settings).

pub mod devices;
pub mod effect_ui;
pub mod global;
pub mod icons;
pub mod ids;
pub mod page;
pub mod preview;
pub mod tab;
pub mod windows;

use effects_core::i18n::tr;
use openrgb_plugin::ui::{Item, Panel};

/// `QCoreApplication::translate(context, text)`.
#[must_use]
pub fn t(context: &str, text: &str) -> String {
    tr(context, text)
}

/// Redraws every text after the language changed (`changeEvent(LanguageChange)`).
pub fn relabel(state: &crate::state::State) {
    tab::refresh(state);
    for id in state.engine.ids() {
        page::relabel(state, id);
    }
    devices::rebuild(state);
}

/// A plain text label.
#[must_use]
pub fn label(id: impl Into<String>, text: impl Into<String>) -> Item {
    Item::Label {
        id: id.into(),
        text: text.into(),
    }
}

/// A button.
#[must_use]
pub fn button(id: impl Into<String>, text: impl Into<String>) -> Item {
    Item::Button {
        id: id.into(),
        label: text.into(),
    }
}

/// A row of items without a frame.
#[must_use]
pub fn row(id: impl Into<String>, items: Vec<Item>) -> Item {
    Item::Panel(Panel {
        id: id.into(),
        horizontal: true,
        items,
        ..Panel::default()
    })
}

/// Items that take the spare width of a row (labels pushing buttons to the right end).
#[must_use]
pub fn grow(items: Vec<Item>) -> Item {
    Item::Panel(Panel {
        stretch: true,
        items,
        ..Panel::default()
    })
}

/// A column of items without a frame.
#[must_use]
pub fn column(id: impl Into<String>, items: Vec<Item>) -> Item {
    Item::Panel(Panel {
        id: id.into(),
        items,
        ..Panel::default()
    })
}
