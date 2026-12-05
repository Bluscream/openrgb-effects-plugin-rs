//! Every effect, one module each, and the registry of them all.

mod common;

mod breathing;
mod breathing_circle;
mod clock;
mod color_wheel;
mod comet;
mod crossing_beams;
mod custom_marquee;
mod double_rotating_rainbow;
mod fill;
mod gradient_wave;
mod marquee;
mod motion_point;
mod motion_points;
mod moving_panes;
mod policing;
mod radial_rainbow;
mod rainbow_wave;
mod random_marquee;
mod random_spin;
mod rotating_beam;
mod rotating_rainbow;
mod sequence;
mod spectrum_cycling;
mod spiral;
mod stack;
mod swap;
mod swirl_circles;
mod two_hsv;
mod visor;
mod wavy;
mod zigzag;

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
    entry!(color_wheel::ColorWheel),
    entry!(comet::Comet),
    entry!(custom_marquee::CustomMarquee),
    entry!(double_rotating_rainbow::DoubleRotatingRainbow),
    entry!(fill::Fill),
    entry!(gradient_wave::GradientWave),
    entry!(marquee::Marquee),
    entry!(motion_point::MotionPoint),
    entry!(motion_points::MotionPoints),
    entry!(moving_panes::MovingPanes),
    entry!(policing::Policing),
    entry!(radial_rainbow::RadialRainbow),
    entry!(rainbow_wave::RainbowWave),
    entry!(random_marquee::RandomMarquee),
    entry!(random_spin::RandomSpin),
    entry!(rotating_rainbow::RotatingRainbow),
    entry!(sequence::Sequence),
    entry!(spectrum_cycling::SpectrumCycling),
    entry!(spiral::Spiral),
    entry!(stack::Stack),
    entry!(swap::Swap),
    entry!(visor::Visor),
    entry!(clock::Clock),
    entry!(crossing_beams::CrossingBeams),
    entry!(wavy::Wavy),
    entry!(swirl_circles::SwirlCircles),
    entry!(rotating_beam::RotatingBeam),
    entry!(zigzag::ZigZag),
];
