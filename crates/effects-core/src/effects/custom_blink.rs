//! Custom Blink: a user-built sequence of blink patterns, each shown for an interval.

use super::common::{combo, event_slider, get, get_clamped};
use crate::color::{Color, apply_brightness, random_rgb};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::Zone;
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item, ListRow, ListView, Panel, Tool, Update};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Make your own blinking sequence",
    min_speed: 1,
    max_speed: 50,
    user_colors: 4,
    has_custom_settings: true,
    ..EffectInfo::new("CustomBlink", "Custom Blink", Category::Advanced)
};

/// Pattern names in the C++ `std::map<QString, ...>` order (sorted).
const PATTERNS: [&str; 21] = [
    "Alternate 1",
    "Alternate 2",
    "Blink 1",
    "Blink 2",
    "Breath 1",
    "Breath 2",
    "Breath 3",
    "Breath 4",
    "Breath 5",
    "Flash 1",
    "Flash 2",
    "Flash 3",
    "Flash 4",
    "Marquee 1",
    "Marquee 2",
    "Marquee 3",
    "Marquee 4",
    "Moving band 1",
    "Moving band 2",
    "Moving band 3",
    "Moving band 4",
];

/// Custom Blink.
#[derive(Debug)]
pub struct CustomBlink {
    colors: [Color; 4],
    time: f64,
    sines: [f64; 5],
    time_int: u32,
    even: bool,
    interval: u32,
    selected: Vec<usize>,
    current: Option<usize>,
    chosen: usize,
    list_selection: Option<usize>,
    /// `CurrentPatternChanged` was emitted; the label is refreshed after the frame
    label_dirty: bool,
}

impl Default for CustomBlink {
    fn default() -> Self {
        Self {
            colors: [Color::BLACK; 4],
            time: 0.0,
            sines: [0.0; 5],
            time_int: 0,
            even: true,
            interval: 10,
            selected: Vec::new(),
            current: None,
            chosen: 0,
            list_selection: None,
            label_dirty: false,
        }
    }
}

/// `int(double)`, then C++ `%` (remainder keeps the sign).
fn imod(v: f64, m: i32) -> i32 {
    cpp::trunc_i32(v) % m
}

impl CustomBlink {
    /// The "Current pattern" label text.
    fn current_text(&self) -> String {
        format!(
            "Current pattern: {}",
            self.current.map_or("-", |p| PATTERNS[p])
        )
    }

    /// `colors[even ? a : b]`.
    fn pick(&self, a: usize, b: usize) -> Color {
        self.colors[if self.even { a } else { b }]
    }

    /// The two-colour patterns: `int(pos) % 2 == 0` is off, `int(pos + 1) % 4 == 0` the first
    /// colour (by parity), else the second.
    fn alternating(&self, pos: f64, first: usize, second: usize) -> Color {
        if imod(pos, 2) == 0 {
            Color::BLACK
        } else if imod(pos + 1.0, 4) == 0 {
            self.pick(first, second)
        } else {
            self.pick(second, first)
        }
    }

    #[allow(clippy::cast_possible_truncation)] // apply_brightness takes float
    fn breath(&self, pos: f64, first: usize, second: usize) -> Color {
        if imod(pos, 2) == 0 {
            Color::BLACK
        } else if imod(pos + 1.0, 4) == 0 {
            apply_brightness(self.colors[first], self.sines[0] as f32)
        } else {
            apply_brightness(self.colors[second], self.sines[1] as f32)
        }
    }

    fn flash(&self, sine: usize, x: u32) -> Color {
        if self.sines[sine] > 0.5 {
            self.colors[(x % 4) as usize]
        } else {
            Color::BLACK
        }
    }

    /// The pattern lambdas of `InitPatterns`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ int/float casts
    fn pattern(&self, index: usize, x: u32, w: u32) -> Color {
        let (time, xf) = (self.time, f64::from(x));
        let band = |v: f64| self.colors[imod(v, 4).unsigned_abs() as usize];
        match index {
            0 | 1 => {
                let (first, second) = if index == 0 { (0, 1) } else { (2, 3) };
                if xf >= f64::from(w) / 2.0 {
                    self.pick(first, second)
                } else {
                    self.pick(second, first)
                }
            }
            2 => self.alternating(xf, 0, 1),
            3 => self.alternating(xf, 2, 3),
            4 => self.breath(xf, 0, 1),
            5 => self.breath(time + xf, 0, 1),
            6 => self.breath(xf, 2, 3),
            7 => self.breath(-time + xf, 2, 3),
            8 => {
                let level = if x.cast_signed() % 2 == 0 {
                    self.sines[0] as f32
                } else {
                    (1.0 - self.sines[0]) as f32
                };
                apply_brightness(self.colors[(x.cast_signed() % 4) as usize], level)
            }
            9..=12 => self.flash(index - 8, x),
            13 => self.alternating(time + xf, 0, 1),
            14 => self.alternating(-time + xf, 2, 3),
            15 => self.alternating(2.0 * time + xf, 0, 1),
            16 => self.alternating(-2.0 * time + xf, 2, 3),
            17 => band(time + xf),
            18 => band(-time + xf),
            19 => band(2.0 * time + xf),
            _ => band(-2.0 * time + xf),
        }
    }

    fn rows(&self) -> Vec<ListRow> {
        self.selected
            .iter()
            .enumerate()
            .map(|(i, p)| ListRow {
                key: i.to_string(),
                text: PATTERNS[*p].to_owned(),
            })
            .collect()
    }
}

impl Effect for CustomBlink {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 10;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        if self.selected.is_empty() {
            if self.current.is_some() {
                self.current = None;
                self.label_dirty = true;
            }
            return;
        }
        let b = ctx.base;
        let steps = u32::try_from(self.selected.len()).unwrap_or(u32::MAX);
        let pattern = self.selected[((self.time_int / self.interval.max(1)) % steps) as usize];
        if self.current != Some(pattern) {
            if b.random {
                for c in &mut self.colors {
                    *c = random_rgb(ctx.rng);
                }
            } else {
                self.colors = std::array::from_fn(|i| b.color(i));
            }
            self.label_dirty = true;
        }
        self.current = Some(pattern);
        let u = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
        for zone in zones.iter_mut() {
            if zone.shape.is_linear() {
                let n = zone.leds();
                for led in 0..n {
                    zone.set_led(led, self.pattern(pattern, u(led), u(n)));
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    for row in 0..rows {
                        zone.set_cell(col, row, self.pattern(pattern, u(col), u(cols)));
                    }
                }
            }
        }
        self.time += 0.1 * f64::from(b.speed) / f64::from(b.fps_f32());
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // (unsigned int) time
        {
            self.time_int = self.time as u32;
        }
        self.even = self.time_int.is_multiple_of(2);
        for (i, s) in self.sines.iter_mut().enumerate() {
            *s = 0.5 + 0.5 * (f64::from(1_u32 << i) * self.time).sin();
        }
    }

    fn save(&self) -> Value {
        let list: Vec<&str> = self.selected.iter().map(|p| PATTERNS[*p]).collect();
        json!({ "interval": self.interval, "pattern_list": list })
    }

    fn load(&mut self, settings: &Value) {
        if let Some(v) = get_clamped(settings, "interval", 1, 999_999_999) {
            self.interval = v;
        }
        if let Some(list) = get::<Vec<String>>(settings, "pattern_list") {
            self.selected = list
                .iter()
                .filter_map(|n| PATTERNS.iter().position(|p| p == n))
                .collect();
            self.list_selection = None;
        }
    }

    fn ui_updates(&mut self) -> Vec<Update> {
        if !std::mem::take(&mut self.label_dirty) {
            return Vec::new();
        }
        // OnCurrentPatternChanged: ui->current->setText(current_pattern)
        vec![Update::text("current", self.current_text())]
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let tool = |id: &str, label: &str, tooltip: &str| {
            Item::Tool(Tool {
                id: ids.id(id),
                label: label.to_owned(),
                tooltip: tooltip.to_owned(),
                ..Tool::default()
            })
        };
        let row = |items: Vec<Item>| {
            Item::Panel(Panel {
                horizontal: true,
                items,
                ..Panel::default()
            })
        };
        let current = self.current_text();
        vec![
            row(vec![
                combo(ids.id("patterns"), "", &PATTERNS, self.chosen),
                Item::Button {
                    id: ids.id("add"),
                    label: "Add".to_owned(),
                },
            ]),
            Item::List(ListView {
                id: ids.id("selected_patterns"),
                rows: self.rows(),
                value: self
                    .list_selection
                    .map(|i| i.to_string())
                    .unwrap_or_default(),
                stretch: false,
            }),
            row(vec![
                Item::Button {
                    id: ids.id("clear"),
                    label: "Clear list".to_owned(),
                },
                Item::Button {
                    id: ids.id("remove"),
                    label: "Remove selected".to_owned(),
                },
                // The C++ list reorders by drag and drop; these buttons do the same.
                tool("up", "▲", "Move up"),
                tool("down", "▼", "Move down"),
            ]),
            Item::Label {
                id: ids.id("current"),
                text: current,
            },
            Item::Button {
                id: ids.id("reset"),
                label: "Reset time".to_owned(),
            },
            Item::Int {
                id: ids.id("interval"),
                label: "Interval".to_owned(),
                value: self.interval.into(),
                min: 1,
                max: 999_999_999,
                step: 1,
                suffix: String::new(),
                tooltip: String::new(),
            },
        ]
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        let mut changed = true;
        match event.id.as_str() {
            "patterns" => {
                self.chosen = event_slider(event, 0, 20).unwrap_or(self.chosen);
                changed = false;
            }
            "add" => self.selected.push(self.chosen),
            "clear" => {
                self.selected.clear();
                self.list_selection = None;
            }
            "remove" => {
                if let Some(i) = self
                    .list_selection
                    .take()
                    .filter(|i| *i < self.selected.len())
                {
                    self.selected.remove(i);
                }
            }
            "up" | "down" => match self.list_selection {
                Some(i) if event.id == "up" && i > 0 && i < self.selected.len() => {
                    self.selected.swap(i, i - 1);
                    self.list_selection = Some(i - 1);
                }
                Some(i) if event.id == "down" && i + 1 < self.selected.len() => {
                    self.selected.swap(i, i + 1);
                    self.list_selection = Some(i + 1);
                }
                _ => changed = false,
            },
            "selected_patterns" => {
                self.list_selection = event.value_str().and_then(|k| k.parse().ok());
                changed = false;
            }
            "reset" => {
                self.time = 0.0;
                changed = false;
            }
            "interval" => {
                self.interval = event_slider(event, 1, 999_999_999).unwrap_or(self.interval);
                changed = false;
            }
            _ => changed = false,
        }
        if changed {
            ui.rebuild();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::Harness;
    use crate::zone::ZoneShape;
    use serde_json::json;

    #[test]
    fn the_current_pattern_label_follows_the_frames() {
        let mut h = Harness::new("CustomBlink", vec![ZoneShape::linear(4)]);
        assert!(h.effect.ui_updates().is_empty());
        h.effect
            .load(&json!({"pattern_list": [super::PATTERNS[0]]}));
        h.frames(1);
        let updates = h.effect.ui_updates();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].id, "current");
        assert_eq!(
            updates[0].text.as_deref(),
            Some(format!("Current pattern: {}", super::PATTERNS[0]).as_str())
        );
        h.frames(1);
        assert!(h.effect.ui_updates().is_empty(), "only changes are sent");
    }
}
