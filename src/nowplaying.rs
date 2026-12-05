//! "Use now-playing colours": effects with the option take the album-art palette whenever the
//! track changes (`OpenRGBEffectPage::ApplyNowPlayingColors`).

use crate::state::State;
use effects_core::color::Color;
use effects_core::info::BaseField;

/// The palette repeated to `count` colours (`NowPlayingService::PaletteRGB`); empty when no
/// palette is known.
#[must_use]
pub fn palette_rgb(palette: &[Color], count: usize) -> Vec<Color> {
    if palette.is_empty() {
        return Vec::new();
    }
    (0..count).map(|i| palette[i % palette.len()]).collect()
}

/// Replaces effect `id`'s colours with the current palette and updates its pickers.
pub fn apply_palette(state: &State, id: u64) {
    let palette = state.engine.services().now_playing().palette;
    let applied = state.engine.with(id, |i| {
        let colors = palette_rgb(&palette, i.base.user_colors.len());
        if colors.is_empty() {
            return false;
        }
        i.set(BaseField::UserColors, |b| b.user_colors = colors);
        true
    });
    if applied == Some(true) {
        crate::ui::page::sync_colors(state, id);
    }
}

/// The track changed: every effect using the palette takes it.
#[expect(
    dead_code,
    reason = "called by the media service subscription, ported in a later batch"
)]
pub fn track_changed(state: &State) {
    for id in state.engine.ids() {
        if state.engine.with(id, |i| i.base.now_playing) == Some(true) {
            apply_palette(state, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_repeats_to_the_colour_count() {
        let p = [Color::new(1, 0, 0), Color::new(2, 0, 0)];
        assert_eq!(palette_rgb(&p, 3), vec![p[0], p[1], p[0]]);
        assert_eq!(palette_rgb(&[], 3), Vec::<Color>::new());
    }
}
