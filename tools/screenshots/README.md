# Screenshot fixtures

Used by `tools/screenshots.ps1`; nothing here is loaded in normal use.

- `showcase.json` — an OpenRGB profile with five effects (Rainbow Wave running), loaded over the
  SDK into the throwaway OpenRGB instance.
- `now-playing.json` + `placeholder-art.png` — a made-up track and a generated gradient. The
  plugin reads them instead of the system's media session when the environment variable
  `OPENRGB_EFFECTS_FAKE_NOW_PLAYING` names the JSON file:

  ```json
  { "title": "...", "artist": "...", "album": "...", "art": "placeholder-art.png" }
  ```

  `art` is relative to the JSON file and optional. With the variable unset (the default) the
  plugin uses Windows' media controls or MPRIS as usual.
