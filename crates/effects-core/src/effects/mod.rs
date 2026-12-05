//! Every effect, one module each, and the registry of them all.

mod audio_common;
mod common;

mod ambient;
mod audio_bubbles;
mod audio_party;
mod audio_sine;
mod audio_star;
mod audio_sync;
mod audio_visualizer;
mod audio_vu_meter;
mod bloom;
mod bouncing_ball;
mod breathing;
mod breathing_circle;
mod bubbles;
mod clock;
mod color_wheel;
mod comet;
mod crossing_beams;
mod custom_blink;
mod custom_gradient_wave;
mod custom_marquee;
mod double_rotating_rainbow;
mod fill;
mod fractal_motion;
mod gif_player;
mod gradient_wave;
mod hypnotoad;
mod layers;
mod lightning;
mod marquee;
mod mask;
mod mosaic;
mod motion_point;
mod motion_points;
mod moving_panes;
mod noise_map;
mod policing;
mod radial_rainbow;
mod rain;
mod rainbow_wave;
mod random_marquee;
mod random_spin;
mod rotating_beam;
mod rotating_rainbow;
mod sequence;
mod shaders;
mod simplex;
mod smooth_blink;
mod sparkle_fade;
mod spectrum_cycling;
mod spiral;
mod stack;
mod starry_night;
mod sunrise;
mod swap;
mod swirl_circles;
mod swirl_circles_audio;
mod text_marquee;
mod two_hsv;
mod visor;
mod wavy;
mod zigzag;

pub use common::{
    color_json, colors_item, colors_json, event_color, event_colors, json_color, json_colors,
    paint_columns,
};
pub use shaders::embedded::EMBEDDED as EMBEDDED_SHADERS;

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
    entry!(ambient::Ambient),
    entry!(audio_bubbles::AudioBubbles),
    entry!(audio_party::AudioParty),
    entry!(audio_sine::AudioSine),
    entry!(audio_star::AudioStar),
    entry!(audio_sync::AudioSync),
    entry!(audio_visualizer::AudioVisualizer),
    entry!(swirl_circles_audio::SwirlCirclesAudio),
    entry!(audio_vu_meter::AudioVUMeter),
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
    entry!(shaders::Shaders),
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
    entry!(bloom::Bloom),
    entry!(bubbles::Bubbles),
    entry!(layers::Layers),
    entry!(lightning::Lightning),
    entry!(mosaic::Mosaic),
    entry!(rain::Rain),
    entry!(sunrise::Sunrise),
    entry!(smooth_blink::SmoothBlink),
    entry!(sparkle_fade::SparkleFade),
    entry!(custom_blink::CustomBlink),
    entry!(custom_gradient_wave::CustomGradientWave),
    entry!(fractal_motion::FractalMotion),
    entry!(hypnotoad::Hypnotoad),
    entry!(noise_map::NoiseMap),
    entry!(mask::Mask),
    entry!(bouncing_ball::BouncingBall),
    entry!(text_marquee::TextMarquee),
    entry!(starry_night::StarryNight),
    entry!(gif_player::GifPlayer),
];
