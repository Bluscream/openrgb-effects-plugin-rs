//! Layers: groups of layers, each layer another effect, combined with blend modes.
//!
//! A frame runs the groups in order. Each group blacks the zones out, steps its layers in order
//! (each written with its own brightness/temperature/tint) and blends every layer over the
//! ones below with the layer's blend mode, then applies the Layers effect's own brightness,
//! temperature and tint. Groups after the first are blended over the previous groups' result
//! with the group's blend mode. The first layer's and the first group's modes are unused.
//!
//! Differences from the C++: loading settings stops the previous groups' effects (the C++
//! clears the tabs without deleting them, so their effects keep running unseen); layers can be
//! moved up and down (the C++ has no reordering); layers of unknown effects are skipped (the
//! C++ crashes).

mod model;
#[cfg(test)]
mod tests;
mod ui;
mod window;

use crate::effect::{Effect, Ids, StepContext, UiCtx};
use crate::info::{Category, EffectInfo};
use crate::services::Services;
use crate::zone::{Zone, ZoneShape};
use fastrand::Rng;
use model::{Group, Layer, combo_index, compose, snapshot};
use openrgb_plugin_core::ui::Event;
use openrgb_plugin_core::ui::Item;
use serde_json::{Value, json};
use ui::Target;

pub(crate) static INFO: EffectInfo = EffectInfo {
    description: "Combine effects together.<br /><a href=\"https://en.wikipedia.org/wiki/Blend_modes\">Help about blend modes</a>",
    supports_random: false,
    has_custom_settings: true,
    expand_custom_settings: true,
    ..EffectInfo::new("Layers", "Layers", Category::Special)
};

/// Layers.
pub struct Layers {
    groups: Vec<Group>,
    next_id: u64,
    shapes: Vec<ZoneShape>,
    running: bool,
    services: Option<Services>,
    current_tab: String,
}

impl std::fmt::Debug for Layers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Layers")
            .field("groups", &self.groups.len())
            .finish_non_exhaustive()
    }
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            groups: Vec::new(),
            next_id: 1,
            shapes: Vec::new(),
            running: false,
            services: None,
            current_tab: ui::HOME.into(),
        }
    }
}

impl Layers {
    fn new_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// `AddLayerGroup`: named after the tab count (help tab included), so a group added
    /// after removing one can repeat a number, as in the C++.
    fn add_group(&mut self) -> usize {
        let id = self.new_id();
        self.groups.push(Group {
            id,
            number: self.groups.len() + 1,
            layers: Vec::new(),
            composer: 0,
        });
        self.groups.len() - 1
    }

    fn add_layer(&mut self, group: usize, mut layer: Layer) {
        layer.attach(&self.shapes, self.running, self.services.as_ref());
        self.groups[group].layers.push(layer);
    }

    /// `ClearLayerGroups` (stopping the effects, see the module notes).
    fn clear(&mut self) {
        let services = self.services.clone();
        for g in &mut self.groups {
            for l in &mut g.layers {
                l.detach(services.as_ref());
            }
        }
        self.groups.clear();
        self.current_tab = ui::HOME.into();
    }

    fn group_index(&self, id: u64) -> Option<usize> {
        self.groups.iter().position(|g| g.id == id)
    }

    fn layer_index(&self, id: u64) -> Option<(usize, usize)> {
        self.groups
            .iter()
            .enumerate()
            .find_map(|(g, group)| group.layers.iter().position(|l| l.id == id).map(|l| (g, l)))
    }

    fn load_group(&mut self, j: &Value) {
        let g = self.add_group();
        let layers = j.get("layers").and_then(Value::as_array).cloned();
        for layer_json in layers.unwrap_or_default() {
            let id = self.new_id();
            if let Some(layer) = Layer::from_json(id, &layer_json) {
                self.add_layer(g, layer);
            }
        }
        if let Some(v) = j.get("composer_fn").and_then(Value::as_i64) {
            self.groups[g].composer = combo_index(v);
        }
    }

    /// Events of a group tab. Returns whether the settings area must be rebuilt.
    fn on_group(&mut self, id: u64, item: &str, event: &Event, ui: &mut dyn UiCtx) -> bool {
        let Some(g) = self.group_index(id) else {
            return false;
        };
        match item {
            "remove" => {
                let mut group = self.groups.remove(g);
                for l in &mut group.layers {
                    l.detach(self.services.as_ref());
                    ui.close_window(&ui.ids().id(&window::window_id(l.id)));
                }
                self.current_tab = ui::HOME.into();
                true
            }
            "clear" => {
                for mut l in std::mem::take(&mut self.groups[g].layers) {
                    l.detach(self.services.as_ref());
                    ui.close_window(&ui.ids().id(&window::window_id(l.id)));
                }
                true
            }
            "composer" => {
                if let Some(v) = event.value_int() {
                    self.groups[g].composer = v;
                }
                false
            }
            "add" => {
                let Some(class) = event.key.as_deref().and_then(|k| k.strip_prefix("add:")) else {
                    return false;
                };
                let lid = self.new_id();
                match Layer::added(lid, class) {
                    Some(layer) => {
                        self.add_layer(g, layer);
                        true
                    }
                    None => false,
                }
            }
            _ => false,
        }
    }

    /// Events of a layer row or its settings window.
    fn on_layer(&mut self, id: u64, item: &str, event: &Event, ui: &mut dyn UiCtx) -> bool {
        let Some((g, l)) = self.layer_index(id) else {
            return false;
        };
        match item {
            "win" => false,
            "edit" => {
                let w = window::window(ui.ids(), &self.groups[g].layers[l]);
                ui.open_window(w);
                false
            }
            "remove" => {
                let mut layer = self.groups[g].layers.remove(l);
                layer.detach(self.services.as_ref());
                ui.close_window(&ui.ids().id(&window::window_id(id)));
                true
            }
            "up" | "down" => {
                let layers = &mut self.groups[g].layers;
                let to = if item == "up" {
                    l.checked_sub(1)
                } else {
                    Some(l + 1)
                };
                match to {
                    Some(to) if to < layers.len() => {
                        layers.swap(l, to);
                        true
                    }
                    _ => false,
                }
            }
            "composer" => {
                if let Some(v) = event.value_int() {
                    self.groups[g].layers[l].composer = v;
                }
                false
            }
            other => {
                window::on_event(&mut self.groups[g].layers[l], other, event, ui);
                false
            }
        }
    }
}

impl Effect for Layers {
    fn info(&self) -> &'static EffectInfo {
        &INFO
    }

    fn step(&mut self, ctx: &mut StepContext<'_>, zones: &mut [Zone<'_>]) {
        let base = ctx.base;
        for (g, group) in self.groups.iter_mut().enumerate() {
            let below = (g > 0).then(|| snapshot(zones));
            group.step(ctx.services, zones, base);
            if let Some(below) = below {
                compose(zones, &below, group.composer);
            }
        }
    }

    fn zones_changed(&mut self, zones: &[&ZoneShape], _rng: &mut Rng) {
        self.shapes = zones.iter().map(|z| (*z).clone()).collect();
        for g in &mut self.groups {
            for l in &mut g.layers {
                l.inst.effect.zones_changed(zones, &mut l.inst.rng);
            }
        }
    }

    fn state_changed(&mut self, running: bool, services: &Services) {
        self.running = running;
        self.services = Some(services.clone());
        for g in &mut self.groups {
            for l in &mut g.layers {
                l.inst.effect.state_changed(running, services);
            }
        }
    }

    fn save(&self) -> Value {
        let groups: Vec<Value> = self.groups.iter().map(Group::to_json).collect();
        json!({ "groups": groups })
    }

    fn load(&mut self, settings: &Value) {
        self.clear();
        let groups = settings.get("groups").and_then(Value::as_array).cloned();
        for group in groups.unwrap_or_default() {
            self.load_group(&group);
        }
    }

    fn ui(&self, ids: &Ids) -> Vec<Item> {
        ui::items(self, ids)
    }

    fn on_ui(&mut self, event: &Event, ui: &mut dyn UiCtx) {
        let rebuild = match ui::parse(&event.id) {
            Target::Other("new_group") => {
                let g = self.add_group();
                self.current_tab = format!("g{}", self.groups[g].id);
                true
            }
            Target::Other("groups") => {
                if event.event == "current"
                    && let Some(key) = event.value_str()
                {
                    key.clone_into(&mut self.current_tab);
                }
                false
            }
            Target::Other(_) => false,
            Target::Group(id, item) => self.on_group(id, item, event, ui),
            Target::Layer(id, item) => self.on_layer(id, item, event, ui),
        };
        if rebuild {
            ui.rebuild();
        }
    }
}
