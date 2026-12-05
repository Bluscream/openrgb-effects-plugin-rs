//! Running effects on OpenRGB's devices: instances in tab order, zone assignment, frame
//! threads and the profile format (`EffectManager` and the profile half of
//! `OpenRGBEffectTab`).

pub mod album_map;
mod instance;
mod runner;
mod state;
pub mod zones;

pub use instance::{
    Instance, MAX_NAME_CHARS, NewEffectDefaults, Source, elide, new_effect_defaults, sanitize_name,
    set_new_effect_defaults,
};
pub use runner::LedSink;
pub use state::{Assignment, Assignments, Preview};
pub use zones::{LiveZone, ZoneKey};

use crate::services::Services;
use crate::zone::ZoneShape;
use openrgb_plugin_core::Controller;
use runner::Runner;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Profile format version (`OpenRGBEffectSettings::version`).
pub const PROFILE_VERSION: u64 = 2;

pub(crate) struct Shared {
    assignments: Mutex<Assignments>,
    instances: Mutex<Vec<(u64, Arc<Mutex<Instance>>)>>,
    runners: Mutex<HashMap<u64, Runner>>,
    pub(crate) sink: Arc<dyn LedSink>,
    pub(crate) services: Services,
    next_id: AtomicU64,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panicking effect must not take the bookkeeping down with it.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    pub(crate) fn lock_assignments(&self) -> MutexGuard<'_, Assignments> {
        lock(&self.assignments)
    }

    pub(crate) fn instance(&self, id: u64) -> Option<Arc<Mutex<Instance>>> {
        lock(&self.instances)
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, inst)| Arc::clone(inst))
    }
}

/// The effects engine. Cheap to clone; every method may be called from any thread.
#[derive(Clone)]
pub struct Engine {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine").finish_non_exhaustive()
    }
}

impl Engine {
    /// An engine writing to `sink`.
    #[must_use]
    pub fn new(sink: Arc<dyn LedSink>, services: Services) -> Self {
        Self {
            shared: Arc::new(Shared {
                assignments: Mutex::new(Assignments::default()),
                instances: Mutex::new(Vec::new()),
                runners: Mutex::new(HashMap::new()),
                sink,
                services,
                next_id: AtomicU64::new(1),
            }),
        }
    }

    /// The platform inputs effects read.
    #[must_use]
    pub fn services(&self) -> &Services {
        &self.shared.services
    }

    /// Creates an instance of `class_name` (not yet added).
    #[must_use]
    pub fn create(&self, class_name: &str) -> Option<Instance> {
        let id = self.shared.next_id.fetch_add(1, Ordering::Relaxed);
        Instance::new(class_name, id, fastrand::u64(..))
    }

    /// Adds an instance as the last tab; returns its id.
    #[must_use = "the id addresses the new instance"]
    pub fn add(&self, instance: Instance) -> u64 {
        let id = instance.id;
        lock(&self.shared.instances).push((id, Arc::new(Mutex::new(instance))));
        self.notify(&[id]);
        id
    }

    /// Stops and removes an effect (`CloseRequest`).
    pub fn remove(&self, id: u64) {
        self.stop(id);
        lock(&self.shared.instances).retain(|(i, _)| *i != id);
        self.shared.lock_assignments().remove(id);
    }

    /// Effect ids in tab order.
    #[must_use]
    pub fn ids(&self) -> Vec<u64> {
        lock(&self.shared.instances)
            .iter()
            .map(|(i, _)| *i)
            .collect()
    }

    /// An effect instance.
    #[must_use]
    pub fn instance(&self, id: u64) -> Option<Arc<Mutex<Instance>>> {
        self.shared.instance(id)
    }

    /// Runs `f` with an instance locked.
    pub fn with<T>(&self, id: u64, f: impl FnOnce(&mut Instance) -> T) -> Option<T> {
        let inst = self.instance(id)?;
        let mut guard = lock(&inst);
        Some(f(&mut guard))
    }

    /// Starts an effect's frame loop (`SetEffectActive`).
    pub fn start(&self, id: u64) {
        if self.is_running(id) {
            return;
        }
        self.with(id, |i| i.effect.state_changed(true, &self.shared.services));
        let runner = Runner::start(Arc::clone(&self.shared), id);
        lock(&self.shared.runners).insert(id, runner);
    }

    /// Stops an effect's frame loop (`SetEffectUnActive`).
    pub fn stop(&self, id: u64) {
        let runner = lock(&self.shared.runners).remove(&id);
        if let Some(r) = runner {
            r.stop();
            self.with(id, |i| i.effect.state_changed(false, &self.shared.services));
        }
    }

    /// Whether an effect runs.
    #[must_use]
    pub fn is_running(&self, id: u64) -> bool {
        lock(&self.shared.runners).contains_key(&id)
    }

    /// Whether any effect runs (`HasActiveEffects`).
    #[must_use]
    pub fn any_running(&self) -> bool {
        !lock(&self.shared.runners).is_empty()
    }

    /// Stops every effect.
    pub fn stop_all(&self) {
        for id in self.ids() {
            self.stop(id);
        }
    }

    /// Starts every effect.
    pub fn start_all(&self) {
        for id in self.ids() {
            self.start(id);
        }
    }

    /// Removes every effect (`ClearAll`).
    pub fn clear(&self) {
        self.stop_all();
        lock(&self.shared.instances).clear();
        self.shared.lock_assignments().effects.clear();
    }

    /// Rebuilds the zone list from OpenRGB's controllers and remaps every assignment
    /// (`UpdateControllers` + `RemapAssignedZones`).
    pub fn set_controllers(&self, controllers: &[Controller], hide_unsupported: bool) {
        let zones = zones::build(controllers, hide_unsupported);
        let changed = self.shared.lock_assignments().remap(zones);
        self.notify(&changed);
    }

    /// A snapshot of the zone list.
    #[must_use]
    pub fn zones(&self) -> Vec<LiveZone> {
        self.shared.lock_assignments().zones.clone()
    }

    /// An effect's assignment.
    #[must_use]
    pub fn assignment(&self, id: u64) -> Assignment {
        self.shared
            .lock_assignments()
            .get(id)
            .cloned()
            .unwrap_or_default()
    }

    /// Gives an effect exactly these zones, taking them from other effects, and switches
    /// their devices to Direct mode (`Assign`).
    pub fn assign(&self, id: u64, keys: &[ZoneKey]) {
        let changed = self.shared.lock_assignments().assign(id, keys);
        let mut devices: Vec<u64> = keys.iter().map(|k| k.controller).collect();
        devices.dedup();
        for d in devices {
            self.shared.sink.set_direct(d);
        }
        self.notify(&changed);
    }

    /// Sets a zone's reverse flag and brightness (device list).
    pub fn set_zone(&self, key: ZoneKey, reverse: Option<bool>, brightness: Option<u32>) {
        if let Some(z) = self.shared.lock_assignments().zone_mut(key) {
            if let Some(r) = reverse {
                z.reverse = r;
            }
            if let Some(b) = brightness {
                z.brightness = b.min(100);
            }
        }
    }

    /// `SetUnresolvedZones`.
    pub fn set_unresolved(&self, id: u64, descriptors: Vec<Value>) {
        self.shared
            .lock_assignments()
            .set_unresolved(id, descriptors);
    }

    /// Resolves saved zone descriptors against the live zones, each zone at most once
    /// (`LoadEffect`'s matching). Returns live keys and the descriptors not found.
    #[must_use]
    pub fn resolve(&self, descriptors: &[Value]) -> (Vec<ZoneKey>, Vec<Value>) {
        let mut a = self.shared.lock_assignments();
        let mut claimed = HashSet::new();
        let mut keys = Vec::new();
        let mut missing = Vec::new();
        for d in descriptors {
            match a.resolve(d, &mut claimed) {
                Some(k) => keys.push(k),
                None => missing.push(d.clone()),
            }
        }
        (keys, missing)
    }

    /// Shows the effect in a preview zone (or stops showing it).
    pub fn set_preview(&self, id: u64, preview: Option<Preview>) {
        self.shared.lock_assignments().set_preview(id, preview);
        self.notify(&[id]);
    }

    /// The profile JSON (`GetProfileJson`).
    #[must_use]
    pub fn profile_json(&self, select_all: bool, save_state: bool) -> Value {
        let effects: Vec<Value> = self
            .ids()
            .into_iter()
            .filter_map(|id| {
                let mut j = self.with(id, |i| i.to_json(true))?;
                let descriptors = self.shared.lock_assignments().descriptors(id);
                j["AutoStart"] = (save_state && self.is_running(id)).into();
                j["ControllerZones"] = descriptors.into();
                j["SelectAll"] = select_all.into();
                Some(j)
            })
            .collect();
        json!({ "version": PROFILE_VERSION, "Effects": effects })
    }

    /// `NotifySelectionChanged` for each effect: hands it its zone shapes.
    fn notify(&self, ids: &[u64]) {
        for id in ids {
            let shapes = self.shared.lock_assignments().shapes(*id);
            self.with(*id, |i| {
                let refs: Vec<&ZoneShape> = shapes.iter().map(AsRef::as_ref).collect();
                i.effect.zones_changed(&refs, &mut i.rng);
            });
        }
    }
}

#[cfg(test)]
mod tests;
