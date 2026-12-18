//! `init_logging` wiring (SPEC-F06 T-F06-03): Registry + reloadable EnvFilter + JSON layer.
//! The JSON layer feeds the queued writer, whose RAM ring covers disk failures.
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use tracing::{Level, Metadata, Subscriber};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Registry, fmt, reload};

use crate::redact::Redactor;
use crate::writer::{
    Clock, LogLevel, QUEUE_CAPACITY, QueuedLogger, RotatingJsonWriter, WriterConfig,
};

const BASE_DIRECTIVE: &str = "info";
const VERBOSE_DIRECTIVE: &str = "debug";
/// Verbose diagnostics revert to the base filter after this long (REQ-F06-02).
const VERBOSE_TTL: Duration = Duration::from_hours(24);

#[derive(Debug, thiserror::Error)]
pub enum InitError {
    #[error("invalid log filter: {0}")]
    Filter(#[from] tracing_subscriber::filter::ParseError),
    #[error("log filter reload failed: {0}")]
    Reload(#[from] reload::Error),
    #[error("log writer thread: {0}")]
    Thread(#[from] io::Error),
    #[error("global subscriber already set: {0}")]
    AlreadySet(#[from] tracing_subscriber::util::TryInitError),
}

pub struct LogOptions {
    pub logs_dir: PathBuf,
    /// Value of `LITERAW_LOG`, added after `info`; `None` keeps plain `info`.
    pub directive: Option<String>,
    /// Human-readable stderr layer, for dev builds.
    pub console: bool,
    pub clock: Arc<dyn Clock>,
    pub redactor: Redactor,
}

/// REQ-F06-19: the configured dir wins, else `%LOCALAPPDATA%\LiteRAW\logs`.
#[must_use]
pub fn resolve_logs_dir(configured: Option<&Path>, local_app_data: Option<&Path>) -> PathBuf {
    if let Some(dir) = configured {
        return dir.to_path_buf();
    }
    // shortcut: no LOCALAPPDATA (non-Windows dev) falls back to the temp dir, Windows always has it.
    local_app_data.map_or_else(
        || std::env::temp_dir().join("LiteRAW").join("logs"),
        |base| base.join("LiteRAW").join("logs"),
    )
}

/// Keeps the writer thread alive and controls the filter. Drop it last on shutdown.
pub struct LogHandle {
    filter: reload::Handle<EnvFilter, Registry>,
    clock: Arc<dyn Clock>,
    base: String,
    verbose_until: Mutex<Option<SystemTime>>,
    _queue: Arc<QueuedLogger>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl LogHandle {
    /// Switch to `debug` for 24 h; [`LogHandle::tick`] reverts it once the window has passed.
    ///
    /// # Errors
    /// Fails only if the subscriber was dropped.
    pub fn set_verbose(&self) -> Result<(), InitError> {
        *lock(&self.verbose_until) = Some(self.clock.now() + VERBOSE_TTL);
        self.filter.reload(EnvFilter::new(VERBOSE_DIRECTIVE))?;
        Ok(())
    }

    /// Revert to the base filter when the verbose window has expired.
    ///
    /// # Errors
    /// Fails only if the subscriber was dropped.
    pub fn tick(&self) -> Result<(), InitError> {
        let mut until = lock(&self.verbose_until);
        if matches!(*until, Some(t) if self.clock.now() >= t) {
            *until = None;
            self.filter.reload(EnvFilter::try_new(&self.base)?)?;
        }
        Ok(())
    }

    #[must_use]
    pub fn current_directive(&self) -> String {
        self.filter
            .with_current(ToString::to_string)
            .unwrap_or_default()
    }
}

struct QueueWriter {
    queue: Arc<QueuedLogger>,
    level: LogLevel,
}

impl Write for QueueWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let line = String::from_utf8_lossy(buf).trim_end().to_owned();
        self.queue.submit(self.level, line);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct QueueMaker(Arc<QueuedLogger>);

impl<'a> MakeWriter<'a> for QueueMaker {
    type Writer = QueueWriter;

    fn make_writer(&'a self) -> Self::Writer {
        QueueWriter {
            queue: Arc::clone(&self.0),
            level: LogLevel::Info,
        }
    }

    fn make_writer_for(&'a self, meta: &Metadata<'_>) -> Self::Writer {
        let level = match *meta.level() {
            Level::TRACE => LogLevel::Trace,
            Level::DEBUG => LogLevel::Debug,
            Level::INFO => LogLevel::Info,
            Level::WARN => LogLevel::Warn,
            Level::ERROR => LogLevel::Error,
        };
        QueueWriter {
            queue: Arc::clone(&self.0),
            level,
        }
    }
}

/// Build the subscriber without installing it (tests install it per-thread).
///
/// # Errors
/// Invalid directive, or the writer thread could not start.
pub fn build_subscriber(
    opts: LogOptions,
) -> Result<(impl Subscriber + Send + Sync, LogHandle), InitError> {
    // `info` stays the floor, so a `LITERAW_LOG=literaw_core=trace` leaves other crates at info.
    let base = opts.directive.as_deref().map_or_else(
        || BASE_DIRECTIVE.to_owned(),
        |d| format!("{BASE_DIRECTIVE},{d}"),
    );
    let (filter, filter_handle) = reload::Layer::new(EnvFilter::try_new(&base)?);
    let writer = RotatingJsonWriter::new(
        WriterConfig::new(opts.logs_dir),
        opts.redactor,
        Arc::clone(&opts.clock),
    );
    let queue = Arc::new(QueuedLogger::spawn(
        writer,
        Arc::clone(&opts.clock),
        QUEUE_CAPACITY,
    )?);
    let json = fmt::layer()
        .json()
        .with_writer(QueueMaker(Arc::clone(&queue)));
    let console = opts.console.then(|| fmt::layer().with_writer(io::stderr));
    let subscriber = Registry::default().with(filter).with(json).with(console);
    let handle = LogHandle {
        filter: filter_handle,
        clock: opts.clock,
        base,
        verbose_until: Mutex::new(None),
        _queue: queue,
    };
    Ok((subscriber, handle))
}

/// Install the process-wide subscriber. Call once, early in `main`.
///
/// # Errors
/// See [`build_subscriber`]; also fails if a global subscriber is already set.
pub fn init_logging(opts: LogOptions) -> Result<LogHandle, InitError> {
    let (subscriber, handle) = build_subscriber(opts)?;
    subscriber.try_init()?;
    Ok(handle)
}
