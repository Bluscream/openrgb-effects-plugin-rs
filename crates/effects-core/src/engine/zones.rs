//! OpenRGB's devices as the effects see them: one entry per zone, or per segment of a
//! segmented zone (`OpenRGBEffectsPlugin::UpdateControllers` + `ControllerZone`), and the saved
//! descriptor format with its matching rules.

use crate::zone::{ZoneShape, ZoneType};
use openrgb_plugin_core::{Controller, ControllerZone, MatrixMap, ZoneSegment};
use serde_json::{Value, json};
use std::sync::Arc;

/// Identifies a zone or segment within the current controller list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ZoneKey {
    /// Controller id (valid until the device list changes)
    pub controller: u64,
    /// Zone index
    pub zone: u32,
    /// Segment index, `-1` for a whole zone
    pub segment: i32,
}

/// One zone or segment of a controller.
#[derive(Debug, Clone)]
pub struct LiveZone {
    /// Identity in the current list
    pub key: ZoneKey,
    /// Geometry
    pub shape: Arc<ZoneShape>,
    /// Device-wide index of the first LED
    pub start: u32,
    /// The user reversed it (device list)
    pub reverse: bool,
    /// 0–100 (device list)
    pub brightness: u32,
    /// The controller has a "Direct" mode
    pub has_direct: bool,
    /// `"<device>: <zone>"` or `"<device>: <zone> - <segment>"`
    pub display_name: String,
    /// The controller's name, vendor ... (for descriptors)
    pub device: Arc<DeviceIdentity>,
}

/// The controller fields a saved zone descriptor holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeviceIdentity {
    /// Name
    pub name: String,
    /// Location
    pub location: String,
    /// Serial
    pub serial: String,
    /// Description
    pub description: String,
    /// Version
    pub version: String,
    /// Vendor
    pub vendor: String,
}

fn shape_of(
    zone_type: ZoneType,
    leds: u32,
    matrix: Option<&MatrixMap>,
    names: &[String],
    device_type: &str,
) -> ZoneShape {
    let mut shape = ZoneShape {
        zone_type,
        leds: leds as usize,
        led_names: names.to_vec().into(),
        device_type: device_type.to_owned(),
        ..ZoneShape::default()
    };
    if let Some(m) = matrix.filter(|_| zone_type.is_matrix()) {
        shape.width = m.width as usize;
        shape.height = m.height as usize;
        shape.map = m.map.clone().into();
    }
    shape
}

fn names(controller: &Controller, start: u32, leds: u32) -> Vec<String> {
    let start = start as usize;
    controller
        .led_names
        .get(start..start + leds as usize)
        .map(<[String]>::to_vec)
        .unwrap_or_default()
}

/// The zone list for `controllers`: hidden ones are skipped, and so are controllers without a
/// Direct mode when `hide_unsupported` is set. Segmented zones with segments become one entry
/// per segment.
#[must_use]
pub fn build(controllers: &[Controller], hide_unsupported: bool) -> Vec<LiveZone> {
    let mut out = Vec::new();
    for c in controllers {
        let has_direct = c.has_mode("Direct");
        if (hide_unsupported && !has_direct) || c.hidden {
            continue;
        }
        let device = Arc::new(DeviceIdentity {
            name: c.name.clone(),
            location: c.location.clone(),
            serial: c.serial.clone(),
            description: c.description.clone(),
            version: c.version.clone(),
            vendor: c.vendor.clone(),
        });
        for (zi, z) in c.zones.iter().enumerate() {
            let zone = u32::try_from(zi).unwrap_or(u32::MAX);
            let entry = |segment: i32, s: Option<&ZoneSegment>| {
                let (zone_type, start, leds, matrix, display) = match s {
                    Some(s) => (
                        s.zone_type,
                        z.start + s.start,
                        s.leds,
                        s.matrix.as_ref(),
                        format!("{}: {} - {}", c.name, z.name, s.name),
                    ),
                    None => (
                        z.zone_type,
                        z.start,
                        z.leds,
                        z.matrix.as_ref(),
                        format!("{}: {}", c.name, z.name),
                    ),
                };
                LiveZone {
                    key: ZoneKey {
                        controller: c.id,
                        zone,
                        segment,
                    },
                    shape: Arc::new(shape_of(
                        zone_type,
                        leds,
                        matrix,
                        &names(c, start, leds),
                        &c.device_type,
                    )),
                    start,
                    reverse: false,
                    brightness: 100,
                    has_direct,
                    display_name: display,
                    device: Arc::clone(&device),
                }
            };
            if !z.segments.is_empty() && z.zone_type == ZoneType::Segmented {
                for (si, s) in z.segments.iter().enumerate() {
                    out.push(entry(i32::try_from(si).unwrap_or(i32::MAX), Some(s)));
                }
            } else {
                out.push(entry(-1, None));
            }
        }
    }
    out
}

impl LiveZone {
    /// `ControllerZone::to_json`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let d = &self.device;
        json!({
            "zone_idx": self.key.zone,
            "reverse": self.reverse,
            "self_brightness": self.brightness,
            "name": d.name,
            "location": d.location,
            "serial": d.serial,
            "description": d.description,
            "version": d.version,
            "vendor": d.vendor,
            "is_segment": self.key.segment >= 0,
            "segment_idx": self.key.segment,
        })
    }

    /// `ControllerZone::matches_json`: identity fields equal, zone and segment equal; the
    /// location compares only the "HID: " prefix for HID devices (paths change on reconnect)
    /// and only the address for I2C devices (bus numbers change between boots).
    #[must_use]
    pub fn matches_json(&self, saved: &Value) -> bool {
        let Some(saved_location) = saved.get("location").and_then(Value::as_str) else {
            return false;
        };
        let location = &self.device.location;
        let location_matches = if saved_location.starts_with("HID: ") {
            location.starts_with("HID: ")
        } else if saved_location.starts_with("I2C: ") {
            saved_location
                .rfind(", ")
                .is_some_and(|at| location.contains(&saved_location[at + 2..]))
        } else {
            location == saved_location
        };
        let text = |k: &str| saved.get(k).and_then(Value::as_str);
        let is_segment = saved
            .get("is_segment")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let segment = saved
            .get("segment_idx")
            .and_then(Value::as_i64)
            .unwrap_or(-1);
        let d = &self.device;
        location_matches
            && text("name") == Some(d.name.as_str())
            && text("serial") == Some(d.serial.as_str())
            && text("description") == Some(d.description.as_str())
            && text("version") == Some(d.version.as_str())
            && text("vendor") == Some(d.vendor.as_str())
            && saved.get("zone_idx").and_then(Value::as_u64) == Some(u64::from(self.key.zone))
            && is_segment == (self.key.segment >= 0)
            && segment == i64::from(self.key.segment)
    }

    /// Takes reverse and brightness from a descriptor (`ResolveZone`).
    pub fn apply_saved(&mut self, saved: &Value) {
        self.reverse = saved
            .get("reverse")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        self.brightness = saved
            .get("self_brightness")
            .and_then(Value::as_u64)
            .and_then(|b| u32::try_from(b).ok())
            .unwrap_or(100);
    }
}

/// Helper for tests and fixtures: a controller zone description.
#[must_use]
pub fn controller_zone(name: &str, zone_type: ZoneType, start: u32, leds: u32) -> ControllerZone {
    ControllerZone {
        name: name.to_owned(),
        zone_type,
        start,
        leds,
        ..ControllerZone::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn controller(id: u64, location: &str) -> Controller {
        let mut seg = controller_zone("Strip", ZoneType::Segmented, 4, 6);
        seg.segments = vec![
            ZoneSegment {
                name: "A".into(),
                zone_type: ZoneType::Linear,
                start: 0,
                leds: 2,
                ..ZoneSegment::default()
            },
            ZoneSegment {
                name: "B".into(),
                zone_type: ZoneType::Linear,
                start: 2,
                leds: 4,
                ..ZoneSegment::default()
            },
        ];
        Controller {
            id,
            name: "Board".into(),
            location: location.into(),
            serial: "S".into(),
            leds: 10,
            modes: vec!["Direct".into()],
            zones: vec![controller_zone("Logo", ZoneType::Single, 0, 4), seg],
            ..Controller::default()
        }
    }

    #[test]
    fn segmented_zones_split_and_hidden_skipped() {
        let mut hidden = controller(2, "HID: x");
        hidden.hidden = true;
        let mut no_direct = controller(3, "HID: y");
        no_direct.modes.clear();
        let zones = build(&[controller(1, "HID: a"), hidden, no_direct.clone()], true);
        assert_eq!(zones.len(), 3);
        assert_eq!(zones[1].display_name, "Board: Strip - A");
        assert_eq!(zones[2].start, 6);
        assert_eq!(zones[2].shape.leds, 4);
        assert_eq!(
            build(&[no_direct], false).len(),
            3,
            "kept with a warning when not hiding"
        );
    }

    #[test]
    fn descriptors_round_trip_and_match_by_bus_rules() {
        let zones = build(&[controller(1, "HID: \\\\?\\path1")], true);
        let saved = zones[2].to_json();
        assert_eq!(saved["segment_idx"], 1);
        assert_eq!(saved["is_segment"], true);
        let moved = build(&[controller(9, "HID: \\\\?\\path2")], true);
        assert!(moved[2].matches_json(&saved), "HID path may change");
        assert!(!moved[1].matches_json(&saved), "other segment");
        let i2c = build(&[controller(1, "I2C: /dev/i2c-3, address 0x58")], true);
        let saved = i2c[0].to_json();
        let rebooted = build(&[controller(1, "I2C: /dev/i2c-5, address 0x58")], true);
        assert!(rebooted[0].matches_json(&saved));
        let other = build(&[controller(1, "I2C: /dev/i2c-5, address 0x59")], true);
        assert!(!other[0].matches_json(&saved));
        let net = build(&[controller(1, "IP: 10.0.0.1")], true);
        let saved = net[0].to_json();
        assert!(!build(&[controller(1, "IP: 10.0.0.2")], true)[0].matches_json(&saved));
    }
}
