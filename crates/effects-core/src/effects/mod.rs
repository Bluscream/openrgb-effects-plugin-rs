//! Every effect, one module each, and the registry of them all.

mod common;

mod breathing;
mod breathing_circle;
mod comet;
mod fill;
mod gradient_wave;
mod marquee;
mod motion_point;
mod moving_panes;
mod rainbow_wave;
mod rotating_rainbow;

pub use common::{
    color_json, colors_item, colors_json, event_color, event_colors, json_color, json_colors,
    paint_columns,
};

use crate::registry::Registration;

macro_rules! entry {
    ($module:ident :: $ty:ident) => {
        Registration {
            info: &$module::INFO,
            create: || Box::new($module::$ty::default()),
        }
    };
}

/// Every effect the plugin offers.
pub(crate) static REGISTRY: &[Registration] = &[
    entry!(breathing::Breathing),
    entry!(breathing_circle::BreathingCircle),
    entry!(comet::Comet),
    entry!(fill::Fill),
    entry!(gradient_wave::GradientWave),
    entry!(marquee::Marquee),
    entry!(motion_point::MotionPoint),
    entry!(moving_panes::MovingPanes),
    entry!(rainbow_wave::RainbowWave),
    entry!(rotating_rainbow::RotatingRainbow),
];
