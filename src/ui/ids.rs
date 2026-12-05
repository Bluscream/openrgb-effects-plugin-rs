//! Item ids of the tab and the windows, and parsing them back from events.

/// The tab widget (pages only; its bar is hidden).
pub const TABS: &str = "tabs";
/// The three resizable columns.
pub const COLUMNS: &str = "columns";
/// The scrollable effect list.
pub const LIST: &str = "fx.list";
/// The placeholder page shown when no effect exists.
pub const HOME: &str = "home";
/// "Effects..." menu.
pub const MENU: &str = "fx.menu";
/// Start/stop-all button.
pub const TOGGLE_ALL: &str = "fx.toggle_all";
/// The device list scroll area.
pub const DEVICES: &str = "devices";
/// Device list toolbar toggles.
pub const SHOW_BRIGHTNESS: &str = "dev.show_brightness";
/// "Select all".
pub const SELECT_ALL: &str = "dev.select_all";
/// "Reverse all".
pub const REVERSE_ALL: &str = "dev.reverse_all";
/// Tray entries.
pub const TRAY_START: &str = "tray.start";
/// Tray entries.
pub const TRAY_STOP: &str = "tray.stop";
/// Global settings window.
pub const GLOBAL_WINDOW: &str = "win.global";

/// The page key of an effect.
#[must_use]
pub fn page_key(effect: u64) -> String {
    format!("e{effect}")
}

/// An item on an effect's page or tab header.
#[must_use]
pub fn page(effect: u64, item: &str) -> String {
    format!("e{effect}.{item}")
}

/// Prefix of an effect's custom-settings items (see [`effects_core::Ids`]).
#[must_use]
pub fn custom_prefix(effect: u64) -> String {
    format!("e{effect}.c.")
}

/// The preview window of an effect.
#[must_use]
pub fn preview_window(effect: u64) -> String {
    format!("e{effect}.win.preview")
}

/// The preview canvas of an effect.
#[must_use]
pub fn preview_canvas(effect: u64) -> String {
    format!("e{effect}.win.preview.canvas")
}

/// A device row control (`what` is `enable`, `reverse` or `brightness`).
#[must_use]
pub fn device(index: usize, what: &str) -> String {
    format!("dev.{index}.{what}")
}

/// A zone row control (`what` is `enable`, `reverse` or `brightness`).
#[must_use]
pub fn zone(index: usize, what: &str) -> String {
    format!("zone.{index}.{what}")
}

/// What an event id addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'a> {
    /// A fixed id (menu, toolbar, tabs, global window ...)
    Global(&'a str),
    /// An item of effect `id`'s page, header or windows
    Page(u64, &'a str),
    /// A device row
    Device(usize, &'a str),
    /// A zone row
    Zone(usize, &'a str),
}

/// Parses an event id.
#[must_use]
pub fn parse(id: &str) -> Target<'_> {
    fn indexed(rest: &str) -> Option<(usize, &str)> {
        let (n, what) = rest.split_once('.')?;
        Some((n.parse().ok()?, what))
    }
    if let Some(rest) = id.strip_prefix('e')
        && let Some((n, item)) = rest.split_once('.')
        && let Ok(effect) = n.parse()
    {
        return Target::Page(effect, item);
    }
    if let Some((n, what)) = id.strip_prefix("dev.").and_then(indexed) {
        return Target::Device(n, what);
    }
    if let Some((n, what)) = id.strip_prefix("zone.").and_then(indexed) {
        return Target::Zone(n, what);
    }
    Target::Global(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_parse_back() {
        assert_eq!(parse(&page(12, "speed")), Target::Page(12, "speed"));
        assert_eq!(parse(&page(3, "c.colors")), Target::Page(3, "c.colors"));
        assert_eq!(parse(&device(4, "enable")), Target::Device(4, "enable"));
        assert_eq!(parse(&zone(0, "reverse")), Target::Zone(0, "reverse"));
        assert_eq!(parse(SELECT_ALL), Target::Global(SELECT_ALL));
        assert_eq!(parse(MENU), Target::Global(MENU));
        assert_eq!(parse("effects"), Target::Global("effects"));
    }
}
