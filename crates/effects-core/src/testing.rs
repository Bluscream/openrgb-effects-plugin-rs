//! Test harness: steps an effect over in-memory zones like the engine does.

use crate::color::Color;
use crate::effect::{Effect, StepContext};
use crate::info::{Base, BaseField};
use crate::registry;
use crate::services::Services;
use crate::zone::{Adjust, Zone, ZoneShape};
use fastrand::Rng;

/// An effect, its settings and zones, with persistent LED buffers.
pub struct Harness {
    /// The effect
    pub effect: Box<dyn Effect>,
    /// Its shared settings
    pub base: Base,
    /// Zone shapes, in step order
    pub shapes: Vec<ZoneShape>,
    /// Per-zone reverse flags
    pub reverse: Vec<bool>,
    /// LED buffers (adjusted colours)
    pub buffers: Vec<Vec<Color>>,
    /// Seeded random numbers
    pub rng: Rng,
    /// Fixed services
    pub services: Services,
}

impl Harness {
    /// Creates `class_name` with its defaults and tells it about the zones.
    ///
    /// # Panics
    /// When the class is unknown.
    #[must_use]
    pub fn new(class_name: &str, shapes: Vec<ZoneShape>) -> Self {
        let mut rng = Rng::with_seed(7);
        let (effect, base) = registry::create(class_name, &mut rng)
            .unwrap_or_else(|| panic!("unknown effect {class_name}"));
        let mut h = Self {
            effect,
            base,
            reverse: vec![false; shapes.len()],
            buffers: shapes.iter().map(|s| vec![Color::BLACK; s.leds]).collect(),
            shapes,
            rng,
            services: Services::fixed(),
        };
        h.zones_changed();
        h
    }

    /// Re-announces the zones (after changing `shapes`).
    pub fn zones_changed(&mut self) {
        self.buffers = self
            .shapes
            .iter()
            .map(|s| vec![Color::BLACK; s.leds])
            .collect();
        self.reverse.resize(self.shapes.len(), false);
        let refs: Vec<&ZoneShape> = self.shapes.iter().collect();
        self.effect.zones_changed(&refs, &mut self.rng);
    }

    /// Changes a shared setting and notifies the effect.
    pub fn set(&mut self, field: BaseField, apply: impl FnOnce(&mut Base)) {
        apply(&mut self.base);
        self.effect.base_changed(field, &self.base, &mut self.rng);
    }

    /// Steps one frame.
    pub fn frame(&mut self) {
        let adjust = Adjust::new(
            self.base.brightness,
            100,
            self.base.temperature,
            self.base.tint,
        );
        let mut zones: Vec<Zone<'_>> = self
            .shapes
            .iter()
            .zip(self.buffers.iter_mut())
            .zip(&self.reverse)
            .map(|((s, b), r)| Zone::new(s, *r, adjust, b))
            .collect();
        let mut ctx = StepContext {
            base: &self.base,
            rng: &mut self.rng,
            services: &self.services,
        };
        self.effect.step(&mut ctx, &mut zones);
    }

    /// Steps `n` frames.
    pub fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }

    /// LED `led` of zone `zone`.
    #[must_use]
    pub fn led(&self, zone: usize, led: usize) -> Color {
        self.buffers[zone][led]
    }
}
