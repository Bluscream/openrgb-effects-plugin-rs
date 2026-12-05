//! Gif Player: plays a GIF file on the devices.
//!
//! The C++ plays the file with a `QMovie` and samples `currentImage()` each frame. Here the
//! frames are decoded once (fully composited, as `QMovie` shows them) and the current one is
//! chosen from the elapsed time since loading, looping forever. Frames are scaled with
//! nearest-neighbour sampling at pixel centres, like `QImage::scaled` (`FastTransformation`).
//! A frame delay of 0 is shown for 0 ms (skipped), as `QMovie` advances immediately.

use crate::color::Color;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::i18n::tr;
use crate::info::{Category, EffectInfo};
use crate::zone::Zone;
use image::AnimationDecoder;
use openrgb_plugin_core::ui::{Canvas, Event, FileDialog, Image, Item};
use serde_json::{Value, json};
use std::path::Path;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Use GIFs to create your own effect",
    supports_random: false,
    has_custom_settings: true,
    ..EffectInfo::new("GIFPlayer", "Gif Player", Category::Special)
};

/// One decoded frame: RGBA pixels and how long it shows.
#[derive(Debug, Clone)]
struct Frame {
    rgba: Vec<u8>,
    delay_ms: u64,
}

/// A decoded animation.
#[derive(Debug, Clone)]
struct Movie {
    width: usize,
    height: usize,
    frames: Vec<Frame>,
    total_ms: u64,
}

impl Movie {
    fn decode(bytes: &[u8]) -> Option<Self> {
        let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
        let mut frames = Vec::new();
        let (mut width, mut height) = (0, 0);
        for f in decoder.into_frames() {
            let f = f.ok()?;
            let (num, den) = f.delay().numer_denom_ms();
            let delay_ms = u64::from(num) / u64::from(den.max(1));
            let buf = f.into_buffer();
            width = usize::try_from(buf.width()).ok()?;
            height = usize::try_from(buf.height()).ok()?;
            frames.push(Frame {
                rgba: buf.into_raw(),
                delay_ms,
            });
        }
        if frames.is_empty() || width == 0 || height == 0 {
            return None;
        }
        let total_ms = frames.iter().map(|f| f.delay_ms).sum();
        Some(Self {
            width,
            height,
            frames,
            total_ms,
        })
    }

    /// The frame showing `elapsed` milliseconds after the start.
    fn frame_at(&self, elapsed: u64) -> usize {
        if self.total_ms == 0 {
            return 0;
        }
        let mut t = elapsed % self.total_ms;
        for (i, f) in self.frames.iter().enumerate() {
            if t < f.delay_ms {
                return i;
            }
            t -= f.delay_ms;
        }
        self.frames.len() - 1
    }

    /// Pixel of frame `index` scaled to `w` x `h` (`image.scaled(w, h)`, nearest).
    fn pixel(&self, index: usize, col: usize, row: usize, cols: usize, rows: usize) -> Color {
        let sx = ((2 * col + 1) * self.width) / (2 * cols.max(1));
        let sy = ((2 * row + 1) * self.height) / (2 * rows.max(1));
        let at = (sy * self.width + sx) * 4;
        let p = &self.frames[index].rgba[at..at + 4];
        // QColor of an ARGB pixel: transparent pixels keep their RGB (black in GIFs).
        Color::new(p[0], p[1], p[2])
    }
}

/// Gif Player.
#[derive(Debug, Default)]
pub struct GifPlayer {
    file_name: String,
    movie: Option<Movie>,
    started_ms: Option<u64>,
    shown: Option<usize>,
    preview: Option<Image>,
}

impl GifPlayer {
    /// `Load(file)`: an empty name changes nothing; an unreadable file keeps the name and
    /// shows nothing (an invalid `QMovie`).
    fn load_file(&mut self, file: &str) {
        if file.is_empty() {
            return;
        }
        file.clone_into(&mut self.file_name);
        self.movie = std::fs::read(Path::new(file))
            .ok()
            .and_then(|b| Movie::decode(&b));
        self.started_ms = None;
        self.shown = None;
    }
}

impl Effect for GifPlayer {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let Some(movie) = &self.movie else { return };
        let now = ctx.services.clock.millis();
        let start = *self.started_ms.get_or_insert(now);
        let index = movie.frame_at(now.saturating_sub(start));
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let width = zone.leds();
                for i in 0..width {
                    zone.set_led(i, movie.pixel(index, i, 0, width, 1));
                }
            } else if zone.shape.is_matrix() {
                let (width, height) = (zone.shape.width, zone.shape.height);
                for h in 0..height {
                    for w in 0..width {
                        zone.set_cell(w, h, movie.pixel(index, w, h, width, height));
                    }
                }
            }
        }
        if self.shown != Some(index) {
            self.shown = Some(index);
            self.preview = Some(Image {
                width: u32::try_from(movie.width).unwrap_or(0),
                height: u32::try_from(movie.height).unwrap_or(0),
                rgba: movie.frames[index].rgba.clone(),
            });
        }
    }

    fn canvas(&mut self) -> Option<(&'static str, Image)> {
        self.preview.take().map(|i| ("movie", i))
    }

    fn save(&self) -> Value {
        json!({ "fileName": self.file_name })
    }

    fn load(&mut self, settings: &Value) {
        if let Some(f) = settings.get("fileName").and_then(Value::as_str) {
            self.load_file(f);
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let c = INFO.class_name;
        vec![
            Item::Button {
                id: ids.id("choose_gif_file"),
                label: tr(c, "Choose GIF file"),
            },
            Item::Canvas(Canvas {
                id: ids.id("movie"),
                width: 128,
                height: 128,
                scale: true,
                ..Canvas::default()
            }),
        ]
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        if event.id != "choose_gif_file" {
            return;
        }
        let c = INFO.class_name;
        let dialog = FileDialog {
            title: tr(c, "Open GIF file"),
            filter: tr(c, "GIF Files (*.gif)"),
            directory: String::new(),
            save: false,
        };
        // A cancelled dialog returns an empty name, which Load ignores.
        if let Some(path) = ui.pick_file(&dialog) {
            self.load_file(&path.to_string_lossy());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::FixedClock;
    use crate::testing::Harness;
    use crate::zone::ZoneShape;
    use image::codecs::gif::GifEncoder;
    use image::{Delay, Frame as ImgFrame, RgbaImage};
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    /// A 2 x 1 GIF: frame 1 red|blue for 100 ms, frame 2 green|green for 200 ms.
    fn gif() -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut out);
            let f1 = RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
            let f2 = RgbaImage::from_raw(2, 1, vec![0, 255, 0, 255, 0, 255, 0, 255]).unwrap();
            enc.encode_frames([
                ImgFrame::from_parts(f1, 0, 0, Delay::from_numer_denom_ms(100, 1)),
                ImgFrame::from_parts(f2, 0, 0, Delay::from_numer_denom_ms(200, 1)),
            ])
            .unwrap();
        }
        out
    }

    #[test]
    fn frames_follow_their_delays_and_scale_to_zones() {
        let dir = std::env::temp_dir().join(format!("gifplayer-{}", fastrand::u64(..)));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.gif");
        std::fs::write(&path, gif()).unwrap();
        let clock = Arc::new(FixedClock::default());
        let mut h = Harness::new("GIFPlayer", vec![ZoneShape::linear(4)]);
        h.services.clock = clock.clone();
        h.effect.load(&json!({"fileName": path.to_string_lossy()}));
        h.frames(1);
        assert_eq!(h.led(0, 0), Color::new(255, 0, 0));
        assert_eq!(h.led(0, 1), Color::new(255, 0, 0));
        assert_eq!(h.led(0, 3), Color::new(0, 0, 255));
        clock.millis.store(150, Ordering::Relaxed);
        h.frames(1);
        assert_eq!(h.led(0, 0), Color::new(0, 255, 0));
        // 300 ms loop: 320 ms is frame 1 again.
        clock.millis.store(320, Ordering::Relaxed);
        h.frames(1);
        assert_eq!(h.led(0, 3), Color::new(0, 0, 255));
        assert_eq!(h.effect.save(), json!({"fileName": path.to_string_lossy()}));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_files_keep_the_name_and_draw_nothing() {
        let mut g = GifPlayer::default();
        g.load(&json!({"fileName": "Z:/nope.gif"}));
        assert!(g.movie.is_none());
        assert_eq!(g.save()["fileName"], "Z:/nope.gif");
    }
}
