//! `literaw://preset-thumb/{sessionId}/{presetId}?a={amount}` (SPEC-L01 REQ-L01-19, IPC §2).

use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use literaw_core::graph::default_registry;
use literaw_core::params::{DevelopParams, params_hash_all};
use literaw_io::sidecar::write_atomic;
use literaw_preset::PresetLibrary;
use tauri::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use tauri::http::{HeaderValue, Response, StatusCode, Uri};
use tokio_util::sync::CancellationToken;

use super::commands::load;
use super::plan::Preset;
use crate::ipc::error::ErrorCode;
use crate::ipc::version::SessionRegistry;
use crate::session::edit_session::{EditSession, Pixels};
use crate::session::thumbnail::{Pass, PriorityGate, Rgba8Image, render_thumbnail};

const EDGE: u32 = 256;
const CACHE_BYTES: u64 = 64 << 20;
const JPEG_QUALITY: i32 = 85;
/// Session id of the URL when no image is open.
const NO_SESSION: &str = "_";

const PLACEHOLDER: &str = concat!(
    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 3 2">"#,
    r##"<rect width="3" height="2" fill="#2b2b2b"/></svg>"##
);

/// The passes that render params on a level of the session's pyramid; `None` if it cannot.
pub type ThumbPasses =
    dyn Fn(&EditSession, &DevelopParams) -> Option<Vec<Pass>> + Send + Sync + 'static;

pub struct PresetThumbs {
    passes: Option<Arc<ThumbPasses>>,
    cache: DiskCache,
    /// Session and `paramsVersion` asked for last; an older version is not worth rendering.
    latest: Mutex<Option<(String, u32, CancellationToken)>>,
}

impl PresetThumbs {
    /// `cache_dir` belongs to this cache alone. Without `passes`, images get the placeholder.
    #[must_use]
    pub fn new(cache_dir: PathBuf, passes: Option<Arc<ThumbPasses>>) -> Self {
        Self {
            passes,
            cache: DiskCache {
                dir: cache_dir,
                max: CACHE_BYTES,
                total: Mutex::default(),
            },
            latest: Mutex::default(),
        }
    }

    /// Cancelled when the image is closed or a thumbnail of newer params is asked for.
    fn token(&self, session: &str, rev: u32, closed: &CancellationToken) -> CancellationToken {
        let mut latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((id, at, token)) = latest.as_ref() {
            if id == session && *at == rev && !token.is_cancelled() {
                return token.clone();
            }
            token.cancel();
        }
        let token = closed.child_token();
        *latest = Some((session.to_owned(), rev, token.clone()));
        token
    }

    fn jpeg(
        &self,
        gate: &PriorityGate,
        session: Arc<EditSession>,
        preset: &Preset,
        amount: u8,
    ) -> Option<Vec<u8>> {
        let passes = self.passes.as_ref()?;
        let Pixels { pyramid, closed } = session.pixels()?.clone();
        // A copy, so edits do not wait for this.
        let store = session.store().clone();
        let params = preset.params(&session, &store, None, amount).ok()?;
        let key = cache_key(&session, store.get(), preset, amount, &params);
        if let Some(jpeg) = self.cache.get(&key) {
            return Some(jpeg);
        }
        let cancel = self.token(session.id(), store.rev(), &closed);
        let passes = passes(&session, &params)?;
        // The render may wait long; it must not keep a closed image open.
        drop(session);
        let image = render_thumbnail(gate, &pyramid, EDGE, &passes, &cancel).ok()?;
        let jpeg = encode(&image)
            .inspect_err(|err| tracing::warn!(error = %err, "preset thumbnail not encoded"))
            .ok()?;
        self.cache.put(&key, &jpeg);
        Some(jpeg)
    }
}

/// Answers one request. Blocks on the disk and the render.
#[must_use]
pub fn respond(
    thumbs: &PresetThumbs,
    sessions: &SessionRegistry,
    library: &PresetLibrary,
    uri: &Uri,
) -> Response<Vec<u8>> {
    route(thumbs, sessions, library, uri).unwrap_or_else(|| {
        let mut response = Response::new(Vec::new());
        *response.status_mut() = StatusCode::NOT_FOUND;
        response
    })
}

/// `None` = 404.
fn route(
    thumbs: &PresetThumbs,
    sessions: &SessionRegistry,
    library: &PresetLibrary,
    uri: &Uri,
) -> Option<Response<Vec<u8>>> {
    let mut parts = uri.path().split('/').filter(|p| !p.is_empty());
    // On WebView2 the route is the first path segment, not the host.
    if uri.host() != Some("preset-thumb") {
        parts.next().filter(|p| *p == "preset-thumb")?;
    }
    let (session_id, preset_id) = (parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let amount = uri
        .query()?
        .split('&')
        .find_map(|kv| kv.strip_prefix("a="))?
        .parse::<u8>()
        .ok()
        .filter(|a| *a <= 200)?;
    let session = match session_id {
        NO_SESSION => None,
        id => Some(sessions.get(id).ok()?),
    };
    let preset = match load(library, preset_id) {
        Ok(preset) => preset,
        Err(err) if err.code == ErrorCode::NotFound => return None,
        Err(_) => return Some(placeholder()),
    };
    let image = if let Some(session) = session {
        thumbs
            .jpeg(sessions.gate(), session, &preset, amount)
            .map(|jpeg| reply("image/jpeg", jpeg))
    } else {
        let sample = library.thumbnail(preset_id).ok().flatten();
        sample.and_then(|bytes| Some(reply(image_type(&bytes)?, bytes)))
    };
    Some(image.unwrap_or_else(placeholder))
}

fn placeholder() -> Response<Vec<u8>> {
    reply("image/svg+xml", PLACEHOLDER.into())
}

fn reply(content_type: &'static str, body: Vec<u8>) -> Response<Vec<u8>> {
    let mut response = Response::new(body);
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// By content: the file comes from a pack.
fn image_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

/// REQ-L01-19, plus the image itself and P(amount), which also depends on the LUTs installed.
fn cache_key(
    session: &EditSession,
    before: &DevelopParams,
    preset: &Preset,
    amount: u8,
    params: &DevelopParams,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&params_hash_all(before));
    hasher.update(&params_hash_all(params));
    hasher.update(&preset.digest);
    hasher.update(&[amount]);
    for node in default_registry().nodes {
        hasher.update(node.id.0.as_bytes());
        hasher.update(&node.impl_version.to_le_bytes());
    }
    // The file may be replaced under the same id.
    if let Some(meta) = session.image_path().and_then(|p| fs::metadata(p).ok()) {
        let modified = meta.modified().ok();
        hasher.update(format!("{} {modified:?}", meta.len()).as_bytes());
    }
    hasher.update(session.image_id().as_bytes());
    hasher.finalize().to_hex().to_string()
}

fn encode(image: &Rgba8Image) -> turbojpeg::Result<Vec<u8>> {
    let mut compressor = turbojpeg::Compressor::new()?;
    compressor.set_quality(JPEG_QUALITY)?;
    let width = image.w as usize;
    compressor.compress_to_vec(turbojpeg::Image {
        pixels: image.data.as_slice(),
        width,
        pitch: width * 4,
        height: image.h as usize,
        format: turbojpeg::PixelFormat::RGBA,
    })
}

/// JPEG files by key; the modification time is the time of last use.
struct DiskCache {
    dir: PathBuf,
    max: u64,
    /// Bytes on disk; `None` until the first write counts them.
    total: Mutex<Option<u64>>,
}

impl DiskCache {
    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.jpg"))
    }

    fn get(&self, key: &str) -> Option<Vec<u8>> {
        let path = self.path(key);
        let bytes = fs::read(&path).ok()?;
        if let Ok(file) = File::options().write(true).open(&path) {
            let _ = file.set_modified(SystemTime::now());
        }
        Some(bytes)
    }

    /// A failed write only costs a render next time.
    fn put(&self, key: &str, bytes: &[u8]) {
        let mut total = self.total.lock().unwrap_or_else(PoisonError::into_inner);
        let wrote = fs::create_dir_all(&self.dir).is_ok()
            && write_atomic(&self.path(key), bytes, false)
                .inspect_err(|err| tracing::warn!(error = %err, "preset thumbnail not cached"))
                .is_ok();
        if !wrote {
            return;
        }
        *total = total.map(|t| t + bytes.len() as u64);
        if total.is_none_or(|t| t > self.max) {
            *total = Some(self.evict());
        }
    }

    /// Over the limit, deletes the least recently used files down to 90 %. Returns the bytes left.
    fn evict(&self) -> u64 {
        let mut files: Vec<_> = fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                let meta = fs::metadata(&path).ok()?;
                (path.extension()? == "jpg").then_some((meta.modified().ok()?, meta.len(), path))
            })
            .collect();
        let mut total = files.iter().map(|(_, len, _)| len).sum();
        if total <= self.max {
            return total;
        }
        files.sort_unstable();
        for (_, len, path) in files {
            if total <= self.max / 10 * 9 {
                break;
            }
            if fs::remove_file(path).is_ok() {
                total -= len;
            }
        }
        total
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::time::Duration;

    // TC-INT-PRESET-005 (cache limit): the least recently used thumbnails go first.
    #[test]
    fn cache_drops_the_least_recently_used() {
        let dir = tempfile::tempdir().unwrap();
        let cache = |max| DiskCache {
            dir: dir.path().join("c"),
            max,
            total: Mutex::default(),
        };
        let lru = cache(100);
        for (age, key) in [(3, "a"), (2, "b"), (1, "c")] {
            lru.put(key, &[0; 30]);
            let file = File::options().write(true).open(lru.path(key)).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_mins(age))
                .unwrap();
        }
        assert_eq!(lru.get("a").unwrap().len(), 30);
        lru.put("d", &[0; 30]);
        assert!(lru.get("b").is_none());
        for key in ["a", "c", "d"] {
            assert!(lru.get(key).is_some(), "{key}");
        }
        // A new process counts what is on disk.
        cache(60).put("e", &[0; 10]);
        assert!(fs::read_dir(&lru.dir).unwrap().count() < 4);
    }
}
