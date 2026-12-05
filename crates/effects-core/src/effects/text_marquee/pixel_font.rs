//! `PixelFont`: the 5-pixel-high bitmap font and text renderer for LED matrices. The glyphs
//! are copied verbatim from the C++ plugin (original work, GPL-2.0-or-later).
//!
//! Text is walked in UTF-16 code units like `QString`: characters above `~` are reduced to
//! the first unit of their NFKD decomposition (accents stripped), uppercased with a one-to-one
//! mapping like `QChar::toUpper`, and anything without a glyph becomes `?` (a character
//! outside the BMP gives two).

use unicode_normalization::UnicodeNormalization;

/// Glyph height in pixels.
pub const GLYPH_HEIGHT: i32 = 5;
/// Blank column after every glyph.
pub const SPACING: i32 = 1;

/// How glyphs use a height above [`GLYPH_HEIGHT`] (stored in settings: append only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// Fill the height, middle rows repeated
    Stretch = 0,
    /// Centred
    Centre = 1,
    /// At the top
    Top = 2,
    /// At the bottom
    Bottom = 3,
}

impl Fit {
    /// The fit of a combo index (0..=3).
    #[must_use]
    pub fn from_index(i: i64) -> Option<Self> {
        match i {
            0 => Some(Self::Stretch),
            1 => Some(Self::Centre),
            2 => Some(Self::Top),
            3 => Some(Self::Bottom),
            _ => None,
        }
    }
}

/// `'#'` = lit. Every row of a glyph has the same width.
type Glyph = (char, [&'static str; 5]);

static GLYPHS: &[Glyph] = &[
    (' ', ["..", "..", "..", "..", ".."]),
    ('!', ["#", "#", "#", ".", "#"]),
    ('"', ["#.#", "#.#", "...", "...", "..."]),
    ('#', [".#.#.", "#####", ".#.#.", "#####", ".#.#."]),
    ('$', [".##", "#..", ".#.", "..#", "##."]),
    ('%', ["#.#", "..#", ".#.", "#..", "#.#"]),
    ('&', [".#.", "#.#", ".#.", "#.#", ".##"]),
    ('\'', ["#", "#", ".", ".", "."]),
    ('(', [".#", "#.", "#.", "#.", ".#"]),
    (')', ["#.", ".#", ".#", ".#", "#."]),
    ('*', ["#.#", ".#.", "#.#", "...", "..."]),
    ('+', ["...", ".#.", "###", ".#.", "..."]),
    (',', ["..", "..", "..", ".#", "#."]),
    ('-', ["...", "...", "###", "...", "..."]),
    ('.', [".", ".", ".", ".", "#"]),
    ('/', ["..#", "..#", ".#.", "#..", "#.."]),
    ('0', ["###", "#.#", "#.#", "#.#", "###"]),
    ('1', [".#.", "##.", ".#.", ".#.", "###"]),
    ('2', ["##.", "..#", ".#.", "#..", "###"]),
    ('3', ["##.", "..#", ".#.", "..#", "##."]),
    ('4', ["#.#", "#.#", "###", "..#", "..#"]),
    ('5', ["###", "#..", "##.", "..#", "##."]),
    ('6', [".##", "#..", "###", "#.#", "###"]),
    ('7', ["###", "..#", ".#.", ".#.", ".#."]),
    ('8', ["###", "#.#", "###", "#.#", "###"]),
    ('9', ["###", "#.#", "###", "..#", "##."]),
    (':', [".", "#", ".", "#", "."]),
    (';', ["..", ".#", "..", ".#", "#."]),
    ('<', ["..#", ".#.", "#..", ".#.", "..#"]),
    ('=', ["...", "###", "...", "###", "..."]),
    ('>', ["#..", ".#.", "..#", ".#.", "#.."]),
    ('?', ["##.", "..#", ".#.", "...", ".#."]),
    ('@', [".##.", "#..#", "#.##", "#...", ".###"]),
    ('A', [".#.", "#.#", "###", "#.#", "#.#"]),
    ('B', ["##.", "#.#", "##.", "#.#", "##."]),
    ('C', [".##", "#..", "#..", "#..", ".##"]),
    ('D', ["##.", "#.#", "#.#", "#.#", "##."]),
    ('E', ["###", "#..", "##.", "#..", "###"]),
    ('F', ["###", "#..", "##.", "#..", "#.."]),
    ('G', [".##", "#..", "#.#", "#.#", ".##"]),
    ('H', ["#.#", "#.#", "###", "#.#", "#.#"]),
    ('I', ["###", ".#.", ".#.", ".#.", "###"]),
    ('J', ["..#", "..#", "..#", "#.#", ".#."]),
    ('K', ["#.#", "#.#", "##.", "#.#", "#.#"]),
    ('L', ["#..", "#..", "#..", "#..", "###"]),
    ('M', ["#...#", "##.##", "#.#.#", "#...#", "#...#"]),
    ('N', ["#..#", "##.#", "#.##", "#..#", "#..#"]),
    ('O', [".#.", "#.#", "#.#", "#.#", ".#."]),
    ('P', ["##.", "#.#", "##.", "#..", "#.."]),
    ('Q', [".#.", "#.#", "#.#", "##.", ".##"]),
    ('R', ["##.", "#.#", "##.", "#.#", "#.#"]),
    ('S', [".##", "#..", ".#.", "..#", "##."]),
    ('T', ["###", ".#.", ".#.", ".#.", ".#."]),
    ('U', ["#.#", "#.#", "#.#", "#.#", "###"]),
    ('V', ["#.#", "#.#", "#.#", "#.#", ".#."]),
    ('W', ["#...#", "#...#", "#.#.#", "##.##", "#...#"]),
    ('X', ["#.#", "#.#", ".#.", "#.#", "#.#"]),
    ('Y', ["#.#", "#.#", ".#.", ".#.", ".#."]),
    ('Z', ["###", "..#", ".#.", "#..", "###"]),
    ('[', ["##", "#.", "#.", "#.", "##"]),
    ('\\', ["#..", "#..", ".#.", "..#", "..#"]),
    (']', ["##", ".#", ".#", ".#", "##"]),
    ('^', [".#.", "#.#", "...", "...", "..."]),
    ('_', ["...", "...", "...", "...", "###"]),
    ('`', ["#.", ".#", "..", "..", ".."]),
    ('{', [".##", ".#.", "##.", ".#.", ".##"]),
    ('|', ["#", "#", "#", "#", "#"]),
    ('}', ["##.", ".#.", ".##", ".#.", "##."]),
    ('~', ["....", ".#.#", "#.#.", "....", "...."]),
];

fn find(ch: char) -> Option<&'static Glyph> {
    GLYPHS.iter().find(|g| g.0 == ch)
}

fn question() -> &'static Glyph {
    find('?').unwrap_or(&GLYPHS[0])
}

/// `QChar::toUpper`: one-to-one mappings only.
fn to_upper(unit: u16) -> u16 {
    let Some(c) = char::from_u32(u32::from(unit)) else {
        return unit;
    };
    let mut up = c.to_uppercase();
    match (up.next(), up.next()) {
        (Some(u), None) => u16::try_from(u32::from(u)).unwrap_or(unit),
        _ => unit,
    }
}

/// `GlyphFor`: the glyph of one UTF-16 code unit.
fn glyph_for(unit: u16) -> &'static Glyph {
    let mut base = unit;
    if unit > 0x7E
        && let Some(c) = char::from_u32(u32::from(unit))
    {
        // decomposed[0]: the first UTF-16 unit of the NFKD form.
        let decomposed: String = std::iter::once(c).nfkd().collect();
        if let Some(first) = decomposed.encode_utf16().next() {
            base = first;
        }
    }
    let base = to_upper(base);
    if !(0x20..=0x7E).contains(&base) {
        return question();
    }
    find(char::from(u8::try_from(base).unwrap_or(b'?'))).unwrap_or_else(question)
}

fn width_of(g: &Glyph) -> i32 {
    i32::try_from(g.1[0].len()).unwrap_or(0)
}

/// `TextWidth`: pixels including the spacing after every glyph.
#[must_use]
pub fn text_width(text: &str) -> i32 {
    text.encode_utf16()
        .map(|u| width_of(glyph_for(u)) + SPACING)
        .sum()
}

/// A rendered monochrome image (`true` = lit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
    /// Width in pixels
    pub width: i32,
    /// Height in pixels
    pub height: i32,
    /// Row-major pixels
    pub pixels: Vec<bool>,
}

impl Bitmap {
    /// An unlit `width` x `height` image.
    #[must_use]
    pub fn new(width: i32, height: i32) -> Self {
        let n = usize::try_from(width.max(0) * height.max(0)).unwrap_or(0);
        Self {
            width,
            height,
            pixels: vec![false; n],
        }
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        usize::try_from(y * self.width + x).ok()
    }

    /// The pixel at `(x, y)` (unlit outside).
    #[must_use]
    pub fn get(&self, x: i32, y: i32) -> bool {
        self.index(x, y).is_some_and(|i| self.pixels[i])
    }

    /// Lights `(x, y)` (ignored outside, like `QImage::setPixel`).
    pub fn set(&mut self, x: i32, y: i32) {
        if let Some(i) = self.index(x, y) {
            self.pixels[i] = true;
        }
    }
}

/// `Render`: `text` into a `text_width(text)` x `height` image placed per `fit`; `None` (a
/// null `QImage`) when either is not positive. Below the glyph height the glyphs are cropped
/// evenly whatever the fit.
#[must_use]
pub fn render(text: &str, height: i32, fit: Fit) -> Option<Bitmap> {
    let width = text_width(text);
    if width <= 0 || height <= 0 {
        return None;
    }
    let mut image = Bitmap::new(width, height);
    let stretch = fit == Fit::Stretch && height >= GLYPH_HEIGHT;
    let spare = height - GLYPH_HEIGHT;
    // Integer division truncates toward zero, as in C++.
    let top = if spare < 0 || fit == Fit::Centre || fit == Fit::Stretch {
        spare / 2
    } else if fit == Fit::Bottom {
        spare
    } else {
        0
    };
    let mut x0 = 0;
    for unit in text.encode_utf16() {
        let g = glyph_for(unit);
        let w = width_of(g);
        let lines = if stretch { height } else { GLYPH_HEIGHT };
        for line in 0..lines {
            let row = if stretch {
                ((2 * line + 1) * GLYPH_HEIGHT) / (2 * height)
            } else {
                line
            };
            let y = if stretch { line } else { top + line };
            if y < 0 || y >= height {
                continue;
            }
            let bits = g.1[usize::try_from(row).unwrap_or(0)].as_bytes();
            for (col, b) in bits.iter().enumerate() {
                if *b == b'#' {
                    image.set(x0 + i32::try_from(col).unwrap_or(0), y);
                }
            }
        }
        x0 += w + SPACING;
    }
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(b: &Bitmap) -> Vec<String> {
        (0..b.height)
            .map(|y| {
                (0..b.width)
                    .map(|x| if b.get(x, y) { '#' } else { '.' })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn widths() {
        assert_eq!(text_width(""), 0);
        assert_eq!(text_width("A"), 4);
        assert_eq!(text_width("AB"), 8);
        assert_eq!(text_width(" "), 3);
        assert_eq!(text_width("M"), 6);
    }

    #[test]
    fn renders_a() {
        let img = render("A", 5, Fit::Stretch).unwrap();
        assert_eq!((img.width, img.height), (4, 5));
        assert_eq!(rows(&img), [".#..", "#.#.", "###.", "#.#.", "#.#."]);
    }

    #[test]
    fn stretches_to_six_and_seven_rows() {
        let six = render("HI", 6, Fit::Stretch).unwrap();
        assert_eq!(
            rows(&six),
            [
                "#.#.###.", "#.#..#..", "###..#..", "###..#..", "#.#..#..", "#.#.###."
            ]
        );
        let seven = render("HI", 7, Fit::Stretch).unwrap();
        assert_eq!(
            rows(&seven),
            [
                "#.#.###.", "#.#..#..", "#.#..#..", "###..#..", "#.#..#..", "#.#..#..", "#.#.###."
            ]
        );
    }

    #[test]
    fn fit_places_glyphs() {
        let (i0, i1, e) = ("###.", ".#..", "....");
        assert_eq!(
            rows(&render("I", 7, Fit::Centre).unwrap()),
            [e, i0, i1, i1, i1, i0, e]
        );
        assert_eq!(
            rows(&render("I", 6, Fit::Top).unwrap()),
            [i0, i1, i1, i1, i0, e]
        );
        assert_eq!(
            rows(&render("I", 6, Fit::Bottom).unwrap()),
            [e, i0, i1, i1, i1, i0]
        );
        assert_eq!(render("1", 3, Fit::Bottom), render("1", 3, Fit::Stretch));
    }

    #[test]
    fn case_accents_and_unknown() {
        assert_eq!(
            render("abc", 6, Fit::Stretch),
            render("ABC", 6, Fit::Stretch)
        );
        assert_eq!(
            render("\u{e9}", 5, Fit::Stretch),
            render("E", 5, Fit::Stretch)
        );
        assert_eq!(
            render("\u{20ac}", 5, Fit::Stretch),
            render("?", 5, Fit::Stretch)
        );
        // Outside the BMP: two surrogate units, two question marks.
        assert_eq!(text_width("\u{1F600}"), 2 * text_width("?"));
        // Dotless i uppercases to I, like QChar::toUpper.
        assert_eq!(
            render("\u{131}", 5, Fit::Stretch),
            render("I", 5, Fit::Stretch)
        );
    }

    #[test]
    fn crops_short_matrices() {
        let img = render("1", 3, Fit::Stretch).unwrap();
        assert_eq!((img.width, img.height), (4, 3));
        assert_eq!(rows(&img), ["##..", ".#..", ".#.."]);
        assert!(render("", 5, Fit::Stretch).is_none());
    }
}
