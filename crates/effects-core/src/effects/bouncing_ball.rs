//! Bouncing Ball: a rainbow-tinted ball dropping and bouncing in each zone
//! (`BouncingBall` + `BouncingBallSimulation`).

use super::common::get;
use crate::color::{Hsv, hsv2rgb, hue_from_f32};
use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Base, BaseField, Category, EffectInfo};
use crate::zone::{Zone, ZoneShape, ZoneType};
use fastrand::Rng;
use openrgb_plugin_core::ui::{Event, Item, Slider};
use serde_json::{Value, json};
use std::collections::HashSet;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "A ball bounces around your RGB setup",
    has_custom_settings: true,
    ..EffectInfo::new("BouncingBall", "Bouncing Ball", Category::Advanced)
};

/// `BouncingBallSimulation::GetGravity`.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // float return
fn gravity_of(value: i32) -> f32 {
    if value <= 10 {
        value as f32
    } else {
        (10.0 + 1.07_f64.powf(f64::from(value))) as f32
    }
}

/// One zone's simulation.
#[derive(Debug)]
struct Sim {
    rng: Rng,
    width: i32,
    height: i32,
    num_leds: i32,
    /// Mapped through the matrix map (only `ZONE_TYPE_MATRIX`, not the looping types)
    mapped: bool,
    dt: f32,
    radius: f32,
    drop_percent: i32,
    spectrum: i32,
    hue: f32,
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    ddx: f32,
    ddy: f32,
    impact: f32,
    points: Vec<(i32, i32)>,
    brightness: Vec<u8>,
    old: HashSet<u32>,
    clear: bool,
}

/// The effect's settings handed to new simulations.
#[derive(Debug, Clone, Copy)]
struct Params {
    radius: i32,
    gravity: i32,
    horizontal: i32,
    spectrum: i32,
    drop_percent: i32,
}

impl Sim {
    #[allow(clippy::cast_precision_loss)] // dimensions and velocities are small
    fn new(shape: &ZoneShape, fps: u32, p: Params, rng: Rng) -> Self {
        let i = |v: usize| i32::try_from(v).unwrap_or(i32::MAX);
        let (width, height) = if shape.is_matrix() {
            (i(shape.width), i(shape.height))
        } else {
            (1, i(shape.leds))
        };
        let mut s = Self {
            rng,
            width,
            height,
            num_leds: width.wrapping_mul(height),
            mapped: shape.zone_type == ZoneType::Matrix,
            dt: 1.0 / fps.max(1) as f32,
            radius: p.radius as f32,
            drop_percent: p.drop_percent,
            spectrum: p.spectrum,
            hue: 0.0,
            x: 0.0,
            y: 0.0,
            // The C++ reads its uninitialised dx for the sign; initSimulation flips it at random.
            dx: p.horizontal as f32,
            dy: 0.0,
            ddx: 0.0,
            ddy: gravity_of(p.gravity),
            impact: 0.0,
            points: Vec::new(),
            brightness: Vec::new(),
            old: HashSet::new(),
            clear: false,
        };
        s.calculate_points();
        s.init();
        s
    }

    /// `calculatePointsInCircle((int) radius)`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // C++ conversions
    fn calculate_points(&mut self) {
        let radius = self.radius as i32;
        self.points.clear();
        self.brightness.clear();
        for rx in -radius..=radius {
            for ry in -radius..=radius {
                if rx * rx + ry * ry <= radius * radius {
                    let distance = (f64::from(rx).powf(2.0) + f64::from(ry).powf(2.0)).sqrt();
                    self.points.push((rx, ry));
                    self.brightness
                        .push(((1.0 - distance / f64::from(radius)) * 255.0) as i64 as u8);
                }
            }
        }
    }

    /// `initSimulation`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // float maths
    fn init(&mut self) {
        let drop = (f64::from(self.drop_percent) / 100.0
            * f64::from(self.height.wrapping_sub(1).cast_unsigned())) as f32;
        self.impact = (2.0 * self.ddy * drop).sqrt();
        self.y = self.height as f32 - drop;
        self.dy = 0.0;
        self.x = self.rng.i32(0..=self.width.saturating_sub(1).max(0)) as f32;
        if self.rng.bool() {
            self.dx = -self.dx;
        }
        self.old.clear();
        self.clear = true;
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss
    )] // C++ int(float) conversions
    fn draw(&mut self, zone: &mut Zone<'_>) {
        if self.clear {
            zone.set_all(crate::color::Color::BLACK);
            self.clear = false;
        }
        let hue = hue_from_f32(self.hue);
        let mut new = HashSet::new();
        for (i, &(rx, ry)) in self.points.iter().enumerate() {
            let (px, py) = (self.x + rx as f32, self.y + ry as f32);
            let index = (py as i32).wrapping_mul(self.width).wrapping_add(px as i32);
            if px < 0.0
                || px >= self.width as f32
                || py < 0.0
                || py >= self.height as f32
                || index < 0
                || index >= self.num_leds
            {
                continue;
            }
            let color = hsv2rgb(&Hsv {
                hue,
                saturation: 255,
                value: self.brightness[i],
            });
            let led = if self.mapped {
                zone.shape
                    .map_at((index % self.width) as usize, (index / self.width) as usize)
            } else {
                index as u32
            };
            zone.set_mapped(led, color);
            new.insert(led);
            self.old.remove(&led);
        }
        for led in self.old.drain() {
            zone.set_mapped(led, crate::color::Color::BLACK);
        }
        self.old = new;
    }

    #[allow(clippy::cast_precision_loss)] // int to float as in the C++
    fn advance(&mut self, matrix: bool) {
        let (w, h, dt) = (self.width as f32, self.height as f32, self.dt);
        if matrix {
            let dxp = self.dx + self.ddx * dt;
            let xp = self.x + dxp * dt;
            if xp < 0.0 {
                let percent = xp / (xp - self.x);
                self.dx = -dxp;
                self.x = self.dx * dt * percent;
            } else if xp >= w {
                let percent = (xp - w - 1.0) / (xp - self.x);
                self.dx = -dxp;
                self.x = (self.width - 1) as f32 + self.dx * dt * percent;
            } else {
                self.x += self.dx * dt;
            }
        }
        let dyp = self.dy + self.ddy * dt;
        let yp = self.y + dyp * dt;
        if yp >= h {
            let percent = (yp - h - 1.0) / (yp - self.y);
            self.dy = -self.impact + self.ddy * dt * percent;
            self.y = (self.height - 1) as f32 + self.dy * dt * percent;
        } else {
            self.dy += self.ddy * dt;
            self.y += self.dy * dt;
        }
        self.hue += self.spectrum as f32 * dt;
        if self.hue >= 360.0 {
            self.hue = 0.0;
        }
    }
}

/// Sliders: key (JSON), id, label, minimum, maximum.
const SLIDERS: [(&str, &str, i64, i64); 5] = [
    ("radius", "Ball Radius", 1, 100),
    ("gravity", "Gravity", 1, 100),
    ("horizontalVelocity", "Horizontal Velocity", 0, 100),
    ("spectrumVelocity", "Spectrum Velocity", 0, 100),
    ("dropHeightPercent", "Drop Height %", 0, 100),
];

/// Bouncing Ball.
#[derive(Debug)]
pub struct BouncingBall {
    sims: Vec<Sim>,
    /// The members (`gravity` holds `int(GetGravity(slider))`)
    params: Params,
    /// Slider positions, indexed like [`SLIDERS`]
    sliders: [i64; 5],
    fps: u32,
}

impl Default for BouncingBall {
    fn default() -> Self {
        let mut s = Self {
            sims: Vec::new(),
            params: Params {
                radius: 0,
                gravity: 0,
                horizontal: 0,
                spectrum: 0,
                drop_percent: 0,
            },
            sliders: [1, 1, 0, 0, 0],
            fps: 60,
        };
        s.reset_defaults();
        s
    }
}

impl BouncingBall {
    /// `SetDefaults` (radius, drop height, gravity, horizontal, spectrum).
    fn reset_defaults(&mut self) {
        for (i, v) in [(0, 15), (4, 90), (1, 10), (2, 10), (3, 10)] {
            self.set_slider(i, v);
        }
    }

    /// `slider->setValue(v)`: the slot runs only when the slider moves.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // int members
    fn set_slider(&mut self, i: usize, v: i64) {
        let (.., min, max) = SLIDERS[i];
        let v = v.clamp(min, max);
        if v == self.sliders[i] {
            return;
        }
        self.sliders[i] = v;
        let value = i32::try_from(v).unwrap_or(0);
        for sim in &mut self.sims {
            match i {
                0 => {
                    sim.radius = value as f32;
                    sim.calculate_points();
                }
                1 => {
                    sim.ddy = gravity_of(value);
                    sim.init();
                }
                2 => sim.dx = (value * if sim.dx < 0.0 { -1 } else { 1 }) as f32,
                3 => sim.spectrum = value,
                _ => {
                    sim.drop_percent = value;
                    sim.init();
                }
            }
        }
        match i {
            0 => self.params.radius = value,
            1 => self.params.gravity = gravity_of(value) as i32,
            2 => self.params.horizontal = value,
            3 => self.params.spectrum = value,
            _ => self.params.drop_percent = value,
        }
    }

    fn member(&self, i: usize) -> i32 {
        match i {
            0 => self.params.radius,
            1 => self.params.gravity,
            2 => self.params.horizontal,
            3 => self.params.spectrum,
            _ => self.params.drop_percent,
        }
    }
}

impl Effect for BouncingBall {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn defaults(&mut self, base: &mut Base, _rng: &mut Rng) {
        self.fps = base.fps;
    }

    fn step(&mut self, _ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let i = |v: usize| i32::try_from(v).unwrap_or(i32::MAX);
        for (sim, zone) in self.sims.iter_mut().zip(zones.iter_mut()) {
            let matrix = zone.shape.is_matrix();
            // DetectSizesChanges: matrices only.
            if matrix && (sim.width != i(zone.shape.width) || sim.height != i(zone.shape.height)) {
                if sim.width != i(zone.shape.width) {
                    sim.width = i(zone.shape.width);
                    sim.num_leds = sim.width.wrapping_mul(sim.height);
                    sim.calculate_points();
                    sim.init();
                }
                if sim.height != i(zone.shape.height) {
                    sim.height = i(zone.shape.height);
                    sim.num_leds = sim.width.wrapping_mul(sim.height);
                    sim.calculate_points();
                    sim.init();
                }
            }
            sim.draw(zone);
            sim.advance(matrix);
        }
    }

    fn zones_changed(&mut self, zones: &[&ZoneShape], rng: &mut Rng) {
        self.sims = zones
            .iter()
            .map(|z| Sim::new(z, self.fps, self.params, Rng::with_seed(rng.u64(..))))
            .collect();
    }

    #[allow(clippy::cast_precision_loss)] // 1–60
    fn base_changed(&mut self, field: BaseField, base: &Base, _rng: &mut Rng) {
        if field == BaseField::Fps {
            self.fps = base.fps;
            for sim in &mut self.sims {
                sim.dt = 1.0 / base.fps.max(1) as f32;
            }
        }
    }

    fn save(&self) -> Value {
        json!({
            "radius": self.params.radius,
            "gravity": self.params.gravity,
            "horizontalVelocity": self.params.horizontal,
            "spectrumVelocity": self.params.spectrum,
            "dropHeightPercent": self.params.drop_percent,
        })
    }

    fn load(&mut self, settings: &Value) {
        // radius, gravity, horizontal, spectrum, drop height: the C++ order.
        for (i, (key, ..)) in SLIDERS.iter().enumerate() {
            if let Some(v) = get::<i64>(settings, key) {
                self.set_slider(i, v);
            }
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        let mut items = vec![Item::Button {
            id: ids.id("defaults"),
            label: "Defaults".to_owned(),
        }];
        for (i, (key, label, min, max)) in SLIDERS.iter().enumerate() {
            // The C++ shows the member next to the slider (gravity as GetGravity, 2 decimals).
            let shown = if i == 1 {
                format!(
                    "{:.2}",
                    gravity_of(i32::try_from(self.sliders[1]).unwrap_or(1))
                )
            } else {
                self.member(i).to_string()
            };
            items.push(Item::Slider(Slider {
                id: ids.id(key),
                label: format!("{label} ({shown})"),
                value: self.sliders[i],
                min: *min,
                max: *max,
                ..Slider::default()
            }));
        }
        items
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        if event.id == "defaults" {
            self.reset_defaults();
            ui.rebuild();
        } else if let Some(i) = SLIDERS.iter().position(|s| s.0 == event.id)
            && let Some(v) = event.value_int()
        {
            self.set_slider(i, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gravity_member_is_the_truncated_simulation_gravity() {
        let mut b = BouncingBall::default();
        assert_eq!(b.params.gravity, 10);
        b.load(&json!({"gravity": 20}));
        // int(10 + 1.07^20) = 13
        assert_eq!(b.save()["gravity"], 13);
        assert_eq!(b.sliders[1], 20);
        assert!((gravity_of(20) - 13.869_684).abs() < 1e-4);
    }

    #[test]
    fn ball_points_fade_from_the_centre() {
        let shape = ZoneShape::linear(10);
        let mut b = BouncingBall::default();
        b.load(&json!({"radius": 2}));
        let sim = Sim::new(&shape, 60, b.params, Rng::with_seed(1));
        let centre = sim.points.iter().position(|p| *p == (0, 0)).unwrap();
        assert_eq!(sim.brightness[centre], 255);
        assert_eq!(sim.points.len(), 13);
    }
}
