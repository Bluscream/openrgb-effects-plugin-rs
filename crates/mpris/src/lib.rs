//! Now playing on Linux over MPRIS (`org.mpris.MediaPlayer2.*` on the session bus), in pure
//! Rust (zbus, no libdbus). [`query`] picks the active player (the first one playing, else the
//! first one listed), reads its playback status and track metadata and, when asked, the album
//! art bytes of a `file://` art URL. Remote (`http(s)://`) art is skipped: the plugin has no
//! HTTP client.
//!
//! The parsing and selection rules are plain functions, tested on every platform; the D-Bus
//! part only compiles on Linux.

use std::path::PathBuf;

/// Largest album art file read.
pub const MAX_ART_BYTES: u64 = 8 * 1024 * 1024;
/// Bus name prefix of MPRIS players.
pub const PLAYER_PREFIX: &str = "org.mpris.MediaPlayer2.";

/// One poll of the active player.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Track {
    /// `PlaybackStatus` is `Playing`
    pub playing: bool,
    /// `xesam:title`
    pub title: String,
    /// `xesam:artist`, joined with ", "
    pub artist: String,
    /// `xesam:album`
    pub album: String,
    /// `mpris:artUrl`, as published
    pub art_url: String,
    /// The encoded art (PNG, JPEG, ...) when asked for and readable
    pub art: Option<Vec<u8>>,
}

/// `PlaybackStatus` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// "Playing"
    Playing,
    /// "Paused"
    Paused,
    /// "Stopped", or anything unknown
    Stopped,
}

impl Status {
    /// Parses a `PlaybackStatus` string; unknown values count as stopped.
    #[must_use]
    pub fn parse(s: &str) -> Self {
        match s {
            "Playing" => Self::Playing,
            "Paused" => Self::Paused,
            _ => Self::Stopped,
        }
    }
}

/// Index of the player to show: the first playing one, else the first one.
#[must_use]
pub fn pick(statuses: &[Status]) -> Option<usize> {
    statuses
        .iter()
        .position(|s| *s == Status::Playing)
        .or(if statuses.is_empty() { None } else { Some(0) })
}

/// The MPRIS players among the bus names, sorted so the choice is stable.
#[must_use]
pub fn players(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = names
        .iter()
        .filter(|n| n.starts_with(PLAYER_PREFIX) && n.len() > PLAYER_PREFIX.len())
        .cloned()
        .collect();
    out.sort();
    out
}

/// `xesam:artist` as one line: non-empty names joined with ", ".
#[must_use]
pub fn join_artists(artists: &[String]) -> String {
    artists
        .iter()
        .map(|a| a.trim())
        .filter(|a| !a.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Where album art comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtSource {
    /// A local file (`file://` URL, percent-decoded)
    File(PathBuf),
    /// A remote URL (not fetched)
    Remote(String),
    /// Empty or unsupported
    None,
}

/// Classifies `mpris:artUrl`.
#[must_use]
pub fn art_source(url: &str) -> ArtSource {
    let url = url.trim();
    if let Some(rest) = strip_prefix_ci(url, "file://") {
        // file:///path or file://localhost/path; other hosts are not local.
        let path = if rest.starts_with('/') {
            rest
        } else if let Some(p) = strip_prefix_ci(rest, "localhost/") {
            &rest[rest.len() - p.len() - 1..]
        } else {
            return ArtSource::None;
        };
        let path = path.split(['?', '#']).next().unwrap_or_default();
        let decoded = percent_encoding::percent_decode_str(path).decode_utf8_lossy();
        if decoded.is_empty() {
            return ArtSource::None;
        }
        return ArtSource::File(PathBuf::from(decoded.into_owned()));
    }
    if strip_prefix_ci(url, "http://").is_some() || strip_prefix_ci(url, "https://").is_some() {
        return ArtSource::Remote(url.to_owned());
    }
    ArtSource::None
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &s[prefix.len()..])
}

/// Reads a local art file, refusing anything larger than [`MAX_ART_BYTES`].
#[must_use]
pub fn read_art(source: &ArtSource) -> Option<Vec<u8>> {
    let ArtSource::File(path) = source else {
        return None;
    };
    let size = std::fs::metadata(path).ok()?.len();
    if size == 0 || size > MAX_ART_BYTES {
        return None;
    }
    std::fs::read(path).ok()
}

#[cfg(target_os = "linux")]
mod dbus;

#[cfg(target_os = "linux")]
pub use dbus::Mpris;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_parse() {
        assert_eq!(Status::parse("Playing"), Status::Playing);
        assert_eq!(Status::parse("Paused"), Status::Paused);
        assert_eq!(Status::parse("Stopped"), Status::Stopped);
        assert_eq!(Status::parse("weird"), Status::Stopped);
    }

    #[test]
    fn the_playing_player_wins_else_the_first() {
        use Status::{Paused, Playing, Stopped};
        assert_eq!(pick(&[Paused, Stopped, Playing, Playing]), Some(2));
        assert_eq!(pick(&[Stopped, Paused]), Some(0));
        assert_eq!(pick(&[]), None);
    }

    #[test]
    fn only_mpris_names_sorted() {
        let names = [
            "org.mpris.MediaPlayer2.vlc",
            "org.freedesktop.DBus",
            ":1.42",
            "org.mpris.MediaPlayer2.firefox.instance_1_23",
            "org.mpris.MediaPlayer2.",
        ]
        .map(String::from);
        assert_eq!(
            players(&names),
            vec![
                "org.mpris.MediaPlayer2.firefox.instance_1_23".to_owned(),
                "org.mpris.MediaPlayer2.vlc".to_owned()
            ]
        );
    }

    #[test]
    fn artists_join() {
        let a = ["Daft Punk", " ", "Pharrell Williams "].map(String::from);
        assert_eq!(join_artists(&a), "Daft Punk, Pharrell Williams");
        assert_eq!(join_artists(&[]), "");
    }

    #[test]
    fn art_urls_classify() {
        assert_eq!(
            art_source("file:///home/me/My%20Music/cover%C3%A9.jpg"),
            ArtSource::File(PathBuf::from("/home/me/My Music/coveré.jpg"))
        );
        assert_eq!(
            art_source("FILE://localhost/tmp/a.png?x=1"),
            ArtSource::File(PathBuf::from("/tmp/a.png"))
        );
        assert_eq!(art_source("file://otherhost/a.png"), ArtSource::None);
        assert_eq!(
            art_source("https://i.scdn.co/image/ab67"),
            ArtSource::Remote("https://i.scdn.co/image/ab67".into())
        );
        assert_eq!(art_source(""), ArtSource::None);
        assert_eq!(art_source("data:image/png;base64,AAAA"), ArtSource::None);
    }

    #[test]
    fn art_files_are_read_with_a_cap() {
        let dir = std::env::temp_dir().join(format!("mpris-art-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let small = dir.join("small.bin");
        std::fs::write(&small, [1u8, 2, 3]).unwrap();
        assert_eq!(read_art(&ArtSource::File(small)), Some(vec![1, 2, 3]));
        let empty = dir.join("empty.bin");
        std::fs::write(&empty, []).unwrap();
        assert_eq!(read_art(&ArtSource::File(empty)), None);
        assert_eq!(read_art(&ArtSource::File(dir.join("missing"))), None);
        assert_eq!(read_art(&ArtSource::Remote("http://x".into())), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
