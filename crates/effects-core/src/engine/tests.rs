use super::zones::controller_zone;
use super::*;
use crate::color::Color;
use crate::zone::ZoneType;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Recorder {
    writes: Mutex<Vec<(u64, u32, Vec<Color>)>>,
    updates: Mutex<Vec<u64>>,
    direct: Mutex<Vec<u64>>,
    previews: Mutex<Vec<(usize, usize)>>,
}

impl LedSink for Recorder {
    fn set_leds(&self, controller: u64, start: u32, colors: &[Color]) {
        self.writes
            .lock()
            .unwrap()
            .push((controller, start, colors.to_vec()));
    }
    fn update(&self, controller: u64) {
        self.updates.lock().unwrap().push(controller);
    }
    fn read(&self, _controller: u64) -> Vec<Color> {
        vec![Color::new(9, 9, 9); 8]
    }
    fn set_direct(&self, controller: u64) {
        self.direct.lock().unwrap().push(controller);
    }
    fn preview(&self, _effect: u64, width: usize, height: usize, _colors: &[Color]) {
        self.previews.lock().unwrap().push((width, height));
    }
    fn measured(&self, _effect: u64, _draw_ms: f32, _uptime_secs: u64) {}
}

fn controller() -> Controller {
    Controller {
        id: 5,
        name: "Strip".into(),
        location: "HID: 5".into(),
        leds: 8,
        modes: vec!["Direct".into()],
        zones: vec![
            controller_zone("A", ZoneType::Linear, 0, 4),
            controller_zone("B", ZoneType::Linear, 4, 4),
        ],
        ..Controller::default()
    }
}

fn wait_for(mut f: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < until, "timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn running_effect_writes_its_zones_and_stops() {
    let sink = Arc::new(Recorder::default());
    let engine = Engine::new(sink.clone(), Services::fixed());
    engine.set_controllers(&[controller()], true);
    let id = engine.add(engine.create("SpectrumCycling").unwrap());
    let keys: Vec<_> = engine.zones().iter().map(|z| z.key).collect();
    engine.assign(id, &keys[1..]);
    assert_eq!(*sink.direct.lock().unwrap(), vec![5]);
    engine.start(id);
    wait_for(|| sink.updates.lock().unwrap().len() >= 3);
    engine.stop(id);
    assert!(!engine.is_running(id));
    let writes = sink.writes.lock().unwrap();
    assert!(
        writes
            .iter()
            .all(|(c, start, colors)| *c == 5 && *start == 4 && colors.len() == 4)
    );
    // Spectrum cycling starts at hue 0: red.
    assert_eq!(writes[0].2[0], Color::new(255, 0, 0));
}

#[test]
fn preview_frames_reach_the_sink() {
    let sink = Arc::new(Recorder::default());
    let engine = Engine::new(sink.clone(), Services::fixed());
    let id = engine.add(engine.create("RainbowWave").unwrap());
    engine.set_preview(
        id,
        Some(Preview {
            shape: Arc::new(ZoneShape::matrix(8, 4)),
            reverse: false,
        }),
    );
    engine.start(id);
    wait_for(|| !sink.previews.lock().unwrap().is_empty());
    engine.remove(id);
    assert_eq!(sink.previews.lock().unwrap()[0], (8, 4));
    assert_eq!(engine.ids(), Vec::<u64>::new());
}

#[test]
fn profile_json_has_the_cpp_layout() {
    let engine = Engine::new(Arc::new(Recorder::default()), Services::fixed());
    engine.set_controllers(&[controller()], true);
    let id = engine.add(engine.create("Comet").unwrap());
    let keys: Vec<_> = engine.zones().iter().map(|z| z.key).collect();
    engine.assign(id, &keys);
    engine.set_unresolved(id, vec![json!({"name": "gone", "location": "HID: x"})]);
    let profile = engine.profile_json(false, true);
    assert_eq!(profile["version"], 2);
    let e = &profile["Effects"][0];
    assert_eq!(e["EffectClassName"], "Comet");
    assert_eq!(e["AutoStart"], false);
    assert_eq!(e["SelectAll"], false);
    assert_eq!(e["ControllerZones"].as_array().unwrap().len(), 3);
    assert_eq!(e["ControllerZones"][1]["zone_idx"], 1);
    let (found, missing) = engine.resolve(e["ControllerZones"].as_array().unwrap());
    assert_eq!((found.len(), missing.len()), (2, 1));
}
