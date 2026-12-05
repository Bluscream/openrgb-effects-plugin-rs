//! Where the engine's frames go: OpenRGB's devices, the preview canvases and the timing
//! labels on the effect pages.

use crate::ui::ids;
use effects_core::color::Color;
use effects_core::engine::LedSink;
use openrgb_plugin::Host;
use openrgb_plugin::ui::{Image, Update};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Preview settings the frame threads read: brightness per effect (0–100).
pub type PreviewBrightness = Arc<Mutex<HashMap<u64, u32>>>;

/// [`LedSink`] over the OpenRGB host.
pub struct HostSink {
    host: Host,
    preview_brightness: PreviewBrightness,
}

impl HostSink {
    /// A sink for `host`; preview brightness is read from `preview_brightness`.
    pub fn new(host: Host, preview_brightness: PreviewBrightness) -> Self {
        Self {
            host,
            preview_brightness,
        }
    }
}

/// `Uptime: HH:MM:SS - Draw time: X.Xms`, as the C++ page shows it.
#[must_use]
pub fn timing_text(draw_ms: f32, uptime_secs: u64) -> String {
    let (h, m, s) = (
        uptime_secs / 3600,
        (uptime_secs % 3600) / 60,
        uptime_secs % 60,
    );
    format!("Uptime: {h:02}:{m:02}:{s:02} - Draw time: {draw_ms:.1}ms")
}

impl LedSink for HostSink {
    fn set_leds(&self, controller: u64, start: u32, colors: &[Color]) {
        self.host.set_controller_leds(controller, start, colors);
    }

    fn update(&self, controller: u64) {
        self.host.update_controller(controller);
    }

    fn read(&self, controller: u64) -> Vec<Color> {
        self.host.controller_colors(controller)
    }

    fn set_direct(&self, controller: u64) {
        // Devices without a Direct mode are still driven, as in the C++ (with a warning icon).
        let _ = self.host.set_controller_mode(controller, "Direct");
    }

    // Preview sizes are at most 1024 x 1024; scaled channels stay within 0..=255.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn preview(&self, effect: u64, width: usize, height: usize, colors: &[Color]) {
        let brightness = self
            .preview_brightness
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&effect)
            .copied()
            .unwrap_or(100)
            .min(100);
        let f = f64::from(brightness) / 100.0;
        let scaled: Vec<Color> = colors
            .iter()
            .map(|c| {
                let ch = |v: u8| (f64::from(v) * f) as u8;
                Color::new(ch(c.r), ch(c.g), ch(c.b))
            })
            .collect();
        let image = Image::from_colors(width as u32, height as u32, &scaled);
        self.host.show_image(&ids::preview_canvas(effect), &image);
    }

    fn canvas(&self, effect: u64, local: &str, image: &Image) {
        self.host
            .show_image(&format!("{}{local}", ids::custom_prefix(effect)), image);
    }

    fn updates(&self, effect: u64, updates: Vec<Update>) {
        let prefix = ids::custom_prefix(effect);
        for mut u in updates {
            u.id = format!("{prefix}{}", u.id);
            self.host.update_ui(&u);
        }
    }

    fn measured(&self, effect: u64, draw_ms: f32, uptime_secs: u64) {
        self.host.update_ui(&Update::text(
            ids::page(effect, "time"),
            timing_text(draw_ms, uptime_secs),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timing_matches_the_cpp_label() {
        assert_eq!(
            timing_text(1.26, 3725),
            "Uptime: 01:02:05 - Draw time: 1.3ms"
        );
    }
}
