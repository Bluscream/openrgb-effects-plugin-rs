//! Screen capture for the Ambient effect (`WindowsScreenCapturer` / `QtScreenCapturer`) over
//! xcap: each stream grabs its monitor on its own thread at the requested frame rate.

use effects_core::palette::Rgba;
use effects_core::services::{ScreenService, ScreenStream};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Monitor names, in index order (`QScreen::name`).
#[must_use]
pub fn names() -> Vec<String> {
    xcap::Monitor::all()
        .map(|all| all.iter().map(|m| m.name().unwrap_or_default()).collect())
        .unwrap_or_default()
}

/// The xcap-backed service.
pub struct XcapScreens;

impl ScreenService for XcapScreens {
    fn open(&self, screen: i32, fps: u32) -> Box<dyn ScreenStream> {
        Box::new(Stream::start(screen, fps))
    }
}

type Frame = Option<(u64, Arc<Rgba>)>;

struct Stream {
    latest: Arc<Mutex<Frame>>,
    fps: Arc<AtomicU32>,
    screen: Arc<AtomicI32>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Stream {
    fn start(screen: i32, fps: u32) -> Self {
        let latest = Arc::new(Mutex::new(None));
        let fps = Arc::new(AtomicU32::new(fps.clamp(1, 60)));
        let screen = Arc::new(AtomicI32::new(screen));
        let stop = Arc::new(AtomicBool::new(false));
        let (l, f, s, st) = (
            Arc::clone(&latest),
            Arc::clone(&fps),
            Arc::clone(&screen),
            Arc::clone(&stop),
        );
        let thread = std::thread::Builder::new()
            .name("effects-ambient-capture".into())
            .spawn(move || capture_loop(&l, &f, &s, &st))
            .ok();
        Self {
            latest,
            fps,
            screen,
            stop,
            thread,
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl ScreenStream for Stream {
    fn latest(&self) -> Frame {
        self.latest
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_fps(&self, fps: u32) {
        self.fps.store(fps.clamp(1, 60), Ordering::Relaxed);
    }

    fn set_screen(&self, screen: i32) {
        self.screen.store(screen, Ordering::Relaxed);
    }
}

fn grab(screen: i32) -> Option<Rgba> {
    let index = usize::try_from(screen).ok()?;
    let monitors = xcap::Monitor::all().ok()?;
    let img = monitors.get(index)?.capture_image().ok()?;
    let (w, h) = img.dimensions();
    Some(Rgba {
        width: usize::try_from(w).ok()?,
        height: usize::try_from(h).ok()?,
        data: img.into_raw(),
    })
}

/// `CaptureThreadFunction`: grab, publish, sleep the rest of the frame (2 ms at least); no
/// screen selected → retry every 100 ms.
fn capture_loop(latest: &Mutex<Frame>, fps: &AtomicU32, screen: &AtomicI32, stop: &AtomicBool) {
    let mut sequence = 0u64;
    while !stop.load(Ordering::Relaxed) {
        let delay = Duration::from_millis(u64::from(1000 / fps.load(Ordering::Relaxed).max(1)));
        let start = Instant::now();
        let Some(frame) = grab(screen.load(Ordering::Relaxed)) else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        sequence += 1;
        *latest.lock().unwrap_or_else(PoisonError::into_inner) = Some((sequence, Arc::new(frame)));
        let took = start.elapsed();
        std::thread::sleep(delay.saturating_sub(took).max(Duration::from_millis(2)));
    }
}
