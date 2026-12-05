//! Exact comparison with the C++ effects: `tools/oracle` ran the C++ plugin's effects on the
//! cases in `fixtures/oracle_cases.json` and stored the LED colours in
//! `fixtures/oracle_out.json`; this test runs the Rust ports on the same inputs.
// Test code over trusted fixtures: values are small and non-negative.
#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use openrgb_effects_core::BaseField;
use openrgb_effects_core::color::Color;
use openrgb_effects_core::services::AudioService;
use openrgb_effects_core::testing::Harness;
use openrgb_effects_core::zone::{ZoneShape, ZoneType};
use serde_json::Value;
use std::sync::Arc;

/// The capture the audio effects read: the window `tools/oracle` generated for the frame.
struct FakeAudio(std::sync::Mutex<[f32; 512]>);

impl Default for FakeAudio {
    fn default() -> Self {
        Self(std::sync::Mutex::new([0.0; 512]))
    }
}

impl AudioService for FakeAudio {
    fn devices(&self) -> Vec<String> {
        Vec::new()
    }
    fn register(&self, _device: i32, _client: u64) {}
    fn unregister(&self, _device: i32, _client: u64) {}
    fn capture(&self, _device: i32, out: &mut [f32; 512]) {
        *out = *self.0.lock().unwrap();
    }
}

/// `makeAudio` of `tools/oracle/oracle.cpp`.
#[allow(clippy::cast_precision_loss)] // as the C++ generator
fn make_audio(spec: &Value, frame: usize, state: &mut u32) -> [f32; 512] {
    let kind = spec["input"].as_str().unwrap_or("noise");
    let scale = spec["scale"].as_f64().unwrap_or(0.1) as f32;
    let period = spec["period"].as_u64().unwrap_or(8) as usize;
    let mut w = [0.0f32; 512];
    for k in 0..256 {
        let v = match kind {
            "noise" => {
                *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((*state >> 8) & 0xFFFF) as f32 / 65536.0 - 0.5
            }
            "square" if ((k + frame) / period) % 2 == 1 => 1.0,
            "square" => -1.0,
            "impulse" if k == (frame * 7) % 256 => 1.0,
            _ => 0.0,
        } * scale;
        w[2 * k] = v;
        w[2 * k + 1] = v;
    }
    w
}

fn fixture(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn shape(spec: &Value) -> (ZoneShape, bool) {
    let leds = |d: u64| spec.get("leds").and_then(Value::as_u64).unwrap_or(d) as usize;
    let reverse = spec
        .get("reverse")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let shape = match spec["type"].as_str().unwrap() {
        "matrix" => {
            let w = spec["width"].as_u64().unwrap() as usize;
            let h = spec["height"].as_u64().unwrap() as usize;
            let mut s = ZoneShape::matrix(w, h);
            if let Some(map) = spec.get("map").and_then(Value::as_array) {
                s = s.with_map_values(map.iter().map(|v| v.as_u64().unwrap() as u32).collect());
            }
            s.leds = leds((w * h) as u64);
            s
        }
        "single" => ZoneShape::single(leds(1)),
        _ => ZoneShape {
            zone_type: ZoneType::Linear,
            ..ZoneShape::linear(leds(1))
        },
    };
    (shape, reverse)
}

fn apply_case(h: &mut Harness, case: &Value) {
    let num = |k: &str| case.get(k).and_then(Value::as_i64);
    if let Some(v) = num("fps") {
        h.set(BaseField::Fps, |b| b.fps = v as u32);
    }
    if let Some(colors) = case.get("colors").and_then(Value::as_array) {
        let colors: Vec<Color> = colors
            .iter()
            .map(|c| Color::from_openrgb(c.as_u64().unwrap() as u32))
            .collect();
        h.set(BaseField::UserColors, |b| b.user_colors = colors);
    }
    if let Some(v) = num("speed") {
        h.set(BaseField::Speed, |b| b.speed = v as u32);
    }
    if let Some(v) = num("slider2") {
        h.set(BaseField::Slider2, |b| b.slider2 = v as u32);
    }
    let random = case.get("random").and_then(Value::as_bool).unwrap_or(false);
    h.set(BaseField::Random, |b| b.random = random);
    let only_first = case
        .get("only_first")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    h.set(BaseField::OnlyFirst, |b| b.only_first = only_first);
    let brightness = num("brightness").unwrap_or(100) as u32;
    h.set(BaseField::Brightness, |b| b.brightness = brightness);
    let temperature = num("temperature").unwrap_or(0) as i32;
    h.set(BaseField::Temperature, |b| b.temperature = temperature);
    let tint = num("tint").unwrap_or(0) as i32;
    h.set(BaseField::Tint, |b| b.tint = tint);
    if let Some(custom) = case.get("custom") {
        h.effect.load(custom);
    }
}

#[test]
fn rust_effects_match_the_cpp_effects() {
    let cases = fixture("oracle_cases.json");
    let out = fixture("oracle_out.json");
    let default_zones = cases["zones_default"].clone();
    let mut failures = Vec::new();
    let mut compared = 0_usize;
    for (case, result) in cases["cases"]
        .as_array()
        .unwrap()
        .iter()
        .zip(out["results"].as_array().unwrap())
    {
        let name = case["name"].as_str().unwrap();
        assert_eq!(
            result["name"], case["name"],
            "fixture out of date: rerun tools/oracle"
        );
        let zones = case.get("zones").unwrap_or(&default_zones);
        let (shapes, reverse): (Vec<_>, Vec<_>) =
            zones.as_array().unwrap().iter().map(shape).unzip();
        let audio = Arc::new(FakeAudio::default());
        let mut h = Harness::new(case["class"].as_str().unwrap(), shapes);
        h.services.audio = Some(audio.clone());
        h.reverse = reverse;
        apply_case(&mut h, case);
        h.zones_changed();
        let audio_spec = case.get("audio");
        let mut audio_state = audio_spec
            .and_then(|a| a["seed"].as_u64())
            .map_or(1, |s| s as u32);
        let compare_from = case
            .get("compare_from")
            .and_then(Value::as_u64)
            .unwrap_or(1);
        let frames = case["frames"].as_u64().unwrap();
        for frame in 1..=frames {
            if let Some(spec) = audio_spec {
                *audio.0.lock().unwrap() = make_audio(spec, frame as usize, &mut audio_state);
            }
            h.frame();
            let Some(expected) = result["frames"].get(frame.to_string()) else {
                continue;
            };
            if frame < compare_from {
                continue;
            }
            for (zone, leds) in expected.as_array().unwrap().iter().enumerate() {
                for (led, c) in leds.as_array().unwrap().iter().enumerate() {
                    compared += 1;
                    let want = Color::from_openrgb(c.as_u64().unwrap() as u32);
                    let got = h.led(zone, led);
                    if want != got {
                        failures.push(format!(
                            "{name} frame {frame} zone {zone} led {led}: C++ {want:?}, Rust {got:?}"
                        ));
                    }
                }
            }
        }
    }
    // Every case contributes at least one captured frame of 26 LEDs.
    let cases_count = cases["cases"].as_array().unwrap().len();
    assert!(
        compared >= cases_count * 26,
        "only {compared} LEDs compared: is oracle_out.json empty?"
    );
    let shown: Vec<_> = failures.iter().take(40).cloned().collect();
    assert!(
        failures.is_empty(),
        "{} mismatches, first:\n{}",
        failures.len(),
        shown.join("\n")
    );
}
