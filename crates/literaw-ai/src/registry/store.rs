//! Model files on disk: `<root>/<id>/<version>/<file>`, bundled folder first, then the store.

use std::{
    collections::HashMap,
    ffi::OsStr,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::SystemTime,
};

use sha2::{Digest, Sha256};

use super::io_error;
use crate::runtime::{AiError, LockEntry, LockFile};

/// What a file looked like when its hash matched.
#[derive(Debug, PartialEq, Eq)]
struct Verified {
    size: u64,
    modified: SystemTime,
    sha256: [u8; 32],
}

#[derive(Debug)]
pub(super) struct ModelStore {
    bundled_dir: PathBuf,
    pub(super) store_dir: PathBuf,
    /// Files already hashed by this process (REQ-M02-04).
    verified: Mutex<HashMap<PathBuf, Verified>>,
}

impl ModelStore {
    pub(super) fn new(bundled_dir: PathBuf, store_dir: PathBuf) -> Self {
        Self {
            bundled_dir,
            store_dir,
            verified: Mutex::default(),
        }
    }

    /// Installed copies of `file`, the bundled one first.
    pub(super) fn copies(&self, entry: &LockEntry, file: &LockFile) -> Vec<PathBuf> {
        [&self.bundled_dir, &self.store_dir]
            .map(|root| root.join(&entry.id).join(&entry.version).join(&file.name))
            .into_iter()
            .filter(|path| path.is_file())
            .collect()
    }

    /// The first copy that passes [`Self::verify`], `None` if there is no copy at all. A bad
    /// bundled copy may be impossible to move away, so it must not hide a good one in the store.
    pub(super) fn find_verified(
        &self,
        entry: &LockEntry,
        file: &LockFile,
    ) -> Result<Option<PathBuf>, AiError> {
        let mut failed = None;
        for path in self.copies(entry, file) {
            match self.verify(&entry.id, file, &path) {
                Ok(()) => return Ok(Some(path)),
                Err(error) => failed = failed.or(Some(error)),
            }
        }
        failed.map_or(Ok(None), Err)
    }

    /// Whether the store holds a version of this model other than the one in the lock.
    pub(super) fn has_other_version(&self, entry: &LockEntry) -> bool {
        fs::read_dir(self.store_dir.join(&entry.id)).is_ok_and(|dir| {
            dir.flatten()
                .any(|d| d.file_name() != OsStr::new(&entry.version))
        })
    }

    /// Compares size and sha256 with the lock. A mismatch moves the file to `<file>.quarantine`.
    fn verify(&self, model_id: &str, file: &LockFile, path: &Path) -> Result<(), AiError> {
        if self.matches(file, path).map_err(|e| io_error(&e))? {
            return Ok(());
        }
        let mut quarantine = path.as_os_str().to_owned();
        quarantine.push(".quarantine");
        let moved = fs::rename(path, quarantine);
        tracing::warn!(model_id, file = %file.name, ?moved, "model file failed its integrity check");
        Err(AiError::Integrity {
            model_id: model_id.to_owned(),
        })
    }

    fn matches(&self, file: &LockFile, path: &Path) -> io::Result<bool> {
        let mut f = File::open(path)?;
        let meta = f.metadata()?;
        let seen = Verified {
            size: meta.len(),
            modified: meta.modified()?,
            sha256: file.sha256,
        };
        let cache = || self.verified.lock().unwrap_or_else(PoisonError::into_inner);
        if cache().get(path) == Some(&seen) {
            return Ok(true);
        }
        let ok = seen.size == file.size && sha256(&mut f)? == file.sha256;
        if ok {
            cache().insert(path.to_owned(), seen);
        }
        Ok(ok)
    }
}

fn sha256(f: &mut File) -> io::Result<[u8; 32]> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 256 * 1024];
    loop {
        match f.read(&mut buf)? {
            0 => return Ok(hasher.finalize().into()),
            n => hasher.update(&buf[..n]),
        }
    }
}
