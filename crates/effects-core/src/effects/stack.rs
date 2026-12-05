//! Stack: a light drops along each zone and stacks up at the end until the zone is full.

use super::common::{combo, get};
use crate::color::{Color, enlight, random_rgb};
use crate::cpp;
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::{Zone, ZoneShape, ZoneType};
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Fills and stack your devices with a solid color",
    reversible: true,
    min_speed: 1,
    max_speed: 20,
    user_colors: 1,
    has_custom_settings: true,
    ..EffectInfo::new("Stack", "Stack", Category::Simple)
};

#[derive(Debug, Clone, Default)]
struct ZoneState {
    stop: u32,
    progress: f32,
    /// `current_colors[i]`: only its length matters (it scales the progress).
    length: usize,
    color: Color,
}

/// Stack.
#[derive(Debug, Default)]
pub struct Stack {
    zones: Vec<ZoneState>,
    vertical: bool,
    reset: bool,
}

impl Stack {
    fn reset_zone(&self, shape: &ZoneShape, base: &Base, rng: &mut Rng) -> ZoneState {
        // Only plain matrix zones use their columns/rows (the C++ checks == ZONE_TYPE_MATRIX).
        let leds = if shape.zone_type == ZoneType::Matrix {
            if self.vertical {
                shape.height
            } else {
                shape.width
            }
        } else {
            shape.leds
        };
        let leds_u32 = u32::try_from(leds).unwrap_or(u32::MAX);
        ZoneState {
            stop: cpp::max(leds_u32.wrapping_sub(1), 1),
            progress: 0.0,
            length: leds,
            color: if base.random {
                random_rgb(rng)
            } else {
                base.color(0)
            },
        }
    }

    fn color(state: &ZoneState, led: usize) -> Color {
        if (state.stop as usize) < led {
            return state.color;
        }
        let distance = (state.progress - cpp::f(led)).abs();
        if distance > 1.0 {
            Color::BLACK
        } else {
            enlight(state.color, f64::from(1.0 - distance))
        }
    }
}

impl Effect for Stack {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 10;
    }

    #[allow(clippy::cast_possible_truncation)] // float delta_progress = 0.1 * Speed / FPS
    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let b = ctx.base;
        self.zones.resize(zones.len(), ZoneState::default());
        if self.reset {
            for (i, zone) in zones.iter().enumerate() {
                self.zones[i] = self.reset_zone(zone.shape, b, ctx.rng);
            }
            self.reset = false;
        }
        for (zone, state) in zones.iter_mut().zip(&self.zones) {
            let reverse = zone.reverse;
            if zone.shape.is_linear() {
                let n = zone.leds();
                for led in 0..n {
                    zone.set_led(
                        led,
                        Self::color(state, if reverse { n - led - 1 } else { led }),
                    );
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                if self.vertical {
                    for row in 0..rows {
                        let c = Self::color(state, if reverse { rows - row - 1 } else { row });
                        for col in 0..cols {
                            zone.set_cell(col, row, c);
                        }
                    }
                } else {
                    for col in 0..cols {
                        let c = Self::color(state, if reverse { cols - col - 1 } else { col });
                        for row in 0..rows {
                            zone.set_cell(col, row, c);
                        }
                    }
                }
            }
        }
        let delta = (0.1 * f64::from(b.speed) / f64::from(b.fps_f32())) as f32;
        for i in 0..self.zones.len() {
            let state = &mut self.zones[i];
            state.progress += delta * cpp::f(state.length);
            #[allow(clippy::cast_precision_loss)] // stops are LED counts
            if state.progress >= state.stop as f32 {
                state.stop = state.stop.wrapping_sub(1);
                if state.stop == 0 {
                    self.zones[i] = self.reset_zone(zones[i].shape, b, ctx.rng);
                }
                self.zones[i].progress = 0.0;
            }
        }
    }

    fn zones_changed(&mut self, zones: &[&ZoneShape], _rng: &mut Rng) {
        // Colours come from the base on the next frame (reset), like ResetZone at this point.
        self.zones = vec![ZoneState::default(); zones.len()];
        self.reset = true;
    }

    fn save(&self) -> Value {
        json!({ "direction": i32::from(self.vertical) })
    }

    fn load(&mut self, settings: &Value) {
        if let Some(d) = get::<i64>(settings, "direction") {
            self.set_vertical(d == 1);
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![combo(
            ids.id("direction"),
            "Direction",
            &["Horizontal", "Vertical"],
            usize::from(self.vertical),
        )]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if event.id == "direction"
            && let Some(v) = event.value_int()
        {
            self.set_vertical(v == 1);
        }
    }
}

impl Stack {
    fn set_vertical(&mut self, vertical: bool) {
        // on_direction_currentIndexChanged: only a change resets the zones.
        if vertical != self.vertical {
            self.vertical = vertical;
            self.reset = true;
        }
    }
}
