//! Groups of layers (`LayerGroupEntry`, `LayerEntry`): each layer owns an effect instance and a
//! blend mode; a frame steps the layers in order and blends each over what is below it.

use crate::color::{BlendFn, Color, apply_adjustments};
use crate::effect::StepContext;
use crate::engine::{Instance, Source, new_effect_defaults};
use crate::info::Base;
use crate::services::Services;
use crate::zone::{Zone, ZoneShape};
use serde_json::{Map, Value, json};

/// `ApplyColorBlendFn` by combo index; an index outside the list blends to black (the C++
/// `default: return OFF()`).
pub fn blend(index: i64, below: Color, above: Color) -> Color {
    BlendFn::from_index(index).map_or(Color::BLACK, |f| f.apply(below, above))
}

/// `setCurrentIndex(v)` on a blend combo: out-of-range values select nothing (-1).
pub fn combo_index(v: i64) -> i64 {
    if BlendFn::from_index(v).is_some() {
        v
    } else {
        -1
    }
}

/// One layer: an effect and how it blends over the layers below.
pub struct Layer {
    /// Stable id (UI item ids, settings window)
    pub id: u64,
    /// The effect and its shared settings
    pub inst: Instance,
    /// Blend mode index (`composer_fn`; MULTIPLY = 0 for new layers)
    pub composer: i64,
}

/// One group: layers blended together, then blended over the groups before it.
pub struct Group {
    /// Stable id (UI item ids)
    pub id: u64,
    /// The number in its tab title ("Group N", the tab count when it was added)
    pub number: usize,
    /// Layers, bottom first
    pub layers: Vec<Layer>,
    /// Blend mode index over the previous groups
    pub composer: i64,
}

/// The colours of every zone, for blending (`ControllerZone::colors`).
pub fn snapshot(zones: &[Zone<'_>]) -> Vec<Vec<Color>> {
    zones.iter().map(|z| z.colors().to_vec()).collect()
}

/// Blends the zones' current colours over `below` with `composer`.
pub fn compose(zones: &mut [Zone<'_>], below: &[Vec<Color>], composer: i64) {
    for (zone, below) in zones.iter_mut().zip(below) {
        for (c, b) in zone.colors_mut().iter_mut().zip(below) {
            *c = blend(composer, *b, *c);
        }
    }
}

impl Layer {
    /// Steps the layer's effect into `zones`, written with the effect's own brightness,
    /// temperature and tint (and each zone's brightness), like `ControllerZone::SetLED`.
    pub fn step(&mut self, services: &Services, zones: &mut [Zone<'_>]) {
        let inst = &mut self.inst;
        let b = &inst.base;
        let mut sub: Vec<Zone<'_>> = zones
            .iter_mut()
            .map(|z| {
                let adjust = z.adjust().for_effect(b.brightness, b.temperature, b.tint);
                z.with_adjust(adjust)
            })
            .collect();
        let mut ctx = StepContext {
            base: &inst.base,
            rng: &mut inst.rng,
            services,
        };
        inst.effect.step(&mut ctx, &mut sub);
    }

    /// `LayerEntry::ToJson`.
    pub fn to_json(&self) -> Value {
        json!({
            "effect_settings": self.inst.to_json(true),
            "composer_fn": self.composer,
        })
    }

    /// `LayerEntry::FromJson`; `None` without `effect_settings` or for an unknown effect (the
    /// C++ would crash there).
    pub fn from_json(id: u64, j: &Value) -> Option<Self> {
        let settings = j.get("effect_settings")?;
        let class = settings.get("EffectClassName")?.as_str()?;
        let mut inst = Instance::new(class, id, fastrand::u64(..))?;
        // FromJson sets the shared values but neither the custom name nor the now-playing
        // flag; missing colours, brightness, temperature and tint keep their defaults.
        let mut applied = settings.as_object().cloned().unwrap_or_default();
        applied.remove("CustomName");
        applied.remove("UseNowPlayingColors");
        inst.apply_json(&Value::Object(applied), Source::Pattern);
        let composer = j
            .get("composer_fn")
            .and_then(Value::as_i64)
            .map_or(0, combo_index);
        Some(Self { id, inst, composer })
    }

    /// A layer for an effect picked from the list (`EffectList::AddEffect`).
    pub fn added(id: u64, class: &str) -> Option<Self> {
        let mut inst = Instance::new(class, id, fastrand::u64(..))?;
        inst.apply_new_defaults(&new_effect_defaults());
        Some(Self {
            id,
            inst,
            composer: 0,
        })
    }

    /// Tells the effect about the zones and the running state (`AddLayerEntry`).
    pub fn attach(&mut self, shapes: &[ZoneShape], running: bool, services: Option<&Services>) {
        let refs: Vec<&ZoneShape> = shapes.iter().collect();
        self.inst.effect.zones_changed(&refs, &mut self.inst.rng);
        if let Some(s) = services {
            self.inst.effect.state_changed(running, s);
        }
    }

    /// The layer goes away (`~LayerEntry`: `EffectState(false)`).
    pub fn detach(&mut self, services: Option<&Services>) {
        if let Some(s) = services {
            self.inst.effect.state_changed(false, s);
        }
    }
}

impl Group {
    /// `LayerGroupEntry::StepEffect`: black, the layers blended in order, then the Layers
    /// effect's own brightness, temperature and tint over every LED.
    pub fn step(&mut self, services: &Services, zones: &mut [Zone<'_>], base: &Base) {
        for zone in zones.iter_mut() {
            zone.colors_mut().fill(Color::BLACK);
        }
        for (l, layer) in self.layers.iter_mut().enumerate() {
            let below = (l > 0).then(|| snapshot(zones));
            layer.step(services, zones);
            if let Some(below) = below {
                compose(zones, &below, layer.composer);
            }
        }
        #[allow(clippy::cast_precision_loss)] // 0–100
        let brightness = base.brightness as f32 / 100.0;
        for zone in zones.iter_mut() {
            for c in zone.colors_mut() {
                *c = apply_adjustments(*c, brightness, base.temperature, base.tint);
            }
        }
    }

    /// `LayerGroupEntry::ToJson`.
    pub fn to_json(&self) -> Value {
        let mut j = Map::new();
        j.insert(
            "layers".into(),
            Value::Array(self.layers.iter().map(Layer::to_json).collect()),
        );
        j.insert("composer_fn".into(), self.composer.into());
        Value::Object(j)
    }
}
