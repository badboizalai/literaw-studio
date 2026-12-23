//! `AiResultCache`: analysis results on disk (REQ-M02-20). `literaw-core` implements
//! `AiCachePort` for it (CHG-0037); the keys come from SPEC-P02 and are never computed here.
//!
//! One file per key, `<dir>/<hex[..2]>/<hex>.lrai`: a 64-byte header and a zstd frame with a
//! checksum. Header, little-endian: magic `LRAI`, version u16, task u8, payload kind u8, key,
//! payload length u64, creation time u64, 8 zero bytes. The port carries neither task nor payload
//! kind, so both are 0.

mod index;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::runtime::AiError;

const MAGIC: &[u8; 4] = b"LRAI";
const VERSION: u16 = 1;
const HEADER: usize = 64;
const ZSTD_LEVEL: i32 = 3;
/// Bounds the allocation a damaged header can ask for; masks are a few MB.
const MAX_PAYLOAD: usize = 256 << 20;
const EXT: &str = "lrai";

/// Persistent LRU cache bounded by the bytes of its files.
pub struct AiResultCache {
    dir: PathBuf,
    db: PathBuf,
    max_bytes: u64,
    /// Serialises the calls, so that no `put` overlaps a purge or an eviction.
    lock: Mutex<()>,
}

impl AiResultCache {
    /// `db` is the SQLite file shared with the thumbnail cache; `max_bytes` is `cache.ai_max_mb`.
    ///
    /// # Errors
    /// `dir` cannot be created. A broken index only costs eviction and is logged.
    pub fn open(
        dir: impl Into<PathBuf>,
        db: impl Into<PathBuf>,
        max_bytes: u64,
    ) -> Result<Self, AiError> {
        let cache = Self {
            dir: dir.into(),
            db: db.into(),
            max_bytes,
            lock: Mutex::new(()),
        };
        fs::create_dir_all(&cache.dir).map_err(|e| io_error(&e))?;
        cache.reconcile();
        Ok(cache)
    }

    /// The payload stored under `key`; a damaged entry is removed and reads as `None`.
    #[must_use]
    pub fn load(&self, key: &[u8; 32]) -> Option<Vec<u8>> {
        let _guard = self.lock();
        let path = self.path(key);
        let len = fs::metadata(&path).ok()?.len();
        let raw = (len <= (HEADER + zstd::zstd_safe::compress_bound(MAX_PAYLOAD)) as u64)
            .then(|| fs::read(&path));
        // A read error may pass (a virus scanner holding the file); keep the entry.
        let payload = match raw {
            Some(raw) => decode_record(key, &raw.ok()?),
            None => None,
        };
        if payload.is_some() {
            self.with_index(|db| index::upsert(db, key, len, now()));
        } else {
            tracing::warn!("damaged AI cache entry removed");
            self.remove(key);
        }
        payload
    }

    /// Stores `bytes`, then evicts down to the limit. A failure is logged: the result is simply
    /// computed again next time.
    pub fn store(&self, key: &[u8; 32], bytes: &[u8]) {
        let _guard = self.lock();
        if bytes.len() > MAX_PAYLOAD {
            return;
        }
        let path = self.path(key);
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let written = encode_record(key, bytes).and_then(|record| {
            let len = record.len() as u64;
            if len > self.max_bytes {
                return Ok(None);
            }
            if let Some(shard) = path.parent() {
                fs::create_dir_all(shard)?;
            }
            fs::write(&tmp, record)?;
            fs::rename(&tmp, &path)?;
            Ok(Some(len))
        });
        match written {
            Ok(Some(len)) => {
                self.with_index(|db| index::upsert(db, key, len, now()));
                self.evict();
            }
            Ok(None) => {}
            Err(e) => {
                // Best effort: `reconcile` removes what is left.
                let _ = fs::remove_file(&tmp);
                tracing::warn!(kind = ?e.kind(), "AI cache write failed");
            }
        }
    }

    /// Deletes every entry ("delete face analysis data") and returns the bytes freed.
    ///
    /// # Errors
    /// A file could not be listed or deleted; the others are still deleted.
    pub fn purge_all(&self) -> Result<u64, AiError> {
        let _guard = self.lock();
        let mut freed = 0;
        let mut failed = None;
        walk(&self.dir, &mut |file| {
            let removed = file.and_then(|path| {
                let len = fs::metadata(&path)?.len();
                fs::remove_file(path).map(|()| len)
            });
            match removed {
                Ok(len) => freed += len,
                Err(e) => failed = Some(e),
            }
        });
        self.with_index(index::clear);
        match failed {
            Some(e) => Err(io_error(&e)),
            None => Ok(freed),
        }
    }

    /// Drops half-written files, indexes files a rebuilt database no longer knows and applies the
    /// limit.
    fn reconcile(&self) {
        let mut found = Vec::new();
        walk(&self.dir, &mut |file| {
            let Ok(path) = file else { return };
            if path.extension().is_some_and(|e| e == "tmp") {
                // Best effort: retried at the next start.
                let _ = fs::remove_file(path);
            } else if let (Some(key), Ok(meta)) = (key_of(&path), fs::metadata(&path)) {
                let used = meta.modified().map_or(0, nanos);
                found.push((key, meta.len(), used));
            }
        });
        self.with_index(|db| {
            let tx = db.unchecked_transaction()?;
            for (key, len, used) in &found {
                index::insert_missing(&tx, key, *len, *used)?;
            }
            tx.commit()
        });
        self.evict();
    }

    fn evict(&self) {
        self.with_index(|db| {
            for key in index::over_limit(db, self.max_bytes)? {
                self.remove_file(&key);
                if !self.path(&key).exists() {
                    index::remove(db, &key)?;
                }
            }
            Ok(())
        });
    }

    fn remove(&self, key: &[u8; 32]) {
        self.remove_file(key);
        self.with_index(|db| index::remove(db, key));
    }

    fn remove_file(&self, key: &[u8; 32]) {
        if let Err(e) = fs::remove_file(self.path(key))
            && e.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!(kind = ?e.kind(), "AI cache delete failed");
        }
    }

    fn with_index(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<()>) {
        if let Err(e) = index::open(&self.db).and_then(|db| f(&db)) {
            tracing::warn!(code = ?e.sqlite_error_code(), "AI cache index unavailable");
        }
    }

    fn path(&self, key: &[u8; 32]) -> PathBuf {
        let hex = blake3::Hash::from(*key).to_hex();
        self.dir.join(&hex[..2]).join(format!("{hex}.{EXT}"))
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Parses one cache file; `None` unless it is an intact version 1 record of `key`.
#[must_use]
pub fn decode_record(key: &[u8; 32], raw: &[u8]) -> Option<Vec<u8>> {
    let (header, frame) = raw.split_at_checked(HEADER)?;
    let len = usize::try_from(u64::from_le_bytes(header[40..48].try_into().ok()?)).ok()?;
    if header[..4] != *MAGIC
        || header[4..6] != VERSION.to_le_bytes()
        || header[6..8] != [0; 2]
        || header[8..40] != *key
        || header[56..] != [0; 8]
        || len > MAX_PAYLOAD
    {
        return None;
    }
    let payload = zstd::bulk::decompress(frame, len).ok()?;
    (payload.len() == len).then_some(payload)
}

fn encode_record(key: &[u8; 32], bytes: &[u8]) -> io::Result<Vec<u8>> {
    let mut zstd = zstd::bulk::Compressor::new(ZSTD_LEVEL)?;
    zstd.include_checksum(true)?;
    let frame = zstd.compress(bytes)?;
    let created = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut out = Vec::with_capacity(HEADER + frame.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&[0; 2]);
    out.extend_from_slice(key);
    out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    out.extend_from_slice(&created.to_le_bytes());
    out.resize(HEADER, 0);
    out.extend_from_slice(&frame);
    Ok(out)
}

/// Calls `f` with every file of the two-level layout, or the error that hid some of them.
fn walk(dir: &Path, f: &mut impl FnMut(io::Result<PathBuf>)) {
    let shards = match fs::read_dir(dir) {
        Ok(shards) => shards,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return,
        Err(e) => return f(Err(e)),
    };
    for shard in shards {
        match shard.and_then(|s| fs::read_dir(s.path())) {
            Ok(files) => files.for_each(|file| {
                let path = file.map(|file| file.path());
                // Only our own files, in case `dir` is shared by mistake.
                if path.as_ref().map_or(true, |p| {
                    p.extension().is_some_and(|e| e == EXT || e == "tmp")
                }) {
                    f(path);
                }
            }),
            Err(e) if e.kind() == io::ErrorKind::NotADirectory => {}
            Err(e) => f(Err(e)),
        }
    }
}

/// The key a `.lrai` file is named after.
fn key_of(path: &Path) -> Option<[u8; 32]> {
    let hex = path.file_stem()?.to_str()?;
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    let mut key = [0; 32];
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(key)
}

fn nanos(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX))
}

fn now() -> i64 {
    nanos(SystemTime::now())
}

fn io_error(e: &io::Error) -> AiError {
    // The kind only: messages must not carry a path.
    AiError::Runtime(format!("AI cache: {}", e.kind()))
}
