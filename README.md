<p align="center"><img src="docs/banner.png" alt="openrgb-effects-plugin-rs" width="100%"></p>

<p align="center">
  <a href="https://github.com/Bluscream/openrgb-effects-plugin-rs/releases/latest"><img src="https://img.shields.io/github/v/release/Bluscream/openrgb-effects-plugin-rs" alt="Latest release"></a>
  <a href="https://github.com/Bluscream/openrgb-effects-plugin-rs/releases"><img src="https://img.shields.io/github/downloads/Bluscream/openrgb-effects-plugin-rs/total" alt="Downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/Bluscream/openrgb-effects-plugin-rs" alt="Licence"></a>
  <a href="https://github.com/Bluscream/openrgb-effects-plugin-rs/commits/main"><img src="https://img.shields.io/github/last-commit/Bluscream/openrgb-effects-plugin-rs" alt="Last commit"></a>
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/Rust-2024_edition-CE422B?logo=rust" alt="Rust"></a>
  <a href="https://openrgb.org"><img src="https://img.shields.io/badge/OpenRGB_plugin_API-5-5B2C83" alt="OpenRGB plugin API 5"></a>
  <a href="#install"><img src="https://img.shields.io/badge/platform-Windows_x64_(Linux_pending)-0078D6" alt="Platform: Windows x64, Linux pending"></a>
</p>

# openrgb-effects-plugin-rs

The [OpenRGB Effects Plugin](https://gitlab.com/OpenRGBDevelopers/OpenRGBEffectsPlugin) rebuilt in
Rust on [openrgb-plugin-rs](https://github.com/Bluscream/openrgb-plugin-rs): every effect, the
effect tabs, per-device and per-zone selection, patterns, profiles, audio capture, now playing,
screen capture and shaders. It registers as "OpenRGB Effects Rust Plugin". Patterns and
`EffectSettings.json` written by the C++ plugin load unchanged; profiles load once their plugin key
is renamed (see [Moving from the C++ plugin](#moving-from-the-c-plugin)).

<details><summary><b>Click to show the screenshots</b></summary>

<table>
<tr><td width="50%" valign="top"><sub>Effects tab</sub><br><b>Effects tab: effect list, Rainbow Wave page, demo devices</b><br><a href="docs/screenshots/tab-effects.png"><img src="docs/screenshots/tab-effects.png" alt="Effects tab: effect list, Rainbow Wave page, demo devices" width="100%"></a></td><td width="50%" valign="top"><sub>Effects tab</sub><br><b>Text Marquee</b><br><a href="docs/screenshots/effect-text-marquee.png"><img src="docs/screenshots/effect-text-marquee.png" alt="Text Marquee" width="100%"></a></td></tr>
<tr><td width="50%" valign="top"><sub>Effects tab</sub><br><b>Shaders</b><br><a href="docs/screenshots/effect-shaders.png"><img src="docs/screenshots/effect-shaders.png" alt="Shaders" width="100%"></a></td><td width="50%" valign="top"><sub>Effects tab</sub><br><b>Layers</b><br><a href="docs/screenshots/effect-layers.png"><img src="docs/screenshots/effect-layers.png" alt="Layers" width="100%"></a></td></tr>
<tr><td width="50%" valign="top"><sub>Effects tab</sub><br><b>Audio Party, header collapsed</b><br><a href="docs/screenshots/effect-audio-party-collapsed.png"><img src="docs/screenshots/effect-audio-party-collapsed.png" alt="Audio Party, header collapsed" width="100%"></a></td><td width="50%" valign="top"><sub>Effects tab</sub><br><b>Audio Party, header expanded with the now-playing row (placeholder track)</b><br><a href="docs/screenshots/effect-audio-party-now-playing.png"><img src="docs/screenshots/effect-audio-party-now-playing.png" alt="Audio Party, header expanded with the now-playing row (placeholder track)" width="100%"></a></td></tr>
<tr><td width="50%" valign="top"><sub>Windows and dialogs</sub><br><b>Preview window</b><br><a href="docs/screenshots/preview-window.png"><img src="docs/screenshots/preview-window.png" alt="Preview window" width="100%"></a></td><td width="50%" valign="top"><sub>Windows and dialogs</sub><br><b>Audio settings</b><br><a href="docs/screenshots/audio-settings.png"><img src="docs/screenshots/audio-settings.png" alt="Audio settings" width="100%"></a></td></tr>
<tr><td width="50%" valign="top"><sub>Windows and dialogs</sub><br><b>Global settings</b><br><a href="docs/screenshots/global-settings.png"><img src="docs/screenshots/global-settings.png" alt="Global settings" width="100%"></a></td><td width="50%" valign="top"><sub>Windows and dialogs</sub><br><b>Rename effect</b><br><a href="docs/screenshots/rename-dialog.png"><img src="docs/screenshots/rename-dialog.png" alt="Rename effect" width="100%"></a></td></tr>
<tr><td width="50%" valign="top"><sub>Windows and dialogs</sub><br><b>Save pattern</b><br><a href="docs/screenshots/save-pattern-dialog.png"><img src="docs/screenshots/save-pattern-dialog.png" alt="Save pattern" width="100%"></a></td><td width="50%" valign="top"><sub>Menus</sub><br><b>Effects menu</b><br><a href="docs/screenshots/effects-menu.png"><img src="docs/screenshots/effects-menu.png" alt="Effects menu" width="100%"></a></td></tr>
<tr><td width="50%" valign="top"><sub>Menus</sub><br><b>Patterns menu</b><br><a href="docs/screenshots/patterns-menu.png"><img src="docs/screenshots/patterns-menu.png" alt="Patterns menu" width="100%"></a></td><td width="50%" valign="top"><sub>OpenRGB</sub><br><b>The plugin's entry in Settings > Plugins</b><br><a href="docs/screenshots/plugin-list.png"><img src="docs/screenshots/plugin-list.png" alt="The plugin's entry in Settings > Plugins" width="100%"></a></td></tr>
</table>

Regenerate with `pwsh tools/screenshots.ps1` after a release build. It runs a separate OpenRGB with a throwaway configuration and placeholder data (`tools/screenshots/`), so nothing personal shows up.

</details>

> [!NOTE]
> This port was written largely by AI coding agents (Anthropic's Claude) under the maintainer's direction and review. The deterministic effects are checked bit for bit against the original C++ plugin by the oracle tests (`tools/oracle`), the rest by unit and live tests (see [docs/PARITY.md](docs/PARITY.md)). Expect rough edges; issues and reports are welcome.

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
| Profiles | C++ profile data and settings JSON load unchanged (profiles after renaming their plugin key) |

[STATUS.md](STATUS.md) is the working checkpoint (what is done, what is next).

## Install

One line, from the latest release (Windows x64 builds only so far; on other systems the script
says so and stops):

```powershell
# PowerShell (Windows PowerShell 5.1 or PowerShell 7)
irm https://raw.githubusercontent.com/Bluscream/openrgb-effects-plugin-rs/main/tools/install.ps1 | iex
```

```sh
# sh (Git Bash / MSYS2 on Windows; Linux and macOS once builds exist)
curl -fsSL https://raw.githubusercontent.com/Bluscream/openrgb-effects-plugin-rs/main/tools/install.sh | sh
```

The scripts verify the download against the release's `SHA256SUMS` and copy the DLL into OpenRGB's
plugins folder (`%APPDATA%\OpenRGB\plugins`, elsewhere `$XDG_CONFIG_HOME/OpenRGB/plugins` or
`~/.config/OpenRGB/plugins`). If OpenRGB is running they ask whether to restart it (default no;
it is closed gracefully, then started again with the same arguments). Options:

| PowerShell | sh | Environment | Effect |
|---|---|---|---|
| `-PluginsDir <dir>` | `--plugins-dir <dir>` | `OPENRGB_PLUGINS_DIR` | install into another folder |
| `-Yes` | `--yes` | `OPENRGB_RESTART=yes` | restart a running OpenRGB without asking |
| `-NoRestart` | `--no-restart` | `OPENRGB_RESTART=no` | never restart; only warn |

Options with the one-liners: `& ([scriptblock]::Create((irm <url>))) -Yes` and
`curl -fsSL <url> | sh -s -- --yes`. Without a terminal (CI, no `/dev/tty`) they never ask.

Or by hand:

1. Download **[openrgb_effects_plugin-windows-x64.zip](https://github.com/Bluscream/openrgb-effects-plugin-rs/releases/latest/download/openrgb_effects_plugin-windows-x64.zip)**
   (Windows x64, OpenRGB 1.1+, plugin API 5, Qt 6.8.3) from the
   [latest release](https://github.com/Bluscream/openrgb-effects-plugin-rs/releases/latest).
2. Close OpenRGB, remove the C++ `OpenRGBEffectsPlugin.dll` and any older `openrgb_effects.dll`
   from the plugins folder (`%APPDATA%\OpenRGB\plugins`), copy `openrgb_effects_plugin.dll` from
   the zip there and start OpenRGB.

Install only one of the two plugins: both drive the same devices and share the files under
`plugins\settings`.

### Moving from the C++ plugin

- **Patterns and `EffectSettings.json`** (under `%APPDATA%\OpenRGB\plugins\settings`) are read
  as they are.
- **Profiles**: OpenRGB stores each plugin's part of a profile under the plugin's name, and hands
  a plugin only its own part. In every profile in `%APPDATA%\OpenRGB\profiles` that has a
  `"OpenRGB Effects Plugin"` key under `"plugins"`, rename that key to
  `"OpenRGB Effects Rust Plugin"` (close OpenRGB first and keep a copy of the files). PowerShell:

  ```powershell
  Get-ChildItem "$env:APPDATA\OpenRGB\profiles\*.json" | ForEach-Object {
      $text = Get-Content -Raw $_.FullName
      if ($text.Contains('"OpenRGB Effects Plugin"')) {
          Copy-Item $_.FullName "$($_.FullName).bak"
          Set-Content -NoNewline $_.FullName $text.Replace('"OpenRGB Effects Plugin"', '"OpenRGB Effects Rust Plugin"')
      }
  }
  ```

- **Enabled checkbox**: OpenRGB lists the plugin as a new entry in Settings > Plugins
  (`OpenRGB.json` keys it by name and description); tick or untick it there.

## Build

Requirements: Rust (MSVC toolchain on Windows), Qt 6 matching your OpenRGB (official OpenRGB 1.1 for
Windows: Qt 6.8.3, `win64_msvc2022_64`) and
`QMAKE` pointing at its `qmake`.

```sh
QMAKE=/path/to/Qt/6.8.3/msvc2022_64/bin/qmake cargo build --release
# target/release/openrgb_effects_plugin.dll (Windows) or libopenrgb_effects_plugin.so (Linux)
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
| `crates/mpris` | Linux now playing over MPRIS (pure-Rust D-Bus) |
| `src/` | the OpenRGB side: tab UI, device list, profiles, SDK packets, audio (cpal), now playing (GSMTC on Windows, `crates/mpris` on Linux), screen capture (xcap) |
| `tools/oracle*` | C++ comparison harnesses |
| `tools/live` | live-test helpers (SDK client, UI Automation) |
| `tools/install.ps1`, `tools/install.sh` | the install one-liners |
| `tools/screenshots.ps1`, `tools/screenshots/` | regenerates the README screenshots with placeholder data |
| `tools/icon/` | plugin icon sources and generator |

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

## Logos and trademarks

The plugin icon (`docs/icon.png`, regenerated by `tools/icon/make-icon.ps1`) combines:

- The OpenRGB Effects Plugin icon (`OpenRGBEffectsPlugin.png` from [OpenRGBEffectsPlugin](https://gitlab.com/OpenRGBDevelopers/OpenRGBEffectsPlugin), GPL-2.0), unmodified apart from scaling. It belongs to the OpenRGB Effects Plugin project and is used here to identify the plugin this one reimplements.
- The [Rust logo](https://github.com/rust-lang/rust-artwork/tree/master/logo) (`rust-logo.svg`) by the Rust Foundation, licensed [CC-BY 4.0](https://creativecommons.org/licenses/by/4.0/); changed: recoloured to Rust orange (#CE422B), rotated and scaled (`tools/icon/make-badge.ps1`). Rust and the Rust logo are trademarks of the Rust Foundation; this project is not official or endorsed by the Rust Project.

## License

GPL-2.0-or-later. This plugin is a port of the C++ [OpenRGB Effects Plugin](https://gitlab.com/OpenRGBDevelopers/OpenRGBEffectsPlugin) (GPL-2.0-or-later): the effects, the audio signal processor and the UI follow its code, `tools/oracle*` compile its sources, and the translations and `assets/OpenRGBPlugins.ttf` (its icon font, `OpenRGBPluginsFont`) are taken from it. A derived work has to keep that licence, so unlike the other Rust plugins this one is not 0BSD. The SDK it builds on ([openrgb-plugin-rs](https://github.com/Bluscream/openrgb-plugin-rs)) is 0BSD. The logos in `tools/icon` keep their own licences (see *Logos and trademarks*).
