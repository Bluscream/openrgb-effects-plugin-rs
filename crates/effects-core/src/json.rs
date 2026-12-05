//! JSON text as nlohmann's `dump(4)` writes it (pattern and settings files): four-space
//! indentation, `": "` separators, keys sorted.

use serde::Serialize;
use serde_json::Value;
use serde_json::ser::{PrettyFormatter, Serializer};

/// Pretty-prints with four spaces, like `json::dump(4)`.
#[must_use]
pub fn dump4(value: &Value) -> String {
    let mut out = Vec::new();
    let mut ser = Serializer::with_formatter(&mut out, PrettyFormatter::with_indent(b"    "));
    if value.serialize(&mut ser).is_err() {
        return "null".to_owned();
    }
    String::from_utf8(out).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_space_indentation() {
        let text = dump4(&serde_json::json!({"b": [1, 2], "a": true}));
        assert_eq!(
            text,
            "{\n    \"a\": true,\n    \"b\": [\n        1,\n        2\n    ]\n}"
        );
    }
}
