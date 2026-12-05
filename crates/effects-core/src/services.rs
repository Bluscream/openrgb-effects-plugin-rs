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
}

/// The now-playing source (`NowPlayingService`).
pub trait MediaService: Send + Sync {
    /// The latest snapshot.
    fn snapshot(&self) -> NowPlaying;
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
