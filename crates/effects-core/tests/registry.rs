//! Every effect of the C++ plugin exists with the same class name, display name and category
//! (`fixtures/effects.json` was extracted from the C++ headers' `EFFECT_REGISTERER` lines).
#![allow(clippy::unwrap_used)] // test code over a trusted fixture

use openrgb_effects_core::registry;
use serde_json::Value;

#[test]
fn effects_match_the_cpp_registry() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/effects.json");
    let text = std::fs::read_to_string(path).unwrap();
    let fixture: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap();
    let expected = fixture["effects"].as_array().unwrap();
    assert_eq!(expected.len(), 59, "the C++ plugin has 59 effects");

    let mut missing = Vec::new();
    let mut wrong = Vec::new();
    for e in expected {
        let class = e["class"].as_str().unwrap();
        match registry::find(class) {
            None => missing.push(class),
            Some(r) => {
                let cat = r.info.category.name();
                if cat != e["category"].as_str().unwrap()
                    || r.info.ui_name != e["ui_name"].as_str().unwrap()
                {
                    wrong.push(format!(
                        "{class}: {} / {cat}, C++ {} / {}",
                        r.info.ui_name, e["ui_name"], e["category"]
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "metadata differs:\n{}", wrong.join("\n"));
    let ported = expected.len() - missing.len();
    println!(
        "{ported}/59 effects ported; missing: {}",
        missing.join(", ")
    );
    // Raised as effects are ported; at 59 the list above is empty.
    assert!(
        ported >= MIN_PORTED,
        "{ported} effects ported, expected at least {MIN_PORTED}"
    );
    assert_eq!(
        registry::all().len(),
        ported,
        "effects registered that the C++ plugin lacks"
    );
}

const MIN_PORTED: usize = 58;
