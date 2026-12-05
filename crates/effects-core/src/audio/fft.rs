//! Port of `chuck_fft.c` (CARL real/complex FFT and windows) with its exact single-precision
//! arithmetic, so the audio effects see the same spectrum as the C++ plugin.

/// `4.*atan(1.)` as the C code computes it.
fn pi_f64() -> f64 {
    4.0 * 1f64.atan()
}

fn make_window(window: &mut [f32], f: impl Fn(f64) -> f64) {
    let len = f64::from(u32::try_from(window.len()).unwrap_or(u32::MAX));
    let delta = 2.0 * pi_f64() / len;
    let mut phase = 0.0f64;
    for w in window.iter_mut() {
        #[allow(clippy::cast_possible_truncation)] // (float) cast of the C code
        {
            *w = f(phase) as f32;
        }
        phase += delta;
    }
}

/// `hanning()`.
pub fn hanning(window: &mut [f32]) {
    make_window(window, |p| 0.5 * (1.0 - p.cos()));
}

/// `hamming()`.
pub fn hamming(window: &mut [f32]) {
    make_window(window, |p| 0.54 - 0.46 * p.cos());
}

/// `blackman()`.
pub fn blackman(window: &mut [f32]) {
    make_window(window, |p| 0.42 - 0.5 * p.cos() + 0.08 * (2.0 * p).cos());
}

/// `apply_window()`: multiplies the first `window.len()` values.
pub fn apply_window(data: &mut [f32], window: &[f32]) {
    for (d, w) in data.iter_mut().zip(window) {
        *d *= *w;
    }
}

/// `(float)(-2.*pow(sin(0.5*theta), 2.))` and `(float)sin(theta)`.
#[allow(clippy::cast_possible_truncation)] // (float) casts of the C code
fn rotation(theta: f32) -> (f32, f32) {
    let s = (0.5 * f64::from(theta)).sin();
    ((-2.0 * (s * s)) as f32, f64::from(theta).sin() as f32)
}

/// `bit_reverse()` over `n` floats (`n / 2` complex values).
fn bit_reverse(data: &mut [f32], len: usize) {
    let (mut i, mut j) = (0usize, 0usize);
    while i < len {
        if j > i {
            data.swap(i, j);
            data.swap(i + 1, j + 1);
        }
        let mut m = len >> 1;
        while m >= 2 && j >= m {
            j -= m;
            m >>= 1;
        }
        i += 2;
        j += m;
    }
}

/// `cfft()`: in-place complex FFT of `nc` complex values (forward only, as the plugin uses it).
#[allow(clippy::cast_precision_loss)] // sizes are small powers of two
fn cfft(x: &mut [f32], nc: usize) {
    let two_pi = {
        #[allow(clippy::cast_possible_truncation)]
        let v = (8.0 * 1f64.atan()) as f32;
        v
    };
    let nd = nc << 1;
    bit_reverse(x, nd);
    let mut mmax = 2usize;
    while mmax < nd {
        let delta = mmax << 1;
        let theta = two_pi / mmax as f32;
        let (wpr, wpi) = rotation(theta);
        let (mut wr, mut wi) = (1.0f32, 0.0f32);
        let mut m = 0;
        while m < mmax {
            let mut i = m;
            while i < nd {
                let j = i + mmax;
                let rtemp = wr * x[j] - wi * x[j + 1];
                let itemp = wr * x[j + 1] + wi * x[j];
                // The C code resets j when it reaches 511; with power-of-two sizes j stays
                // below nd, so that branch never runs.
                x[j] = x[i] - rtemp;
                x[j + 1] = x[i + 1] - itemp;
                x[i] += rtemp;
                x[i + 1] += itemp;
                i += delta;
            }
            // (t*wpr - wi*wpi) + wr: IEEE addition commutes, so += is exact.
            let t = wr;
            wr += t * wpr - wi * wpi;
            wi = wi * wpr + t * wpi + wi;
            m += 2;
        }
        mmax = delta;
    }
    #[allow(clippy::cast_possible_truncation)]
    let scale = (1.0 / nd as f64) as f32;
    for v in &mut x[..nd] {
        *v *= scale;
    }
}

/// `rfft(x, n, 1)`: replaces `2 * n` real values with `n` complex values of the positive
/// frequency half (`x[1]` holds the Nyquist value's real part).
///
/// # Panics
/// When `x` holds fewer than `2 * n` values.
#[allow(clippy::cast_precision_loss)] // sizes are small powers of two
pub fn rfft(x: &mut [f32], n: usize) {
    assert!(x.len() >= 2 * n, "rfft needs 2 * n values");
    #[allow(clippy::cast_possible_truncation)]
    let pi = (4.0 * 1f64.atan()) as f32;
    let theta = pi / n as f32;
    let (mut wr, mut wi) = (1.0f32, 0.0f32);
    let c1 = 0.5f32;
    let c2 = -0.5f32;
    cfft(x, n);
    let mut xr = x[0];
    let mut xi = x[1];
    let (wpr, wpi) = rotation(theta);
    let n2p1 = (n << 1) + 1;
    for i in 0..=(n >> 1) {
        let i1 = i << 1;
        let i2 = i1 + 1;
        let i3 = n2p1 - i2;
        let i4 = i3 + 1;
        if i == 0 {
            let h1r = c1 * (x[i1] + xr);
            let h1i = c1 * (x[i2] - xi);
            let h2r = -c2 * (x[i2] + xi);
            let h2i = c2 * (x[i1] - xr);
            x[i1] = h1r + wr * h2r - wi * h2i;
            x[i2] = h1i + wr * h2i + wi * h2r;
            xr = h1r - wr * h2r + wi * h2i;
            xi = -h1i + wr * h2i + wi * h2r;
        } else {
            let h1r = c1 * (x[i1] + x[i3]);
            let h1i = c1 * (x[i2] - x[i4]);
            let h2r = -c2 * (x[i2] + x[i4]);
            let h2i = c2 * (x[i1] - x[i3]);
            x[i1] = h1r + wr * h2r - wi * h2i;
            x[i2] = h1i + wr * h2i + wi * h2r;
            x[i3] = h1r - wr * h2r + wi * h2i;
            x[i4] = -h1i + wr * h2i + wi * h2r;
        }
        let t = wr;
        wr += t * wpr - wi * wpi;
        wi = wi * wpr + t * wpi + wi;
    }
    let _ = xi;
    x[1] = xr;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_constant_signal_has_only_a_dc_component() {
        let mut x = [1.0f32; 16];
        rfft(&mut x, 8);
        assert!((x[0] - 1.0).abs() < 1e-6, "dc {}", x[0]);
        assert!(x[2..].iter().all(|v| v.abs() < 1e-6), "{x:?}");
    }

    #[test]
    fn a_cosine_lands_in_its_bin() {
        let n = 32;
        let mut x: Vec<f32> = (0..2 * n)
            .map(|k| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
                let v = (2.0 * std::f64::consts::PI * 4.0 * k as f64 / (2 * n) as f64).cos() as f32;
                v
            })
            .collect();
        rfft(&mut x, n);
        let mag = |b: usize| x[2 * b].hypot(x[2 * b + 1]);
        assert!((mag(4) - 0.5).abs() < 1e-4, "bin 4 = {}", mag(4));
        assert!(mag(3) < 1e-4 && mag(5) < 1e-4);
    }

    #[test]
    fn windows_match_their_formulas() {
        let mut w = [0.0f32; 256];
        hanning(&mut w);
        assert!(w[0].abs() < f32::EPSILON && (w[128] - 1.0).abs() < 1e-6);
        hamming(&mut w);
        assert!((w[0] - 0.08).abs() < 1e-6);
        blackman(&mut w);
        assert!(w[0].abs() < 1e-6);
    }
}
