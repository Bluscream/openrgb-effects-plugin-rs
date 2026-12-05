//! "Use now-playing colours": effects with the option take the album-art palette whenever the
//! track changes (`OpenRGBEffectPage::ApplyNowPlayingColors`).

use crate::state::State;
use effects_core::color::Color;

/// The palette repeated to `count` colours (`NowPlayingService::PaletteRGB`); empty when no
/// palette is known.
#[must_use]
pub fn palette_rgb(palette: &[Color], count: usize) -> Vec<Color> {
    if palette.is_empty() {
        return Vec::new();
    }
    (0..count).map(|i| palette[i % palette.len()]).collect()
}

/// The album colours for `count` user colours: the palette in order, or (Rust-only option)
/// the dominant colour — the palette's first — for every one.
#[must_use]
pub fn album_colors(palette: &[Color], count: usize, dominant: bool) -> Vec<Color> {
    if dominant {
        palette_rgb(&palette[..palette.len().min(1)], count)
    } else {
        palette_rgb(palette, count)
    }
}

/// Cross-fades effect `id`'s colours to the current album colours and shows the target
/// colours in its pickers.
pub fn apply_palette(state: &State, id: u64) {
    let services = state.engine.services();
    let palette = services.now_playing().palette;
    let now = services.clock.millis();
    let applied = state.engine.with(id, |i| {
        let colors = album_colors(&palette, i.base.user_colors.len(), i.base.album_dominant);
        if colors.is_empty() {
            return None;
        }
        i.fade_colors_to(colors.clone(), now);
        Some(colors)
    });
    if let Some(Some(colors)) = applied {
        crate::ui::page::show_colors(state, id, &colors);
    }
}

/// The track changed: every effect using the palette fades to it, and every open effect
/// header shows the new track.
pub fn track_changed(state: &State) {
    for id in state.engine.ids() {
        if state.engine.with(id, |i| i.base.now_playing) == Some(true) {
            apply_palette(state, id);
        }
    }
    crate::ui::page::show_now_playing_all(state);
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

    #[test]
    fn dominant_mode_uses_the_first_colour_everywhere() {
        let p = [Color::new(9, 0, 0), Color::new(0, 9, 0)];
        assert_eq!(album_colors(&p, 3, true), vec![p[0]; 3]);
        assert_eq!(album_colors(&p, 3, false), vec![p[0], p[1], p[0]]);
        assert_eq!(album_colors(&[], 2, true), Vec::<Color>::new());
    }
}
