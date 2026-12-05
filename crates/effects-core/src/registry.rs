//! Looking effects up by class name and creating them with their defaults.

use crate::effect::Effect;
use crate::info::{Base, Category, EffectInfo};
use fastrand::Rng;

/// One effect type.
pub struct Registration {
    /// Its metadata
    pub info: &'static EffectInfo,
    /// Creates an instance (call [`Effect::defaults`] before use, or use [`create`])
    pub create: fn() -> Box<dyn Effect>,
}

impl std::fmt::Debug for Registration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registration")
            .field("class_name", &self.info.class_name)
            .finish_non_exhaustive()
    }
}

/// Every effect.
#[must_use]
pub fn all() -> &'static [Registration] {
    crate::effects::REGISTRY
}

/// The effect with this class name.
#[must_use]
pub fn find(class_name: &str) -> Option<&'static Registration> {
    all().iter().find(|r| r.info.class_name == class_name)
}

/// Creates an effect with the settings its C++ constructor sets.
#[must_use]
pub fn create(class_name: &str, rng: &mut Rng) -> Option<(Box<dyn Effect>, Base)> {
    let registration = find(class_name)?;
    let mut effect = (registration.create)();
    let mut base = Base::default();
    effect.defaults(&mut base, rng);
    base.clamp_to(registration.info);
    Some((effect, base))
}

/// Effects of a category, sorted by display name (the menu order).
#[must_use]
pub fn by_category(category: Category) -> Vec<&'static Registration> {
    let mut list: Vec<_> = all()
        .iter()
        .filter(|r| r.info.category == category)
        .collect();
    list.sort_by_key(|r| r.info.ui_name);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_names_are_unique_and_consistent() {
        let mut names: Vec<_> = all().iter().map(|r| r.info.class_name).collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count, "duplicate class names");
        let mut rng = Rng::with_seed(1);
        for r in all() {
            let (effect, base) = create(r.info.class_name, &mut rng).unwrap();
            assert_eq!(effect.info().class_name, r.info.class_name);
            let info = effect.info();
            if info.has_speed() {
                assert!(
                    (info.min_speed..=info.max_speed).contains(&base.speed),
                    "{} default speed {} outside {}..={}",
                    info.class_name,
                    base.speed,
                    info.min_speed,
                    info.max_speed
                );
            }
        }
    }
}
