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

/// Everything effects can read besides their settings.
#[derive(Clone)]
pub struct Services {
    /// Time
    pub clock: Arc<dyn Clock>,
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
        }
    }
}
