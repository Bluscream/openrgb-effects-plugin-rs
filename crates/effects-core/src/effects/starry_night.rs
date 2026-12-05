//! Starry Night: random LEDs fade in to a star colour, stay lit and fade back to the
//! background. Timing runs on wall-clock milliseconds (`std::chrono::system_clock` in the C++,
//! the services clock here, so tests can drive it).

use super::common::{color_item, color_json, colors_item, colors_json, event_color, event_colors};
use super::common::{get_clamped, json_color, json_colors, picker_colors, slider};
use crate::color::{Color, apply_brightness, interpolate, random_rgb};
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, Category, EffectInfo};
use crate::zone::{Zone, ZoneShape};
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item};
use serde_json::{Value, json};

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Selects a random LED and fades it in an out",
    // Slider2Name is set but no range, so the slider stays hidden; same for the speed.
    slider2_name: "Star Count",
    has_custom_settings: true,
    ..EffectInfo::new("StarryNight", "Starry Night", Category::Advanced)
};

const MIN_DELAY_TIME: f64 = 0.0;
const MAX_DELAY_TIME: f64 = 1.0;
const MIN_ON_TIME: f64 = 1.0;
const MAX_ON_TIME: f64 = 3.0;
const ON_RANGE_SELECTOR: f64 = 50.0;
const MIN_FADE_TIME: f64 = 1.0;
const MAX_FADE_TIME: f64 = 3.0;
const FADE_RANGE_SELECTOR: f64 = 50.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StarState {
    Inactive,
    Off,
    Delayed,
    FadeIn,
    On,
    FadeOut,
}

#[derive(Debug, Clone, Copy)]
struct Star {
    color: Color,
    int_color: Color,
    delay_start: u64,
    delay: i64,
    on_start: u64,
    on_period: i64,
    fade_start: u64,
    fade_period: i64,
    status: StarState,
    zone: usize,
    led: usize,
    /// Index into the LED map; -1 until the star is placed
    led_idx: i64,
}

impl Default for Star {
    fn default() -> Self {
        Self {
            color: Color::BLACK,
            int_color: Color::BLACK,
            delay_start: 0,
            delay: 0,
            on_start: 0,
            on_period: 0,
            fade_start: 0,
            fade_period: 0,
            status: StarState::Off,
            zone: 0,
            led: 0,
            led_idx: -1,
        }
    }
}

/// Starry Night.
#[derive(Debug)]
pub struct StarryNight {
    stars: Vec<Star>,
    inactive_star_to_handle: bool,
    density: i32,
    density_changed: bool,
    background_changed: bool,
    /// (zone, LED) of every LED of the assigned zones (`ledMapForStars`)
    led_map: Vec<(usize, usize)>,
    fade_in_speed: i32,
    fade_out_speed: i32,
    star_on_time: i32,
    star_colors: Vec<Color>,
    back_color: Color,
    back_brightness: i32,
}

impl Default for StarryNight {
    fn default() -> Self {
        Self {
            stars: Vec::new(),
            inactive_star_to_handle: false,
            density: 50,
            density_changed: false,
            background_changed: false,
            led_map: Vec::new(),
            fade_in_speed: 50,
            fade_out_speed: 50,
            star_on_time: 50,
            star_colors: vec![Color::BLACK],
            back_color: Color::BLACK,
            back_brightness: 50,
        }
    }
}

/// `std::uniform_real_distribution<double>(a, b)`.
fn uniform(rng: &mut Rng, a: f64, b: f64) -> f64 {
    a + rng.f64() * (b - a)
}

/// `int(x)` of a non-negative duration in milliseconds.
#[allow(clippy::cast_possible_truncation)] // durations of a few seconds
fn millis(x: f64) -> i64 {
    x as i64
}

/// Milliseconds since `start` (`duration_cast<milliseconds>(now - start)`).
#[allow(clippy::cast_possible_wrap)] // uptime in milliseconds fits i64
fn elapsed(now: u64, start: u64) -> i64 {
    now.wrapping_sub(start) as i64
}

/// `float(elapsed) / period` as the fade fraction.
#[allow(clippy::cast_precision_loss)] // short durations
fn fraction(elapsed: i64, period: i64) -> f32 {
    elapsed as f32 / period as f32
}

impl StarryNight {
    /// `apply_brightness(backColor, backColorBrightness / 100)`.
    #[allow(clippy::cast_precision_loss)] // 0..=100
    fn background(&self) -> Color {
        apply_brightness(self.back_color, self.back_brightness as f32 / 100.0)
    }

    /// `updateStarVectorSize`.
    fn resize_stars(&mut self, star_num: usize) {
        if self.stars.is_empty() || star_num > self.stars.len() {
            self.stars.resize(star_num, Star::default());
            // newDensity is read from density at the start of the same call, so they match.
            self.density_changed = false;
        } else {
            // The C++ resets the flag at every index, so only the lowest removed star decides.
            for idx in (star_num..self.stars.len()).rev() {
                self.inactive_star_to_handle = false;
                if self.stars[idx].status != StarState::Inactive {
                    self.stars[idx].status = StarState::Inactive;
                    self.inactive_star_to_handle = true;
                }
            }
            if !self.inactive_star_to_handle {
                self.stars.truncate(star_num);
                self.density_changed = false;
            }
        }
    }

    /// Places star `idx` on a free random LED (`newStarGenerator` is inclusive of
    /// `totalLEDs`; that index is not in the map, and `std::map::operator[]` maps it to the
    /// first LED of the first zone).
    fn place(&mut self, idx: usize, base: &Base, rng: &mut Rng, now: u64) {
        let total = self.led_map.len();
        loop {
            let candidate = rng.usize(0..=total);
            let led_idx = i64::try_from(candidate).unwrap_or(i64::MAX);
            if self.stars.iter().any(|s| s.led_idx == led_idx) {
                continue;
            }
            let color = if base.random {
                random_rgb(rng)
            } else {
                self.star_colors[rng.usize(0..self.star_colors.len())]
            };
            let background = self.background();
            let delay =
                millis(uniform(rng, MIN_DELAY_TIME / 10.0, MAX_DELAY_TIME / 10.0) * 10000.0);
            let on_period = millis(
                uniform(rng, MIN_ON_TIME / 10.0, MAX_ON_TIME / 10.0) * f64::from(self.star_on_time)
                    / ON_RANGE_SELECTOR
                    * 10000.0,
            );
            let (zone, led) = self.led_map.get(candidate).copied().unwrap_or((0, 0));
            let s = &mut self.stars[idx];
            s.color = color;
            s.int_color = background;
            s.delay_start = now;
            s.delay = delay;
            s.on_period = on_period;
            s.status = StarState::Delayed;
            s.led_idx = led_idx;
            s.zone = zone;
            s.led = led;
            return;
        }
    }

    fn fade_period(rng: &mut Rng, speed: i32) -> i64 {
        // minFadeTime/10.f: double / float promotes to double.
        millis(
            uniform(rng, MIN_FADE_TIME / 10.0, MAX_FADE_TIME / 10.0) * f64::from(speed)
                / FADE_RANGE_SELECTOR
                * 10000.0,
        )
    }

    /// `UpdateStarInfo`.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn update_stars(&mut self, base: &Base, rng: &mut Rng, now: u64) {
        let total = self.led_map.len();
        let star_num = (total as f64 * f64::from(self.density) / 100.0).ceil() as usize;
        if total == 0 {
            return;
        }
        if self.density_changed || star_num != self.stars.len() {
            self.resize_stars(star_num);
        }
        let background = self.background();
        for idx in 0..self.stars.len() {
            let s = self.stars[idx];
            match s.status {
                StarState::Off => self.place(idx, base, rng, now),
                StarState::Delayed => {
                    if s.delay < elapsed(now, s.delay_start) {
                        let period = Self::fade_period(rng, self.fade_in_speed);
                        let s = &mut self.stars[idx];
                        s.status = StarState::FadeIn;
                        s.fade_period = period;
                        s.fade_start = now;
                    }
                }
                StarState::FadeIn => {
                    let e = elapsed(now, s.fade_start);
                    let s = &mut self.stars[idx];
                    if s.fade_period < e {
                        s.status = StarState::On;
                        s.on_start = now;
                        s.int_color = s.color;
                    } else {
                        s.int_color = interpolate(background, s.color, fraction(e, s.fade_period));
                    }
                }
                StarState::On => {
                    if s.on_period < elapsed(now, s.on_start) {
                        let period = Self::fade_period(rng, self.fade_out_speed);
                        let s = &mut self.stars[idx];
                        s.status = StarState::FadeOut;
                        s.fade_period = period;
                        s.fade_start = now;
                    }
                }
                StarState::FadeOut => {
                    let e = elapsed(now, s.fade_start);
                    let s = &mut self.stars[idx];
                    if s.fade_period < e {
                        s.status = StarState::Off;
                        s.int_color = background;
                    } else {
                        s.int_color = interpolate(s.color, background, fraction(e, s.fade_period));
                    }
                }
                StarState::Inactive => self.stars[idx].int_color = background,
            }
        }
    }
}

impl Effect for StarryNight {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, rng: &mut Rng) {
        base.speed = 50;
        self.star_colors = vec![random_rgb(rng)];
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        if zones.is_empty() {
            return;
        }
        if self.background_changed {
            let bg = self.background();
            for zone in zones.iter_mut() {
                zone.set_all(bg);
            }
            self.background_changed = false;
        }
        let now = ctx.services.clock.millis();
        self.update_stars(ctx.base, ctx.rng, now);
        for s in &self.stars {
            if let Some(zone) = zones.get_mut(s.zone)
                && s.led < zone.leds()
            {
                zone.set_led(s.led, s.int_color);
            }
        }
    }

    /// `OnControllerZonesListChanged`: the zones go to the background (on the next frame
    /// here, as the zone buffers are only available while stepping) and the stars restart.
    fn zones_changed(&mut self, zones: &[&ZoneShape], _rng: &mut Rng) {
        self.background_changed = true;
        self.stars.clear();
        self.led_map.clear();
        for (z, shape) in zones.iter().enumerate() {
            for led in 0..shape.leds {
                self.led_map.push((z, led));
            }
        }
    }

    fn save(&self) -> Value {
        json!({
            "starColors": colors_json(&self.star_colors),
            "starDensity": self.density,
            "backgroundColors": color_json(self.back_color),
            "fadeInSpeed": self.fade_in_speed,
            "fadeOutSpeed": self.fade_out_speed,
            "starOnTime": self.star_on_time,
            "backColorBrightness": self.back_brightness,
        })
    }

    fn load(&mut self, s: &Value) {
        if let Some(c) = s.get("starColors").and_then(json_colors) {
            self.star_colors = picker_colors(c);
        }
        if let Some(v) = get_clamped::<i32>(s, "starDensity", 10, 90) {
            if v != self.density {
                self.density_changed = true;
            }
            self.density = v;
        }
        if let Some(c) = s.get("backgroundColors").and_then(json_color) {
            // SetRGBColor does not emit ColorSelected: no repaint flag.
            self.back_color = c;
        }
        if let Some(v) = get_clamped(s, "fadeInSpeed", 1, 100) {
            self.fade_in_speed = v;
        }
        if let Some(v) = get_clamped(s, "fadeOutSpeed", 1, 100) {
            self.fade_out_speed = v;
        }
        if let Some(v) = get_clamped(s, "starOnTime", 1, 100) {
            self.star_on_time = v;
        }
        if let Some(v) = get_clamped::<i32>(s, "backColorBrightness", 0, 100) {
            if v != self.back_brightness {
                self.background_changed = true;
            }
            self.back_brightness = v;
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        vec![
            color_item(ids.id("backColor"), "Background color:", self.back_color),
            slider(
                ids.id("backColorBrightness"),
                "Background brightness",
                self.back_brightness.into(),
                0,
                100,
            ),
            colors_item(ids.id("colorsPickerStar"), "", &self.star_colors),
            slider(
                ids.id("starDensity"),
                "Star density",
                self.density.into(),
                10,
                90,
            ),
            slider(
                ids.id("fadeInSpeed"),
                "Star fade in speed",
                self.fade_in_speed.into(),
                1,
                100,
            ),
            slider(
                ids.id("fadeOutSpeed"),
                "Star fade out speed",
                self.fade_out_speed.into(),
                1,
                100,
            ),
            slider(
                ids.id("starOnTime"),
                "Star on time",
                self.star_on_time.into(),
                1,
                100,
            ),
        ]
    }

    fn on_ui(&mut self, event: &Event, _ui: &mut dyn UiCtx) {
        match event.id.as_str() {
            "colorsPickerStar" => {
                self.star_colors = picker_colors(event_colors(event.value.as_ref()));
                return;
            }
            "backColor" => {
                if let Some(c) = event_color(event.value.as_ref()) {
                    self.back_color = c;
                    self.background_changed = true;
                }
                return;
            }
            _ => {}
        }
        let Some(v) = event.value_int().and_then(|v| i32::try_from(v).ok()) else {
            return;
        };
        match event.id.as_str() {
            "backColorBrightness" => {
                self.back_brightness = v.clamp(0, 100);
                self.background_changed = true;
            }
            "starDensity" => {
                self.density = v.clamp(10, 90);
                self.density_changed = true;
            }
            "fadeInSpeed" => self.fade_in_speed = v.clamp(1, 100),
            "fadeOutSpeed" => self.fade_out_speed = v.clamp(1, 100),
            "starOnTime" => self.star_on_time = v.clamp(1, 100),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::info::BaseField;
    use crate::testing::Harness;
    use crate::zone::ZoneShape;

    fn stars(h: &Harness) -> usize {
        (0..20).filter(|i| h.led(0, *i) != Color::BLACK).count()
    }

    #[test]
    fn half_the_leds_become_stars_and_fade_in_over_time() {
        let clock = std::sync::Arc::new(crate::services::FixedClock::default());
        let mut h = Harness::new("StarryNight", vec![ZoneShape::linear(20)]);
        h.services.clock = clock.clone();
        h.set(BaseField::Random, |b| b.random = false);
        h.effect
            .load(&json!({"starColors": [0xFF_FF_FF], "backColorBrightness": 0}));
        h.frames(1);
        // Delayed stars show the (black) background.
        assert_eq!(stars(&h), 0);
        // Delays stay below 1 s and fades below 3 s: half a second later some stars glow,
        // and no more than the 10 stars (50 % density) ever exist.
        let mut seen = 0;
        for t in 1..=40 {
            clock
                .millis
                .store(t * 100, std::sync::atomic::Ordering::Relaxed);
            h.frames(1);
            seen = seen.max(stars(&h));
            assert!(stars(&h) <= 10);
        }
        assert!(seen > 0, "no star lit within 4 s");
    }

    #[test]
    fn settings_round_trip_with_the_cpp_keys() {
        let mut a = StarryNight::default();
        a.load(
            &json!({"starColors": [255, 65280], "starDensity": 95, "fadeInSpeed": 7,
            "fadeOutSpeed": 8, "starOnTime": 9, "backgroundColors": 16_711_680,
            "backColorBrightness": 20}),
        );
        assert_eq!(a.density, 90, "slider range 10..90");
        let saved = a.save();
        assert_eq!(saved["starColors"], json!([255, 65280]));
        assert_eq!(saved["backgroundColors"], 16_711_680);
        assert_eq!(saved["starOnTime"], 9);
        assert_eq!(a.background(), Color::new(0, 0, 51));
    }

    #[test]
    fn lowering_the_density_retires_stars_first() {
        let mut a = StarryNight::default();
        let shape = ZoneShape::linear(10);
        a.zones_changed(&[&shape], &mut Rng::with_seed(1));
        let base = Base::default();
        let mut rng = Rng::with_seed(2);
        a.update_stars(&base, &mut rng, 0);
        assert_eq!(a.stars.len(), 5);
        a.density = 20;
        a.density_changed = true;
        a.update_stars(&base, &mut rng, 0);
        // The removed stars are inactive for one frame (painted with the background).
        assert_eq!(a.stars.len(), 5);
        assert!(a.stars[2..].iter().all(|s| s.status == StarState::Inactive));
        a.update_stars(&base, &mut rng, 0);
        assert_eq!(a.stars.len(), 2);
    }
}
