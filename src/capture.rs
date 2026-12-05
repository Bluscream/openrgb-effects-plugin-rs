//! Audio capture for the audio effects (`AudioManager`) over cpal: on Windows every output is
//! listed first as "<name> (Loopback)" (WASAPI loopback), then every input, as the C++ lists
//! them; elsewhere the inputs. A device is captured while at least one effect is registered.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use effects_core::audio::push_packet;
use effects_core::services::AudioService;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

/// Where a listed device comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// The n-th output, recorded through loopback
    Loopback(usize),
    /// The n-th input
    Input(usize),
}

struct Capture {
    clients: HashSet<u64>,
    window: Arc<Mutex<[f32; 512]>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Capture {
    fn close(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The shared capture service.
pub struct CpalAudio {
    names: Vec<String>,
    sources: Vec<Source>,
    captures: Mutex<HashMap<i32, Capture>>,
}

fn device_name(device: &cpal::Device) -> String {
    device.to_string()
}

/// Render endpoints recorded through loopback (Windows only, like the C++).
fn loopbacks(host: &cpal::Host) -> Vec<cpal::Device> {
    if !cfg!(windows) {
        return Vec::new();
    }
    host.output_devices()
        .map(Iterator::collect)
        .unwrap_or_default()
}

/// Capture endpoints. cpal lists WASAPI render endpoints as inputs too (loopback); those are
/// already in [`loopbacks`], so on Windows only devices without output count.
fn captures(host: &cpal::Host) -> Vec<cpal::Device> {
    host.input_devices()
        .map(|d| {
            d.filter(|d| !cfg!(windows) || !d.supports_output())
                .collect()
        })
        .unwrap_or_default()
}

impl CpalAudio {
    /// Lists the devices once (`InitAudioDeviceList`).
    #[must_use]
    pub fn new() -> Self {
        let host = cpal::default_host();
        let mut names = Vec::new();
        let mut sources = Vec::new();
        for (i, d) in loopbacks(&host).iter().enumerate() {
            names.push(format!("{} (Loopback)", device_name(d)));
            sources.push(Source::Loopback(i));
        }
        for (i, d) in captures(&host).iter().enumerate() {
            names.push(device_name(d));
            sources.push(Source::Input(i));
        }
        Self {
            names,
            sources,
            captures: Mutex::new(HashMap::new()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<i32, Capture>> {
        self.captures.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Default for CpalAudio {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for CpalAudio {
    fn drop(&mut self) {
        for (_, mut c) in self.lock().drain() {
            c.close();
        }
    }
}

/// Opens `source` and feeds `window` until `stop` (runs on its own thread: cpal streams are
/// not `Send`).
fn run(source: Source, window: &Arc<Mutex<[f32; 512]>>, stop: &AtomicBool) {
    let host = cpal::default_host();
    let device = match source {
        Source::Loopback(i) => loopbacks(&host).into_iter().nth(i),
        Source::Input(i) => captures(&host).into_iter().nth(i),
    };
    let Some(device) = device else { return };
    let config = match source {
        Source::Loopback(_) => device.default_output_config(),
        Source::Input(_) => device.default_input_config(),
    };
    let Ok(config) = config else { return };
    let channels = usize::from(config.channels()).max(1);
    let shared = Arc::clone(window);
    let mut local = [0.0f32; 512];
    let mut feed = move |samples: &[f32]| {
        push_packet(&mut local, samples, samples.len() / channels);
        *shared.lock().unwrap_or_else(PoisonError::into_inner) = local;
    };
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => device.build_input_stream::<f32, _, _>(
            config.config(),
            move |data, _| feed(data),
            |_| {},
            Some(Duration::from_secs(2)),
        ),
        cpal::SampleFormat::I16 => device.build_input_stream::<i16, _, _>(
            config.config(),
            move |data, _| {
                let floats: Vec<f32> = data.iter().map(|s| f32::from(*s) / 32768.0).collect();
                feed(&floats);
            },
            |_| {},
            Some(Duration::from_secs(2)),
        ),
        _ => return,
    };
    let Ok(stream) = stream else { return };
    if stream.play().is_err() {
        return;
    }
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(stream);
}

impl AudioService for CpalAudio {
    fn devices(&self) -> Vec<String> {
        self.names.clone()
    }

    fn register(&self, device: i32, client: u64) {
        let Some(source) = usize::try_from(device)
            .ok()
            .and_then(|i| self.sources.get(i))
            .copied()
        else {
            return;
        };
        let mut captures = self.lock();
        let capture = captures.entry(device).or_insert_with(|| {
            let window = Arc::new(Mutex::new([0.0f32; 512]));
            let stop = Arc::new(AtomicBool::new(false));
            let (w, s) = (Arc::clone(&window), Arc::clone(&stop));
            let thread = std::thread::Builder::new()
                .name(format!("effects-audio-{device}"))
                .spawn(move || run(source, &w, &s))
                .ok();
            Capture {
                clients: HashSet::new(),
                window,
                stop,
                thread,
            }
        });
        capture.clients.insert(client);
    }

    fn unregister(&self, device: i32, client: u64) {
        let mut captures = self.lock();
        let Some(capture) = captures.get_mut(&device) else {
            return;
        };
        capture.clients.remove(&client);
        if capture.clients.is_empty()
            && let Some(mut c) = captures.remove(&device)
        {
            drop(captures);
            c.close();
        }
    }

    fn capture(&self, device: i32, out: &mut [f32; 512]) {
        if let Some(c) = self.lock().get(&device) {
            *out = *c.window.lock().unwrap_or_else(PoisonError::into_inner);
        }
    }
}
