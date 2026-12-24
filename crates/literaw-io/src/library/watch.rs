//! Watches the open folder (SPEC-U02 REQ-U02-24, flag `library-watch`): a burst of
//! events becomes one call, after which the host runs the refresh diff.

use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

/// Counted from the first event, so a long copy cannot postpone the call forever.
const DEBOUNCE: Duration = Duration::from_millis(500);

/// Messages never carry a path (REQ-U02-26).
#[derive(Debug, thiserror::Error)]
#[error("cannot watch folder")]
pub struct WatchError;

/// Stops watching when dropped.
pub struct FolderWatcher {
    _watcher: RecommendedWatcher,
}

/// Calls `on_change` from a background thread after changes under `dir`.
///
/// # Errors
/// `dir` cannot be watched (missing, no permission, OS watch limit).
pub fn watch_folder(
    dir: &Path,
    recursive: bool,
    on_change: impl Fn() + Send + 'static,
) -> Result<FolderWatcher, WatchError> {
    let (tx, rx) = channel();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        // Reads are ignored or the refresh would wake itself. Errors (lost drive,
        // overflow) count as changes: the refresh finds out what happened.
        if !matches!(&event, Ok(e) if matches!(e.kind, EventKind::Access(_))) {
            let _ = tx.send(());
        }
    })
    .map_err(|_| WatchError)?;
    let mode = if recursive {
        RecursiveMode::Recursive
    } else {
        RecursiveMode::NonRecursive
    };
    watcher.watch(dir, mode).map_err(|_| WatchError)?;
    thread::Builder::new()
        .name("library-watch".into())
        .spawn(move || debounce(&rx, on_change))
        .map_err(|_| WatchError)?;
    Ok(FolderWatcher { _watcher: watcher })
}

/// Ends when the watcher, which owns the sender, is dropped.
fn debounce(rx: &Receiver<()>, on_change: impl Fn()) {
    while rx.recv().is_ok() {
        let deadline = Instant::now() + DEBOUNCE;
        loop {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(()) if Instant::now() < deadline => {}
                Ok(()) | Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        on_change();
    }
}
