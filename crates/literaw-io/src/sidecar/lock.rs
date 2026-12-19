//! Soft lock `<sidecar>.lock` with heartbeat and explicit take-over
//! (REQ-P13-15, AC-P13-12).

use std::collections::hash_map::RandomState;
use std::ffi::OsString;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::SidecarError;
use super::write::write_atomic;

/// Suffix appended verbatim to a sidecar path to form its soft-lock path.
pub const LOCK_SUFFIX: &str = ".lock";

/// Maximum heartbeat age before a soft lock is considered expired (REQ-P13-15).
pub const LOCK_TTL: Duration = Duration::from_mins(2);

/// Target interval for refreshing the soft-lock heartbeat.
pub const LOCK_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);

static INSTANCE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Returns `<sidecar>.lock` by appending `.lock` verbatim.
#[must_use]
pub fn lock_path(sidecar: &Path) -> PathBuf {
    let mut out = OsString::with_capacity(sidecar.as_os_str().len() + LOCK_SUFFIX.len());
    out.push(sidecar.as_os_str());
    out.push(LOCK_SUFFIX);
    PathBuf::from(out)
}

/// Metadata stored inside `<sidecar>.lock`.
///
/// Only a short hash of the hostname is recorded (`host_hash`), never the raw
/// machine name (Constitution 1.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockInfo {
    pub instance_id: String,
    pub host_hash: String,
    pub pid: u32,
    pub heartbeat_utc: String,
}

/// Errors returned when acquiring, refreshing, or taking over a soft lock.
#[derive(Debug, thiserror::Error)]
pub enum LockError {
    /// Another live instance holds the lock (`E_SIDECAR_LOCKED`).
    #[error("locked by another instance")]
    Locked(LockInfo),
    /// Filesystem failure while reading or writing `<sidecar>.lock`.
    #[error("lock io: {0:?}")]
    Io(ErrorKind),
}

/// Wall-clock source used to stamp and evaluate lock heartbeats.
pub trait LockClock: Send + Sync {
    /// Current UTC time in seconds since the Unix epoch.
    fn now_unix_secs(&self) -> u64;
}

/// Default [`LockClock`] backed by [`SystemTime::now`].
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemLockClock;

impl LockClock for SystemLockClock {
    fn now_unix_secs(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }
}

/// Soft-lock operations for sidecar files (REQ-P13-15).
pub trait SoftLock: Send + Sync {
    /// Acquires `<sidecar>.lock` if absent or expired (`heartbeat > 120 s`).
    ///
    /// # Errors
    /// Returns [`LockError::Locked`] if another instance holds a live lock, or
    /// [`LockError::Io`] on filesystem failure.
    fn acquire(&self, sidecar: &Path) -> Result<LockGuard, LockError>;

    /// Unconditionally takes over `<sidecar>.lock`, replacing any existing holder.
    ///
    /// # Errors
    /// Returns [`LockError::Io`] on filesystem failure.
    fn take_over(&self, sidecar: &Path) -> Result<LockGuard, LockError>;
}

/// File-backed [`SoftLock`] implementation storing JSON in `<sidecar>.lock`.
pub struct FileSoftLock {
    instance_id: String,
    host_hash: String,
    pid: u32,
    clock: Arc<dyn LockClock>,
}

impl FileSoftLock {
    /// Creates a lock manager for the current process with a fresh UUID v4 `instance_id`
    /// and a hashed hostname.
    #[must_use]
    pub fn new() -> Self {
        let host = std::env::var("HOSTNAME")
            .or_else(|_| std::env::var("COMPUTERNAME"))
            .unwrap_or_else(|_| "unknown".to_owned());
        Self {
            instance_id: generate_uuid_v4(),
            host_hash: hash_hostname(&host),
            pid: std::process::id(),
            clock: Arc::new(SystemLockClock),
        }
    }

    /// Creates a lock manager with explicit identity and clock (useful in tests).
    #[must_use]
    pub fn with_identity(
        instance_id: String,
        host_hash: String,
        pid: u32,
        clock: Arc<dyn LockClock>,
    ) -> Self {
        Self {
            instance_id,
            host_hash,
            pid,
            clock,
        }
    }

    fn make_info(&self) -> LockInfo {
        LockInfo {
            instance_id: self.instance_id.clone(),
            host_hash: self.host_hash.clone(),
            pid: self.pid,
            heartbeat_utc: format_rfc3339_utc(self.clock.now_unix_secs()),
        }
    }

    fn write_guard(&self, path: PathBuf) -> Result<LockGuard, LockError> {
        let info = self.make_info();
        write_lock_file(&path, &info)?;
        Ok(LockGuard {
            path,
            info,
            clock: Arc::clone(&self.clock),
        })
    }
}

impl Default for FileSoftLock {
    fn default() -> Self {
        Self::new()
    }
}

impl SoftLock for FileSoftLock {
    fn acquire(&self, sidecar: &Path) -> Result<LockGuard, LockError> {
        let path = lock_path(sidecar);
        match read_lock_file(&path) {
            Ok(Some(existing)) => {
                if existing.instance_id != self.instance_id
                    && is_alive(&existing, self.clock.now_unix_secs())
                {
                    return Err(LockError::Locked(existing));
                }
            }
            Ok(None) => {}
            Err(kind) => return Err(LockError::Io(kind)),
        }
        self.write_guard(path)
    }

    fn take_over(&self, sidecar: &Path) -> Result<LockGuard, LockError> {
        self.write_guard(lock_path(sidecar))
    }
}

/// Active soft-lock guard. Removes `<sidecar>.lock` on [`Drop`] if still owned
/// by this instance.
pub struct LockGuard {
    path: PathBuf,
    info: LockInfo,
    clock: Arc<dyn LockClock>,
}

impl std::fmt::Debug for LockGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LockGuard")
            .field("path", &self.path)
            .field("info", &self.info)
            .finish_non_exhaustive()
    }
}

impl LockGuard {
    /// Path to the `<sidecar>.lock` file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Current lock metadata written to disk.
    #[must_use]
    pub fn info(&self) -> &LockInfo {
        &self.info
    }

    /// Refreshes `heartbeat_utc` to the current clock time and writes `<sidecar>.lock` atomically.
    ///
    /// # Errors
    /// Returns [`LockError::Io`] if writing the lock file fails.
    pub fn heartbeat(&mut self) -> Result<(), LockError> {
        self.info.heartbeat_utc = format_rfc3339_utc(self.clock.now_unix_secs());
        write_lock_file(&self.path, &self.info)
    }
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        if let Ok(Some(current)) = read_lock_file(&self.path)
            && current.instance_id == self.info.instance_id
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn is_alive(info: &LockInfo, now_secs: u64) -> bool {
    let Some(hb_secs) = parse_rfc3339_utc(&info.heartbeat_utc) else {
        return false;
    };
    now_secs.saturating_sub(hb_secs) <= LOCK_TTL.as_secs()
}

fn read_lock_file(path: &Path) -> Result<Option<LockInfo>, ErrorKind> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.kind()),
    };
    Ok(serde_json::from_slice(&bytes).ok())
}

fn write_lock_file(path: &Path, info: &LockInfo) -> Result<(), LockError> {
    let mut bytes = serde_json::to_vec_pretty(info).map_err(|_| LockError::Io(ErrorKind::Other))?;
    bytes.push(b'\n');
    write_atomic(path, &bytes, false).map_err(|err| match err {
        SidecarError::Write(kind) | SidecarError::Read(kind) => LockError::Io(kind),
        _ => LockError::Io(ErrorKind::Other),
    })?;
    Ok(())
}

fn hash_hostname(host: &str) -> String {
    // 64-bit FNV-1a truncated to 8 hex chars (32 bits) so raw hostnames are never stored.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in host.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:08x}", u32::try_from(h & 0xffff_ffff).unwrap_or(0))
}

fn generate_uuid_v4() -> String {
    let seq = INSTANCE_SEQ.fetch_add(1, Ordering::Relaxed);
    let hi = random_u64(seq);
    let lo = random_u64(seq.wrapping_add(0x9e37_79b9_7f4a_7c15));
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&hi.to_be_bytes());
    b[8..].copy_from_slice(&lo.to_be_bytes());
    b[6] = (b[6] & 0x0f) | 0x40; // version 4
    b[8] = (b[8] & 0x3f) | 0x80; // RFC 4122 variant
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0],
        b[1],
        b[2],
        b[3],
        b[4],
        b[5],
        b[6],
        b[7],
        b[8],
        b[9],
        b[10],
        b[11],
        b[12],
        b[13],
        b[14],
        b[15],
    )
}

fn random_u64(salt: u64) -> u64 {
    let mut h = RandomState::new().build_hasher();
    h.write_u64(salt);
    h.write_u32(std::process::id());
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    h.write_u128(nanos);
    h.finish()
}

fn format_rfc3339_utc(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let sod = secs % 86_400;
    let hour = sod / 3_600;
    let min = (sod % 3_600) / 60;
    let sec = sod % 60;

    // Howard Hinnant's civil_from_days (proleptic Gregorian calendar).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = u64::try_from(z.rem_euclid(146_097)).unwrap_or(0);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::try_from(yoe).unwrap_or(0) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

fn parse_rfc3339_utc(s: &str) -> Option<u64> {
    // Expected format: YYYY-MM-DDTHH:MM:SSZ
    let b = s.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: u64 = s.get(5..7)?.parse().ok()?;
    let day: u64 = s.get(8..10)?.parse().ok()?;
    let hour: u64 = s.get(11..13)?.parse().ok()?;
    let min: u64 = s.get(14..16)?.parse().ok()?;
    let sec: u64 = s.get(17..19)?.parse().ok()?;

    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 59 {
        return None;
    }

    // Howard Hinnant's days_from_civil (proleptic Gregorian calendar).
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = u64::try_from(y.rem_euclid(400)).ok()?;
    let m = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + i64::try_from(doe).ok()? - 719_468;
    let days_u64 = u64::try_from(days).ok()?;
    Some(days_u64 * 86_400 + hour * 3_600 + min * 60 + sec)
}
