//! The C++ plugin's icon font (`OpenRGBPlugins.ttf`, `OpenRGBPluginsFont`): registered once
//! with the tab's form, then named by the tool buttons that draw its glyphs.

use openrgb_plugin::ui::{FontFile, Item, Toggle, Tool};

/// Name the buttons use for the font.
pub const FONT: &str = "openrgb-plugins";
/// `QFont(family, 13)` in `OpenRGBPluginsFont::Get`.
const POINT_SIZE: u32 = 13;

/// Glyphs of `OpenRGBPluginsFont::Glyph` the plugin draws.
pub mod glyph {
    /// `arrows_exchange` (reverse)
    pub const ARROWS_EXCHANGE: char = '\u{E00E}';
    /// `check_o` (enabled device)
    pub const CHECK_O: char = '\u{E01F}';
    /// `check` (disabled device)
    pub const CHECK: char = '\u{E021}';
    /// `chevron_down` (description collapsed)
    pub const CHEVRON_DOWN: char = '\u{E030}';
    /// `chevron_up` (description expanded)
    pub const CHEVRON_UP: char = '\u{E039}';
    /// `close` (remove effect)
    pub const CLOSE: char = '\u{E03D}';
    /// `play_track_next_o` (start/stop all)
    pub const PLAY_TRACK_NEXT_O: char = '\u{E0A5}';
    /// `rename`
    pub const RENAME: char = '\u{E0C4}';
    /// `sun` (brightness)
    pub const SUN: char = '\u{E0E5}';
    /// `toggle_off` (stopped effect)
    pub const TOGGLE_OFF: char = '\u{E0F0}';
    /// `toggle_on` (running effect)
    pub const TOGGLE_ON: char = '\u{E0F1}';
    /// `tv` (preview)
    pub const TV: char = '\u{E0FB}';
}

/// The item registering the font; put it before any item using [`FONT`].
#[must_use]
pub fn font_item() -> Item {
    Item::Font(FontFile {
        name: FONT.into(),
        size: POINT_SIZE,
        data: include_bytes!("../../assets/OpenRGBPlugins.ttf").to_vec(),
    })
}

/// A tool button showing one glyph.
#[must_use]
pub fn tool(id: impl Into<String>, glyph: char, tooltip: impl Into<String>) -> Item {
    Item::Tool(Tool {
        id: id.into(),
        label: glyph.to_string(),
        tooltip: tooltip.into(),
        font: FONT.into(),
    })
}

/// A checkable tool button showing one glyph.
#[must_use]
pub fn toggle(id: impl Into<String>, glyph: char, value: bool, tooltip: impl Into<String>) -> Item {
    Item::Toggle(Toggle {
        id: id.into(),
        label: glyph.to_string(),
        value,
        tooltip: tooltip.into(),
        font: FONT.into(),
        stretch: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_is_a_truetype_file() {
        let Item::Font(f) = font_item() else {
            panic!("not a font item");
        };
        assert_eq!(&f.data[..4], &[0, 1, 0, 0], "TrueType magic");
        assert_eq!(f.name, FONT);
    }
}
