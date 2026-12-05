//! The frame loop of one running effect (`EffectManager::EffectThreadFunction`).

use super::Shared;
use super::zones::ZoneKey;
use crate::color::Color;
use crate::effect::StepContext;
use crate::zone::{Adjust, Zone, ZoneShape};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Where frames go: OpenRGB's devices, the preview window and the page's timing label.
pub trait LedSink: Send + Sync {
    /// Sets device LEDs `start..` (no hardware write yet).
    fn set_leds(&self, controller: u64, start: u32, colors: &[Color]);
    /// Writes a device's LEDs to the hardware.
    fn update(&self, controller: u64);
    /// A device's current colours (to seed buffers).
    fn read(&self, controller: u64) -> Vec<Color>;
    /// Switches a device to its Direct mode.
    fn set_direct(&self, controller: u64);
    /// A preview frame of `width` x `height` LEDs (row by row, preview brightness to apply).
    fn preview(&self, effect: u64, width: usize, height: usize, colors: &[Color]);
    /// Once a second while running: draw time of the last frame and uptime.
    fn measured(&self, effect: u64, draw_ms: f32, uptime_secs: u64);
    /// An image for the canvas `local` in the effect's settings area (e.g. a spectrum graph).
    fn canvas(&self, _effect: u64, _local: &str, _image: &openrgb_plugin_core::ui::Image) {}
    /// Changes to widgets of the effect's settings area (local ids), e.g. a status label.
    fn updates(&self, _effect: u64, _updates: Vec<openrgb_plugin_core::ui::Update>) {}
}

/// A running effect's thread.
pub struct Runner {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Runner {
    /// Starts the loop for effect `id`.
    pub(crate) fn start(shared: Arc<Shared>, id: u64) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name(format!("effect-{id}"))
            .spawn(move || run(&shared, id, &flag))
            .ok();
        Self { stop, thread }
    }

    /// Stops the loop and waits for it.
    pub(crate) fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            // A panicking effect only ends its own loop; nothing to propagate.
            let _ = t.join();
        }
    }
}

struct Target {
    key: Option<ZoneKey>,
    shape: Arc<ZoneShape>,
    start: u32,
    reverse: bool,
    brightness: u32,
}

/// The zones of one frame, read under the assignment lock and released before stepping.
fn plan(shared: &Shared, id: u64) -> Vec<Target> {
    let a = shared.lock_assignments();
    let Some(assignment) = a.get(id) else {
        return Vec::new();
    };
    let mut targets: Vec<Target> = assignment
        .zones
        .iter()
        .filter_map(|k| a.zone(*k))
        .map(|z| Target {
            key: Some(z.key),
            shape: Arc::clone(&z.shape),
            start: z.start,
            reverse: z.reverse,
            brightness: z.brightness,
        })
        .collect();
    if let Some(p) = &assignment.preview {
        targets.push(Target {
            key: None,
            shape: Arc::clone(&p.shape),
            start: 0,
            reverse: p.reverse,
            brightness: 100,
        });
    }
    targets
}

fn seed(shared: &Shared, key: ZoneKey, start: u32, leds: usize) -> Vec<Color> {
    let current = shared.sink.read(key.controller);
    let start = start as usize;
    let mut colors = current
        .get(start..start + leds)
        .map(<[Color]>::to_vec)
        .unwrap_or_default();
    colors.resize(leds, Color::BLACK);
    colors
}

fn run(shared: &Shared, id: u64, stop: &AtomicBool) {
    let begin = Instant::now();
    let mut last_report = None;
    let mut buffers: HashMap<Option<ZoneKey>, Vec<Color>> = HashMap::new();
    while !stop.load(Ordering::Relaxed) {
        let frame_start = Instant::now();
        let targets = plan(shared, id);
        for t in &targets {
            let entry = buffers.entry(t.key).or_insert_with(|| match t.key {
                Some(k) => seed(shared, k, t.start, t.shape.leds),
                None => vec![Color::BLACK; t.shape.leds],
            });
            entry.resize(t.shape.leds, Color::BLACK);
        }
        buffers.retain(|k, _| targets.iter().any(|t| t.key == *k));
        let Some(instance) = shared.instance(id) else {
            break;
        };
        let fps = {
            let mut guard = instance
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let inst = &mut *guard;
            let now_ms = shared.services.clock.millis();
            inst.advance_fade(now_ms);
            let mut taken: Vec<(Option<ZoneKey>, Vec<Color>)> = targets
                .iter()
                .map(|t| (t.key, buffers.remove(&t.key).unwrap_or_default()))
                .collect();
            let mut zones: Vec<Zone<'_>> = targets
                .iter()
                .zip(taken.iter_mut())
                .map(|(t, (_, buf))| {
                    let adjust = Adjust::new(
                        inst.base.brightness,
                        t.brightness,
                        inst.base.temperature,
                        inst.base.tint,
                    );
                    Zone::new(&t.shape, t.reverse, adjust, buf)
                })
                .collect();
            let mut ctx = StepContext {
                base: &inst.base,
                rng: &mut inst.rng,
                services: &shared.services,
            };
            inst.effect.step(&mut ctx, &mut zones);
            drop(zones);
            buffers.extend(taken);
            if let Some((local, image)) = inst.effect.canvas() {
                shared.sink.canvas(id, local, &image);
            }
            let updates = inst.effect.ui_updates();
            if !updates.is_empty() {
                shared.sink.updates(id, updates);
            }
            // "Only album-art colours": map the output, never the effect's own buffers.
            let album = inst.base.album_only.then(|| {
                inst.album_map
                    .update(&shared.services.now_playing().palette, now_ms);
                (inst.album_map.clone(), now_ms)
            });
            (inst.base.fps.max(1), album)
        };
        let (fps, album) = fps;
        match album {
            None => write(shared, id, &targets, &buffers),
            Some((map, now)) => {
                let mapped: HashMap<Option<ZoneKey>, Vec<Color>> = buffers
                    .iter()
                    .map(|(k, v)| (*k, v.iter().map(|c| map.map(*c, now)).collect()))
                    .collect();
                write(shared, id, &targets, &mapped);
            }
        }
        let took = frame_start.elapsed();
        let uptime = begin.elapsed().as_secs();
        if last_report != Some(uptime) {
            last_report = Some(uptime);
            #[allow(clippy::cast_possible_truncation)] // milliseconds of one frame
            shared
                .sink
                .measured(id, took.as_secs_f64() as f32 * 1000.0, uptime);
        }
        let period = Duration::from_micros(1_000_000 / u64::from(fps));
        std::thread::sleep(period.saturating_sub(took).max(Duration::from_millis(1)));
    }
}

fn write(
    shared: &Shared,
    id: u64,
    targets: &[Target],
    buffers: &HashMap<Option<ZoneKey>, Vec<Color>>,
) {
    let mut controllers: Vec<u64> = Vec::new();
    for t in targets {
        let Some(colors) = buffers.get(&t.key) else {
            continue;
        };
        if let Some(k) = t.key {
            shared.sink.set_leds(k.controller, t.start, colors);
            if !controllers.contains(&k.controller) {
                controllers.push(k.controller);
            }
        } else {
            let (w, h) = if t.shape.is_matrix() {
                (t.shape.width, t.shape.height)
            } else {
                (t.shape.leds, 1)
            };
            shared.sink.preview(id, w, h, colors);
        }
    }
    for c in controllers {
        shared.sink.update(c);
    }
}
