# Status (checkpoint)

**Objective:** rebuild the C++ OpenRGB Effects plugin (fork `media-and-marquee`, `C:\orgb-effects`)
100% in Rust with full parity. Checklist with test evidence: [docs/PARITY.md](docs/PARITY.md).

## Done

- SDK `openrgb-plugin-rs` C ABI 3 (pushed): controller access, profiles, SDK commands, tray,
  windows, canvases, file dialogs and the widget set this plugin needs; sibling plugins updated.
- All 59 effects registered with the C++ class names and categories.
- 47 effects compared LED for LED with the C++ oracle (incl. the 8 audio effects on generated
  capture windows); the audio signal processor compared float for float (`tools/oracle-audio`).
- Random/time/platform effects unit-tested: MotionPoints, Clock, Bloom, Bubbles, Lightning,
  Mosaic, Rain, SparkleFade, StarryNight, GifPlayer, TextMarquee, Layers, Ambient, Shaders.
- Platform services: cpal audio (WASAPI loopback), GSMTC now playing with album-art palette,
  xcap screen capture, wgpu/naga GLSL rendering.
- Live tests in a separate instance: plugin load (59 effects), profile load over the SDK, tabs,
  device selection, sliders, audio capture + spectrum, audio dialog, Shaders editor + GPU render,
  Layers profile, en_GB translation.

## Known gaps

- Linux: MPRIS backend written and type-checked (`cargo check -p openrgb-effects-mpris --target
  x86_64-unknown-linux-gnu`), not run; the whole plugin does not cross-check from Windows
  (khronos-egl needs a Linux pkg-config sysroot). Remote (http) album art is skipped.
- UI now mirrors the C++ layouts; preview window not checked live.
- Shaders always compile as GLSL 450; editor styles and texture previews missing.
- Ambient's rectangle selection is a window, not a screen overlay; no Wayland restore token.
- Canvases keep aspect ratio; some dialogs (patterns, global settings, preview window, tray)
  implemented but not exercised live.

## Next

1. Live-exercise the remaining dialogs once interactive input is available.
2. Run MPRIS on a Linux desktop; GLSL version handling.
3. v1.0.0 when the gaps above are closed.
