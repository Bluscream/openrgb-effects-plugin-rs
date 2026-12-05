//! Translations from the C++ plugin's Qt Linguist files (`i18n/*.ts`, embedded). Lookups go
//! by context (the C++ class, e.g. `"OpenRGBEffectPage"` or an effect's class name) and
//! source text, like `QCoreApplication::translate`; untranslated text stays English.

use quick_xml::Reader;
use quick_xml::events::Event;
use std::collections::HashMap;
use std::sync::{PoisonError, RwLock};

macro_rules! languages {
    ($($code:literal),* $(,)?) => {
        /// Language codes with a translation, as OpenRGB names them (`de_DE`, ...).
        pub const LANGUAGES: &[&str] = &[$($code),*];

        fn source(code: &str) -> Option<&'static str> {
            match code {
                $($code => Some(include_str!(concat!("../i18n/OpenRGB_EffectsEngine_", $code, ".ts"))),)*
                _ => None,
            }
        }
    };
}

languages!(
    "de_DE", "el_GR", "en_AU", "en_GB", "en_US", "es_ES", "fr_FR", "hr_HR", "it_IT", "ja_JP",
    "ko_KR", "ms_MY", "nb_NO", "pl_PL", "pt_BR", "ru_RU", "zh_CN", "zh_TW",
);

type Table = HashMap<(String, String), String>;

static CURRENT: RwLock<Option<(String, Table)>> = RwLock::new(None);

fn append(
    field: Option<&str>,
    text: &str,
    context: &mut String,
    src: &mut String,
    tr: &mut String,
) {
    match field {
        Some("name") => context.push_str(text),
        Some("source") => src.push_str(text),
        Some("translation") => tr.push_str(text),
        _ => {}
    }
}

/// Parses a `.ts` file: (context, source) -> translation, skipping empty, vanished and
/// obsolete entries.
#[must_use]
pub fn parse(ts: &str) -> HashMap<(String, String), String> {
    let mut reader = Reader::from_str(ts);
    let mut table = HashMap::new();
    let (mut context, mut src, mut tr) = (String::new(), String::new(), String::new());
    let mut field: Option<&'static str> = None;
    let mut skip = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"name" => {
                    field = Some("name");
                    context.clear();
                }
                b"source" => field = Some("source"),
                b"translation" => {
                    field = Some("translation");
                    skip = e.attributes().flatten().any(|a| {
                        a.key.as_ref() == b"type"
                            && matches!(a.value.as_ref(), b"vanished" | b"obsolete")
                    });
                }
                b"message" => {
                    src.clear();
                    tr.clear();
                    skip = false;
                }
                _ => {}
            },
            Ok(Event::Text(t)) => {
                let text = t
                    .decode()
                    .map(std::borrow::Cow::into_owned)
                    .unwrap_or_default();
                append(field, &text, &mut context, &mut src, &mut tr);
            }
            Ok(Event::GeneralRef(r)) => {
                // Entities arrive as separate events (quick-xml 0.38).
                let name = r
                    .decode()
                    .map(std::borrow::Cow::into_owned)
                    .unwrap_or_default();
                let text = match name.as_str() {
                    "amp" => "&".to_owned(),
                    "lt" => "<".to_owned(),
                    "gt" => ">".to_owned(),
                    "quot" => "\"".to_owned(),
                    "apos" => "'".to_owned(),
                    _ => r
                        .resolve_char_ref()
                        .ok()
                        .flatten()
                        .map(String::from)
                        .unwrap_or_default(),
                };
                append(field, &text, &mut context, &mut src, &mut tr);
            }
            Ok(Event::End(e)) => {
                if e.name().as_ref() == b"message" && !skip && !tr.is_empty() {
                    table.insert((context.clone(), src.clone()), tr.clone());
                }
                field = None;
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    table
}

/// Picks the language: `preferred` when a translation exists (OpenRGB's
/// `UserInterface.language`, `"default"` meaning none), else `system`. Returns the code in
/// use, `None` for English.
pub fn set_language(preferred: Option<&str>, system: Option<&str>) -> Option<String> {
    let code = [preferred, system]
        .into_iter()
        .flatten()
        .map(|c| c.replace('-', "_"))
        .find(|c| source(c).is_some());
    let mut current = CURRENT.write().unwrap_or_else(PoisonError::into_inner);
    if current.as_ref().map(|(c, _)| c) == code.as_ref() {
        return code;
    }
    *current = code
        .as_ref()
        .and_then(|c| source(c).map(|s| (c.clone(), parse(s))));
    code
}

/// The code of the language in use, `None` for English.
#[must_use]
pub fn language() -> Option<String> {
    CURRENT
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map(|(c, _)| c.clone())
}

/// `QCoreApplication::translate(context, text)`.
#[must_use]
pub fn tr(context: &str, text: &str) -> String {
    CURRENT
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|(_, t)| t.get(&(context.to_owned(), text.to_owned())).cloned())
        .unwrap_or_else(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_parses() {
        // Several C++ translations are sparse (en_AU has 34 entries); the full ones are large.
        let sizes: Vec<(&str, usize)> = LANGUAGES
            .iter()
            .map(|code| (*code, parse(source(code).unwrap()).len()))
            .collect();
        let size = |c: &str| sizes.iter().find(|(code, _)| *code == c).map_or(0, |s| s.1);
        assert!(size("de_DE") > 400 && size("zh_CN") > 400, "{sizes:?}");
        assert!(size("en_AU") >= 30, "{sizes:?}");
    }

    #[test]
    fn german_lookup_and_fallbacks() {
        let table = parse(source("de_DE").unwrap());
        assert_eq!(
            table
                .get(&("Comet".into(), "Comet".into()))
                .map(String::as_str),
            Some("Komet")
        );
        assert_eq!(
            set_language(Some("default"), Some("de-DE")).as_deref(),
            Some("de_DE"),
            "system locale when OpenRGB has none"
        );
        assert_eq!(tr("Fill", "Fill"), "Ausfüllen");
        assert_eq!(tr("Fill", "no such text"), "no such text");
        assert_eq!(set_language(Some("xx_XX"), None), None);
        assert_eq!(tr("Fill", "Fill"), "Fill");
    }
}
