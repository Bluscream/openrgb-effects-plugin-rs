//! Mask: one colour inside a rectangle, another outside (meant for Layers).

use super::common::{check, get};
use crate::color::Color;
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use openrgb_plugin_core::ui::{Event, Float, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A simple mask for using in layers",
    supports_random: false,
    user_colors: 2,
    has_custom_settings: true,
    ..EffectInfo::new("Mask", "Mask", Category::Special)
};

/// Spin boxes: key, label.
const SPINS: [(&str, &str); 4] = [
    ("x", "X axis"),
    ("y", "Y axis"),
    ("w", "width"),
    ("h", "height"),
];

/// `QRectF`: position and size.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    /// `QRectF::contains(QPointF)`: edges included, null rectangles contain nothing.
    #[allow(clippy::float_cmp)] // Qt compares the edges exactly
    fn contains(&self, px: f64, py: f64) -> bool {
        let (mut l, mut r) = (self.x, self.x);
        if self.w < 0.0 {
            l += self.w;
        } else {
            r += self.w;
        }
        if l == r || px < l || px > r {
            return false;
        }
        let (mut t, mut b) = (self.y, self.y);
        if self.h < 0.0 {
            t += self.h;
        } else {
            b += self.h;
        }
        !(t == b || py < t || py > b)
    }
}

/// Mask.
#[derive(Debug)]
pub struct Mask {
    rect: Rect,
    /// The spin boxes (x, y, w, h); they start at 0 while the rectangle is 0, 0, 1, 1
    spins: [f64; 4],
    invert: bool,
}

impl Default for Mask {
    fn default() -> Self {
        Self {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            spins: [0.0; 4],
            invert: false,
        }
    }
}

impl Mask {
    /// `spin->setValue(v)`: clamped to 0–1, rounded to two decimals; only a change reports.
    #[allow(clippy::float_cmp)] // Qt compares the rounded values exactly
    fn set_spin(&mut self, i: usize, v: f64) {
        let v = (v.clamp(0.0, 1.0) * 100.0).round() / 100.0;
        if v == self.spins[i] {
            return;
        }
        self.spins[i] = v;
        let r = &mut self.rect;
        match i {
            // QRectF::setLeft / setTop keep the opposite edge.
            0 => {
                let diff = v - r.x;
                r.x += diff;
                r.w -= diff;
            }
            1 => {
                let diff = v - r.y;
                r.y += diff;
                r.h -= diff;
            }
            2 => r.w = v,
            _ => r.h = v,
        }
    }

    #[allow(clippy::float_cmp)] // w == 0 || h == 0 as in the C++
    fn color(&self, base: &Base, x: f32, y: f32, w: f32, h: f32) -> Color {
        let (inside, outside) = if self.invert { (1, 0) } else { (0, 1) };
        if w == 0.0 || h == 0.0 {
            return base.color(inside);
        }
        if self.rect.contains(f64::from(x / w), f64::from(y / h)) {
            base.color(inside)
        } else {
            base.color(outside)
        }
    }
}

impl Effect for Mask {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let n = zone.leds();
                // leds_count - 1 as int: -1 for an empty zone (never drawn).
                let w = cpp::f(n) - 1.0;
                for led in 0..n {
                    zone.set_led(led, self.color(b, cpp::f(led), 0.5, w, 1.0));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                let (w, h) = (cpp::f(cols) - 1.0, cpp::f(rows) - 1.0);
                for col in 0..cols {
                    for row in 0..rows {
                        let c = self.color(b, cpp::f(col), cpp::f(row), w, h);
                        zone.set_cell(col, row, c);
                    }
                }
            }
        }
    }

    fn save(&self) -> Value {
        json!({
            "x": self.rect.x,
            "y": self.rect.y,
            "w": self.rect.w,
            "h": self.rect.h,
            "invert_colors": self.invert,
        })
    }

    fn load(&mut self, settings: &Value) {
        for (i, (key, _)) in SPINS.iter().enumerate() {
            if let Some(v) = get::<f64>(settings, key) {
                self.set_spin(i, v);
            }
        }
        if let Some(v) = get::<bool>(settings, "invert_colors") {
            self.invert = v;
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let mut items: Vec<Item> = SPINS
            .iter()
            .enumerate()
            .map(|(i, (key, label))| {
                Item::Float(Float {
                    id: ids.id(key),
                    label: (*label).to_owned(),
                    value: self.spins[i],
                    min: 0.0,
                    max: 1.0,
                    step: 0.01,
                    decimals: 2,
                    ..Float::default()
                })
            })
            .collect();
        items.push(check(ids.id("invert_colors"), "Invert colors", self.invert));
        items
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if event.id == "invert_colors" {
            self.invert = event.value_bool().unwrap_or(self.invert);
        } else if let Some(i) = SPINS.iter().position(|s| s.0 == event.id)
            && let Some(v) = event.value_f64()
        {
            self.set_spin(i, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangle_follows_qt_setters() {
        let mut m = Mask::default();
        // x 0 is where the spin box already is: no change; w 1 moves it from 0.
        m.load(&json!({"x": 0.0, "w": 1.0, "y": 0.25}));
        assert_eq!(
            m.rect,
            Rect {
                x: 0.0,
                y: 0.25,
                w: 1.0,
                h: 0.75
            }
        );
        assert!(m.rect.contains(1.0, 1.0) && !m.rect.contains(0.5, 0.2));
        m.set_spin(2, 0.0);
        assert!(!m.rect.contains(0.0, 0.5), "null rectangle");
    }
}
