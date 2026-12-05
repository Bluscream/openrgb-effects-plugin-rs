# Status (checkpoint)

**Objective:** rebuild the C++ OpenRGB Effects plugin (fork `media-and-marquee`, `C:\orgb-effects`)
100% in Rust with full parity. Checklist: [docs/PARITY.md](docs/PARITY.md).

## Done

- SDK `openrgb-plugin-rs` ABI 3 (pushed, `f10465f`): controller zones/segments/matrix maps/modes/
  LED names, per-LED writes, update, mode switch, colour readback, config dir, settings keys,
  profiles, profile hooks, SDK commands, tray menu, settings-changed hook, windows, canvas images,
  file dialog, clipboard, URLs; widgets (panel with row labels, scroll, slider, float, combo,
  colour, colour list, text area with highlighting, tabs with tab headers and positions,
  searchable menu, canvas with mouse, list, toggle, tool button, range) with live "changed"
  events; item ids are Qt object names (UI Automation ids). Gate green.
- `effects-core`: colour maths (exact ports of hsv.cpp/ColorUtils), zones, effect trait, registry,
  test harness, C++-semantics helpers, Qt gradient tables, settings JSON, i18n (.ts files).
- Engine: instances, per-effect frame threads, exclusive zone assignment, remap on device
  changes with saved descriptors (HID/I2C matching rules), preview zones, profile JSON (v2).
- Plugin UI: west effect tabs with headers (rename/start/stop/close), effect page (speed,
  slider2, brightness, temperature, tint, FPS, random/only-first, user colours, patterns,
  preview), device list with per-zone selection/reverse/brightness, global settings, audio
  settings dialog, tray menu, SDK packets (effect list, start/stop by name), profile load/save
  hooks, legacy profile migration.
- Effects ported (30): Breathing, BreathingCircle, Comet, Fill, GradientWave, Marquee,
  MotionPoint, MovingPanes, RainbowWave, RotatingRainbow, SpectrumCycling, Swap, Visor, ZigZag,
  Spiral, Policing, RandomMarquee, RandomSpin, CustomMarquee, DoubleRotatingRainbow, ColorWheel,
  RadialRainbow, Sequence, MotionPoints, Stack, Wavy, SwirlCircles, CrossingBeams, RotatingBeam,
  Clock.
- C++ oracle (`tools/oracle`): builds the original effects, runs fixed cases; the Rust output
  matches LED by LED for all deterministic effects ported so far.
- Live smoke test (own OpenRGB instance with `--config`): plugin loads, tabs render, a profile
  loaded over the SDK creates the tabs, Rainbow Wave drives a device, SDK start/stop work,
  UI Automation select-all/slider edits work, en_GB translation applies.

## Next

1. Port the remaining effects (Bloom … Sunrise, TextMarquee, Ambient, Shaders, audio effects)
   with oracle cases.
2. Audio capture/FFT service, media (GSMTC) service, palette extraction.
3. README with parity + screenshot, workflow (dispatch only), releases.

## Notes / findings

- C++ arithmetic quirks reproduced: unsigned hue wrap (`-10 -> 246`), float/double mixing in
  time accumulators, `std::modf(float)` on double time, uninitialised RotatingRainbow cos/sin
  (compared from frame 2).
- The effect page clamps speed/slider2 into the slider range (BreathingCircle speed 1 -> 10);
  `Base::clamp_to` reproduces that.
- Plugin name/description equal the C++ plugin's so OpenRGB hands it the C++ profiles' data.
- `OpenRGB.exe --server` alone runs headless; live tests use `--gui --server --server-port 6743`.
  Synthetic mouse input is unavailable in this session; UI Automation drives the widgets.
- The SDK "save profile" packet does not write a file in the installed OpenRGB version.

## Blockers

None.
