//! The shaders bundled with the C++ plugin (`:/shaders` resources), byte for byte.

/// (file name, source) of every bundled shader.
pub static EMBEDDED: &[(&str, &str)] = &[
    (
        "audio-example-1.fs",
        include_str!("../../../shaders/audio-example-1.fs"),
    ),
    (
        "audio-idle-crazylines.fs",
        include_str!("../../../shaders/audio-idle-crazylines.fs"),
    ),
    (
        "audio-idle-bubbles.fs",
        include_str!("../../../shaders/audio-idle-bubbles.fs"),
    ),
    (
        "audio-example-9.fs",
        include_str!("../../../shaders/audio-example-9.fs"),
    ),
    (
        "audio-example-8.fs",
        include_str!("../../../shaders/audio-example-8.fs"),
    ),
    (
        "audio-example-7.fs",
        include_str!("../../../shaders/audio-example-7.fs"),
    ),
    (
        "audio-example-6.fs",
        include_str!("../../../shaders/audio-example-6.fs"),
    ),
    (
        "audio-example-5.fs",
        include_str!("../../../shaders/audio-example-5.fs"),
    ),
    (
        "audio-example-3.fs",
        include_str!("../../../shaders/audio-example-3.fs"),
    ),
    (
        "audio-example-2.fs",
        include_str!("../../../shaders/audio-example-2.fs"),
    ),
    (
        "audio-example-13.fs",
        include_str!("../../../shaders/audio-example-13.fs"),
    ),
    (
        "audio-example-12.fs",
        include_str!("../../../shaders/audio-example-12.fs"),
    ),
    (
        "audio-example-11.fs",
        include_str!("../../../shaders/audio-example-11.fs"),
    ),
    (
        "audio-example-10.fs",
        include_str!("../../../shaders/audio-example-10.fs"),
    ),
    (
        "audio-example-4.fs",
        include_str!("../../../shaders/audio-example-4.fs"),
    ),
    ("bubbles.fs", include_str!("../../../shaders/bubbles.fs")),
    (
        "bubble-gum.fs",
        include_str!("../../../shaders/bubble-gum.fs"),
    ),
    ("beam.fs", include_str!("../../../shaders/beam.fs")),
    ("beach.fs", include_str!("../../../shaders/beach.fs")),
    ("beams.fs", include_str!("../../../shaders/beams.fs")),
    (
        "cartoon-waves.fs",
        include_str!("../../../shaders/cartoon-waves.fs"),
    ),
    (
        "circle-pulse.fs",
        include_str!("../../../shaders/circle-pulse.fs"),
    ),
    (
        "color-alternalte.fs",
        include_str!("../../../shaders/color-alternalte.fs"),
    ),
    (
        "color-fader.fs",
        include_str!("../../../shaders/color-fader.fs"),
    ),
    (
        "colored-waves.fs",
        include_str!("../../../shaders/colored-waves.fs"),
    ),
    (
        "crazy-lines.fs",
        include_str!("../../../shaders/crazy-lines.fs"),
    ),
    ("crosses.fs", include_str!("../../../shaders/crosses.fs")),
    (
        "custom-sine.fs",
        include_str!("../../../shaders/custom-sine.fs"),
    ),
    ("custom.fs", include_str!("../../../shaders/custom.fs")),
    (
        "distorded-mosaic.fs",
        include_str!("../../../shaders/distorded-mosaic.fs"),
    ),
    (
        "double-wave.fs",
        include_str!("../../../shaders/double-wave.fs"),
    ),
    ("flow.fs", include_str!("../../../shaders/flow.fs")),
    (
        "fireworks.fs",
        include_str!("../../../shaders/fireworks.fs"),
    ),
    ("fire.fs", include_str!("../../../shaders/fire.fs")),
    (
        "fill-and-drain.fs",
        include_str!("../../../shaders/fill-and-drain.fs"),
    ),
    ("fabled.fs", include_str!("../../../shaders/fabled.fs")),
    (
        "grid-runner.fs",
        include_str!("../../../shaders/grid-runner.fs"),
    ),
    ("grid.fs", include_str!("../../../shaders/grid.fs")),
    (
        "hypno-swirl.fs",
        include_str!("../../../shaders/hypno-swirl.fs"),
    ),
    (
        "hypnotoad.fs",
        include_str!("../../../shaders/hypnotoad.fs"),
    ),
    (
        "in-out-circles.fs",
        include_str!("../../../shaders/in-out-circles.fs"),
    ),
    (
        "moving-tiles.fs",
        include_str!("../../../shaders/moving-tiles.fs"),
    ),
    (
        "moving-bands.fs",
        include_str!("../../../shaders/moving-bands.fs"),
    ),
    (
        "moving-ball.fs",
        include_str!("../../../shaders/moving-ball.fs"),
    ),
    (
        "marquee-stagger.fs",
        include_str!("../../../shaders/marquee-stagger.fs"),
    ),
    ("neon.fs", include_str!("../../../shaders/neon.fs")),
    ("polar.fs", include_str!("../../../shaders/polar.fs")),
    ("pulses.fs", include_str!("../../../shaders/pulses.fs")),
    (
        "rotating-triangle.fs",
        include_str!("../../../shaders/rotating-triangle.fs"),
    ),
    (
        "rotating-spiral.fs",
        include_str!("../../../shaders/rotating-spiral.fs"),
    ),
    (
        "rotating-colors.fs",
        include_str!("../../../shaders/rotating-colors.fs"),
    ),
    (
        "rotating-borders.fs",
        include_str!("../../../shaders/rotating-borders.fs"),
    ),
    (
        "rainbow-sine.fs",
        include_str!("../../../shaders/rainbow-sine.fs"),
    ),
    ("rainbow.fs", include_str!("../../../shaders/rainbow.fs")),
    (
        "rainbow-explosion.fs",
        include_str!("../../../shaders/rainbow-explosion.fs"),
    ),
    (
        "rainbow-2.fs",
        include_str!("../../../shaders/rainbow-2.fs"),
    ),
    (
        "raster-bars.fs",
        include_str!("../../../shaders/raster-bars.fs"),
    ),
    ("sea-sun.fs", include_str!("../../../shaders/sea-sun.fs")),
    ("shine.fs", include_str!("../../../shaders/shine.fs")),
    ("sin-bars.fs", include_str!("../../../shaders/sin-bars.fs")),
    ("squid.fs", include_str!("../../../shaders/squid.fs")),
    ("stars.fs", include_str!("../../../shaders/stars.fs")),
    ("sunset.fs", include_str!("../../../shaders/sunset.fs")),
    (
        "supershapes.fs",
        include_str!("../../../shaders/supershapes.fs"),
    ),
    (
        "wavy-rainbow.fs",
        include_str!("../../../shaders/wavy-rainbow.fs"),
    ),
    ("watery.fs", include_str!("../../../shaders/watery.fs")),
    ("wobble.fs", include_str!("../../../shaders/wobble.fs")),
];
