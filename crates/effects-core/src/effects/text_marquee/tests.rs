use crate::color::Color;
use crate::info::BaseField;
use crate::testing::Harness;
use crate::zone::ZoneShape;
use serde_json::json;

const FG: Color = Color::new(255, 0, 0);
const BG: Color = Color::new(0, 0, 255);

fn harness(shape: ZoneShape, settings: &serde_json::Value) -> Harness {
    let mut h = Harness::new("TextMarquee", vec![shape]);
    h.effect.load(settings);
    h.set(BaseField::UserColors, |b| b.user_colors = vec![FG, BG]);
    h
}

/// Row `y` of a matrix zone as `#` (text colour) and `.` (background).
fn row(h: &Harness, width: usize, y: usize) -> String {
    (0..width)
        .map(|x| {
            if h.led(0, y * width + x) == FG {
                '#'
            } else {
                '.'
            }
        })
        .collect()
}

#[test]
fn defaults_and_settings_round_trip() {
    let h = Harness::new("TextMarquee", vec![ZoneShape::matrix(4, 5)]);
    assert_eq!(h.base.speed, 8);
    assert_eq!(
        h.effect.save(),
        json!({"format": "{artist} - {title}  {time}", "direction": 0, "color_mode": 0,
               "gap": 8, "fit": 0, "key_positions": true})
    );
    let mut h = harness(
        ZoneShape::matrix(4, 5),
        // Floats load like nlohmann's int conversion; out-of-range combo indices select none.
        &json!({"format": "x", "direction": 1.0, "color_mode": 7, "gap": 99, "fit": 3,
                "key_positions": false}),
    );
    h.frame();
    assert_eq!(
        h.effect.save(),
        json!({"format": "x", "direction": 1, "color_mode": -1, "gap": 64, "fit": 3,
               "key_positions": false})
    );
}

#[test]
fn matrix_scrolls_left_one_column_per_eight_frames() {
    // "I" is 3 px + 1 spacing, gap 2: a 6 px period.
    let mut h = harness(ZoneShape::matrix(6, 5), &json!({"format": "I", "gap": 2}));
    h.frame();
    assert_eq!(row(&h, 6, 0), "###...");
    assert_eq!(row(&h, 6, 1), ".#....");
    // Speed 8 at 60 FPS: 8/60 px per frame; frame n draws the offset of n - 1 frames, so
    // the shift reaches 1 on the 9th frame.
    h.frames(7);
    assert_eq!(row(&h, 6, 1), ".#....");
    h.frame();
    assert_eq!(row(&h, 6, 0), "##...#");
    assert_eq!(row(&h, 6, 1), "#.....");
    assert_eq!(h.led(0, 3), BG);
}

#[test]
fn right_direction_scrolls_the_other_way() {
    let mut h = harness(
        ZoneShape::matrix(6, 5),
        &json!({"format": "I", "gap": 2, "direction": 1}),
    );
    h.frames(9);
    assert_eq!(row(&h, 6, 0), ".###..");
}

#[test]
fn linear_zones_show_a_band_of_lit_columns() {
    let mut h = harness(ZoneShape::linear(8), &json!({"format": "I.", "gap": 1}));
    h.frame();
    // "I" = cols 0-2, spacing 3, "." = col 4, spacing 5, gap 6.
    let lit: String = (0..8)
        .map(|i| if h.led(0, i) == FG { '#' } else { '.' })
        .collect();
    assert_eq!(lit, "###.#..#");
}

#[test]
fn palette_mode_without_media_uses_colour_one() {
    let mut h = harness(
        ZoneShape::matrix(4, 5),
        &json!({"format": "I", "color_mode": 1}),
    );
    h.frame();
    assert_eq!(h.led(0, 0), FG);
}

#[test]
fn keyboards_place_cells_at_key_positions() {
    // Two staggered rows: the number row starts at 0.5, the Z row at 2.75.
    let number = ["`", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    let bottom = ["Z", "X", "C", "V", "B", "N", "M", ",", ".", "/"];
    let names: Vec<String> = number
        .iter()
        .chain(bottom.iter())
        .map(|k| format!("Key: {k}"))
        .collect();
    let mut shape = ZoneShape::matrix(10, 2);
    shape.led_names = names.into();
    // "|" lights every glyph row (a 2-row zone shows a centred crop), 1 px + spacing, gap 2:
    // lit at mask column 0 of a 4 px period.
    let mut h = harness(shape, &json!({"format": "|", "gap": 2}));
    h.frame();
    let lit = |y: usize| row(&h, 10, y);
    // Number row: floor(x + 0.5) = 1..=10, lit where it is a multiple of 4.
    assert_eq!(lit(0), "...#...#..");
    // Z row: floor(2.75 + col + 0.5) = 3..=12.
    assert_eq!(lit(1), ".#...#...#");
    let mut plain = harness(
        {
            let mut s = ZoneShape::matrix(10, 2);
            s.led_names = (0..20)
                .map(|i| format!("LED {i}"))
                .collect::<Vec<_>>()
                .into();
            s
        },
        &json!({"format": "|", "gap": 2}),
    );
    plain.frame();
    assert_eq!(
        row(&plain, 10, 0),
        "#...#...#.",
        "not a keyboard: the plain grid"
    );
}
