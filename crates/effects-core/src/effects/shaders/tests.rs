use super::*;
use crate::shader::{PassKind, ShaderService};
use crate::testing::Harness;
use crate::zone::ZoneShape;
use std::sync::{Arc, Mutex};

/// Records the times it was asked to render; draws a left-red / right-blue image.
#[derive(Default)]
struct Fake {
    times: Arc<Mutex<Vec<f32>>>,
    programs: Arc<Mutex<Vec<ShaderProgram>>>,
}

struct FakeRenderer(Arc<Mutex<Vec<f32>>>);

impl ShaderRenderer for FakeRenderer {
    fn log(&self) -> String {
        String::new()
    }

    fn render(&mut self, frame: &ShaderFrame<'_>) -> Option<Rgba> {
        self.0.lock().unwrap().push(frame.time);
        let mut data = Vec::new();
        for _y in 0..2 {
            data.extend_from_slice(&[
                255, 0, 0, 255, 255, 0, 0, 255, 0, 0, 255, 255, 0, 0, 255, 255,
            ]);
        }
        Some(Rgba {
            width: 4,
            height: 2,
            data,
        })
    }
}

impl ShaderService for Fake {
    fn create(&self, program: &ShaderProgram) -> Result<Box<dyn ShaderRenderer>, String> {
        self.programs.lock().unwrap().push(program.clone());
        Ok(Box::new(FakeRenderer(Arc::clone(&self.times))))
    }
}

type Shared<T> = Arc<Mutex<Vec<T>>>;

fn harness(shapes: Vec<ZoneShape>) -> (Harness, Shared<f32>, Shared<ShaderProgram>) {
    let fake = Fake::default();
    let (times, programs) = (Arc::clone(&fake.times), Arc::clone(&fake.programs));
    let mut h = Harness::new("Shaders", shapes);
    h.services.shaders = Some(Arc::new(fake));
    let services = h.services.clone();
    h.effect.state_changed(true, &services);
    (h, times, programs)
}

#[test]
#[allow(clippy::cast_possible_truncation)] // the C++ float time
fn starts_with_the_first_bundled_shader_and_advances_time_like_the_cpp() {
    let (mut h, times, programs) = harness(vec![ZoneShape::linear(4)]);
    assert_eq!(h.base.speed, 1000);
    h.frames(3);
    let programs = programs.lock().unwrap();
    assert_eq!(programs.len(), 1, "compiled once");
    assert_eq!(
        programs[0].main_pass.fragment_shader,
        embedded::EMBEDDED
            .iter()
            .find(|(n, _)| *n == "audio-example-1.fs")
            .unwrap()
            .1
    );
    // time += 0.001 * 1000 / 60 per frame, in float.
    let delta = 0.001 * 1000.0 / f64::from(60.0f32);
    let first = delta as f32;
    let second = (f64::from(first) + delta) as f32;
    let t = times.lock().unwrap();
    assert_eq!((t[0], t[1]), (first, second));
    // The image is scaled to the LEDs: left half red, right half blue.
    assert_eq!(h.led(0, 0), Color::new(255, 0, 0));
    assert_eq!(h.led(0, 3), Color::new(0, 0, 255));
}

#[test]
fn matrices_sample_rows_and_columns() {
    let (mut h, _, _) = harness(vec![ZoneShape::matrix(2, 2)]);
    h.frame();
    assert_eq!(h.led(0, 0), Color::new(255, 0, 0));
    assert_eq!(h.led(0, 1), Color::new(0, 0, 255));
}

#[test]
fn invert_time_negates_itime() {
    let (mut h, times, _) = harness(vec![ZoneShape::linear(2)]);
    h.effect.load(&json!({"invert_time": true}));
    h.frame();
    assert!(times.lock().unwrap()[0] < 0.0);
}

#[test]
fn cpp_settings_load_and_save_with_the_same_keys() {
    let (mut h, _, programs) = harness(vec![ZoneShape::linear(2)]);
    let saved = json!({
        "shader_name": "rainbow.fs",
        "shader_program": {
            "main_pass": {"type": 2, "fragment_shader": "void mainImage(out vec4 c, in vec2 f) { c = vec4(1); }", "texture_path": ""},
            "version": "330",
            "width": 64,
            "height": 32,
            "passes": [{"type": 1, "fragment_shader": "", "texture_path": ""}]
        },
        "width": 64,
        "height": 32,
        "show_rendering": true,
        "invert_time": false,
        "use_audio": true,
        "audio_settings": {"audio_device": -1, "amplitude": 100, "avg_mode": 0, "avg_size": 8, "window_mode": 0, "decay": 80, "filter_constant": 1.0, "nrml_ofst": 0.04, "nrml_scl": 0.5, "equalizer": [1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1]}
    });
    h.effect.load(&saved);
    let out = h.effect.save();
    for key in [
        "shader_name",
        "width",
        "height",
        "show_rendering",
        "invert_time",
        "use_audio",
    ] {
        assert_eq!(out[key], saved[key], "{key}");
    }
    assert_eq!(out["shader_program"]["version"], "330");
    assert_eq!(
        out["shader_program"]["passes"][0]["type"],
        PassKind::Audio.index()
    );
    h.frame();
    let last = programs.lock().unwrap().last().cloned().unwrap();
    assert_eq!((last.width, last.height), (64, 32));
    assert_eq!(last.passes.len(), 1);
}

#[test]
fn display_names_keep_the_cpp_split() {
    assert_eq!(display_name(":/shaders/rainbow.fs"), "rainbow.fs");
    // Windows paths have no '/', so the C++ combo shows them whole.
    assert_eq!(display_name("C:\\x\\a.fs"), "C:\\x\\a.fs");
}
