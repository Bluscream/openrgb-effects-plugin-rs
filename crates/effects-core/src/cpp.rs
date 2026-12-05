//! Helpers that reproduce C++ standard-library semantics the effects depend on, where Rust's
//! equivalents differ (NaN handling of `std::min`, `std::modf` on floats, `rand() % n`).

use fastrand::Rng;

/// The C++ effects' approximations of π, kept because their timing depends on them.
#[allow(clippy::approx_constant)]
pub mod pi {
    /// `3.14159` (Breathing)
    pub const PI5: f64 = 3.14159;
    /// `3.14` (Moving Panes)
    pub const PI2: f32 = 3.14;
    /// `3.14159265359` (Spiral)
    pub const PI11: f64 = 3.141_592_653_59;
}

/// `std::min(a, b)`: `(b < a) ? b : a` — returns `a` when either is NaN.
#[must_use]
pub fn min<T: PartialOrd>(a: T, b: T) -> T {
    if b < a { b } else { a }
}

/// `std::max(a, b)`: `(a < b) ? b : a` — returns `a` when either is NaN.
#[must_use]
pub fn max<T: PartialOrd>(a: T, b: T) -> T {
    if a < b { b } else { a }
}

/// `std::modf(float, float*)`'s fractional part (keeps the sign).
#[must_use]
pub fn fract(x: f32) -> f32 {
    x - x.trunc()
}

/// `rand() % n` for non-negative `n` (0 when `n` is 0, where C++ would crash).
#[must_use]
pub fn rand_mod(rng: &mut Rng, n: u32) -> u32 {
    if n == 0 { 0 } else { rng.u32(0..n) }
}

/// MSVC's `rand()`: 0..=`RAND_MAX` (32767). Used where the small range changes behaviour, e.g.
/// `rand() % n` with `n` above 32768 never reaches the upper values.
#[must_use]
pub fn rand(rng: &mut Rng) -> u32 {
    rng.u32(0..=0x7FFF)
}

/// `rand() % n` as `int`.
#[must_use]
#[allow(clippy::cast_possible_wrap)] // n fits in i32 in every caller
pub fn rand_int(rng: &mut Rng, n: i32) -> i32 {
    u32::try_from(n).map_or(0, |n| rand_mod(rng, n) as i32)
}

/// `(float) rand() / RAND_MAX`, uniform in 0..=1.
#[must_use]
pub fn rand_unit(rng: &mut Rng) -> f32 {
    rng.f32()
}

/// C++ `(int)` of a float: truncation toward zero, saturating like MSVC's conversion of
/// in-range values.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // the truncation is the point
pub fn trunc_i32(x: f64) -> i32 {
    x as i32
}

/// Index as `f32` (LED and column counts are small).
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn f(x: usize) -> f32 {
    x as f32
}

/// Index as `f64`.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn d(x: usize) -> f64 {
    x as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn std_min_max_nan_semantics() {
        assert!((min(1.0_f32, f32::NAN) - 1.0).abs() < f32::EPSILON);
        assert!(min(f32::NAN, 1.0_f32).is_nan());
        assert_eq!(max(2, 3), 3);
        assert!((fract(2.75) - 0.75).abs() < f32::EPSILON);
        assert!((fract(-1.25) + 0.25).abs() < f32::EPSILON);
    }
}
