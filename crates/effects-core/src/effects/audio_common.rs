//! Helpers shared by the audio effects.

use serde_json::Value;

/// A number (integer or float, truncated like nlohmann's conversion to `int`) clamped into a
/// slider range, as `slider->setValue(settings[key])` loads it.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // float-to-int conversion of the C++ load
pub fn number_clamped(settings: &Value, key: &str, min: i16, max: i16) -> Option<i16> {
    let v = settings.get(key)?;
    let n = v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))?;
    i16::try_from(n.clamp(i64::from(min), i64::from(max))).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn floats_and_ints_load_clamped() {
        let s = json!({"a": 180.7, "b": 400, "c": "x"});
        assert_eq!(number_clamped(&s, "a", 0, 360), Some(180));
        assert_eq!(number_clamped(&s, "b", 0, 360), Some(360));
        assert_eq!(number_clamped(&s, "c", 0, 360), None);
    }
}
