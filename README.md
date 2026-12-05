# openrgb-effects-plugin-rs

The [OpenRGB Effects Plugin](https://gitlab.com/OpenRGBDevelopers/OpenRGBEffectsPlugin) rebuilt in
Rust on [openrgb-plugin-rs](https://github.com/Bluscream/openrgb-plugin-rs): every effect, the
effect tabs, per-device and per-zone selection, patterns, profiles, audio capture, now playing,
screen capture and shaders. It is a drop-in replacement: it registers under the same plugin name, so
profiles, patterns and `EffectSettings.json` written by the C++ plugin load unchanged.

![The Effects tab with Audio Sync running](docs/screenshot.png)

## Status

The reference is the C++ plugin fork `media-and-marquee`. [docs/PARITY.md](docs/PARITY.md) lists
every feature; an item is ticked only once it is implemented and tested, and says how it was
tested:

- **`[c++]`** — the deterministic effects run in an oracle (`tools/oracle`) built from the original
  C++ sources; the Rust ports must produce the same LED colours bit for bit. The audio signal
  processor has its own oracle (`tools/oracle-audio`) comparing the spectra float for float.
- **`[unit]`** — deterministic unit tests (maths, JSON round trips, parsing).
- **`[live]`** — exercised in a separate OpenRGB instance with the built DLL.

At a glance:

| Area | State |
| --- | --- |
| Effects | all 59 registered; 47 match the C++ bit for bit, the rest (random, clock, GIF, text, layers, screen, shaders) unit-tested |
| Audio | capture (WASAPI loopback / inputs), signal processor identical to the C++, per-effect audio dialog |
| Now playing | Windows GSMTC / Linux MPRIS with album-art palette |
| Shaders | Shadertoy-style GLSL over wgpu/naga, multipass, textures, audio; always GLSL 450 |
| UI | effect tabs, device list, patterns, preview, global settings, 18 translations |
| Profiles | C++ profile and settings JSON load unchanged |

[STATUS.md](STATUS.md) is the working checkpoint (what is done, what is next).

## Install

1. Download **[openrgb_effects.dll](https://github.com/Bluscream/openrgb-effects-plugin-rs/releases/latest/download/openrgb_effects.dll)**
   (Windows x64, OpenRGB 1.0 / Qt 6.8) from the
   [latest release](https://github.com/Bluscream/openrgb-effects-plugin-rs/releases/latest).
2. Close OpenRGB, remove the C++ `OpenRGBEffectsPlugin.dll` from the plugins folder
   (`%APPDATA%\OpenRGB\plugins`), copy `openrgb_effects.dll` there and start OpenRGB.

Both plugins use the same name, so only one of them should be installed at a time.

## Build

Requirements: Rust (MSVC toolchain on Windows), Qt 6.8 (the version OpenRGB is built with) and
`QMAKE` pointing at its `qmake`.

```sh
QMAKE=/path/to/Qt/6.8.3/msvc2022_64/bin/qmake cargo build --release
# target/release/openrgb_effects.dll (Windows) or libopenrgb_effects.so (Linux)
```

Gate: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`
(pedantic) and `cargo test --workspace`.

To rerun the oracles, see `tools/oracle/build.cmd` and `tools/oracle-audio/build.cmd` (they need
the C++ plugin sources).

## Layout

| Path | What |
| --- | --- |
| `crates/effects-core` | every effect, colour maths, the engine (threads, zone assignment), settings JSON, audio analysis, i18n — no OpenRGB or Qt |
| `crates/shader-render` | GLSL (Shadertoy-style) rendering for the Shaders effect over wgpu/naga |
| `src/` | the OpenRGB side: tab UI, device list, profiles, SDK packets, audio (cpal), now playing (GSMTC), screen capture (xcap) |
| `tools/oracle*` | C++ comparison harnesses |
| `tools/live` | live-test helpers (SDK client, UI Automation) |

## Differences from the C++ plugin

Behaviour is kept identical where it is observable, including the C++ quirks (documented in the
code where they are reproduced). Known differences:

- Random effects use their own random generator, so random sequences differ from MSVC's `rand()`.
- Audio capture always uses float samples (the Windows code path); on Linux the C++ used OpenAL
  8-bit capture.
- The rectangle selection of Ambient is a window with a screenshot to drag on, not a transparent
  overlay over the screen.
- Now playing reads GSMTC on Windows and MPRIS on Linux (`crates/mpris`, pure-Rust D-Bus via
  zbus; `file://` album art only, remote art URLs are skipped). The Linux backend is
  type-checked for `x86_64-unknown-linux-gnu` but not yet run on a Linux desktop.
- Rust-only addition: "Automatic amplitude" in the audio settings (saved as `auto_amplitude`,
  ignored by the C++ plugin). It slowly follows the overall loudness instead of the fixed
  Amplitude (beats keep their contrast); the Amplitude box then shows the gain in use.
- Rust-only additions to the Effects tab: resizable columns (widths kept as
  `effects_tab_columns` in `EffectSettings.json`); the header foldout shows the current track
  with album art and palette; album colours cross-fade on track changes and can use the
  dominant colour only (`NowPlayingDominantColor`, written only when set).
- Rust-only: "Only album-art colours" for every effect (`OnlyAlbumArtColors`): each LED's output
  colour is moved onto the album palette by hue, brightness kept, cross-fading on track
  changes; colours pass through unchanged while nothing with art plays.

## License

GPL-2.0-or-later, like the C++ plugin it is derived from. `assets/OpenRGBPlugins.ttf` is the
C++ plugin's icon font (`OpenRGBPluginsFont`).
