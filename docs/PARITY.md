# Parity checklist

Reference: the C++ OpenRGB Effects Plugin fork, branch `media-and-marquee`
(GitLab `Bluscream/OpenRGBEffectsPlugin`, commit `e13652b`).

An item is ticked only when it is implemented **and** tested. The marker after each item says how:

- `[c++]` output compared against the C++ implementation on the same inputs (`tools/oracle`,
  `tools/oracle-audio`) — LED colours / spectra must match bit for bit
- `[unit]` deterministic unit tests (effect maths, JSON round trips, parsing)
- `[live]` exercised in a separate OpenRGB 1.0 instance (`--config` copy) with the built DLL

Unticked items are implemented unless they say "not implemented", but lack a test of that kind.
Live tests drive the UI through UI Automation and the SDK server; mouse/keyboard input was not
available, so drag-and-drop and some dialogs were not exercised.

## 1. Plugin shell

- [x] Top-level tab labelled "Effects"; name, description, version, URL and icon in OpenRGB's plugin list `[live]`
- [x] Plugin SDK protocol version 2 advertised `[live]` (plugin list over the SDK)
- [ ] Tray menu "Effects" with "Start All Effects" / "Stop All Effects" (implemented, not exercised)
- [x] SDK network commands: `REQUEST_EFFECT_LIST` (0), `START_EFFECT` (20), `STOP_EFFECT` (21), same byte layout `[unit]` `[live]`
- [x] Unload stops every effect `[live]` (instance shutdown with running effects)

## 2. Effect list and tabs

- [ ] "Effects..." menu with one submenu per category, effects sorted by name (implemented; registry categories `[unit]` against the C++ list)
- [ ] Search field in the menu filtering effects by name (implemented, not exercised)
- [ ] "Settings" entry opening the global settings dialog (implemented, not exercised)
- [ ] Start/stop-all button (implemented; start/stop by name exercised over the SDK instead)
- [x] Placeholder tab `[live]`
- [x] One tab per effect instance (several instances of the same effect allowed) `[live]`
- [x] Tab header: start/stop button, name, rename, close `[live]` (display; rename/close via UI not exercised)
- [x] New effect defaults from global settings `[unit]`

## 3. Effect page (common controls)

- [x] Effect name and expandable description `[live]`
- [x] Uptime and draw time label, refreshed every second while running `[unit]` `[live]`
- [x] Speed slider (only when MinSpeed < MaxSpeed), range per effect `[live]` `[c++]` (clamping)
- [x] Second slider with per-effect name and range `[live]`
- [x] Brightness, Temperature, Tint, FPS `[live]` `[c++]` (adjustment maths)
- [x] User colour pickers, Random, "First color" `[live]` `[c++]`
- [ ] "Use now-playing colours" (implemented; palette `[unit]`, track-change path not exercised live)
- [x] Effect-specific settings area `[live]`
- [ ] Patterns menu: save / load / edit / open folder (implemented; file format `[unit]`, dialogs not exercised)
- [x] Pattern files in `<config>/plugins/settings/effect-patterns/<EffectClassName>/<name>`, JSON indented by 4 `[unit]`
- [ ] Live preview window (implemented, not exercised in this round)

## 4. Devices

- [x] Device list grouped by controller, zones listed when a controller has more than one zone `[live]`
- [ ] Segmented zones split into one entry per segment (implemented; no segmented test device)
- [x] Per device / per zone enable and reverse toggles `[live]`; brightness sliders (implemented)
- [x] "Select all" `[live]`; "Reverse all", "Toggle brightness sliders" (implemented)
- [ ] Warning icon / hide devices without Direct mode (implemented; no such test device)
- [x] Device controls follow the current tab `[live]`
- [x] Assigning zones removes them from every other effect and switches controllers to Direct `[unit]`
- [x] Reverse and per-zone brightness applied when writing; adjustment identical to `ColorUtils::apply_adjustments` `[c++]` `[unit]`
- [x] Controller list refresh remaps assignments, keeps unresolved descriptors, rebinds them `[unit]`
- [x] Zone matching rules (HID prefix, I2C address, exact location; name/serial/... equal; claimed once) `[unit]`

## 5. Persistence

- [ ] Profile save (`OnProfileSave`) (implemented; JSON `[unit]`; OpenRGB 1.0's SDK save does not write files, so not exercised live)
- [x] Profile load (`OnProfileLoad`): version check, effects recreated, zones matched, SelectAll, AutoStart `[live]` `[unit]`
- [x] Existing C++ profile JSON loads (C++-shaped profiles, custom settings with C++ keys) `[live]` `[unit]`
- [x] Legacy profile migration `[unit]`
- [x] Global settings in `EffectSettings.json`, key for key `[unit]`

## 6. Global settings dialog

- [ ] Effects defaults, devices, ambient FPS, audio settings, startup timeout; saved on close (implemented, dialog not exercised)

## 7. Audio

- [x] Device list: Windows render endpoints as "<name> (Loopback)" followed by capture endpoints `[live]` (Linux: cpal capture devices, untested)
- [x] Shared capture per device, started on first client, stopped with the last one `[unit]` `[live]`
- [x] 512-sample window, 4:1 averaging and doubling as in `AudioManager` `[unit]`
- [x] Signal processor identical to `AudioSignalProcessor` `[c++]` (11 cases, every window/averaging mode, EQ, normalisation)
- [x] Audio settings dialog (device, amplitude, averaging, window, decay, filter, normalisation, EQ, Reset EQ, Restore default) `[unit]` `[live]`

## 8. Now playing

- [ ] Windows GSMTC (title, artist, album, playing, thumbnail) (implemented, not verified live)
- [ ] Linux MPRIS (implemented in `crates/mpris`: player choice, metadata, `file://` art `[unit]`; D-Bus part type-checked for Linux, not run)
- [ ] 1 s poll, art on track change or while missing, TrackChanged published (implemented)
- [x] Palette: median cut on 64x64 sample, 2x boxes, merge within distance 24, vibrant colour first `[unit]` (ties may split differently from `std::nth_element`)
- [x] Placeholder formatting `{title} {artist} {album} {time}`, escapes, separator tidying `[unit]` (the C++ `tst_nowplaying` cases)

## 9. Effects

All 59 C++ effects are registered under the same class names; `tests/registry.rs` checks names
and categories against the C++ list.

### Compared with the C++ (`[c++]`)

- [x] Breathing, BreathingCircle, Comet, Fill, GradientWave, Marquee, MotionPoint, MovingPanes, RainbowWave, RotatingRainbow
- [x] SpectrumCycling, Swap, Visor, ZigZag, Spiral, Policing, RandomMarquee, RandomSpin, CustomMarquee
- [x] DoubleRotatingRainbow, ColorWheel, RadialRainbow, Sequence, Stack, Wavy, SwirlCircles, CrossingBeams, RotatingBeam
- [x] Sunrise, SmoothBlink, CustomBlink, CustomGradientWave, FractalMotion, Hypnotoad, NoiseMap, Mask, BouncingBall
- [x] AudioVUMeter, AudioStar, AudioSine, AudioParty, AudioSync, AudioBubbles, AudioVisualizer, SwirlCirclesAudio (generated capture windows)

### Unit-tested (random, time or platform input)

- [x] MotionPoints, Clock `[unit]`
- [x] Bloom, Bubbles, Lightning, Mosaic, Rain, SparkleFade, StarryNight `[unit]`
- [x] GifPlayer `[unit]` (always loops; 0 ms frames skipped)
- [x] TextMarquee `[unit]` (font, key geometry and format cases from the C++ tests)
- [x] Layers `[unit]` (every blend mode, groups, C++-shaped JSON, UI routing) `[live]` (profile load)
- [x] Ambient `[unit]` (crop, downscale, average, smoothing); capture through xcap; selection is a window with a screenshot instead of a screen overlay
- [x] Shaders `[unit]` (all 67 bundled shaders validate) `[live]` (GPU render, editor, apply); always compiled as GLSL 450

### Known UI differences

- Layout follows the C++ .ui files (framed header, common and effect frames, C++ icon font,
  control order per effect, single two-handle range slider) `[live]` (Effects tab, Audio Party,
  audio settings); the preview window layout was not exercised live.
- Rust-only: "Automatic amplitude" in the audio settings `[unit]` `[live]`.
- Custom Blink reorders patterns with buttons instead of drag and drop.
- Layer settings windows have no patterns menu or description.

## 10. Internationalisation

- [x] UI strings translated from the C++ `.ts` files (18 languages) `[unit]` `[live]` (en_GB)
- [x] Language from OpenRGB's `UserInterface.language`, falling back to the system locale `[live]`
