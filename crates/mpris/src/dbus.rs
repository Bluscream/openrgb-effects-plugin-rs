//! The session bus side: list the players, read their status and metadata. Every call has a
//! method timeout, so a hung player cannot stall the poller.

use super::{Status, Track, art_source, join_artists, pick, players, read_art};
use std::collections::HashMap;
use std::time::Duration;
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedValue, Value};

const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";

/// A session bus connection, reused across polls and dropped after a failure.
pub struct Mpris {
    conn: Option<Connection>,
    timeout: Duration,
}

impl std::fmt::Debug for Mpris {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mpris")
            .field("connected", &self.conn.is_some())
            .finish_non_exhaustive()
    }
}

impl Mpris {
    /// Not connected yet; every D-Bus call gives up after `timeout`.
    #[must_use]
    pub fn new(timeout: Duration) -> Self {
        Self {
            conn: None,
            timeout,
        }
    }

    /// The active player's track (`None`: no session bus or no player). Reads the art only
    /// when `want_art`.
    pub fn query(&mut self, want_art: bool) -> Option<Track> {
        if self.conn.is_none() {
            self.conn = zbus::blocking::connection::Builder::session()
                .ok()?
                .method_timeout(self.timeout)
                .build()
                .ok();
        }
        let conn = self.conn.as_ref()?;
        let result = read(conn, want_art);
        if result.is_err() {
            // Reconnect next time (the bus may have restarted).
            self.conn = None;
        }
        result.ok().flatten()
    }
}

fn read(conn: &Connection, want_art: bool) -> zbus::Result<Option<Track>> {
    let names: Vec<String> = conn
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "ListNames",
            &(),
        )?
        .body()
        .deserialize()?;
    let list = players(&names);
    // A player that does not answer counts as stopped rather than failing the poll.
    let statuses: Vec<Status> = list
        .iter()
        .map(|p| {
            property(conn, p, "PlaybackStatus")
                .ok()
                .and_then(|v| string(&v))
                .map_or(Status::Stopped, |s| Status::parse(&s))
        })
        .collect();
    let Some(i) = pick(&statuses) else {
        return Ok(None);
    };
    let meta: HashMap<String, OwnedValue> = property(conn, &list[i], "Metadata")
        .ok()
        .and_then(|v| HashMap::try_from(v).ok())
        .unwrap_or_default();
    let text = |key: &str| meta.get(key).and_then(|v| string(v)).unwrap_or_default();
    let artists = meta.get("xesam:artist").map(strings).unwrap_or_default();
    let mut track = Track {
        playing: statuses[i] == Status::Playing,
        title: text("xesam:title"),
        artist: join_artists(&artists),
        album: text("xesam:album"),
        art_url: text("mpris:artUrl"),
        art: None,
    };
    if want_art {
        track.art = read_art(&art_source(&track.art_url));
    }
    Ok(Some(track))
}

fn property(conn: &Connection, dest: &str, name: &str) -> zbus::Result<OwnedValue> {
    conn.call_method(
        Some(dest),
        PLAYER_PATH,
        Some("org.freedesktop.DBus.Properties"),
        "Get",
        &(PLAYER_IFACE, name),
    )?
    .body()
    .deserialize()
}

/// A string value (also through a variant).
fn string(v: &Value<'_>) -> Option<String> {
    match v {
        Value::Str(s) => Some(s.to_string()),
        Value::ObjectPath(p) => Some(p.to_string()),
        Value::Value(inner) => string(inner),
        _ => None,
    }
}

/// A string or an array of strings (`xesam:artist` is `as`; some players send `s`).
fn strings(v: &OwnedValue) -> Vec<String> {
    fn walk(v: &Value<'_>) -> Vec<String> {
        match v {
            Value::Array(a) => a.iter().filter_map(string).collect(),
            Value::Value(inner) => walk(inner),
            other => string(other).into_iter().collect(),
        }
    }
    walk(v)
}
