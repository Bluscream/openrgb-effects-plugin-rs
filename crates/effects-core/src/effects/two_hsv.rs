//! The two HSV colours shared by Swirl Circles, Crossing Beams and Rotating Beam: taken from
//! the user colours, or a red/cyan pair whose hues advance every frame in random mode.

use crate::color::{Hsv, rgb2hsv};
use crate::info::{Base, BaseField};

/// `hsv1` / `hsv2` and the setter overrides that maintain them.
#[derive(Debug, Clone, Copy, Default)]
pub struct TwoHsv {
    pub first: Hsv,
    pub second: Hsv,
}

impl TwoHsv {
    /// `SetUserColors` / `SetRandomColorsEnabled` overrides.
    pub fn base_changed(&mut self, field: BaseField, base: &Base) {
        match field {
            BaseField::Random if base.random => {
                self.first = Hsv::hue(0);
                self.second = Hsv::hue(180);
            }
            BaseField::UserColors | BaseField::Random => {
                self.first = rgb2hsv(base.color(0));
                self.second = rgb2hsv(base.color(1));
            }
            _ => {}
        }
    }

    /// `hsv1.hue++; hsv2.hue++;` in random mode.
    pub fn advance(&mut self, base: &Base) {
        if base.random {
            self.first.hue = self.first.hue.wrapping_add(1);
            self.second.hue = self.second.hue.wrapping_add(1);
        }
    }
}
