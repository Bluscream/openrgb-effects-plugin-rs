use super::model::blend;
use crate::color::{Color, apply_adjustments};
use crate::effect::{Ids, UiCtx};
use crate::engine::Instance;
use crate::info::BaseField;
use crate::testing::Harness;
use crate::zone::ZoneShape;
use openrgb_plugin_core::ui::{Event, FileDialog, Update, Window};
use serde_json::{Value, json};
use std::path::PathBuf;

fn shapes() -> Vec<ZoneShape> {
    vec![ZoneShape::linear(10), ZoneShape::matrix(4, 3)]
}

/// A layer's settings as the C++ `RGBEffect::ToJson` writes them, with its defaults.
fn effect_settings(class: &str) -> Value {
    Instance::new(class, 1, 1).unwrap().to_json(true)
}

fn layer(class: &str, composer: i64) -> Value {
    json!({ "effect_settings": effect_settings(class), "composer_fn": composer })
}

/// The colours `class` draws alone over `frames` frames.
fn alone(class: &str, frames: usize) -> Vec<Vec<Color>> {
    let mut h = Harness::new(class, shapes());
    h.frames(frames);
    h.buffers
}

fn layers(settings: &Value) -> Harness {
    let mut h = Harness::new("Layers", shapes());
    h.effect.load(settings);
    h
}

#[test]
fn layers_blend_over_the_ones_below_with_each_mode() {
    let below = alone("RainbowWave", 5);
    let above = alone("SpectrumCycling", 5);
    for mode in -1..=10 {
        let mut h = layers(&json!({"groups": [{
            "layers": [layer("RainbowWave", 3), layer("SpectrumCycling", mode)],
            "composer_fn": 0
        }]}));
        h.frames(5);
        for (z, zone) in h.buffers.iter().enumerate() {
            for (i, c) in zone.iter().enumerate() {
                // An index outside the list selects nothing (-1) and blends to black.
                let index = if (0..10).contains(&mode) { mode } else { -1 };
                let expected = blend(index, below[z][i], above[z][i]);
                assert_eq!(*c, expected, "mode {mode} zone {z} led {i}");
            }
        }
    }
}

#[test]
fn groups_apply_the_layers_adjustments_then_blend() {
    let a = alone("RainbowWave", 3);
    let b = alone("SpectrumCycling", 3);
    let mut h = layers(&json!({"groups": [
        {"layers": [layer("RainbowWave", 0)], "composer_fn": 7},
        {"layers": [layer("SpectrumCycling", 0)], "composer_fn": 1}
    ]}));
    h.set(BaseField::Brightness, |b| b.brightness = 50);
    h.set(BaseField::Tint, |b| b.tint = 20);
    h.frames(3);
    let adj = |c: Color| apply_adjustments(c, 0.5, 0, 20);
    for z in 0..2 {
        for i in 0..h.buffers[z].len() {
            // The second group's mode (Screen) blends over the first; the first's is unused.
            let expected = blend(1, adj(a[z][i]), adj(b[z][i]));
            assert_eq!(h.led(z, i), expected, "zone {z} led {i}");
        }
    }
}

#[test]
fn an_empty_group_blacks_out_and_no_group_leaves_the_leds() {
    let mut h = layers(&json!({"groups": [{"layers": [], "composer_fn": 0}]}));
    h.buffers[0][0] = Color::new(9, 9, 9);
    h.frame();
    assert_eq!(h.led(0, 0), Color::BLACK);
    let mut h = layers(&json!({"groups": []}));
    h.buffers[0][0] = Color::new(9, 9, 9);
    h.frame();
    assert_eq!(h.led(0, 0), Color::new(9, 9, 9));
}

#[test]
fn settings_round_trip_in_the_cpp_layout() {
    let mut wavy = effect_settings("Wavy");
    wavy["Speed"] = json!(77);
    wavy["Brightness"] = json!(40);
    wavy["UserColors"] = json!([255, 65280]);
    wavy["CustomSettings"] = json!({"WaveFrequency": 3, "WaveSpeed": 20, "OscillationSpeed": 9});
    let cpp = json!({"groups": [
        {"layers": [{"effect_settings": wavy, "composer_fn": 4}, layer("Comet", 99)], "composer_fn": 2},
        {"layers": [{"composer_fn": 1}, {"effect_settings": {"EffectClassName": "NoSuchEffect"}}],
         "composer_fn": 12}
    ]});
    let h = layers(&cpp);
    let saved = h.effect.save();
    let groups = saved["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0]["composer_fn"], 2);
    assert_eq!(groups[1]["composer_fn"], -1, "out-of-range combo index");
    assert_eq!(
        groups[1]["layers"],
        json!([]),
        "layers without a known effect are dropped"
    );
    let layers = groups[0]["layers"].as_array().unwrap();
    assert_eq!(layers[0]["composer_fn"], 4);
    assert_eq!(layers[1]["composer_fn"], -1);
    let e = &layers[0]["effect_settings"];
    assert_eq!(e["EffectClassName"], "Wavy");
    assert_eq!(
        (e["Speed"].clone(), e["Brightness"].clone()),
        (json!(77), json!(40))
    );
    assert_eq!(e["UserColors"], json!([255, 65280]));
    assert_eq!(e["CustomSettings"]["WaveSpeed"], json!(20.0));
    assert_eq!(e["CustomName"], "");
    // What is saved loads back to the same.
    let again = layers_saved(&saved);
    assert_eq!(again, saved);
}

fn layers_saved(settings: &Value) -> Value {
    layers(settings).effect.save()
}

/// Records what the effect asks of the UI.
#[derive(Default)]
struct Recorder {
    ids: Option<Ids>,
    updates: Vec<Update>,
    windows: Vec<Window>,
    closed: Vec<String>,
    rebuilt: bool,
}

impl UiCtx for Recorder {
    fn ids(&self) -> &Ids {
        self.ids.as_ref().unwrap()
    }
    fn update(&mut self, update: Update) {
        self.updates.push(update);
    }
    fn rebuild(&mut self) {
        self.rebuilt = true;
    }
    fn open_window(&mut self, window: Window) {
        self.windows.push(window);
    }
    fn close_window(&mut self, id: &str) {
        self.closed.push(id.into());
    }
    fn pick_file(&mut self, _dialog: &FileDialog) -> Option<PathBuf> {
        None
    }
    fn open_url(&mut self, _url: &str) {}
    fn settings_dir(&self) -> Option<PathBuf> {
        None
    }
}

fn event(id: &str, kind: &str, key: Option<&str>, value: &Value) -> Event {
    serde_json::from_value(json!({"id": id, "event": kind, "key": key, "value": value})).unwrap()
}

#[test]
fn ui_events_reach_groups_layers_and_the_layer_effects() {
    let mut h = Harness::new("Layers", shapes());
    let mut ui = Recorder {
        ids: Some(Ids::new("e1.c.")),
        ..Recorder::default()
    };
    h.effect
        .on_ui(&event("new_group", "clicked", None, &Value::Null), &mut ui);
    assert!(ui.rebuilt);
    // Group 1 gets id 1; the first layer id 2.
    h.effect.on_ui(
        &event("g1.add", "clicked", Some("add:Wavy"), &Value::Null),
        &mut ui,
    );
    h.effect
        .on_ui(&event("l2.edit", "clicked", None, &Value::Null), &mut ui);
    assert_eq!(ui.windows[0].id, "e1.c.l2.win");
    h.effect
        .on_ui(&event("l2.speed", "changed", None, &json!(150)), &mut ui);
    h.effect.on_ui(
        &event("l2.c.WaveSpeed", "changed", None, &json!(123)),
        &mut ui,
    );
    h.effect
        .on_ui(&event("l2.composer", "changed", None, &json!(6)), &mut ui);
    h.effect
        .on_ui(&event("g1.composer", "changed", None, &json!(5)), &mut ui);
    let saved = h.effect.save();
    let l = &saved["groups"][0]["layers"][0];
    assert_eq!(l["composer_fn"], 6);
    assert_eq!(l["effect_settings"]["Speed"], 150);
    assert_eq!(
        l["effect_settings"]["CustomSettings"]["WaveSpeed"],
        json!(123.0)
    );
    assert_eq!(saved["groups"][0]["composer_fn"], 5);
    h.effect
        .on_ui(&event("l2.remove", "clicked", None, &Value::Null), &mut ui);
    assert_eq!(ui.closed, vec!["e1.c.l2.win".to_owned()]);
    assert_eq!(h.effect.save()["groups"][0]["layers"], json!([]));
    h.effect
        .on_ui(&event("g1.remove", "clicked", None, &Value::Null), &mut ui);
    assert_eq!(h.effect.save(), json!({"groups": []}));
}

#[test]
fn scoped_ui_prefixes_the_layer_effects_updates() {
    let mut ui = Recorder {
        ids: Some(Ids::new("e1.c.")),
        ..Recorder::default()
    };
    let mut scoped = super::window::ScopedUi::new(&mut ui, 7);
    assert_eq!(scoped.ids().id("x"), "e1.c.l7.c.x");
    scoped.update(Update::value("x", 1));
    assert_eq!(ui.updates[0].id, "l7.c.x");
}
