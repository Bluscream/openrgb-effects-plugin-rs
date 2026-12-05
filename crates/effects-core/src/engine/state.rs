//! Which zones each effect drives (`EffectManager`'s assignment bookkeeping): exclusive
//! assignment, remapping after a device-list change, unresolved descriptors and the preview.

use super::zones::{LiveZone, ZoneKey};
use crate::zone::ZoneShape;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Arc;

/// An effect's zones.
#[derive(Debug, Clone, Default)]
pub struct Assignment {
    /// Live zones, in selection order
    pub zones: Vec<ZoneKey>,
    /// Saved descriptors of zones that are not present (yet)
    pub unresolved: Vec<Value>,
    /// The live preview's zone, drawn after the others
    pub preview: Option<Preview>,
}

/// The live preview's virtual zone.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    /// Geometry
    pub shape: Arc<ZoneShape>,
    /// "Reverse" checkbox
    pub reverse: bool,
}

/// The zone list and every effect's assignment, in tab order.
#[derive(Debug, Default)]
pub struct Assignments {
    /// OpenRGB's zones
    pub zones: Vec<LiveZone>,
    /// `(effect id, assignment)`
    pub effects: Vec<(u64, Assignment)>,
}

impl Assignments {
    /// The live zone with this key.
    #[must_use]
    pub fn zone(&self, key: ZoneKey) -> Option<&LiveZone> {
        self.zones.iter().find(|z| z.key == key)
    }

    /// Mutable access to a live zone.
    pub fn zone_mut(&mut self, key: ZoneKey) -> Option<&mut LiveZone> {
        self.zones.iter_mut().find(|z| z.key == key)
    }

    /// An effect's assignment.
    #[must_use]
    pub fn get(&self, id: u64) -> Option<&Assignment> {
        self.effects.iter().find(|(i, _)| *i == id).map(|(_, a)| a)
    }

    fn get_mut(&mut self, id: u64) -> &mut Assignment {
        if let Some(pos) = self.effects.iter().position(|(i, _)| *i == id) {
            return &mut self.effects[pos].1;
        }
        self.effects.push((id, Assignment::default()));
        let last = self.effects.len() - 1;
        &mut self.effects[last].1
    }

    /// Forgets an effect (`RemoveMapping`).
    pub fn remove(&mut self, id: u64) {
        self.effects.retain(|(i, _)| *i != id);
    }

    /// `Assign`: the effect gets exactly `keys`, every other effect loses them. Returns the
    /// effects whose zone list changed.
    pub fn assign(&mut self, id: u64, keys: &[ZoneKey]) -> Vec<u64> {
        let mut changed = vec![id];
        for (other, a) in &mut self.effects {
            if *other != id {
                let before = a.zones.len();
                a.zones.retain(|k| !keys.contains(k));
                if a.zones.len() != before {
                    changed.push(*other);
                }
            }
        }
        self.get_mut(id).zones = keys.to_vec();
        changed
    }

    /// `SetUnresolvedZones`.
    pub fn set_unresolved(&mut self, id: u64, descriptors: Vec<Value>) {
        self.get_mut(id).unresolved = descriptors;
    }

    /// Sets or clears the preview zone.
    pub fn set_preview(&mut self, id: u64, preview: Option<Preview>) {
        self.get_mut(id).preview = preview;
    }

    /// `ResolveZone`: the first unclaimed live zone matching `descriptor`, taking its saved
    /// reverse and brightness.
    pub fn resolve(
        &mut self,
        descriptor: &Value,
        claimed: &mut HashSet<ZoneKey>,
    ) -> Option<ZoneKey> {
        let zone = self
            .zones
            .iter_mut()
            .find(|z| !claimed.contains(&z.key) && z.matches_json(descriptor))?;
        zone.apply_saved(descriptor);
        claimed.insert(zone.key);
        Some(zone.key)
    }

    /// `RemapAssignedZones`: replaces the zone list and rebinds every assignment, keeping
    /// unresolved descriptors for zones that are gone and binding earlier unresolved ones that
    /// are back. Every effect is reported as changed.
    pub fn remap(&mut self, new_zones: Vec<LiveZone>) -> Vec<u64> {
        let old_zones = std::mem::replace(&mut self.zones, new_zones);
        let mut claimed = HashSet::new();
        let ids: Vec<u64> = self.effects.iter().map(|(i, _)| *i).collect();
        for id in &ids {
            let assignment = std::mem::take(self.get_mut(*id));
            let mut zones = Vec::new();
            let mut unresolved = Vec::new();
            for key in &assignment.zones {
                let Some(old) = old_zones.iter().find(|z| z.key == *key) else {
                    continue;
                };
                let descriptor = old.to_json();
                // Same controller, same zone: keep it and its settings.
                let same = self.zones.iter().position(|z| z.key == *key);
                if let Some(pos) = same {
                    if claimed.insert(*key) {
                        self.zones[pos].apply_saved(&descriptor);
                        zones.push(*key);
                    }
                    continue;
                }
                match self.resolve(&descriptor, &mut claimed) {
                    Some(k) => zones.push(k),
                    None => unresolved.push(descriptor),
                }
            }
            for descriptor in assignment.unresolved {
                match self.resolve(&descriptor, &mut claimed) {
                    Some(k) => zones.push(k),
                    None => unresolved.push(descriptor),
                }
            }
            let a = self.get_mut(*id);
            a.zones = zones;
            a.unresolved = unresolved;
            a.preview = assignment.preview;
        }
        ids
    }

    /// The shapes an effect steps over, in order (assigned zones, then the preview).
    #[must_use]
    pub fn shapes(&self, id: u64) -> Vec<Arc<ZoneShape>> {
        let Some(a) = self.get(id) else {
            return Vec::new();
        };
        let mut shapes: Vec<_> = a
            .zones
            .iter()
            .filter_map(|k| self.zone(*k).map(|z| Arc::clone(&z.shape)))
            .collect();
        if let Some(p) = &a.preview {
            shapes.push(Arc::clone(&p.shape));
        }
        shapes
    }

    /// The saved form of an effect's zones: live ones, then unresolved descriptors.
    #[must_use]
    pub fn descriptors(&self, id: u64) -> Vec<Value> {
        let Some(a) = self.get(id) else {
            return Vec::new();
        };
        a.zones
            .iter()
            .filter_map(|k| self.zone(*k).map(LiveZone::to_json))
            .chain(a.unresolved.iter().cloned())
            .collect()
    }

    /// Zones of controllers with a Direct mode (what "Select all" selects).
    #[must_use]
    pub fn direct_zones(&self) -> Vec<ZoneKey> {
        self.zones
            .iter()
            .filter(|z| z.has_direct)
            .map(|z| z.key)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::zones::{build, controller_zone};
    use super::*;
    use crate::zone::ZoneType;
    use openrgb_plugin_core::Controller;

    fn controller(id: u64, name: &str) -> Controller {
        Controller {
            id,
            name: name.into(),
            location: format!("HID: {id}"),
            leds: 6,
            modes: vec!["Direct".into()],
            zones: vec![
                controller_zone("A", ZoneType::Linear, 0, 3),
                controller_zone("B", ZoneType::Linear, 3, 3),
            ],
            ..Controller::default()
        }
    }

    #[test]
    fn assignment_is_exclusive() {
        let mut a = Assignments {
            zones: build(&[controller(1, "x")], true),
            ..Assignments::default()
        };
        let keys: Vec<_> = a.zones.iter().map(|z| z.key).collect();
        a.assign(10, &keys);
        let changed = a.assign(20, &keys[1..]);
        assert_eq!(changed, vec![20, 10]);
        assert_eq!(a.get(10).unwrap().zones, keys[..1]);
        assert_eq!(a.get(20).unwrap().zones, keys[1..]);
    }

    #[test]
    fn remap_rebinds_keeps_settings_and_waits_for_missing_devices() {
        let mut a = Assignments {
            zones: build(&[controller(1, "x"), controller(2, "y")], true),
            ..Assignments::default()
        };
        let keys: Vec<_> = a.zones.iter().map(|z| z.key).collect();
        a.zone_mut(keys[0]).unwrap().reverse = true;
        a.zone_mut(keys[0]).unwrap().brightness = 40;
        a.assign(10, &[keys[0], keys[2]]);
        // Rescan: x gets a new id, y is unplugged.
        a.remap(build(&[controller(7, "x")], true));
        let now = a.get(10).unwrap();
        assert_eq!(now.zones.len(), 1);
        assert_eq!(now.zones[0].controller, 7);
        assert_eq!(now.unresolved.len(), 1, "y waits");
        assert!(a.zones[0].reverse && a.zones[0].brightness == 40);
        // y comes back.
        a.remap(build(&[controller(7, "x"), controller(8, "y")], true));
        assert_eq!(a.get(10).unwrap().zones.len(), 2);
        assert_eq!(a.get(10).unwrap().unresolved.len(), 0);
        assert_eq!(a.descriptors(10).len(), 2);
    }
}
