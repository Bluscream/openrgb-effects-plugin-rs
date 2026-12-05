//! "Automatic amplitude" (Rust-only addition): an automatic gain control that replaces the
//! fixed Amplitude while `auto_amplitude` is on.
//!
//! The level it follows is the spectrum peak of one capture window at gain 1, after the FFT
//! window function and the normalisation curve but before the equaliser, decay and filter:
//! the value that reaches the 1.0 limit in `AudioSignalProcessor`. A peak tracker follows it
//! with an instant attack and a slow release (half-life [`RELEASE_HALF_LIFE_S`]); the gain puts
//! the tracked peak at [`TARGET`], just under the limit. Below [`NOISE_FLOOR`] the gain is held
//! (silence and hiss are not boosted), and it always stays within [`MIN_GAIN`]..=[`MAX_GAIN`].
//! The gain is in Amplitude units, so the dialog can show it in the Amplitude box.

/// Where the tracked peak should land (the limit is 1.0).
pub const TARGET: f32 = 0.9;
/// Release half-life of the peak tracker, in seconds.
pub const RELEASE_HALF_LIFE_S: f32 = 1.5;
/// Tracked levels below this are treated as silence: the gain is held, not raised. Measured
/// on WASAPI loopback music: peaks of 0.001 (quiet) to 0.011 (loud) at gain 1.
pub const NOISE_FLOOR: f32 = 5e-4;
/// Smallest gain (Amplitude units).
pub const MIN_GAIN: f32 = 1.0;
/// Largest gain (Amplitude units).
pub const MAX_GAIN: f32 = 1500.0;

/// The tracker state of one processor.
#[derive(Debug, Clone, PartialEq)]
pub struct Agc {
    peak: f32,
    gain: f32,
}

impl Agc {
    /// Starts from `gain` (the manual Amplitude) with nothing tracked yet.
    #[must_use]
    pub fn new(gain: f32) -> Self {
        Self {
            peak: 0.0,
            gain: gain.clamp(MIN_GAIN, MAX_GAIN),
        }
    }

    /// The gain in use.
    #[must_use]
    pub fn gain(&self) -> f32 {
        self.gain
    }

    /// The tracked peak level.
    #[must_use]
    pub fn peak(&self) -> f32 {
        self.peak
    }

    /// Feeds the level of one frame at `fps` and returns the gain to apply to it.
    #[allow(clippy::cast_precision_loss)] // fps is small
    pub fn update(&mut self, level: f32, fps: u32) -> f32 {
        let level = if level.is_finite() {
            level.max(0.0)
        } else {
            0.0
        };
        if level >= self.peak {
            self.peak = level;
        } else {
            let frames = RELEASE_HALF_LIFE_S * fps.max(1) as f32;
            let release = 0.5f32.powf(1.0 / frames);
            self.peak = (self.peak * release).max(level);
        }
        if self.peak >= NOISE_FLOOR {
            self.gain = (TARGET / self.peak).clamp(MIN_GAIN, MAX_GAIN);
        }
        self.gain
    }
}

/// The level [`Agc`] follows: the largest magnitude among the spectrum pairs the processor
/// reads (`tmp[i]`, `tmp[i + 1]` for even `i < 128`), with the normalisation already applied.
#[must_use]
pub fn spectrum_peak(tmp: &[f32; 512]) -> f32 {
    (0..128)
        .step_by(2)
        .map(|i| (tmp[i] * tmp[i] + tmp[i + 1] * tmp[i + 1]).sqrt())
        .fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attack_is_instant() {
        let mut a = Agc::new(100.0);
        let g = a.update(0.01, 60);
        assert!((g - TARGET / 0.01).abs() < 1e-3);
        a.update(0.005, 60);
        assert!((a.peak() - 0.01).abs() < 1e-3, "no instant release");
        let g = a.update(0.3, 60);
        assert!((a.peak() - 0.3).abs() < 1e-6);
        assert!((g - TARGET / 0.3).abs() < 1e-3);
    }

    #[test]
    fn release_halves_the_peak_per_half_life() {
        let mut a = Agc::new(100.0);
        a.update(0.4, 60);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let frames = (RELEASE_HALF_LIFE_S * 60.0) as usize;
        for _ in 0..frames {
            a.update(0.0, 60);
        }
        assert!((a.peak() - 0.2).abs() < 0.002, "{}", a.peak());
        // The gain rises as the peak falls.
        assert!(a.gain() > TARGET / 0.4 * 1.9);
        // Same half-life in seconds at another frame rate.
        let mut b = Agc::new(100.0);
        b.update(0.4, 30);
        for _ in 0..frames / 2 {
            b.update(0.0, 30);
        }
        assert!((b.peak() - 0.2).abs() < 0.002);
    }

    #[test]
    fn silence_holds_the_gain() {
        let mut a = Agc::new(250.0);
        assert!((a.update(0.0, 60) - 250.0).abs() < f32::EPSILON);
        a.update(0.09, 60); // gain 10
        for _ in 0..10_000 {
            a.update(0.0, 60);
        }
        assert!(a.peak() < NOISE_FLOOR);
        // Not boosted beyond what the last level above the floor asked for.
        assert!(a.gain() <= TARGET / NOISE_FLOOR);
        let held = a.gain();
        a.update(0.0, 60);
        assert!((a.gain() - held).abs() < f32::EPSILON);
        assert!((a.update(f32::NAN, 60) - held).abs() < f32::EPSILON);
    }

    #[test]
    fn gain_is_clamped() {
        let mut a = Agc::new(1e9);
        assert!((a.gain() - MAX_GAIN).abs() < f32::EPSILON);
        assert!((a.update(50.0, 60) - MIN_GAIN).abs() < f32::EPSILON);
        let mut b = Agc::new(0.0);
        assert!((b.gain() - MIN_GAIN).abs() < f32::EPSILON);
        // Just above the floor TARGET / level exceeds the maximum.
        const { assert!(TARGET / NOISE_FLOOR > MAX_GAIN) };
        assert!((b.update(NOISE_FLOOR, 60) - MAX_GAIN).abs() < f32::EPSILON);
    }

    #[test]
    fn peak_reads_the_used_pairs_only() {
        let mut tmp = [0.0f32; 512];
        tmp[2] = 3.0;
        tmp[3] = 4.0;
        tmp[200] = 100.0; // past the bins the processor reads
        assert!((spectrum_peak(&tmp) - 5.0).abs() < 1e-6);
    }
}
