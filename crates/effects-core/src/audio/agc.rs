//! "Automatic amplitude" (Rust-only addition): a slow automatic gain control that replaces the
//! fixed Amplitude while `auto_amplitude` is on.
//!
//! The level it follows is the spectrum peak of one capture window at gain 1, after the FFT
//! window function and the normalisation curve but before the equaliser, decay and filter:
//! the value that reaches the 1.0 limit in `AudioSignalProcessor`.
//!
//! Two slow stages, so the lights do not pump with the music:
//! 1. A level envelope over a long window: it rises with time constant
//!    [`LEVEL_RISE_S`] (single peaks barely move it) and decays with half-life
//!    [`LEVEL_FALL_HALF_LIFE_S`].
//! 2. The gain glides towards `TARGET / envelope`: upwards with time constant
//!    [`GAIN_RISE_S`], downwards with [`GAIN_FALL_S`], and never faster than
//!    [`MAX_RATE_PER_S`] (a factor per second) either way.
//!
//! A soft clamp stops sustained clipping only: when the gained level stays above
//! [`CLIP_LEVEL`] for [`CLIP_HOLD_S`], the gain falls with time constant [`CLIP_FALL_S`].
//! Below [`NOISE_FLOOR`] the gain is held (silence and hiss are not boosted), and it always
//! stays within [`MIN_GAIN`]..=[`MAX_GAIN`]. The gain is in Amplitude units, so the dialog can
//! show it in the Amplitude box. All timings are constants here, easy to tune.

/// Where the envelope should land (the limit is 1.0).
pub const TARGET: f32 = 0.9;
/// Time constant of the envelope rising towards louder levels, in seconds.
pub const LEVEL_RISE_S: f32 = 2.0;
/// Half-life of the envelope falling towards quieter levels, in seconds.
pub const LEVEL_FALL_HALF_LIFE_S: f32 = 15.0;
/// Time constant of the gain rising (music got quieter), in seconds.
pub const GAIN_RISE_S: f32 = 4.0;
/// Time constant of the gain falling (music got louder), in seconds.
pub const GAIN_FALL_S: f32 = 8.0;
/// Fastest gain change, as a factor per second (either direction).
pub const MAX_RATE_PER_S: f32 = 1.5;
/// Gained level counted as clipping.
pub const CLIP_LEVEL: f32 = 1.2;
/// How long clipping must last before the soft clamp acts, in seconds.
pub const CLIP_HOLD_S: f32 = 0.5;
/// Time constant of the gain falling while clamping, in seconds.
pub const CLIP_FALL_S: f32 = 1.0;
/// Envelope levels below this are treated as silence: the gain is held. Measured on WASAPI
/// loopback music: peaks of 0.001 (quiet) to 0.011 (loud) at gain 1.
pub const NOISE_FLOOR: f32 = 5e-4;
/// Smallest gain (Amplitude units).
pub const MIN_GAIN: f32 = 1.0;
/// Largest gain (Amplitude units).
pub const MAX_GAIN: f32 = 1500.0;

/// The tracker state of one processor.
#[derive(Debug, Clone, PartialEq)]
pub struct Agc {
    envelope: f32,
    gain: f32,
    clipping_s: f32,
}

/// Fraction of the way an exponential with time constant `tau` moves in `dt`.
fn step(dt: f32, tau: f32) -> f32 {
    1.0 - (-dt / tau.max(1e-3)).exp()
}

impl Agc {
    /// Starts from `gain` (the manual Amplitude) with nothing tracked yet.
    #[must_use]
    pub fn new(gain: f32) -> Self {
        Self {
            envelope: 0.0,
            gain: gain.clamp(MIN_GAIN, MAX_GAIN),
            clipping_s: 0.0,
        }
    }

    /// The gain in use.
    #[must_use]
    pub fn gain(&self) -> f32 {
        self.gain
    }

    /// The tracked level (the envelope).
    #[must_use]
    pub fn peak(&self) -> f32 {
        self.envelope
    }

    /// Feeds the level of one frame at `fps` and returns the gain to apply to it.
    #[allow(clippy::cast_precision_loss)] // fps is small
    pub fn update(&mut self, level: f32, fps: u32) -> f32 {
        let level = if level.is_finite() {
            level.max(0.0)
        } else {
            0.0
        };
        let dt = 1.0 / fps.max(1) as f32;

        if level > self.envelope {
            self.envelope += (level - self.envelope) * step(dt, LEVEL_RISE_S);
        } else {
            let fall = 0.5f32.powf(dt / LEVEL_FALL_HALF_LIFE_S);
            self.envelope = (self.envelope * fall).max(level);
        }

        if level * self.gain > CLIP_LEVEL {
            self.clipping_s += dt;
        } else {
            self.clipping_s = 0.0;
        }

        let max_ratio = MAX_RATE_PER_S.powf(dt);
        if self.clipping_s >= CLIP_HOLD_S {
            let wanted = self.gain * (1.0 - step(dt, CLIP_FALL_S));
            self.gain = wanted.max(self.gain / max_ratio.powi(4)).max(MIN_GAIN);
        } else if self.envelope >= NOISE_FLOOR {
            let target = (TARGET / self.envelope).clamp(MIN_GAIN, MAX_GAIN);
            let tau = if target > self.gain {
                GAIN_RISE_S
            } else {
                GAIN_FALL_S
            };
            let next = self.gain + (target - self.gain) * step(dt, tau);
            self.gain = next.clamp(self.gain / max_ratio, self.gain * max_ratio);
        }
        self.gain = self.gain.clamp(MIN_GAIN, MAX_GAIN);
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

    const FPS: u32 = 60;
    const FPS_F: f32 = 60.0;

    fn run(a: &mut Agc, level: f32, seconds: f32) -> Vec<f32> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let frames = (seconds * FPS_F) as usize;
        (0..frames).map(|_| a.update(level, FPS)).collect()
    }

    #[test]
    fn steady_music_settles_on_the_target() {
        let mut a = Agc::new(100.0);
        run(&mut a, 0.003, 90.0);
        assert!(
            (a.gain() - TARGET / 0.003).abs() / (TARGET / 0.003) < 0.02,
            "{}",
            a.gain()
        );
    }

    #[test]
    fn the_gain_changes_gradually() {
        let mut a = Agc::new(100.0);
        let gains = run(&mut a, 0.001, 10.0); // target 900
        let per_frame = MAX_RATE_PER_S.powf(1.0 / FPS_F);
        for w in gains.windows(2) {
            assert!(w[1] / w[0] <= per_frame * 1.0001, "{} -> {}", w[0], w[1]);
        }
        // Rising takes seconds, not frames.
        assert!(gains[FPS as usize] < 160.0, "{}", gains[FPS as usize]);
    }

    #[test]
    fn beats_keep_their_contrast() {
        // Loud and quiet halves of a second, ratio 5:1.
        let mut a = Agc::new(100.0);
        let mut gains = Vec::new();
        for _ in 0..120 {
            gains.extend(run(&mut a, 0.01, 0.5));
            gains.extend(run(&mut a, 0.002, 0.5));
        }
        let tail = &gains[gains.len() - 10 * FPS as usize..];
        let (lo, hi) = tail
            .iter()
            .fold((f32::MAX, 0.0f32), |(l, h), g| (l.min(*g), h.max(*g)));
        // The gain barely moves within a beat, so loud stays ~5x quiet after it.
        assert!(hi / lo < 1.05, "{lo}..{hi}");
        let contrast = (0.01 * hi) / (0.002 * lo);
        assert!(contrast > 4.75, "{contrast}");
    }

    #[test]
    fn a_single_peak_does_not_jump_the_gain() {
        let mut a = Agc::new(100.0);
        run(&mut a, 0.009, 60.0); // settled near 100
        let before = a.gain();
        a.update(0.2, FPS); // one loud frame (gained 20, would clip)
        run(&mut a, 0.009, 0.2);
        assert!(
            (a.gain() - before).abs() / before < 0.05,
            "{before} -> {}",
            a.gain()
        );
    }

    #[test]
    fn sustained_clipping_is_clamped_softly() {
        let mut a = Agc::new(1000.0);
        run(&mut a, 0.005, 0.4); // gained 5: clipping, but not for long yet
        assert!(a.gain() > 900.0);
        let gains = run(&mut a, 0.005, 3.0);
        assert!(a.gain() < 300.0, "{}", a.gain());
        for w in gains.windows(2) {
            assert!(w[1] >= w[0] * 0.9, "soft, not a jump");
        }
    }

    #[test]
    fn silence_holds_the_gain() {
        let mut a = Agc::new(250.0);
        assert!((a.update(0.0, FPS) - 250.0).abs() < f32::EPSILON);
        run(&mut a, 0.0, 600.0);
        assert!((a.gain() - 250.0).abs() < f32::EPSILON);
        assert!((a.update(f32::NAN, FPS) - 250.0).abs() < f32::EPSILON);
    }

    #[test]
    fn gain_is_clamped() {
        let a = Agc::new(1e9);
        assert!((a.gain() - MAX_GAIN).abs() < f32::EPSILON);
        let b = Agc::new(0.0);
        assert!((b.gain() - MIN_GAIN).abs() < f32::EPSILON);
        let mut c = Agc::new(5.0);
        run(&mut c, 50.0, 60.0);
        assert!((c.gain() - MIN_GAIN).abs() < 1e-3, "{}", c.gain());
        let mut d = Agc::new(1000.0);
        run(&mut d, NOISE_FLOOR * 1.01, 120.0);
        assert!((d.gain() - MAX_GAIN).abs() < 1.0, "{}", d.gain());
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
