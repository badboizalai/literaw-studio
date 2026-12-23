//! `<file>.part` and `<file>.part.meta` (the `ETag` for `If-Range`). The resume offset is the
//! length of `.part` itself, so it cannot go stale after a crash.

use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

pub(super) struct Part {
    dest: PathBuf,
    path: PathBuf,
    meta: PathBuf,
    file: File,
    hasher: Sha256,
    pub(super) len: u64,
    pub(super) etag: Option<String>,
}

fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}

impl Part {
    /// Opens or creates the part of `dest` and hashes what is already there. A part that cannot
    /// be resumed safely (no `ETag`, or longer than `size`) is emptied.
    pub(super) fn open(dest: &Path, size: u64) -> io::Result<Self> {
        let path = suffixed(dest, ".part");
        let meta = suffixed(dest, ".part.meta");
        let etag = match fs::read_to_string(&meta) {
            Ok(tag) => Some(tag).filter(|t| !t.is_empty()),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .open(&path)?;
        let mut hasher = Sha256::new();
        let mut len = 0;
        let mut buf = vec![0; 256 * 1024];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            len += n as u64;
        }
        let mut part = Self {
            dest: dest.to_owned(),
            path,
            meta,
            file,
            hasher,
            len,
            etag,
        };
        if part.etag.is_none() || part.len > size {
            part.reset()?;
        }
        Ok(part)
    }

    /// Empties the part, to start again from byte 0.
    pub(super) fn reset(&mut self) -> io::Result<()> {
        self.file.set_len(0)?;
        self.hasher = Sha256::new();
        self.len = 0;
        self.etag = None;
        Ok(())
    }

    pub(super) fn set_etag(&mut self, etag: Option<&str>) -> io::Result<()> {
        fs::write(&self.meta, etag.unwrap_or_default())?;
        self.etag = etag.map(str::to_owned);
        Ok(())
    }

    pub(super) fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.file.write_all(bytes)?;
        self.hasher.update(bytes);
        self.len += bytes.len() as u64;
        Ok(())
    }

    pub(super) fn matches(&self, size: u64, sha256: [u8; 32]) -> bool {
        self.len == size && <[u8; 32]>::from(self.hasher.clone().finalize()) == sha256
    }

    /// `fsync`, then the atomic rename to the final name.
    pub(super) fn commit(self) -> io::Result<()> {
        self.file.sync_all()?;
        drop(self.file);
        fs::rename(&self.path, &self.dest)?;
        remove(&self.meta)
    }

    pub(super) fn discard(self) -> io::Result<()> {
        drop(self.file);
        remove(&self.path)?;
        remove(&self.meta)
    }
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
