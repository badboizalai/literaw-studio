//! Atomic sidecar writes, `.bak` creation, and orphan temp cleanup
//! (REQ-P13-09, REQ-P13-10, REQ-P13-25).

use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::hash::BuildHasher;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime};

use super::SidecarError;

/// Sidecar filename suffix appended verbatim to the source image filename.
pub const SIDECAR_SUFFIX: &str = ".literaw.json";

/// Minimum age before an orphaned temporary file is removed by [`sweep_temp`].
pub const ORPHAN_TMP_AGE: Duration = Duration::from_hours(24);

const TMP_PREFIX: &str = ".~";
const TMP_SUFFIX: &str = ".tmp";
const TMP_MARKER: &str = ".literaw.json.";
const BAK_SUFFIX: &str = ".bak";
const TMP_CREATE_ATTEMPTS: u32 = 16;

#[cfg(any(windows, test))]
const WINDOWS_LONG_PATH_THRESHOLD: usize = 240;

#[cfg(debug_assertions)]
const FAULT_EXIT_CODE: i32 = 99;

/// Result of a successful sidecar write.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WriteReport {
    /// `false` if content was unchanged (always `true` for [`write_atomic`]).
    pub wrote: bool,
    /// `true` when an existing target was backed up to `<target>.bak`.
    pub made_bak: bool,
    /// Elapsed wall-clock time in milliseconds.
    pub ms: f32,
    /// `true` when written to the fallback directory (always `false` for [`write_atomic`]).
    pub fallback: bool,
}

/// Returns the sidecar path for `image` by appending [`SIDECAR_SUFFIX`] verbatim
/// without Unicode normalization (REQ-P13-25).
#[must_use]
pub fn sidecar_path(image: &Path) -> PathBuf {
    append_suffix(image, SIDECAR_SUFFIX)
}

/// Returns the backup path `<sidecar>.bak` by appending `.bak` verbatim.
#[must_use]
pub fn backup_path(sidecar: &Path) -> PathBuf {
    append_suffix(sidecar, BAK_SUFFIX)
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut out = OsString::with_capacity(path.as_os_str().len() + suffix.len());
    out.push(path.as_os_str());
    out.push(suffix);
    PathBuf::from(out)
}

/// Atomically writes `bytes` to `target` via a hidden sibling temp file, fsync, and replace.
///
/// When `make_bak` is `true` and `target` already exists, its previous contents are first
/// written atomically to `<target>.bak` (overwriting any prior backup).
///
/// # Errors
/// Returns [`SidecarError::Write`] if `target` has no filename or any filesystem call fails.
pub fn write_atomic(
    target: &Path,
    bytes: &[u8],
    make_bak: bool,
) -> Result<WriteReport, SidecarError> {
    if target.file_name().is_none() {
        return Err(SidecarError::Write(ErrorKind::InvalidInput));
    }

    let start = Instant::now();
    let mut backed_up = false;

    if make_bak {
        let fs_target = prepare_fs_path(target);
        match fs::read(&*fs_target) {
            Ok(old_bytes) => {
                write_bytes_atomic(&backup_path(target), &old_bytes, false)?;
                backed_up = true;
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(SidecarError::Write(err.kind())),
        }
    }

    write_bytes_atomic(target, bytes, true)?;

    Ok(WriteReport {
        wrote: true,
        made_bak: backed_up,
        ms: start.elapsed().as_secs_f32() * 1000.0,
        fallback: false,
    })
}

/// `<base>/LiteRAW/sidecars/<fast_hash>.literaw.json` (REQ-P13-24); `None` if `LOCALAPPDATA` is unset.
#[must_use]
pub fn fallback_sidecar_path(fast_hash: &str) -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(fallback_sidecar_path_in(Path::new(&base), fast_hash))
}

/// [`fallback_sidecar_path`] under an explicit base directory. `:` in the hash (`b3:…`) becomes
/// `_` because it is not allowed in Windows file names.
#[must_use]
pub fn fallback_sidecar_path_in(base: &Path, fast_hash: &str) -> PathBuf {
    let name = format!("{}{SIDECAR_SUFFIX}", fast_hash.replace(':', "_"));
    base.join("LiteRAW").join("sidecars").join(name)
}

/// Writes a fallback copy to `path` (REQ-P13-24), creating its folder; never makes a `.bak`.
///
/// # Errors
/// Same as [`write_atomic`], or [`SidecarError::Write`] if the folder cannot be created.
pub fn write_fallback(path: &Path, bytes: &[u8]) -> Result<WriteReport, SidecarError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| SidecarError::Write(e.kind()))?;
    }
    let mut report = write_atomic(path, bytes, false)?;
    report.fallback = true;
    Ok(report)
}

fn write_bytes_atomic(
    target: &Path,
    bytes: &[u8],
    inject_faults: bool,
) -> Result<(), SidecarError> {
    let (tmp_path, file) = create_temp_file(target).map_err(|e| SidecarError::Write(e.kind()))?;
    let mut replaced = false;
    let res = finish_write(file, bytes, &tmp_path, target, inject_faults, &mut replaced);
    if !replaced && res.is_err() {
        let _ = fs::remove_file(prepare_fs_path(&tmp_path));
    }
    res.map_err(|e| SidecarError::Write(e.kind()))
}

fn finish_write(
    mut file: File,
    bytes: &[u8],
    tmp_path: &Path,
    target: &Path,
    inject_faults: bool,
    replaced: &mut bool,
) -> io::Result<()> {
    if inject_faults {
        maybe_fault("before_write_tmp");
    }

    if inject_faults && fault_point_is("mid_write") {
        let mid = bytes.len() / 2;
        file.write_all(&bytes[..mid])?;
        file.flush()?;
        maybe_fault("mid_write");
        file.write_all(&bytes[mid..])?;
    } else {
        file.write_all(bytes)?;
    }

    file.flush()?;
    if inject_faults {
        maybe_fault("after_write_before_fsync");
    }

    file.sync_all()?;
    drop(file);
    if inject_faults {
        maybe_fault("after_fsync_before_rename");
    }

    replace_file(tmp_path, target)?;
    *replaced = true;
    if inject_faults {
        maybe_fault("after_rename");
    }

    sync_parent_dir(target)
}

fn create_temp_file(target: &Path) -> io::Result<(PathBuf, File)> {
    let dir = target.parent().unwrap_or_else(|| Path::new(""));
    let file_name = target
        .file_name()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "missing file name"))?;
    let pid = std::process::id();

    for _ in 0..TMP_CREATE_ATTEMPTS {
        let rand = next_random_u64();
        let mut name = OsString::from(TMP_PREFIX);
        name.push(file_name);
        name.push(format!(".{pid}.{rand:016x}{TMP_SUFFIX}"));
        let tmp = if dir.as_os_str().is_empty() {
            PathBuf::from(name)
        } else {
            dir.join(name)
        };
        let fs_tmp = prepare_fs_path(&tmp);
        match open_hidden_temp(&fs_tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err),
        }
    }

    Err(io::Error::new(
        ErrorKind::AlreadyExists,
        "failed to allocate unique temp file",
    ))
}

fn next_random_u64() -> u64 {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    RandomState::new().hash_one(seq)
}

#[cfg(not(windows))]
fn open_hidden_temp(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

#[cfg(windows)]
fn open_hidden_temp(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN;

    OpenOptions::new()
        .write(true)
        .create_new(true)
        .attributes(FILE_ATTRIBUTE_HIDDEN)
        .open(path)
}

#[cfg(not(windows))]
fn replace_file(src: &Path, dst: &Path) -> io::Result<()> {
    fs::rename(src, dst)
}

#[cfg(windows)]
fn replace_file(src: &Path, dst: &Path) -> io::Result<()> {
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const RENAME_RETRIES: u32 = 5;
    const RENAME_RETRY_DELAY: Duration = Duration::from_millis(50);

    let fs_src = prepare_fs_path(src);
    let fs_dst = prepare_fs_path(dst);
    for attempt in 0..=RENAME_RETRIES {
        match move_file_replace_write_through(&fs_src, &fs_dst) {
            Ok(()) => return Ok(()),
            Err(err)
                if attempt < RENAME_RETRIES
                    && matches!(
                        err.raw_os_error(),
                        Some(ERROR_SHARING_VIOLATION | ERROR_ACCESS_DENIED)
                    ) =>
            {
                std::thread::sleep(RENAME_RETRY_DELAY);
            }
            Err(err) => return Err(err),
        }
    }
    unreachable!("loop always returns on the final attempt")
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn move_file_replace_write_through(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };

    let src_w: Vec<u16> = src.as_os_str().encode_wide().chain(Some(0)).collect();
    let dst_w: Vec<u16> = dst.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `src_w` and `dst_w` are valid NUL-terminated UTF-16 buffers that stay
    // alive and immutable for the entire synchronous `MoveFileExW` call.
    let ok = unsafe {
        MoveFileExW(
            src_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(unix)]
fn sync_parent_dir(target: &Path) -> io::Result<()> {
    let dir = match target.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
fn sync_parent_dir(_target: &Path) -> io::Result<()> {
    // On Windows, `MOVEFILE_WRITE_THROUGH` flushes the rename metadata.
    Ok(())
}

/// Removes orphaned sidecar temp files in `dir` older than [`ORPHAN_TMP_AGE`].
///
/// Only regular files matching `.~*.literaw.json.*.tmp` (including `.bak` temp files) are
/// removed; directories, symlinks, newer files, and unrelated `.tmp` files are skipped.
/// Returns the number of files successfully removed, or `0` if `dir` cannot be read.
#[must_use]
pub fn sweep_temp(dir: &Path) -> usize {
    let fs_dir = prepare_fs_path(dir);
    let Ok(entries) = fs::read_dir(&*fs_dir) else {
        return 0;
    };
    let now = SystemTime::now();
    let mut removed = 0;

    for entry in entries.flatten() {
        if !is_orphan_temp_name(&entry.file_name()) {
            continue;
        }
        if !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        if !now
            .duration_since(modified)
            .is_ok_and(|age| age > ORPHAN_TMP_AGE)
        {
            continue;
        }
        let path = entry.path();
        if fs::remove_file(prepare_fs_path(&path)).is_ok() {
            removed += 1;
        }
    }

    removed
}

fn is_orphan_temp_name(name: &OsStr) -> bool {
    let s = name.to_string_lossy();
    s.starts_with(TMP_PREFIX) && s.ends_with(TMP_SUFFIX) && s.contains(TMP_MARKER)
}

#[cfg(not(windows))]
fn prepare_fs_path(path: &Path) -> Cow<'_, Path> {
    Cow::Borrowed(path)
}

#[cfg(windows)]
fn prepare_fs_path(path: &Path) -> Cow<'_, Path> {
    match path.to_str() {
        Some(s) => match format_windows_extended_path(s) {
            Cow::Borrowed(_) => Cow::Borrowed(path),
            Cow::Owned(owned) => Cow::Owned(PathBuf::from(owned)),
        },
        None => Cow::Borrowed(path),
    }
}

#[cfg(any(windows, test))]
fn format_windows_extended_path(path: &str) -> Cow<'_, str> {
    if path.encode_utf16().count() <= WINDOWS_LONG_PATH_THRESHOLD
        || path.starts_with(r"\\?\")
        || path.starts_with(r"\\.\")
    {
        return Cow::Borrowed(path);
    }

    let normalized = path.replace('/', r"\");
    if let Some(unc_tail) = normalized.strip_prefix(r"\\") {
        Cow::Owned(format!(r"\\?\UNC\{unc_tail}"))
    } else if is_windows_drive_path(&normalized) {
        Cow::Owned(format!(r"\\?\{normalized}"))
    } else {
        Cow::Borrowed(path)
    }
}

#[cfg(any(windows, test))]
fn is_windows_drive_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\'
}

#[cfg(debug_assertions)]
fn active_fault_point() -> Option<&'static str> {
    static POINT: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    POINT
        .get_or_init(|| std::env::var("LITERAW_FAULT_POINT").ok())
        .as_deref()
}

#[cfg(debug_assertions)]
fn fault_point_is(name: &str) -> bool {
    active_fault_point() == Some(name)
}

#[cfg(not(debug_assertions))]
const fn fault_point_is(_name: &str) -> bool {
    false
}

#[cfg(debug_assertions)]
fn maybe_fault(name: &str) {
    if fault_point_is(name) {
        std::process::exit(FAULT_EXIT_CODE);
    }
}

#[cfg(not(debug_assertions))]
const fn maybe_fault(_name: &str) {}

/// Autosave writes after this long without a new change (REQ-P13-11).
pub const AUTOSAVE_DEBOUNCE: Duration = Duration::from_secs(1);
/// Autosave writes no later than this after the first unsaved change (REQ-P13-11).
pub const AUTOSAVE_MAX_WAIT: Duration = Duration::from_secs(2);
/// Maximum parallel sidecar writes across different paths (REQ-P13-13).
pub const WRITER_IO_THREADS: usize = 4;
/// Delays before the first retries of a failed write (REQ-P13-14).
const RETRY_BACKOFF: [Duration; 5] = [
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
];
/// Retry period once [`RETRY_BACKOFF`] is used up.
const RETRY_INTERVAL: Duration = Duration::from_secs(30);
/// Longest the background scheduler sleeps before re-checking deadlines.
const SCHEDULER_IDLE: Duration = Duration::from_secs(1);

/// When a submitted document should be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WritePolicy {
    /// Debounce/max-wait timing (REQ-P13-11).
    Autosave,
    /// Write on the next scheduler pass, without waiting for the debounce.
    Immediate,
}

/// Save state of one sidecar as seen by the writer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidecarState {
    /// Latest submitted bytes are on disk (or nothing was submitted).
    Saved,
    /// A change is pending or being written.
    Saving,
    /// The last write failed; the change is kept in memory and retried (REQ-P13-14).
    Unsaved,
}

/// Why a sidecar is [`SidecarState::Unsaved`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteFailure {
    /// Lost share, locked file or any other I/O error.
    Io,
    /// Disk or quota full.
    DiskFull,
    /// Read-only folder or no permission.
    Permission,
}

impl From<ErrorKind> for WriteFailure {
    fn from(kind: ErrorKind) -> Self {
        match kind {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Self::DiskFull,
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => Self::Permission,
            _ => Self::Io,
        }
    }
}

/// Snapshot passed to a [`StatusListener`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidecarStatus {
    pub state: SidecarState,
    /// Set only when `state` is [`SidecarState::Unsaved`].
    pub reason: Option<WriteFailure>,
    /// RFC 3339 UTC time of the last successful write in this process.
    pub saved_at: Option<String>,
}

/// Called on every state/reason change. It may call [`SidecarWriter::state`] but not
/// `submit`, `flush` or `watch`.
pub type StatusListener = Arc<dyn Fn(&SidecarStatus) + Send + Sync>;

/// The write operation of a [`SidecarWriter`]: `(target, bytes, make_bak)`.
pub type WriteFn =
    Arc<dyn Fn(&Path, &[u8], bool) -> Result<WriteReport, SidecarError> + Send + Sync>;

/// Monotonic clock: time elapsed since an arbitrary fixed origin.
pub type WriterClock = Arc<dyn Fn() -> Duration + Send + Sync>;

#[derive(Default)]
struct Slot {
    latest: Option<Arc<Vec<u8>>>,
    written: Option<Arc<Vec<u8>>>,
    first_dirty: Option<Duration>,
    last_change: Duration,
    immediate: bool,
    in_flight: bool,
    /// Consecutive failed writes and the last failure.
    failures: usize,
    failure: Option<WriteFailure>,
    retry_at: Option<Duration>,
    saved_at: Option<String>,
    listener: Option<StatusListener>,
    reported: Option<(SidecarState, Option<WriteFailure>)>,
}

impl Slot {
    fn dirty(&self) -> bool {
        self.latest.is_some() && self.latest != self.written
    }

    fn deadline(&self) -> Option<Duration> {
        if self.in_flight || !self.dirty() {
            return None;
        }
        if self.immediate {
            return Some(Duration::ZERO);
        }
        if self.retry_at.is_some() {
            return self.retry_at;
        }
        let debounce = self.last_change + AUTOSAVE_DEBOUNCE;
        Some(
            self.first_dirty
                .map_or(debounce, |f| debounce.min(f + AUTOSAVE_MAX_WAIT)),
        )
    }

    /// Marks the slot in flight and returns `(bytes, make_bak)` to write.
    fn take(&mut self) -> Option<(Arc<Vec<u8>>, bool)> {
        let bytes = self.latest.clone()?;
        self.in_flight = true;
        self.first_dirty = None;
        self.immediate = false;
        self.retry_at = None;
        // `.bak` only on the first write of this session (REQ-P13-10).
        Some((bytes, self.written.is_none()))
    }

    fn state(&self) -> SidecarState {
        if self.failure.is_some() {
            SidecarState::Unsaved
        } else if self.dirty() || self.in_flight {
            SidecarState::Saving
        } else {
            SidecarState::Saved
        }
    }

    fn clear_failure(&mut self) {
        self.failures = 0;
        self.failure = None;
        self.retry_at = None;
    }
}

struct Inner {
    clock: WriterClock,
    slots: Mutex<HashMap<PathBuf, Slot>>,
    changed: Condvar,
    write: WriteFn,
    /// Keeps listener calls in the order the states happened.
    publishing: Mutex<()>,
}

/// One per process (REQ-P13-13): per-path queue, latest-wins, never two concurrent writes
/// to the same sidecar, up to [`WRITER_IO_THREADS`] parallel writes across paths.
///
/// Keys are image paths; files go to [`sidecar_path`].
pub struct SidecarWriter {
    inner: Arc<Inner>,
}

impl SidecarWriter {
    /// Writer without a background scheduler: autosave happens only when [`Self::tick`] is called.
    #[must_use]
    pub fn new(clock: WriterClock) -> Self {
        Self::with_write_fn(clock, Arc::new(write_atomic))
    }

    /// [`Self::new`] with a replaced write operation, to simulate I/O failures.
    #[must_use]
    pub fn with_write_fn(clock: WriterClock, write: WriteFn) -> Self {
        Self {
            inner: Arc::new(Inner {
                clock,
                slots: Mutex::new(HashMap::new()),
                changed: Condvar::new(),
                write,
                publishing: Mutex::new(()),
            }),
        }
    }

    /// Writer on the real clock with a background scheduler thread driving autosave.
    #[must_use]
    pub fn start() -> Self {
        let origin = Instant::now();
        let writer = Self::new(Arc::new(move || origin.elapsed()));
        let weak = Arc::downgrade(&writer.inner);
        if let Err(err) = std::thread::Builder::new()
            .name("sidecar-writer".into())
            .spawn(move || scheduler_loop(&weak))
        {
            tracing::warn!(error = %err, "sidecar autosave scheduler not started; flush still works");
        }
        writer
    }

    /// Registers the latest bytes for `image`; the scheduler decides when to write.
    pub fn submit(&self, image: &Path, bytes: Arc<Vec<u8>>, policy: WritePolicy) {
        let now = (self.inner.clock)();
        let mut slots = self.inner.lock();
        let slot = slots.entry(image.to_path_buf()).or_default();
        slot.latest = Some(bytes);
        if slot.dirty() {
            slot.first_dirty.get_or_insert(now);
            slot.last_change = now;
            slot.immediate |= policy == WritePolicy::Immediate;
        } else {
            slot.first_dirty = None;
            slot.immediate = false;
            slot.clear_failure();
        }
        drop(slots);
        self.inner.changed.notify_all();
        self.inner.publish(image);
    }

    /// Sets the listener of `image` (replacing any earlier one) and sends it the current state.
    pub fn watch(&self, image: &Path, listener: StatusListener) {
        {
            let mut slots = self.inner.lock();
            let slot = slots.entry(image.to_path_buf()).or_default();
            slot.listener = Some(listener);
            slot.reported = None;
        }
        self.inner.publish(image);
    }

    /// Writes every due sidecar (debounce/max-wait elapsed or Immediate) and returns when done.
    pub fn tick(&self) {
        self.inner.tick();
    }

    /// Writes `image`'s pending bytes now and waits for completion (close/exit).
    ///
    /// # Errors
    /// [`SidecarError::Write`] with `TimedOut` if an in-flight write outlasts `timeout`,
    /// or the error from [`write_atomic`].
    pub fn flush(&self, image: &Path, timeout: Duration) -> Result<WriteReport, SidecarError> {
        self.inner.flush(image, Instant::now() + timeout)
    }

    /// Flushes every sidecar with pending or in-flight changes within one shared `timeout`.
    #[must_use]
    pub fn flush_all(
        &self,
        timeout: Duration,
    ) -> Vec<(PathBuf, Result<WriteReport, SidecarError>)> {
        let deadline = Instant::now() + timeout;
        let pending: Vec<PathBuf> = self
            .inner
            .lock()
            .iter()
            .filter(|(_, s)| s.dirty() || s.in_flight)
            .map(|(p, _)| p.clone())
            .collect();
        pending
            .into_iter()
            .map(|p| {
                let res = self.inner.flush(&p, deadline);
                (p, res)
            })
            .collect()
    }

    /// Current save state of `image`.
    #[must_use]
    pub fn state(&self, image: &Path) -> SidecarState {
        self.inner
            .lock()
            .get(image)
            .map_or(SidecarState::Saved, Slot::state)
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, HashMap<PathBuf, Slot>> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tick(&self) {
        let now = (self.clock)();
        let due: Vec<(PathBuf, Arc<Vec<u8>>, bool)> = self
            .lock()
            .iter_mut()
            .filter(|(_, s)| s.deadline().is_some_and(|d| d <= now))
            .filter_map(|(p, s)| s.take().map(|(b, bak)| (p.clone(), b, bak)))
            .collect();
        for chunk in due.chunks(WRITER_IO_THREADS) {
            std::thread::scope(|scope| {
                for (image, bytes, bak) in chunk {
                    scope.spawn(move || {
                        let res = (self.write)(&sidecar_path(image), bytes, *bak);
                        self.finish(image, bytes, &res);
                    });
                }
            });
        }
    }

    fn flush(&self, image: &Path, deadline: Instant) -> Result<WriteReport, SidecarError> {
        let mut slots = self.lock();
        while slots.get(image).is_some_and(|s| s.in_flight) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(SidecarError::Write(ErrorKind::TimedOut));
            }
            slots = self
                .changed
                .wait_timeout(slots, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        let job = slots
            .get_mut(image)
            .filter(|s| s.dirty())
            .and_then(Slot::take);
        drop(slots);
        let Some((bytes, bak)) = job else {
            return Ok(WriteReport {
                wrote: false,
                made_bak: false,
                ms: 0.0,
                fallback: false,
            });
        };
        let res = (self.write)(&sidecar_path(image), &bytes, bak);
        self.finish(image, &bytes, &res);
        res
    }

    fn finish(&self, image: &Path, bytes: &Arc<Vec<u8>>, res: &Result<WriteReport, SidecarError>) {
        let now = (self.clock)();
        let mut slots = self.lock();
        if let Some(slot) = slots.get_mut(image) {
            slot.in_flight = false;
            match res {
                Ok(_) => {
                    slot.written = Some(bytes.clone());
                    slot.saved_at = Some(super::history::now_rfc3339_utc());
                    slot.clear_failure();
                }
                Err(err) => {
                    tracing::warn!(error = %err, "sidecar write failed; will retry");
                    let kind = match err {
                        SidecarError::Write(kind) => *kind,
                        _ => ErrorKind::Other,
                    };
                    let delay = RETRY_BACKOFF
                        .get(slot.failures)
                        .copied()
                        .unwrap_or(RETRY_INTERVAL);
                    slot.failures += 1;
                    slot.failure = Some(kind.into());
                    slot.retry_at = Some(now + delay);
                }
            }
        }
        drop(slots);
        self.changed.notify_all();
        self.publish(image);
    }

    /// Calls the listener of `image` if its state or reason changed since the last call.
    fn publish(&self, image: &Path) {
        let _order = self
            .publishing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (listener, status) = {
            let mut slots = self.lock();
            let Some(slot) = slots.get_mut(image) else {
                return;
            };
            let Some(listener) = slot.listener.clone() else {
                return;
            };
            let key = (slot.state(), slot.failure);
            if slot.reported.replace(key) == Some(key) {
                return;
            }
            let status = SidecarStatus {
                state: key.0,
                reason: key.1,
                saved_at: slot.saved_at.clone(),
            };
            (listener, status)
        };
        listener(&status);
    }
}

fn scheduler_loop(weak: &Weak<Inner>) {
    while let Some(inner) = weak.upgrade() {
        inner.tick();
        let slots = inner.lock();
        let now = (inner.clock)();
        let wait = slots
            .values()
            .filter_map(Slot::deadline)
            .min()
            .map_or(SCHEDULER_IDLE, |d| d.saturating_sub(now))
            .min(SCHEDULER_IDLE);
        if !wait.is_zero() {
            drop(inner.changed.wait_timeout(slots, wait));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-SIDE-006: Windows extended-length and UNC path formatting for > 240 UTF-16 units.
    #[test]
    fn windows_extended_path_formatting() {
        let short = r"D:\Ảnh cưới\IMG_0001.RAF.literaw.json";
        assert_eq!(format_windows_extended_path(short), short);

        let segment = "thu-muc-rat-dai-".repeat(20);
        let long_drive = format!(r"D:\{segment}\IMG.RAF.literaw.json");
        assert_eq!(
            format_windows_extended_path(&long_drive),
            format!(r"\\?\{long_drive}")
        );

        let long_slash = format!("D:/{segment}/IMG.RAF.literaw.json");
        assert_eq!(
            format_windows_extended_path(&long_slash),
            format!(r"\\?\D:\{segment}\IMG.RAF.literaw.json")
        );

        let long_unc = format!(r"\\nas\photos\{segment}\IMG.RAF.literaw.json");
        assert_eq!(
            format_windows_extended_path(&long_unc),
            format!(r"\\?\UNC\nas\photos\{segment}\IMG.RAF.literaw.json")
        );

        let already = format!(r"\\?\D:\{segment}\IMG.RAF.literaw.json");
        assert_eq!(format_windows_extended_path(&already), already);

        let relative = format!(r"relative\{segment}\IMG.RAF.literaw.json");
        assert_eq!(format_windows_extended_path(&relative), relative);
    }
}
