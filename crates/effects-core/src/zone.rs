//! What an effect draws on: the C++ `ControllerZone` reduced to its geometry plus a colour
//! buffer. Writes apply brightness, temperature and tint immediately, like `SetLED`, so reading
//! a colour back (Ambient smoothing, Layers) sees what the device shows.

use crate::color::{Color, apply_adjustments};
use openrgb_plugin_core::MatrixMap;
pub use openrgb_plugin_core::ZoneType;
use std::sync::Arc;

/// Geometry of a zone or segment.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZoneShape {
    /// Zone type (matrix types use `width`, `height` and `map`)
    pub zone_type: ZoneType,
    /// Number of LEDs (`leds_count()`)
    pub leds: usize,
    /// Matrix columns (0 when there is no matrix map)
    pub width: usize,
    /// Matrix rows
    pub height: usize,
    /// Row-major LED indices, `MatrixMap::NO_LED` for holes
    pub map: Arc<[u32]>,
    /// LED names of the zone's LEDs (e.g. `"Key: A"`)
    pub led_names: Arc<[String]>,
    /// Device type of the controller (e.g. `"keyboard"`)
    pub device_type: String,
}

impl ZoneShape {
    /// A linear zone.
    #[must_use]
    pub fn linear(leds: usize) -> Self {
        Self {
            zone_type: ZoneType::Linear,
            leds,
            ..Self::default()
        }
    }

    /// A single-LED-type zone (one colour for every LED).
    #[must_use]
    pub fn single(leds: usize) -> Self {
        Self {
            zone_type: ZoneType::Single,
            leds,
            ..Self::default()
        }
    }

    /// A fully populated `width` x `height` matrix, row by row.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)] // matrices are far below 4 billion LEDs
    pub fn matrix(width: usize, height: usize) -> Self {
        Self {
            zone_type: ZoneType::Matrix,
            leds: width * height,
            width,
            height,
            map: (0..width * height).map(|i| i as u32).collect(),
            ..Self::default()
        }
    }

    /// The same matrix with another map (same width and height).
    #[must_use]
    pub fn with_map_values(mut self, map: Vec<u32>) -> Self {
        self.map = map.into();
        self
    }

    /// A matrix zone with an explicit map.
    #[must_use]
    pub fn with_map(leds: usize, map: &MatrixMap) -> Self {
        Self {
            zone_type: ZoneType::Matrix,
            leds,
            width: map.width as usize,
            height: map.height as usize,
            map: map.map.clone().into(),
            ..Self::default()
        }
    }

    /// Whether effects treat it as a matrix (`ZONE_TYPE_MATRIX` and the looping variants).
    #[must_use]
    pub fn is_matrix(&self) -> bool {
        self.zone_type.is_matrix()
    }

    /// Whether effects treat it as a line (`SINGLE`, `LINEAR`, `LINEAR_LOOP`). Segmented zones
    /// that were not split into segments are neither, and most effects skip them.
    #[must_use]
    pub fn is_linear(&self) -> bool {
        matches!(
            self.zone_type,
            ZoneType::Single | ZoneType::Linear | ZoneType::LinearLoop
        )
    }

    /// `ControllerZone::size()`: matrix cells for matrix types, else LEDs.
    #[must_use]
    pub fn size(&self) -> usize {
        if self.is_matrix() {
            self.width * self.height
        } else {
            self.leds
        }
    }

    /// The LED at matrix cell `(x, y)`, `MatrixMap::NO_LED` outside the map.
    #[must_use]
    pub fn map_at(&self, x: usize, y: usize) -> u32 {
        if x >= self.width || y >= self.height {
            return MatrixMap::NO_LED;
        }
        self.map
            .get(y * self.width + x)
            .copied()
            .unwrap_or(MatrixMap::NO_LED)
    }
}

/// Brightness (0–100 effect value and 0–100 zone value), temperature and tint applied to every
/// write.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Adjust {
    /// Combined brightness factor, 0–1
    pub brightness: f32,
    /// −100..100
    pub temperature: i32,
    /// −100..100
    pub tint: i32,
    /// The zone's own brightness (0–100) inside `brightness`
    pub zone_brightness: u32,
}

impl Adjust {
    /// No change.
    pub const NONE: Self = Self {
        brightness: 1.0,
        temperature: 0,
        tint: 0,
        zone_brightness: 100,
    };

    /// `(self_brightness / 100.f) * (brightness / 100.f)` as `ControllerZone::SetLED` computes it.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // 0–100 percentages
    pub fn new(effect_brightness: u32, zone_brightness: u32, temperature: i32, tint: i32) -> Self {
        Self {
            brightness: (zone_brightness as f32 / 100.0) * (effect_brightness as f32 / 100.0),
            temperature,
            tint,
            zone_brightness,
        }
    }

    /// The same zone written by another effect (Layers' sub-effects write with their own
    /// brightness, temperature and tint).
    #[must_use]
    pub fn for_effect(self, effect_brightness: u32, temperature: i32, tint: i32) -> Self {
        Self::new(effect_brightness, self.zone_brightness, temperature, tint)
    }

    /// The colour the LED shows for `color`.
    #[must_use]
    pub fn apply(self, color: Color) -> Color {
        apply_adjustments(color, self.brightness, self.temperature, self.tint)
    }
}

/// One zone during one frame: its shape, direction and LED buffer.
#[derive(Debug)]
pub struct Zone<'a> {
    /// Geometry
    pub shape: &'a ZoneShape,
    /// The user reversed the zone's direction
    pub reverse: bool,
    adjust: Adjust,
    colors: &'a mut [Color],
}

impl<'a> Zone<'a> {
    /// A zone writing into `colors` (one per LED).
    pub fn new(
        shape: &'a ZoneShape,
        reverse: bool,
        adjust: Adjust,
        colors: &'a mut [Color],
    ) -> Self {
        Self {
            shape,
            reverse,
            adjust,
            colors,
        }
    }

    /// Number of LEDs.
    #[must_use]
    pub fn leds(&self) -> usize {
        self.shape.leds
    }

    /// Zone type.
    #[must_use]
    pub fn zone_type(&self) -> ZoneType {
        self.shape.zone_type
    }

    /// `SetLED`: holes (`NO_LED`) and indices past the zone are ignored.
    pub fn set_led(&mut self, index: usize, color: Color) {
        let c = self.adjust.apply(color);
        if let Some(slot) = self.colors.get_mut(index) {
            *slot = c;
        }
    }

    /// `SetLED` with a matrix-map value.
    pub fn set_mapped(&mut self, led: u32, color: Color) {
        if led != MatrixMap::NO_LED {
            self.set_led(led as usize, color);
        }
    }

    /// Writes matrix cell `(x, y)`.
    pub fn set_cell(&mut self, x: usize, y: usize, color: Color) {
        let led = self.shape.map_at(x, y);
        self.set_mapped(led, color);
    }

    /// `SetAllZoneLEDs`.
    pub fn set_all(&mut self, color: Color) {
        let c = self.adjust.apply(color);
        self.colors.fill(c);
    }

    /// `GetLED`: what the LED shows now (adjustments included).
    #[must_use]
    pub fn get_led(&self, index: usize) -> Color {
        self.colors.get(index).copied().unwrap_or_default()
    }

    /// The LED buffer (`colors()`), adjustments included.
    #[must_use]
    pub fn colors(&self) -> &[Color] {
        self.colors
    }

    /// Raw access for effects that compose buffers (Layers): no adjustment is applied.
    pub fn colors_mut(&mut self) -> &mut [Color] {
        self.colors
    }

    /// The adjustment applied to writes.
    #[must_use]
    pub fn adjust(&self) -> Adjust {
        self.adjust
    }

    /// The same zone with another adjustment (Layers steps sub-effects with their own).
    pub fn with_adjust(&mut self, adjust: Adjust) -> Zone<'_> {
        Zone {
            shape: self.shape,
            reverse: self.reverse,
            adjust,
            colors: self.colors,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_apply_adjustments_and_skip_holes() {
        let shape = ZoneShape {
            zone_type: ZoneType::Matrix,
            leds: 2,
            width: 2,
            height: 2,
            map: vec![0, MatrixMap::NO_LED, 1, 7].into(),
            ..ZoneShape::default()
        };
        let mut buf = vec![Color::BLACK; 2];
        let mut z = Zone::new(&shape, false, Adjust::new(50, 100, 0, 0), &mut buf);
        z.set_cell(0, 0, Color::new(200, 100, 0));
        z.set_cell(1, 0, Color::new(255, 255, 255)); // hole
        z.set_cell(1, 1, Color::new(255, 255, 255)); // index 7 past the zone
        assert_eq!(z.get_led(0), Color::new(100, 50, 0));
        assert_eq!(z.get_led(1), Color::BLACK);
        z.set_all(Color::new(10, 10, 10));
        assert_eq!(z.colors(), &[Color::new(5, 5, 5); 2]);
        assert_eq!(shape.size(), 4);
        assert_eq!(ZoneShape::linear(5).size(), 5);
    }

    #[test]
    fn zone_brightness_multiplies() {
        let a = Adjust::new(50, 50, 0, 0);
        assert!((a.brightness - 0.25).abs() < f32::EPSILON);
        assert_eq!(a.apply(Color::new(100, 100, 100)), Color::new(25, 25, 25));
    }
}
