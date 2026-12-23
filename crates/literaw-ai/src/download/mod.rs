//! Downloads the missing files of a model (SPEC-M02 plan §2.4). No network code: bytes come
//! from the [`ModelFetcher`] the app implements.
#![forbid(unsafe_code)]

mod part;

use std::{
    collections::VecDeque,
    fs, io,
    path::Path,
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use tokio_util::sync::CancellationToken;

use crate::{
    registry::ModelRegistry,
    runtime::{AiError, LockFile},
};
use part::Part;

/// How often a blocked wait looks at the cancel token.
const TICK: Duration = Duration::from_millis(20);

pub trait ModelFetcher: Send + Sync {
    /// Streams `url` from byte `from`. If `if_range` no longer matches, the implementation returns
    /// the whole object with its new `ETag`. HTTPS, host allowlist, proxy and timeouts are its job.
    ///
    /// # Errors
    /// [`FetchError`].
    fn get_range(
        &self,
        url: &str,
        from: u64,
        if_range: Option<&str>,
    ) -> Result<Box<dyn ByteStream>, FetchError>;

    /// Air-gapped mode or no network.
    fn is_offline(&self) -> bool;
}

pub trait ByteStream: Send {
    /// # Errors
    /// [`FetchError`].
    fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, FetchError>;
    fn etag(&self) -> Option<&str>;
    fn total_len(&self) -> Option<u64>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FetchError {
    #[error("offline")]
    Offline,
    #[error("http {0}")]
    Http(u16),
    #[error("io")]
    Io,
    #[error("timeout")]
    Timeout,
    #[error("host not allowed")]
    HostNotAllowed,
}

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub model_id: String,
    pub done: u64,
    pub total: u64,
    pub bps: u64,
}

/// Free bytes on the volume of a folder. `std` cannot tell, so the app supplies it.
type FreeSpace = Box<dyn Fn(&Path) -> io::Result<u64> + Send + Sync>;

pub struct ModelDownloader {
    registry: Arc<ModelRegistry>,
    fetcher: Arc<dyn ModelFetcher>,
    base_url: String,
    free_space: FreeSpace,
    backoff: [Duration; 3],
    queue: Queue,
}

impl ModelDownloader {
    /// `base_url` is `https://{MODELS_HOST}`; each file's `url_path` is appended to it.
    pub fn new(
        registry: Arc<ModelRegistry>,
        fetcher: Arc<dyn ModelFetcher>,
        base_url: String,
        free_space: impl Fn(&Path) -> io::Result<u64> + Send + Sync + 'static,
    ) -> Self {
        Self {
            registry,
            fetcher,
            base_url,
            free_space: Box::new(free_space),
            backoff: [1, 2, 4].map(Duration::from_secs),
            queue: Queue::default(),
        }
    }

    /// Replaces the 1/2/4 s waits between retries.
    #[must_use]
    pub fn with_backoff(mut self, backoff: [Duration; 3]) -> Self {
        self.backoff = backoff;
        self
    }

    /// Downloads every file of `id` that is not installed. Blocks; one download runs at a time,
    /// in call order. Cancelling keeps the `.part` file for the next call.
    ///
    /// # Errors
    /// `Gate`, `Offline`, `ModelRequired` (a missing file has no `url_path`), `Download`,
    /// `Integrity`, `Cancelled`, or `Runtime` for an unknown id.
    pub fn download(
        &self,
        id: &str,
        on_progress: &dyn Fn(DownloadProgress),
        cancel: &CancellationToken,
    ) -> Result<(), AiError> {
        let _turn = self.queue.wait(cancel)?;
        let missing = self.registry.missing_files(id)?;
        if missing.is_empty() {
            return Ok(());
        }
        let total = missing.iter().map(|(file, _)| file.size).sum();
        if missing.iter().any(|(file, _)| file.url_path.is_none()) {
            return Err(AiError::ModelRequired {
                model_id: id.to_owned(),
                size_bytes: total,
            });
        }
        if self.fetcher.is_offline() {
            return Err(AiError::Offline);
        }
        let mut progress = Progress {
            id,
            total,
            before: 0,
            fetched: 0,
            started: Instant::now(),
            last: None,
            report: on_progress,
        };
        for (file, dest) in &missing {
            self.file(file, dest, &mut progress, cancel)?;
            progress.before += file.size;
        }
        Ok(())
    }

    fn file(
        &self,
        file: &LockFile,
        dest: &Path,
        progress: &mut Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), AiError> {
        let dir = dest.parent().unwrap_or(dest);
        fs::create_dir_all(dir).map_err(|e| disk(&e))?;
        let need = file.size.saturating_add(file.size / 10) + 100_000_000;
        if (self.free_space)(dir).map_err(|e| disk(&e))? < need {
            return Err(download_error("disk"));
        }
        let url = format!(
            "{}/{}",
            self.base_url,
            file.url_path.as_deref().unwrap_or_default()
        );
        let mut part = Part::open(dest, file.size).map_err(|e| disk(&e))?;
        let mut waits = self.backoff.iter();
        let mut redownloaded = false;
        loop {
            match self.attempt(&url, file.size, &mut part, progress, cancel) {
                Ok(()) if part.matches(file.size, file.sha256) => {
                    part.commit().map_err(|e| disk(&e))?;
                    progress.send(file.size, true);
                    return Ok(());
                }
                Ok(()) if redownloaded => {
                    part.discard().map_err(|e| disk(&e))?;
                    tracing::warn!(model_id = progress.id, file = %file.name, "bad download");
                    return Err(AiError::Integrity {
                        model_id: progress.id.to_owned(),
                    });
                }
                Ok(()) => {
                    redownloaded = true;
                    part.reset().map_err(|e| disk(&e))?;
                }
                Err(Attempt::Fatal(error)) => return Err(error),
                Err(Attempt::Fetch(error)) => {
                    let transient = matches!(
                        error,
                        FetchError::Io | FetchError::Timeout | FetchError::Http(500..)
                    );
                    let Some(wait) = waits.next().filter(|_| transient) else {
                        // Nothing to resume from: leave no empty `.part` behind.
                        if part.len == 0 {
                            part.discard().map_err(|e| disk(&e))?;
                        }
                        return Err(fetch_error(error));
                    };
                    sleep(*wait, cancel)?;
                }
            }
        }
    }

    /// One request. `Ok` means the whole file (or too much of it) is in `part`, to be checked.
    fn attempt(
        &self,
        url: &str,
        size: u64,
        part: &mut Part,
        progress: &mut Progress<'_>,
        cancel: &CancellationToken,
    ) -> Result<(), Attempt> {
        let io = |e: io::Error| Attempt::Fatal(disk(&e));
        if part.len == size {
            return Ok(());
        }
        let body = self.request(url, part.len, part.etag.clone());
        let Message::Start(etag) = receive(&body, cancel)? else {
            return Err(Attempt::Fetch(FetchError::Io));
        };
        if part.len > 0 && etag != part.etag {
            // Another object: these bytes do not continue ours. Ask again from the start.
            part.reset().map_err(io)?;
            return self.attempt(url, size, part, progress, cancel);
        }
        part.set_etag(etag.as_deref()).map_err(io)?;
        loop {
            match receive(&body, cancel)? {
                Message::Chunk(bytes) => {
                    if part.len + bytes.len() as u64 > size {
                        // Longer than the lock says: stop here, the check will fail.
                        part.len = size + 1;
                        return Ok(());
                    }
                    part.append(&bytes).map_err(io)?;
                    progress.fetched += bytes.len() as u64;
                    progress.send(part.len, false);
                }
                Message::End if part.len == size => return Ok(()),
                // A short body is a dropped connection, not bad content.
                Message::End | Message::Start(_) => return Err(Attempt::Fetch(FetchError::Io)),
            }
        }
    }

    /// Runs the blocking fetcher on its own thread, so a stalled read cannot delay cancelling.
    /// The thread ends at its next send after the receiver is dropped.
    fn request(
        &self,
        url: &str,
        from: u64,
        if_range: Option<String>,
    ) -> Receiver<Result<Message, FetchError>> {
        let (send, receive) = mpsc::sync_channel(4);
        let (fetcher, url) = (Arc::clone(&self.fetcher), url.to_owned());
        thread::spawn(move || {
            let run = || -> Result<(), FetchError> {
                let mut stream = fetcher.get_range(&url, from, if_range.as_deref())?;
                let etag = stream.etag().map(str::to_owned);
                if send.send(Ok(Message::Start(etag))).is_err() {
                    return Ok(());
                }
                while let Some(chunk) = stream.next_chunk()? {
                    if send.send(Ok(Message::Chunk(chunk))).is_err() {
                        return Ok(());
                    }
                }
                let _ = send.send(Ok(Message::End));
                Ok(())
            };
            if let Err(error) = run() {
                let _ = send.send(Err(error));
            }
        });
        receive
    }
}

enum Message {
    Start(Option<String>),
    Chunk(Vec<u8>),
    End,
}

/// Why one request failed.
enum Attempt {
    Fetch(FetchError),
    Fatal(AiError),
}

fn receive(
    body: &Receiver<Result<Message, FetchError>>,
    cancel: &CancellationToken,
) -> Result<Message, Attempt> {
    loop {
        if cancel.is_cancelled() {
            return Err(Attempt::Fatal(AiError::Cancelled));
        }
        match body.recv_timeout(TICK) {
            Ok(message) => return message.map_err(Attempt::Fetch),
            Err(RecvTimeoutError::Timeout) => {}
            // The fetcher thread died without an answer.
            Err(RecvTimeoutError::Disconnected) => return Err(Attempt::Fetch(FetchError::Io)),
        }
    }
}

fn sleep(wait: Duration, cancel: &CancellationToken) -> Result<(), AiError> {
    let end = Instant::now() + wait;
    loop {
        if cancel.is_cancelled() {
            return Err(AiError::Cancelled);
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        thread::sleep(left.min(TICK));
    }
}

fn download_error(reason: &str) -> AiError {
    AiError::Download {
        reason: reason.to_owned(),
    }
}

/// Logs the kind only: the message of an I/O error may carry a path.
fn disk(error: &io::Error) -> AiError {
    tracing::warn!(kind = ?error.kind(), "model download: file error");
    download_error("disk")
}

fn fetch_error(error: FetchError) -> AiError {
    match error {
        FetchError::Offline => AiError::Offline,
        FetchError::Http(code) => download_error(&format!("http_{code}")),
        FetchError::Timeout => download_error("timeout"),
        FetchError::Io | FetchError::HostNotAllowed => download_error("network"),
    }
}

struct Progress<'a> {
    id: &'a str,
    total: u64,
    /// Bytes of the files already finished.
    before: u64,
    /// Bytes received in this call, for the speed.
    fetched: u64,
    started: Instant,
    last: Option<Instant>,
    report: &'a dyn Fn(DownloadProgress),
}

impl Progress<'_> {
    /// At most 10 reports a second (REQ-M02-07), plus one when a file is done.
    fn send(&mut self, in_file: u64, force: bool) {
        let soon = |t: Instant| t.elapsed() < Duration::from_millis(100);
        if !force && self.last.is_some_and(soon) {
            return;
        }
        self.last = Some(Instant::now());
        let millis = self.started.elapsed().as_millis().max(1);
        let bps = u128::from(self.fetched) * 1000 / millis;
        (self.report)(DownloadProgress {
            model_id: self.id.to_owned(),
            done: self.before + in_file,
            total: self.total,
            bps: u64::try_from(bps).unwrap_or(u64::MAX),
        });
    }
}

/// First come, first served; a waiting caller can still cancel.
#[derive(Default)]
struct Queue {
    state: Mutex<(u64, VecDeque<u64>)>,
    changed: Condvar,
}

/// A place in the queue, given up on drop.
struct Turn<'a> {
    queue: &'a Queue,
    ticket: u64,
}

impl Queue {
    fn wait(&self, cancel: &CancellationToken) -> Result<Turn<'_>, AiError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let ticket = state.0;
        state.0 += 1;
        state.1.push_back(ticket);
        let turn = Turn {
            queue: self,
            ticket,
        };
        loop {
            if cancel.is_cancelled() {
                drop(state);
                return Err(AiError::Cancelled);
            }
            if state.1.front() == Some(&ticket) {
                return Ok(turn);
            }
            state = self
                .changed
                .wait_timeout(state, TICK)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut state = self
            .queue
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        state.1.retain(|t| *t != self.ticket);
        self.queue.changed.notify_all();
    }
}
