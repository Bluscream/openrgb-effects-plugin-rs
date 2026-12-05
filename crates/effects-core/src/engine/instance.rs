//! One effect on its tab: the effect, its shared settings and its JSON form
//! (`RGBEffect::ToJson`, `OpenRGBEffectTab::LoadEffect`, `OpenRGBEffectPage::ApplyJson`).

use crate::color::Color;
use crate::effect::Effect;
use crate::effects::{colors_json, json_colors};
use crate::info::{Base, BaseField, EffectInfo};
use crate::registry;
use fastrand::Rng;
use serde_json::{Map, Value};

/// An effect instance.
pub struct Instance {
    /// Unique within the session
    pub id: u64,
    /// The effect
    pub effect: Box<dyn Effect>,
    /// Its shared settings
    pub base: Base,
    /// Name given with "Rename" (empty: the effect's name)
    pub custom_name: String,
    /// Random numbers for this instance
    pub rng: Rng,
    /// A running cross-fade of the user colours (album colours on a track change)
    pub color_fade: Option<ColorFade>,
    /// The palette mapping of "Only album-art colours"
    pub album_map: super::album_map::AlbumMap,
}

/// How long the user colours take to cross-fade to new album colours.
pub const COLOR_FADE_MS: u64 = 1500;

/// A cross-fade of the user colours from `from` to `to`, started at `start_ms`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorFade {
    /// Colours at the start
    pub from: Vec<Color>,
    /// Colours at the end
    pub to: Vec<Color>,
    /// Clock milliseconds at the start
    pub start_ms: u64,
}

impl ColorFade {
    /// The colours `now_ms` into the fade (linear per channel; `from` padded with `to`).
    #[must_use]
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub fn at(&self, now_ms: u64) -> Vec<Color> {
        let t =
            (now_ms.saturating_sub(self.start_ms) as f32 / COLOR_FADE_MS as f32).clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        self.to
            .iter()
            .enumerate()
            .map(|(i, to)| {
                let from = self.from.get(i).copied().unwrap_or(*to);
                Color::new(mix(from.r, to.r), mix(from.g, to.g), mix(from.b, to.b))
            })
            .collect()
    }

    /// Whether the fade has reached its end at `now_ms`.
    #[must_use]
    pub fn done(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.start_ms) >= COLOR_FADE_MS
    }
}

impl std::fmt::Debug for Instance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Instance")
            .field("id", &self.id)
            .field("class", &self.info().class_name)
            .finish_non_exhaustive()
    }
}

/// How [`Instance::apply_json`] treats missing keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A profile (`LoadEffect`): missing brightness, temperature and tint reset to defaults
    Profile,
    /// A pattern file or the JSON editor (`ApplyJson`): missing keys keep their values
    Pattern,
}

fn int(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(Value::as_i64)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to u32 range
fn uint(v: &Value, key: &str) -> Option<u32> {
    int(v, key).map(|n| n.clamp(0, i64::from(u32::MAX)) as u32)
}

#[allow(clippy::cast_possible_truncation)] // clamped to i32 range
fn sint(v: &Value, key: &str) -> Option<i32> {
    int(v, key).map(|n| n.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
}

impl Instance {
    /// A new instance of `class_name` with its constructor defaults.
    #[must_use]
    pub fn new(class_name: &str, id: u64, seed: u64) -> Option<Self> {
        let mut rng = Rng::with_seed(seed);
        let (effect, base) = registry::create(class_name, &mut rng)?;
        Some(Self {
            id,
            effect,
            base,
            custom_name: String::new(),
            rng,
            color_fade: None,
            album_map: super::album_map::AlbumMap::default(),
        })
    }

    /// Starts cross-fading the user colours to `to` (album colours on a track change).
    pub fn fade_colors_to(&mut self, to: Vec<Color>, now_ms: u64) {
        self.color_fade = Some(ColorFade {
            from: self.base.user_colors.clone(),
            to,
            start_ms: now_ms,
        });
    }

    /// Moves a running colour fade on to `now_ms` (called before every frame); without a
    /// fade nothing changes, so manual colours stay exactly as set.
    pub fn advance_fade(&mut self, now_ms: u64) {
        let Some(fade) = self.color_fade.take() else {
            return;
        };
        let colors = fade.at(now_ms);
        if !fade.done(now_ms) {
            self.color_fade = Some(fade);
        }
        if colors != self.base.user_colors {
            self.set(BaseField::UserColors, |b| b.user_colors = colors);
        }
    }

    /// Static metadata.
    #[must_use]
    pub fn info(&self) -> &'static EffectInfo {
        self.effect.info()
    }

    /// The tab name: the custom name, or the effect's name.
    #[must_use]
    pub fn name(&self) -> &str {
        if self.custom_name.is_empty() {
            self.info().ui_name
        } else {
            &self.custom_name
        }
    }

    /// Changes a shared setting and tells the effect (the C++ setters).
    pub fn set(&mut self, field: BaseField, apply: impl FnOnce(&mut Base)) {
        apply(&mut self.base);
        self.effect.base_changed(field, &self.base, &mut self.rng);
    }

    /// Re-announces every shared setting, in the order `LoadEffect` and the effect page set
    /// them, after the page clamps them into the slider ranges.
    pub fn announce(&mut self) {
        self.base.clamp_to(self.info());
        for field in [
            BaseField::Fps,
            BaseField::UserColors,
            BaseField::Speed,
            BaseField::Slider2,
            BaseField::Random,
            BaseField::OnlyFirst,
            BaseField::Brightness,
            BaseField::Temperature,
            BaseField::Tint,
        ] {
            self.effect.base_changed(field, &self.base, &mut self.rng);
        }
    }

    /// `ToJson` (profiles) or `OpenRGBEffectPage::ToJson` (patterns, without the name).
    #[must_use]
    pub fn to_json(&self, with_name: bool) -> Value {
        let b = &self.base;
        let mut j = Map::new();
        j.insert("EffectClassName".into(), self.info().class_name.into());
        if with_name {
            j.insert("CustomName".into(), self.custom_name.clone().into());
        }
        j.insert("FPS".into(), b.fps.into());
        j.insert("Speed".into(), b.speed.into());
        j.insert("Slider2Val".into(), b.slider2.into());
        j.insert("RandomColors".into(), b.random.into());
        j.insert("AllowOnlyFirst".into(), b.only_first.into());
        j.insert("Brightness".into(), b.brightness.into());
        j.insert("Temperature".into(), b.temperature.into());
        j.insert("Tint".into(), b.tint.into());
        j.insert("UseNowPlayingColors".into(), b.now_playing.into());
        if b.album_dominant {
            // Rust-only key, written only when set so C++-shaped JSON stays unchanged.
            j.insert("NowPlayingDominantColor".into(), true.into());
        }
        if b.album_only {
            j.insert("OnlyAlbumArtColors".into(), true.into());
        }
        if !b.user_colors.is_empty() {
            j.insert("UserColors".into(), colors_json(&b.user_colors));
        }
        if self.info().has_custom_settings {
            j.insert("CustomSettings".into(), self.effect.save());
        }
        Value::Object(j)
    }

    /// Applies saved settings. Lenient where the C++ throws: a missing required key keeps
    /// the current value instead of dropping the effect.
    pub fn apply_json(&mut self, v: &Value, source: Source) {
        let b = &mut self.base;
        if let Some(n) = uint(v, "FPS") {
            b.fps = n;
        }
        if let Some(colors) = v.get("UserColors").and_then(json_colors) {
            b.user_colors = colors;
        } else if source == Source::Profile {
            b.user_colors = Vec::new();
        }
        if let Some(n) = uint(v, "Speed") {
            b.speed = n;
        }
        if let Some(n) = uint(v, "Slider2Val") {
            b.slider2 = n;
        }
        if let Some(r) = v.get("RandomColors").and_then(Value::as_bool) {
            b.random = r;
        }
        if let Some(r) = v.get("AllowOnlyFirst").and_then(Value::as_bool) {
            b.only_first = r;
        }
        if let Some(r) = v.get("UseNowPlayingColors").and_then(Value::as_bool) {
            b.now_playing = r;
        }
        if let Some(r) = v.get("NowPlayingDominantColor").and_then(Value::as_bool) {
            b.album_dominant = r;
        }
        if let Some(r) = v.get("OnlyAlbumArtColors").and_then(Value::as_bool) {
            b.album_only = r;
        }
        let defaults = source == Source::Profile;
        match uint(v, "Brightness") {
            Some(n) => b.brightness = n,
            None if defaults => b.brightness = 100,
            None => {}
        }
        match sint(v, "Temperature") {
            Some(n) => b.temperature = n,
            None if defaults => b.temperature = 0,
            None => {}
        }
        match sint(v, "Tint") {
            Some(n) => b.tint = n,
            None if defaults => b.tint = 0,
            None => {}
        }
        if source == Source::Profile
            && let Some(name) = v.get("CustomName").and_then(Value::as_str)
        {
            self.custom_name = sanitize_name(name);
        }
        if let Some(custom) = v.get("CustomSettings") {
            self.effect.load(custom);
        }
        self.announce();
    }

    /// Defaults for a newly added effect (`EffectList::AddEffect`): global FPS, brightness,
    /// temperature and tint, preferred colours (else random ones), "prefer random".
    pub fn apply_new_defaults(&mut self, defaults: &NewEffectDefaults) {
        let count = self.info().user_colors as usize;
        let colors: Vec<Color> = (0..count)
            .map(|i| match defaults.preferred.get(i) {
                Some(c) if defaults.use_preferred => *c,
                _ => crate::color::random_rgb(&mut self.rng),
            })
            .collect();
        let b = &mut self.base;
        b.fps = defaults.fps;
        b.brightness = defaults.brightness;
        b.temperature = defaults.temperature;
        b.tint = defaults.tint;
        b.user_colors = colors;
        b.random = defaults.prefer_random;
        self.announce();
    }
}

static NEW_DEFAULTS: std::sync::RwLock<Option<NewEffectDefaults>> = std::sync::RwLock::new(None);

/// Sets what effects added inside other effects get (Layers' effect lists read the global
/// settings, as `EffectList::AddEffect` does).
pub fn set_new_effect_defaults(defaults: NewEffectDefaults) {
    *NEW_DEFAULTS
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(defaults);
}

/// The global new-effect defaults (the settings file's defaults until the plugin sets them).
#[must_use]
pub fn new_effect_defaults() -> NewEffectDefaults {
    NEW_DEFAULTS
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
        .unwrap_or_else(|| crate::settings::GlobalSettings::default().new_effect_defaults())
}

/// What the global settings give a new effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEffectDefaults {
    /// FPS
    pub fps: u32,
    /// Brightness
    pub brightness: u32,
    /// Temperature
    pub temperature: i32,
    /// Tint
    pub tint: i32,
    /// Use the preferred colours
    pub use_preferred: bool,
    /// Preferred colours
    pub preferred: Vec<Color>,
    /// Tick "Random"
    pub prefer_random: bool,
}

/// Longest custom effect name kept (characters).
pub const MAX_NAME_CHARS: usize = 64;

/// A custom effect name as one line: line breaks and tabs become spaces, runs of whitespace
/// collapse, the ends are trimmed and the result is cut to [`MAX_NAME_CHARS`]. Applied when
/// renaming and when loading profiles, so a pasted text cannot break the layout.
#[must_use]
pub fn sanitize_name(name: &str) -> String {
    let one_line = name.split_whitespace().collect::<Vec<_>>().join(" ");
    one_line
        .chars()
        .take(MAX_NAME_CHARS)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

/// `text` cut to `max` characters with "…" at the end when longer.
#[must_use]
pub fn elide(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_become_one_short_line() {
        assert_eq!(sanitize_name("  Desk\r\nleft\tside  "), "Desk left side");
        assert_eq!(sanitize_name("\n\n"), "");
        let long = "word ".repeat(40);
        let s = sanitize_name(&long);
        assert!(s.chars().count() <= MAX_NAME_CHARS && !s.ends_with(' '));
        assert!(!s.contains('\n'));
        assert_eq!(elide("Audio Party", 20), "Audio Party");
        assert_eq!(elide("abcdefghij", 5), "abcd…");
        assert_eq!(elide("äöüßéè", 4).chars().count(), 4);
    }

    #[test]
    fn album_colours_cross_fade() {
        let mut i = Instance::new("Comet", 1, 1).unwrap();
        i.base.user_colors = vec![Color::new(0, 0, 0)];
        i.fade_colors_to(vec![Color::new(200, 100, 0)], 1000);
        i.advance_fade(1000);
        assert_eq!(i.base.user_colors, vec![Color::new(0, 0, 0)]);
        i.advance_fade(1000 + COLOR_FADE_MS / 2);
        assert_eq!(i.base.user_colors, vec![Color::new(100, 50, 0)]);
        i.advance_fade(1000 + COLOR_FADE_MS + 5);
        assert_eq!(i.base.user_colors, vec![Color::new(200, 100, 0)]);
        assert!(i.color_fade.is_none());
        // Without a fade nothing moves (manual colours stay bit-identical).
        i.base.user_colors = vec![Color::new(1, 2, 3)];
        i.advance_fade(99_999);
        assert_eq!(i.base.user_colors, vec![Color::new(1, 2, 3)]);
    }

    #[test]
    fn dominant_colour_key_is_optional() {
        let mut i = Instance::new("RainbowWave", 1, 1).unwrap();
        assert!(i.to_json(false).get("NowPlayingDominantColor").is_none());
        i.apply_json(&json!({"NowPlayingDominantColor": true}), Source::Pattern);
        assert!(i.base.album_dominant);
        assert_eq!(i.to_json(false)["NowPlayingDominantColor"], true);
        assert!(i.to_json(false).get("OnlyAlbumArtColors").is_none());
        i.apply_json(&json!({"OnlyAlbumArtColors": true}), Source::Pattern);
        assert!(i.base.album_only);
        assert_eq!(i.to_json(false)["OnlyAlbumArtColors"], true);
    }

    #[test]
    fn profile_names_are_sanitised() {
        let mut i = Instance::new("RainbowWave", 1, 1).unwrap();
        i.apply_json(
            &json!({"CustomName": "line one\nline two"}),
            Source::Profile,
        );
        assert_eq!(i.custom_name, "line one line two");
    }

    #[test]
    fn json_round_trips_in_the_cpp_layout() {
        let mut i = Instance::new("RainbowWave", 1, 1).unwrap();
        i.custom_name = "Desk".into();
        let j = i.to_json(true);
        assert_eq!(
            j,
            json!({"EffectClassName": "RainbowWave", "CustomName": "Desk", "FPS": 60, "Speed": 40,
                   "Slider2Val": 10, "RandomColors": false, "AllowOnlyFirst": false,
                   "Brightness": 100, "Temperature": 0, "Tint": 0, "UseNowPlayingColors": false})
        );
        let mut k = Instance::new("RainbowWave", 2, 1).unwrap();
        k.apply_json(
            &json!({"FPS": 30, "Speed": 99, "Slider2Val": 3, "CustomName": "X"}),
            Source::Profile,
        );
        assert_eq!(
            (k.base.fps, k.base.speed, k.base.slider2, k.name()),
            (30, 99, 3, "X")
        );
    }

    #[test]
    fn custom_settings_and_colours_are_saved() {
        let mut i = Instance::new("MotionPoint", 1, 1).unwrap();
        i.apply_json(
            &json!({"UserColors": [255], "CustomSettings": {"background": 65280}}),
            Source::Pattern,
        );
        let j = i.to_json(false);
        assert_eq!(j["UserColors"], json!([255]));
        assert_eq!(j["CustomSettings"], json!({"background": 65280}));
        assert!(j.get("CustomName").is_none());
    }

    #[test]
    fn pattern_keeps_missing_brightness_profile_resets_it() {
        let mut i = Instance::new("Comet", 1, 1).unwrap();
        i.set(BaseField::Brightness, |b| b.brightness = 40);
        i.apply_json(&json!({"Speed": 3}), Source::Pattern);
        assert_eq!(i.base.brightness, 40);
        i.apply_json(&json!({"Speed": 3}), Source::Profile);
        assert_eq!(i.base.brightness, 100);
    }

    #[test]
    fn new_effects_take_preferred_colours_then_random_ones() {
        let mut i = Instance::new("Visor", 1, 1).unwrap();
        i.apply_new_defaults(&NewEffectDefaults {
            fps: 30,
            brightness: 80,
            temperature: 5,
            tint: -5,
            use_preferred: true,
            preferred: vec![Color::new(1, 2, 3)],
            prefer_random: true,
        });
        assert_eq!(i.base.user_colors.len(), 2);
        assert_eq!(i.base.user_colors[0], Color::new(1, 2, 3));
        assert_eq!(
            (i.base.fps, i.base.brightness, i.base.random),
            (30, 80, true)
        );
    }
}
