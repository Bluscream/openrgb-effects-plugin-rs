# Parity checklist

Reference: the C++ OpenRGB Effects Plugin fork, branch `media-and-marquee`
(GitLab `Bluscream/OpenRGBEffectsPlugin`, commit `e13652b`).

An item is ticked only when it is implemented **and** tested. The marker after each item says how:

- `[unit]` deterministic unit tests (effect maths, JSON round trips, parsing)
- `[live]` exercised in a separate OpenRGB instance with the built DLL
- `[c++]` output compared against the C++ implementation on the same inputs

## 1. Plugin shell

- [ ] Top-level tab labelled "Effects"; name, description, version, commit, URL and icon in OpenRGB's plugin list
- [ ] Plugin SDK protocol version 2 advertised
- [ ] Tray menu "Effects" with "Start All Effects" / "Stop All Effects"
- [ ] SDK network commands: `REQUEST_EFFECT_LIST` (0), `START_EFFECT` (20), `STOP_EFFECT` (21), same byte layout
- [ ] Unload stops every effect

## 2. Effect list and tabs

- [ ] "Effects..." menu with one submenu per category (Advanced, Audio, Beams, Rainbow, Random, Simple, Special), effects sorted by name
- [ ] Search field in the menu filtering effects by name
- [ ] "Settings" entry opening the global settings dialog
- [ ] Start/stop-all button, enabled only when at least one effect tab exists; stops all if any runs, else starts all
- [ ] Placeholder tab "No effects added yet. Please select one from the list to get started."
- [ ] One tab per effect instance (several instances of the same effect allowed)
- [ ] Tab header: running indicator / start-stop button, name, rename (custom name), close (stops and unassigns)
- [ ] New effect defaults from global settings: FPS, brightness, temperature, tint, preferred colours (else random), "prefer random"

## 3. Effect page (common controls)

- [ ] Effect name and expandable description (rich text with links)
- [ ] Uptime and draw time (`Uptime: HH:MM:SS - Draw time: X.Xms`), refreshed every second while running
- [ ] Speed slider (only when MinSpeed < MaxSpeed), range per effect
- [ ] Second slider with per-effect name and range (only when defined)
- [ ] Brightness 0–100, Temperature −100..100, Tint −100..100, FPS 1–60
- [ ] User colour pickers (count per effect), Random checkbox (SupportsRandom), "First color" checkbox (AllowOnlyFirst)
- [ ] "Use now-playing colours" checkbox replacing the user colours with the album-art palette on every track change
- [ ] Effect-specific settings area
- [ ] Patterns menu: Save pattern (pick existing or new name), Load pattern (list), Edit pattern (JSON text, copy to clipboard as `**Class**` + code block, apply), Open patterns folder
- [ ] Pattern files in `<config>/plugins/settings/effect-patterns/<EffectClassName>/<name>`, JSON indented by 4
- [ ] Live preview window: presets, custom width/height (1–1024), reverse, scale content, brightness; 64x64 matrix default

## 4. Devices

- [ ] Device list grouped by controller, zones listed when a controller has more than one zone/segment
- [ ] Segmented zones split into one entry per segment
- [ ] Per device / per zone: enable toggle, reverse toggle, brightness slider (0–100, hidden until toggled)
- [ ] "Select all", "Reverse all", "Toggle brightness sliders"
- [ ] Warning icon on devices without Direct mode; hide such devices when "hide unsupported" is set; hidden controllers skipped
- [ ] Device controls disabled while the placeholder tab is shown; list reflects the current tab's assignment
- [ ] Assigning zones removes them from every other effect and switches the controllers to Direct mode
- [ ] Reverse and per-zone brightness applied when writing LEDs; brightness/temperature/tint adjustment identical to `ColorUtils::apply_adjustments`
- [ ] Controller list refresh (device list updates, hidden/unhidden, device changed) remaps assignments, keeps unresolved descriptors and binds them when the device returns
- [ ] Zone matching rules: HID location prefix only, I2C address only, other locations exact; name/serial/description/version/vendor/zone/segment equal; each live zone claimed once

## 5. Persistence

- [ ] Profile save (`OnProfileSave`): `{"version": 2, "Effects": [...]}` with EffectClassName, CustomName, FPS, Speed, Slider2Val, RandomColors, AllowOnlyFirst, Brightness, Temperature, Tint, UseNowPlayingColors, UserColors, CustomSettings, AutoStart, ControllerZones (incl. unresolved), SelectAll
- [ ] Profile load (`OnProfileLoad`): version check, effects recreated, zones matched, SelectAll honoured, AutoStart effects started; `OnProfileAboutToLoad` stops and clears
- [ ] Existing C++ profiles and patterns load unchanged (fixtures from the C++ plugin)
- [ ] Legacy profile migration: files in `plugins/settings/effect-profiles` saved as OpenRGB profiles when missing, renamed to `.bak`
- [ ] Global settings in `plugins/settings/EffectSettings.json`: fpscapture, fps, brightness, temperature, tint, hide_unsupported, prefer_random, prefered_colors, use_prefered_colors, audio_settings, startup_timeout

## 6. Global settings dialog

- [ ] Effects defaults: FPS, brightness, temperature, tint, "always use random colors", "use prefered colors" + colours list
- [ ] Devices: hide devices without Direct mode
- [ ] Ambient: capture FPS
- [ ] Audio settings button; startup timeout spin box (stored, unused as in C++)
- [ ] Saved when the dialog closes

## 7. Audio

- [ ] Device list: Windows render endpoints as "<name> (Loopback)" followed by capture endpoints; Linux capture devices
- [ ] Shared capture per device, started on first client, stopped with the last one
- [ ] 512-sample window, 4:1 averaging and doubling as in `AudioManager` (WASAPI path)
- [ ] Signal processor identical to `AudioSignalProcessor` (decay, amplitude, windows, FFT, log filter, binning / low-pass averaging, filter constant, 16-band EQ, normalisation)
- [ ] Audio settings dialog: device, amplitude, average mode, average size, window mode, decay, filter constant, normalisation offset/scale, 16 EQ sliders, Reset EQ, Restore default

## 8. Now playing

- [ ] Windows: Global System Media Transport Controls (title, artist, album, playing, thumbnail)
- [ ] Linux: MPRIS
- [ ] 1 s poll on a worker thread, art fetched on track change or while missing, TrackChanged published
- [ ] Palette: median cut on 64x64 sample, 2x boxes, merge within distance 24, vibrant colour first
- [ ] Placeholder formatting `{title} {artist} {album} {time}`, `{{`/`}}` escapes, separator tidying

## 9. Effects

Each effect: maths, every custom setting, JSON keys compatible, UI.

### Simple / Rainbow / Random / Beams / Special

- [ ] Ambient — screen capture of a rectangle reflected on devices; mode, screen, rectangle (left/top/width/height, select rectangle, select screen), downsample size, crop stream, smoothness, framerate
- [ ] Bloom — speed 10–200, saturation
- [ ] BouncingBall — radius, gravity, horizontal velocity, spectrum velocity, drop height, defaults
- [ ] Breathing — speed 10–200, colours list, random
- [ ] BreathingCircle — 1 colour, thickness 1–20, reversable, random
- [ ] Bubbles — 5 colours, background, max bubbles, rarity, speed multiplier, max expansion, thickness
- [ ] Clock — 3 colours, clock mode
- [ ] ColorWheel — direction, centre x/y
- [ ] Comet — 1 colour, comet size 1–100
- [ ] CrossingBeams — 2 colours, horizontal/vertical speed, glow, thickness
- [ ] CustomBlink — 4 colours, pattern list editor, interval
- [ ] CustomGradientWave — colours list, presets, direction, spread, width, height
- [ ] CustomMarquee — colours list
- [ ] DoubleRotatingRainbow — colour speed, frequency
- [ ] Fill — 1 colour
- [ ] FractalMotion — 1 colour, background, thickness, frequency, amplitude, 12 frequency multipliers, defaults
- [ ] GifPlayer — GIF file
- [ ] GradientWave — 2 colours
- [ ] Hypnotoad — colours, colour mode, animation speed/direction, colour rotation speed/direction, spacing, thickness, centre x/y
- [ ] Layers — groups of layers combining other effects with blend modes (multiply, screen, overlay, dodge, burn, mask, lighten, darken, exclusive, difference), per-layer settings editor
- [ ] Lightning — 1 colour, decay 2–60, mode
- [ ] Marquee — 1 colour, spacing 2–20
- [ ] Mask — 2 colours, x/y/w/h, invert
- [ ] Mosaic — colours, rarity
- [ ] MotionPoint — 1 colour, background
- [ ] MotionPoints — 2 colours, number of points
- [ ] MovingPanes — 2 colours, divisions 2–50
- [ ] NoiseMap — presets, colours, motion, motion speed, frequency, amplitude, lacunarity, persistence, octaves, defaults
- [ ] Policing — 1 colour, width
- [ ] RadialRainbow — frequency, shape, centre x/y
- [ ] Rain — 5 colours, first colour only, drops 1–50, size
- [ ] RainbowWave — frequency 1–50
- [ ] RandomMarquee — 1 colour
- [ ] RandomSpin — 2 colours
- [ ] RotatingBeam — 2 colours, glow, mode, thickness
- [ ] RotatingRainbow — colour speed
- [ ] Sequence — colours list, fade time
- [ ] Shaders — GLSL fragment shaders (Shadertoy-style uniforms, multipass buffers, textures, audio input), bundled shader list, save as, edit (code editor with tabs, version, styles, apply), reset time, invert time, width/height, show rendering, open shaders folder
- [ ] SmoothBlink — 2 colours, rendering, interval, pulses, strength, pulse duration, centre x/y, defaults
- [ ] SparkleFade — 1 colour, fade in/out time, off time, random
- [ ] SpectrumCycling — saturation
- [ ] Spiral — 1 colour, spiral shape
- [ ] Stack — 1 colour, direction
- [ ] StarryNight — star colours, background colour + brightness, star density, fade in/out speed, star on time, star count
- [ ] Sunrise — 4 colours, motion, run once, max intensity, radius, grow speed, intensity speed
- [ ] Swap — 2 colours
- [ ] SwirlCircles — 2 colours, glow, radius
- [ ] TextMarquee — 2 colours, format with placeholders, direction, colour mode, gap, fit/height, follow real key positions
- [ ] Visor — 2 colours, width
- [ ] Wavy — 2 colours, oscillation speed, wave speed, wave frequency
- [ ] ZigZag — 1 colour

### Audio

- [ ] AudioBubbles — preset, colours, max bubbles, spawn mode, trigger, speed multiplier, max expansion, thickness
- [ ] AudioParty — divisions, effect threshold, colour change speed
- [ ] AudioSine — colour mode, background, wave colour, thickness, oscillation, colour change speed, repeat, glow
- [ ] AudioStar — edge beat, hue, saturation, sensitivity
- [ ] AudioSync — roll mode, colour fade speed, hue shift, bypass range, saturation mode, silent colour
- [ ] AudioVisualizer — background/foreground/single-colour modes, background brightness, animation speed, background timeout, reactive/silent background
- [ ] AudioVUMeter — saturation, colour spread, colour offset, invert hue
- [ ] SwirlCirclesAudio — 2 colours, glow, radius

## 10. Internationalisation

- [ ] UI strings translated for de_DE, el_GR, en_AU, en_GB, en_US, es_ES, fr_FR, hr_HR, it_IT, ja_JP, ko_KR, ms_MY, nb_NO, pl_PL, pt_BR, ru_RU, zh_CN, zh_TW from the C++ `.ts` files
- [ ] Language from OpenRGB's `UserInterface.language`, falling back to the system locale; re-applied when OpenRGB settings change
