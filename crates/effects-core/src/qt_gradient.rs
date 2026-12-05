//! Qt's raster linear gradient (`QLinearGradient` painted with `QPainter::fillRect` on a 32-bit
//! image), for the effects that sample a gradient image: the colour table generation of
//! `QGradientCache::generateGradientColorTable` (64-bit channels, 1024 entries) and the
//! fixed-point fetch of `fetchLinearGradient`.

use crate::color::Color;

const TABLE_SIZE: usize = 1024;
const TABLE_LAST: i32 = 1023;

/// A stop: position 0–1 and colour.
pub type Stop = (f64, Color);

/// One 16-bit-per-channel colour (`QRgba64`, alpha always opaque here).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rgb16 {
    r: u32,
    g: u32,
    b: u32,
}

impl Rgb16 {
    fn from(c: Color) -> Self {
        let up = |v: u8| u32::from(v) * 257;
        Self {
            r: up(c.r),
            g: up(c.g),
            b: up(c.b),
        }
    }

    /// `interpolate256(x, idist, y, dist)`.
    fn mix256(self, idist: u32, other: Self, dist: u32) -> Self {
        let ch = |a: u32, b: u32| ((a * idist) >> 8) + ((b * dist) >> 8);
        Self {
            r: ch(self.r, other.r),
            g: ch(self.g, other.g),
            b: ch(self.b, other.b),
        }
    }

    /// `QRgba64::toArgb32` (`div_257`: `y = x + 128; (y - (y >> 8)) >> 8`).
    #[allow(clippy::cast_possible_truncation)] // results are 8-bit by construction
    fn to_color(self) -> Color {
        let down = |x: u32| {
            let y = x + 0x80;
            ((y - (y >> 8)) >> 8) as u8
        };
        Color::new(down(self.r), down(self.g), down(self.b))
    }
}

/// `QGradient::setStops` (through `setColorAt`): sorted by position, a repeated position
/// replaces the earlier colour, positions outside 0–1 are dropped (with a Qt warning).
#[must_use]
#[allow(clippy::float_cmp)] // Qt compares stop positions exactly
pub fn sorted_stops(stops: &[Stop]) -> Vec<Stop> {
    let mut out: Vec<Stop> = Vec::new();
    for &(pos, color) in stops {
        if pos > 1.0 || pos < 0.0 {
            continue;
        }
        let index = out.iter().take_while(|s| s.0 < pos).count();
        if out.get(index).is_some_and(|s| s.0 == pos) {
            out[index].1 = color;
        } else {
            out.insert(index, (pos, color));
        }
    }
    out
}

/// `qRound` for non-negative values.
#[allow(clippy::cast_possible_truncation)]
fn q_round(t: f64) -> i32 {
    if t >= 0.0 {
        (t + 0.5) as i32
    } else {
        (t - 0.5) as i32
    }
}

/// Qt's special case for two stops: fixed-point steps between the stops' table indices.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 16.16 fixed point
fn two_stop_table(first: Stop, second: Stop) -> Vec<Rgb16> {
    let (start, end) = (Rgb16::from(first.1), Rgb16::from(second.1));
    let first_index = q_round(first.0 * f64::from(TABLE_LAST));
    let second_index = q_round(second.0 * f64::from(TABLE_LAST));
    let size = TABLE_LAST + 1;
    let mut table = Vec::with_capacity(TABLE_SIZE);
    let mut index = 0;
    while index <= first_index.min(size) {
        table.push(start);
        index += 1;
    }
    if index < second_index {
        let reciprocal = 1.0 / f64::from(second_index - first_index);
        let delta = |from: u32, to: u32| {
            q_round((f64::from(to << 16) - f64::from(from << 16)) * reciprocal)
        };
        let deltas = [
            delta(start.r, end.r),
            delta(start.g, end.g),
            delta(start.b, end.b),
        ];
        // 16.16 fixed point with rounding.
        let mut acc = [start.r, start.g, start.b].map(|c| (c << 16) + (1 << 15));
        while index < second_index.min(size) {
            for (channel, d) in acc.iter_mut().zip(deltas) {
                *channel = channel.wrapping_add_signed(d);
            }
            // qRgba64 takes quint16 channels.
            let [red, green, blue] = acc.map(|c| (c >> 16) & 0xFFFF);
            table.push(Rgb16 {
                r: red,
                g: green,
                b: blue,
            });
            index += 1;
        }
    }
    table.resize(TABLE_SIZE, end);
    table.truncate(TABLE_SIZE);
    table
}

/// The 1024-entry colour table for sorted stops (`QGradientCache::generateGradientColorTable`).
fn color_table(stops: &[Stop]) -> Vec<Rgb16> {
    match stops {
        [] => return vec![Rgb16::from(Color::BLACK); TABLE_SIZE],
        [only] => return vec![Rgb16::from(only.1); TABLE_SIZE],
        [first, second] => return two_stop_table(*first, *second),
        _ => {}
    }
    let mut table = Vec::with_capacity(TABLE_SIZE);
    let Some((&(begin_pos, first), &(end_pos, last))) = stops.first().zip(stops.last()) else {
        return vec![Rgb16::from(Color::BLACK); TABLE_SIZE];
    };
    #[allow(clippy::cast_precision_loss)]
    let incr = 1.0 / TABLE_SIZE as f64;
    let mut dpos = 1.5 * incr;
    table.push(Rgb16::from(first));
    while dpos <= begin_pos {
        table.push(table[table.len() - 1]);
        dpos += incr;
    }
    if dpos < end_pos && stops.len() > 1 {
        let mut current = 0;
        while dpos > stops[current + 1].0 {
            current += 1;
        }
        let mut current_color = Rgb16::from(stops[current].1);
        let mut next_color = Rgb16::from(stops[current + 1].1);
        let segment = |current: usize, dpos: f64| {
            let diff = stops[current + 1].0 - stops[current].0;
            let c = if diff == 0.0 { 0.0 } else { 256.0 / diff };
            ((dpos - stops[current].0) * c, incr * c)
        };
        let (mut t, mut t_delta) = segment(current, dpos);
        loop {
            let dist = q_round(t);
            #[allow(clippy::cast_sign_loss)] // dist is within 0..=256
            let (dist, idist) = (dist as u32, (256 - dist) as u32);
            table.push(current_color.mix256(idist, next_color, dist));
            dpos += incr;
            if dpos >= end_pos {
                break;
            }
            t += t_delta;
            let mut skip = 0;
            while dpos > stops[current + skip + 1].0 {
                skip += 1;
            }
            if skip != 0 {
                current += skip;
                current_color = if skip == 1 {
                    next_color
                } else {
                    Rgb16::from(stops[current].1)
                };
                next_color = Rgb16::from(stops[current + 1].1);
                (t, t_delta) = segment(current, dpos);
            }
        }
    }
    let last = Rgb16::from(last);
    table.resize(TABLE_SIZE, last);
    table[TABLE_SIZE - 1] = last;
    table
}

/// The pixels of a `width` x 1 image filled with a horizontal `QLinearGradient` from x = 0 to
/// x = `width` (pad spread).
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // Qt's int(qreal)
pub fn linear_row(stops: &[Stop], width: usize) -> Vec<Color> {
    let sorted = sorted_stops(stops);
    let table: Vec<Color> = color_table(&sorted)
        .into_iter()
        .map(Rgb16::to_color)
        .collect();
    let len = width as f64;
    // t at the first pixel centre and per pixel, scaled to the table, in 24.8 fixed point.
    let scale = (TABLE_SIZE - 1) as f64;
    let mut t_fixed = (0.5 / len * scale * 256.0) as i32;
    let inc_fixed = (1.0 / len * scale * 256.0) as i32;
    (0..width)
        .map(|_| {
            let index = ((t_fixed + 128) >> 8).clamp(0, TABLE_LAST);
            t_fixed += inc_fixed;
            table[usize::try_from(index).unwrap_or(0)]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_sort_and_replace() {
        let red = Color::new(255, 0, 0);
        let blue = Color::new(0, 0, 255);
        let s = sorted_stops(&[(0.5, red), (0.0, blue), (0.5, blue), (1.0, red)]);
        assert_eq!(s, vec![(0.0, blue), (0.5, blue), (1.0, red)]);
    }

    #[test]
    fn gradient_ends_are_the_stop_colours() {
        let a = Color::new(10, 20, 30);
        let b = Color::new(200, 100, 0);
        let row = linear_row(&[(0.0, a), (0.5, b), (1.0, a)], 100);
        // Pixel centres sit half a pixel inside, so the ends are close to, not at, the stops.
        // Exact values are checked against Qt by the oracle test (RandomSpin).
        let near = |x: Color, y: Color| x.r.abs_diff(y.r) <= 4 && x.g.abs_diff(y.g) <= 4;
        assert!(near(row[0], a), "{:?}", row[0]);
        assert!(near(row[99], a), "{:?}", row[99]);
        let mid = row[50];
        assert!(mid.r > 190 && mid.g > 95, "{mid:?}");
    }
}
