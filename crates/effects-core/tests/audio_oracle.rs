//! Compares the Rust `AudioSignalProcessor` with the C++ one bit for bit on the inputs of
//! `fixtures/audio_cases.json` (outputs from `tools/oracle-audio`).
// Test code over trusted fixtures.
#![allow(clippy::unwrap_used)]

use openrgb_effects_core::audio::AudioSignalProcessor;
use openrgb_effects_core::settings::AudioSettings;
use serde_json::Value;

fn lcg_next(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *state
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // as the C++ generator
fn make_window(case: &Value, frame: usize, state: &mut u32) -> [f32; 512] {
    let kind = case["input"].as_str().unwrap_or("noise");
    let scale = case["scale"].as_f64().unwrap_or(0.1) as f32;
    let period = usize::try_from(case["period"].as_u64().unwrap_or(8)).unwrap();
    let mut w = [0.0f32; 512];
    for k in 0..256 {
        let v = match kind {
            "noise" => ((lcg_next(state) >> 8) & 0xFFFF) as f32 / 65536.0 - 0.5,
            "square" => {
                if ((k + frame) / period) % 2 == 1 {
                    1.0
                } else {
                    -1.0
                }
            }
            "impulse" => {
                if k == (frame * 7) % 256 {
                    1.0
                } else {
                    0.0
                }
            }
            other => panic!("unknown input {other}"),
        } * scale;
        w[2 * k] = v;
        w[2 * k + 1] = v;
    }
    w
}

#[allow(clippy::cast_possible_truncation)] // JSON numbers of the fixture
fn settings(case: &Value) -> AudioSettings {
    let mut s = AudioSettings::default();
    let js = &case["settings"];
    let u = |k: &str, d: u32| js[k].as_u64().map_or(d, |v| u32::try_from(v).unwrap());
    let f = |k: &str, d: f32| js[k].as_f64().map_or(d, |v| v as f32);
    s.amplitude = u("amplitude", s.amplitude);
    s.avg_mode = u("avg_mode", s.avg_mode);
    s.avg_size = u("avg_size", s.avg_size);
    s.window_mode = u("window_mode", s.window_mode);
    s.decay = u("decay", s.decay);
    s.filter_constant = f("filter_constant", s.filter_constant);
    s.nrml_ofst = f("nrml_ofst", s.nrml_ofst);
    s.nrml_scl = f("nrml_scl", s.nrml_scl);
    if let Some(eq) = js["equalizer"].as_array() {
        for (i, g) in eq.iter().enumerate() {
            s.equalizer[i] = g.as_f64().unwrap() as f32;
        }
    }
    s
}

fn check(name: &str, frame: usize, what: &str, ours: &[f32; 256], theirs: &Value) {
    let theirs: Vec<u32> = theirs
        .as_array()
        .unwrap()
        .iter()
        .map(|v| u32::try_from(v.as_u64().unwrap()).unwrap())
        .collect();
    for (i, (a, b)) in ours.iter().zip(&theirs).enumerate() {
        assert_eq!(
            a.to_bits(),
            *b,
            "{name} frame {frame} {what}[{i}]: rust {a} vs c++ {}",
            f32::from_bits(*b)
        );
    }
}

#[test]
fn processor_matches_cpp_bit_for_bit() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("fixtures/audio_cases.json")).unwrap();
    let outputs: Vec<Value> =
        serde_json::from_str(include_str!("fixtures/audio_out.json")).unwrap();
    assert_eq!(cases.len(), outputs.len());
    for (case, out) in cases.iter().zip(&outputs) {
        let name = case["name"].as_str().unwrap();
        let s = settings(case);
        let fps = u32::try_from(case["fps"].as_u64().unwrap_or(60)).unwrap();
        let mut state = u32::try_from(case["seed"].as_u64().unwrap_or(1)).unwrap();
        let mut p = AudioSignalProcessor::new();
        p.set_normalization(&s);
        for (f, expected) in out["frames"].as_array().unwrap().iter().enumerate() {
            let w = make_window(case, f, &mut state);
            p.process(fps, &s, &w);
            check(name, f, "fft", &p.data().fft, &expected["fft"]);
            check(name, f, "fltr", &p.data().fft_fltr, &expected["fltr"]);
        }
    }
}
