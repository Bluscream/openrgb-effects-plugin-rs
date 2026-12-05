//! Audio analysis shared by the audio effects: the chuck FFT and the `AudioSignalProcessor`
//! port. Capture itself is a [`crate::services::AudioService`] the plugin provides.

pub mod agc;
pub mod client;
pub mod dialog;
pub mod fft;
pub mod processor;

pub use client::AudioClient;
pub use processor::{AudioData, AudioSignalProcessor};

/// Shifts one capture packet into the 512-value window the way the C++ WASAPI capture thread
/// does: every fourth frame index `i` averages `samples[i..i + 4]` (interleaved samples, so
/// this spans two stereo frames), doubles it and appends it twice to the window.
pub fn push_packet(window: &mut [f32; 512], samples: &[f32], frames: usize) {
    let mut i = 0;
    while i < frames {
        let Some(chunk) = samples.get(i..i + 4) else {
            break;
        };
        for j in 0..255 {
            window[2 * j] = window[2 * (j + 1)];
            window[2 * j + 1] = window[2 * j];
        }
        let avg = (chunk[0] + chunk[1] + chunk[2] + chunk[3]) / 4.0;
        window[510] = avg * 2.0;
        window[511] = window[510];
        i += 4;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_shift_in_pairs() {
        let mut w = [0.0f32; 512];
        push_packet(&mut w, &[1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0], 4);
        assert_eq!(&w[508..], &[0.0, 0.0, 2.0, 2.0]);
        push_packet(&mut w, &[3.0; 16], 8);
        assert_eq!(&w[504..], &[0.0, 0.0, 2.0, 2.0, 6.0, 6.0, 6.0, 6.0]);
    }
}
