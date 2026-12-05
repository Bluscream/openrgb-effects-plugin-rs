//! `KeyGeometry`: physical horizontal key positions for keyboard matrix maps. Matrix maps are
//! plain grids but key rows are staggered, so text drawn on the grid looks slanted; these
//! place every cell at its real position, from the LED names.

use std::collections::HashMap;
use std::sync::LazyLock;

/// Fewer recognised keys than this: not a keyboard, use the plain grid.
pub const MIN_KNOWN_KEYS: usize = 10;

/// Max distance (key widths) of a key from its row's median offset before it counts as
/// misplaced.
const OUTLIER: f32 = 1.5;

/// Standard full-size (ANSI/ISO) layout, key centres in key widths from the left of Esc.
static TABLE: LazyLock<HashMap<String, f32>> = LazyLock::new(|| {
    let mut t = HashMap::new();
    let mut set = |name: &str, x: f32| {
        t.insert(format!("Key: {name}"), x);
    };
    let row = |set: &mut dyn FnMut(&str, f32), keys: &[&str], first: f32| {
        for (i, k) in keys.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)] // short rows
            set(k, first + i as f32);
        }
    };
    // function row
    set("Escape", 0.5);
    row(&mut set, &["F1", "F2", "F3", "F4"], 2.5);
    row(&mut set, &["F5", "F6", "F7", "F8"], 7.0);
    row(&mut set, &["F9", "F10", "F11", "F12"], 11.5);
    row(
        &mut set,
        &["Print Screen", "Scroll Lock", "Pause/Break"],
        15.75,
    );
    // number row
    row(
        &mut set,
        &[
            "`", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "=",
        ],
        0.5,
    );
    set("+", 12.5);
    set("Backspace", 14.0);
    // top letter row
    set("Tab", 0.75);
    row(
        &mut set,
        &["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P", "[", "]"],
        2.0,
    );
    set("\\", 14.25);
    set("\\ (ANSI)", 14.25);
    // home row
    set("Caps Lock", 0.875);
    row(
        &mut set,
        &["A", "S", "D", "F", "G", "H", "J", "K", "L", ";", "'", "#"],
        2.25,
    );
    set("Enter", 14.125);
    set("Enter (ISO)", 14.375);
    // bottom letter row (ISO \ between Shift and Z)
    set("\\ (ISO)", 1.75);
    row(
        &mut set,
        &["Z", "X", "C", "V", "B", "N", "M", ",", ".", "/"],
        2.75,
    );
    set("Right Shift", 13.625);
    // modifier row
    set("Left Control", 0.625);
    set("Left Windows", 1.875);
    set("Left Alt", 3.125);
    set("Space", 6.875);
    set("Right Alt", 10.625);
    set("Right Control", 14.375);
    // navigation block
    row(&mut set, &["Insert", "Home", "Page Up"], 15.75);
    row(&mut set, &["Delete", "End", "Page Down"], 15.75);
    set("Up Arrow", 16.75);
    row(
        &mut set,
        &["Left Arrow", "Down Arrow", "Right Arrow"],
        15.75,
    );
    // number pad
    row(
        &mut set,
        &["Num Lock", "Number Pad /", "Number Pad *", "Number Pad -"],
        19.0,
    );
    row(
        &mut set,
        &[
            "Number Pad 7",
            "Number Pad 8",
            "Number Pad 9",
            "Number Pad +",
        ],
        19.0,
    );
    row(
        &mut set,
        &["Number Pad 4", "Number Pad 5", "Number Pad 6"],
        19.0,
    );
    row(
        &mut set,
        &[
            "Number Pad 1",
            "Number Pad 2",
            "Number Pad 3",
            "Number Pad Enter",
        ],
        19.0,
    );
    set("Number Pad 0", 19.5);
    set("Number Pad .", 21.0);
    t
});

/// `KeyX`: centre of a key (OpenRGB LED name, e.g. `"Key: Q"`), negative when unknown.
#[must_use]
pub fn key_x(name: &str) -> f32 {
    TABLE.get(name).copied().unwrap_or(-1.0)
}

fn median(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        // (a + b) / 2.0f: one rounding of the exact midpoint either way.
        f32::midpoint(values[n / 2 - 1], values[n / 2])
    }
}

#[derive(Debug, Clone, Copy)]
struct Point {
    col: i32,
    x: f32,
}

/// `FillRow`: known points as they are, cells between two known points linearly, cells
/// outside them one key per column from the nearest one, rows without points at
/// `col + fallback`.
#[allow(clippy::cast_precision_loss)] // column indices
fn fill_row(known: &[Point], cols: i32, fallback: f32, out: &mut [f32]) {
    for col in 0..cols {
        let mut left: Option<&Point> = None;
        let mut right: Option<&Point> = None;
        for p in known {
            if p.col <= col && left.is_none_or(|l| p.col > l.col) {
                left = Some(p);
            }
            if p.col >= col && right.is_none_or(|r| p.col < r.col) {
                right = Some(p);
            }
        }
        let value = match (left, right) {
            (Some(l), Some(r)) if l.col != r.col => {
                let t = (col - l.col) as f32 / (r.col - l.col) as f32;
                l.x + t * (r.x - l.x)
            }
            (Some(l), _) => l.x + (col - l.col) as f32,
            (None, Some(r)) => r.x - (r.col - col) as f32,
            (None, None) => col as f32 + fallback,
        };
        out[usize::try_from(col).unwrap_or(0)] = value;
    }
}

/// `Columns`: the horizontal position of every cell of a `rows` x `cols` map (row-major names,
/// empty = no LED); empty when fewer than [`MIN_KNOWN_KEYS`] keys are recognised. Keys far off
/// their row's typical offset (QWERTZ Y/Z) count as unknown.
#[must_use]
#[allow(clippy::cast_precision_loss)] // column indices
pub fn columns(names: &[String], rows: i32, cols: i32) -> Vec<f32> {
    if rows <= 0
        || cols <= 0
        || i64::try_from(names.len()).ok() != Some(i64::from(rows) * i64::from(cols))
    {
        return Vec::new();
    }
    let width = usize::try_from(cols).unwrap_or(0);
    let mut known: Vec<Vec<Point>> = vec![Vec::new(); usize::try_from(rows).unwrap_or(0)];
    let mut all_offsets = Vec::new();
    for (row, row_names) in names.chunks(width).enumerate() {
        let points: Vec<Point> = (0..cols)
            .zip(row_names)
            .map(|(col, n)| Point { col, x: key_x(n) })
            .filter(|p| p.x >= 0.0)
            .collect();
        if points.is_empty() {
            continue;
        }
        let m = median(points.iter().map(|p| p.x - p.col as f32).collect());
        for p in points {
            if (p.x - p.col as f32 - m).abs() <= OUTLIER {
                known[row].push(p);
                all_offsets.push(p.x - p.col as f32);
            }
        }
    }
    if all_offsets.len() < MIN_KNOWN_KEYS {
        return Vec::new();
    }
    let fallback = median(all_offsets);
    let mut result = vec![0.0f32; names.len()];
    for (row, out) in result.chunks_mut(width).enumerate() {
        fill_row(&known[row], cols, fallback, out);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::float_cmp)] // exact table values, as the C++ test compares them
    fn staggers_rows() {
        let number = ["`", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
        let top = ["Tab", "Q", "W", "E", "R", "T", "Z", "U", "I", "O", "P"];
        let home = ["Caps Lock", "A", "S", "D", "F", "G", "H", "J", "K", "L", ""];
        let names: Vec<String> = [number, top, home]
            .iter()
            .flatten()
            .map(|k| {
                if k.is_empty() {
                    String::new()
                } else {
                    format!("Key: {k}")
                }
            })
            .collect();
        let x = columns(&names, 3, 11);
        assert_eq!(x.len(), 33);
        assert_eq!(x[1], 1.5);
        assert_eq!(x[11 + 1], 2.0);
        assert_eq!(x[22 + 1], 2.25);
        assert_eq!(x[11 + 6], 7.0, "QWERTZ Z in the Y position is interpolated");
        assert_eq!(
            x[22 + 10],
            11.25,
            "empty cell after L continues one key per column"
        );
    }

    #[test]
    #[allow(clippy::float_cmp)]
    fn needs_a_keyboard() {
        let names: Vec<String> = ["LED 1", "LED 2", "Key: Q", ""].map(String::from).to_vec();
        assert_eq!(columns(&names, 2, 2), Vec::<f32>::new());
        assert_eq!(columns(&names, 3, 3), Vec::<f32>::new(), "size mismatch");
        assert_eq!(key_x("Key: Escape"), 0.5);
        assert!(key_x("Key: Nonsense") < 0.0);
    }
}
