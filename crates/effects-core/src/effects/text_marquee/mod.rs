//! Text Marquee: scrolls free text and now-playing fields across matrix zones (and as a band
//! across linear ones), with real key positions on keyboards.

mod key_geometry;
mod pixel_font;

use crate::color::Color;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::i18n::tr;
use crate::info::{Base, Category, EffectInfo};
use crate::now_playing_format::{self, Fields};
use crate::palette::PALETTE_SIZE;
use crate::zone::{Zone, ZoneShape};
use fastrand::Rng;
use openrgb_plugin_core::MatrixMap;
use openrgb_plugin_core::ui::{Combo, Event, Item};
use pixel_font::{Bitmap, Fit, GLYPH_HEIGHT};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Scrolls text across keyboards and other matrix devices. Placeholders: {title} {artist} {album} {time}. Colour 1 is the text, colour 2 the background.",
    supports_random: false,
    min_speed: 1,
    max_speed: 40,
    user_colors: 2,
    has_custom_settings: true,
    ..EffectInfo::new("TextMarquee", "Text Marquee", Category::Special)
};

/// Pixels per palette colour step.
const PALETTE_BLOCK: i32 = 4;
const TEXT_MARQUEE_RIGHT: i32 = 1;
const TEXT_MARQUEE_COLORS_NOW_PLAYING: i32 = 1;

/// Key positions of one zone, cached while its map and names stay the same.
#[derive(Debug, Clone)]
struct KeyCache {
    map: Arc<[u32]>,
    names: Arc<[String]>,
    columns: Vec<f32>,
}

/// Text Marquee.
#[derive(Debug)]
pub struct TextMarquee {
    format: String,
    direction: i32,
    color_mode: i32,
    gap: i32,
    fit: Fit,
    key_positions: bool,
    masks_dirty: bool,
    text: String,
    /// Keyed by zone height; `None` is a null `QImage`
    masks: HashMap<i32, Option<Bitmap>>,
    key_columns: Vec<Option<KeyCache>>,
    palette: Vec<Color>,
    offset: f32,
}

impl Default for TextMarquee {
    fn default() -> Self {
        Self {
            format: "{artist} - {title}  {time}".into(),
            direction: 0,
            color_mode: 0,
            gap: 8,
            fit: Fit::Stretch,
            key_positions: true,
            masks_dirty: true,
            text: String::new(),
            masks: HashMap::new(),
            key_columns: Vec::new(),
            palette: Vec::new(),
            offset: 0.0,
        }
    }
}

/// `((x % w) + w) % w`, 0 for an empty (null) mask.
fn wrap(mask: Option<&Bitmap>, x: i32) -> i32 {
    match mask {
        Some(m) if m.width > 0 => x.rem_euclid(m.width),
        _ => 0,
    }
}

/// `ColumnLit`: any row of the column lit.
fn column_lit(mask: &Bitmap, col: i32) -> bool {
    (0..mask.height).any(|y| mask.get(col, y))
}

impl TextMarquee {
    /// `UpdateText`: re-format the text; drop cached masks when it changes.
    fn update_text(&mut self, ctx: &StepContext<'_>) {
        let mut fields = Fields::default();
        let uses_media =
            self.format.contains('{') || self.color_mode == TEXT_MARQUEE_COLORS_NOW_PLAYING;
        if uses_media {
            let info = ctx.services.now_playing();
            fields = Fields {
                title: info.title,
                artist: info.artist,
                album: info.album,
            };
            // PaletteRGB(PALETTE_SIZE): the palette repeated to six colours.
            self.palette = if info.palette.is_empty() {
                Vec::new()
            } else {
                (0..PALETTE_SIZE)
                    .map(|i| info.palette[i % info.palette.len()])
                    .collect()
            };
        }
        let new_text =
            now_playing_format::format(&self.format, &fields, ctx.services.clock.local_time());
        // As in the C++, a changed text leaves the dirty flag for the next frame.
        if new_text != self.text || std::mem::take(&mut self.masks_dirty) {
            self.text = new_text;
            self.masks.clear();
        }
    }

    /// `Mask(height)`: the text white-on-black for one zone height plus the trailing gap.
    fn mask(&mut self, height: i32) -> Option<&Bitmap> {
        let (text, gap, fit) = (&self.text, self.gap, self.fit);
        self.masks
            .entry(height)
            .or_insert_with(|| {
                let rendered = pixel_font::render(text, height, fit);
                let width = rendered.as_ref().map_or(0, |r| r.width) + gap;
                if width <= 0 || height <= 0 {
                    return None;
                }
                let mut mask = Bitmap::new(width, height);
                if let Some(r) = rendered {
                    for y in 0..r.height {
                        for x in 0..r.width {
                            if r.get(x, y) {
                                mask.set(x, y);
                            }
                        }
                    }
                }
                Some(mask)
            })
            .as_ref()
    }

    /// `TextColor(x)`.
    fn text_color(&self, base: &Base, x: i32) -> Color {
        if self.color_mode == TEXT_MARQUEE_COLORS_NOW_PLAYING && !self.palette.is_empty() {
            let n = i32::try_from(self.palette.len()).unwrap_or(1);
            let idx = (((x / PALETTE_BLOCK) % n) + n) % n;
            return self.palette[usize::try_from(idx).unwrap_or(0)];
        }
        base.user_colors
            .first()
            .copied()
            .unwrap_or(Color::new(255, 255, 255))
    }

    /// `KeyColumns`: real key positions of a matrix zone from its LED names (empty when it
    /// does not look like a keyboard).
    fn key_columns(&mut self, index: usize, shape: &ZoneShape) -> &[f32] {
        if self.key_columns.len() <= index {
            self.key_columns.resize(index + 1, None);
        }
        let stale = self.key_columns[index].as_ref().is_none_or(|c| {
            !Arc::ptr_eq(&c.map, &shape.map) || !Arc::ptr_eq(&c.names, &shape.led_names)
        });
        if stale {
            let cells = shape.width * shape.height;
            let names: Vec<String> = (0..cells)
                .map(|i| match shape.map.get(i).copied() {
                    Some(led) if led != MatrixMap::NO_LED => shape
                        .led_names
                        .get(led as usize)
                        .cloned()
                        .unwrap_or_default(),
                    _ => String::new(),
                })
                .collect();
            let rows = i32::try_from(shape.height).unwrap_or(0);
            let cols = i32::try_from(shape.width).unwrap_or(0);
            self.key_columns[index] = Some(KeyCache {
                map: Arc::clone(&shape.map),
                names: Arc::clone(&shape.led_names),
                columns: key_geometry::columns(&names, rows, cols),
            });
        }
        self.key_columns[index]
            .as_ref()
            .map_or(&[], |c| c.columns.as_slice())
    }

    fn draw_matrix(
        &mut self,
        base: &Base,
        index: usize,
        zone: &mut Zone<'_>,
        shift: i32,
        bg: Color,
    ) {
        let right = self.direction == TEXT_MARQUEE_RIGHT;
        let cols = i32::try_from(zone.shape.width).unwrap_or(0);
        let rows = i32::try_from(zone.shape.height).unwrap_or(0);
        let keys: Vec<f32> = if self.key_positions {
            self.key_columns(index, zone.shape).to_vec()
        } else {
            Vec::new()
        };
        let real = !keys.is_empty();
        let mask = self.mask(rows).cloned();
        for col in 0..cols {
            for row in 0..rows {
                let cell = usize::try_from(row * cols + col).unwrap_or(0);
                let led = zone
                    .shape
                    .map
                    .get(cell)
                    .copied()
                    .unwrap_or(MatrixMap::NO_LED);
                if led == MatrixMap::NO_LED {
                    continue;
                }
                #[allow(clippy::cast_possible_truncation)] // floor(x + 0.5f) of key positions
                let x = if real {
                    (keys[cell] + 0.5).floor() as i32
                } else {
                    col
                };
                let mx = wrap(mask.as_ref(), if right { x - shift } else { x + shift });
                let lit = mask.as_ref().is_some_and(|m| m.get(mx, row));
                let c = if lit { self.text_color(base, mx) } else { bg };
                zone.set_mapped(led, c);
            }
        }
    }

    fn draw_band(&mut self, base: &Base, zone: &mut Zone<'_>, shift: i32, bg: Color) {
        let right = self.direction == TEXT_MARQUEE_RIGHT;
        let mask = self.mask(GLYPH_HEIGHT).cloned();
        let count = zone.leds();
        for i in 0..count {
            let pos = i32::try_from(if zone.reverse { count - i - 1 } else { i }).unwrap_or(0);
            let mx = wrap(mask.as_ref(), if right { pos - shift } else { pos + shift });
            let lit = mask.as_ref().is_some_and(|m| column_lit(m, mx));
            let c = if lit { self.text_color(base, mx) } else { bg };
            zone.set_led(i, c);
        }
    }

    fn combo(ids: &Ids, id: &str, label: &str, options: &[&str], value: i32) -> Item {
        let c = INFO.class_name;
        Item::Combo(Combo {
            id: ids.id(id),
            label: tr(c, label),
            options: options.iter().map(|o| tr(c, o)).collect(),
            value: value.into(),
            tooltip: String::new(),
        })
    }
}

/// A combo index as `setCurrentIndex` leaves it: out of range selects nothing (-1).
fn combo_index(v: i64, count: i64) -> i32 {
    if (0..count).contains(&v) {
        i32::try_from(v).unwrap_or(-1)
    } else {
        -1
    }
}

/// A JSON number as nlohmann converts it to `int` (floats truncate).
#[allow(clippy::cast_possible_truncation)]
fn json_int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))
}

impl Effect for TextMarquee {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 8;
    }

    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // C++ float maths
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        self.update_text(ctx);
        let b = ctx.base;
        let bg = if b.user_colors.len() > 1 {
            b.user_colors[1]
        } else {
            Color::BLACK
        };
        let shift = self.offset.floor() as i32;
        for (index, zone) in zones.iter_mut().enumerate() {
            if zone.shape.is_matrix() {
                self.draw_matrix(b, index, zone, shift, bg);
            } else {
                // Linear / single zones: a scrolling band, lit where any text row is lit.
                self.draw_band(b, zone, shift, bg);
            }
        }
        let fps = if b.fps == 0 { 60.0 } else { b.fps as f32 };
        self.offset += b.speed as f32 / fps;
        // Keep the offset small so it stays precise; any multiple of the period is seamless.
        let period = (pixel_font::text_width(&self.text) + self.gap) as f32;
        if period > 0.0 && self.offset >= period * 64.0 {
            self.offset %= period;
        }
    }

    fn zones_changed(&mut self, _zones: &[&ZoneShape], _rng: &mut Rng) {
        self.key_columns.clear();
    }

    fn save(&self) -> Value {
        json!({
            "format": self.format,
            "direction": self.direction,
            "color_mode": self.color_mode,
            "gap": self.gap,
            "fit": self.fit as i32,
            "key_positions": self.key_positions,
        })
    }

    fn load(&mut self, s: &Value) {
        if let Some(v) = s.get("key_positions").and_then(Value::as_bool) {
            self.key_positions = v;
        }
        if let Some(fit) = s.get("fit").and_then(json_int).and_then(Fit::from_index)
            && fit != self.fit
        {
            self.fit = fit;
            self.masks_dirty = true;
        }
        if let Some(v) = s.get("format").and_then(Value::as_str) {
            v.clone_into(&mut self.format);
        }
        if let Some(v) = s.get("direction").and_then(json_int) {
            self.direction = combo_index(v, 2);
        }
        if let Some(v) = s.get("color_mode").and_then(json_int) {
            self.color_mode = combo_index(v, 2);
        }
        if let Some(v) = s.get("gap").and_then(json_int) {
            let v = i32::try_from(v.clamp(0, 64)).unwrap_or(0);
            if v != self.gap {
                self.gap = v;
                self.masks_dirty = true;
            }
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let c = INFO.class_name;
        let t = |s: &str| tr(c, s);
        vec![
            Item::Text {
                id: ids.id("format_edit"),
                label: t("Text"),
                value: self.format.clone(),
                placeholder: String::new(),
                tooltip: t("Free text with placeholders: {title} {artist} {album} {time}"),
            },
            Self::combo(
                ids,
                "direction_combo_box",
                "Direction",
                &["Right to left", "Left to right"],
                self.direction,
            ),
            Self::combo(
                ids,
                "color_mode_combo_box",
                "Text colours",
                &["Colour 1", "Now-playing palette"],
                self.color_mode,
            ),
            Item::Int {
                id: ids.id("gap_spin_box"),
                label: t("Gap"),
                value: self.gap.into(),
                min: 0,
                max: 64,
                step: 1,
                suffix: t(" px"),
                tooltip: String::new(),
            },
            Self::combo(
                ids,
                "fit_combo_box",
                "Height",
                &["Stretch to fill", "Centre", "Top", "Bottom"],
                self.fit as i32,
            ),
            Item::Check {
                id: ids.id("key_positions_check_box"),
                label: t("Follow real key positions"),
                value: self.key_positions,
                tooltip: t(
                    "On keyboards, shift each row like the physical keys (staggered rows) so letters are not slanted",
                ),
            },
        ]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        match event.id.as_str() {
            "format_edit" => {
                if let Some(v) = event.value_str() {
                    v.clone_into(&mut self.format);
                }
            }
            "key_positions_check_box" => {
                if let Some(v) = event.value_bool() {
                    self.key_positions = v;
                }
            }
            id => {
                let Some(v) = event.value_int() else { return };
                match id {
                    "direction_combo_box" => self.direction = i32::try_from(v).unwrap_or(-1),
                    "color_mode_combo_box" => self.color_mode = i32::try_from(v).unwrap_or(-1),
                    "gap_spin_box" => {
                        self.gap = i32::try_from(v.clamp(0, 64)).unwrap_or(0);
                        self.masks_dirty = true;
                    }
                    "fit_combo_box" => {
                        if let Some(fit) = Fit::from_index(v) {
                            self.fit = fit;
                            self.masks_dirty = true;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
