//! 3D simplex noise and its fractal sum, ported operation for operation (all in `f32`) from
//! Sébastien Rombauts' `SimplexNoise` (MIT), which the C++ Noise Map effect uses.

/// Permutation table.
const PERM: [u8; 256] = [
    151, 160, 137, 91, 90, 15, 131, 13, 201, 95, 96, 53, 194, 233, 7, 225, 140, 36, 103, 30, 69,
    142, 8, 99, 37, 240, 21, 10, 23, 190, 6, 148, 247, 120, 234, 75, 0, 26, 197, 62, 94, 252, 219,
    203, 117, 35, 11, 32, 57, 177, 33, 88, 237, 149, 56, 87, 174, 20, 125, 136, 171, 168, 68, 175,
    74, 165, 71, 134, 139, 48, 27, 166, 77, 146, 158, 231, 83, 111, 229, 122, 60, 211, 133, 230,
    220, 105, 92, 41, 55, 46, 245, 40, 244, 102, 143, 54, 65, 25, 63, 161, 1, 216, 80, 73, 209, 76,
    132, 187, 208, 89, 18, 169, 200, 196, 135, 130, 116, 188, 159, 86, 164, 100, 109, 198, 173,
    186, 3, 64, 52, 217, 226, 250, 124, 123, 5, 202, 38, 147, 118, 126, 255, 82, 85, 212, 207, 206,
    59, 227, 47, 16, 58, 17, 182, 189, 28, 42, 223, 183, 170, 213, 119, 248, 152, 2, 44, 154, 163,
    70, 221, 153, 101, 155, 167, 43, 172, 9, 129, 22, 39, 253, 19, 98, 108, 110, 79, 113, 224, 232,
    178, 185, 112, 104, 218, 246, 97, 228, 251, 34, 242, 193, 238, 210, 144, 12, 191, 179, 162,
    241, 81, 51, 145, 235, 249, 14, 239, 107, 49, 192, 214, 31, 181, 199, 106, 157, 184, 84, 204,
    176, 115, 121, 50, 45, 127, 4, 150, 254, 138, 236, 205, 93, 222, 114, 67, 29, 24, 72, 243, 141,
    128, 195, 78, 66, 215, 61, 156, 180,
];

/// `fastfloor`: truncate, then step down for negative fractions.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // static_cast<int32_t>
fn fastfloor(fp: f32) -> i32 {
    let i = fp as i32;
    if fp < i as f32 { i - 1 } else { i }
}

/// `perm[static_cast<uint8_t>(i)]`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // the byte cast is the hash
fn hash(i: i32) -> i32 {
    i32::from(PERM[i as u8 as usize])
}

// Keeps the reference implementation's names so it can be checked line by line.
#[allow(clippy::many_single_char_names)]
fn grad(hash: i32, x: f32, y: f32, z: f32) -> f32 {
    let h = hash & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    (if h & 1 != 0 { -u } else { u }) + (if h & 2 != 0 { -v } else { v })
}

/// One corner's contribution.
fn corner(gi: i32, x: f32, y: f32, z: f32) -> f32 {
    let mut t = 0.6 - x * x - y * y - z * z;
    if t < 0.0 {
        0.0
    } else {
        t *= t;
        t * t * grad(gi, x, y, z)
    }
}

/// The simplex corner offsets for the cell position `(x0, y0, z0)`.
fn offsets(x0: f32, y0: f32, z0: f32) -> ([i32; 3], [i32; 3]) {
    if x0 >= y0 {
        if y0 >= z0 {
            ([1, 0, 0], [1, 1, 0])
        } else if x0 >= z0 {
            ([1, 0, 0], [1, 0, 1])
        } else {
            ([0, 0, 1], [1, 0, 1])
        }
    } else if y0 < z0 {
        ([0, 0, 1], [0, 1, 1])
    } else if x0 < z0 {
        ([0, 1, 0], [0, 1, 1])
    } else {
        ([0, 1, 0], [1, 1, 0])
    }
}

/// 3D Perlin simplex noise, about −1..1.
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::many_single_char_names)] // int * float as in C++
// Keeps the reference implementation's names so it can be checked line by line.
pub fn noise3(x: f32, y: f32, z: f32) -> f32 {
    const F3: f32 = 1.0 / 3.0;
    const G3: f32 = 1.0 / 6.0;
    let s = (x + y + z) * F3;
    let i = fastfloor(x + s);
    let j = fastfloor(y + s);
    let k = fastfloor(z + s);
    let t = (i + j + k) as f32 * G3;
    let x0 = x - (i as f32 - t);
    let y0 = y - (j as f32 - t);
    let z0 = z - (k as f32 - t);
    let ([i1, j1, k1], [i2, j2, k2]) = offsets(x0, y0, z0);
    let x1 = x0 - i1 as f32 + G3;
    let y1 = y0 - j1 as f32 + G3;
    let z1 = z0 - k1 as f32 + G3;
    let x2 = x0 - i2 as f32 + 2.0 * G3;
    let y2 = y0 - j2 as f32 + 2.0 * G3;
    let z2 = z0 - k2 as f32 + 2.0 * G3;
    let x3 = x0 - 1.0 + 3.0 * G3;
    let y3 = y0 - 1.0 + 3.0 * G3;
    let z3 = z0 - 1.0 + 3.0 * G3;
    let gi0 = hash(i + hash(j + hash(k)));
    let gi1 = hash(i + i1 + hash(j + j1 + hash(k + k1)));
    let gi2 = hash(i + i2 + hash(j + j2 + hash(k + k2)));
    let gi3 = hash(i + 1 + hash(j + 1 + hash(k + 1)));
    let n0 = corner(gi0, x0, y0, z0);
    let n1 = corner(gi1, x1, y1, z1);
    let n2 = corner(gi2, x2, y2, z2);
    let n3 = corner(gi3, x3, y3, z3);
    32.0 * (n0 + n1 + n2 + n3)
}

/// The fractal sum's parameters (`SimplexNoise(frequency, amplitude, lacunarity, persistence)`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fractal {
    /// Frequency of the first octave
    pub frequency: f32,
    /// Amplitude of the first octave
    pub amplitude: f32,
    /// Frequency multiplier per octave
    pub lacunarity: f32,
    /// Amplitude multiplier per octave
    pub persistence: f32,
}

impl Fractal {
    /// `fractal(octaves, x, y, z)`: the normalised sum of `octaves` noise octaves.
    #[must_use]
    pub fn sample(&self, octaves: u32, x: f32, y: f32, z: f32) -> f32 {
        let mut output = 0.0_f32;
        let mut denom = 0.0_f32;
        let mut frequency = self.frequency;
        let mut amplitude = self.amplitude;
        for _ in 0..octaves {
            output += amplitude * noise3(x * frequency, y * frequency, z * frequency);
            denom += amplitude;
            frequency *= self.lacunarity;
            amplitude *= self.persistence;
        }
        output / denom
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_zero_on_the_lattice_and_bounded() {
        assert!(noise3(0.0, 0.0, 0.0).abs() < 1e-6);
        for i in 0..200 {
            #[allow(clippy::cast_precision_loss)]
            let v = noise3(i as f32 * 0.37, i as f32 * -0.11, 3.5);
            assert!((-1.0..=1.0).contains(&v), "{v}");
        }
        assert_eq!(fastfloor(-0.5), -1);
        assert_eq!(fastfloor(1.5), 1);
    }
}
