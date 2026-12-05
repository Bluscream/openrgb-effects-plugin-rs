//! Port of `AudioSignalProcessor`: turns the shared 512-value capture window into the 256-bin
//! `fft` / `fft_fltr` spectra the audio effects read, step for step in single precision.

use super::agc::{Agc, spectrum_peak};
use super::fft::{apply_window, blackman, hamming, hanning, rfft};
use crate::settings::AudioSettings;

/// `Audio::AudioDataStruct`.
#[derive(Debug, Clone)]
pub struct AudioData {
    /// Decayed, averaged spectrum
    pub fft: [f32; 256],
    /// Normalisation curve
    pub fft_nrml: [f32; 256],
    /// Low-pass filtered, equalised spectrum
    pub fft_fltr: [f32; 256],
    win_hanning: [f32; 256],
    win_hamming: [f32; 256],
    win_blackman: [f32; 256],
}

impl AudioData {
    /// `fft_fltr[index]` as the C++ reads it, including past the end: the struct's next
    /// members (`win_hanning`, `win_hamming`, `win_blackman`) follow it in memory, and several
    /// effects compare with `fft_fltr[i + avg_size]` near the top bin. 0 beyond those.
    #[must_use]
    pub fn fltr_at(&self, index: usize) -> f32 {
        let tables = [
            &self.fft_fltr,
            &self.win_hanning,
            &self.win_hamming,
            &self.win_blackman,
        ];
        tables.get(index / 256).map_or(0.0, |t| t[index % 256])
    }
}

/// The processor; one per audio effect.
#[derive(Debug, Clone)]
pub struct AudioSignalProcessor {
    data: AudioData,
    /// The automatic amplitude while `auto_amplitude` is on
    agc: Option<Agc>,
}

impl Default for AudioSignalProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioSignalProcessor {
    /// Windows computed, spectra zeroed (the C++ leaves `fft` uninitialised until
    /// [`Self::set_normalization`], which every audio effect calls first).
    #[must_use]
    pub fn new() -> Self {
        let mut data = AudioData {
            fft: [0.0; 256],
            fft_nrml: [0.0; 256],
            fft_fltr: [0.0; 256],
            win_hanning: [0.0; 256],
            win_hamming: [0.0; 256],
            win_blackman: [0.0; 256],
        };
        hanning(&mut data.win_hanning);
        hamming(&mut data.win_hamming);
        blackman(&mut data.win_blackman);
        Self { data, agc: None }
    }

    /// The spectra.
    #[must_use]
    pub fn data(&self) -> &AudioData {
        &self.data
    }

    /// The automatic amplitude in use (Amplitude units), while `auto_amplitude` is on.
    #[must_use]
    pub fn auto_gain(&self) -> Option<f32> {
        self.agc.as_ref().map(Agc::gain)
    }

    /// `SetNormalization`: clears `fft` and computes the normalisation curve.
    #[allow(clippy::cast_precision_loss)] // i < 256
    pub fn set_normalization(&mut self, s: &AudioSettings) {
        for i in 0..256 {
            self.data.fft[i] = 0.0;
            self.data.fft_nrml[i] = s.nrml_ofst + s.nrml_scl * (i as f32 / 256.0);
        }
    }

    /// `Process`: one step at `fps` with the captured `window` (512 values; zeros when the
    /// device is not captured — the C++ reads uninitialised stack memory then).
    ///
    /// The amplitude is applied the Windows way (`sample * amplitude`) on every platform,
    /// as the Rust capture delivers float samples everywhere.
    #[allow(clippy::cast_precision_loss)] // small integers
    pub fn process(&mut self, fps: u32, s: &AudioSettings, window: &[f32; 512]) {
        let d = &mut self.data;
        // 60 / FPS is an integer division in the C++.
        let divisor = (60 / fps.max(1)) as f32;
        let decay = s.decay as f32 / 100.0 / divisor;
        for v in &mut d.fft {
            *v *= decay;
        }
        let mut tmp = *window;
        // Manual: scale first, exactly like the C++. Automatic: everything up to here is
        // linear, so the spectrum is measured at gain 1 and scaled afterwards.
        if !s.auto_amplitude {
            let amplitude = s.amplitude as f32;
            for v in &mut tmp {
                *v *= amplitude;
            }
        }
        match s.window_mode {
            1 => apply_window(&mut tmp, &d.win_hanning),
            2 => apply_window(&mut tmp, &d.win_hamming),
            3 => apply_window(&mut tmp, &d.win_blackman),
            _ => {}
        }
        rfft(&mut tmp, 256);
        tmp[0] = tmp[2];
        apply_window(&mut tmp, &d.fft_nrml);
        if s.auto_amplitude {
            let agc = self.agc.get_or_insert_with(|| Agc::new(s.amplitude as f32));
            let gain = agc.update(spectrum_peak(&tmp), fps);
            for v in &mut tmp {
                *v *= gain;
            }
        } else {
            self.agc = None;
        }
        magnitudes(&mut d.fft, &tmp);
        match s.avg_mode {
            0 => average_binning(&mut d.fft, s.avg_size.clamp(1, 256) as usize),
            1 => average_low_pass(d, s.avg_size.clamp(1, 256) as usize),
            _ => {}
        }
        for i in 0..256 {
            let f = d.fft_fltr[i];
            d.fft_fltr[i] = s.equalizer[i / 16] * (f + s.filter_constant * (d.fft[i] - f));
        }
    }
}

/// Magnitude, log filter, limit, peak hold; every fourth bin is spread over four.
fn magnitudes(fft: &mut [f32; 256], tmp: &[f32; 512]) {
    for i in (0..128).step_by(2) {
        let mut mag = (tmp[i] * tmp[i] + tmp[i + 1] * tmp[i + 1]).sqrt();
        mag = 0.5 * (1.1 * mag).log10() + 0.9 * mag;
        if mag > 1.0 {
            mag = 1.0;
        }
        if mag > fft[i * 2] {
            fft[i * 2] = mag;
        }
        if fft[i * 2] < 0.0 {
            fft[i * 2] = 0.0;
        }
        let v = fft[i * 2];
        fft[i * 2 + 1] = v;
        fft[i * 2 + 2] = v;
        fft[i * 2 + 3] = v;
    }
}

/// Average mode 0 (binning).
#[allow(clippy::cast_precision_loss)] // n <= 256
fn average_binning(fft: &mut [f32; 256], n: usize) {
    let (mut sum1, mut sum2) = (0.0f32, 0.0f32);
    for k in 0..n {
        sum1 += fft[k];
        sum2 += fft[255 - k];
    }
    sum1 /= n as f32;
    sum2 /= n as f32;
    for k in 0..n {
        fft[k] = sum1;
        fft[255 - k] = sum2;
    }
    let mut i = 0;
    while i < 256 - n {
        let sum: f32 = {
            let mut s = 0.0f32;
            for j in 0..n {
                s += fft[i + j];
            }
            s
        };
        let avg = sum / n as f32;
        for j in 0..n {
            fft[i + j] = avg;
        }
        i += n;
    }
}

/// Average mode 1 (low pass). With large sizes the C++ indexes past `fft`: reads past its end
/// land in `fft_nrml` (the next member), reads before its start in uninitialised bytes (0 here).
#[allow(clippy::cast_precision_loss)] // small integers
fn average_low_pass(d: &mut AudioData, n: usize) {
    let read = |d: &AudioData, idx: isize| -> f32 {
        match usize::try_from(idx) {
            Ok(i) if i < 256 => d.fft[i],
            Ok(i) if i < 512 => d.fft_nrml[i - 256],
            _ => 0.0,
        }
    };
    let write = |d: &mut AudioData, idx: isize, v: f32| {
        if let Ok(i) = usize::try_from(idx)
            && i < 256
        {
            d.fft[i] = v;
        }
    };
    let n_i = isize::try_from(n).unwrap_or(isize::MAX);
    for i in 0..n_i {
        let (mut sum1, mut sum2) = (0.0f32, 0.0f32);
        let mut j = 0isize;
        while j <= i + n_i {
            sum1 += read(d, j);
            sum2 += read(d, 255 - j);
            j += 1;
        }
        write(d, i, sum1 / j as f32);
        write(d, 255 - i, sum2 / j as f32);
    }
    let mut i = n_i;
    while i < 256 - n_i {
        let mut sum = 0.0f32;
        for j in 1..=n_i {
            sum += read(d, i - j);
            sum += read(d, i + j);
        }
        sum += read(d, i);
        write(d, i, sum / (2 * n_i + 1) as f32);
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_stays_at_zero_and_a_tone_shows_up() {
        let s = AudioSettings::default();
        let mut p = AudioSignalProcessor::new();
        p.set_normalization(&s);
        p.process(60, &s, &[0.0; 512]);
        assert!(p.data().fft.iter().all(|v| *v == 0.0));
        let mut tone = [0.0f32; 512];
        for (k, v) in tone.iter_mut().enumerate() {
            #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
            {
                *v = ((k / 2) as f32 * 0.4).sin();
            }
        }
        p.process(60, &s, &tone);
        assert!(p.data().fft.iter().any(|v| *v > 0.0));
        assert!(p.data().fft_fltr.iter().any(|v| *v > 0.0));
        assert_eq!(p.auto_gain(), None);
    }

    #[test]
    fn automatic_amplitude_brings_quiet_input_up() {
        let quiet: [f32; 512] = std::array::from_fn(|k| {
            #[allow(clippy::cast_precision_loss)]
            let x = (k / 2) as f32 * 0.4;
            0.02 * x.sin()
        });
        // No averaging, so the loudest bin is not smeared over its neighbours.
        let manual = AudioSettings {
            avg_size: 1,
            ..AudioSettings::default()
        };
        let auto = AudioSettings {
            auto_amplitude: true,
            ..manual.clone()
        };
        let peak = |s: &AudioSettings| {
            let mut p = AudioSignalProcessor::new();
            p.set_normalization(s);
            // The automatic gain settles over tens of seconds.
            for _ in 0..60 * 90 {
                p.process(60, s, &quiet);
            }
            (
                p.data().fft.iter().copied().fold(0.0, f32::max),
                p.auto_gain(),
            )
        };
        let (m, none) = peak(&manual);
        let (a, gain) = peak(&auto);
        assert_eq!(none, None);
        let gain = gain.expect("automatic gain in use");
        assert!(gain > 100.0, "{gain}");
        // The loudest bin lands near the top (the log filter maps 0.9 to about 0.81).
        assert!(a > 0.75 && a <= 1.0 && a > m, "{a} vs {m}");
    }
}
