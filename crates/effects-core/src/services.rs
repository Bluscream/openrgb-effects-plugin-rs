//! Platform inputs effects read: the clock, audio, the screen, now-playing media and shaders.
//! The plugin provides real implementations; tests use the fixed ones here.

use std::sync::Arc;

/// Local wall-clock time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LocalTime {
    /// 0–23
    pub hour: u32,
    /// 0–59
    pub minute: u32,
    /// 0–59
    pub second: u32,
    /// 0–999
    pub millis: u32,
}

/// Time sources.
pub trait Clock: Send + Sync {
    /// Local wall-clock time (Clock effect, `{time}` placeholder).
    fn local_time(&self) -> LocalTime;
    /// Monotonic milliseconds since an arbitrary start.
    fn millis(&self) -> u64;
}

/// A clock that always reports the same time; tests advance it explicitly.
#[derive(Debug, Default)]
pub struct FixedClock {
    /// Reported local time
    pub local: std::sync::Mutex<LocalTime>,
    /// Reported monotonic milliseconds
    pub millis: std::sync::atomic::AtomicU64,
}

impl Clock for FixedClock {
    fn local_time(&self) -> LocalTime {
        *self
            .local
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    fn millis(&self) -> u64 {
        self.millis.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// Shared audio capture (`AudioManager`): clients register for a device, capture runs while
/// any client is registered, `capture` copies the latest 512-sample window.
pub trait AudioService: Send + Sync {
    /// Device names, in `audio_device` index order.
    fn devices(&self) -> Vec<String>;
    /// Starts capturing `device` for `client`.
    fn register(&self, device: i32, client: u64);
    /// Stops capturing for `client`; the device closes with its last client.
    fn unregister(&self, device: i32, client: u64);
    /// The latest window of `device` (zeros when it is not captured).
    fn capture(&self, device: i32, out: &mut [f32; 512]);
}

/// What the system's media session plays (`NowPlayingInfo`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NowPlaying {
    /// A media session exists
    pub valid: bool,
    /// It is playing
    pub playing: bool,
    /// Track title
    pub title: String,
    /// Artist
    pub artist: String,
    /// Album
    pub album: String,
    /// Album-art palette, vibrant colour first
    pub palette: Vec<crate::color::Color>,
    /// A small copy of the album art for display (empty when unknown)
    pub thumbnail: Thumbnail,
}

/// A small RGBA8 image, row by row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Thumbnail {
    /// Width in pixels
    pub width: u32,
    /// Height in pixels
    pub height: u32,
    /// `width * height * 4` bytes
    pub rgba: Vec<u8>,
}

/// The now-playing source (`NowPlayingService`).
pub trait MediaService: Send + Sync {
    /// The latest snapshot.
    fn snapshot(&self) -> NowPlaying;
}

/// A running screen capture (one per Ambient effect, like the C++ `ScreenCapturer`); dropping
/// it stops the capture.
pub trait ScreenStream: Send {
    /// The newest frame and its sequence number (`None` until the first frame).
    fn latest(&self) -> Option<(u64, Arc<crate::palette::Rgba>)>;
    /// Frames per second (`SetFrameRate`).
    fn set_fps(&self, fps: u32);
    /// The screen to capture (`SetScreen`; out of range pauses the capture).
    fn set_screen(&self, screen: i32);
}

/// Screen capture (`ScreenCapturer` factories).
pub trait ScreenService: Send + Sync {
    /// Starts capturing `screen` at `fps`.
    fn open(&self, screen: i32, fps: u32) -> Box<dyn ScreenStream>;
}

static SCREEN_NAMES: std::sync::RwLock<Vec<String>> = std::sync::RwLock::new(Vec::new());
static SETTINGS_DIR: std::sync::RwLock<Option<std::path::PathBuf>> = std::sync::RwLock::new(None);

/// Sets the plugin's settings folder (`<OpenRGB config>/plugins/settings`), which effects
/// read at construction like the C++ `OpenRGBEffectSettings` statics.
pub fn set_settings_dir(dir: Option<std::path::PathBuf>) {
    *SETTINGS_DIR
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = dir;
}

/// The plugin's settings folder, when known.
#[must_use]
pub fn settings_dir() -> Option<std::path::PathBuf> {
    SETTINGS_DIR
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}
static CAPTURE_FPS: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(60);

/// Sets the global capture frame rate new Ambient effects start with (`fpscapture`).
pub fn set_capture_fps(fps: i32) {
    CAPTURE_FPS.store(fps, std::sync::atomic::Ordering::Relaxed);
}

/// The global capture frame rate.
#[must_use]
pub fn capture_fps() -> i32 {
    CAPTURE_FPS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Sets the screen names effects list (`QGuiApplication::screens()`).
pub fn set_screen_names(names: Vec<String>) {
    *SCREEN_NAMES
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = names;
}

/// The screen names, in index order.
#[must_use]
pub fn screen_names() -> Vec<String> {
    SCREEN_NAMES
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Everything effects can read besides their settings.
#[derive(Clone)]
pub struct Services {
    /// Time
    pub clock: Arc<dyn Clock>,
    /// Audio capture, when available
    pub audio: Option<Arc<dyn AudioService>>,
    /// Now playing, when available
    pub media: Option<Arc<dyn MediaService>>,
    /// Screen capture, when available
    pub screen: Option<Arc<dyn ScreenService>>,
    /// GLSL shader rendering, when available
    pub shaders: Option<Arc<dyn crate::shader::ShaderService>>,
}

impl std::fmt::Debug for Services {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Services").finish_non_exhaustive()
    }
}

impl Services {
    /// Services with a fixed clock and no platform inputs (tests).
    #[must_use]
    pub fn fixed() -> Self {
        Self {
            clock: Arc::new(FixedClock::default()),
            audio: None,
            media: None,
            screen: None,
            shaders: None,
        }
    }

    /// The now-playing snapshot (empty without a media source).
    #[must_use]
    pub fn now_playing(&self) -> NowPlaying {
        self.media
            .as_ref()
            .map(|m| m.snapshot())
            .unwrap_or_default()
    }

    /// Audio device names (empty without audio).
    #[must_use]
    pub fn audio_devices(&self) -> Vec<String> {
        self.audio.as_ref().map(|a| a.devices()).unwrap_or_default()
    }
}
