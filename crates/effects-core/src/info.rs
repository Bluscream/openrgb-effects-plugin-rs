//! Static effect metadata (`EffectInfo`) and the settings every effect shares (`RGBEffect`'s
//! FPS, speed, colours, brightness, ...).

use crate::color::Color;

/// Effect list categories, in the C++ menu order (alphabetical).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[allow(missing_docs)] // the names are the documentation
pub enum Category {
    Advanced,
    Audio,
    Beams,
    Rainbow,
    Random,
    Simple,
    Special,
}

impl Category {
    /// Every category, in menu order.
    pub const ALL: [Self; 7] = [
        Self::Advanced,
        Self::Audio,
        Self::Beams,
        Self::Rainbow,
        Self::Random,
        Self::Simple,
        Self::Special,
    ];

    /// Menu title (translated by the plugin; context `RGBEffect`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Advanced => "Advanced",
            Self::Audio => "Audio",
            Self::Beams => "Beams",
            Self::Rainbow => "Rainbow",
            Self::Random => "Random",
            Self::Simple => "Simple",
            Self::Special => "Special",
        }
    }
}

/// What the effect page shows for an effect (`EffectInfo` minus the runtime name fields).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// Mirrors the C++ EffectInfo flags one to one; they are independent switches, not states.
#[allow(clippy::struct_excessive_bools)]
pub struct EffectInfo {
    /// Class name, the key in saved JSON (`EffectClassName`)
    pub class_name: &'static str,
    /// Display name (translation source)
    pub ui_name: &'static str,
    /// Description (translation source, may hold HTML)
    pub description: &'static str,
    /// Menu category
    pub category: Category,
    /// Honours zone reversal
    pub reversible: bool,
    /// Shows the "Random" checkbox
    pub supports_random: bool,
    /// Speed slider range (hidden unless min < max)
    pub min_speed: u32,
    /// Speed slider range
    pub max_speed: u32,
    /// Shows the "First color" checkbox
    pub allow_only_first: bool,
    /// Number of colour pickers on the page
    pub user_colors: u32,
    /// Second slider range (hidden unless min < max)
    pub min_slider2: u32,
    /// Second slider range
    pub max_slider2: u32,
    /// Second slider label (translation source)
    pub slider2_name: &'static str,
    /// Has an effect-specific settings area
    pub has_custom_settings: bool,
    /// The settings area takes the page's free height
    pub expand_custom_settings: bool,
}

impl EffectInfo {
    /// The C++ defaults: random supported, nothing else.
    #[must_use]
    pub const fn new(class_name: &'static str, ui_name: &'static str, category: Category) -> Self {
        Self {
            class_name,
            ui_name,
            description: "",
            category,
            reversible: false,
            supports_random: true,
            min_speed: 0,
            max_speed: 0,
            allow_only_first: false,
            user_colors: 0,
            min_slider2: 0,
            max_slider2: 0,
            slider2_name: "",
            has_custom_settings: false,
            expand_custom_settings: false,
        }
    }

    /// Whether the speed slider is shown.
    #[must_use]
    pub const fn has_speed(&self) -> bool {
        self.min_speed < self.max_speed
    }

    /// Whether the second slider is shown.
    #[must_use]
    pub const fn has_slider2(&self) -> bool {
        self.min_slider2 < self.max_slider2
    }
}

/// The settings every effect shares (`RGBEffect`'s protected members).
#[derive(Debug, Clone, PartialEq)]
// The C++ members are independent checkboxes, not a state machine.
#[allow(clippy::struct_excessive_bools)]
pub struct Base {
    /// Frames per second, 1–60
    pub fps: u32,
    /// Speed slider value
    pub speed: u32,
    /// Second slider value
    pub slider2: u32,
    /// User colours
    pub user_colors: Vec<Color>,
    /// "Random" checkbox
    pub random: bool,
    /// "First color" checkbox
    pub only_first: bool,
    /// 0–100
    pub brightness: u32,
    /// −100..100
    pub temperature: i32,
    /// −100..100
    pub tint: i32,
    /// "Use now-playing colours"
    pub now_playing: bool,
    /// Rust-only: with `now_playing`, every colour takes the album's dominant colour instead
    /// of the palette in order (`NowPlayingDominantColor`, ignored by the C++)
    pub album_dominant: bool,
    /// Rust-only: every LED's output colour is moved onto the album palette, brightness kept
    /// (`OnlyAlbumArtColors`, ignored by the C++; see `engine::album_map`)
    pub album_only: bool,
}

impl Default for Base {
    fn default() -> Self {
        Self {
            fps: 60,
            speed: 1,
            slider2: 1,
            user_colors: Vec::new(),
            random: false,
            only_first: false,
            brightness: 100,
            temperature: 0,
            tint: 0,
            now_playing: false,
            album_dominant: false,
            album_only: false,
        }
    }
}

impl Base {
    /// User colour `i`, black when missing (the C++ reads `UserColors[i]` unchecked).
    #[must_use]
    pub fn color(&self, i: usize) -> Color {
        self.user_colors.get(i).copied().unwrap_or_default()
    }

    /// FPS as a float divisor, never zero.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // 1–60
    pub fn fps_f32(&self) -> f32 {
        self.fps.max(1) as f32
    }

    /// Speed as a float.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // slider values
    pub fn speed_f32(&self) -> f32 {
        self.speed as f32
    }

    /// What the effect page's sliders do to the values: a shown slider clamps its value into
    /// its range (the C++ page sets the range before the value), so e.g. Breathing Circle's
    /// unset speed of 1 becomes 10.
    pub fn clamp_to(&mut self, info: &EffectInfo) {
        if info.has_speed() {
            self.speed = self.speed.clamp(info.min_speed, info.max_speed);
        }
        if info.has_slider2() {
            self.slider2 = self.slider2.clamp(info.min_slider2, info.max_slider2);
        }
        self.fps = self.fps.clamp(1, 60);
        self.brightness = self.brightness.min(100);
        self.temperature = self.temperature.clamp(-100, 100);
        self.tint = self.tint.clamp(-100, 100);
        if info.user_colors > 0 {
            self.user_colors
                .resize(info.user_colors as usize, Color::BLACK);
        }
    }

    /// Second slider as a float.
    #[must_use]
    #[allow(clippy::cast_precision_loss)] // slider values
    pub fn slider2_f32(&self) -> f32 {
        self.slider2 as f32
    }
}

/// Which shared setting changed (for effects that react, like the C++ setter overrides).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)] // the names are the documentation
pub enum BaseField {
    Fps,
    Speed,
    Slider2,
    UserColors,
    Random,
    OnlyFirst,
    Brightness,
    Temperature,
    Tint,
}
