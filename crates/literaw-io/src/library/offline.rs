//! Lost drives and permissions (SPEC-U02 REQ-U02-22): a probe that cannot hang the
//! caller and a queue for rating/flag changes that could not reach their sidecar.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use crate::sidecar::{Flag, SidecarWriter, SourceInfo, update_meta};

/// Per-file I/O limit (NFR-027).
const IO_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfflineReason {
    /// Drive unplugged, share gone or any other I/O failure.
    Missing,
    Permission,
    /// No answer within 5 s.
    Timeout,
}

/// Whether `dir` can be listed, answering within 5 s. Blocks; keep it off the UI thread.
///
/// # Errors
/// Why the folder is offline.
pub fn probe(dir: &Path) -> Result<(), OfflineReason> {
    let dir = dir.to_owned();
    with_timeout(IO_TIMEOUT, move || {
        fs::read_dir(dir)?.next().transpose().map(drop)
    })
}

fn with_timeout(
    limit: Duration,
    io: impl FnOnce() -> io::Result<()> + Send + 'static,
) -> Result<(), OfflineReason> {
    let (tx, rx) = channel();
    // shortcut: a call hung on a dead share keeps its thread until the OS gives up;
    // share one probe per drive if threads pile up.
    let spawned = thread::Builder::new()
        .name("library-probe".into())
        .spawn(move || {
            let _ = tx.send(io());
        });
    if spawned.is_err() {
        return Err(OfflineReason::Missing);
    }
    match rx.recv_timeout(limit) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) if e.kind() == io::ErrorKind::PermissionDenied => Err(OfflineReason::Permission),
        Err(RecvTimeoutError::Timeout) => Err(OfflineReason::Timeout),
        Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => Err(OfflineReason::Missing),
    }
}

/// A rating/flag change; `None` leaves the field alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MetaEdit {
    /// 0..=5.
    pub rating: Option<u8>,
    /// `Some(None)` removes the flag.
    pub flag: Option<Option<Flag>>,
}

/// Changes waiting for their drive, one per image, latest value wins.
// shortcut: held in memory, lost if the app exits while the drive is away; persist in
// index.db if users report it.
#[derive(Debug, Default)]
pub struct OfflineQueue {
    pending: HashMap<PathBuf, (SourceInfo, MetaEdit)>,
}

impl OfflineQueue {
    pub fn push(&mut self, image: &Path, source: SourceInfo, edit: MetaEdit) {
        let mut merged = edit;
        if let Some((_, old)) = self.pending.get(image) {
            merged.rating = edit.rating.or(old.rating);
            merged.flag = edit.flag.or(old.flag);
        }
        self.pending.insert(image.to_owned(), (source, merged));
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Writes what can be written now and returns how many images were saved; the rest
    /// stays queued. Blocks; keep it off the UI thread.
    pub fn flush(&mut self, writer: &SidecarWriter) -> usize {
        let before = self.pending.len();
        let mut reachable: HashMap<PathBuf, bool> = HashMap::new();
        self.pending.retain(|image, (source, edit)| {
            let Some(dir) = image.parent() else {
                return true;
            };
            let online = *reachable
                .entry(dir.to_owned())
                .or_insert_with(|| probe(dir).is_ok());
            // No image, no sidecar: never leave an orphan behind.
            if !online || !image.is_file() {
                return true;
            }
            // Pending Develop edits go to disk first, `update_meta` reads from there.
            let written = writer.flush(image, IO_TIMEOUT).and_then(|_| {
                update_meta(writer, image, source, |meta| {
                    meta.rating = edit.rating.or(meta.rating);
                    if let Some(flag) = edit.flag {
                        meta.flag = flag;
                    }
                })
            });
            if let Err(e) = &written {
                tracing::warn!(error = %e, "queued rating/flag not written yet");
            }
            written.is_err()
        });
        before - self.pending.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-INT-IO-004: a hung share answers as offline instead of blocking.
    #[test]
    fn slow_io_times_out() {
        let got = with_timeout(Duration::from_millis(10), || {
            thread::sleep(Duration::from_millis(200));
            Ok(())
        });
        assert_eq!(got, Err(OfflineReason::Timeout));
    }
}
