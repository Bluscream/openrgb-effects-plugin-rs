//! Placeholder expansion (`NowPlayingFormat`): `{title}` `{artist}` `{album}` `{time}` (HH:mm),
//! `{{` / `}}` escapes, unknown placeholders kept, separators next to empty fields tidied.
//!
//! The tidy-up regexes are Qt's (PCRE2 without Unicode properties), so `\s` is ASCII
//! whitespace including vertical tab.

use crate::services::LocalTime;
use regex::Regex;
use std::sync::LazyLock;

/// The fields a format can show (`NowPlayingFormat::Fields`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fields {
    /// Track title
    pub title: String,
    /// Artist
    pub artist: String,
    /// Album
    pub album: String,
}

/// PCRE2's ASCII `\s`.
const WS: &str = r"[\t\n\x0B\f\r ]";

static DOUBLE_SEP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("{WS}+([-|:/]){WS}+[-|:/]{WS}+")).expect("valid regex"));
static DANGLING_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^{WS}*[-|:/]{WS}+")).expect("valid regex"));
// PCRE's `$` also matches before a final newline; the trailing `\s*` already absorbs it.
static DANGLING_END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("{WS}+[-|:/]{WS}*$")).expect("valid regex"));
static SPACES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("{WS}{{2,}}")).expect("valid regex"));

/// `QString::trimmed`.
fn trimmed(s: &str) -> &str {
    s.trim_matches(char::is_whitespace)
}

/// The value of a known placeholder key (already trimmed and lowercased).
fn field<'a>(key: &str, fields: &'a Fields, time: &'a str) -> Option<&'a str> {
    match key {
        "title" => Some(&fields.title),
        "artist" => Some(&fields.artist),
        "album" => Some(&fields.album),
        "time" => Some(time),
        _ => None,
    }
}

/// `NowPlayingFormat::Format`.
#[must_use]
pub fn format(format: &str, fields: &Fields, now: LocalTime) -> String {
    let time = format!("{:02}:{:02}", now.hour, now.minute);
    let chars: Vec<char> = format.chars().collect();
    let mut out = String::with_capacity(format.len() + 64);
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if (ch == '{' || ch == '}') && chars.get(i + 1) == Some(&ch) {
            out.push(ch);
            i += 2;
            continue;
        }
        if ch == '{'
            && let Some(rel) = chars[i + 1..].iter().position(|c| *c == '}')
        {
            let close = i + 1 + rel;
            let key: String = chars[i + 1..close].iter().collect();
            if let Some(v) = field(&trimmed(&key).to_lowercase(), fields, &time) {
                out.push_str(v);
                i = close + 1;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    let out = DOUBLE_SEP.replace_all(&out, " $1 ");
    let out = DANGLING_START.replace_all(&out, "");
    let out = DANGLING_END.replace_all(&out, "");
    let out = SPACES.replace_all(&out, " ");
    trimmed(&out).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The C++ unit test table (`tst_nowplaying.cpp`, `format_data`).
    #[test]
    fn matches_the_cpp_cases() {
        let cases = [
            ("{artist} - {title}", "T", "A", "", "A - T"),
            ("{artist} - {title}", "T", "", "", "T"),
            ("{artist} - {title}", "", "", "", ""),
            ("It is {time}", "", "", "", "It is 09:05"),
            ("{{title}} {title}", "T", "", "", "{title} T"),
            ("{foo} x", "", "", "", "{foo} x"),
            ("{ Title }", "T", "", "", "T"),
            ("Now: {title} | {album}", "T", "", "", "Now: T"),
            ("{artist} - {album} - {title}", "T", "A", "", "A - T"),
            ("Hello world", "", "", "", "Hello world"),
        ];
        let now = LocalTime {
            hour: 9,
            minute: 5,
            ..LocalTime::default()
        };
        for (fmt, title, artist, album, expected) in cases {
            let fields = Fields {
                title: title.into(),
                artist: artist.into(),
                album: album.into(),
            };
            assert_eq!(format(fmt, &fields, now), expected, "format {fmt:?}");
        }
    }

    #[test]
    fn unclosed_braces_stay() {
        assert_eq!(
            format("a {title", &Fields::default(), LocalTime::default()),
            "a {title"
        );
        assert_eq!(
            format("}}x{{", &Fields::default(), LocalTime::default()),
            "}x{"
        );
    }
}
