//! Sparkle Fade: everything fades in to one colour, then each LED fades out after its own
//! random delay; after a pause it starts over. Timed by the wall clock, not by frames.

use super::common::{event_slider, get_clamped};
use crate::color::{Color, apply_brightness, interpolate, random_rgb};
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::{Zone, ZoneShape};
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Fading in and fade out with sparkles",
    user_colors: 1,
    has_custom_settings: true,
    ..EffectInfo::new("SparkleFade", "Sparkle Fade", Category::Simple)
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    FadeIn,
    On,
    FadeOut,
    Off,
}

#[derive(Debug, Clone, Copy)]
struct Led {
    fade_start: i64,
    fade_period: i64,
    color: Color,
}

impl Led {
    fn new(now: i64) -> Self {
        Self {
            fade_start: now,
            fade_period: 500,
            color: Color::BLACK,
        }
    }
}

/// Spin boxes: id, JSON key, label, minimum.
const SPINS: [(&str, &str, i64); 3] = [
    ("StopTime", "Off Time (milliseconds):", 0),
    ("FadeInTime", "Fade in time (milliseconds):", 1),
    ("FadeOutTime", "Fade out time milliseconds):", 1),
];

/// Sparkle Fade.
#[derive(Debug)]
pub struct SparkleFade {
    off_time: i64,
    fade_in_time: i64,
    fade_out_time: i64,
    /// `None` is the C++ default-constructed time point (the epoch): long expired.
    off_start: Option<i64>,
    fade_in_start: i64,
    base_color: Color,
    leds: Vec<Vec<Led>>,
    state: State,
}

impl Default for SparkleFade {
    fn default() -> Self {
        Self {
            off_time: 500,
            fade_in_time: 3000,
            fade_out_time: 10000,
            off_start: None,
            fade_in_start: 0,
            base_color: Color::BLACK,
            leds: Vec::new(),
            state: State::Off,
        }
    }
}

/// `float(elapsed.count()) / period.count()`: float division.
#[allow(clippy::cast_precision_loss)] // milliseconds
fn ratio(elapsed: i64, period: i64) -> f32 {
    elapsed as f32 / period as f32
}

impl SparkleFade {
    /// `UpdateColors` at `now` milliseconds.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // int(double ms)
    fn update(&mut self, now: i64, base: &Base, rng: &mut Rng, zones: usize) {
        let full = apply_brightness(self.base_color, base.brightness as f32 / 100.0);
        match self.state {
            State::Off => {
                if self.off_start.is_none_or(|s| self.off_time < now - s) {
                    self.state = State::FadeIn;
                    self.fade_in_start = now;
                    self.base_color = if base.random {
                        random_rgb(rng)
                    } else {
                        base.color(0)
                    };
                }
            }
            State::FadeIn => {
                let elapsed = now - self.fade_in_start;
                if self.fade_in_time < elapsed {
                    self.state = State::On;
                } else {
                    let c = interpolate(Color::BLACK, full, ratio(elapsed, self.fade_in_time));
                    for led in self.leds.iter_mut().take(zones).flatten() {
                        led.color = c;
                    }
                }
            }
            State::On => {
                let max = self.fade_out_time as f64 / 20000.0;
                for led in self.leds.iter_mut().flatten() {
                    let delay = (rng.f64() * max * 10000.0) as i32;
                    led.fade_start = now + i64::from(delay);
                    led.color = self.base_color;
                    led.fade_period = i64::from((rng.f64() * max * 10000.0) as i32);
                }
                self.state = State::FadeOut;
            }
            State::FadeOut => {
                let mut complete = true;
                for led in self.leds.iter_mut().flatten() {
                    if led.fade_period < now - led.fade_start {
                        led.color = Color::BLACK;
                    } else {
                        complete = false;
                        if now >= led.fade_start {
                            let t = ratio(now - led.fade_start, led.fade_period);
                            led.color = interpolate(full, Color::BLACK, t);
                        }
                    }
                }
                if complete {
                    self.state = State::Off;
                    self.off_start = Some(now);
                }
            }
        }
    }

    fn value(&self, id: &str) -> i64 {
        match id {
            "StopTime" => self.off_time,
            "FadeInTime" => self.fade_in_time,
            _ => self.fade_out_time,
        }
    }

    fn set(&mut self, id: &str, v: i64) {
        match id {
            "StopTime" => self.off_time = v,
            "FadeInTime" => self.fade_in_time = v,
            "FadeOutTime" => self.fade_out_time = v,
            _ => {}
        }
    }
}

impl Effect for SparkleFade {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        base.speed = 100;
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let now = i64::try_from(ctx.services.clock.millis()).unwrap_or(i64::MAX);
        self.update(now, ctx.base, ctx.rng, zones.len());
        if self.leds.len() < zones.len() {
            self.leds.resize(zones.len(), Vec::new());
        }
        for (i, zone) in zones.iter_mut().enumerate() {
            self.leds[i].resize(zone.shape.size(), Led::new(now));
            let leds = &self.leds[i];
            if zone.shape.is_linear() {
                let n = zone.leds();
                for (index, led) in leds.iter().enumerate().take(n) {
                    zone.set_led(index, led.color);
                }
            } else if zone.shape.is_matrix() {
                let (cols, rows) = (zone.shape.width, zone.shape.height);
                for col in 0..cols {
                    for row in 0..rows {
                        zone.set_cell(col, row, leds[row * cols + col].color);
                    }
                }
            }
        }
    }

    fn zones_changed(&mut self, zones: &[&ZoneShape], _rng: &mut Rng) {
        // The C++ stamps new LEDs with the current time; the first frame's resize does that.
        self.leds = vec![Vec::new(); zones.len()];
    }

    fn save(&self) -> Value {
        json!({
            "StopTime": self.off_time,
            "FadeInTime": self.fade_in_time,
            "FadeOutTime": self.fade_out_time,
        })
    }

    fn load(&mut self, settings: &Value) {
        for (id, _, min) in SPINS {
            if let Some(v) = get_clamped(settings, id, min, 100_000) {
                self.set(id, v);
            }
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        SPINS
            .iter()
            .map(|&(id, label, min)| Item::Int {
                id: ids.id(id),
                label: label.to_owned(),
                value: self.value(id),
                min,
                max: 100_000,
                step: 100,
                suffix: String::new(),
                tooltip: String::new(),
            })
            .collect()
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        if let Some(&(id, _, min)) = SPINS.iter().find(|s| s.0 == event.id)
            && let Some(v) = event_slider(event, min, 100_000)
        {
            self.set(id, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_fades_in_then_out_then_pauses() {
        let mut s = SparkleFade {
            leds: vec![vec![Led::new(0); 3]],
            ..SparkleFade::default()
        };
        let base = Base {
            user_colors: vec![Color::new(200, 100, 0)],
            ..Base::default()
        };
        let mut rng = Rng::with_seed(3);
        s.update(1000, &base, &mut rng, 1);
        assert_eq!(s.state, State::FadeIn, "epoch off-start has expired");
        s.update(2500, &base, &mut rng, 1);
        assert_eq!(
            s.leds[0][0].color,
            interpolate(Color::BLACK, base.color(0), 0.5)
        );
        s.update(4001, &base, &mut rng, 1);
        assert_eq!(s.state, State::On);
        s.update(4002, &base, &mut rng, 1);
        assert_eq!(s.state, State::FadeOut);
        for led in &s.leds[0] {
            assert!(
                (4002..=9002).contains(&led.fade_start) && (0..=5000).contains(&led.fade_period)
            );
            assert_eq!(led.color, base.color(0));
        }
        s.update(20_000, &base, &mut rng, 1);
        assert_eq!(s.state, State::Off);
        assert!(s.leds[0].iter().all(|l| l.color == Color::BLACK));
        s.update(20_400, &base, &mut rng, 1);
        assert_eq!(s.state, State::Off, "pause of 500 ms");
        s.update(20_501, &base, &mut rng, 1);
        assert_eq!(s.state, State::FadeIn);
    }

    #[test]
    fn settings_use_the_cpp_keys() {
        let mut s = SparkleFade::default();
        s.load(&json!({"StopTime": -5, "FadeInTime": 1234, "FadeOutTime": 999_999}));
        assert_eq!(
            s.save(),
            json!({"StopTime": 0, "FadeInTime": 1234, "FadeOutTime": 100_000})
        );
    }
}
