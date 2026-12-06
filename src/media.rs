//! What the system plays (`NowPlayingService`): a worker thread polls the media session once a
//! second, fetches the album art for new tracks, extracts its palette and publishes snapshots.
//! Windows reads the Global System Media Transport Controls, Linux the MPRIS players on the
//! session bus (`openrgb-effects-mpris`); other platforms report nothing.

use effects_core::palette::{PALETTE_SIZE, Rgba, extract_for_lighting};
use effects_core::services::{MediaService, NowPlaying, Thumbnail};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

const POLL_INTERVAL_MS: u64 = 1000;
const STOP_SLICE_MS: u64 = 50;

/// One poll: the snapshot without palette, and the art when asked for.
#[derive(Debug, Default)]
struct Query {
    info: NowPlaying,
    art: Option<Rgba>,
}

impl Query {
    fn same_track(&self, other: &Self) -> bool {
        self.info.valid == other.info.valid
            && self.info.title == other.info.title
            && self.info.artist == other.info.artist
            && self.info.album == other.info.album
    }
}

/// Called after every published change (track, art or play state).
pub type OnChange = Box<dyn Fn() + Send + Sync>;

/// The shared now-playing source.
pub struct MediaPoller {
    current: Arc<Mutex<NowPlaying>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl MediaPoller {
    /// Starts polling; `on_change` runs on the worker thread after each publish.
    #[must_use]
    pub fn start(on_change: OnChange) -> Self {
        let current = Arc::new(Mutex::new(NowPlaying::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (c, s) = (Arc::clone(&current), Arc::clone(&stop));
        let worker = std::thread::Builder::new()
            .name("NowPlayingService".into())
            .spawn(move || run(&c, &s, &on_change))
            .ok();
        Self {
            current,
            stop,
            worker,
        }
    }
}

impl Drop for MediaPoller {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

impl MediaService for MediaPoller {
    fn snapshot(&self) -> NowPlaying {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

fn run(current: &Mutex<NowPlaying>, stop: &AtomicBool, on_change: &OnChange) {
    // No RoInitialize: windows-rs joins the implicit MTA when activation needs it.
    let mut last = Query::default();
    while !stop.load(Ordering::Relaxed) {
        let Some(mut q) = query(false) else {
            break;
        };
        // Art only for a new track, or while it is still missing (players often publish it
        // a moment after the title).
        let new_track = !q.same_track(&last);
        let need_art = q.info.valid && (new_track || last.art.is_none());
        if need_art {
            if let Some(with_art) = query(true) {
                q.art = with_art.art;
            }
        } else {
            q.art = last.art.take();
        }
        let art_changed = need_art && q.art.is_some();
        if new_track || art_changed || q.info.playing != last.info.playing {
            (q.info.palette, q.info.thumbnail) = if art_changed || new_track {
                (
                    q.art
                        .as_ref()
                        .map(|a| extract_for_lighting(a, PALETTE_SIZE))
                        .unwrap_or_default(),
                    q.art.as_ref().map(thumbnail).unwrap_or_default(),
                )
            } else {
                (last.info.palette.clone(), last.info.thumbnail.clone())
            };
            *current.lock().unwrap_or_else(PoisonError::into_inner) = q.info.clone();
            last = q;
            on_change();
        } else {
            last.art = q.art;
        }
        let mut waited = 0;
        while waited < POLL_INTERVAL_MS && !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(STOP_SLICE_MS));
            waited += STOP_SLICE_MS;
        }
    }
}

/// Environment variable naming a JSON file that replaces the system's media session, for
/// screenshots and tests: `{"title": "...", "artist": "...", "album": "...", "art": "x.png"}`
/// (`art` relative to the JSON file, optional). Unset in normal use.
const FAKE_ENV: &str = "OPENRGB_EFFECTS_FAKE_NOW_PLAYING";

/// The fake session from [`FAKE_ENV`], or the platform backend.
fn query(want_art: bool) -> Option<Query> {
    match std::env::var_os(FAKE_ENV) {
        Some(path) => Some(fake(std::path::Path::new(&path), want_art)),
        None => backend::query(want_art),
    }
}

/// Reads the fake session; an empty one when the file is missing or malformed.
fn fake(path: &std::path::Path, want_art: bool) -> Query {
    let Some(json) = std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
    else {
        return Query::default();
    };
    let text = |k: &str| {
        json.get(k)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let art = if want_art {
        json.get("art")
            .and_then(|v| v.as_str())
            .map(|a| path.parent().unwrap_or(path).join(a))
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| decode(&b))
    } else {
        None
    };
    Query {
        info: NowPlaying {
            valid: true,
            playing: true,
            title: text("title"),
            artist: text("artist"),
            album: text("album"),
            ..NowPlaying::default()
        },
        art,
    }
}

/// Side of the album-art thumbnail shown in the effect headers, in pixels.
const THUMB_SIZE: u32 = 64;

/// A `THUMB_SIZE` square copy of the art for display (stretched, like a scaled `QLabel`).
fn thumbnail(art: &Rgba) -> Thumbnail {
    let (Ok(w), Ok(h)) = (u32::try_from(art.width), u32::try_from(art.height)) else {
        return Thumbnail::default();
    };
    let Some(img) = image::RgbaImage::from_raw(w, h, art.data.clone()) else {
        return Thumbnail::default();
    };
    let small = image::imageops::resize(
        &img,
        THUMB_SIZE,
        THUMB_SIZE,
        image::imageops::FilterType::Triangle,
    );
    Thumbnail {
        width: THUMB_SIZE,
        height: THUMB_SIZE,
        rgba: small.into_raw(),
    }
}

/// Decodes album art bytes (PNG, JPEG, BMP, GIF, WebP).
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))] // backends with art
fn decode(bytes: &[u8]) -> Option<Rgba> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some(Rgba {
        width: usize::try_from(w).ok()?,
        height: usize::try_from(h).ok()?,
        data: img.into_raw(),
    })
}

#[cfg(windows)]
mod backend {
    use super::{Query, decode};
    use effects_core::services::NowPlaying;
    use std::time::Duration;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
    use windows::core::{Interface, RuntimeType};
    use windows_future::{AsyncStatus, IAsyncOperation};

    const ASYNC_TIMEOUT_MS: u64 = 3000;
    const ASYNC_SLICE_MS: u64 = 5;
    const MAX_ART_BYTES: u64 = 8 * 1024 * 1024;

    /// Bounded wait for a `WinRT` operation (cancelled after three seconds).
    fn wait<T: RuntimeType + 'static>(op: &IAsyncOperation<T>) -> Option<T> {
        let mut waited = 0;
        let mut status = AsyncStatus::Started;
        while waited < ASYNC_TIMEOUT_MS {
            status = op.Status().ok()?;
            if status != AsyncStatus::Started {
                break;
            }
            std::thread::sleep(Duration::from_millis(ASYNC_SLICE_MS));
            waited += ASYNC_SLICE_MS;
        }
        if status != AsyncStatus::Completed {
            let _ = op.Cancel();
            return None;
        }
        op.GetResults().ok()
    }

    fn thumbnail(reference: &IRandomAccessStreamReference) -> Option<super::Rgba> {
        let stream = wait(&reference.OpenReadAsync().ok()?)?;
        let size = stream.Size().ok()?;
        if size == 0 || size > MAX_ART_BYTES {
            return None;
        }
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
        let count = u32::try_from(size).ok()?;
        let load: IAsyncOperation<u32> = reader.LoadAsync(count).ok()?.cast().ok()?;
        let loaded = wait(&load)?;
        let mut bytes = vec![0u8; usize::try_from(loaded).ok()?];
        reader.ReadBytes(&mut bytes).ok()?;
        decode(&bytes)
    }

    /// The current session (`NowPlayingBackend::Query`); `None` only when no backend exists.
    #[allow(clippy::unnecessary_wraps)] // the other platforms' backend has none
    pub fn query(want_art: bool) -> Option<Query> {
        Some(session(want_art).unwrap_or_default())
    }

    fn session(want_art: bool) -> Option<Query> {
        let manager = wait(&Manager::RequestAsync().ok()?)?;
        let session = manager.GetCurrentSession().ok()?;
        let props = wait(&session.TryGetMediaPropertiesAsync().ok()?)?;
        let status = session
            .GetPlaybackInfo()
            .and_then(|p| p.PlaybackStatus())
            .unwrap_or(Status::Closed);
        let text = |r: windows::core::Result<windows::core::HSTRING>| {
            r.map(|s| s.to_string_lossy()).unwrap_or_default()
        };
        let info = NowPlaying {
            valid: true,
            playing: status == Status::Playing,
            title: text(props.Title()),
            artist: text(props.Artist()),
            album: text(props.AlbumTitle()),
            palette: Vec::new(),
            thumbnail: effects_core::services::Thumbnail::default(),
        };
        let art = if want_art {
            props.Thumbnail().ok().as_ref().and_then(thumbnail)
        } else {
            None
        };
        Some(Query { info, art })
    }
}

#[cfg(target_os = "linux")]
mod backend {
    use super::{Query, decode};
    use effects_core::services::NowPlaying;
    use openrgb_effects_mpris::Mpris;
    use std::cell::RefCell;
    use std::time::Duration;

    /// Per D-Bus call; a poll makes at most two calls per player plus one.
    const CALL_TIMEOUT_MS: u64 = 500;

    thread_local! {
        // Only the poller thread queries; the connection lives as long as it does.
        static BUS: RefCell<Mpris> = RefCell::new(Mpris::new(Duration::from_millis(CALL_TIMEOUT_MS)));
    }

    /// The active MPRIS player (`NowPlayingMpris`); an empty snapshot when there is none.
    #[allow(clippy::unnecessary_wraps)] // same signature as the other backends
    pub fn query(want_art: bool) -> Option<Query> {
        let track = BUS.with(|b| b.borrow_mut().query(want_art));
        let Some(t) = track else {
            return Some(Query::default());
        };
        let art = t.art.as_deref().and_then(decode);
        Some(Query {
            info: NowPlaying {
                valid: true,
                playing: t.playing,
                title: t.title,
                artist: t.artist,
                album: t.album,
                palette: Vec::new(),
                thumbnail: effects_core::services::Thumbnail::default(),
            },
            art,
        })
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod backend {
    use super::Query;

    /// No media backend on this platform (`NowPlayingNone`): the worker stops.
    pub fn query(_want_art: bool) -> Option<Query> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::fake;

    #[test]
    fn fake_session_reads_json_and_art() {
        let dir = std::env::temp_dir().join(format!("effects-fake-np-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let mut art = Vec::new();
        image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]))
            .write_to(&mut std::io::Cursor::new(&mut art), image::ImageFormat::Png)
            .expect("png");
        std::fs::write(dir.join("art.png"), art).expect("write art");
        let json = dir.join("np.json");
        std::fs::write(
            &json,
            r#"{"title": "T", "artist": "A", "album": "B", "art": "art.png"}"#,
        )
        .expect("write json");
        let q = fake(&json, true);
        assert!(q.info.valid && q.info.playing);
        assert_eq!(
            (
                q.info.title.as_str(),
                q.info.artist.as_str(),
                q.info.album.as_str()
            ),
            ("T", "A", "B")
        );
        assert_eq!(q.art.map(|a| (a.width, a.height)), Some((2, 2)));
        assert!(!fake(&dir.join("missing.json"), true).info.valid);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
