//! The effects of `openrgb-effects-plugin-rs`, independent of OpenRGB and Qt: colour maths,
//! zones, every effect, their settings JSON (compatible with the C++ Effects plugin) and the
//! engine that runs them.

pub mod audio;
pub mod color;
pub mod cpp;
pub mod effect;
pub mod effects;
pub mod engine;
pub mod info;
pub mod json;
pub mod now_playing_format;
pub mod palette;
pub mod qt_gradient;
pub mod registry;
pub mod services;
pub mod settings;
pub mod shader;
pub mod testing;
pub mod zone;

pub use color::Color;
pub use effect::{Effect, Ids, StepContext, UiCtx};
pub use info::{Base, BaseField, Category, EffectInfo};
pub use services::Services;
pub use zone::{Adjust, Zone, ZoneShape, ZoneType};
pub mod i18n;
