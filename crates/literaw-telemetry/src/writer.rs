//! Rotating JSON-lines log writer + non-blocking queue (REQ-F06-01, -05, -06).
//!
//! * [`RotatingJsonWriter`]: synchronous sink. Files `literaw-<yyyymmdd>-<n>.jsonl`, rotated at
//!   `max_file_bytes`, pruned by count and age. Redacts every line (layer 2) before it hits disk.
//!   On any I/O failure it never panics: lines go to a RAM ring buffer and the directory is
//!   re-created every 30 s (clock injected).
//! * [`QueuedLogger`]: bounded `crossbeam-channel` (8192) drained by one background thread.
use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TrySendError};

use crate::redact::Redactor;

/// Queue capacity (REQ-F06-05).
pub const QUEUE_CAPACITY: usize = 8192;
/// RAM lines kept while the disk is unavailable (REQ-F06-06).
pub const RING_CAPACITY: usize = 1000;
/// Directory re-creation / reopen interval (REQ-F06-06).
pub const RETRY_INTERVAL: Duration = Duration::from_secs(30);
/// Interval of the `dropped` summary line (REQ-F06-05).
pub const SUMMARY_INTERVAL: Duration = Duration::from_mins(1);
const TICK: Duration = Duration::from_secs(1);
const FULL_WAIT: Duration = Duration::from_millis(1);

/// Log severity, ordered `Trace < … < Error`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

/// Injectable time source.
pub trait Clock: Send + Sync {
    fn now(&self) -> SystemTime;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;
impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// Destination of queued lines. Infallible by design: a sink must absorb its own failures.
pub trait LineSink: Send {
    fn write_line(&mut self, level: LogLevel, line: &str);
    /// Called about once a second while idle (retry hooks).
    fn tick(&mut self) {}
}

#[derive(Debug, Clone)]
pub struct WriterConfig {
    pub dir: PathBuf,
    pub max_file_bytes: u64,
    pub max_files: usize,
    pub max_age_days: u32,
}

impl WriterConfig {
    /// Defaults from REQ-F06-01: 10 MB × 7 files, 7 days.
    #[must_use]
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            max_file_bytes: 10 * 1024 * 1024,
            max_files: 7,
            max_age_days: 7,
        }
    }
}

struct Current {
    file: File,
    path: PathBuf,
    size: u64,
    day: i64,
    n: u32,
}

pub struct RotatingJsonWriter {
    cfg: WriterConfig,
    redactor: Redactor,
    clock: Arc<dyn Clock>,
    current: Option<Current>,
    retry_at: Option<SystemTime>,
    ring: VecDeque<String>,
}

impl RotatingJsonWriter {
    /// Never fails: if the directory is unusable the writer starts in the buffering state.
    #[must_use]
    pub fn new(cfg: WriterConfig, redactor: Redactor, clock: Arc<dyn Clock>) -> Self {
        let mut w = Self {
            cfg,
            redactor,
            clock,
            current: None,
            retry_at: None,
            ring: VecDeque::new(),
        };
        let now = w.clock.now();
        w.ensure_open(now);
        w
    }

    /// Lines held in RAM because the disk was unavailable (oldest first).
    #[must_use]
    pub fn buffered_lines(&self) -> Vec<String> {
        self.ring.iter().cloned().collect()
    }

    fn push_ring(&mut self, line: String) {
        if self.ring.len() >= RING_CAPACITY {
            self.ring.pop_front();
        }
        self.ring.push_back(line);
    }

    fn fail(&mut self, now: SystemTime) {
        self.current = None;
        self.retry_at = Some(now + RETRY_INTERVAL);
    }

    /// True when a file is open and usable; handles detection, retry and ring drain.
    fn ensure_open(&mut self, now: SystemTime) -> bool {
        if let Some(c) = &self.current {
            if c.path.exists() {
                return true;
            }
            // Directory/file removed under us (an unlinked fd would still accept writes).
            self.fail(now);
            return false;
        }
        if self.retry_at.is_some_and(|t| now < t) {
            return false;
        }
        if let Ok(c) = self.open_current(now) {
            self.current = Some(c);
            self.retry_at = None;
            self.drain_ring(now);
            self.current.is_some()
        } else {
            self.fail(now);
            false
        }
    }

    fn drain_ring(&mut self, now: SystemTime) {
        while let Some(l) = self.ring.pop_front() {
            if !self.append(&l, now) {
                self.ring.push_front(l);
                break;
            }
        }
    }

    fn open_current(&self, now: SystemTime) -> io::Result<Current> {
        fs::create_dir_all(&self.cfg.dir)?;
        let day = day_number(now);
        let latest = list_logs(&self.cfg.dir)
            .into_iter()
            .filter(|l| l.day == day)
            .max_by_key(|l| l.n);
        let n = match latest {
            Some(l)
                if fs::metadata(&l.path).map_or(u64::MAX, |m| m.len())
                    < self.cfg.max_file_bytes =>
            {
                l.n
            }
            Some(l) => l.n + 1,
            None => 1,
        };
        self.open_file(day, n, now)
    }

    fn open_file(&self, day: i64, n: u32, now: SystemTime) -> io::Result<Current> {
        let path = self.cfg.dir.join(file_name(day, n));
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let size = file.metadata()?.len();
        self.prune(now);
        Ok(Current {
            file,
            path,
            size,
            day,
            n,
        })
    }

    /// Keep ≤ `max_files` newest files, none older than `max_age_days`. Best effort.
    fn prune(&self, now: SystemTime) {
        let today = day_number(now);
        let mut logs = list_logs(&self.cfg.dir);
        logs.sort_by_key(|l| (l.day, l.n));
        let age = i64::from(self.cfg.max_age_days);
        let mut keep: Vec<LogFile> = Vec::new();
        for l in logs {
            if today - l.day > age {
                let _ = fs::remove_file(&l.path);
            } else {
                keep.push(l);
            }
        }
        while keep.len() > self.cfg.max_files {
            let old = keep.remove(0);
            let _ = fs::remove_file(&old.path);
        }
    }

    /// Writes one already-redacted line, rotating first when needed. False = failure (state reset).
    fn append(&mut self, text: &str, now: SystemTime) -> bool {
        let len = text.len() as u64 + 1;
        let day = day_number(now);
        let rotate = match &self.current {
            Some(c) => c.day != day || (c.size > 0 && c.size + len > self.cfg.max_file_bytes),
            None => return false,
        };
        if rotate {
            let next_n = self
                .current
                .as_ref()
                .map_or(1, |c| if c.day == day { c.n + 1 } else { 1 });
            if let Ok(c) = self.open_file(day, next_n, now) {
                self.current = Some(c);
            } else {
                self.fail(now);
                return false;
            }
        }
        let Some(c) = self.current.as_mut() else {
            return false;
        };
        let mut buf = Vec::with_capacity(text.len() + 1);
        buf.extend_from_slice(text.as_bytes());
        buf.push(b'\n');
        if c.file.write_all(&buf).is_err() {
            self.fail(now);
            return false;
        }
        c.size += len;
        true
    }
}

impl LineSink for RotatingJsonWriter {
    fn write_line(&mut self, _level: LogLevel, line: &str) {
        let text = self.redactor.redact_text(line);
        let now = self.clock.now();
        if !(self.ensure_open(now) && self.append(&text, now)) {
            self.push_ring(text);
        }
    }

    fn tick(&mut self) {
        let now = self.clock.now();
        self.ensure_open(now);
    }
}

struct LogFile {
    day: i64,
    n: u32,
    path: PathBuf,
}

fn file_name(day: i64, n: u32) -> String {
    let (y, m, d) = civil_from_days(day);
    format!("literaw-{y:04}{m:02}{d:02}-{n}.jsonl")
}

fn list_logs(dir: &Path) -> Vec<LogFile> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    rd.filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let rest = name.strip_prefix("literaw-")?.strip_suffix(".jsonl")?;
            let (date, n) = rest.split_once('-')?;
            if date.len() != 8 {
                return None;
            }
            let y: i64 = date[..4].parse().ok()?;
            let m: i64 = date[4..6].parse().ok()?;
            let d: i64 = date[6..].parse().ok()?;
            Some(LogFile {
                day: days_from_civil(y, m, d),
                n: n.parse().ok()?,
                path: e.path(),
            })
        })
        .collect()
}

// shortcut: dates are UTC (no local-time zone database); file names roll at 00:00 UTC.
fn day_number(t: SystemTime) -> i64 {
    secs(t).div_euclid(86_400)
}

fn secs(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
        Err(e) => -i64::try_from(e.duration().as_secs()).unwrap_or(i64::MAX),
    }
}

/// Howard Hinnant's `civil_from_days`.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Howard Hinnant's `days_from_civil`.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[allow(clippy::many_single_char_names)] // y/m/d/h/s are the conventional names
fn rfc3339(t: SystemTime) -> String {
    let s = secs(t);
    let (y, m, d) = civil_from_days(s.div_euclid(86_400));
    let r = s.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        r / 3600,
        r % 3600 / 60,
        r % 60
    )
}

fn summary_line(now: SystemTime, dropped: u64) -> String {
    format!(
        r#"{{"ts":"{}","level":"WARN","target":"literaw_telemetry::writer","fields":{{"dropped":{dropped}}},"msg":"log records dropped"}}"#,
        rfc3339(now)
    )
}

/// Non-blocking front end: callers `submit`, one background thread writes.
pub struct QueuedLogger {
    tx: Option<Sender<(LogLevel, String)>>,
    handle: Option<JoinHandle<()>>,
    dropped: Arc<AtomicU64>,
    /// Set after a queue-full wait timed out; later submits skip the wait until a send succeeds,
    /// so a stalled disk costs one 1 ms wait, not one per call (AC-F06-04).
    congested: AtomicBool,
}

impl QueuedLogger {
    /// # Errors
    /// Returns the OS error if the writer thread cannot be spawned.
    pub fn spawn<S: LineSink + 'static>(
        sink: S,
        clock: Arc<dyn Clock>,
        capacity: usize,
    ) -> io::Result<Self> {
        let (tx, rx) = crossbeam_channel::bounded(capacity);
        let dropped = Arc::new(AtomicU64::new(0));
        let d = Arc::clone(&dropped);
        let handle = std::thread::Builder::new()
            .name("literaw-log-writer".into())
            .spawn(move || run(sink, &rx, clock.as_ref(), &d))?;
        Ok(Self {
            tx: Some(tx),
            handle: Some(handle),
            dropped,
            congested: AtomicBool::new(false),
        })
    }

    /// Enqueue without blocking the caller beyond 1 ms. Returns false when the record was dropped.
    /// Full queue: records ≤ debug are dropped at once; ≥ info wait up to 1 ms, then drop.
    pub fn submit(&self, level: LogLevel, line: String) -> bool {
        let Some(tx) = &self.tx else {
            return false;
        };
        match tx.try_send((level, line)) {
            Ok(()) => {
                self.congested.store(false, Ordering::Relaxed);
                true
            }
            Err(TrySendError::Full(msg)) => {
                if level >= LogLevel::Info
                    && !self.congested.load(Ordering::Relaxed)
                    && tx.send_timeout(msg, FULL_WAIT).is_ok()
                {
                    return true;
                }
                if level >= LogLevel::Info {
                    self.congested.store(true, Ordering::Relaxed);
                }
                self.dropped.fetch_add(1, Ordering::Relaxed);
                false
            }
            Err(TrySendError::Disconnected(_)) => false,
        }
    }

    #[must_use]
    pub fn dropped_count(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

impl Drop for QueuedLogger {
    /// Drains remaining records, then stops the thread.
    fn drop(&mut self) {
        self.tx = None;
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run<S: LineSink>(
    mut sink: S,
    rx: &Receiver<(LogLevel, String)>,
    clock: &dyn Clock,
    dropped: &AtomicU64,
) {
    let mut last_summary = clock.now();
    let mut reported = 0u64;
    loop {
        match rx.recv_timeout(TICK) {
            Ok((level, line)) => sink.write_line(level, &line),
            Err(RecvTimeoutError::Timeout) => sink.tick(),
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let now = clock.now();
        if now
            .duration_since(last_summary)
            .is_ok_and(|d| d >= SUMMARY_INTERVAL)
        {
            last_summary = now;
            let total = dropped.load(Ordering::Relaxed);
            if total > reported {
                sink.write_line(LogLevel::Warn, &summary_line(now, total - reported));
                reported = total;
            }
        }
    }
}
