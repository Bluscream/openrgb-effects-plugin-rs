# Status (checkpoint)

**Objective:** rebuild the C++ OpenRGB Effects plugin (fork `media-and-marquee`, `C:\orgb-effects`)
100% in Rust with full parity. Checklist: [docs/PARITY.md](docs/PARITY.md).

## Done

- SDK `openrgb-plugin-rs` ABI 3 (pushed, `f3ec88d`): controller zones/segments/matrix maps/modes/
  LED names, per-LED writes, update, mode switch, colour readback, config dir, settings keys,
  profiles, profile hooks, SDK commands, tray menu, settings-changed hook, windows, canvas images,
  file dialog, clipboard, URLs; new widgets (panel, scroll, slider, float, combo, colour, colour
  list, text area with highlighting, tabs with tab headers, searchable menu, canvas with mouse,
  list, toggle, range) with live "changed" events. Gate green (fmt, clippy pedantic, tests, doc).
- Repo scaffold, `docs/PARITY.md` inventory.
- `effects-core`: colour maths (exact ports of hsv.cpp/ColorUtils), zones, effect trait, registry,
  test harness, C++-semantics helpers.
- Effects ported (10): Breathing, BreathingCircle, Comet, Fill, GradientWave, Marquee, MotionPoint,
  MovingPanes, RainbowWave, RotatingRainbow.
- C++ oracle (`tools/oracle`): builds the original effects with Qt/MSVC, runs fixed cases, and
  `crates/effects-core/tests/oracle.rs` compares the Rust output LED by LED — all 13 cases match
  exactly.

## Next

1. Port the remaining deterministic effects in batches, adding oracle cases for each.
2. Engine (instances, threads, assignment/remap, zone matching) and the plugin UI.
3. Audio, now playing, ambient, shaders, i18n; live tests; README; releases.

## Notes / findings

- C++ arithmetic quirks reproduced: unsigned hue wrap (`-10 -> 246`), float/double mixing in
  time accumulators, `std::modf(float)` on double time, uninitialised RotatingRainbow cos/sin
  (compared from frame 2).
- The effect page clamps speed/slider2 into the slider range (BreathingCircle speed 1 -> 10);
  `Base::clamp_to` reproduces that.
- Plugin name/description equal the C++ plugin's so OpenRGB hands it the C++ profiles' data.

## Blockers

None.
